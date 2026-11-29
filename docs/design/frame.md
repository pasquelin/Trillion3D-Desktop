# Design — La boucle de frame : conducteur, pas fixe, emplacements de frame, interpolation, sommeil

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (seconde passe : DEC-105, contestations de l'agent qui conduit le chantier ; puis tour d'accord final entre les sept designs de P1 : lot de service, registre des réglages, prise d'effet d'une cadence, table des réglages à la forme de `reglages.md` §3.3 ; puis alignement sur `ecs.md` `5734fe3`, `ordonnanceur.md` `13a337d` et `scene.md` `35b7bf8`, et reprise des écarts de la relecture de conformité ; clôture sur `ecs.md` `15dd586` (noms, part du stockage, commutateurs, journal) et `reglages.md` `0ccf7b2` (naissance d'une piste) ; demande de bancs : `docs/plan/P1-bancs-preparatoires/frame.md` ; les choix marqués `[à mesurer : …]` attendent un banc ; aucun point n'attend plus l'accord d'un autre design ; puis report des réponses du mainteneur du 2026-11-17 : 120 pas par seconde par défaut, DEC-116 ; questions 2 à 4 tranchées comme conseillé, DEC-108 ; ce qui a changé est listé en tête du §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : le pas comme unité rejouable sans effet au-dehors, effets datés par pas, pistes appariées (autorité et client dans un processus), resimulation par rafales, phase d'envoi réservée, et rien de cela dans un jeu solo qui ne prend pas les modules du réseau ; §3.15 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : rôles `authority`, `mirror`, `predicting`, `view`, clés d'effet sous l'option seulement, points d'accroche génériques et tout le code des options à `frame-L9`, rembobinage, tests nommés ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (un miroir par paire, changements au même pas, reprise des mondes égaux, `frame.resim.enable`, points d'accroche complets, tests de l'exemple, effets bornés, marqueurs des options) ; puis la troisième relecture de conformité de DEC-136 reprise (pause d'un groupe à un pas commun, pas à pas du groupe, `frame.resim.enable` sans effet sur le jeu, marqueurs lus par leur code, DEC-168) ; puis la quatrième relecture de conformité de DEC-136 reprise (marche liée sans blocage, en pas et dans les deux sens) ; puis la cinquième relecture de conformité de DEC-136 reprise (portée du retour `all` ou `marked`, horloge et J d'une paire) ; puis la sixième relecture de conformité de DEC-136 reprise (règle de la portée `all` vérifiée à chaque compilation, rembobinage en une commande, horloge imposée) ; puis la septième relecture de conformité de DEC-136 reprise (`frame.rewind.from_start` au lancement seulement) ; puis la huitième relecture de conformité de DEC-136 reprise (phase `react` rejouée, téléportation après un retour, jamais avant un chargement) ; puis la neuvième relecture de conformité de DEC-136 reprise (seul un lot de service fait monter le plancher) ; puis la dixième relecture de conformité de DEC-136 reprise (coupe des lots du jeu) ; puis la onzième relecture de conformité de DEC-136 reprise (éditions vers une paire en marche refusées, limite du rembobinage) ; puis, le 2026-11-18, la **seconde passe d'amendement** : cadence rationnelle, modes `lockstep` et `external`, extraction à un instant donné, plusieurs étages de sortie, horloge de présentation et marqueurs, cas `follow_sim`, attente précise par plateforme et repli sûr de Windows, temps GPU dans le budget, familles de systèmes à cadence et à budget, débogage qui ne change rien, horloge du son, rien supposé de la mémoire (DEC-142, DEC-148, DEC-154, DEC-173, DEC-181, études de l'affichage, du son, des PNJ, de la physique, de l'animation et du débogage) ; §3.16 nouvelle, table en tête du §13) ; 2026-11-18, troisième passe d'amendement : entrée datée d'une cellule, étape « interface », horloge des effets, échange du code dans le lot de service, visée relue au dernier instant (DEC-185 à DEC-206) ; §3.17 nouvelle, table en tête du §13 ; 2026-11-19, quatrième passe d'amendement : écarts de la relecture de cohérence avec `ordonnanceur.md` et `ecs.md` corrigés (six nœuds exclusifs, pause décidée avant d'ouvrir le pas et pas abandonné sur une faute, budgets des nœuds comme parts du lot, troisième graphe lié et installé, commits et chiffres de `prep-frame-attente`, marques tranchées retirées) ; table en tête du §13 ; 2026-11-19, préparation de la validation sans les mesures (DEC-223) : chaque point qui attendait une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; la durée de rattrapage tranchée par une règle écrite ; la question des fondus posée au mainteneur (question 5) ; table en tête du §13 ; puis, le même jour, la question 5 tranchée en (a) par DEC-224 (fondus en millisecondes, réglages `auto`, deux réglages de durée) et l'inverse de `core.md` §3.13 (`Rate::index_at_ns`) repris au §3.3, au §4 (`tick_at`) et à `frame-L1` |
| **Specs d'entrée** | `docs/specs/core-boucle-de-frame.md` ; à connaître : `docs/specs/presentation-et-latence.md` (ce que P2 reprend), `docs/specs/core-taches-threads.md` (6.9), `docs/specs/pilotage-et-automatisation.md` |
| **Crates concernées** | `t3dd_frame` |
| **Designs dont celui-ci dépend** | `core.md` (`d740c20`), `commandes.md` (`1773564`), `ordonnanceur.md` (`d740c20`), `ecs.md` (`d26ac42`), `reglages.md` (`2b6b613`) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité ; en aval : `scene.md` (P1, `d26ac42`), `presentation.md`, `gpu.md`, `render-graph.md` (P2), `renderer.md` (P3) |

Sources de ce design, lues le 2026-11-17 : la spec ci-dessus en entier, sans s'appuyer sur ce
qu'elle marque `[à vérifier]` ; `docs/plan/P1-coeur.md` ; les décisions DEC-083, DEC-086,
DEC-091 à DEC-105 ; les designs `core.md`, `commandes.md`, `ordonnanceur.md`, `ecs.md`,
`reglages.md` et leurs sections « Attendu de `frame.md` » ; le source de la bibliothèque
standard de Rust au commit de la toolchain 1.99.1 (`58cf8f9c35`) pour l'attente, le réveil,
l'horloge et les canaux ; le source de `spin_sleep` 1.3.3, `mach2` 0.7.0 et `thread-priority`
3.1.1 ; la documentation d'Apple et les sources publiques citées en §8. Trois essais compilés
hors du dépôt (toolchain 1.99.1, édition 2024, `unsafe_code = "forbid"`, `crossbeam-queue`
0.3.14), décrits là où ils servent (§3.3, §3.5, §3.9). Rien ici ne vient du source d'Unreal : les
constats sur Unreal sont ceux de la spec.

**Ce que la seconde passe change**, pour la relecture : le pas devient **un seul graphe** de
l'ordonnanceur, avec des nœuds exclusifs pour ses sections à un thread (§3.7) ; le point de
service devient **un lot** sur les workers, le conducteur ne fait plus que décider (§3.8) ; le
pas est dû au **début** de son intervalle et le retard d'affichage n'est plus un pas entier
mais le retard mesuré de publication (§3.9, §3.12) ; l'interpolation de ce que le rendu
affiche se fait **sur la carte graphique**, le processeur ne touche que les entités qui ont
changé, une fois par pas (§3.9) ; un mode d'interpolation `auto` qui suit l'écran quel qu'il
soit (§3.9) ; aucun défaut ne suppose la machine ni l'écran (DEC-105, §3.14) ; le journal
n'est plus interrogé quand tout dort (§3.10).

**Ce que les réponses du mainteneur changent** (2026-11-17, DEC-116, DEC-108) : le monde d'un
nouveau jeu avance **120 fois par seconde** ; tout ce qui en découle est revu (budgets, durées,
rattrapage, latence, exemples, tests, bancs) ; le rattrapage par lot se dit désormais en durée,
pour ne plus dépendre de la cadence (§3.6, §9) ; un système peut demander d'être rappelé après
une durée simulée (§3.10) ; l'exigence de l'export web est écrite (§13). La table « ce qui a
changé, et où » ouvre le §13.

## 1. Objectifs et non-objectifs

Ce design fait avancer le temps du moteur. Il établit :

- **le conducteur de frame** : la petite boucle qui lit l'horloge, décide ce qui doit partir,
  lance des lots sur l'ordonnanceur et dort le reste du temps ; il ne fait attendre aucun
  étage par un autre, n'attend jamais la fin d'un étage, et ne fait lui-même aucun travail
  dont la durée dépend du monde ;
- **les pistes de simulation** : chaque monde avance par pas fixes, en temps entier, à sa
  propre cadence ; rattrapage borné, temps perdu compté et dit ; pause, ralenti, pas-à-pas ;
- **le graphe d'un pas** : frontière de commandes, systèmes, application des changements,
  réactions, publication, bilan ; un lot de plusieurs pas réarme ce graphe sans repasser par
  le conducteur ;
- **les emplacements de frame** : ce qui passe de la simulation à l'étage suivant voyage dans
  des emplacements dont la propriété se transmet, sans verrou ;
- **la publication par pas et l'interpolation des transformations** (T-CPU-6), sur la carte
  graphique pour le rendu, sur le processeur pour ce dont le jeu a besoin ;
- **la latence** : la chaîne de l'entrée à l'image, ce que chaque étape ajoute, et ce qui
  permet à ce que le joueur pilote de ne pas payer le pas fixe ;
- **la scène immobile** (C-5, D16) : la simulation s'endort quand ses pas sont prouvés vides,
  l'étage de sortie ne produit aucune image quand rien n'a changé, et la boucle dit pourquoi
  elle dort ou pourquoi elle veille ;
- **la place de la frontière de commandes** (`commandes.md` §5) et du **point de service**
  (`core.md` §3.9) ;
- **le rejeu exact** : le résultat de la simulation ne dépend ni de l'écran, ni du ralenti, ni
  du nombre de workers, ni de l'heure ;
- **le multijoueur par défaut** (DEC-136) : le pas comme unité rejouable, sans effet au-dehors ;
  les rôles des pistes (autorité, client) ; deux pistes appariées dans un processus ; la
  resimulation par rafales ; la cadence d'envoi séparée de la cadence de simulation (§3.15).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Fenêtre, boucle d'événements du système, entrées, présentation, synchronisation verticale, mesure de la cadence de l'écran, C-6, C-7 | P2, `presentation.md` ; ce design lui laisse des points d'accroche précis (§3.12) |
| L'étage GPU, ses frames en vol (T-LAT-2), le nuanceur qui interpole | P2 `gpu.md`, P3 `renderer.md` ; ce design fixe ce qu'il reçoit (§3.9) |
| Les workers, le vol de travail, la compilation et l'exécution d'un graphe | `ordonnanceur.md` |
| Les systèmes, leurs accès, la détection de changement, l'application des changements différés, la propagation du placement | `ecs.md` |
| Le chargement d'une scène dans un monde | `scene.md` |

**En quoi ce système fait mieux qu'Unreal.** Ce design ne produit pas d'image : C-11 est sans
objet direct. Il touche à trois choses que l'on mesure face à Unreal, chacune avec sa scène et son
banc, nommés dans la table ci-dessous et en §12 : la **régularité** du mouvement (C-6, lu face à
Unreal sur la scène de comparaison CMP-1), le **temps de frame** (C-10 sur CMP-1 : aucun étage
n'attend un autre, aucun thread ne bloque sur le chemin d'une frame, et le processeur ne touche, à
chaque pas, que ce qui a changé, jamais à chaque image), et la **latence d'entrée** (C-7).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une scène immobile ne coûte presque rien : aucun pas, aucune image, aucun réveil périodique de la boucle ; au plus 1 réveil par seconde pour tout le processus (0,1 attendu du socle : journal réveillé par l'écrivain, pression relue toutes les 10 s au repos) | `FRM-F4`, CL-1 : les 29 étapes de la frame tournent à chaque cycle | **C-5** CPU, banc annoncé `bench/scene-immobile-cpu` (§12) |
| Les étages se recouvrent **sans aucune attente bloquante** : le conducteur décide et dort, la propriété des données passe d'un étage à l'autre ; la seule contre-pression est comptée et dite | `FRM-F3` : jalons d'attente bloquants en fin de frame, qui se répercutent sur le pas de temps | `bench/frame-pipeline` : temps bloqué du conducteur = 0, recouvrement visible dans l'historique |
| Le pas fixe n'ajoute pas un pas entier de retard : l'image montre l'état d'il y a « le temps de calculer un pas », mesuré, et ce que le joueur pilote peut être affiché depuis l'entrée la plus récente | `FRM-F5`, `FRM-F11`, CL-9 : latence d'entrée de plus d'une frame, non mesurée | chaîne de §3.12 ; C-7 en P2 (`bench/latence`), face à Unreal |
| La simulation garde sa cadence, en temps entier : un rejeu donne **le même monde** quels que soient l'écran, le ralenti, le nombre de workers ou la machine (maths déterministes) | `FRM-F5` : rejeu non reproductible hors pas fixe | test `replay_is_exact_across_rates` |
| L'attente d'une échéance passe par un sémaphore, sans cession du cœur ni attente active | `FRM-F6`, `FRM-F13` | `prep-frame-attente`, puis `bench/frame-pipeline` |
| Pause, ralenti, pas-à-pas, cadence : des commandes du moteur ; le ralenti ne change jamais la taille du pas, donc pas la simulation | `FRM-F14`, CL-12 | C-8 ; test `time_scale_does_not_change_results` |
| Plusieurs mondes avancent **en parallèle**, sans monde « courant » global | `FRM-F9` | test `tracks_run_concurrently` |
| **Fluidité** : le mouvement affiché est plus régulier qu'Unreal sur la même scène — pas fixe en temps entier, D mesuré au lieu d'un pas de retard, verrouillage de phase quand les cadences s'accordent, aucune attente entre étages qui se répercute sur le pas (`FRM-F3`) | `FRM-F3`, `FRM-F5`, `FRM-F6` : pas variable sans interpolation, jalons d'attente bloquants, attente de cadence peu précise | **C-6 face à Unreal** sur CMP-1 en P3 (`bench/cmp-objets-dynamiques`, les deux moteurs, même scène, même cadence d'écran) : écart-type de l'intervalle entre deux présentations et 1 % le plus lent, plus faibles que ceux d'Unreal ; en plus du seuil absolu de C-6 (< 0,5 ms) |
| **Temps de frame** : plus d'images par seconde qu'Unreal, ce design y apportant une boucle qui ne coûte rien de proportionnel au monde chez le conducteur et une publication bornée aux entités qui ont bougé | `FRM-F1`, `FRM-F3`, `FRM-F4` | **C-10** sur CMP-1 en P3 (`bench/cmp-objets-dynamiques`) ; la part de la boucle se lit dans le même banc : CPU du conducteur, temps des nœuds exclusifs et de la publication par image, publiés à côté du rapport des images par seconde |

## 2. Exigences reprises des specs

### `core-boucle-de-frame.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` ordre des phases documenté, un seul point d'écriture de l'horloge, même delta pour tous | §3.7 : le graphe d'un pas fixe l'ordre, vérifié par test ; le nœud de frontière écrit `SimClock` une fois par pas, avant tout système ; le conducteur lit l'horloge monotone une fois par cycle pour décider |
| `EX-2` dépendances déclarées | `ecs.md`, `ordonnanceur.md` ; entre étages : chaque lot **possède** ce qu'il touche, le compilateur refuse que deux étages touchent la même donnée (§3.6) |
| `EX-3` sans changement : ni pas, ni commande de rendu, ni dessin | §3.10 : sommeil de la piste ; aucune publication ; aucune image demandée |
| `EX-4` avance bornée, réglable, mesurable | §3.6 : emplacements et pas en attente bornés par réglages exprimés en pas ; lus dans `frame.status` et l'historique ; l'étage GPU : P2 |
| `EX-5` pas variable, fixe, plafonné ; découplage dit | §3.3 ; interpolation (§3.9) |
| `EX-6` cadence précise, sans latence ajoutée, méthode documentée | §3.5 : attente par sémaphore ; mesurée par `prep-frame-attente` Q-W1 (commit mesuré `51bdf39`) : seuil manqué sous macOS, la limite (environ un quart de l'attente, jusqu'à 5 ms) est écrite et publiée, la partie A se rejoue avec la classe posée ; verrouillage de phase sur l'écran quand les cadences s'accordent (§3.9) ; la cadence d'affichage elle-même : P2 |
| `EX-7` pause, arrière-plan, minimisation, sans fenêtre : même structure | §3.7 : une pause est un lot à zéro pas ; arrière-plan : la sortie cesse, la simulation suit `frame.background.sim` ; **minimisation** : la même structure que l'arrière-plan — l'étage de sortie ne rend plus d'image due (`image_due` rend `None` tant que la fenêtre est cachée, fait fourni par P2), aucun lot d'image ne part, aucune attente du GPU n'est ajoutée, et la simulation suit `frame.background.sim` ; sans fenêtre : pas d'étage de sortie |
| `EX-8` plusieurs mondes sans état global | §3.4 |
| `EX-9` coût attribué par phase, système, monde ; marqueurs de latence | §3.13, §9 : historique par pas et par image, bilan de l'ordonnanceur par nœud ; marqueurs d'échéance, de frontière, de publication, de début d'image ; ceux de l'entrée et de la présentation : P2 |
| `EX-10` aucune allocation dans les phases chaudes | §6 ; C-2, y compris pendant pause, pas-à-pas, sommeil et réveil |
| `EX-11` rejeu reproductible | §3.11 |
| `EX-12` tout sans interface | §9 |
| `EX-13` accès déclarés et vérifiés | `ecs.md` (emprunts vérifiés sans attente), `ordonnanceur.md` ; entre étages : la propriété |
| `EX-14` pause, ralenti, pas-à-pas, pas fixe, cadence : actions du moteur | §9 |

| Question | Réponse |
|----------|---------|
| `Q-1` unité d'ordonnancement | Un graphe par pas : nœuds de systèmes ordonnés par leurs accès, entre des nœuds exclusifs que ce design place (§3.7). Aucun groupe, aucune barrière qui ne soit une section exclusive nécessaire |
| `Q-2` « rien à faire » | Simulation : le bilan du pas dit « rien écrit », aucun système « à chaque pas » actif, échéance connue (§3.10). Mise à jour du rendu : aucune publication, ensemble en mouvement vide. Dessin : aucune image demandée |
| `Q-3` avance tolérée | Simulation → sortie : au plus `frame.pipeline.max_pending_ticks` pas publiés non pris, d'ordinaire un ; sortie → GPU : P2 (T-LAT-2). Le conducteur fait respecter sans attente (§3.6) |
| `Q-4` pas fixe, rattrapage, interpolation | §3.3, §3.9 |
| `Q-5` où est la cadence | Simulation : aux échéances de ses pas, ou verrouillée sur l'écran quand les cadences s'accordent (§3.9). Images : P2, à la présentation |
| `Q-6` ramasse-miettes | Aucun (D1) ; aucun travail périodique caché dans un pas |
| `Q-7` monde parallèle à un monde d'aperçu | Deux pistes, leurs graphes tournent en parallèle (§3.4) |
| `Q-8` entrées | P2 ; ce design fixe leur point d'entrée (le nœud de frontière) et leur datation par numéro de pas, et le canal de présentation tardive (§3.12) |
| `Q-9` commandes sans coût sans client | Une lecture atomique de file par frontière ; une piste endormie n'est pas réveillée tant qu'aucune commande n'arrive |
| `Q-10` frame qui dépasse son budget | Rattrapage étalé, au plus `max_ticks_per_job` pas par lot ; au-delà de `max_backlog_ticks`, temps abandonné, compté, émis ; la sortie n'attend jamais la simulation (§3.6) |

### Ce que le brief, les décisions et les autres designs demandent ici

| Demande | Prise en compte |
|---------|-----------------|
| Brief P1 : N+1 ‖ N ‖ N-1, pas fixe, interpolation, scène immobile | §3 ; ce que P1 livre et ce que P2 reprend : §3.12 |
| DEC-101 : un module éteint ne coûte rien ; l'allumer par commande | §3.2, §3.8 |
| DEC-105 : rien ne suppose la machine ni l'écran | §3.14 ; défauts en pas ou en règles (§9) |
| Reçu de P0 (DEC-093) | §3.13 |
| Point ouvert `core.md` / `commandes.md` : où vivent les arguments d'une commande envoyée par un système | **tranché** (§3.7, point 5 du tour d'accord) : dans le paramètre `DeferredWriter` de `ecs.md` (§3.8, `5734fe3`), avec la clé par rang de bloc des changements différés ; lues par `World::drain_sent_commands` au nœud 1 du pas suivant |
| Sections « Attendu de `frame.md` » de `core.md`, `commandes.md`, `ordonnanceur.md`, `ecs.md`, `reglages.md` | réponses point par point en §13 |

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
  défaut**, et sa précision s'écrit comme sa **limite mesurée** : de l'ordre de 25 % de l'attente, jusqu'à
  environ 5 ms de retard, sous macOS, sans classe posée. Le retard décale le départ d'un pas, jamais ce
  qu'il calcule ; `ConductorWaiter::precision` le publie (§3.16, point 7).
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
  hors de Windows et de Xbox (règle dérivée de §9), `frame.wait.spin_margin_us = 0`, et la précision
  écrite comme limite mesurée (environ un quart de l'attente, jusqu'à environ 5 ms, sous macOS sans
  classe posée), publiée par `ConductorWaiter::precision`. *Banc* : `prep-frame-attente`, partie A
  rejouée avec la classe du conducteur posée. *Règle* : celle de Q-W1, des budgets absolus (p99
  ≤ 250 µs et p99,9 ≤ 1 ms sans dérive : `park` reste ; sinon la plus petite marge active qui ramène le
  p99 sous 50 µs pour au plus 2 % d'un cœur à 120 Hz ; aucune ne le fait : `park` reste avec sa limite
  écrite) ; entre deux méthodes qui tiennent les budgets, la plus rapide au-delà du bruit (DEC-130).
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
| 10 | **bilan ▪** | exclusif | échange les cases contre les voies de l'emplacement, dans l'ordre des blocs, et relève l'index des segments du pas ; « le pas a-t-il écrit ? » ; systèmes « à chaque pas » actifs ; plus proche `WakeAt` ; puis **réarme** le graphe pour le pas suivant du lot, ou rend l'entrée au port | ce design |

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

### 3.8 Le point de service : un lot, pas le conducteur

**Ce qu'il est.** Pour une piste, le moment entre deux lots de pas où son monde est rentré. Le
conducteur ne fait que le **constater** (quelques lectures : demandes de module, numéro de vidage
des caches, pression, recompilation prête, redimensionnement demandé, échéance de relecture de la
topologie) et, si quelque chose attend, lance le **lot de service**. Rien ne s'exécute chez lui.

**Accord avec `core.md` (`428e254`), confirmé ici.** `core.md` écrit que `start`, `stop`, `trim`
et `settings_changed` sont acceptés à la frontière et exécutés au point de service suivant
« comme des tâches de service sur les workers, postées par le conducteur, jamais sur son thread »,
chacune avec un `ServiceContext` qui prête le `&mut World` de chaque piste rentrée qu'elle touche,
les autres pistes continuant. **Ce design le confirme** et en donne la forme : ces tâches de
service sont les nœuds d'**un lot** (`run_graph_owned`), dont l'entrée possédée contient les mondes
des pistes rentrées concernées et les `RunningModule` à servir (prêtés par la façade, rendus à la
fin) ; le `ServiceContext` est ce que reçoit un nœud exclusif de ce lot. C'est la seule façon, en
Rust sûr, de prêter `&mut World` à une tâche sur un worker : le monde doit lui être déplacé. Une
piste dont le lot de pas est en vol est servie à son retour, par un lot à elle.

**Le lot de service** — graphe, dans cet ordre (une dépendance du nœud suivant sur le précédent,
pour que l'ordre soit le même à chaque partie et que le relevé le reproduise) :

| # | Nœud | Genre | Ce qu'il fait | Budget |
|---|------|-------|---------------|--------|
| S1 | **registre des réglages ▪** | exclusif ; seulement dans le lot de la piste principale, quand des entrées attendent | l'écrivain des **valeurs** du registre (`reglages.md` §3.10, point 12 du tour d'accord ; la naissance et le retrait d'une piste sont écrits par S2, ci-dessous) : le registre et les entrées partent dans l'entrée possédée du lot ; validation, résolution, version v ; v est déposée dans la file datée de chaque piste, au premier pas qu'elle n'a pas commencé ; elle s'applique à l'étape 1c (§3.7) | ≤ 1 µs par réglage scalaire changé (`reglages.md`) ; hors du budget de la piste quand aucune autre tâche n'attend |
| S2 | **commandes globales ▪** | exclusif ; lot de la piste principale | les commandes de portée globale acceptées à la frontière de la piste principale (`commandes.md` §3.15), qui touchent plusieurs mondes, les modules ou les pistes : **création et retrait de pistes** (ci-dessous) ; leur réponse part ensuite. S2 n'écrit **jamais** un document de scène : une commande globale qui en concerne un (fermeture du projet, fichier changé sur le disque) dépose une demande que le S4 de la piste d'édition exécute (`scene.md` §3.15) | sous le budget du lot |
| S3 | **modules ▪** | exclusif | `stop`, puis `install` d'un module allumé (la part de `start` qui pose dans le monde ce que `prepare` a construit en travail de fond, point 3 du tour d'accord), puis `settings_changed` des modules dont un ensemble a changé, chacun avec son `ServiceContext` ; **c'est S3 qui pose le `ModulePresence` du module** : à « présent » quand `install` a réussi, à « absent » au début de `stop` | une part du budget du lot : `module.install_budget_fraction` (`core.md`) **du budget du lot**, pour `stop`, `install` et `settings_changed` ensemble (ci-dessous, « Sa borne ») ; un module qui ne tient pas reste `pending` et continue au service suivant ; **tant que les graphes qui correspondent au nouveau jeu de modules de la piste ne sont pas compilés, S3 ne touche pas au module** : il reste `pending`, et rien ne change au service suivant non plus jusqu'à ce qu'ils le soient |
| S4 | **projection de scène ▪** | exclusif | `apply_pending(track, &mut World, budget)` de `t3dd_scene` (`scene.md` `35b7bf8`, §3.11), et rien d'autre : **aucune session de scène n'est prêtée** au lot, tout l'état de la scène propre à la piste vit dans son monde (une ressource), ce qui laisse deux lots de service de deux pistes tourner ensemble sans partager quoi que ce soit ; la scène y **emploie** `CreationBatch` / `World::apply_creation_batch` pour poser ce qu'elle charge ; elle y réserve les handles d'un chargement par `World::reserve_entities` **par tranches** (au plus `scene.load.reserve_chunk` entités par tranche, sous le budget), pendant que le travail de fond remplit les tranches déjà réservées ; elle y remplace un document relu (`scene.reload`) ; elle y exécute les demandes déposées par S2 (`scene.md` `379ff38`) ; seulement si la scène a annoncé du travail pour cette piste (une lecture atomique sinon) ; une tranche de groupes entiers | `ecs.apply.batch_budget_fraction` × pas nominal (`ecs.md`, 0,125 : 1,04 ms à 120 pas par seconde), borné par ce qui reste du budget du lot ; mode `at_once` : ci-dessous |
| S5 | vidage des caches | parallèle, puis exclusif | vidage des caches : un nœud parallèle par magasin (`trim_nodes` de `ecs.md`), qui vide son magasin par sa part du stockage ; puis un nœud exclusif, qui a l'entrée en `&mut`, appelle `World::trim` pour ce qui n'est pas d'un magasin (voies, files, listes du plan, journal, ressources), puis vide les modules servis (`RunningModule::trim(&mut self, …)`) module après module, en sautant un module dont le `ModulePresence` est à « absent » ; un module arrêté par le S3 du même lot porte un `ModulePresence` à « absent » : l'ordonnanceur ne joue aucun de ses nœuds. `release_capacity` des emplacements de la piste. `ServiceBundle::served` reste ce qui possède les modules servis ; aucun nœud parallèle ne touche l'entrée du lot. En P1, un magasin ne disparaît pas d'un monde en marche (`ecs.md` §3.2, §3.4) | ce qui reste du budget du lot : les nœuds des magasins en parallèle, puis le nœud exclusif des modules, qui s'arrête au budget entre deux modules ; un `trim` inachevé reprend toujours au service suivant, magasin par magasin ou module par module |
| S6 | **liaison et installation ▪** | exclusif | lie et installe le graphe de pas (et, pour une piste `predicting`, son graphe de resimulation, §3.15), et lie le graphe de service suivant ; si la liaison ou l'installation est refusée (`BindRefused`, `task.inbox_too_small`), l'ancien graphe sert jusqu'au service suivant, et les nœuds d'un module que S3 vient d'arrêter n'y font rien : leur `ModulePresence` est à « absent ». Pour lier, S6 crée une `StorageBinding` (`World::storage_binding()`), la passe à `CompiledGraph::bind`, puis la rend ; il installe par `Scheduler::install_graph(slot, BoundGraph)` : c'est le seul endroit où un graphe **de pas** est remplacé, puisque aucune exécution du graphe de pas de la piste n'est alors en vol (son monde est dans l'entrée du lot de service) ; le graphe de service en vol n'est jamais remplacé par S6, le conducteur installe le graphe lié au retour du lot. Un `bind` refusé (`task.bind_failed`) rend le graphe compilé, repris au service suivant ; un nœud lié à un thread y réserve sa place dans la boîte de ce thread, et une boîte trop petite refuse l'installation (`task.inbox_too_small`) : l'ancien graphe reste, l'erreur est rendue à la commande qui a demandé le changement ; les nœuds du graphe lié prennent leur `StorageShare` par `StorageBinding::share` pendant la liaison (jamais dans un pas : `EcsError::ShareInStep`) ; les parts de l'ancien graphe sont rendues avec lui ; redimensionnement de l'anneau ou de l'historique si demandé ; si la cadence change (`reload(resource("track_clock"))`, §3.3), nouvelle ancre, anneau rechargé avec les défauts `auto` dérivés recalculés, historique des pas refait | — |

Un nœud parallèle sans travail a un plan nul et finit sur place ; un nœud exclusif n'a pas de plan
(`ExclusiveTask`, `ordonnanceur.md` §4) : sans travail, il rend `Continue` dès sa première lecture.
Dans les deux cas, cela ne coûte qu'un appel. **Pourquoi cet ordre** : les réglages
d'abord, pour que l'installation et la projection voient les valeurs de la version qu'ils
accompagnent ; les pistes avant les modules, pour qu'un module allumé au même point de service
soit installé aussi dans un monde qui vient de naître ; les modules avant la projection, pour qu'une
scène qui nomme les composants d'un module allumé par la même commande les trouve ; le vidage des
caches après tout ce qui alloue ; l'installation du graphe en dernier, quand les systèmes à
inscrire sont connus.

**Compiler, lier, installer ; qui installe le graphe de service.** Tout graphe est compilé hors de la frame par un travail de fond, sans le monde ; lié dans le lot de service, hors d'un pas ; installé ensuite. Le graphe de pas est lié et installé par S6 ; le graphe de service est lié par S6 et installé par le conducteur au cycle où le lot de service rentre, avant le lot suivant de la piste. Un graphe qui n'est pas lié n'est jamais installé. Le graphe de service d'une piste est installé par le
conducteur, entre deux lots de cette piste : avant son premier lot, puis au retour de son lot de
service, quand aucun de ses lots n'est en vol. Le nœud S6 ne remplace que le graphe de pas. Ce que
cela coûte au conducteur : une prise exclusive de la cellule de l'emplacement et un échange de
pointeur (`ordonnanceur.md` §3.7), sans allocation ni compilation, puisque le graphe a été compilé
hors de la frame par un travail de fond et lié par S6 (ou S2) dans le lot qui vient de rentrer ; il le fait au cycle où le lot de service rentre, **avant** de lancer le lot
suivant de la piste, qui part donc toujours avec le graphe à jour. Un graphe de service compilé
mais pas encore lié attend le service suivant ; l'ancien graphe sert d'ici là.

**Changer le jeu de modules d'une piste.** Un changement du jeu de modules d'une piste se fait en deux temps : d'abord les graphes qui lui correspondent sont compilés, hors de la frame ; puis, à un même point de service, S3 arrête ou installe le module, S6 lie et installe le graphe de pas et lie le graphe de service, et le conducteur installe le graphe de service au retour du lot. Le pas suivant ne joue jamais un nœud d'un module arrêté. Un nœud dont la cible a disparu ne joue rien (plan nul pour un nœud parallèle ; fin sur place pour tout nœud d'un module absent) et ne prend aucun accès. L'hôte des modules crée, à l'étape `declare` de chaque module, un `ModulePresence` à « absent », qu'il passe à chaque nœud du module par `NodeSpec::presence` ; le nœud S3 le pose à « présent » quand `install` a réussi et à « absent » au début de `stop`. Tout nœud d'un module absent, de pas ou de service, parallèle ou exclusif, finit sur place sans plan ni tâche (`ordonnanceur.md` §3.7, étape 2) et ne prend aucun accès : le pas suivant ne joue jamais un nœud d'un module arrêté, même si le nouveau graphe n'a pas pu s'installer.

**Créer et retirer une piste** (demande de `scene.md`). `scene.open {into: new_track}` est un
travail de fond qui décode et prépare ; à sa fin, une commande globale « piste nouvelle pour ce
document » passe au nœud S2 : un monde neuf est créé (`World::with_reserved_id`, `ecs.md`), la piste est
ajoutée à la table du conducteur au retour du lot (la table grandit, §3.4), **en pause**, et sa
projection initiale arrive par S4 aux points de service suivants. **Ses premiers graphes** : Une commande qui crée une piste n'arrive au nœud S2 qu'avec les deux premiers graphes de la piste déjà compilés, par le travail de fond qui prépare la piste. S2 crée le monde et lie les deux graphes (trois pour une piste qui naît `predicting`, §3.15) ; le conducteur les installe tous au retour du lot, avant le premier lot de la piste. Une piste n'existe jamais sans ses graphes. Pour une piste qui naît, le travail de fond qui la prépare réserve l'identité de son monde par `WorldId::reserve()`, compile ses deux graphes pour `ReservedWorldId::id()`, puis remet la réservation au lot de service ; le nœud S2 crée le monde par `World::with_reserved_id`, qui consomme la réservation, et lie les deux graphes à ce monde : la comparaison des identités à la liaison tient alors telle quelle, pour une piste qui naît comme pour une piste qui tourne. **Ses réglages naissent au même
nœud** : après avoir créé le monde, S2 appelle `track_born(track, scene)` sur le registre des réglages,
qui est dans l'entrée possédée du lot (S2 est exclusif) ; le registre résout les réglages
`scope = track` de cette piste et rend leurs copies publiées, insérées dans le monde avant son pas
0. S1 ne peut pas le faire : il passe avant S2 et ne sait pas si la commande qui crée la piste va
réussir. Au retrait d'une piste, S2 appelle le pendant (`track_removed(track)`), qui retire ses
valeurs du registre. La règle « un seul écrivain » se lit donc ainsi : le registre n'est écrit que
par des nœuds exclusifs du lot de service de la piste principale, l'un après l'autre — S1 pour les
valeurs, S2 pour la naissance et le retrait d'une piste. La relancer est l'affaire de
`scene.md` : le réglage `scene.load.resume` (`at_end` par défaut, ou `never`) ; une piste d'édition
n'est jamais relancée. À la fermeture d'un document qui l'a créée, une commande globale
retire la piste : son lot de pas n'est plus relancé ; au retour de son monde, S2 l'arrête (les
modules en retirent leurs copies, `reglages.md` §3.9) et le monde est rendu par une tâche de fond.
Ce design ne déclare donc ni `world.create` ni `frame.track.create` : une piste naît avec un monde,
et c'est la commande qui crée le monde (`scene.open`, ou un outil de test) qui la demande.

**Le mode `at_once` de `scene.md`** (« tout appliquer en une fois, au-delà du budget », pour un
écran de chargement). Le lot de service le permet sans rien bloquer d'autre : S4 reçoit alors un
budget **illimité** pour cette piste, et applique toute la projection en un lot. Ce que cela
coûte, et à qui :
- **la piste chargée** ne joue aucun pas pendant ce lot (elle est de toute façon en pause tant
  qu'elle charge) : c'est la « frame longue » annoncée, mesurée et relevée
  (`frame.service.overrun`, durée) ;
- **les autres pistes** continuent leurs lots ; elles ne partagent que les workers : sur une
  machine à peu de cœurs, leurs pas peuvent prendre du retard, qui est compté comme tout retard
  (rattrapage, puis abandon) ;
- **l'étage d'images** continue : il présente les autres pistes et, pour la piste chargée, son
  dernier état publié (rien, si elle vient de naître) ; P2 peut y montrer un écran de chargement.
  Aucune image n'attend le lot ;
- le conducteur n'est pas touché : il dort et décide comme d'habitude.

`at_once` n'est permis que pour une piste en pause (une piste qui joue passe en `progressive`, et
la réponse le dit par l'avertissement `scene.reveal_downgraded`) : un monde qui simule ne doit pas sauter de temps pour un chargement.

Hors du lot, sans monde : le conducteur poste la tâche de vidage du journal si un anneau est non
vide, et, au plus une fois par `task.topology.reread_interval_ms` (2 s par défaut,
`ordonnanceur.md` §3.15), la **tâche de relecture de la topologie** ; il ne la fait pas lui-même
(une relecture complète coûte 2,96 µs au p99, plus que sa borne de cycle : `prep-ordonnanceur` E, machine de
mesure seulement, commit mesuré `51bdf39`, versé en `6312072`). Aucun réveil n'est ajouté :
ces deux constats ne se font qu'à un cycle qui a lieu de toute façon (retour d'un lot) ; quand tout
dort, rien n'est relu, et la relecture se fait au premier lot qui suit le réveil.

**Sa borne.** Hors du mode `at_once`, un lot de service s'arrête de lui-même au budget
`frame.service.budget_fraction` (un quart du pas nominal de la piste : 2,1 ms à 120 pas par
seconde) ; ce qui reste continue au point de service suivant. Les pas de la piste attendent donc
au plus ce budget ; c'est compté et relevé (`frame.service.deferred_ticks`). Ces budgets sont des
fractions du pas : à 120 pas par seconde, les points de service sont deux fois plus fréquents et
deux fois plus courts qu'à 60, et ce qu'un chargement progressif ou une file de commandes avance
**par seconde** ne dépend pas de la cadence.

**Les budgets des nœuds sont des parts du budget du lot** (amendement du 2026-11-19). Le lot tient au
plus `frame.service.budget_fraction` du pas ; aucun nœud n'a un budget qui le dépasse, et leurs parts
se prennent dans ce budget, dans l'ordre des nœuds : S3 (`stop`, `install`, `settings_changed`
ensemble) a au plus `module.install_budget_fraction` **du budget du lot** (le réglage de `core.md`,
lu comme une fraction du lot et non du pas : avec son défaut de 0,25, 1/16 du pas, 0,52 ms à 120 pas
par seconde, et les trois autres quarts restent aux autres nœuds, ce que dit son raisonnement) ; S4
a `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot ; S5 a ce qui reste.
Un nœud qui atteint sa part s'arrête entre deux unités (un module, un groupe, un magasin) et reprend
au service suivant. `core.md` définit `module.install_budget_fraction` ainsi, comme une part du
budget du lot de service.

**Ce qui ne passe jamais au point de service** : ce qui lit un fichier ou compile. C'est la coupe de
`start` en `prepare` (travail de fond, bande `Deferred`, sans le monde) et `install` (nœud S3, sous
le budget), retenue par le tour d'accord (point 3) : `module.enable` rend `pending` jusqu'à
l'installation.

**Un document de scène et ses pistes** (point 12 du tour d'accord, réponse de `scene.md`
`35b7bf8`, §3.15). Un document est écrit par la **frontière de sa piste d'édition** (nœud 1) ou par
le **nœud S4 de cette même piste**, jamais ailleurs : il vit dans le monde de cette piste, qui n'a
qu'un écrivain à la fois par possession. Une commande sur un document arrive à la bonne piste par
le champ `track` de son enveloppe ; arrivée à une autre, elle est refusée (`scene.wrong_track`).
Les autres mondes cibles reçoivent leurs paquets de projection par leur file datée (nœud 1 (e)),
relevés et rejoués à leur pas.

**Pendant ce temps** : les autres pistes continuent leurs lots ; l'étage de sortie continue ses
images, avec les emplacements déjà publiés, et l'interpolation de la piste servie reste sur son
dernier pas (rien de nouveau n'est publié) ; un module dont les données vivent dans l'étage de
sortie (P3) est servi par un lot qui possède l'état de la sortie, et les images sautées pendant ce
lot sont comptées (`frame.image_skipped`).

### 3.9 Publication par pas et interpolation

**Ce que la simulation publie.** Au nœud 9 de chaque pas, les tâches d'extraction lisent les
lignes **marquées pendant ce pas** (marques de ligne de `ecs.md`), par le filtre
`AnyRowsChanged<(GlobalPlacement, LatePresented, CpuInterpolated)>` que `ecs.md` fournit (§3.7,
`15dd586`), et écrivent,
dans la case de chacun de leurs blocs (sortie rangée par bloc, §3.6), des enregistrements de 64
octets, alignés sur 16 ; le bilan échange ensuite chaque case contre une voie de l'emplacement :

| Champ | Taille | Pourquoi |
|-------|-------:|----------|
| indice d'instance | 4 | indice dense que le rendu attribue (P3) ; en P1, l'index de l'entité ; l'attribution est une exigence transmise au design du rendu (P3) |
| drapeaux | 4 | téléportation, cisaillé, apparition, disparition, entrée et sortie des ensembles `LatePresented` et `CpuInterpolated` (§3.12) |
| position, partie haute | 12 | `f32` de la position `f64` |
| position, partie basse | 12 | `f32` du reste (`p − haute`) : la carte graphique, qui n'a pas de `f64` sous Metal, reconstruit une position relative à la caméra exacte au millimètre loin de l'origine, en soustrayant d'abord les parties hautes |
| rotation | 16 | quaternion `f32` |
| échelle | 12 | `f32` |
| réserve | 4 | alignement |

Une voie par bloc changé : l'ordre des enregistrements est celui des blocs, le même à chaque
partie et quel que soit le nombre de workers. Le nœud 10 relève la longueur de chaque voie à la
fin du pas : c'est l'index des segments, par pas. Les entités immobiles ne coûtent rien, une fois reçues par la publication complète qui ouvre la suite (amendement 21 point 1). Les modules
publient de même leurs canaux (P3 : lumières ; P6b : os) ; `reglages.md` y publie les ensembles
de réglages dont le tic a avancé (son attente 2).

**Qui garde l'état précédent (B5).** Personne dans le monde (`ecs.md` §3.12) ; et l'extraction n'en
a pas besoin non plus. La règle de l'interpolation n'utilise que le **dernier état publié** :

> à la réception de l'état de fin du pas k, `(t_{k+1}, état)` : `précédent ← dernier.état`
> (ou `état` si téléportation), `dernier ← (t_{k+1}, état)`.

C'est juste même si l'entité n'a pas bougé à chaque pas : son état au début du pas k **est** son
dernier état publié. Vérifié le 2026-11-17 par un test compilé contre une vérité calculée, avec des
pas sans mouvement et des rafales : écart nul. Le consommateur — la carte graphique pour le rendu,
l'interpolateur du processeur pour le reste — garde donc deux états par entité **en mouvement**.

**Deux consommateurs, et pourquoi le rendu interpole sur la carte graphique (B4).** Ce que coûte
chaque voie, calculé sur la taille des données (états de 52 octets, sortie de 40 octets, l'index
de l'état et le pas du dernier état compris) :

| Entités en mouvement | **Processeur à chaque image** : relire précédent et dernier, écrire la sortie (≈ 152 o par entité) | même chose à 120 images par seconde | **Carte graphique** : processeur à chaque pas = écrire les changements (64 o par entité changée) ; à chaque image = un nombre (l'instant affiché) | processeur, à 120 pas par seconde (défaut, DEC-116) |
|---:|---:|---:|---:|---:|
| 10³ | 152 Kio | 18 Mio/s | 64 Kio par pas | 7,7 Mio/s |
| 10⁵ | 15 Mio | 1,8 Gio/s | 6,4 Mio par pas | 768 Mio/s |
| 10⁶ | 152 Mio | **18 Gio/s** | 64 Mio par pas | 7,7 Gio/s |

**Ce que la cadence de 120 change à ce calcul.** L'écriture des changements se fait à chaque pas,
dans les deux voies : la voie « processeur à chaque image » la paie **et** ajoute sa relecture par
image. À 120 pas par seconde, cette écriture double (7,7 Gio/s à 10⁶ entités qui bougent à chaque
pas, contre 3,8 à 60) : l'écart entre les deux voies se resserre, sans s'inverser (18 Gio/s de plus
par image côté processeur, contre un nombre par image côté carte graphique). La décision reste
donc la même ; ce qui change est le coût de la publication elle-même, qui suit la cadence.

Le temps se lit en divisant par le débit mémoire du processeur, que le banc préparatoire a mesuré
(Q-W7, ci-dessous). Règle de Q-W7 : le temps de la voie « processeur à
chaque image » à 10⁶ entités est publié ; si la publication à 10⁶ entités ne tient pas sous
1,5 ms sur les workers de frame, le design le dit et propose l'amendement
« colonnes à double tampon » (§11) ; depuis DEC-223, c'est un point à trancher par la mesure (TM-F2,
ci-dessous). À 120 pas par seconde, 1,5 ms est 18 % d'un pas (9 % à 60) :
le seuil reste celui de la demande de banc, et le rapport de P1 dit la part du pas qu'il prend.
**Mesuré (Q-W7), sur la machine de mesure seulement** : la publication de 10⁶ entités prend **1,68 ms
sur 8 workers**, au-dessus du seuil de 1,5 ms ; la voie « processeur à chaque image » (D1) 1,98 ms ; le
débit ne monte plus au-delà de 5 à 7 threads et **s'effondre à 11 et 12** (tous les cœurs pris, les
threads se gênent) ; à 5 threads, la publication tient (1,22 ms). D'où deux changements :
- **le nombre de threads de la publication devient un réglage**, `frame.publish.threads`, dont le défaut
  se lit de faits (DEC-105) :
  - **le fait `memory.copy_saturation_threads`** : le nombre de threads au-delà duquel le débit de copie
    du processeur cesse de monter. Une tâche de fond de la boucle le mesure par une courte série de
    copies (jamais dans une frame), la façade le publie, et il est **absent** tant que la mesure n'est
    pas faite. La valeur est propre à la machine : elle se range **par machine**, dans le dossier de
    cache de l'utilisateur (le fait `os.user_cache_dir`), jamais dans le projet ; sans ce dossier, elle
    ne vit que le temps du processus, et la mesure se refait au lancement suivant. Un changement de
    topologie (`task.topology.changed`) la rend absente et relance la mesure ;
  - **le repli, tant que le fait est absent** : le nombre d'unités disponibles du **niveau de cœurs le
    plus rapide** (`cpu.levels`, premier niveau, `available`), borné par le nombre de workers de frame.
    Sa raison : la mesure montre que l'effondrement vient quand les threads débordent sur tous les cœurs
    (11 et 12 sur cette machine), pas tant qu'ils restent sur un seul niveau ; ce fait existe sur toutes
    les plateformes (`t3dd_topology`, une seule ligne sur une machine d'un seul niveau), et il ne
    suppose rien de la machine. Ce n'est pas l'optimum (8 threads donnent 1,68 ms ici, contre 1,22 ms à
    5) : c'est une borne sûre jusqu'à la mesure ;
  - jamais « tous les workers » par principe. Coût pour un jeu : quelques millisecondes de fond au
    premier lancement sur une machine, puis rien ;
- **le double tampon de colonnes** (§11) ne se décide **qu'après la remesure de la partie D au calme** :
  d'autres programmes prenaient des cœurs pendant la mesure, ce qui pénalise surtout les nombres de
  threads proches du nombre de cœurs. **À trancher par la mesure (TM-F2, §13)** : *défaut pris en
  attendant* : **pas de double tampon** ; la publication copie les seules entités qui ont bougé, sur
  `frame.publish.threads` threads (défaut dérivé ci-dessus) — à 5 threads, la mesure chargée tient déjà
  le seuil (1,22 ms) ; *banc* : `prep-frame-attente`, partie D au calme (série de nuit) ; *règle* : le
  budget absolu de Q-W7 (10⁶ entités publiées sous 1,5 ms sur les workers de frame, au meilleur nombre
  de threads mesuré) ; tenu, pas de double tampon ; manqué au calme, le design propose l'amendement
  « colonnes à double tampon », qui touche aussi `ecs.md`. Ce qui reste derrière une interface pour que
  ce changement ne touche pas le reste : la publication ne lit les colonnes que par les marques de
  ligne et le placement d'`ecs.md` (`GlobalPlacement`, `frame-L4`), et l'emplacement ne publie que des
  voies (§3.6) ; ni les consommateurs (interpolation, rendu) ni le format des voies ne changeraient.
Les autres plateformes restent conçues, à mesurer : le point de saturation de 5 à 7 threads est celui
d'un M2 Max.
Même sans ce chiffre, la décision se prend
maintenant : la voie « processeur à chaque image » fait parcourir à 10⁶ entités 18 Gio par
seconde de mémoire pour un résultat que la carte graphique obtient en lisant deux états de plus
dans une passe qui lit déjà les transformations.

- **Le rendu (P3) interpole sur la carte graphique.** Rien n'est supposé de la mémoire (DEC-148,
  seconde passe) : P2 lit si la mémoire est partagée entre le processeur et la carte graphique
  (fait `gpu.memory_unified`), et il y a **deux chemins écrits**. Mémoire partagée (la machine de
  mesure, les téléphones, beaucoup de consoles) : les voies de l'emplacement **sont** des tampons
  visibles par la carte graphique (P2 les alloue) ; l'extraction y écrit directement, sans copie de
  plus. Carte graphique séparée, avec sa mémoire et un bus à franchir : les voies sont copiées
  **une fois par pas**, jamais par image, et le coût de ce transfert se mesure (DEC-173) ; la forme
  de la copie est une exigence transmise aux designs de la carte graphique (P2) et du rendu (P3).
  Par pas, la carte graphique range les changements dans deux tableaux d'instances (précédent,
  dernier) ; par image, le processeur ne pose que l'instant affiché, et le nuanceur qui lit les
  transformations des instances interpole. Coût processeur par image : **constant**, quel que soit
  le nombre d'entités, sur les deux chemins. Plusieurs cartes graphiques : chacune a ses tampons ;
  le choix de celle qui rend est à P2.
- **Le processeur interpole seulement ce dont le jeu a besoin de ce côté** : la caméra, l'écouteur
  et les sources du son (P6b), les points d'ancrage d'interface au-dessus d'objets (P3b), ce que
  le curseur peut désigner (P3b), et l'étage de sortie d'essai de P1. L'ensemble suivi est celui des entités qui portent le commutateur
  `CpuInterpolated` (§3.12, avec ses commandes) ; chaque consommateur lit dans `CpuInterpolation`
  les entités qui l'intéressent ; le coût est proportionnel à cet ensemble, pas au monde.
- **Bascule** : `frame.interpolation.render_path = auto` vaut « carte graphique » dès qu'un étage
  de rendu existe, « processeur » sinon (hôte sans GPU : rien à rendre, rien à interpoler hors de
  l'ensemble inscrit). Une petite population coûterait peut-être moins sur le processeur qu'un envoi à la
  carte graphique `[à mesurer : P3, seuil en nombre d'entités en mouvement]` : P3 mesure le seuil et peut faire de `auto` une règle à seuil,
  sans changer ce que publie l'emplacement.

**L'extraction ne copie que ce qui a vraiment bougé (B5), accordé avec `ecs.md` (`dca7ceb`,
§3.12).** La propagation écrit `GlobalPlacement` par `set_if_changed` ou par la tranche suivie, qui
compare de même : une ligne n'est marquée que si sa valeur change, quelle que soit la façon dont le
jeu a écrit `Placement`. L'extraction lit ces marques : un mouvement de 10 % des entités écrit par
tranches ne fait copier que ces 10 %. Le saut voulu se lit par le bit de téléportation du magasin
de `Placement`, effacé après la publication.

**Le placement global est affine** (`ecs.md` : position `f64` et matrice 3 × 3 `f32`, pour porter le
cisaillement d'un enfant tourné sous un parent étiré). L'enregistrement de 64 octets garde sa forme
(position haute et basse, rotation, échelle) : une matrice sans cisaillement se publie exacte ; une
matrice cisaillée se publie par sa décomposition polaire la plus proche, avec le bit « cisaillé »
dans le champ des drapeaux, et se compte (`ecs.spatial.sheared_rows`). La forme matrice exacte
d'un enregistrement cisaillé est au design du rendu (P3), qui lira ce bit ; l'interpolation du
processeur l'interpole comme les autres, ce qui est exact pour tout ce qui n'est pas cisaillé.

**L'instant affiché et le mode `auto` (A2, B3).** L'image montre l'instant `τ = début de
l'image − D`, où **D est le retard de publication** : du moment où un pas est dû au moment où sa
publication est prise, mesuré sur les derniers pas (le centile `frame.interpolation.delay_quantile_permille` sur
`frame.interpolation.delay_window_ticks` pas), plus une marge (`delay_margin_fraction`). Comme le
pas k part au début de son intervalle (§3.3), l'état de fin du pas est publié en avance sur le
temps réel ; D ne couvre que le calcul, pas un pas entier. D varie lentement, d'au plus
1/`frame.interpolation.delay_slew_fraction` de pas par image, pour que l'image ne saute pas ; une
image qui arrive avant la publication qu'il lui faut garde le dernier état (ou extrapole, si c'est
le mode, jusqu'à `frame.interpolation.extrapolate_max_ticks` pas au plus, puis garde l'état
extrapolé) et le compte (`frame.interpolation.starved`), et D augmente de
1/`frame.interpolation.starved_raise_fraction` de pas.

**Le centile en temps constant, sans allocation.** Les retards des pas de la fenêtre sont gardés
dans un anneau de `delay_window_ticks` valeurs, réservé quand le réglage prend effet, et comptés
dans un histogramme fixe de 64 classes en progression géométrique, d'un 256ᵉ de pas à 4 pas (une
classe couvre environ 12 % de sa valeur), plus une **dernière classe ouverte** pour tout retard
au-delà de 4 pas (à 120 pas par seconde, les classes fermées vont de 33 µs à 33 ms). Chaque pas
ajoute une valeur et retire la plus ancienne (deux incréments) ; le centile se lit en parcourant au plus 65 compteurs. S'il tombe dans une classe fermée, D prend sa
borne haute, ce qui l'arrondit vers le haut ; s'il tombe dans la classe ouverte, D prend la
**valeur brute** la plus grande parmi les retards de cette classe encore dans la fenêtre, tenue
par une file monotone (pas, valeur) réservée pour `delay_window_ticks` entrées : chaque valeur y
entre et en sort une fois, coût constant amorti. Aucun retard n'est donc ramené à 4 pas, et D
n'est jamais sous-estimé, même sur une petite machine où un pas met plus de 4 pas à être pris. Coût :
constant, quelle que soit la fenêtre ; zéro allocation ; fait par le nœud exclusif du lot d'image
qui prend les emplacements, jamais par le conducteur.

Quatre modes (`frame.interpolation.mode`), dont `auto` par défaut :

| Rapport entre la cadence des images R_i et celle des pas R_s | Ce que fait `auto` |
|---------------------------------------------------------------|--------------------|
| R_i = R_s, à la tolérance de verrouillage près | **verrouillage de phase** : le pas part D avant le début de l'image ; chaque image montre exactement le pas qui vient d'être publié (α = 1) : ni retard d'interpolation, ni saccade |
| R_i = m·R_s, m entier (images à 240 et pas à 120 ; images à 120 et pas à 60) | verrouillage de phase et interpolation : m images par pas, à α régulièrement espacés |
| R_s = m·R_i (pas à 120, images à 60 : le cas d'un écran à 60 Hz avec la cadence par défaut) | verrouillage de phase : les m pas d'une image partent en un lot juste avant elle, et l'image montre le dernier (α = 1) |
| aucun rapport simple, ou cadence variable de l'écran | interpolation avec D mesuré, sans verrouillage |
| **seconde passe (T-CPU-21, DEC-154)** : cadence variable de l'écran, et l'horloge de présentation dit qu'une image peut partir dès qu'elle est prête (`PresentationClock::may_follow_sim`, §3.16) | **`follow_sim`** : l'image part quand le pas vient d'être publié et montre ce pas (α = 1), dans la plage de l'écran ; latence minimale, aucune interpolation. Le défaut final de ce cas se décide en P2 sur B7 (`bench/frame-pipeline`, « allure ») : tant qu'il n'est pas décidé, `auto` le prend seulement si l'horloge le permet |

`interpolate`, `latest`, `extrapolate` et, depuis la seconde passe, `follow_sim` forcent un comportement pour tous les cas (`follow_sim` forcé sur un écran qui ne l'admet pas est refusé avec sa raison, `frame.follow_sim_unavailable`). La tolérance
de verrouillage (`frame.cadence.lock_tolerance_ppm`) couvre les écrans à 119,88 Hz face à des pas
à 120, et à 59,94 Hz face à deux pas par image : la simulation suit alors l'écran et dérive du temps réel d'au plus cette tolérance, sans
effet sur ce qu'elle calcule.

**Ce que P2 doit fournir pour que la règle s'applique** : depuis la seconde passe (T-LAT-8,
DEC-154), un **contrat commun à toutes les plateformes**, l'horloge de présentation
(`PresentationClock`, §3.16), et non plus la seule interface d'Apple : la cadence nominale de l'écran
où se trouve la fenêtre et sa plage de cadence variable, l'**heure d'affichage visée** de l'image
suivante, la **fin GPU** de la précédente, l'heure réelle d'affichage rapportée, l'état de la
génération d'images, la cadence d'images choisie (limiteur), et un **événement** quand la fenêtre
change d'écran ou que la cadence change. Chaque plateforme la remplit (Apple : lien d'affichage de
Metal ; Windows : file d'images attendable de DXGI ; Vulkan : heures de présentation
`present_timing`, sinon `present_wait` ; Android : chorégraphe et bibliothèque de rythme des
images) ; en P1, l'étage d'essai en donne une simulée. **Quand l'écran change en marche**, le conducteur
recalcule le cas au prochain cycle ; D et le verrouillage passent à la nouvelle valeur en
`frame.interpolation.blend_ticks` pas (par défaut `auto` : 67 ms, `frame.interpolation.blend_span_ms`,
convertis en pas à la cadence de la piste, DEC-224 ; §3.14), pour que l'image ne saute pas ; le changement est émis
(`frame.cadence_changed`). En P1, l'étage d'essai joue le rôle de l'écran avec
`frame.output.rate_hz`.

### 3.10 La scène immobile : la simulation s'endort et le dit

**Activation des systèmes** (déduite des accès, `ecs.md` §3.6) :

| Activation | Comment | Effet sur le sommeil |
|------------|---------|----------------------|
| sur changement (défaut, « réactif ») | le système ne lit que des données suivies | ne garde pas la piste éveillée |
| à chaque pas | il lit `SimClock`, qui change à chaque pas ; ou il est déclaré `always` | garde la piste éveillée |
| à une échéance | paramètre `WakeAt` : le pas où il veut être rappelé, ou une durée simulée après laquelle il veut l'être (ci-dessous) | la piste dort jusqu'à la plus proche échéance |

**Une échéance en durée, pour ne pas dépendre de la cadence (DEC-116).** `WakeAt::after(ticks)`
compte des pas : écrit pour 60 pas par seconde, « dans 60 pas » ne vaut plus qu'une demi-seconde à
120. `WakeAt::after_duration(duration_ns)` reçoit une durée **simulée** et la change en numéro de
pas au moment de l'appel, par l'ancre de cadence en cours (§3.3) : le premier pas dont le début
est au moins à l'instant demandé. Le calcul est en entiers, le même à chaque partie : le rejeu
reste exact. Une échéance déjà posée garde son numéro de pas si la cadence change ensuite ; le
manuel conseille la durée à tout code de jeu qui pense en secondes, et l'export web signale le
code qui compte en pas (§13).

Au nœud 10, la piste **s'endort** si : le pas n'a rien écrit, aucun système « à chaque pas » n'est
actif, aucune commande n'a été appliquée, et `frame.idle.sleep` est vrai. « Le pas n'a rien écrit »
se lit par `World::written_in(step: VersionRange, executed: &NodeSet) -> bool` de `ecs.md` (§3.6,
`5734fe3`), que le nœud de bilan appelle avec la plage de versions du pas et les nœuds exécutés :
O(types écrits par les nœuds exécutés), sans compteur partagé pendant les tâches. La version d'un
type n'est écrite que si une ligne a vraiment changé (une lecture à travers `TrackedMut`,
`set_if_changed` d'une valeur égale, une tranche récrite avec les mêmes valeurs n'écrivent rien) et
`SimClock` n'est pas comptée : un système « réactif » qui tourne sans rien changer n'empêche donc
pas la piste de s'endormir.

**Deux échéances au même pas** (CL-11). La file des `WakeAt` ne garde qu'un numéro de pas par
système, et le nœud de bilan n'en tire que le plus petit : elle ne décide d'aucun ordre. Deux
systèmes rappelés au même pas tournent dans ce pas, dans l'ordre que fixe le graphe (leurs accès,
puis leur rang dans le graphe), le même à chaque partie, quel que soit l'ordre où les échéances
ont été posées. Une échéance au pas d tourne au pas d, pas au suivant.

Sauter les pas k+1 … d-1 revient à les jouer : sans entrée changée, sans commande et sans système
qui dépende du temps, ils ne changent rien. Le numéro de pas saute, le temps simulé avance comme
s'ils avaient été joués, le rejeu donne le même monde. Une déclaration fausse se révèle par
`frame.idle.verify` (les pas sautés sont joués et toute écriture est signalée, avec les systèmes
qui ont écrit) et par `frame.idle.check`.

**Ce qui tourne, ce qui dort, ce qui réveille.**

| État | Ce qui tourne | Ce qui dort | Ce qui réveille |
|------|---------------|-------------|-----------------|
| piste **endormie** | rien de la simulation ; aucun lot ; aucune image | le conducteur ; les workers ; les threads de `link` | une commande (`WakeHandle`) ; l'échéance d ; la fin d'un travail de fond qui écrit (par une commande) ; en P2, une entrée ou une demande d'image du système |
| piste **en pause** | une commande lance un lot à zéro pas | idem | une commande ; `frame.step` |
| piste **éveillée sans rien changer** | un lot par pas, systèmes sautés par leurs plans | — | — |

**Ce qui tourne pendant une pause, et les trois horloges de la spec.** La spec décrit trois horloges
par monde (réelle, de jeu, hors pause) pour qu'un menu ou une caméra libre avancent pendant que le
jeu est en pause. Ici, une piste en pause ne joue **aucun** pas : son monde ne change que par une
commande. Ce qui doit bouger pendant la pause vit ailleurs, où il n'est pas en pause : un menu ou
une interface dans une autre piste ou dans l'interface (P3b), qui a son propre `SimClock` ; une
caméra libre dans l'étage de sortie, qui avance à chaque image par la présentation tardive (§3.12),
sans toucher au monde en pause. Le temps « hors pause » d'un monde est donc le `SimClock` d'une
autre piste, et le temps réel n'est jamais offert aux systèmes de simulation. Raison : un monde en
pause qui changerait quand même par des systèmes « hors pause » ne se rejouerait qu'en relevant
ces pas ; ici, une pause ne change rien, et le rejeu n'a rien à relever.

**Le journal sans interrogation (B6), retenu par `core.md` (`428e254`, §3.5).** Plus aucun
minuteur de vidage : celui qui écrit dans un anneau **vide** réveille le conducteur par
`WakeHandle`, et le conducteur poste la tâche de vidage. La condition du réveil est **tranchée**
(point 4 du tour d'accord) : pas « le conducteur dort », puisqu'il dort entre chaque réveil,
pendant le jeu aussi (§3.5) — la première écriture après chaque vidage le réveillerait, jusqu'à
une fois par pas et par thread écrivain —, mais **« la boucle est au repos »** : une valeur atomique « réveil armé », alignée, posée par le
conducteur quand plus aucun lot n'est en vol (toutes les pistes dorment ou sont en pause) et
retirée quand il en lance un ; l'écrivain qui voit son anneau passer de vide à non vide la lit
(une lecture relâchée) et, si elle est posée, l'échange contre « non armé » avant de réveiller.
**La forme, chez `core.md` (`ee9006c`)** : le journal, en couche 0, ne connaît pas `t3dd_frame` ;
il garde la valeur « réveil armé » et un `std::task::Waker` que la façade lui pose une fois au
démarrage (`set_idle_waker`), construit depuis le `WakeHandle` de ce design (le réveil du
`Waker` appelle `WakeHandle::wake`) ; le conducteur arme et désarme par les crochets de service
de la façade, qui appellent `arm_idle_wake` et `disarm_idle_wake`. Pendant le jeu, une lecture de plus à la première écriture après un vidage, et aucun
réveil ; au repos, un seul réveil pour une rafale d'écritures.

**Réveils restants quand une piste dort** : la lecture de la pression mémoire, que `core.md` espace
jusqu'à 10 s au repos (`memory.pressure.idle_poll_max_ms`) : **0,1 réveil par seconde** venu du
socle ; rien d'autre de la part du moteur — le gardien du temps de l'ordonnanceur ne dort avec
échéance que pour un minuteur armé (`ordonnanceur.md` §3.9), et la topologie n'est pas relue au
repos (§3.8).

| Seuils proposés pour C-5 côté CPU (build sans instrumentation, `link` éteint) | Toute machine | Machine de mesure |
|----------------------------------------------------------------------------------|---------------|----------------------|
| pas joués, images produites, allocations, piste endormie ou en pause | **0** | 0 |
| réveils du processus vus du système, sur 60 s | **≤ 1 par seconde** en moyenne (0,1 attendu du socle ; la marge couvre ce que le système fait de son côté dans le processus) | idem |
| temps CPU du processus | publié | **≤ 1 ms par seconde** (0,1 % d'un cœur) |
| piste éveillée sans rien changer : CPU de tous les threads par pas | publié | ≤ 25 µs (3 ms par seconde à 120 pas par seconde, 0,3 % d'un cœur ; le double de 60 : c'est ce que le sommeil évite) |

Les seuils en **comptes** valent sur toute machine (DEC-105) ; celui en temps CPU vaut sur la machine
de mesure, et se vérifie contre le coût d'un réveil mesuré (Q-W5, ci-dessous), puis par
`bench/scene-immobile-cpu`. Règle de Q-W5 : si le réveil mesuré rend le seuil
en temps intenable au nombre de réveils permis, ce seuil en temps est revu au rapport de P1 ; les
seuils en comptes ne bougent pas. **Mesuré (Q-W5), sur la machine de mesure seulement : le seuil de C-5
est tenable** ; à un réveil par seconde, le processus consomme 12,1 µs de CPU par seconde (1,2 % du seuil
de 1 ms par seconde), un réveil coûte de 5,8 à 11,3 µs de CPU. Les autres plateformes restent à mesurer
par `bench/scene-immobile-cpu`.

**La boucle le dit.** `frame.status` rend, par piste, l'état, depuis quel pas, la prochaine échéance
et ce qui l'a posée, **les systèmes qui gardent la piste éveillée**, les pas sautés ; pour le
conducteur, ses réveils par seconde et leurs motifs. `frame.slept` et `frame.woke` le portent au
moment où l'état change.

### 3.11 Le rejeu exact

| Doit être identique | Pourquoi c'est le cas ici |
|---------------------|---------------------------|
| le document de départ et les sources d'identifiants | `core.md`, `scene.md` |
| la cadence et ses changements | réglage changé par commande, relevé avec son numéro de pas |
| les commandes des surfaces, chacune à son pas, dans son rang | nœud 1 ; ordre total `(piste, pas, rang)` ; celles des systèmes sont recalculées |
| les entrées, chacune à son pas (P2) | même mécanisme |
| en mode variable, la durée de chaque pas | relevée |
| des systèmes déterministes | aucun système de simulation ne lit le temps réel ; ordre fixé par les accès et par la clé des tampons différés (`ecs.md`) ; d'une machine à l'autre, `math.deterministic` |
| l'aléa | rangé dans le monde, sans état (`WorldSeed`, `Random`, `ecs.md` §3.17) |
| les actions de jeu, avec leur estampille | relevées une fois, à leur pas, avec joueur, numéro et origine (`commandes.md` §3.16) ; réimposées par le rejeu |

**Le périmètre de l'exactitude, écrit pour ne pas promettre trop** (DEC-136). « Exact » veut
dire au bit près **sur le même binaire et la même plateforme** : c'est ce que tiennent le rejeu,
les tests et l'accord solo contre pistes appariées (§3.15). D'une architecture à l'autre, le
bit près ne vaut qu'avec `math.deterministic` (`core.md` §3.12, qui dit ce que l'option garantit
et ce qu'elle ne garantit pas). Le multijoueur par défaut n'en a pas besoin : le monde qui fait
foi corrige les clients (DEC-136).

**Ne doivent pas** être identiques : l'écran, la cadence des images, le verrouillage de phase, D,
l'échelle de temps, le mode d'horloge, le nombre de workers, l'heure, le sommeil. Le test
`replay_is_exact_across_rates` (§12) le vérifie. Un script rejoué porte le numéro de pas de chaque
appel ; en `as_fast_as_possible`, une piste endormie saute au pas de la prochaine commande datée.

### 3.12 La latence, de l'entrée à l'image (B3)

**La chaîne, étape par étape.** Notations : T_s le pas nominal (8,3 ms à 120 Hz, la cadence par
défaut ; 16,7 ms à 60 Hz), T_i l'intervalle
entre deux images, d_s le retard de publication d'un pas (de son échéance à sa publication), D le
retard d'affichage, L_r le rendu complet (préparation, GPU, attente de présentation, balayage :
P2). « Premier effet visible » : la première image où l'entrée change quelque chose.

| Étape | `interpolate` à un pas de retard (première passe, à la Gaffer) | **`auto`, D mesuré** (défaut) | `latest` | `extrapolate` |
|-------|---|---|---|---|
| 1. attendre la frontière du pas suivant | 0 à T_s, moyenne T_s/2 | idem ; **verrouillé**, la frontière est placée D avant l'image | idem | idem |
| 2. calculer et publier le pas | d_s | d_s | d_s | d_s |
| 3. retard d'affichage | T_s | **D ≈ d_s + marge** (D ≥ d_s par construction) | 0 | 0 |
| 4. attendre le début de l'image | 0 à T_i | ≈ 0 verrouillé ; 0 à T_i sinon | 0 à T_i | 0 à T_i |
| 5. rendu complet | L_r | L_r | L_r | L_r |
| défaut visible | aucun | aucun | saccades quand R_i n'est pas un multiple de R_s | dépassements aux changements de direction |
| moyenne, 120 pas et 120 images par seconde (défaut), sans le rendu | 4,2 + d_s + 8,3 + 4,2 ms | 4,2 + 2 d_s + marge + ≈ 0 ms (verrouillé, α = 1) | 4,2 + d_s + 4,2 ms | idem |

À 120 pas et 120 images par seconde, avec un pas publié en 2 ms et la marge par défaut (1/16 de
pas, 0,52 ms) : `auto` ≈ 4,2 + 2 + 2,5 + 0 ≈ 8,7 ms avant le rendu, contre ≈ 4,2 + 2 + 8,3 + 4,2 ≈
18,7 ms pour l'interpolation à un pas de retard de la première passe, soit environ 10 ms plus tôt.
À 60 pas par seconde, la cadence que la passe précédente conseillait, `auto` donnait ≈ 8,3 + 2 + 3
≈ 13,3 ms : 120 pas par seconde retirent environ 4,6 ms, surtout sur l'attente de la frontière
(T_s/2). Ces chiffres sont des sommes de termes, pas des mesures ; d_s lui-même est mesuré.

**Face à Unreal, d'après la spec** (`core-boucle-de-frame.md`, sections 4 et 6, CL-9 ; rien n'est
mesuré) : les entrées sont pompées au début de la frame (attente moyenne d'une demi-frame), la
caméra est mise à jour à la fin du tick du monde, le rendu de cette frame se fait pendant que le jeu
calcule la suivante (le jeu peut avoir une frame d'avance sur le rendu), et la soumission au GPU
peut avoir deux frames de recouvrement dans le mode par défaut ; la spec conclut à une latence
d'entrée de plus d'une frame, non mesurée. Unreal n'a pas le pas de retard de l'interpolation, mais
il a ces frames de recouvrement ; ce design n'en ajoute aucune côté simulation (les étages se
recouvrent sans que l'image attende une frame de plus).

**Ce que le joueur pilote ne paie pas le pas fixe.** Trois moyens, du plus général au plus ciblé :

1. **le verrouillage de phase** (§3.9) : quand les cadences s'accordent, le pas qui lit l'entrée
   part juste avant l'image qui le montre ;
2. **le mode `latest`**, choisi par `auto` quand les pas sont au moins aussi fréquents que les
   images et verrouillés : aucun retard d'interpolation ; à 120 pas par seconde, c'est le cas
   de tout écran à 60 ou 120 Hz ;
3. **la présentation tardive** (`LatePresentation`), plus que la caméra : le jeu marque les entités
   que le joueur pilote (son personnage, l'arme qu'il tient, un objet qu'il traîne). Au début de
   chaque image, l'étage de sortie appelle une fonction **d'affichage seulement**, écrite par le
   jeu (P7), qui reçoit le dernier état publié et les entrées arrivées depuis la dernière frontière,
   et rend la transformation affichée. La simulation reste seule à décider (pas fixe, rejeu
   exact) ; l'écart entre ce qui est montré et ce que le pas suivant calcule se résorbe en
   `frame.late.blend_ticks` pas (par défaut `auto` : 33 ms, `frame.late.blend_span_ms`, convertis en
   pas à la cadence de la piste, DEC-224 ; §3.14). Pour ces entités, les étapes 1 à 3 disparaissent : il reste
   l'attente du début de l'image et le rendu. La caméra en est le premier cas (T-LAT-3).

**Comment on marque, comment on lit (règle n°3).** Les deux ensembles que l'étage de sortie
traite à part sont des **commutateurs** de l'ECS (un bit par ligne, `ecs.md` §3.5), déclarés par
`t3dd_frame` : `LatePresented` (présentation tardive) et `CpuInterpolated` (l'ensemble que
l'interpolateur du processeur suit, §3.9). Basculer un commutateur ne déplace aucune entité. Un
système les bascule par une écriture ; un agent ou un terminal par les commandes de l'ECS,
sans commande de plus ici : `component.enable` / `component.disable` (`type` = `LatePresented` ou
`CpuInterpolated`, `entity` ou un filtre `with`) pour changer l'ensemble, `entity.list` avec
`with` et `enabled` pour le lire, `component.describe` pour le décrire. Basculer l'un de ces commutateurs
marque la ligne à la version du nœud, et un basculement qui ne change rien ne marque rien
(confirmé par `ecs.md` §3.5, §3.7, `15dd586`) : une ligne qui bascule est donc publiée au pas par
le filtre de l'extraction (§3.9), même immobile, avec un bit d'entrée ou de sortie
d'ensemble dans les drapeaux de son enregistrement ; l'étage de sortie tient ses ensembles à jour
à partir de ces seuls enregistrements, en temps proportionnel aux bascules. `frame.status` donne
la taille de chaque ensemble. Défaut d'un projet : la caméra active porte `LatePresented`.

**Ce qui tranchera, en P2.** Depuis la seconde passe (étude `etude-affichage-latence.md` §7) : D se
mesure à partir de l'horloge de présentation (`PresentationClock`, §3.16), sur les vraies heures
d'affichage et de fin GPU, et non plus sur la sortie d'essai ; **l'entrée est datée par le système**,
pas au moment où le moteur la lit ; l'interface de la présentation tardive reçoit en plus **l'heure
d'affichage visée** de l'image (`LatePresentation::present`, §4). `presentation.md` définit le protocole de C-7 (marqueurs du moteur :
horodatage de l'entrée par le système, horodatage de la présentation) et le banc
`bench/latence`. Seuil proposé : **sur la même scène et à la même cadence d'images, latence
médiane et p99 de l'entrée au premier effet visible plus faibles que celles d'Unreal**, pour la
caméra et pour le personnage du joueur, avec les réglages par défaut. Si le seuil est manqué,
l'ordre des remèdes est écrit : marge de D, puis présentation tardive par défaut pour le
personnage. La cadence par défaut des pas n'est plus un remède : elle est déjà de 120 (DEC-116) ;
un projet peut la monter encore, à ses frais de calcul.

**Ce que P1 fige, ce qu'il ne fige pas.** Figé : le pas dû au début de son intervalle, la mesure de
D, le mode `auto` et ses quatre cas, le format de publication, l'interface de la présentation
tardive (un canal de l'emplacement que la sortie remplit avant d'interpoler), la cadence par
défaut des pas (120, décidée par le mainteneur, DEC-116 ; réglable). Non figé : la marge de D,
les entités en présentation tardive par défaut, la place des entrées par rapport au nœud de
frontière ; P2 les tranche par la mesure.

### 3.13 Ce que P1 livre et mesure, ce qui est prévu pour P2

| | P1 livre et mesure sur `examples/p1-simulation` | P2 (`presentation.md`, `gpu.md`), P3 (`renderer.md`) |
|---|---|---|
| étages | la simulation et un **étage de sortie d'essai** à `frame.output.rate_hz` : il applique les emplacements, interpole sur le processeur l'ensemble inscrit et calcule une empreinte, comme le ferait la préparation d'une image ; `auto` y joue avec cette cadence | la préparation réelle, l'étage GPU, ses fins au port, la borne d'images en vol ; l'interpolation sur la carte graphique (P3) |
| cadence | pas en `realtime` ou `as_fast_as_possible` ; verrouillage de phase sur la sortie d'essai | cadence de l'écran, verrouillage sur l'instant de présentation, démarrage tardif d'une image |
| attente du conducteur | `ParkWaiter` ; depuis la seconde passe, `HelperSleepWaiter`, le repli sûr de Windows, écrit et testé par la CI (§3.16) | `ParkWaiter` sur un thread dédié (recommandé) ou la boucle d'événements du système ; sous Windows, l'attente à minuteur haute résolution réveillable, par la crate-frontière de la plateforme, dossier préparé ici (§10, DEC-154) ; **l'attente du système avant la lecture de l'entrée** (objet d'attente de DXGI, `present_wait`, lien d'affichage de Metal, bibliothèque de rythme d'Android) |
| entrées | aucune (des commandes) | lecture au plus tard, datation par numéro de pas au nœud 1, présentation tardive |
| mesures | C-2, C-5 côté CPU, recouvrement des étages, retard des pas sur leur échéance, D et ses images affamées, coût de la boucle, rejeu exact, extraction à 10³ … 10⁶ | P2 : C-5 côté GPU, C-6, C-7 face à Unreal, à la cadence par défaut de 120 pas par seconde (DEC-116) ; P3 : C-6 face à Unreal et C-10 sur CMP-1 (`bench/cmp-objets-dynamiques`) |

**Instrumentation (reçu de P0, DEC-093).** Dans un build instrumenté, le conducteur est le seul à
poser la marque de fin de frame du profileur : une par image quand un étage de sortie existe, une
par pas de la piste principale sinon, une marque nommée par piste pour les autres. Chaque lot,
chaque nœud exclusif et le cycle du conducteur ouvrent une zone. Les exceptions de DEC-093 valent
telles quelles ; les threads du client du profileur réveillent le processus pendant que la scène
dort : **C-5 se mesure sans instrumentation** (`05-criteres-chiffres.md`, règle 8).

### 3.14 Ce que le design ne suppose pas de la machine (DEC-105)

**Aucun défaut n'est une durée calculée à une cadence donnée ni un nombre de cœurs** : les bornes
de la boucle sont en pas, en fractions du pas, ou des règles sur `frame.sim.rate_hz` (§9). La
règle de forme, depuis DEC-116 : un **coût de calcul par pas** (budget de frontière, de service,
de projection) se dit en fraction du pas, et suit donc la cadence ; le **retard rattrapable**
avant l'abandon de temps, du temps réel perdu, se dit en durée, et ne bouge pas quand la cadence
change (§3.6). Les **fondus** de l'image (`frame.interpolation.blend_ticks`, `frame.late.blend_ticks`)
se disent aussi **en durée** depuis DEC-224 (question 5, option (a)) : un fondu est ce qu'une personne
voit passer dans le temps, il dure donc le même temps à l'écran à toute cadence. Les deux réglages
valent `auto`, déduit de `frame.interpolation.blend_span_ms` (67) et `frame.late.blend_span_ms` (33)
et de la cadence de la piste, arrondi à l'entier le plus proche, au moins 1 pas : 8 et 4 pas à 120
pas par seconde (rien ne change à la cadence par défaut), 4 et 2 à 60, 16 et 8 à 240 ; l'auteur peut
toujours poser un nombre de pas. Le code qui fond (`frame-L4`) lit un nombre de pas et ne change pas ;
la règle `auto` est à `frame-L6`. La fenêtre de mesure de D reste en pas, mesurée à plusieurs
cadences ; §9 dit sa durée à 120, et §13 ce qui reste à trancher par la mesure (TM-F5 pour la
valeur des fondus). La cadence des pas est un choix de gameplay, pas une donnée de la machine ;
la cadence de l'écran est lue (P2) et suivie (§3.9).

**La cadence n'est jamais baissée par le moteur.** Elle change ce que calcule la simulation (réglage
`simulation`) : le moteur ne la baisse pas de lui-même sur une machine qui ne tient pas 120 pas par
seconde. Il rattrape, puis abandonne du temps, et le dit (`frame.time_dropped`, `frame.status`) ;
c'est au projet (ou à une sortie, §13) de choisir une cadence plus basse.

**Sur une très petite machine** (un ou deux cœurs, un seul niveau ; la règle de `ordonnanceur.md` donne
alors un worker de frame et un worker de service, le conducteur à côté) :

- le cycle ne change pas : même nombre de réveils du conducteur par pas, mêmes lots ;
- le **recouvrement des étages devient logique, plus physique** : le lot de pas et le lot d'image
  tombent dans les files du même worker et s'exécutent l'un après l'autre ; aucun n'attend l'autre,
  ils se partagent le cœur. D s'allonge d'autant, mesuré, et l'image reste juste ;
- avec un seul worker de frame, le conducteur **enchaîne** le lot d'image derrière le lot de pas
  par `run_graph_after` quand les deux sont dus ensemble : un réveil de moins par image ;
- si le pas et l'image ne tiennent plus dans le pas nominal, le rattrapage puis l'abandon de temps
  s'appliquent, comptés et dits ; la simulation ralentit sur le temps réel au lieu de s'emballer.
  À 120 pas par seconde, le pas nominal n'a que 8,3 ms : une très petite machine y arrive plus tôt
  qu'à 60, et le moteur ne baisse pas la cadence pour autant (ci-dessus) ;
- **C-5 sans cœur libre** : une piste endormie ne lance rien, donc ses seuils en comptes tiennent
  tels quels (0 pas, 0 image, ≤ 1 réveil par seconde) ; quand le processeur est pris par d'autres
  programmes, les réveils du moteur restent ceux-là, seul leur délai grandit ;
- **quand le matériel change en marche** (mode basse consommation, cœurs retirés) : rien ici ne
  dépend du nombre de workers ; D suit la mesure ; l'ordonnanceur suit la topologie.

**Sur une machine de quatre cœurs d'un seul niveau** (la règle de `ordonnanceur.md` donne trois
workers de frame et un de service, le conducteur à côté, déclaré `Sleeping`) : c'est le cas
ordinaire en plus étroit. Le lot de pas et le lot d'image tournent en même temps sur des workers
différents ; un lot de service prend un worker de frame le temps de son budget, et les autres
pistes gardent les deux autres ; d_s et donc D s'allongent, mesurés. Rien ne change dans la
structure ni dans les défauts, qui sont en pas. Le banc `bench/frame-pipeline` passe aussi sous
ce profil (ordonnanceur réglé à trois workers de frame et un de service, §12).

**Sur un écran très rapide** (seconde passe, étude `etude-affichage-latence.md` §7) : la cadence de
l'écran suit l'écran, 240 ou 480 Hz, lue, sans plafond en dur (`frame.output.rate_hz` va jusqu'à
1 000, `frame.history.image_rate_ceiling_hz` jusqu'à 4 000) ; une image à 480 Hz dure 2,08 ms, et
l'attente du conducteur reste valable : elle règle l'heure de départ, sa précision se mesure et se
dit (§3.16) ; le banc `bench/frame-pipeline` a un cas à 480 Hz (sortie et pas, §12).

**Sur une très grosse machine** : plus de workers raccourcissent d_s et donc D ; rien d'autre ne
change. Le seul coût qui croît avec la population et pas avec les cœurs est la publication, bornée
aux entités qui ont bougé.

### 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136)

**La règle, et ce qu'elle donne pour la boucle.** Tout est pensé pour le multijoueur dès P1 ; un
jeu solo peut retirer les modules du réseau et du serveur et ne paie rien pour eux (DEC-136 et
sa précision du 2026-11-18). Pour ce design :

| Cas | Pistes, et leur rôle | Ce qui tourne en plus d'aujourd'hui |
|-----|----------------------|-------------------------------------|
| **jeu solo livré** (sans module réseau ni serveur) | une seule, `authority` | rien : ni seconde piste, ni copie, ni sérialisation, ni prédiction, ni anneau de retour en arrière ; les actions de jeu passent par la même porte, estampillées (`commandes.md` §3.16) |
| **serveur** (P9b) | une piste `authority` par canal, sans étage de sortie | rien de plus ici (une piste par monde, déjà) ; le transport et la réplication sont à P9 |
| **pistes appariées** (option `paired-tracks`) : hébergement par un joueur (P9 y ajoute le transport ; l'option est donc aussi celle d'un jeu livré qui héberge), test local, tests qui prouvent que solo et multijoueur s'accordent | une piste `authority` et **une** piste `mirror`, dans le même processus | le lien entre elles, ci-dessous |
| **client distant** (P9) | une piste `predicting` | la resimulation (option `rollback`), ci-dessous ; l'état reçu est à P9 |

Les quatre rôles d'une piste (`TrackRole`, lot `frame-L1`) : `authority` (le monde qui fait foi),
`mirror` (une copie qui rejoue tout en marche liée avec son autorité : la forme de P1),
`predicting` (un monde qui prédit et se corrige : la forme de P9), `view` (aperçu, éditeur : pas
d'actions de jeu). `frame.status` dit le rôle de chaque piste.

**Un pas est une unité qu'on peut rejouer, sans effet au-dehors.** Le graphe du pas (§3.7) part
du monde et des actions datées du pas k, et rend le monde du pas k+1. Ce qu'il fait hors du monde
passe par quatre portes, et chacune dit ce qu'elle fait quand le pas est **rejoué** dans une
rafale de resimulation :

| Ce qui sort d'un pas | Pas ordinaire | Pas rejoué (rafale) |
|----------------------|---------------|---------------------|
| enveloppes des commandes (réponses aux appelants) | rendues | **aucune** : les actions rejouées viennent du journal des actions (`PlayLog`, `commandes.md` §3.16) et n'ont pas d'appelant |
| sujets d'événements (`command.applied`, `entity.created`…) | émis s'ils ont un abonné | **aucun** ; un seul `frame.resimulated {track, from, to, steps}` à la fin de la rafale |
| publication des transformations (nœud 9) | à chaque pas | **au dernier pas de la rafale seulement** : l'image n'a besoin que de l'état final |
| **effets datés** (son, particules, vibrations : P3, P6b) | rien de plus qu'une valeur : le pas est déjà celui du segment de publication (§3.6) ; **un jeu solo ne paie aucune clé** | sous l'option `rollback` seulement, chaque effet porte une **clé** stable (identité de l'entité, sorte, rang) et la marque `resimulated` ; l'étage de sortie tient, sur la fenêtre, le **registre des effets émis** (`EffectLedger`) : même clé, rien ; clé neuve, émise en retard si elle a moins de `frame.effects.late_max_ms`, sinon jetée et comptée ; clé émise puis disparue, un enregistrement d'annulation, que le consommateur traite (un son s'éteint en fondu, P6b). Un son rejoué douze fois est le défaut classique que l'étude relève : il n'arrive pas ici |

Le relevé des appels n'est écrit qu'à la première application ; le bilan d'un pas rejoué ne
décide pas du sommeil ; aucune entrée-sortie n'a lieu dans un pas, rejoué ou non (D13). Le code
d'un effet est écrit une fois : `EffectOutbox::emit(key, value)` ; sans l'option, la clé n'est
ni gardée ni envoyée (le paramètre est ignoré par la fonction en ligne).

**Les actions de jeu à la frontière** (accord avec `commandes.md` §3.16 : l'enveloppe et la
frontière du pas disent la même chose). Au nœud 1, une étape (a′), après les commandes des
systèmes et avant celles des surfaces : les actions de jeu dont le `target_tick` est ce pas,
dans l'ordre `(target_tick, player, source, seq)`, avec les contrôles de la porte (joueur,
doublon, quota, retard), hors du budget de la frontière. **Les entrées de P2** (étape (d)) ne
sont pas un second chemin : une touche, un geste ou un manche devient une action de jeu
estampillée (la table d'association du jeu, P2 et P7), qui suit l'étape (a′) comme toute autre
(DEC-132) ; l'entrée brute ne reste qu'à l'affichage (la caméra et ce que le jeu présente en
retard, §3.12 ; l'interface) et n'entre jamais dans la simulation.

**Deux pistes appariées, en marche liée** (option `paired-tracks`, lot `frame-L9`). **Une** piste
`mirror` est appariée à une piste `authority` du même processus (DEC-168, choix du mainteneur du
2026-11-18 sur la question posée par ce design). Pourquoi une seule en P1 : un
miroir qui rejoue tout en marche liée doit avoir, avant son pas k, les actions de tous les
joueurs pour ce pas ; avec deux miroirs, chacun devrait recevoir celles de l'autre avant de jouer,
c'est-à-dire de la réplication, qui est à P9 ; et chaque miroir devrait garder ses propres
numéros de joueurs, alors que le miroir et son autorité ont la même table. Plusieurs joueurs
locaux passent donc par le seul miroir (écran partagé : les joueurs 0 et 1 dans le même monde) ;
le test local à N joueurs de P9b emploie N pistes `predicting` reliées par le transport de P9.
Ce « un » n'est pas un réglage : c'est la forme de la paire (une autorité, un miroir), une
constante de format ; P9 lèvera la limite avec les pistes `predicting`, pas avec un nombre.

- **Naissance.** `frame.pairing.create {authority?}` prend une piste qui n'a encore joué aucun pas
  et qui est en pause — par défaut la piste principale, que la façade crée au démarrage comme en
  solo (`core.md` §3.12) — et lui adjoint, au nœud S2 de la frontière de cette piste, un miroir
  neuf : un monde neuf qui reçoit la `WorldSeed` de l'autorité (`ecs.md` §3.17 ; l'autorité
  garde la sienne, celle de son rang de création, donc la même qu'un monde solo), les réglages
  `simulation` de l'autorité **imposés** (`reglages.md` §3.17), le joueur 0. Le miroir devient
  la **piste principale** (celle que visent par défaut les commandes, `commandes.md` §3.15),
  comme chez un joueur qui héberge.
- **Les actions de jeu** du joueur local vont au miroir (sa liaison par défaut) ; son nœud 1
  réserve une place dans la `PairQueue` de l'autorité, applique l'action, puis la copie **avec
  son estampille entière** (même joueur, même source, même numéro, même pas visé ; l'origine
  devient `pair_copy`) : c'est un raccourci intérieur au processus, jamais une porte d'entrée
  (`commandes.md` §3.16). L'autorité refait les contrôles de l'étape (a′).
- **Ce qui change une paire hors des actions de jeu** suit une seule règle : **au même pas dans
  les deux mondes**. Les joueurs (`play.player.add`, `play.player.remove`, envoyées à l'une
  ou l'autre piste) : la couche de paire les date au premier pas qu'aucune des deux n'a
  commencé et les dépose dans la file datée de chacune, comme les valeurs imposées des réglages
  (test `pair_player_changes_apply_same_step`). Les liaisons ne sont pas dans le monde : rien à
  apparier. Les réglages `simulation` : imposés au même pas (`reglages.md` §3.17).
- **Un niveau se charge dans une paire en pause** (DEC-169). `scene.open {into: <piste>}` dans chacune
  (`scene.md` §3.18) ; mêmes document, mêmes identités, mêmes handles. Les deux chargements
  finissent quand ils finissent ; l'ordre n'importe pas **parce que la paire est en pause** :
  `frame.resume` sur une piste de la paire ne reprend la paire que si les empreintes par
  composant des deux mondes sont égales (`fingerprint_components`, `ecs.md` §3.17), sinon il
  rend `frame.pairing_out_of_step` avec les types qui diffèrent (la pause d'un groupe arrête
  ses pistes au même pas : un écart est un chargement pas fini dans l'une, qu'on attend, ou une
  vraie divergence). Ce contrôle tourne au nœud S2 du lot de service de l'autorité, les deux
  pistes en pause, donc sans lot en vol : les deux mondes lui sont prêtés en lecture, jamais
  sur le thread du conducteur ; il coûte un parcours des types des deux mondes, proportionnel à
  leur taille, une fois par reprise `[à mesurer : bench/session-solo, partie « accord »]` ; le
  niveau entre
  donc au pas 0 des deux mondes (test `pair_resumes_only_when_worlds_match`). Sur une paire en
  marche, `scene.open` vers l'une de ses pistes est refusé, et de même une édition dont le
  document est projeté vers elle (`scene.pair_running`, `scene.md` §3.18 ; tests
  `pair_load_refused_while_running`, `pair_edit_refused_while_running`), puisque rien ne ferait
  entrer le niveau ou l'édition au même pas dans les deux mondes : chaque piste applique un
  paquet de projection à son propre pas, et le miroir est en avance ; la commande qui le permettrait est à P9 (chargement daté :
  DEC-169, choix du mainteneur du 2026-11-18, qui sert aussi au joueur qui rejoint une partie en
  cours).
- **Marche liée.** Un lot part entier (jusqu'à J pas) : la règle se dit donc par lots, et en
  **pas**. **J est celui de l'autorité** (`frame.sim.max_ticks_per_job@<autorité>`, lu par le
  crochet à chaque décision, pour les deux pistes) ; la `PairQueue` est réservée à la naissance
  du miroir avec ce J : si on le monte en cours de partie, la file ne grandit pas, et une action
  qui n'y trouve plus de place est refusée avant d'être appliquée (`play.pair_queue_full`) —
  jamais une divergence ; on le change sur une paire en pause pour que la file suive (elle est
  alors réservée de nouveau). **Une seule horloge** : les pas dus de la paire sont ceux du
  miroir, la piste principale, celle du joueur ; l'autorité n'a pas de pas dus à elle, elle joue
  ce que le miroir a fini (règle (a)). Les réglages d'horloge de l'autorité (`frame.time_scale`,
  `frame.clock_mode`) reçoivent les valeurs du miroir, **imposées** par le même mécanisme que les
  réglages `simulation` (`impose`, `reglages.md` §3.17, posé par le crochet de réglages du nœud
  S1 quand une version du miroir est déposée) : les écrire sur l'autorité rend
  `setting.imposed_by_authority`, avec le miroir pour piste qui impose, au lieu de les brider en
  silence (REG-14) ; la cadence `frame.sim.rate_hz`, réglage
  `simulation`, est celle de l'autorité, imposée au miroir (`reglages.md` §3.17). Notons M le dernier pas fini du miroir, A celui de
  l'autorité, et l'avance M − A. Le crochet de piste de la paire (`TrackHook`, lot `frame-L2`)
  décide, avant chaque **lot de pas** de chacune des deux pistes (un lot de service n'est pas
  concerné, et un lot n'a jamais zéro pas) :
  - **(a) l'autorité** ne lance un lot que de pas que le miroir a déjà finis : au plus
    min(J, M − A, pas dus) pas ; si M = A, elle répond « pas encore » ;
  - **(b) le miroir** ne lance un lot que si l'avance reste bornée : au plus min(J, 2J − (M − A),
    pas dus) pas ; si M − A = 2J, il répond « pas encore ». L'avance ne dépasse donc jamais 2J
    pas, rattrapage compris, et c'est ce qui borne la `PairQueue` (`commandes.md` §9.4 : 2J + 1
    pas d'actions par voie) ;
  - **(c) « pas encore »** (`LotChoice::NotYet { wake_on }`) n'est pas un lot : le conducteur ne
    lance rien pour cette piste et **redemande au crochet à la fin de chaque lot de pas de
    l'autre piste** (`wake_on`) ; aucune attente ne s'accroche à un lot qui n'est pas lancé, et
    `run_graph_after` n'est pas employé ici.

  **Pourquoi la paire ne peut pas se bloquer.** Si l'autorité attend, c'est que M − A = 0 ; alors
  2J − (M − A) = 2J ≥ 1 et le miroir peut jouer, dès que des pas sont dus. Si le miroir attend,
  c'est que M − A = 2J ≥ 1 ; alors l'autorité a au moins un pas fini à jouer. Les deux ne peuvent
  donc jamais attendre en même temps, et chacune est réveillée par la fin d'un lot de l'autre.
  Compter en pas, et non en lots, est nécessaire : avec la règle « le lot n + 1 du miroir attend
  la fin du lot n − 1 de l'autorité », des lots d'un pas chez le miroir et un seul gros lot de
  rattrapage chez l'autorité laissent l'autorité sans pas à jouer pendant que le miroir attend
  un lot de l'autorité qui ne viendra pas. En solo, rien de cela : le conducteur lit un pointeur
  de crochet nul, par lot. Test `pair_lockstep_never_deadlocks` (§12). L'autorité applique
  donc chaque action à son pas visé (`late_by` = 0), et les mondes, mêmes systèmes, mêmes
  actions dans le même ordre, même graine, restent égaux : c'est ce que vérifie l'accord solo
  contre pistes appariées (§12). La marche liée coûte le parallélisme entre les pistes, accepté :
  elle ne sert qu'à l'hébergement local, au test et à la preuve, jamais au jeu solo livré.
- **Pause, pas à pas, reprise** (DEC-136 ; règle générale des groupes, lot `frame-L6`). En marche
  liée, le miroir est en avance. `frame.pause` sur une piste d'un groupe fixe un **pas d'arrêt
  commun** k : le plus avancé des pas déjà commencés dans le groupe (en général le pas en cours
  du lot du miroir). L'arrêt a lieu à la frontière qui suit le pas k : un lot du miroir en cours
  y est coupé (son graphe n'est pas réarmé au-delà de k) ; l'autorité, elle, joue jusqu'à k par la
  règle (a), qui ne la bloque pas puisque le miroir finit k ; puis chacune s'arrête ; la réponse
  attend que toutes soient arrêtées (`pending`), et le sujet `frame.paused` porte le pas commun.
  `frame.step {steps}` sur une piste d'un groupe en pause avance **tout le groupe** de `steps`
  pas, dans l'ordre de la marche liée, et rend le pas commun atteint ; il n'existe pas de pas à
  pas d'une seule piste d'un groupe. `frame.resume` reprend tout le groupe depuis le pas commun.
  Les pistes d'un groupe en pause sont donc toujours au même pas : si leurs empreintes
  diffèrent, c'est qu'un chargement n'est pas fini dans l'une (on peut réessayer quand il le
  sera) ou que les mondes ont divergé (les types qui diffèrent le disent). Test
  `pair_pause_step_resume_stays_matched` (§12).
- **Fin.** `frame.pairing.destroy` retire le miroir et rend la piste principale à l'autorité ;
  ce que le miroir avait de propre (rien, si la paire est restée égale) est perdu : commande
  destructrice (classe `destroy`, essai à blanc, confirmation, PIL-9).
- **Ce que P9 y branche, sans second chemin** : à la place de la copie typée, le format du fil et
  le simulateur de conditions (latence, pertes, gigue, à graine fixe), passés par la porte ; à la
  place du miroir en marche liée, une piste `predicting` qui se corrige par resimulation, et
  autant de clients que voulu. DEC-168 en fixe l'exigence : deux ordinateurs jouent ensemble
  sans serveur externe, en réseau local ou en connexion directe — l'un héberge (rôle `host`,
  `core.md` §3.12 : l'autorité de cette paire, et son transport ouvert à l'autre). L'étude conseille que la boucle locale passe par la même
  sérialisation que le réseau (`docs/references/etude-multijoueur.md`, « Le serveur : le
  créer ») : ce format est celui de P9 ; P1 n'en écrit pas un second (D12).

**La resimulation par rafales** (option `rollback`, lot `frame-L9`, pour une piste `predicting`).

**Une piste devient `predicting`** par `frame.resim.enable {track, scope?, window_ms?, dry_run?}`,
exécutée au lot de service de la piste : la session donne à la piste une fenêtre
(`ecs.rollback.window_ticks@<piste>`, par défaut celle que dérive `command.play.max_lead_ms`),
la piste prend le rôle `predicting`, et son journal des actions (le `PlayLog` de `commandes-L1`,
tenu par `frame-L9`) commence à ce pas, qui est le premier plancher. `frame.resim.disable`
rend la piste à son rôle d'avant et libère sa fenêtre. **Rendre une piste `predicting` ne change
rien à ce que fait le jeu** : le graphe du pas reste le même (le filtre des entités `Predicted`
ne s'y ajoute que dans un monde dont l'autorité est sur une autre machine, `ecs.md` §3.17.1) ;
seuls s'ajoutent la photo de chaque pas et le journal. `frame.resim.enable` est **refusée sur une
piste d'un groupe** (`frame.resim_in_group`) : un miroir qui prédit et se corrige est la forme
de P9, et une autorité qui reviendrait en arrière désaccorderait son miroir. En P1, c'est ainsi qu'un agent, un test
ou `bench/resimulation` obtient une piste qui prédit ; en P9, la connexion d'un client fait de
même. **La règle du journal** est la même pour tous : une piste `predicting` tient un journal sur
sa fenêtre, une piste d'un autre rôle n'en tient aucun ; `frame.resim.run` et
`frame.rollback.restore` ne valent que pour une piste `predicting` (`frame.no_rollback_window`
sinon). Ce qui revient en arrière est ce que le monde photographie, et c'est exactement ce que
la rafale rejoue ; **la portée** se choisit à `frame.resim.enable` (`ecs.md` §3.17.2) :

| Portée (`scope`) | Pour qui | Ce qui revient et se rejoue |
|------------------|----------|-----------------------------|
| `all` (défaut d'une piste dont l'autorité est locale, `Predicting { authority: None }` : rembobiner une partie, DEC-132) | une partie solo, un agent, un test | **toute entité qui porte un type `predicted`**, celles qui naîtront comprises, sans aucun bit par entité : ses types `predicted`, sa structure (naissances et destructions défaites), et les ressources `predicted` ; le graphe de resimulation fait tourner tous les systèmes `predicted`, sans filtre, sur toutes ces entités |
| `marked` (celle d'un client de P9, `Predicting { authority: Some(..) }` ; admise en P1 pour les tests et les agents qui la demandent) | un client qui prédit | les seules entités qui portent `Predicted` (commutateur basculé par `component.enable` et `component.disable`, `ecs.md` §9), leurs types `predicted` et leur structure ; la rafale ne voit qu'elles ; une entité non marquée n'est ni remise ni rejouée (test `resim_on_unmarked_track_is_identity`) |

En portée `all`, un retour est exact pour tout ce qui est `predicted` ; les types non prédits (le
rendu, l'interface, ce qui est local) ne reviennent pas et leurs systèmes ne sont pas rejoués,
puisque les rejouer sur un état non remis appliquerait deux fois leur effet. D'où **la règle de
la portée `all`**, qui sépare exactement ce qui est remis et rejoué de ce qui ne l'est pas
(`ecs.md` §3.17.2), lue sur les descripteurs des systèmes, sans rien coûter à un pas :

1. un système non `predicted` n'écrit aucun type `predicted`, ni en valeur ni en structure : un
   écrivain structurel (`DeferredWriter`) dit les types qu'il crée, ajoute ou retire et les
   entités qu'il peut détruire (`ecs.md` §3.8) ; celui qui ne les dit pas compte comme les
   touchant tous ;
2. un système `predicted` n'écrit que des types et ressources `predicted`, ou des sorties datées
   et dédoublonnées : un effet (`EffectOutbox`, son registre le dédouble), un sujet (aucun n'est
   émis pendant une rafale), une commande envoyée (rejouée par l'étape (a)) ;
3. une entité née d'un système `predicted` est suivie même si elle ne porte aucun type
   `predicted` (le journal de structure sait quel système l'a fait naître) : un retour la retire,
   la rafale la refait naître une fois.

La règle est vérifiée à `frame.resim.enable` **et à chaque compilation d'un graphe de la piste
tant qu'elle prédit** (un module allumé, un système ajouté) : le crochet de piste la reçoit
(`TrackHook::validate_graph`, `frame-L2`, appelé par `frame-L3` à la compilation, hors de la
frame) ; un graphe qui la viole n'est pas installé, et le changement qui l'a demandé est refusé
avec `frame.resim_unpredicted_writer`, qui nomme les systèmes et ce qu'ils touchent (on rend
d'abord la piste ordinaire par `frame.resim.disable`, ou on déclare les systèmes). Au point
d'application, dans un monde en portée `all` seulement, un enregistrement différé qui sort de ce
que son système a déclaré est refusé et compté : c'est le contrôle des enregistrements du nœud de
plan (`RecordCheck`, point d'accroche d'`ecs-L5`, lu une fois par application), que `ecs-L10`
branche (`ecs.md` §3.17.1). Un jeu qui veut
rembobiner sa partie déclare donc `predicted` ses types et ses systèmes de jeu ; il n'a rien à
marquer. Le coût n'existe qu'avec l'option `rollback` et sur une piste rendue `predicting`
(tests `rewind_all_scope_restores_births_and_deaths`, `resim_rejects_unpredicted_structural_writer`,
`resim_rejects_predicted_writer_of_local_type`, `resim_spawn_by_predicted_system_not_duplicated`,
`resim_check_reruns_on_recompile`, §12).

**Rembobiner en une commande** (DEC-132, PIL-6). Dans un build qui a l'option `rollback`, le
réglage de session `frame.rewind.from_start` (faux par défaut ; posé au lancement de l'hôte, par
`--set` ou par le profil de lancement, puisqu'il agit à la naissance de la piste principale) fait
naître la piste principale `predicting`,
portée `all`, dès le pas 0 : `frame.rollback.restore {tick}` suffit alors seul, pour tout pas de
la fenêtre. `frame.resim.enable` est **refusée** sur un monde où aucun type `predicted` n'est
inscrit (`frame.resim_nothing_to_track`, avec la page du manuel) : rien n'y reviendrait.
`frame.rollback.restore` rend ce qu'il a remis : entités, lignes, naissances défaites,
destructions rendues, ressources ; un retour qui n'a rien remis le dit (`restored: 0`). La
position monde revient avec le reste (`GlobalPlacement` est `predicted`, `ecs.md` §14, L7) :
après un retour sur une piste en pause, `entity.get` montre un `GlobalPlacement` qui découle du
`Placement` remis (test `rewind_keeps_world_position_coherent`). **On ne revient jamais avant un
chargement** : le plancher monte au pas de la dernière application d'un lot d'origine `Service`
(`BatchOrigin`, `ecs.md` §3.8 : ce qu'applique le nœud S4 d'un chargement de scène), parce que
l'état du service de scène, qui n'est pas dans le monde, ne reviendrait pas avec lui ; un retour
plus ancien rend `ecs.rollback_before_load`, avec le pas du chargement et le service (test
`rewind_before_load_refused`). Un lot du jeu (origine `World` : un préfabriqué, une vague
d'ennemis) ne fait rien monter : un retour le défait, la rafale le refait. Le
chargement daté de P9 (DEC-169) pourra revoir cette règle. La page
`docs/manual/rewind.md` (lot `frame-L9`) dit qu'un jeu se rembobine par ce qu'il déclare
`predicted`, que tout système qui écrit un type `predicted` doit l'être aussi (la physique de
P5 comprise, puisqu'elle écrit `Placement`), qu'on ne revient pas avant un chargement, et
qu'une partie éditée en direct ne se rembobine pas avant sa dernière édition (chaque paquet de
projection ou édition de la scène fait monter le plancher, `ecs.md` §3.17.2).

- La piste a un **troisième graphe**, le **graphe de resimulation**, compilé hors de la frame
  comme les deux autres (§3.4), **lié et installé par S6** comme le graphe de pas (aucune rafale
  n'est en vol : le monde de la piste est dans l'entrée du lot de service), ou **lié par S2** pour
  une piste qui naît `predicting`, puis installé par le conducteur au retour du lot avec ses deux
  autres graphes ; un changement du jeu de modules le recompile et S6 le remplace au même point
  de service que le graphe de pas. `frame.resim.enable` rend `pending` et **attend le point de
  service suivant** la compilation de ce graphe : la piste ne devient `predicting` qu'une fois son
  troisième graphe installé ; `disable` le retire au point de service suivant (amendement du
  2026-11-19, qui donne au troisième graphe son lieur et son installeur) ; graphe : nœud 1 qui ne prend que les actions du journal de la piste
  (`replay_logged_inputs`) et rejoue l'étape (a) des commandes des systèmes ; les seuls systèmes
  `predicted`, dont les requêtes ne voient, en portée `marked`, que les entités `Predicted`, et
  en portée `all` toutes les entités (`ecs.md` §3.17) ; **la phase `react` et son point
  d'application**, comme dans le graphe du pas : la propagation des placements y tourne
  (`#[system(predicted)]`, `ecs.md` §14, L7), si bien qu'au pas k + 1 rejoué les systèmes lisent
  la position monde de la fin du pas k rejoué, exactement comme au premier passage ; les autres
  points d'application ; les nœuds de photo ; le bilan, qui réarme sans décider du sommeil ; pas
  de nœud de lecture ; la publication au dernier pas seulement.
- **Après un retour, la publication est une téléportation.** La première publication qui suit
  une rafale ou un `frame.rollback.restore` met le bit de téléportation sur chaque entité dont
  une ligne a été remise (§3.9) : l'image saute au nouvel état, sans interpoler entre l'ancienne
  valeur et la nouvelle (test `rewind_publishes_a_teleport`).
- Un **lot de rafale** : son entrée possède le monde et la demande `{depuis N}` ; son premier
  nœud exclusif appelle `World::rollback_to(N)` et ramène l'horloge de la piste à N ; puis le
  graphe se réarme jusqu'au pas courant, sans repasser par le conducteur ; bande `Urgent`
  (`ordonnanceur.md` §3.22).
- **Budget** : `frame.resim.budget_permille` du pas nominal par rafale. Une rafale estimée plus
  longue (pas à rejouer × coût d'un pas rejoué, appris sur cette machine) est **étalée** sur
  plusieurs lots, la piste montrant entre-temps sa dernière publication (test
  `resim_spreads_over_lots`) ; le retard est compté (`frame.resim.spread`) ; au-delà de la
  fenêtre, le retour est refusé par le monde (`RollbackTooOld`) et P9 prend l'état complet.
  Cible à 120 pas par seconde : une rafale de 24 pas d'un ensemble prédit de 2 000 entités tient
  dans la moitié d'un pas, 4,2 ms `[à mesurer : bench/resimulation]`.
- Qui la déclenche : P9, quand l'état reçu diffère de la prédiction ; en P1, la commande
  `frame.resim.run` (tests, agent), sur une piste rendue `predicting` — et le test de base :
  revenir en arrière puis rejouer les mêmes actions redonne le même monde
  (`resim_without_change_is_identity`, §12).

**Rembobiner une partie** (option `rollback`, DEC-132 : une IA qui teste un jeu veut revenir en
arrière pour essayer autre chose). `frame.rollback.restore {track, tick}` ramène, dans un lot de
service de la piste, le monde au pas `tick` (`World::rollback_to`), **l'horloge** de la piste au
même pas (nouvelle ancre, comme à une reprise), et **le journal des actions** à ce pas (les
actions appliquées après sont perdues) ; les actions encore datées dans la table d'attente sont
gardées et s'appliqueront à leur pas. Tout ce que la piste a joué après `tick` est perdu : la
commande est **destructrice** (classe `destroy`, essai à blanc, relevée ; un agent l'obtient par
`--grant`, `commandes.md` §3.9.2). Dans un jeu solo, elle n'existe que dans un build qui a
l'option `rollback` (un build de développement), sur la piste principale rendue `predicting`
par `frame.resim.enable` ; un jeu solo livré ne l'a pas.

**Ce qui n'est pas ici, et où il ira.** Le **lissage des corrections** : l'état affiché est déjà
séparé de l'état simulé (l'image ne lit que la publication, §3.9) ; P9 y ajoutera un canal de
publication du décalage de correction, résorbé à l'étage de sortie par le même fondu que la
présentation tardive (`frame.late.blend_ticks`, §3.12). Le **délai d'entrée** qu'un client
choisit : un `target_tick` en avance, que la table des actions datées de `commandes.md` §3.16
sert déjà. L'**ajustement de l'horloge** du client par rapport au serveur : P9, par l'échelle de
temps (`frame.time_scale`, qui ne règle que l'heure de départ des pas, §3.3).

**La cadence de simulation n'est pas la cadence d'envoi.** Le gabarit du pas réserve une phase
`send`, après la publication : vide en P1, elle n'a aucun nœud (un module absent n'a pas de
nœud, §3.2) et ne coûte rien. P9 y placera son nœud d'envoi, qui ne joue que tous les k pas
(`net.send.rate_hz`, son réglage) en lisant les marques de ligne depuis son dernier envoi
(`ecs.md` §3.13) : un serveur peut simuler à 120 et envoyer à 30, sans rien changer ici.

**Tout le code des options vit dans `frame-L9`** (pour qu'aucun lot n'appelle ce qui naît après
lui). Les lots du socle de la boucle ne posent que des **points d'accroche génériques**, qui ne
savent rien des options et ne coûtent rien quand rien ne s'y branche :

| Lot | Point d'accroche | Coût sans rien de branché |
|-----|------------------|---------------------------|
| `frame-L1` | le rôle de la piste (`TrackRole`) ; le **groupe** d'une piste (`TrackGroup` : des pistes mises en pause et reprises ensemble, avec un contrôle facultatif avant la reprise) | un champ, vide |
| `frame-L2` | un **crochet de piste** (`TrackHook`) : avant de lancer un lot de pas, le conducteur lui demande quel graphe de la piste jouer et combien de pas au plus (`LotChoice::Run`), ou « pas encore » (`LotChoice::NotYet { wake_on }`), auquel cas il ne lance rien et redemande à la fin de chaque lot de pas de `wake_on` ; à chaque compilation d'un graphe de la piste, hors de la frame, `frame-L3` lui soumet les descripteurs du graphe (`validate_graph`), et un graphe refusé n'est pas installé ; une piste peut avoir plus de deux graphes | une comparaison à un pointeur nul par lot |
| `frame-L3` | des **variantes du gabarit**, choisies à la compilation du graphe (`StepVariant`) : une source des actions du nœud 1 (les surfaces, ou une source fournie), des nœuds parallèles placés à côté de la publication, un bilan qui ne décide pas du sommeil, une publication au seul dernier pas d'un lot ; un **crochet de frontière** (`BoundaryHook`) que le nœud 1 appelle avant d'appliquer une action de jeu (il peut la refuser : c'est là que la `PairQueue` réserve sa place), après l'avoir appliquée (copie vers l'autorité, journal des actions), et pour une commande qui change les joueurs d'un monde (la paire la date dans les deux files) ; un **crochet de réglages** au nœud S1 (`SettingsFanout`), appelé quand S1 dépose une version pour la piste (la paire y impose les mêmes valeurs au miroir, au même pas, par `impose` de `reglages.md`) | rien dans un pas : le graphe ordinaire est celui d'aujourd'hui ; une lecture d'un `Option` par action et par version déposée |
| `frame-L6` | `frame.pause` fixe un pas d'arrêt commun au groupe (le plus avancé des pas commencés), chaque piste joue jusqu'à lui ; `frame.step` avance tout le groupe ; `frame.resume` reprend tout le groupe depuis le pas commun, après son contrôle (`frame.pairing_out_of_step` s'il refuse) ; `frame.status` dit le rôle et le groupe | un groupe d'une piste : aujourd'hui |

`frame-L9` y branche, sans toucher les fichiers de ces lots, la marche liée (un `TrackHook`), la
copie des actions et le journal (un `BoundaryHook`), les joueurs au même pas (le même), les
valeurs imposées (un `SettingsFanout`), la reprise de la paire et son contrôle d'empreintes (un
`TrackGroup`), les rafales (un `TrackHook` et une `StepVariant`), les nœuds de photo d'`ecs.md`
et le registre des effets ; il possède aussi `EffectOutbox` et ses deux formes, et il **tient le
`PlayLog` de `commandes-L1`** (le type est à `commandes-L1`, ses instances à `frame-L9`).

**Ce que cela coûte, et à qui.** Le jeu solo : rien (ni l'option `paired-tracks`, ni l'option
`rollback`, ni clé d'effet) ; une comparaison de pas par action à la frontière, comptée avec la
porte (`commandes.md` §3.16) ; `bench/session-solo` le vérifie `[à mesurer]`. Le serveur : rien de
plus qu'une piste par canal. L'hôte apparié : le miroir, la copie des actions, la marche
liée. Le client : la photo de chaque pas (`ecs.md` §3.17) et les rafales.

**Ce qui reste à P9 et P9b.** Le transport, le format du fil, le simulateur de réseau, la
correction des clients distants, l'ajustement de l'horloge du client, le lissage des
corrections, le nœud d'envoi, les identités provisoires (P9) ; le programme serveur sans fenêtre,
les canaux comme pistes d'un même processus et leur cycle de vie, le test local à N joueurs
(P9b). Tous se branchent sur les rôles, la phase `send`, le graphe de resimulation et la porte
unique de cette section.

### 3.16 Seconde passe : le temps du film, les horloges dirigées, plusieurs sorties, le rythme par plateforme, les familles à budget, le débogage

Ce que la seconde passe d'amendement (2026-11-18) ajoute à la boucle : DEC-181 et l'étude
`etude-usages-hors-jeu.md` §9.3 ; l'étude verrouillée `etude-p1-ordonnanceur-frame.md` (§4, lots
de la boucle) et DEC-154 ; l'étude `etude-affichage-latence.md` §7 ; DEC-173 ; les études des PNJ,
de la physique, de l'animation, du débogage et du son ; la règle d'or (DEC-142, DEC-148).

**1. La cadence rationnelle (DEC-181).** `frame.sim.rate_hz` et `frame.output.rate_hz` prennent
une `Rate` (`core.md` §3.13) : `120` comme avant, ou `24000/1001`, `30000/1001`, `60000/1001` pour la
télévision et le film. La formule de l'instant d'un pas (§3.3) reste exacte et de même coût ; la
seule différence est un `den` qui n'est plus toujours 1. Sans cela, une séquence à 30 images par
seconde jouée contre une vidéo à 29,97 dérive d'environ 108 images par heure. Le reste suit sans
changer de forme : `SimStep` se calcule depuis la `Rate` ; les défauts `auto` qui lisent la cadence
(`max_ticks_per_job`) prennent sa valeur exacte ; le relevé d'un rejeu écrit la `Rate`. Banc
préparatoire **`prep-temps-rationnel`** (avec `core.md`), test `rational_rate_never_drifts`.

**2. Le mode image par image, `lockstep` (DEC-181).** Pour rendre un film, une ferme de calcul ou
une capture, chaque image doit être la même à chaque lancement, quel que soit le temps qu'elle a mis
à se calculer. En `lockstep` : le conducteur joue **N pas par image** (`frame.lockstep.substeps`),
puis lance l'image, puis **attend la fin de l'étage de sortie** (en P1, l'étage d'essai ; en P2, la
fin GPU rapportée) avant de jouer les pas suivants. Rien n'est sauté, rien n'est rattrapé, aucun
temps n'est abandonné ; D n'est pas mesuré et l'instant de l'image k est **exact** : la fin du pas
N·k, α = 1. La sortie est une **fonction pure du numéro d'image** : ni l'horloge, ni le nombre de
workers, ni la durée d'une image n'y entrent. Pour que N soit entier, la cadence de la piste vaut
**N fois la cadence de la sortie** pendant ce mode (`auto` : l'entier le plus proche du rapport entre
la cadence du projet et celle de la sortie, au moins 1 ; une sortie à 24000/1001 avec un projet à
120 donne 5 pas par image, soit une piste à 120000/1001) ; la cadence imposée se lit dans
`frame.status` et s'écrit au relevé. Le mode exige un étage de sortie (`frame.lockstep_needs_output`
sinon). Une image qui demande plusieurs instants, pour le flou de mouvement d'un obturateur, les
prend aux fins des pas qu'elle couvre (point 4). **Le délai entre la fin de l'étage de sortie et le pas
suivant n'a pas de budget, il se publie** (`frame.status`, `prep-image-par-image`) : ce mode sert au
rendu hors temps réel, où l'exactitude passe avant la cadence (recommandation de la fiche, retenue).
Banc préparatoire **`prep-image-par-image`**
(étude, B2 ; fiche écrite, banc pas écrit), test `lockstep_output_is_a_function_of_image_number`.
**À trancher par la mesure (TM-F3, §13)** : *défaut* : le cycle `lockstep` tel qu'il est écrit ici,
codé par `frame-L2` sans attendre le banc (DEC-223) ; *banc* : `prep-image-par-image` ; *règle* : une
vérification, non une comparaison : empreintes identiques au bit près, aucune image sautée, aucun temps
abandonné, aucun instant d'obturateur sans ses deux états ; un seul écart est un défaut de la forme du
cycle, corrigé par amendement ; le délai et la mémoire gardée sont publiés sans seuil. Le test
`lockstep_output_is_a_function_of_image_number` (`frame-L7`) prouve déjà le conducteur réel.

**3. L'horloge dirigée de l'extérieur, `external` (DEC-181, étude du son).** Une carte de
synchronisation (genlock), un code temporel de diffusion, une horloge de réseau de précision, le
runtime d'un casque (qui donne l'heure d'affichage prévue de chaque image) ou l'**horloge du son**
peuvent dire quand une image ou un pas est dû. Une seule porte pour tous : le trait
`ExternalClockSource`, rempli par un module, qui tourne sur un **fil « périphérique »** de
l'ordonnanceur (`ordonnanceur.md` §3.23, point 6, classe `peripheral_clock`) et pousse chaque
battement (`ExternalTick` : l'instant monotone, et s'il les connaît, le numéro d'image, le code
temporel, une `WallTime`, l'heure d'affichage prévue) dans un anneau à un producteur, puis réveille
le conducteur. **Le format du code temporel vient de la source qui le porte** :
`ExternalClockSource::timecode_format` (la cadence et les images sautées, `TimecodeFormat` de
`core.md` §3.13) se lit une fois, à l'inscription, et s'écrit au relevé ; le `Timecode` d'un
`ExternalTick` se lit dans le format de l'`ExternalClockSource` qui l'émet. C'est la même règle que la
date de commande de `commandes.md` (`Timecode { source: TimeBaseName, at, format }`, le format venant de
la source nommée) : la source s'inscrit comme base de temps sous son nom (`TimeBase::name`), et son
`TimeBase::timecode_format` rend ce même format. Un signal qui change de format (un code audio passé de 25 à 30 images) est une
perte de la source puis une nouvelle inscription, jamais un changement en silence. En `external`, le conducteur ne lit plus l'heure pour décider : l'ancre réelle de la
piste suit les battements (§3.3), les pas dus jusqu'au battement partent, et l'image part au
battement. **Perdre la source n'arrête rien** : sans battement pendant `frame.clock.external_timeout`
(une durée dérivée de la cadence de la source), la piste repasse en `realtime`, `frame.clock_source_lost`
est émis et `frame.status` le dit ; elle reprend la source à son retour (`frame.clock_source_restored`).
En P1, seule une source d'essai existe, poussée par les tests ; les autres viennent avec leurs
appareils (P2, P9c), **bloquées et visibles là où le matériel manque** (DEC-142). **L'horloge du
son** (étude `etude-audio.md` §4) passe par la même porte : un jeu de rythme ou un montage peut faire
diriger la boucle par elle ; dans un jeu ordinaire, elle ne dirige rien, et le module du son (P6b)
**corrige la dérive entre l'horloge du son et celle des images sur le début des sons** (il avance ou
retarde le départ d'un son), **jamais en rééchantillonnant la sortie en jeu** (banc B-AUD-10 de
l'étude). Une source qui porte un code temporel **s'inscrit aussi comme base de temps** (`TimeBase`, le trait de
`commandes.md` §3.16) : une commande datée sur le code temporel d'une séquence ou d'un plateau est
appliquée au pas où ce code tombe, le dernier pas qui commence au plus à son instant (`tick_at`, par
`Rate::index_at_ns` de `core.md` §3.13 ; §3.3). Tests : `external_clock_drives_steps`,
`clock_source_loss_falls_back_visibly`, `timecode_source_is_a_time_base`.

**4. L'extraction à un instant donné, et plusieurs instants par image (DEC-181).** L'interpolation
(§3.9) prend un **instant** exact en entrée (`CpuInterpolation::sample_at`, un `SimInstant`, ou un
`RationalTime` d'une séquence converti exactement), pas seulement α et « le dernier état » ; et une
image peut en demander plusieurs (`sample_many`, pour l'obturateur d'une caméra de cinéma ou la
profondeur de champ par accumulation). L'instant doit tomber entre deux états publiés : en
`lockstep`, la publication de **chaque** pas d'une image est gardée (l'index des segments par pas,
§3.6), donc chaque instant de l'obturateur a ses deux états voisins ; ailleurs, un instant hors des
états gardés est refusé (`frame.instant_not_kept`), jamais deviné. P3 reçoit de même une liste
d'instants pour la carte graphique. **Plusieurs vues** (deux yeux d'un casque, les tuiles d'un mur
d'images) ne relisent pas le monde : l'extraction le lit **une fois par pas**, et chaque vue rend ses
positions relatives à sa caméra à partir de la même publication (le contrat de vue d'`ecs.md`). Test :
`publish_reads_world_once_for_n_views`. Tests : `sample_at_instant_is_exact_between_steps`,
`shutter_instants_use_kept_steps`.

**5. Plusieurs étages de sortie (DEC-181).** Un écran à 120 Hz, un mur d'images à 60, un casque à
90, un flux vidéo à 24 : `FrameConductor::add_output_stage(name, stage)` remplace l'étage unique ;
chaque étage a sa cadence, son D, son cas `auto`, son état. Ses réglages prennent la **portée
`output`** de `reglages.md` : l'adresse `nom@output:<étage>` (`frame.output.rate_hz@output:wall`), et
l'étage principal `main` se lit sans adresse ; un étage applique la version de réglages de sa
portée au début de chaque image. Le verrouillage de phase (§3.9) ne se fait
que sur un étage, le **maître de phase** (`frame.output.phase_master`, réglage de portée `global` qui
contient un nom d'étage, `main` par défaut ; un nom qui ne désigne aucun étage vivant fait prendre
`main`, et `frame.status` le dit avec le sujet `frame.phase_master_fallback`) ; les autres
interpolent. La période visée donnée à l'ordonnanceur est la plus courte des étages actifs. En P1,
l'étage d'essai peut être pris deux fois, à deux cadences. Test : `two_output_stages_keep_their_rates`.

**6. Le rythme des images, par plateforme (T-LAT-8, T-CPU-21, DEC-154 ; étude
`etude-affichage-latence.md`).** Trois crochets, sans code de plateforme en P1, pour que P2
n'amende pas ce design :
- **`PresentationClock`** (§3.9, §4) : cadence et plage, heure d'affichage visée, fin GPU de l'image
  précédente, heure réelle rapportée, génération d'images en marche ou non, image prête qui peut
  partir tout de suite (`may_follow_sim`). D se mesure sur elle en P2 ; en P1, l'étage d'essai en
  donne une simulée.
- **`PacingMarkers`** : des marqueurs posés **toujours**, même éteints (un test de pointeur nul),
  au début et à la fin de la simulation, de la préparation du rendu et à la présentation ; les outils
  de faible latence des fabricants (module `vendor_latency`, P2, par le pilote seulement, DEC-156)
  et notre propre pilote de rythme s'y branchent. Réglages `frame.pacing.markers` et
  `frame.pacing.vendor_sleep` (`off`, `auto`).
- **Le cas `follow_sim`** du mode `auto` (§3.9).
Les écrans de 240 à 480 Hz sont lus, sans plafond en dur (§3.14).

**7. L'attente précise, par plateforme (T-CPU-17, DEC-154).** `ConductorWaiter` rend en plus **sa
précision mesurée** (retard p99 et p99,9 de ses réveils sur une fenêtre glissante), que
`frame.status` donne (`waiter_precision_is_reported`). Les chemins :

| Plateforme | Attente du conducteur | Repli | État |
|------------|-----------------------|-------|------|
| macOS, iOS, iPadOS | `ParkWaiter` : sémaphore de libdispatch, délai relatif (§3.5) | — | mesuré par `prep-frame-attente` (Q-W1) |
| Linux, Android | `ParkWaiter` : futex ; la marge de minuterie du thread du conducteur se règle (`frame.wait.timer_slack_ns`, posée par l'ordonnanceur, `AttachedThread::set_timer_slack`, `rustix`, sûre) | marge du système | conçu ; partie Linux de `prep-frame-attente` (B1) écrite, jouée dès qu'une machine existe |
| Windows | **minuteur haute résolution réveillable** : un minuteur à haute résolution et un événement attendus ensemble ; appels `unsafe`, dans la crate-frontière de la plateforme de P2 (dossier ci-dessous, §10) | **`HelperSleepWaiter`**, écrit en P1, sûr : deux threads d'aide, créés par l'ordonnanceur (`spawn_dedicated`, déclarés `Sleeping`), dorment par `std::thread::sleep`, qui prend un minuteur à haute résolution depuis Windows 10 1803, et réveillent le conducteur par `unpark` ; le conducteur dort par `park()` sans délai. Deux threads par défaut (`frame.wait.helper_threads`), pour qu'une échéance avancée trouve toujours une aide libre ; un réveil de plus par échéance, mesuré | repli : conçu, compilé et testé par la CI de Windows ; minuteur réveillable : P2, B1 Windows |
| Web | la page rythme (P8b) | — | P8b |
| Xbox, PlayStation | celle du kit ; sous Xbox, à défaut, comme Windows (`helper_sleep`, puis le minuteur réveillable) | `ParkWaiter` | non vérifié |

Défaut : `frame.wait.method`, dérivé du système (une seule règle, celle du §9) : `helper_sleep` sous
Windows et Xbox tant que la crate-frontière n'existe pas, `park` partout ailleurs. Règle de B1 (étude, §6) : si le retard p99 reste sous 250 µs sans
dérive, l'attente seule suffit ; sinon l'attente propre à la plateforme est obligatoire. **Sous Linux
et Android, cette attente propre** est `FutexDeadlineWaiter` : une attente sur futex avec **échéance
absolue** sur l'horloge monotone (`FUTEX_WAIT_BITSET`, dont le délai est absolu et mesuré sur
`CLOCK_MONOTONIC`, https://man7.org/linux/man-pages/man2/futex.2.html), réveillable par un
`futex::wake`, par `rustix::thread::futex::wait_bitset` (fonction sûre, rustix 1.1.6, docs.rs lu le
2026-11-18), avec la marge de minuterie du thread du conducteur à sa plus petite valeur ; ni `unsafe`
ni thread de plus ; écrite en P1 à côté de `ParkWaiter`, prise seulement si B1 Linux le demande.
**La marge de minuterie se lit avec DEC-130** : la valeur de `frame.wait.timer_slack_ns` qui gagne
au-delà du bruit, sans coût d'énergie au-delà du bruit (B8), devient le défaut de la plateforme
(recommandation de la fiche, retenue). **Qui vérifie que les parties Windows et Linux se compilent
avant qu'une machine existe** : la CI, à chaque porte, compile et teste la crate sous `windows-latest`
et `ubuntu-latest` (`.github/workflows/ci.yml`, matrice des trois systèmes) ; entre deux portes,
l'implémenteur de `frame-L2` fait une vérification croisée sans édition de liens
(`cargo check --target` pour une cible Windows et une cible Linux, sur `t3dd_frame` et
`t3dd_tasks` seulement) et retire les cibles ensuite (DEC-131) : la recommandation de la fiche,
retenue.

**8. Le temps de la carte graphique dans le budget de la boucle (DEC-173 : la place en P1, le
répartiteur en P2).** La fin d'un lot d'image rapporte, quand elle la connaît, la durée GPU de
l'image (`ImageReport::gpu_ns`, `None` en P1). Le conducteur publie à chaque image une **charge**
(`FrameLoad { cpu_ns, gpu_ns, period_ns }`, une copie atomique par étage, lue sans verrou) ;
`frame.status` dit lequel des deux limite. Le répartiteur de P2 la lit pour déplacer le travail ; la
boucle elle-même ne change pas de règle : ses budgets restent des fractions du pas.

**9. Une famille de systèmes à cadence et à budget (études des PNJ, de la physique, de l'animation).**
Décision, perception et chemins des PNJ, recherche du « motion matching » rappelée 5 à 20 fois par
seconde, sous-pas de physique : des systèmes qui ne tournent pas à chaque pas, ou pas en entier. Ils
forment une **famille** (`SystemFamily`, déclarée par le module) qui a :
- un **nom** (`NameKey` de `core.md` §3.13). Un nom de famille est **un seul segment** en `snake_case`,
  sans point (`npc_decide`, jamais `npc.decide`) : il devient le segment `<famille>` de la seule clé de
  budget, `frame.family.<famille>.budget_permille` (§9) ; le nom est un `NameKey`, et la dérivation
  le vérifie **dès la compilation** : un nom qui contient un point ou une majuscule ne compile pas, avec un
  message qui cite `base.name_key_invalid` (`ecs.md` §3, attribut `family`, lot `ecs-L6`).
  Autres exemples : `npc_perceive`, `anim_match`, `physics_solve`. Un nom déjà pris par une autre famille
  refuse la déclaration du second module (`frame.family_duplicate`) ;
- une **cadence propre** (`FamilyCadence`) : à chaque pas (`EveryStep`), **plus lente** que le pas
  (« un pas sur n », `OneIn(n)`, ou une `Rate`), et une **phase** par entité tirée de sa graine pour
  étaler la charge, hors de sa cadence le nœud a un plan nul (une comparaison) ; ou **plus rapide**,
  **n sous-pas par pas** (`SubSteps(n)`, T-PHY-2 : les sous-pas de la physique, un par défaut) : le
  nœud de la famille joue n fois de suite dans le pas, chacun sur `dt / n`, dans le même ordre à chaque
  lancement ; `n` est un réglage du module (sa valeur, sa borne), lu à la frontière, et le relevé
  l'écrit quand il change ; les sous-pas par îlot de P5 sont l'affaire de la physique, à l'intérieur
  d'un sous-pas ;
- un **budget**, une fraction du pas, sous **un seul nom** de réglage : `frame.family.<famille>.budget_permille`
  (`<famille>` est le nom ci-dessus ; les réglages d'un domaine, `anim.*`, `npc.*`, `physics.*`, ne
  le redéclarent pas : le budget de l'IA est `frame.family.npc_decide.budget_permille`, jamais
  `npc.decide.budget`) ; son défaut est déclaré par le module avec la famille : de l'ordre d'une milliseconde par pas pour l'IA, DEC-171), traduit à chaque pas en un
  **quota d'unités de travail** (entités servies) par un petit régulateur qui lit la durée par unité des
  pas précédents. **Le quota d'un pas est relevé**, comme la durée d'un pas variable (§3.11) : le rejeu
  joue le même quota, donc le même monde, quelle que soit la vitesse de la machine. Une famille dont
  les systèmes sont prédits (la physique de jeu) ne mesure pas son quota chez le client : elle prend un
  compte fixe, ou celui que l'autorité a relevé (P9). Ce qui ne tient pas dans le quota est repris au
  pas suivant (un curseur dans le monde) ou passe à un niveau de détail plus simple (P6d) : **le pas ne
  ralentit jamais** (DEC-171).
- L'IA des PNJ est un **système d'autorité** qui écrit l'état ; ses ordres, eux, sont des commandes
  (DEC-136, DEC-172) : elle ne passe pas par la frontière des commandes, et un client ne la joue pas.
Les attributs de déclaration des systèmes sont à `ecs.md` ; le gabarit du pas (frame-L3) porte la porte
de cadence, les sous-pas et le quota. Tests : `family_cadence_spreads_by_phase`, `family_substeps_run_n_times`,
`family_never_slows_the_step`, `family_duplicate_refused` (`frame-L3`), `family_quota_is_recorded_and_replayed`
(`frame-L6`) ; le refus d'un nom hors grammaire, à la compilation, est testé à `ecs-L6`.

**10. Le débogage ne change jamais la simulation (DEC-144, étude `etude-debug.md` §4, point 6).**
- **Ce qu'un enregistrement contient**, écrit (§3.11) : la cadence et ses changements, la version du
  moteur, la graine et l'empreinte des réglages `simulation` de départ, chaque commande de jeu datée du
  pas et attribuée à un joueur, les commandes de débogage qui changent le monde, les quotas des
  familles (point 9), la durée des pas variables ; jamais l'image, ni les formes de débogage, ni le
  journal, qui se recalculent.
- **Une empreinte tous les M pas** au contrat du pas (`frame.fingerprint.every_ticks`), relevée,
  comparée au rejeu ; la photo du monde de DEC-136 a deux usages écrits : la prédiction et le retour
  dans le temps (P8).
- **Les tampons de débogage** (dessin, `core.md` §3.15) se publient par le même mécanisme qu'un canal
  de publication (§3.9) ; une forme porte son numéro de pas.
- **Le test** `debug_tools_change_nothing` : la même partie rejouée avec tous les outils de P1
  allumés (journal au niveau `trace`, durée par nœud, abonné à `frame.tick`, `frame.idle.verify`,
  `frame.pairing.compare`) donne les mêmes empreintes qu'éteints.

**11. Le son et les effets annulés (étude `etude-audio.md` §2.1 et §4).** `frame.effects.late_max_ms`
(100 ms) est **à mesurer en P6b** : d'après les seuils de la télévision que cite l'étude, un son en
retard sur l'image se remarque vers 125 ms (et 45 ms d'avance), une autre source dit 100 ms ; ces
seuils ne sont pas faits pour un tir de jeu, d'où une mesure d'écoute en P6b, qui baisse la valeur si
elle le demande. Un effet qu'une correction annule alors qu'il a commencé (un son lancé par la
prédiction) ne se coupe pas net, ce qui claque : il s'éteint sur `frame.effects.cancel_fade_ms`,
réglage de l'option `rollback`, que le module du son applique.

**12. Les chemins de la boucle, par plateforme (DEC-142, DEC-148).**

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-------------|-------------|-----|-------|------|
| attente précise du conducteur | point 7 : `helper_sleep`, puis le minuteur réveillable (P2) | comme Windows, non vérifié | point 7 : `park`, `futex_deadline` si B1 le demande | comme Linux | point 7 : `park` | comme macOS | celle du kit, non vérifié | la page rythme (P8b) | `ParkWaiter` | macOS mesuré ; le reste conçu |
| horloge de présentation | file d'images attendable de DXGI | par le kit, non vérifié | `present_timing`, sinon `present_wait` | chorégraphe et bibliothèque de rythme | lien d'affichage de Metal | lien d'affichage de Metal | celle du kit, non vérifié | horloge de la page | la cadence nominale de l'écran, sans heure visée | P2 ; en P1, simulée par l'étage d'essai |
| cadence variable, `follow_sim` | plage lue, présentation qui arrache permise | par le kit, non vérifié | plage par `present_timing` | plage par `present_timing` | intervalles minimal et maximal de l'écran | idem macOS | par le kit, non vérifié | — | interpolation avec D mesuré | P2 décide le défaut (B7) |
| outils de faible latence des fabricants | Reflex, Anti-Lag 2, XeLL par le pilote (P2) | celui du kit, non vérifié | extensions du pilote Vulkan | extensions du pilote Vulkan | — | — | celui du kit, non vérifié | — | notre pilote de rythme | crochets en P1 |
| voies de publication lues par la carte graphique | le fait lu : mémoire séparée, copie par pas ; partagée, écriture directe | le fait lu, non vérifié | idem Windows | idem Windows | le fait lu (partagée sur les puces d'Apple) | idem macOS | le fait lu, non vérifié | — | copie par pas | P2 lit le fait (§3.9) |
| horloge extérieure | carte de synchronisation, code temporel, PTP, casque (OpenXR) | non vérifié | idem Windows | casque (OpenXR) | code temporel ; casque d'Apple par sa propre interface | code temporel | casque du kit, non vérifié | — | `realtime`, dit | P1 : source d'essai ; le reste P2, P9c, bloqué sans matériel |
| conseil de performance | — | — | — | session de conseil (`ordonnanceur.md` §3.23) | — | — | celui du kit, non vérifié | — | aucun | conçu |
| écran de 240 à 480 Hz | lu | lu | lu | lu | lu | lu | lu | lu | — | banc à 480 Hz (§12) |

### 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant

Sources : les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels et du code de jeu (DEC-185 à DEC-206) ; T-MON-5, T-UI-2, T-AUD-4, T-AUD-14, T-EFX-25, T-JEU-5,
T-JEU-6, T-JEU-25. **P1 prévoit, il ne code pas les chantiers suivants** : chaque point dit le crochet
que la boucle offre, ce qui reste au chantier suivant, et ce qu'il coûte quand son module est absent.

**1. Une cellule entre au pas N, comme une commande (T-MON-5, DEC-169, DEC-195).** Le module du monde
(P6) annonce « la cellule X, à la version H, entre au pas N » par une **entrée datée** sur le pas
(`Tick(N)`), rangée dans la même file que les actions de jeu datées et appliquée au nœud 1, étape (a′)
(§3.7), dans l'ordre de sa clé. Le contenu d'autorité qu'elle fait naître est un lot d'origine
`BatchOrigin::Cell { cell, version }` (`ecs.md` §3.22.2 : fonction pure de l'empreinte de la cellule
et de son écart), appliqué au nœud 1 et **coupé par des comptes** (un nombre de lignes, jamais une
durée, donc la même coupe sur toute machine), qui **ne fait pas monter le plancher** du retour en arrière : un retour avant N défait la cellule, la
rafale la rejoue au pas N comme une commande datée. Le relevé du rejeu l'écrit comme toute entrée
datée. La présentation de la cellule (terrain visible, végétation, eau) n'entre pas dans le monde
simulé. P1 n'ajoute aucune étape : la file datée et l'étape (a′) existent ; ce que P6 apporte, ce sont
la commande, la clé de cellule et le contenu. Test `dated_cell_entry_replays_under_rewind`
(`frame-L9`, option `rollback`, avec un module témoin qui produit une cellule par une fonction pure) :
retour avant N, cellule défaite, rejouée à l'identique. Coût sans monde ouvert : aucun.

**2. L'étape « interface », après la simulation, à budget en temps (T-UI-2, T-UI-1).** Le graphe de
l'image gagne une étape **interface**, placée après la prise des emplacements publiés et avant la
préparation du rendu : elle fait tourner les systèmes du module `ui` sur l'arbre d'interface, qui vit
dans l'ECS **hors de la photo du monde** (`ecs.md`, T-UI-1 ; il n'est ni prédit, ni répliqué, ni
rembobiné : l'étape vit dans **un monde à part, hors de la photo**). Son budget est une fraction de la période de l'image (`frame.ui.budget_permille`) ; la mise
en forme du texte et la mise en page qui ne tiennent pas dans le budget partent en tâches de fond
(bande `Deferred`), leur résultat est pris à une image suivante, et l'image part avec l'interface
d'avant : **l'étape n'attend jamais**, elle le dit (`frame.ui_over_budget`, compté dans
`frame.status`). Ses arènes sont celles des workers, remises à zéro à la fin de l'étape (`core.md`
§3.16, point 3). Sans le module `ui`, l'étape n'a pas de nœud. Tests `ui_stage_absent_without_module`
et `ui_stage_never_waits_over_budget` (`frame-L4`).

**3. L'horloge des effets, un service de la boucle (T-EFX-25, DEC-201).** Les effets ont **leur
propre pas fixe**, séparé du pas de jeu et de l'image : `EffectClock`, un accumulateur exact (en
`RationalTime`, sans dérive) avancé à chaque image de la durée affichée multipliée par son échelle,
qui rend le nombre de pas d'effets dus à la cadence `frame.effects.rate_hz`, et qui donne **l'âge d'un
effet** (le temps d'effet écoulé depuis sa naissance datée) : l'âge est **déduit**, jamais écrit dans le
monde ni dans une sauvegarde ; au plus
`frame.effects.max_steps_per_image` (au-delà, le temps est abandonné et dit). L'horloge offre la pause,
l'échelle, le saut d'une durée et le préchauffage (N secondes jouées avant la première image d'un
effet) ; la pause du jeu la suspend si `frame.effects.follow_game_pause` le dit. En `lockstep`, le
nombre de pas d'effets d'une image est une fonction exacte du numéro d'image (le rapport rationnel
entre les deux cadences) : le film garde des effets identiques à chaque lancement (DEC-201). La
simulation des effets elle-même, son nœud à deux versions et son budget de famille
(`frame.family.effects_sim.budget_permille`) sont à P6b (`ordonnanceur.md` §3.24, point 5). Un effet
annulé par une correction s'éteint sur `frame.effects.cancel_fade_ms` ; `frame.effects.late_max_ms`
reste à mesurer à l'écoute en P6b (§3.16, point 11 ; T-AUD-14). Tests `effect_clock_has_no_drift`,
`effect_clock_lockstep_is_a_function_of_image_number` (`frame-L4`). Sans le module `effects`, aucune
horloge n'existe.

**4. L'horloge du son, déjà une source extérieure (T-AUD-4).** C'est le point 3 du §3.16 : l'horloge du
périphérique fait foi, elle passe par `ExternalClockSource`, et la dérive avec l'horloge des images
se corrige sur le début des sons, jamais en rééchantillonnant en jeu. La durée d'un bloc en cadence
rationnelle (1602, 1601, 1602… à 30000/1001) se calcule par `Rate` (`core.md` §3.13). Rien de plus ici.

**5. L'échange du code de jeu, entre deux pas, dans le lot de service (T-JEU-5, T-JEU-6, DEC-203).** Le
rechargeur est à P7 et n'existe que sur le poste (module `code_reload`, jamais livré). La boucle lui
offre une **place** : un crochet du lot de service, `ServiceHook::CodeSwap`, pris entre deux pas,
quand aucun système ne tourne. Dans l'ordre : (a) la **photo de rechargement** des champs `saved`, par
le chemin « tout le bloc » d'`ecs.md` (même sans l'option `rollback`) ; (b) le remplacement du code par
le rechargeur ; (c) `stop` puis `declare`, `prepare` et `install` des modules touchés (`core.md` §3.16,
point 5) ; (d) la relecture des champs par le pas de migration de `scene.md` (le même que pour un
fichier) ; (e) la reprise. Les plafonds se disent **par rapport au pas** (T-JEU-5) : la pause entière, photo comprise, est plafonnée
par `frame.reload.max_pause_steps`, un nombre de pas nominaux, **le seul plafond** de la pause ; la photo
de rechargement (complète, option `full-photo` d'`ecs.md`, que `rollback` active) a en plus sa durée
maximale, une fraction du pas, `frame.reload.snapshot_max_permille`, que mesure `prep-etat-recharge`.
Au-delà de l'un ou de l'autre, le pas reprend en retard et le sujet `frame.reload_overran` le dit (avec
la partie qui a dépassé). Sans `code_reload`, le crochet est
vide : un test de pointeur nul par lot de service. Test `code_swap_hook_runs_between_steps` (`frame-L3`,
avec un rechargeur témoin qui arrête et réinstalle un module).

**6. La visée et la caméra relues au dernier instant (étude du code de jeu).** La caméra et la visée
se lisent sur la dernière entrée, juste avant la préparation du rendu, par le canal de présentation
tardive (§3.12, `LatePresented`) ; c'est ce que voit le joueur. La même lecture part vers la
simulation comme **intention de visée**, une commande datée sur le pas où tombe l'instant de l'image
affichée (le dernier pas qui commence au plus à cet instant, `tick_at`, §3.3) : le tir touche ce que le joueur visait, et le rejeu la retrouve. Test
`aim_intent_dated_to_the_shown_step` (`frame-L6`). Sans module d'entrées, rien n'est lu.

**7. Un seul format de test de jeu (T-JEU-25).** Le relevé du rejeu (§3.11) et les empreintes tous les
M pas (§3.16, point 10) **sont** ce format : un fichier de commandes datées et des empreintes d'état à
des points de contrôle. Ses quatre usages (non-régression d'une mécanique, preuve « solo = deux pistes
reliées », rejeu d'un bogue du terrain, fichier d'or d'une sauvegarde) n'ajoutent rien à la boucle ;
`code-de-jeu.md` (P7) en écrit l'outil.

**8. L'éditeur, un consommateur de la boucle (étude `etude-editeur.md` §5, DEC-207).** Chaque fenêtre de
l'éditeur est un **étage de sortie** à elle (§3.16, point 5), avec sa cadence, son verrouillage de phase
et ses réglages de portée `output` : **un rythme par fenêtre**. `frame.output.redraw = on_demand` fait
redessiner une fenêtre seulement quand quelque chose a changé ou qu'on le demande, et **aucune image ne
part au repos** (la règle du §3.10, étendue aux étages) ; `frame.output.background_rate_hz` ralentit une
fenêtre qui n'est pas au premier plan, si l'auteur le règle. **Aucun rythme de l'éditeur n'est en
dur** : ce sont les mêmes réglages qu'un jeu, avec d'autres valeurs dans le projet de l'éditeur.
« Jouer » lance un processus enfant (DEC-207) : sa boucle est celle d'un jeu, image par image ou au
pas ; l'éditeur ne simule rien. Tests `on_demand_output_draws_nothing_at_rest` et
`background_rate_applies_per_output` (`frame-L4`).

**9. Une image, à l'heure que donne l'hôte (DEC-211, DEC-215, T-WEB-4 ; les deux chemins de l'export
web).** **Chemin 2**, notre moteur dans le navigateur : c'est la page qui cadence : `requestAnimationFrame` appelle le moteur une fois par image,
avec son heure ; le moteur ne possède pas de boucle et le fil principal n'attend jamais
(`ordonnanceur.md` §3.24, point 6). **C'est une façon de conduire la boucle, pas une source d'horloge de
plus** : aucun fil de périphérique ne pousse de battement, rien n'attend un battement, et l'horloge
reste `realtime`. Le conducteur gagne un mode « conduit par l'hôte »
(`FrameConductor::run_one_image(host_time, display_at)`) : il joue les pas dus jusqu'à `host_time`, lit
les entrées que l'hôte vient de remettre (avant la simulation, au nœud 1), lance l'image, et **rend la
main** ; l'instant pris pour l'ancre est l'heure de l'hôte au lieu d'une lecture de l'horloge monotone,
et `display_at`, s'il est connu, nourrit `PresentationClock`. Le mode se choisit à la création du
conducteur (`ConductorDrive::Owned` : la boucle et son attente, comme aujourd'hui ; `ConductorDrive::Host`).
Test `host_driven_image_never_waits` (`frame-L2` : un hôte d'essai qui appelle à 60 Hz une piste à
120 pas par seconde : deux pas par image, zéro attente, aucun pas perdu). **Coût pour un jeu natif** :
un choix fait une fois à la création ; le cycle natif ne change pas.

**Chemin 1**, l'export par Trillion3D : l'hôte est **la boucle de Trillion3D**, qui appelle la logique
de jeu compilée en WebAssembly ; c'est le même mode, avec un autre appelant. Ce que P1 prépare pour lui :
le même point d'entrée `run_one_image(host_time, display_at)` ; la boucle de la simulation sans fil à
elle (`NoThreads`, `ordonnanceur.md` §3.24 point 6) ; l'entrée lue avant la simulation ; aucun appel à
l'horloge du système dans les crates que le module de jeu emploie (étape `web-target`,
`workspace.md` §15.18). **Ce qui reste à lire de Trillion3D est renvoyé à `export-web.md` (P8b)** : de
quelle heure sa boucle dispose (heure de la page, heure d'affichage visée ou non), à quelle cadence elle
appelle la logique de jeu (une fois par image ou au pas fixe de son propre moteur), et par quel canal
passent les entrées. La raison : ce sont des faits de Trillion3D, qui se lisent dans son code et
s'accordent à l'export (DEC-060), et le point d'entrée de P1 n'en dépend pas, puisqu'il prend une heure
et rend la main quel que soit l'appelant. Le test `host_driven_image_never_waits` vaut pour les deux
chemins : son hôte d'essai ne connaît ni la page ni Trillion3D.

**10. Ce qui coûte, module absent.** Rien des points 1 à 9 ne pose de nœud, d'horloge ni de réservation
sans le module qui s'en sert : l'étape d'interface sans `ui`, l'horloge des effets sans `effects`, le
crochet d'échange sans `code_reload`, la lecture de la visée sans entrées. Un jeu solo livré sans ces
modules a le même graphe qu'avant la troisième passe.

## 4. API publique

Esquisses. Les génériques publics se limitent aux canaux de publication et aux tampons de
commandes, qui sont des conteneurs (justification D14 de `core.md`).

```rust
// t3dd_frame — time
pub struct SimInstant(pub u64);
pub struct SimClock { pub tick: TickIndex, pub start: SimInstant, pub end: SimInstant } // changes every tick
pub struct SimStep { pub duration_ns: u64, pub seconds: f32, pub seconds_f64: f64 }     // nominal
pub enum StepMode { Fixed, Variable }
pub enum ClockMode { Realtime, AsFastAsPossible, Lockstep, External }   // Lockstep, External: second pass (§3.16)
pub fn tick_start(anchor: RateAnchor, tick: TickIndex) -> SimInstant;                  // exact integer arithmetic
pub fn tick_at(anchor: RateAnchor, at: SimInstant) -> TickIndex;                        // k0 + rate.index_at_ns(at - instant0): last tick starting at or before `at` (core.md §3.13)

// tracks
// TrackId(u16) lives in t3dd_base (core.md); its meaning and allocation are here
pub enum TrackState { Awake, Asleep { since: TickIndex, until: Option<TickIndex> }, Paused { at: TickIndex } }
pub struct TrackSpec { pub name: NameId, pub rate: Rate, pub step_mode: StepMode, pub paused: bool }   // rate: Rate since the second pass (DEC-181)

// conductor
pub trait ConductorWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause;    // early return on wake(); spurious allowed
    fn wake_handle(&self) -> WakeHandle;
}
pub struct ParkWaiter;
#[derive(Clone)] pub struct WakeHandle { /* the conductor's std::thread::Thread */ }
impl WakeHandle { pub fn wake(&self); pub fn to_waker(&self) -> std::task::Waker; } // lock-free, never allocates; the waker is handed to the journal by the facade
pub struct FrameCompletionPort { /* fixed-capacity lock-free queue + per-run notify flags + one RunEndHook slot per lot kind */ }
/// Called by FrameCompletionPort::finish on the worker, before deposit, when the outcome is not Done (frame-L2 holds the slot, frame-L3 writes the step lot's hook).
pub type RunEndHook = fn(input: &mut dyn RunInput, outcome: &RunOutcome);
// implements ordonnanceur.md's CompletionPort; registered once, owned shared by the scheduler (§13)

pub struct FrameConductor;
impl FrameConductor {
    pub fn new(settings: &FrameSettings, waiter: Box<dyn ConductorWaiter>, attached: AttachedThread) -> Result<Self, FrameError>;
    pub fn add_track(&mut self, spec: TrackSpec, world: World) -> Result<TrackId, FrameError>;   // grows the table (§3.4)
    pub fn set_output_stage(&mut self, stage: Box<dyn OutputStage>);
    pub fn run(&mut self, services: &mut dyn ServiceSource) -> Result<RunReport, FrameError>;  // returns at engine.stop
}

// the step graph template (§3.7)
pub enum PhaseName { Boundary, Simulate, React, Publish }
pub struct StepTemplate { /* phases, exclusive nodes, application points */ }
impl StepTemplate {
    pub fn assemble(self, target: &StepTarget<'_>, systems: &[StepSystem]) -> Result<StepGraph, FrameError>; // compiled without the world, then by the scheduler (amendment 12 point 60)
}

// service (§3.8): the facade hands over what a track's service lot needs
pub trait ServiceSource {
    fn pending(&self, track: TrackId) -> ServiceDemand;                // a few atomic loads
    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle; // moves RunningModules out
    fn give_back(&mut self, bundle: ServiceBundle);
}
pub struct ServiceBundle { /* returned worlds; served: owns the served modules (RunningModule), trimmed by the exclusive part of S5; compiled graphs waiting to be bound; reserved world ids of tracks being born */ }

// output stage (P1 test stage, P3 render preparation)
pub trait OutputStage: Send {
    fn image_due(&self, now: Nanos) -> Option<ImageRequest>;           // P2: target time, display cadence
    fn graph(&self) -> GraphSlot;
}
pub struct DisplayCadence { pub nominal_ns: u64, pub variable_range: Option<(u64, u64)> } // supplied by P2
// second pass (§3.16)
pub trait PresentationClock: Send {                                       // filled per platform by P2; simulated by the P1 test stage
    fn cadence(&self) -> DisplayCadence;  fn next_target(&self) -> Option<Nanos>;  fn last_gpu_end(&self) -> Option<Nanos>;
    fn last_presented(&self) -> Option<(FrameIndex, Nanos)>;  fn frame_generation(&self) -> bool;  fn may_follow_sim(&self) -> bool;
}
pub enum PacingMarker { SimStart, SimEnd, RenderPrepStart, RenderPrepEnd, Present }
pub trait PacingMarkers: Send { fn mark(&self, marker: PacingMarker, image: FrameIndex); }   // always called; empty in P1
pub struct ExternalTick { pub at: Nanos, pub image: Option<u64>, pub timecode: Option<Timecode>, pub wall: Option<WallTime>, pub display_at: Option<Nanos> }
// `timecode` is read in the format the source declares; a change of format is a loss then a new registration
pub trait ExternalClockSource: Send {                                     // runs on a Peripheral thread (ordonnanceur.md §3.23)
    fn kind(&self) -> ClockSourceKind;  fn cadence(&self) -> Rate;  fn timecode_format(&self) -> Option<TimecodeFormat>;
    fn run(&mut self, out: &mut SpscRing<ExternalTick>, wake: &WakeHandle, stop: &StopToken);
}
pub enum ClockSourceKind { Test, Genlock, Timecode, Ptp, XrRuntime, Audio }
pub struct WaitPrecision { pub p99_ns: u64, pub p999_ns: u64, pub method: WaitMethod }   // ConductorWaiter gains `fn precision(&self) -> WaitPrecision`
pub struct FutexDeadlineWaiter;                                          // Linux, Android: absolute monotonic deadline (rustix futex wait_bitset), taken if B1 asks
pub struct HelperSleepWaiter;                                             // safe Windows fallback: frame.wait.helper_threads helpers (2), std::thread::sleep + unpark
pub struct FrameLoad { pub cpu_ns: u64, pub gpu_ns: Option<u64>, pub period_ns: u64 }    // per output stage, per image (DEC-173)
pub struct OutputId(u16);  // FrameConductor gains `add_output_stage(&mut self, name: NameId, stage: Box<dyn OutputStage>) -> Result<OutputId, FrameError>`
pub struct SystemFamily { pub name: NameKey, pub cadence: FamilyCadence, pub default_budget_permille: u32, pub passes: Option<FamilyPasses> }  // declared by a module; the only budget
// setting is frame.family.<name>.budget_permille, whose default this field gives; quota recorded per step
pub enum FamilyCadence { EveryStep, OneIn(NonZeroU32), Rate(Rate), SubSteps(NonZeroU32) }   // SubSteps: n runs per step, dt / n each
pub struct StepQuota { /* system parameter: units allowed this step, recorded for replay */ }
// third pass (§3.17): hooks and services offered by the loop; each is absent, or a null pointer, without its module
pub trait CodeSwap: Send { fn has_pending(&self) -> bool; fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<Option<SwapReport>, FrameError>; }   // P7's reloader, between two steps; `has_pending` is one read, `swap` runs only when it said so (amendment 13 point 85)
pub enum ServiceHook { CodeSwap(Box<dyn CodeSwap>) }                    // FrameConductor gains `set_service_hook(&mut self, hook: Option<ServiceHook>)`
pub struct EffectClock { /* exact accumulator in RationalTime, scale, paused, rate: Rate */ }
impl EffectClock {
    pub fn advance(&mut self, shown: Nanos) -> u32;                     // effect steps due this image, at most frame.effects.max_steps_per_image
    pub fn pause(&mut self); pub fn resume(&mut self); pub fn set_scale(&mut self, scale: f32);
    pub fn skip(&mut self, by: RationalTime); pub fn prewarm(&mut self, span: RationalTime) -> u32;   // steps to run before the first image
}
pub enum ConductorDrive { Owned, Host }                                  // third pass: Host = the page calls run_one_image (§3.17 point 9)
// FrameConductor gains `run_one_image(&mut self, host_time: Nanos, display_at: Option<Nanos>) -> Result<ImageOutcome, FrameError>` (Host only; never waits)
pub struct InterfaceStage { /* image-graph node of the ui module: budget = frame.ui.budget_permille of the image period; never waits */ }

// slots and publication (§3.9)
#[repr(C, align(16))]
pub struct TransformRecord { pub instance: u32, pub flags: u32, pub position_high: [f32; 3], pub position_low: [f32; 3],
                             pub rotation: [f32; 4], pub scale: [f32; 3], _reserved: u32 }   // 64 bytes
pub struct FrameSlot { /* lanes: borrow-checked-at-run-time FrameBuffers; per-tick segment index; channels */ }
pub struct PublishChannel<T: Copy + Send + 'static> { /* typed handle, declared at a module's `declare` */ }

// interpolation
pub enum InterpolationMode { Auto, Interpolate, Latest, Extrapolate, FollowSim }   // FollowSim: second pass (T-CPU-21)
pub struct DisplayInstant { pub tau: SimInstant, pub fraction: f32 }  // the single number a GPU consumer needs
pub struct CpuInterpolation { /* SoA over a registered entity set: previous, last, last_end */ }
impl CpuInterpolation {
    pub fn apply(&mut self, slot: &FrameSlot);
    pub fn sample(&mut self, at: DisplayInstant, mode: InterpolationMode, out: &mut FrameBuffer<InterpolatedTransform>);
    pub fn sample_at(&mut self, at: SimInstant, out: &mut FrameBuffer<InterpolatedTransform>) -> Result<(), FrameError>;  // second pass: exact instant, refused if not kept
    pub fn sample_many(&mut self, at: &[SimInstant], out: &mut FrameBuffer<InterpolatedTransform>) -> Result<(), FrameError>;
}
pub trait LatePresentation: Send { fn present(&self, last: &Placement, inputs: &InputSinceBoundary, target_display: Nanos) -> Placement; } // P7 writes it; target_display: second pass

// systems
pub struct WakeAt { /* system parameter */ }
impl WakeAt {
    pub fn at(&mut self, tick: TickIndex);
    pub fn after(&mut self, ticks: u32);
    pub fn after_duration(&mut self, duration_ns: u64); // simulated time, turned into a tick by the current rate anchor (§3.10)
}
```

`World`, `Placement`, `GlobalPlacement`, `SystemNodes`, `ApplyNodeFactory`, `GraphSpec`,
`GraphSlot`, `AttachedThread` viennent de `ecs.md` et `ordonnanceur.md` ; `InputSinceBoundary` de P2.

Ajouts de DEC-136 (§3.15), esquisses :

```rust
// always present (generic hooks: no option code)
pub enum TrackRole { Authority, Mirror { authority: TrackId }, Predicting { authority: Option<TrackId> }, View }  // frame-L1
// TrackSpec gains: pub role: TrackRole ; PhaseName gains: Send (reserved, no node in P1)
/// frame-L1: tracks paused and resumed together; a check runs before resuming. Default: alone.
pub struct TrackGroup { pub tracks: InlineVec<TrackId, 2>, pub check: Option<Box<dyn GroupCheck>> }
pub trait GroupCheck: Send { fn may_resume(&self, worlds: &[&World]) -> Result<(), FrameError>; }
/// frame-L2: asked before each lot of the track when one is installed; none: one null-pointer test.
pub trait TrackHook: Send {
    fn next_lot(&mut self, track: TrackId) -> LotChoice;               // asked before each step lot
    fn validate_graph(&mut self, track: TrackId, graph: &GraphDescriptors) -> Result<(), FrameError>; // frame-L3, at each compile
}
pub enum LotChoice {
    Run { graph: GraphSlot, max_ticks: u32 },   // max_ticks >= 1, at most frame.sim.max_ticks_per_job
    NotYet { wake_on: TrackId },                // launch nothing; ask again when a step lot of `wake_on` ends
}
/// frame-L3: chosen when the graph is compiled, never per step.
pub struct StepVariant { pub actions: ActionSource, pub side_nodes: SideNodes,   // next to publication
                         pub sleep_decided: bool, pub publish: PublishPolicy }    // EveryStep | LastOfLot
/// frame-L3: called by node 1 around each game action, and for player changes; none: one Option read.
pub trait BoundaryHook: Send {
    fn before_input(&mut self, stamp: &PlayStamp, command: CommandId) -> Result<(), CommandError>;  // may refuse
    fn after_input(&mut self, stamp: &PlayStamp, command: CommandId, args: &dyn PlayArgs);
    fn player_change(&mut self, call: InvocationId, change: &PlayerChange) -> ChangeRoute;          // Here | DatedForGroup (the call answered pending); commandes.md amendment 34 point 1
}
/// frame-L3: called when node S1 deposits a settings version for the track.
pub trait SettingsFanout: Send { fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex); }
// BoundaryInput gains: pub play_limits: PlayLimits — command.play.* read from the track's applied version

// frame-L9 only
pub struct EffectOutbox<'w, T> { /* system parameter */ }
impl<T: Copy + Send + 'static> EffectOutbox<'_, T> { pub fn emit(&mut self, key: u64, value: T); } // key dropped without "rollback"
#[cfg(feature = "rollback")] pub struct EffectLedger { /* frame.effects.ledger_capacity keys, reserved when the track turns predicting */ }
#[cfg(feature = "rollback")]
impl EffectLedger { pub fn admit(&mut self, key: u64, tick: TickIndex, resimulated: bool, now: TickIndex) -> EffectVerdict; } // Emit | Skip | EmitLate | Drop
#[cfg(feature = "paired-tracks")]
pub struct TrackPair { pub authority: TrackId, pub mirror: TrackId }          // one mirror in P1 (§3.15)
#[cfg(feature = "rollback")]
pub struct ResimRequest { pub track: TrackId, pub from: TickIndex }          // to: the current step
```


## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| cycle du conducteur | thread attaché `Conductor` | à chaque réveil | aucune ; état lisible publié dans un `SequencedRing` (`core.md`) |
| attente du conducteur | même thread | entre deux réveils | sémaphore du système |
| lot de pas | workers de frame | pas dus, monde rentré | entrée possédée ; nœuds exclusifs ; emprunts sans attente (forme B) |
| nœuds exclusifs du pas (1, 4, 6, 8a, 8b, 10, et les systèmes `exclusive`) | un worker | dans le graphe | l'ordonnanceur garantit qu'aucun autre nœud du graphe ne tourne ; entrée en `&mut` |
| publication | workers, une plage de blocs par tâche | nœud 9 | cases de la sortie rangée par bloc, une par bloc, sans attente ; échangées contre les voies par le bilan |
| lot de service | workers de frame (bande `Frame`) | monde rentré et service demandé | entrée possédée ; budget |
| préparation lourde d'un module (`prepare`) | famille de service, bande `Deferred` | avant `module.enable` effectif | aucune avec la frame |
| lot d'image | workers de frame | image due et nouveauté | état de l'interpolateur possédé |
| vidage du journal | tâche de service | point de service, ou écriture dans un anneau vide quand tout dort | `core.md` |
| réveil par une commande | thread du point d'entrée | après avoir posé un appel | un échange atomique |

**Le recouvrement, sur une frise** (120 pas et 120 images par seconde, la cadence par défaut,
verrouillés, P1 ; chaque pas part D avant l'image qui le montre, α = 1) :

```text
réel →      0 ms                8,3 ms              16,7 ms             25 ms
conducteur  ●───────────●───────●───────────●───────●───────────●───────●   (● réveil)
piste A     [F▪ sim ▪app▪ réa ▪ pub ▪B]     [F▪ sim … ▪B]       [F▪ sim … ▪B]
sortie                          [image n : k]       [image n+1 : k+1]   [image n+2 : k+2]
GPU (P2)                                  [GPU n-1]           [GPU n]             [GPU n+1]
F frontière · app application · réa réactions et propagation · pub publication · B bilan
```

Avec un écran à 60 Hz et 120 pas par seconde, les deux pas d'une image partent en un lot juste
avant elle, et l'image montre le second (§3.9).

**Points de synchronisation, et pourquoi chacun existe** : les nœuds exclusifs du pas — la
frontière (les commandes écrivent le monde et doivent précéder les systèmes), les trois sections
à un thread de l'application des changements (`ecs.md` §3.8), le bilan (réarmement et retour) — et
le nœud exclusif du lot de service. Aucun n'est un rendez-vous entre étages ; entre étages, il n'y
a que des passages de propriété.

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin d'une frame ? |
|--------|------------|--------------|-----------------------------|
| état du conducteur, table des pistes | tas ; table qui double quand une piste s'ajoute (commande) | session | lu et écrit sans allocation en régime |
| port de fin | `BoundedQueue` (`core.md`), capacité = lots en vol possibles : `frame.tracks.limit` + 1 (une piste n'a jamais qu'un lot en vol, de pas ou de service ; l'étage de sortie un lot d'image ; en P2, l'étage GPU ajoute ses images en vol, `gpu.md`) ; réservée au démarrage, refaite à la reprise de `frame.tracks.limit` quand aucun lot n'est en vol | session | une poussée, un retrait |
| emplacements, voies | `FrameBuffer` ; sur la machine de mesure, tampons visibles par le GPU (P2) ; index des segments réservé pour `max_pending_ticks` pas (§3.6) | piste | sans allocation passé l'échauffement ; une voie qui dépasse son plus haut niveau grandit une fois, comptée |
| tampons de commandes des systèmes | ceux des changements différés (`ecs.md`) | système | idem |
| interpolation processeur | `RetainedVec` en SoA, plus un `FastMap` entité → rang pour l'ensemble inscrit | sortie | idem |
| historique des images | un `SequencedRing` par étage de sortie, réservé une fois pour `span × frame.history.image_rate_ceiling_hz` enregistrements (16 000 par défaut) | session | une écriture par image ; **jamais redimensionné quand la cadence des images change** : à une cadence plus basse, l'anneau couvre plus que `span`, et au-delà du plafond, un peu moins, sans allouer |
| historique des pas | un `SequencedRing` par piste, `span × frame.sim.rate_hz` enregistrements (1 920 à 120 pas par seconde et 16 s) | piste | une écriture par pas ; refait seulement quand la cadence de **simulation** de la piste change (réglage `simulation`, rare, appliqué au service) : événement hors régime, compté par C-2 comme la croissance de la table des pistes, et hors de la fenêtre du test de C-2 |
| retards de la mesure de D | anneau de `delay_window_ticks` valeurs, histogramme de 64 classes fermées et une ouverte, file monotone de la classe ouverte (`delay_window_ticks` entrées) (§3.9) | étage de sortie | réservés quand le réglage prend effet ; aucune allocation par image |

**Budget en régime établi** : 0 allocation du tas (C-2), y compris en pause, pas-à-pas, sommeil,
réveil, service sans module à installer ; 0 verrou ; aucune I/O.

**Ce que coûtent les passages** (seuils proposés, machine de mesure, `bench/frame-pipeline`) :

| Passage | Ce qu'il fait | Seuil |
|---------|---------------|-------|
| frontière vide (nœud 1) | une lecture « file vide ? », une lecture « réglages changés ? », `drain_sent_commands` sur des cases vides, écriture de `SimClock` | ≤ 200 ns de travail, plus le passage du nœud exclusif par l'ordonnanceur `[à mesurer : bench/ordonnanceur]` |
| point de service vide | quelques lectures atomiques chez le conducteur | ≤ 100 ns |
| lancement d'un lot | remise à l'ordonnanceur (aucun plan évalué : la racine est exclusive) | ≤ 1 µs côté conducteur |
| fin d'un lot | une poussée ; un `unpark` seulement si demandé | ≤ 200 ns sans réveil ; avec réveil, mesuré sur la machine de mesure (Q-W3) : 1,19 à 1,58 µs côté réveilleur quand le conducteur dort, 68 à 119 ns éveillé (67,9 ns réveilleur qui calcule, 119,5 ns au repos), latence p99 de 43 à 53 µs ; seuils de coût manqués, `unpark` reste le meilleur, les réveils restent « sur demande » |
| cycle du conducteur sans rien à lancer | lire l'heure, regarder la file, se rendormir | ≤ 2 µs |
| pas où rien ne change, sommeil coupé | réveil, lancement, graphe dont les systèmes sont sautés, bilan | ≤ 25 µs de CPU, tous threads |
| pas où rien ne change, sommeil permis | rien : le pas n'est pas joué | 0 |
| publication | 64 octets par entité changée | 10⁶ changées : ≤ 1,5 ms sur `frame.publish.threads` threads (18 % d'un pas à 120 pas par seconde) ; mesuré sur la machine de mesure : 1,68 ms sur 8 workers, 1,22 ms sur 5 (Q-W7, §3.9) |
| image, voie carte graphique | poser l'instant affiché | constant, ≤ 5 µs de processeur |

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun ramasse-miettes ; les données d'un étage sont possédées et déplacées ; le seul compteur partagé est l'infrastructure (poignée de réveil, port) | revue : aucun `Rc`/`Arc` dans les données de jeu de `t3dd_frame` ; histogramme des pas sans pic périodique |
| D2 | oui | Le conducteur ne fait que décider (≤ 2 µs par cycle, seuil proposé, à mesurer) ; tout le travail est en lots ; les pistes en parallèle | `tracks_run_concurrently` ; CPU du conducteur publié |
| D3 | oui | Aucun étage n'attend l'autre ; propriété transmise ; contre-pression bornée et dite ; le service d'une piste n'arrête qu'elle | `bench/frame-pipeline` ; `output_stall_bounded` ; `service_does_not_stop_other_tracks` |
| D4 | oui | `FrameBuffer` à capacité gardée partout ; tampons de commandes = tampons différés | **C-2**, passages compris |
| D5 | non | Sans objet : aucune réflexion ici | — |
| D6 | non | Ce design ne compile ni nuanceur ni pipeline : c'est P2 et P3. Il garantit seulement que rien ne se compile dans un lot de pas, de service ou d'image : la préparation lourde d'un module (`prepare`) est un travail de fond (§3.8), et le lot de service n'installe qu'un graphe déjà compilé | revue ; D13 |
| D7 | oui | La publication est faite pour un rendu piloté par la carte graphique : changements par pas dans des tampons visibles par elle, interpolation dans le nuanceur, un nombre par image | P3 : coût processeur par image constant de 10³ à 10⁶ entités en mouvement |
| D8 | non | Sans objet : l'étage GPU de P2 rend sa fin au port | — |
| D9 | non | Aucune logique interprétée ne passe par la boucle : les systèmes sont du Rust compilé (`ecs.md`), la fonction de présentation tardive aussi (P7) ; la boucle n'a rien à interpréter | — |
| D10 | non en P1, préparé | Le lot de service réinstalle un graphe recompilé et allume ou éteint un module sans redémarrer (§3.8) : c'est le point où se branchera le rechargement à chaud du code (P7), entre deux pas, sans arrêter les autres pistes | P7 |
| D11 | non en P1, préparé | Aucun éditeur en P1. Ce qui le prépare : une piste ne partage rien de global avec une autre (§3.4), et tout se pilote par commandes (§9) ; le mode Play de P3b peut donc tourner dans un processus enfant, piloté par protocole, sans rien changer à la boucle | P3b |
| D12 | oui | Une piste par monde ; positions publiées en parties haute et basse, relatives à la caméra exactes loin de l'origine ; depuis DEC-136 : rôles des pistes, pas rejouable sans effet au-dehors, effets datés par pas, pistes appariées, graphe de resimulation, phase `send` réservée (§3.15) : P9 branche son transport et sa correction sans second mécanisme | test d'interpolation et de reconstruction à 10⁷ m de l'origine ; `tracks_run_concurrently` ; `solo_matches_paired`, `resim_without_change_is_identity`, `resim_has_no_outside_effects` (§12) ; `bench/session-solo` (« accord ») |
| D13 | oui | Aucune I/O dans un lot de pas ; la préparation lourde d'un module en travail de fond | revue ; sonde du mode de test de C-2 |
| D14 | oui | Une crate, aucune dépendance tierce de plus | mesure « socle » et C-1 |
| D15 | oui | Pas fixe, D mesuré, verrouillage de phase, attente sur sémaphore, rattrapage borné, service borné, aucun travail du monde chez le conducteur | `prep-frame-attente` ; `bench/frame-pipeline` ; C-6 en P2 |
| D16 | oui | Sommeil des pistes, aucune image sans nouveauté, journal sans interrogation, réveils sur demande ; un jeu solo sans module réseau n'a ni seconde piste, ni copie, ni resimulation, ni clé d'effet, et la phase `send` n'a aucun nœud ; les points d'accroche vides ne coûtent rien (§3.15) | **C-5** ; test « module éteint » ; `send_phase_has_no_node_without_net`, `hooks_cost_nothing_when_empty` ; `bench/session-solo` (« porte », « binaire ») |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `FRM-F1` frame séquentielle sur un thread | rien de lourd chez le conducteur ; sections à un thread courtes et sur un worker | CPU du conducteur par cycle, seuil proposé ≤ 2 µs, `bench/frame-pipeline` |
| `FRM-F2` parallélisme facultatif | le parallélisme n'est pas une option par fonction : chaque système est un nœud du graphe du pas, placé par ses accès, et son travail est découpé en lots de blocs répartis sur tous les workers (`ecs.md`, `ordonnanceur.md`) ; il n'existe pas de chemin « une tâche par fonction » à allumer | C-4 : `bench/ecs-scaling` (`ecs.md`) |
| `FRM-F3` étages liés par des attentes bloquantes | §3.5, §3.6 | `bench/frame-pipeline` |
| `FRM-F4` travail refait quand rien ne change | §3.10 | C-5 |
| `FRM-F5` pas variable, sans interpolation | pas fixe, D mesuré, `auto` | `replay_is_exact_across_rates`, tests d'interpolation |
| `FRM-F6` attente de cadence peu précise | sémaphore, verrouillage de phase | `prep-frame-attente` |
| `FRM-F7` allocations par frame | C-2 | C-2 |
| `FRM-F8` ramasse-miettes dans le tick | aucun | histogramme des pas |
| `FRM-F9` monde courant global | pistes | `tracks_run_concurrently` |
| `FRM-F10` pause et arrière-plan non uniformes | pause = lot à zéro pas | test de même relevé en pause et en marche |
| `FRM-F11` entrées sans échantillonnage tardif | présentation tardive, verrouillage de phase | C-7 en P2 |
| `FRM-F12` parallélisme sans contrôle d'accès | propriété entre étages ; emprunts vérifiés dans un pas | essais compilés |
| `FRM-F13` quasi-attente active sous macOS | aucune cession du cœur | `prep-frame-attente` Q-W1, Q-W6 |
| `FRM-F14` pause, ralenti, pas-à-pas liés à un objet de jeu | commandes du moteur | C-8 |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-6` pas fixe, interpolation | MUST | oui | §3.3, §3.9 | mesurable |
| `T-CPU-5` files sans verrou | MUST | oui | port de fin, `unpark`, état lisible sans verrou | mesurable |
| `T-LAT-6` rien de bloquant | MUST | oui | §3.5, §3.8 | mesurable |
| `T-CPU-3` mimalloc, arènes, pools | MUST | oui (usage) | `FrameBuffer` pour tout ce qui traverse | mesurable |
| `T-CPU-1` SoA, alignement | MUST | oui | interpolation processeur en SoA ; enregistrements de 64 octets alignés ; compteurs en `CacheAligned` | mesurable |
| `T-CPU-2` SIMD | MUST | oui, par `t3dd_math` | interpolation processeur par les lots de `t3dd_math` | mesurable (NEON) |
| `T-CPU-4` topologie | MUST | non ici | classe `Critical` du conducteur par `ordonnanceur.md` | adaptée |
| `T-CPU-8` changements différés en lot | SHOULD | oui (place) | nœuds 4 à 8 | mesurable |
| `T-CPU-7` grandes pages | SHOULD | non | les tampons de la boucle sont petits (l'emplacement le plus gros, 64 Mio à 10⁶ entités changées en un pas) et alloués par `core.md` ou, visibles par la carte graphique, par P2 ; aucune grande page n'est offerte à un programme sur Apple Silicon (`core.md` §6.3) | spécifiée seulement |
| `T-PIL-1` à `T-PIL-3`, `T-REG-1`, `T-REG-3` | MUST | oui | §9 | mesurable |
| `T-LAT-2`, `T-LAT-3`, `T-LAT-4` | MUST (P2) | préparé | borne GPU sans attente ; présentation tardive ; verrouillage de phase | mesurable en P2 |
| `T-RND-1` rendu piloté par la carte graphique | MUST (P3) | préparé | publication et interpolation faites pour lui (§3.9) | mesurable en P3 |
| `T-NET-1` réseau : prédiction et réconciliation, retour en arrière en option | SHOULD (P9) | préparé (DEC-136) | rôles des pistes, pas rejouable, effets datés, pistes appariées, rafales de resimulation, phase `send` (§3.15) | mesurable en P1 pour les rafales (`bench/resimulation`) ; le reste en P9 |
| `T-CPU-17` attente précise propre à chaque plateforme derrière un trait (seconde passe) | SHOULD | oui | `ConductorWaiter` et sa précision ; repli sûr `HelperSleepWaiter` sous Windows écrit en P1 ; dossier d'`unsafe` du minuteur réveillable préparé (§3.16 point 7, §10) | macOS mesuré ; Windows et Linux : B1 conçu |
| `T-CPU-21` mode `follow_sim` ajouté à `auto` | SHOULD | oui | cinquième cas de `auto`, seulement si l'horloge de présentation le permet ; défaut final en P2 (§3.9) | B7 |
| `T-CPU-22` bancs d'allure élargis | SHOULD | oui | `bench/frame-pipeline` : erreur d'animation, premier pas après repos (B6), énergie par image (B8), profils à 2, 4 et beaucoup de cœurs, cas à 480 Hz ; la cadence de 120 reste partout jusqu'au banc d'énergie par image (§12) | à mesurer |
| `T-LAT-8` pilote de rythme sur l'heure d'affichage réelle : crochets en P1 | MUST | oui (crochets) | `PresentationClock`, `PacingMarkers` (§3.16 point 6) | P2 : B1 `bench/pilote-de-rythme` |
| `T-FILM-1` temps du cinéma : cadence rationnelle, source d'horloge extérieure | MUST | oui | `frame.sim.rate_hz` et `frame.output.rate_hz` en `Rate` ; `ExternalClockSource` et le mode `external` (§3.16, points 1 et 3) ; les types : `core.md` §3.13 | `prep-temps-rationnel` ; `rational_rate_never_drifts` |
| `T-FILM-2` image par image : N sous-pas, sortie fonction du numéro d'image, extraction à un instant | MUST | oui | mode `lockstep`, `sample_at`, `sample_many` (§3.16, points 2 et 4) | `prep-image-par-image` |
| `T-FILM-3` séquenceur à pistes : temps en entiers, commandes datées sur la séquence | MUST | en partie (la boucle) | une séquence se joue sur le temps de la boucle : un `RationalTime` converti exactement en instant de pas, les commandes datées par une base de temps (§3.16, points 3 et 4) ; le format des pistes : `scene.md` (`prep-pistes`), le séquenceur : P6e | `prep-pistes` (`scene.md`) |
| `T-PV-3` code temporel comme base de temps | MUST | oui (la boucle) | une source qui porte un code temporel s'inscrit comme `TimeBase`, son format vient d'elle (§3.16, point 3) ; la lecture du code audio (LTC) : P9c | `timecode_source_is_a_time_base` |
| `T-CAO-4` grandes maquettes : rendu relatif à la caméra, plusieurs vues | MUST | oui (pour l'extraction) | le monde lu une fois par pas pour N vues, chaque vue relative à sa caméra (§3.16, point 4) ; la projection partielle : `ecs.md` | `publish_reads_world_once_for_n_views` |
| `T-PHY-2` sous-pas de physique réglables, budget en millisecondes | MUST | oui (la boucle) | `FamilyCadence::SubSteps(n)` et le budget de famille (§3.16, point 9) ; les sous-pas par îlot, la détection continue : P5 | `family_substeps_run_n_times` ; `prep-physique-solveur` (P5) |
| `T-PHY-6` retour en arrière sans état caché, resimulation | MUST | oui (la boucle) | la resimulation de l'option `rollback` (§3.15) ; le quota des familles prédites est un compte fixe ou celui de l'autorité (§3.16, point 9) ; la photo : `ecs.md` | `prep-physique-retour` (P5) |
| `T-ANI-14` état d'animation de classe A, identique entre machines | MUST | oui (le quota) | une famille d'autorité rejoue le quota relevé, jamais la vitesse de la machine (§3.16, point 9) ; les classes A et B : `ecs.md`, P6b | `family_quota_is_recorded_and_replayed` |
| `T-ANI-15` budget d'animation lu par la boucle, dégradation avant ralentissement | MUST | oui | budget de famille traduit en quota, « le pas ne ralentit jamais » (§3.16, point 9) ; la version GPU du lot : `ordonnanceur.md` (DEC-173) | `family_never_slows_the_step` ; `prep-anim-budget` (P6b) |
| `T-IA-8` IA des PNJ système d'autorité | MUST | oui (la boucle) | famille à cadence et à quota, écrit l'état, ordres en commandes (§3.16, point 9) | `bench/pnj-photo` (P6d) |
| `T-CPU-18` conseil de performance au système | SHOULD | oui (les données) | la boucle donne à la cale `PerfHintSink` de l'ordonnanceur la durée visée (la période la plus courte des étages) et la durée réelle de chaque cycle (`FrameLoad`, §3.16, points 5 et 8) | conçu (Android, P7) |
| `T-MON-5` une cellule entre au pas N, comme une commande datée (troisième passe) | MUST | oui (la place) | file datée et étape (a′) du nœud 1 ; origine `BatchOrigin::Cell` : `ecs.md` ; la commande et le contenu : P6 (§3.17, point 1) | `dated_cell_entry_replays_under_rewind` |
| `T-UI-2` étape « interface » à budget, hors de la photo du monde (troisième passe) | MUST | oui | `InterfaceStage`, `frame.ui.budget_permille`, l'étape n'attend jamais (§3.17, point 2) ; la mise en page : P3b | `ui_stage_never_waits_over_budget` |
| `T-EFX-25` pas fixe des effets, horloge à part (troisième passe) | MUST | oui | `EffectClock`, accumulateur exact, pause, échelle, saut, préchauffage (§3.17, point 3) ; la simulation des effets : P6b | `effect_clock_has_no_drift`, `effect_clock_lockstep_is_a_function_of_image_number` |
| `T-AUD-4` horloge du son comme source extérieure, dérive corrigée au début des sons (troisième passe) | MUST | oui (déjà) | §3.16 point 3, §3.17 point 4 | `external_clock_drives_steps` |
| `T-AUD-14` son annulé en fondu, `frame.effects.late_max_ms` à mesurer (troisième passe) | MUST | oui (les réglages) | §3.16 point 11 ; l'écoute : P6b | P6b |
| `T-JEU-5`, `T-JEU-6` échange du code entre deux pas, plafonné, après une photo de rechargement (troisième passe) | MUST | oui (la place) | `ServiceHook::CodeSwap`, `frame.reload.max_pause_steps` (en pas) et `frame.reload.snapshot_max_permille` (fraction du pas), comme le veut T-JEU-5 (§3.17, point 5) ; le rechargeur : P7 | `code_swap_hook_runs_between_steps` |
| `T-JEU-25` un seul format de test de jeu (troisième passe) | MUST | oui (déjà) | le relevé du rejeu et les empreintes tous les M pas (§3.11, §3.16 point 10, §3.17 point 7) ; l'outil : P7 | `replay_is_exact_across_rates` |
| `T-WEB-4` la boucle appelée par l'hôte, une image à l'heure externe, l'entrée lue avant la simulation (troisième passe, chemins 1 et 2, DEC-215) | MUST | oui (le mode) | `ConductorDrive::Host`, `run_one_image` (§3.17, point 9) : l'hôte est la page (chemin 2) ou la boucle de Trillion3D (chemin 1) ; ce qui reste à lire de Trillion3D : `export-web.md` (P8b) | `host_driven_image_never_waits` |
| `T-FILM-10`, `T-CAO-9` couleur et unités photométriques | MUST, SHOULD | sans objet ici | étiquettes de `core.md` §3.13 ; la boucle ne les lit pas | — |
| `T-LAT-5` amendé : outils des fabricants par le pilote, crochets seuls en P1 | MUST (P2) | préparé | marqueurs toujours posés ; module `vendor_latency` en P2 (DEC-154, DEC-156) | conçu |
| `T-LAT-11` écrans de 240 à 480 Hz, aucun plafond en dur | MUST (P2) | préparé | cadence lue, bornes larges, banc à 480 Hz (§3.14) | à mesurer |
| DEC-173 : le budget de la boucle lit le temps du GPU | — | oui (place) | `FrameLoad` par étage et par image (§3.16 point 8) | P2 |
| DEC-181 : cadence rationnelle, `lockstep`, `external`, extraction à un instant, sorties multiples | — | oui | §3.16 points 1 à 5 | `prep-temps-rationnel`, `prep-image-par-image` |

Aucune technique MUST de P1 n'est en écart du fait de ce design.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| pas fixe avec accumulateur et interpolation de l'état affiché, un pas de retard | « Fix Your Timestep! », https://gafferongames.com/post/fix_your_timestep/ (2004) | rejeu exact, mouvement régulier | **dépassé** : temps entiers, pas dû au début de son intervalle, retard d'affichage = retard de publication mesuré | §3.12 ; C-7 en P2 |
| interpolation physique : état précédent gardé par objet, remise à zéro à la téléportation | Godot, « Using physics interpolation », https://docs.godotengine.org/en/stable/tutorials/physics/interpolation/using_physics_interpolation.html (4.x, lue le 2026-11-17) | — | **dépassé** : rien de gardé pour un objet immobile, téléportation publiée avec le pas | tests d'interpolation |
| rendu en pipeline avec une étape d'extraction qui tient les deux mondes | Bevy 0.10, https://bevy.org/news/bevy-0-10/ (2023) ; https://bevy.org/news/bevy-0-6/ | — | **dépassé** : aucune étape qui tienne deux étages | `bench/frame-pipeline` |
| mode réactif d'une application | Bevy, `WinitSettings::desktop_app`, https://docs.rs/crate/bevy_winit/0.18.1/source/src/winit_config.rs | CPU au repos | **dépassé** : sommeil de la simulation prouvé sans effet | C-5 |
| rendu à la demande | Unity, `OnDemandRendering`, https://docs.unity3d.com/ScriptReference/Rendering.OnDemandRendering-renderFrameInterval.html | moins d'images | **dépassé** : la logique dort aussi | C-5 |
| noyau sans tic périodique | Linux, https://docs.kernel.org/timers/no_hz.html | aucun réveil sans travail | **oui**, transposé (§3.10), y compris au journal | `bench/scene-immobile-cpu` |
| attendre un signal, ne pas tourner, ne pas céder le cœur ; limiter les élargissements | Apple, présentation technique 110147, https://developer.apple.com/videos/play/tech-talks/110147 (2021) | précision, énergie | **oui** | `prep-frame-attente` |
| minuteries de haute précision, thread temps réel ; 500 µs de retard = erreur | Apple, TN2169, https://developer.apple.com/library/archive/technotes/tn2169/_index.html (2013) | précision | **plus tard, si la mesure l'exige** (appel C) | Q-W1 |
| tolérance des minuteries | Apple, guide d'efficacité énergétique, https://developer.apple.com/library/archive/documentation/Performance/Conceptual/power_efficiency_guidelines_osx/Timers.html (2016) | — | pris en compte | `prep-frame-attente` |
| lien d'affichage Metal, estimation de l'heure d'affichage de la prochaine image (macOS 14+) | Apple, https://developer.apple.com/documentation/quartzcore/cametaldisplaylink (fiches lues le 2026-11-17) | verrouillage de phase, démarrage tardif | **plus tard (P2)** : entrée de la règle `auto` | C-6, C-7 |
| positions en deux flottants simples (partie haute, partie basse), rendues relatives à l'œil dans le nuanceur | « Precisions, Precisions » (équipe Insight3D d'AGI, 3 septembre 2008), archivé sur https://help.agi.com/AGIComponents/html/BlogPrecisionsPrecisions.htm ; repris par Cesium, « GPU RTE », https://cesium.com/blog/2015/05/26/graphics-tech-in-cesium-stack/ | positions du monde en `f64` affichées sans tremblement par une carte graphique sans `f64` | **oui**, format de publication (§3.9) | test de reconstruction à 10⁷ m (≤ 1 mm) ; P3 |
| interpolation des instances par la carte graphique, à partir de deux états et d'un seul nombre par image | conçue ici à partir de la règle de §3.9 ; aucune source publique lue qui la décrive pour un moteur : `renderer.md` fait sa propre recherche | processeur constant par image | **oui**, conçu ici pour P3 | P3 : coût processeur par image de 10³ à 10⁶ |
| plusieurs frames en vol, mémoire par frame | GDC 2015, https://gdcvault.com/play/1022187/Parallelizing-the-Naughty-Dog-Engin | — | **oui, en Rust**, par la propriété | `bench/frame-pipeline` |
| boucle de retour en arrière : un pas ordinaire sauve puis avance ; une correction charge un état ancien puis enchaîne « avancer, sauver » jusqu'au pas courant (GGRS 0.13, `GgrsRequest`) | https://docs.rs/ggrs/0.13.0/ggrs/enum.GgrsRequest.html (lu le 2026-11-18) ; étude `docs/references/etude-multijoueur.md` | resimuler | **dépassé** : la rafale est un lot du graphe du pas réarmé n fois, sans repasser par le conducteur ; seuls les systèmes et les entités prédits rejouent ; aucun effet ne ressort deux fois (§3.15) | `bench/resimulation` ; `resim_has_no_outside_effects` |
| prédiction réservée à ce que le client touche, le reste suivant l'état reçu (Unity Netcode for Entities, « prediction switching ») ; entités hors de la zone non simulées dans les frames prédites (Photon Quantum 3, « prediction culling ») | https://docs.unity3d.com/Packages/com.unity.netcode@1.5/manual/prediction-switching.html ; https://doc.photonengine.com/quantum/v3/video-tutorials/prediction-culling (lus le 2026-11-18) | une rafale qui tient dans l'image à 120 pas par seconde | **oui** : graphe de resimulation limité aux entités `Predicted` (`ecs.md` §3.17) | `bench/resimulation` |
| Seconde passe (2026-11-18) : heure de présentation demandée et heure réelle rendue (`VK_EXT_present_timing`, billet Khronos du 2025-12-04) ; file d'images attendable de DXGI ; lien d'affichage de Metal ; bibliothèque de rythme d'Android | études `etude-p1-ordonnanceur-frame.md` §2.6 et `etude-affichage-latence.md` §4 | D mesuré sur l'heure réelle d'affichage, sur toute plateforme | **oui**, un contrat commun, `PresentationClock` (§3.16) | P2 |
| « Erreur d'animation » : l'écart entre l'intervalle des images affichées et le temps simulé qu'elles montrent (PresentMon 2.x) | étude `etude-p1-ordonnanceur-frame.md` §2.9 | voir une saccade que le temps d'image régulier cache | **oui**, calculée chez nous, sur toute plateforme | B7 |
| `std::thread::sleep` sous Windows : minuteur à haute résolution depuis Windows 10 1803, repli sur `Sleep` ; `park_timeout` en millisecondes (`WaitOnAddress`) | https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/thread/windows.rs (`sleep` sur `WaitableTimer::high_resolution`) ; https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/thread_parking/futex.rs, https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/futex/windows.rs et https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/pal/windows/mod.rs (`park_timeout` → `futex_wait` → `WaitOnAddress`, délai par `dur2timeout`, arrondi au-dessus en millisecondes) ; bibliothèque standard de Rust 1.100.0, la toolchain du projet (lus le 2026-11-18) | un pas à l'heure sous Windows sans attente active | **oui** : le repli sûr `HelperSleepWaiter` s'appuie dessus (§3.16) | B1 Windows |
| Temps rationnel des outils de montage (OpenTimelineIO) ; rendu image par image des outils de film | étude `etude-usages-hors-jeu.md` §2.1, §2.2 | aucune dérive, une image identique à chaque lancement | **oui** (§3.16) | `prep-temps-rationnel`, `prep-image-par-image` |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Pas fixe de 1/60 s, rattrapage de 4 pas au plus (`trillion3d-export-web.md` §4.4 ; origine non établie, DEC-073) | **dépassé** pour la cadence : le natif avance à 120 pas par seconde par défaut (DEC-116) ; **point de départ** de la durée de rattrapage par lot, `frame.sim.catchup_span_ms` (4 pas de 1/60 s, 67 ms), gardée en durée et non en pas | `bench/frame-pipeline` |
| La page lit la physique avec 5 pas de retard, 83 ms à 60 Hz (même étude) | **dépassé** : retard d'affichage = retard de publication mesuré | C-7 en P2 |
| Une image immobile est « tenue » (`trillion3d-lumiere-et-reflets.md`) | **retenu et étendu** à la simulation | C-5 |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (DEC-215, principal) | Chemin 2 : notre moteur avec WebGPU (DEC-215, P8b) | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| pas fixe, cadence | gardée, à la cadence que la sortie web choisit (DEC-116) | gardée | chemin 1 : ni 120 ni 60 imposés, l'export choisit la cadence que tiennent Trillion3D et le navigateur, l'écrit dans la couche « plateforme » de la sortie, et dit que la simulation ne donne pas le même résultat qu'en natif (§13) ; chemin 2 : notre pas, rationnel |
| conduite de la boucle | par l'hôte | par l'hôte | `ConductorDrive::Host` (§3.17 point 9, T-WEB-4) : la boucle de Trillion3D (chemin 1) ou `requestAnimationFrame` (chemin 2) appelle `run_one_image` |
| échéances comptées en pas (`WakeAt::after(ticks)`) | gardée | gardée | signalée : son sens change avec la cadence ; l'export conseille `WakeAt::after_duration` (§3.10) |
| interpolation, mode `auto`, présentation tardive | réduite | gardée | chemin 1 : la cible lit la physique avec plusieurs pas de retard, signalé ; chemin 2 : la nôtre |
| sommeil de la simulation | réduite | gardée | chemin 1 : la logique de la cible avance à chaque image, signalé |
| pistes multiples | réduite | gardée | chemin 1 : la piste principale seule |
| pistes appariées, resimulation, rembobinage (DEC-136) | perdue | à décider | chemin 1 : la page n'a pas les options `paired-tracks` et `rollback`, les actions de jeu y restent des commandes ; chemin 2 : décidé par `export-web-webgpu.md` |
| pause, ralenti, pas-à-pas | gardée | gardée | correspondance tenue par `export-web.md` au chemin 1 |
| mode variable | perdue | perdue | export refusé, avec la raison |
| historique, état lisible | perdue | gardée | chemin 2 : nos commandes |

## 9. Surface de commande

Domaine `frame` (socle), grammaire de `commandes.md` §9.3, classes de `commandes.md` §3.4, enveloppe
`t3dd.result.v1`. `track` est facultatif : la piste principale par défaut.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `frame.status` | `track?` | par piste : état, pas, temps simulé, cadence, mode de pas, échelle, retard, temps abandonné, pas sautés, prochaine échéance et sa cause, **systèmes qui gardent la piste éveillée**, emplacements, lots en vol, service différé ; sortie : mode d'interpolation effectif et son cas, D, verrouillage, images affamées, cadence de l'écran ; conducteur : réveils par seconde par motif, CPU par cycle ; seconde passe : cadence exacte (`Rate`) et cadence imposée en `lockstep`, mode d'horloge et source extérieure (perdue ou non), précision mesurée de l'attente et sa méthode, chaque étage de sortie (cadence, D, cas, maître de phase), charge processeur et GPU par image (`FrameLoad`), quotas des familles du dernier pas | `observe`, `immediate` | non | — |
| `frame.clock_source.list` (seconde passe) | — | les sources d'horloge extérieure que les modules présents offrent : sorte, cadence, état (prête, bloquée faute de matériel et pourquoi, DEC-142, en marche) | `observe`, `immediate` | non | `frame.clock_source_lost`, `frame.clock_source_restored` |
| `frame.pause` | `track?`, `dry_run?` | pas d'arrêt ; pour une piste d'un groupe, le pas d'arrêt commun du groupe, atteint par chaque piste (`pending` jusque-là, §3.15) | `control`, `frame_boundary` | non | `frame.paused` |
| `frame.resume` | `track?`, `dry_run?` | pas de reprise ; pour une piste d'un groupe, tout le groupe, après le contrôle du groupe | `control` ; nouvelle ancre | non | `frame.resumed` |
| `frame.step` | `steps` (1 … `frame.command.step_max`), `track?`, `dry_run?` | pas joués, dernier pas ; pour une piste d'un groupe, tout le groupe avance de `steps` pas dans l'ordre de ses pistes (§3.15) | `control` ; exige la pause (`frame.not_paused`) ; `pending` jusqu'à la fin | non | `frame.stepped` |
| `frame.wait` | `track?`, `until_tick` \| `ticks` \| `until_asleep` \| `until_paused`, `timeout_ms` | pas atteint, état | `observe` ; réponse quand la condition est vraie ou au délai | non | — |
| `frame.history.read` | `track?`, `after?`, `limit?`, `kind?` (`tick`, `image`) | par pas : échéance, début et fin de chaque nœud exclusif, commandes appliquées, écrit ou non, pas sautés avant lui ; par image : début, D, α, emplacements pris, affamée ou non | `observe`, `immediate` | non | — |
| `frame.track.list` | — | pistes | `observe`, `immediate` | non | — |
| `frame.track.describe` | `track` | réglages effectifs, emplacements, file datée, compteurs | `observe`, `immediate` | non | — |
| `frame.idle.check` | `track?`, `ticks` (1 … `frame.command.idle_check_max_ticks`) | les systèmes qui écrivent dans des pas qui seraient sautés | `control` | non | — |
| `frame.pairing.create` (option `paired-tracks`) | `authority?` (la piste principale par défaut ; en pause, aucun pas joué), `dry_run?` | le miroir créé, en pause, graine de l'autorité, réglages `simulation` imposés, joueur 0 ; le miroir devient la piste principale ; exécutée au nœud S2 de la frontière de l'autorité ; un niveau se charge ensuite par `scene.open {into: <piste>}` dans chacune, la paire en pause (§3.15) ; `frame.resume` sur l'une reprend la paire si les deux mondes sont égaux | `control`, `frame_boundary` | non | `frame.pairing.created` |
| `frame.pairing.destroy` (option `paired-tracks`) | `pair`, `dry_run?` | le miroir retiré, la piste principale rendue à l'autorité | `destroy`, `frame_boundary` ; confirmation (`commandes.md` §3.9.2) | **oui** : le monde du miroir est perdu | `frame.pairing.destroyed` |
| `frame.pairing.status` (option `paired-tracks`) | `pair?` | paires : rôles, pas de chaque piste, actions copiées, retard de la marche liée, empreintes par composant des deux mondes au dernier pas commun si `frame.pairing.compare` est vrai | `observe`, `immediate` | non | — |
| `frame.resim.enable` (option `rollback`) | `track`, `scope?` (`all` par défaut quand l'autorité de la piste est locale, ce qui est le cas de toute piste `predicting` de P1 ; `marked` s'obtient en le demandant ; en P9, `marked` sera le défaut d'un client dont l'autorité est distante), `window_ms?` (par défaut `command.play.max_lead_ms`), `dry_run?` | la piste devient `predicting` : fenêtre posée en session (`ecs.rollback.window_ticks@<piste>`), portée du retour posée au monde, journal des actions ouvert à ce pas, premier plancher ; exécutée au lot de service de la piste (§3.15) ; ne change rien au graphe du pas ; refusée sur une piste d'un groupe (`frame.resim_in_group`), en portée `all` si la règle de la portée est violée (`frame.resim_unpredicted_writer`, avec les systèmes et ce qu'ils touchent), et sur un monde sans type `predicted` (`frame.resim_nothing_to_track`) | `control` | non | `frame.track.role_changed` |
| `frame.resim.disable` (option `rollback`) | `track`, `dry_run?` | la piste reprend son rôle d'avant ; fenêtre et journal rendus | `control` | non | `frame.track.role_changed` |
| `frame.resim.run` (option `rollback`) | `track`, `from_tick`, `dry_run?` | revient au pas `from_tick` (`ecs.md` §3.17) et rejoue jusqu'au pas courant les actions du journal ; pas rejoués, durée, effets jetés ou émis en retard ; refusé pour une piste qui n'est pas `predicting` (`frame.no_rollback_window`) | `control` ; `pending` jusqu'à la fin de la rafale | non | `frame.resimulated` |
| `frame.resim.status` (option `rollback`) | `track?` | par piste qui prédit : fenêtre, plancher, rafales (nombre, profondeur, durée, étalées), effets sautés, émis en retard, jetés, annulés | `observe`, `immediate` | non | — |
| `frame.rollback.restore` (option `rollback`) | `track`, `tick`, `dry_run?` | rembobine la piste et rend ce qu'il a remis (entités, lignes, naissances défaites, destructions rendues, ressources ; `restored: 0` si rien) : monde (ses types `predicted` et leur structure), horloge et journal des actions ramenés au pas `tick` ; actions jouées après perdues, actions encore datées gardées (§3.15) ; refusé hors de la fenêtre (`ecs.rollback_too_old`, avec le plancher) ou avant un chargement (`ecs.rollback_before_load`, avec le pas du chargement) ; la publication suivante est une téléportation ou sur une piste qui n'est pas `predicting` (`frame.no_rollback_window`) | `destroy` ; exécutée au lot de service de la piste | **oui** : ce que la piste a joué après `tick` est perdu | `frame.rewound` |

Sujets de DEC-136 (§3.15) : `frame.resimulated {track, from, to, steps}`, `frame.rewound {track,
tick}`, `frame.pairing.created`, `frame.pairing.destroyed`. `frame.status` dit en plus, par piste,
son rôle (lot `frame-L6`) ; ce qui dépend des options se lit par `frame.pairing.status` et
`frame.resim.status` (lot `frame-L9`). Sujet `frame.track.role_changed {track, role}`. Codes :
`frame.no_rollback_window`, `frame.resim_in_group`, `frame.resim_unpredicted_writer`, `frame.resim_nothing_to_track`, `frame.pairing_out_of_step` (la reprise d'une paire dont les mondes
diffèrent), `frame.pairing_exists` (une piste déjà appariée), `frame.pairing_needs_fresh_track`
(une autorité qui a déjà joué un pas ou qui n'est pas en pause).

Sujets : `frame.paused`, `frame.resumed`, `frame.stepped`, `frame.slept`, `frame.woke`,
`frame.time_dropped`, `frame.rate_changed`, `frame.cadence_changed` (écran ou cas `auto`),
`frame.stage_failed`, `frame.image_skipped`, et `frame.tick` (volume élevé, abonnement explicite).

Codes d'erreur : `frame.not_paused`, `frame.unknown_track`, `frame.track_limit`,
`frame.wait_limit`, `frame.stage_failed`. Depuis la seconde passe : `frame.lockstep_needs_output`, `frame.instant_not_kept`, `frame.family_duplicate`,
`frame.follow_sim_unavailable`, `frame.clock_source_unknown`, `frame.clock_source_blocked` (la
source existe, son matériel manque, DEC-142). Depuis l'amendement 13 : `frame.family_across_phases`, `frame.main_service_missing`. Sujets de plus : `frame.reload_overran`, `frame.ui_over_budget` (troisième passe), `frame.clock_source_lost`,
`frame.clock_source_restored`, `frame.phase_master_fallback`.

**Régler le pas fixe** : le réglage `frame.sim.rate_hz` par `setting.set` ; aucune commande
`frame.set_fixed_step` (un seul chemin, réponse à `reglages.md` et `commandes.md`).

Ce qui ne peut pas être exposé : rien. Le choix de l'attente du conducteur est un choix de
construction de l'hôte ; il se lit dans `frame.status`.

### Réglages

Forme finale de `reglages.md` §3.3 (point 8 du tour d'accord) : chaque réglage dit s'il dépend du
matériel — `machine = none` (la bonne valeur ne dépend pas de la machine) ou un défaut
`derived(règle, reads = [faits])` —, d'où vient son défaut (`trillion3d:`, `reasoning:`,
`to_measure:`, `fact:`), qui peut l'écrire (`player` ou `author`), s'il vaut pour tout l'hôte
(`global`) ou pour chaque monde (`track`, seule portée qui admet la source « scène »), et s'il
change le résultat de la simulation (`simulation` : au rejeu, sa valeur vient du relevé). Aucun
budget n'est une durée fixe quand il dépend de la cadence : il est en pas ou en fraction du pas.
Prise d'effet : `next_boundary` (étape 1c du pas suivant de chaque piste), `reload(…)` avec sa
raison, ou `build`.

**Les marques `to_measure:` et `[à mesurer : …]` se lisent « à trancher par la mesure »**
(préparation de la validation, DEC-223) : la valeur écrite est le défaut que le code prend en
attendant ; le banc nommé tranche après la validation (le plus souvent `bench/frame-pipeline` ou
`bench/scene-immobile-cpu`, lot `frame-L8`, qui demandent le code du moteur) ; la règle est DEC-103 et
DEC-130 (l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; dans le bruit, le
défaut reste), sauf là où la ligne nomme un budget absolu ; changer d'option est un changement de
valeur, par amendement. Les points qui pèsent plus qu'une valeur sont repris au §13 (« Points à
trancher par la mesure »).

| Réglage | Type | Défaut ; matériel ; origine | Bornes | Unité | Sources ; écrivain | Monde | Prise d'effet | Niveau de rendu |
|---------|------|------------------------------|--------|-------|--------------------|:---:|:---:|:---:|
| `frame.sim.rate_hz` | **cadence rationnelle** (type de réglage rationnel de `reglages.md`, `Rate` de `core.md` ; seconde passe, DEC-181) | **120** ; `machine = none` (choix de gameplay, jamais baissé par le moteur, §3.14) ; `reasoning:` décision du mainteneur, DEC-116 (question 1) ; C-7 se mesure à cette cadence en P2 (`bench/latence`) ; **`simulation`** | 1 à 1 000, `num` et `den` sur 32 bits ; un nombre décimal refusé avec la fraction en indice | Hz | projet, plateforme (une sortie, l'export web par exemple, y pose sa cadence, §13), scène, session ; author | `track` | `reload(resource("track_clock"), reason = "the step duration changes only with a new anchor")` : le nœud S6 du lot de service de la piste pose la nouvelle ancre ; **la nouvelle cadence vaut à partir du premier pas qui suit ce lot**, relevé (§3.3) ; les défauts `auto` qui en dérivent (`max_ticks_per_job`, puis `max_backlog_ticks` et `max_pending_ticks`) suivent ce rechargement : l'anneau des emplacements est rechargé au même nœud (§3.6) | — |
| `frame.sim.step_mode` | choix | `fixed` ; `machine = none` ; `reasoning:` rejeu exact (EX-11) ; **`simulation`** | `fixed`, `variable` | — | projet, session ; author | `track` | `next_boundary` : appliqué à l'étape 1c du pas k, vaut à partir du pas k+1, ancre posée par le bilan du pas k (§3.3) | — |
| `frame.sim.max_ticks_per_job` | entier ou `auto` | `auto` = ⌊`catchup_span_ms` × `rate_hz` ÷ 1 000⌋, au moins 1, au plus 64 : 8 à 120 Hz, 4 à 60 Hz (§3.6) ; `machine = none` ; `reasoning:` le même temps rattrapé par lot à toute cadence ; `to_measure: bench/frame-pipeline` | 1 à 64 | pas | projet, session ; author | `track` | `reload(resource("frame_slots"), reason = "max_pending_ticks derives from it and sizes the segment index")` | — |
| `frame.sim.catchup_span_ms` | entier | 67 ; `machine = none` ; `reasoning:` **règle écrite** (préparation de la validation, 2026-11-19, §3.6) : le retard toléré avant l'abandon de temps, deux lots (`max_backlog_ticks`), soit 2 × 67 ≈ 133 ms, se place à la **borne basse des défauts publiés** (Godot : 8 pas de physique au plus par image, 133 ms à 60 pas par seconde ; Bevy : 250 ms ; Unity : 333 ms ; la plage de 100 à 333 ms que conseille Unity est un choix de projet, pas un défaut), parce que tout temps rattrapé après un accroc est du retard montré au joueur et que le moteur vise la latence la plus basse (C-7, DEC-069) ; la valeur coïncide avec le rattrapage de Trillion3D (4 pas de 1/60 s, d'origine non établie, DEC-073), qui n'en est plus la provenance ; gardé en durée pour ne pas dépendre de la cadence (DEC-116) ; `to_measure: bench/frame-pipeline` (à trancher par la mesure, TM-F4) | 1 à 10 000 | ms | projet, session ; author | `track` | `reload(resource("frame_slots"), reason = "max_ticks_per_job derives from it")` | — |
| `frame.sim.max_backlog_ticks` | entier ou `auto` | `auto` = 2 × `max_ticks_per_job` (16 à 120 Hz, environ 133 ms à toute cadence) ; `machine = none` ; `reasoning:` deux lots de rattrapage | 1 à 4 096 | pas | projet, session ; author | `track` | `reload(resource("frame_slots"), reason = "max_pending_ticks derives from it and sizes the segment index")` | — |
| `frame.sim.variable.max_step_ticks` | entier ou `auto` | `auto` = `max_ticks_per_job` ; `machine = none` ; `reasoning:` jamais plus qu'un lot de rattrapage ; **`simulation`** | 1 à 64 | pas nominaux | projet ; author | `track` | `next_boundary` | — |
| `frame.sim.variable.min_step_fraction` | entier | 64 ; `machine = none` ; `reasoning:` en mode variable, un pas par image : à 120 Hz nominaux, 1/64 de pas vaut 0,13 ms, soit 7 680 images par seconde (à 60 Hz, 0,26 ms et 3 840) ; la borne ne coupe donc aucune image réelle et ne sert qu'à refuser un pas de durée quasi nulle, où `SimStep.seconds` en `f32` perdrait sa précision relative ; **`simulation`** | 1 à 4 096 | diviseur | projet ; author | `track` | `next_boundary` | — |
| `frame.time_scale` | réel | 1,0 ; `machine = none` ; `reasoning:` vitesse normale (ne change que l'heure de départ des pas) | 0,001 à 64 | — | scène, session ; author | `track` | `next_boundary` (nouvelle ancre réelle au retour du lot) | — |
| `frame.clock_mode` | choix | `realtime` ; `machine = none` ; `reasoning:` un hôte suit le temps réel, `script.run` sans temps relevé passe en `as_fast_as_possible` | `realtime`, `as_fast_as_possible`, `lockstep`, `external` (les deux derniers depuis la seconde passe, §3.16) | — | session ; author | `global` | `next_boundary` | — |
| `frame.pipeline.slots` | entier | 3 ; `machine = none` ; `reasoning:` un en écriture, un en lecture, un publié | 2 à 16 | emplacements | projet ; author | `global` | `reload(resource("frame_slots"), reason = "the ring is resized at a service point")` | — |
| `frame.pipeline.trim_keep_permille` | entier | 1 000 ; `machine = none` ; `reasoning:` un vidage rend ce qui dépasse le besoin du dernier lot de chaque emplacement libre, pour qu'un lot de la même taille n'alloue rien ensuite ; un projet qui veut tout rendre pour une piste mise de côté le baisse (amendement 21 point 5) | 0 à 1 000 | ‰ | projet, utilisateur ; author | `track` | `next_boundary` (lu par S5 au vidage suivant) | — |
| `frame.pipeline.max_pending_ticks` | entier ou `auto` | `auto` = `max_backlog_ticks` ; `machine = none` ; `reasoning:` contre-pression et abandon ensemble ; c'est aussi la capacité de l'index des segments de chaque emplacement (§3.6) | 1 à 4 096 | pas | projet ; author | `track` | `reload(resource("frame_slots"), reason = "the segment index of each slot is reserved for it")` | — |
| `frame.idle.sleep` | booléen | vrai ; `machine = none` ; `reasoning:` C-5, D16 (question 2) | — | — | projet, session ; author | `track` | `next_boundary` | — |
| `frame.idle.verify` | booléen | faux ; `machine = none` ; `reasoning:` développement seulement | — | — | session ; author | `track` | `next_boundary` | — |
| `frame.interpolation.mode` | choix | `auto` ; `machine = none` (la règle lit la cadence de l'écran en marche, §3.9) ; `reasoning:` suit tout écran | `auto`, `interpolate`, `latest`, `extrapolate`, `follow_sim` (seconde passe ; défaut final du cas variable en P2, B7) | — | projet, utilisateur, session ; player | `output` | `next_boundary` | — |
| `frame.interpolation.render_path` | choix | `derived(render_path_rule, reads = ["gpu.present"])` : carte graphique si un rendu existe, processeur sinon ; P3 peut y ajouter un seuil mesuré | `auto`, `gpu`, `cpu` | — | projet, plateforme ; author | `global` | `reload(resource("output_stage"), reason = "the output graph is rebuilt")` | — |
| `frame.interpolation.delay_window_ticks` | entier | 256 (2,1 s à 120 pas par seconde) ; `machine = none` ; `to_measure: bench/frame-pipeline` | 16 à 65 536 | pas | projet ; author | `output` | `reload(resource("delay_window"), reason = "the sample ring is reserved for it")` | — |
| `frame.interpolation.delay_quantile_permille` | entier | 990 ; `machine = none` ; `reasoning:` le centile 99 laisse au plus une publication sur cent arriver après D, et la marge ramène les images affamées sous le seuil de §12 (≤ 0,1 %) ; `to_measure: bench/frame-pipeline` | 500 à 1 000 | ‰ | projet ; author | `output` | `next_boundary` | — |
| `frame.interpolation.delay_slew_fraction` | entier | 64 ; `machine = none` ; `reasoning:` D bouge d'au plus 1/64 de pas par image, soit un pas entier en 64 images (0,5 s à 120 images par seconde), trop lent pour se voir ; `to_measure: bench/frame-pipeline` (aucun saut de τ) | 1 à 4 096 | diviseur du pas | projet ; author | `output` | `next_boundary` | — |
| `frame.interpolation.starved_raise_fraction` | entier | 16 ; `machine = none` ; `reasoning:` une image affamée relève D d'une marge entière (la même fraction que `delay_margin_fraction`) ; `to_measure: bench/frame-pipeline` | 1 à 1 024 | diviseur du pas | projet ; author | `output` | `next_boundary` | — |
| `frame.interpolation.extrapolate_max_ticks` | entier | 1 ; `machine = none` ; `reasoning:` l'erreur d'une extrapolation linéaire croît avec l'horizon ; au-delà d'un pas, l'image garde l'état extrapolé au lieu d'inventer plus loin | 0 à 16 | pas | projet ; author | `output` | `next_boundary` | — |
| `frame.interpolation.delay_margin_fraction` | entier | 16 (0,52 ms à 120 pas par seconde) ; `machine = none` (D lui-même est mesuré en marche) ; `to_measure: bench/frame-pipeline` | 1 à 1 024 | diviseur du pas | projet, plateforme ; author | `output` | `next_boundary` | — |
| `frame.interpolation.blend_ticks` | entier ou `auto` | `auto` = `frame.interpolation.blend_span_ms` × cadence de la piste ÷ 1 000, **arrondi à l'entier le plus proche** (une moitié exacte vers le haut), au moins 1, au plus 1 024 : 8 pas à 120 Hz, 4 à 60, 16 à 240 (10 à 144) ; résolu piste par piste, avec la `frame.sim.rate_hz` de la piste dont l'image est tirée ; `machine = none` ; `reasoning:` un fondu est ce qu'une personne voit passer dans le temps : il dure le même temps à l'écran à toute cadence (DEC-224, question 5 (a), §3.14) ; l'auteur peut poser un nombre de pas | 1 à 1 024 | pas | projet ; author | `track` (conformité du 2026-11-19 : son `auto` lit la cadence de la piste, de portée `track` ; la durée `blend_span_ms` reste `global`, une seule durée lue par la règle de chaque piste) | `next_boundary` ; la valeur `auto` est recalculée au nœud S6 qui pose une nouvelle cadence (§3.3), comme `max_ticks_per_job` | — |
| `frame.interpolation.blend_span_ms` (DEC-224) | entier | 67 ; `machine = none` ; `reasoning:` la durée du fondu de 8 pas à la cadence par défaut (120, DEC-116) : rien ne change à cette cadence ; `to_measure: bench/frame-pipeline` (aucun saut de τ au changement de cas, à 60, 120, 144 et 240 Hz ; à trancher par la mesure, TM-F5) | 1 à 10 000 | ms | projet ; author | `global` | `next_boundary` (recalcule `blend_ticks = auto`) | — |
| `frame.interpolation.snap_distance_m` | réel | 0 = coupé ; `machine = none` ; `reasoning:` seule la téléportation marquée coupe | 0 à 10⁶ | m | projet ; author | `track` | `next_boundary` | — |
| `frame.cadence.lock` | choix | `auto` ; `machine = none` ; `reasoning:` verrouiller quand les cadences s'accordent | `auto`, `off` | — | projet, utilisateur ; player | `output` | `next_boundary` | — |
| `frame.cadence.lock_tolerance_ppm` | entier | 2 000 ; `machine = none` ; `reasoning:` couvre 119,88 Hz face à 120 pas par seconde, et 59,94 Hz face à deux pas par image (1 000 ppm) | 0 à 50 000 | ppm | projet ; author | `output` | `next_boundary` | — |
| `frame.late.blend_ticks` | entier ou `auto` | `auto` = `frame.late.blend_span_ms` × `frame.sim.rate_hz` de la piste ÷ 1 000, **arrondi à l'entier le plus proche** (une moitié exacte vers le haut), au moins 1, au plus 256 : 4 pas à 120 Hz, 2 à 60, 8 à 240 (5 à 144) ; `machine = none` ; `reasoning:` même raison que le fondu d'interpolation (DEC-224, question 5 (a)) ; l'auteur peut poser un nombre de pas | 1 à 256 | pas | projet ; author | `track` | `next_boundary` ; la valeur `auto` est recalculée au nœud S6 qui pose une nouvelle cadence (§3.3) | — |
| `frame.late.blend_span_ms` (DEC-224) | entier | 33 ; `machine = none` ; `reasoning:` la durée du fondu de 4 pas à la cadence par défaut (120, DEC-116) : rien ne change à cette cadence ; `to_measure: bench/latence` (P2 ; à trancher par la mesure, TM-F5) | 1 à 10 000 | ms | projet ; author | `track` | `next_boundary` (recalcule `late.blend_ticks = auto`) | — |
| `frame.wait.method` | choix | `derived(wait_method_rule, reads = ["os"])` : `helper_sleep` sous Windows et Xbox tant que la crate-frontière de P2 n'existe pas (`park_timeout` n'y attend qu'en millisecondes entières, §10) ; `park` sur toutes les autres plateformes tant que leur mesure ne dit pas mieux ; `to_measure: bench/prep-frame-attente` (Q-W1) | `park`, `park_then_spin`, `helper_sleep` (seconde passe : le repli sûr de Windows, défaut sous Windows tant que la crate-frontière de P2 n'existe pas, §3.16), `futex_deadline` (seconde passe : Linux et Android, prise si B1 le demande, §3.16 point 7) | — | plateforme ; author | `global` | `next_boundary` | — |
| `frame.wait.spin_margin_us` | entier | `derived(wait_margin_rule, reads = ["os"])` : 0 ; `measure:` `bench/resultats/P1/prep-frame-attente.json` (Q-W1, machine de mesure seulement) : aucune marge de 25 à 500 µs ne ramène le p99 sous 50 µs, et 500 µs coûte 36 % d'un cœur à l'échéance de 1 ms ; les autres plateformes : `to_measure` | 0 à 2 000 | µs | plateforme ; author | `global` | `next_boundary` | — |
| `frame.service.budget_fraction` | entier | 4 ; `machine = none` ; `reasoning:` un lot de service qui dure au plus 1/4 du pas nominal laisse les 3/4 au pas qu'il retarde : la piste ne prend jamais plus d'un pas de retard par service, et le rattrapage le résorbe au lot suivant ; les budgets des nœuds du lot (S3 : `module.install_budget_fraction` de `core.md` ; S4) en sont des parts (§3.8, amendement du 2026-11-19) ; `to_measure: bench/frame-pipeline` (`frame.service.deferred_ticks`) | 1 à 64 | diviseur du pas | projet ; author | `track` | `next_boundary` | — |
| `frame.output.rate_hz` (portée `output` depuis la seconde passe, adresse `nom@output:<étage>` ; l'étage `main` sans adresse) | `Option<Rate>` (seconde passe), la forme facultative de `reglages.md` §3.3 (lot `reglages-L1`) : la valeur vide (`None`) est une vraie valeur, qui bat les sources plus faibles ; une entrée absente n'est pas une valeur vide ; en texte, vide s'écrit `{}` en TOML et `null` en JSON ; les bornes et l'unité ne portent que sur la valeur présente | vide (`None`) = **aucune sortie** (une `Rate` ne peut pas valoir 0 : `num ≥ 1`) ; `machine = none` ; `reasoning:` un hôte sans fenêtre n'a pas de sortie (120 dans le projet de `p1-simulation`) ; en P2, la cadence vient de l'écran | vide, ou de 1/1 à `frame.history.image_rate_ceiling_hz` | Hz | projet, session ; author | `output` | `next_boundary` | — |
| `frame.background.sim` | choix | `run` ; `machine = none` ; `reasoning:` un jeu en réseau ou un serveur ne s'arrête pas | `run`, `pause` | — | projet, utilisateur ; player | `track` | `next_boundary` | — |
| `frame.history.span_ms` | entier | 16 000 ; `machine = none` ; `reasoning:` une durée, pas un nombre d'enregistrements ; assez pour qu'un agent qui voit un accroc dans `frame.status` relise par `frame.history.read` les secondes qui l'entourent ; `to_measure: bench/frame-pipeline` (mémoire de l'historique publiée) | 1 000 à 600 000 | ms | projet ; author | `global` | `reload(resource("frame_history"), reason = "rings are reserved for it")` | — |
| `frame.publish.threads` (troisième passe, Q-W7) | entier ou `auto` | `auto` = `derived(publish_threads_rule, reads = [task.frame_workers, memory.copy_saturation_threads, cpu.levels])` : le plus petit du nombre de workers de frame et du fait `memory.copy_saturation_threads` (mesuré par une tâche de fond de la boucle, publié par la façade, rangé par machine dans `os.user_cache_dir`) ; tant que ce fait est absent, les unités disponibles du niveau de cœurs le plus rapide, bornées par le nombre de workers de frame (§3.9) ; `measure:` `bench/resultats/P1/prep-frame-attente.json` (D, machine de mesure seulement : 5 à 7 threads, effondrement à 11 et 12) ; les autres plateformes : `to_measure` | 1 à `task.max_participants` | threads | plateforme, session ; author | `global` | prochaine publication | — |
| `frame.history.image_rate_ceiling_hz` | entier | 1 000 ; `machine = none` ; `reasoning:` la borne haute de `frame.output.rate_hz` ; l'anneau des images est réservé pour elle une fois, pour qu'aucun changement de cadence d'écran n'alloue | 30 à 4 000 | Hz | projet ; author | `global` | `reload(resource("frame_history"), reason = "rings are reserved for it")` | — |
| `frame.tracks.initial` | entier | 4 ; `machine = none` ; `reasoning:` jeu, aperçu, éditeur, essai ; la table grandit ensuite (§3.4) | 1 à 64 | pistes | projet ; author | `global` | `reload(host, reason = "initial capacity")` | — |
| `frame.tracks.limit` | entier | 256 ; `machine = none` ; `reasoning:` garde contre une création sans fin | 1 à 65 535 | pistes | projet ; author | `global` | `reload(resource("completion_port"), reason = "the completion port is reserved for it, rebuilt when no lot is in flight")` | — |
| `frame.wait_requests.max` | entier | 64 ; `machine = none` ; `reasoning:` table fixe, inscrite au nœud de frontière où rien ne s'alloue ; une condition `frame.wait` en attente par client et par piste, et un banc ou un agent n'en tient qu'une ou deux à la fois ; au-delà, `frame.wait_limit` le dit ; `to_measure: bench/frame-pipeline` (plus haut niveau atteint par le script de rejeu) | 1 à 4 096 | conditions | projet ; author | `global` | `reload(host, reason = "fixed table on the boundary path")` | — |
| `frame.run.stop_after_ticks` | entier | 0 = jamais ; `machine = none` | 0 à 2⁶³ | pas | session ; author | `global` | `next_boundary` | — |
| `frame.run.stop_after_ms` | entier | 0 = jamais ; `machine = none` | 0 à 2⁶³ | ms | session ; author | `global` | `next_boundary` | — |
| `frame.command.step_max` | entier | 100 000 ; `machine = none` ; `reasoning:` borne de l'argument `steps` de `frame.step` : une garde contre une commande qui tiendrait la piste près d'un quart d'heure à 120 Hz (une demi-heure à 60) ; un script qui veut plus enchaîne les appels | 1 à 2³² | pas | projet, session ; author | `global` | `next_boundary` | — |
| `frame.command.idle_check_max_ticks` | entier | 10 000 ; `machine = none` ; `reasoning:` borne de l'argument `ticks` de `frame.idle.check`, qui joue les pas qu'il vérifie : une garde de durée, comme la précédente | 1 à 2³² | pas | projet, session ; author | `global` | `next_boundary` | — |
| `frame.resim.budget_permille` (option `rollback`) | entier | 500 ; `machine = none` ; `reasoning:` une rafale laisse au moins la moitié du pas au pas qu'elle précède et à l'image ; 4,2 ms à 120 pas par seconde ; un coût de calcul par pas se dit en fraction du pas (§3.14) ; `to_measure: bench/resimulation` | 1 à 10 000 | ‰ du pas nominal | projet, plateforme, session ; author | `track` | `next_boundary` | — |
| `frame.effects.late_max_ms` (option `rollback`) | entier | 100 ; `machine = none` ; `reasoning:` un son ou un effet qu'une correction fait apparaître plus de 100 ms après son pas se lirait comme un second événement : on le jette ; en durée, une perception, pas un calcul ; `to_measure:` P6b (audio) ; seconde passe (étude `etude-audio.md` §2.1) : 100 ms est au bord du seuil où un retard du son se remarque à la télévision (vers 125 ms de retard, 45 ms d'avance) ; la mesure d'écoute de P6b le baisse si elle le demande | 0 à 1 000 | ms | projet ; author | `global` | `next_boundary` | — |
| `frame.effects.max_per_step` (option `rollback`) | entier | 4 096 ; `machine = none` ; `reasoning:` une piste qui prédit garde la clé de chaque effet de sa fenêtre ; 4 096 effets par pas couvrent une explosion de particules et ses sons sans couper un jeu honnête ; au-delà, dans une piste `predicting` seulement, les effets du pas sont jetés et comptés (`effects_dropped` dans `frame.resim.status`) : jamais un effet rejoué deux fois | 16 à 1 048 576 | effets par pas | projet, plateforme, session ; author | `track` | `next_boundary` | — |
| `frame.effects.ledger_capacity` (option `rollback`) | entier ou `auto` | `auto` = `frame.effects.max_per_step` × `ecs.rollback.window_ticks` (4 096 × 30 = 122 880 clés), au plus 16 777 216 ; `machine = none` (dérivé) ; `reasoning:` le registre tient chaque clé de la fenêtre ; sous la borne par pas, il ne peut pas déborder ; il part avec ses plus vieux pas quand la fenêtre avance | 16 à 16 777 216 | clés par piste | projet, session ; author | `track` | `reload(resource("effect_ledger"), reason = "reserved when the track turns predicting")` | — |
| `frame.rewind.from_start` (option `rollback`) | booléen | faux ; `machine = none` ; `reasoning:` un build de développement qu'un agent ou une personne veut pouvoir rembobiner dès le début (DEC-132) ; la piste principale naît `predicting`, portée `all` ; vrai, il coûte la photo de chaque pas ; `to_measure: bench/ecs-instantane`, portée `all` | — | — | session ; author | `global` | `reload(host, reason = "the main track is born with its rollback window")` | — |
| `frame.pairing.compare` (option `paired-tracks`) | booléen | faux ; `machine = none` ; `reasoning:` comparer les empreintes des mondes d'une paire à chaque pas commun sert au développement ; coupé, il ne coûte rien | — | — | session ; author | `global` | `next_boundary` | — |
| `frame.lockstep.substeps` (seconde passe) | entier ou `auto` | `auto` = l'entier le plus proche du rapport entre `frame.sim.rate_hz` et la cadence de l'étage maître, au moins 1 ; `machine = none` ; `reasoning:` N pas par image entiers, la piste à N fois la cadence de la sortie (§3.16, point 2) ; **`simulation`** | 1 à 1 024 | pas par image | projet, session ; author | `track` | `reload(resource("track_clock"))`, comme la cadence | — |
| `frame.clock.external_source` (seconde passe) | nom ou vide | vide ; `machine = none` ; `reasoning:` une boucle suit le temps réel tant qu'on ne nomme pas de source | — | — | projet, session ; author | `global` | `next_boundary` | — |
| `frame.clock.external_timeout_periods` (seconde passe) | entier | 4 ; `machine = none` ; `reasoning:` quatre battements manqués de suite ne sont plus une gigue, c'est une source perdue ; la durée suit la cadence de la source ; `to_measure:` `prep-image-par-image` et le banc de la source réelle de son chantier (P2, P9c) : la gigue d'une vraie source | 1 à 1 000 | battements | projet ; author | `global` | `next_boundary` | — |
| `frame.output.phase_master` (seconde passe) | nom d'étage | `main` ; `machine = none` ; `reasoning:` un seul étage verrouille la phase de la simulation (§3.16, point 5) ; un nom qui ne désigne aucun étage vivant n'est pas une erreur de réglage : la boucle prend `main`, le dit dans `frame.status` et émet `frame.phase_master_fallback` (portée `global` et nom d'étage, `reglages.md` §3.4) | — | — | projet, session ; author | `global` | `next_boundary` | — |
| `frame.pacing.markers` (seconde passe) | booléen | vrai ; `machine = none` ; `reasoning:` les marqueurs se posent toujours (un test de pointeur nul sans puits), pour que la mesure de latence existe partout (étude `etude-affichage-latence.md`, R3) | — | — | projet ; author | `global` | `next_boundary` | — |
| `frame.pacing.vendor_sleep` (seconde passe) | choix : `off`, `auto` | `auto` ; `machine = none` ; `reasoning:` le sommeil d'un outil du fabricant n'est pris que là où son module est présent et allumé (DEC-156) | — | — | projet, utilisateur ; player | `global` | `next_boundary` | — |
| `frame.wait.helper_threads` (seconde passe, Windows et Xbox, méthode `helper_sleep`) | entier | 2 ; `machine = none` ; `reasoning:` une aide dort jusqu'à l'échéance en cours, la seconde prend sans attendre une échéance avancée ; une troisième ne sert que si deux échéances avancées se suivent pendant un sommeil ; `to_measure:` B1, partie « Windows » de `prep-frame-attente` | 1 à 4 | threads | plateforme ; author | `global` | au prochain démarrage du conducteur | — |
| `frame.wait.timer_slack_ns` (seconde passe, Linux et Android) | entier | 0 = garder la marge du système ; `machine = none` ; `reasoning:` la marge héritée (50 µs pour le premier processus) ; `to_measure:` partie Linux de `prep-frame-attente` (B1) | 0 à 1 000 000 | ns | plateforme ; author | `global` | `next_boundary` (reposée par l'ordonnanceur sur le thread du conducteur) | — |
| `frame.family.<famille>.budget_permille` (seconde passe, à clé ; `<famille>` : un segment `snake_case` sans point, §3.16 point 9 ; le seul nom du budget d'une famille) | entier | déclaré par le module de la famille (IA des PNJ : de l'ordre d'une milliseconde par pas, DEC-171), `machine = none` ; `reasoning:` un coût de calcul par pas se dit en fraction du pas (§3.14) ; `to_measure:` `bench/pnj-…` (P6d), `bench/physique-…` (P5) | 1 à 1 000 | ‰ du pas nominal | projet, plateforme, session ; author | `track` | `next_boundary` ; le quota d'un pas est relevé | — |
| `frame.family.quota_weight` (seconde passe) | réel | 1/8 ; `machine = none` ; `reasoning:` le poids d'une mesure nouvelle dans la durée moyenne par unité, comme `task.cost_learning_weight` ; ce qui en sort est relevé, donc le rejeu ne dépend pas de la machine ; `to_measure:` `bench/pnj-…` (P6d), qui dit si le quota suit une charge qui change sans osciller | 1/256 à 1 | — | projet ; author | `global` | `next_boundary` | — |
| `frame.fingerprint.every_ticks` (seconde passe) | entier | `by_host(development = 120, shipped = 0)` ; `machine = none` ; `reasoning:` une empreinte par seconde à 120 pas en développement, pour voir une divergence au rejeu ; aucune dans un jeu livré | 0 à 1 000 000 | pas | projet, session ; author | `track` | `next_boundary` | — |
| `frame.effects.cancel_fade_ms` (seconde passe, option `rollback`) | entier | 10 ; `machine = none` ; `reasoning:` un son coupé net claque ; une dizaine de millisecondes d'extinction le cache sans qu'on l'entende finir ; `to_measure:` P6b, écoute | 0 à 500 | ms | projet ; author | `global` | `next_boundary` | — |
| `frame.ui.budget_permille` (troisième passe, T-UI-2) | entier | 120 ; `machine = none` ; `reasoning:` le banc de l'étude vise 1 ms pour 10 000 éléments dont 1 % changent, soit 120 ‰ d'une image à 120 Hz ; au-delà, l'interface d'avant part avec l'image ; `to_measure:` `prep-ui-mise-en-page` (P3b) | 1 à 1 000 | ‰ de la période de l'image | projet, plateforme ; author | `output` | prochaine image | — |
| `frame.effects.rate_hz` (troisième passe, T-EFX-25) | cadence rationnelle | 60 ; `machine = none` ; `reasoning:` un pas d'effet fixe, séparé du pas de jeu et de l'image ; 60 pas par seconde suffisent à une particule lisse une fois interpolée ; `to_measure:` `prep-effets-determinisme` (P6b) | de 1/1 à 1 000 | Hz | projet, plateforme ; author | `global` | prochaine image | — |
| `frame.effects.max_steps_per_image` (troisième passe) | entier | 4 ; `machine = none` ; `reasoning:` après une image longue, rattraper plus de quatre pas d'effets coûterait plus que ce qu'on voit ; le temps abandonné est dit dans `frame.status` ; `to_measure:` `prep-effets-determinisme` | 1 à 64 | pas | projet ; author | `global` | prochaine image | — |
| `frame.effects.follow_game_pause` (troisième passe) | booléen | vrai ; `machine = none` ; `reasoning:` en pause, la fumée s'arrête avec le jeu, comme le joueur l'attend ; un menu de pause animé met faux | — | — | projet ; author | `global` | prochaine image | — |
| `frame.reload.max_pause_steps` (troisième passe, T-JEU-5, T-JEU-6 ; remplace `frame.reload.max_pause_ms`) | entier | 30 ; `machine = none` ; `reasoning:` le plafond de toute la pause d'échange, photo comprise, compté en pas nominaux comme le veut T-JEU-5 : 30 pas font 250 ms à 120 pas par seconde, sous ce qu'un auteur prend pour une panne ; il suit la cadence ; au-delà, `frame.reload_overran` ; `to_measure:` `prep-recharge-code` (P7) | 1 à 10 000 | pas | utilisateur, session ; author | `global` | prochain échange | — |
| `frame.reload.snapshot_max_permille` (troisième passe, T-JEU-5) | entier | 1 000 ; `machine = none` ; `reasoning:` T-JEU-5 fixe la durée maximale de la photo de rechargement par rapport à un pas : un pas entier au plus, pour qu'elle reste dans un seul lot de service ; `to_measure:` `prep-etat-recharge` (10³, 10⁵, 10⁶ entités) | 1 à 100 000 | ‰ du pas nominal | utilisateur, session ; author | `global` | prochain échange | — |
| `frame.output.redraw` (troisième passe, étude de l'éditeur) | choix : `continuous`, `on_demand` | `continuous` ; `machine = none` ; `reasoning:` un jeu dessine à sa cadence ; une fenêtre de l'éditeur prend `on_demand` (aucune image sans nouveauté ni demande, §3.10) | — | — | projet, utilisateur ; author | `output` | prochaine image | — |
| `frame.output.background_rate_hz` (troisième passe, étude de l'éditeur) | `Option<Rate>` (`reglages.md` §3.3) | vide = la même cadence qu'au premier plan ; `machine = none` ; `reasoning:` une fenêtre qui n'est pas au premier plan peut ralentir, à la demande de l'auteur, jamais d'elle-même | de 1/1 à `frame.history.image_rate_ceiling_hz` | Hz | projet, utilisateur ; author | `output` | prochaine image | — |

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| nanosecondes par seconde | 10⁹ | constante physique |
| taille et disposition d'un enregistrement de transformation | 64 octets, alignés sur 16 | format lu par la carte graphique (P3) |
| format d'un enregistrement de l'historique | `t3dd.frame.record.v1` | identifiant de format |
| classes de l'histogramme de D | 64 classes fermées, d'un 256ᵉ de pas à 4 pas, en progression géométrique, plus une classe ouverte au-delà | résolution de la mesure (environ 12 % par classe) : dans les classes fermées, D est arrondi vers le haut et suivi d'une marge réglable ; dans la classe ouverte, D prend la valeur brute mesurée (§3.9), donc aucune valeur n'est tronquée ; ce nombre ne règle que la précision de l'arrondi, pas la plage, et garde le centile en temps constant |

Les constantes de structure et de format que l'amendement 11 (points 43 à 45 et 54) ajoute à ce
tableau se lisent dans le code, chacune avec sa sorte et sa raison : leur valeur n'est pas recopiée ici.

### Dans l'éditeur

Sans objet : P1 précède le premier éditeur (P3b, DEC-063). Ce que ce design lui prépare : la piste
de l'éditeur, en pause, n'avance que par commandes ; plusieurs aperçus sont autant de pistes (la
table grandit, §3.4) ; le redessin à la demande découle de la sortie sans nouveauté. Un panneau
« frise de la frame » viendra avec P3c ; il n'appellera que `frame.history.read`, `frame.status`
et les sujets ci-dessus.

## 10. Stack et dépendances

**Une seule dépendance tierce, depuis la seconde passe, et seulement sous Linux et Android** :

| Crate | Version | Options | Licence | Cibles | Pour quoi | Statut |
|-------|---------|---------|---------|--------|-----------|--------|
| `rustix` | 1.1.6 (publiée le 2026-10-27) | `default-features = false`, `thread`, `std` : la clé du workspace d'`ordonnanceur.md` §10, la même, écrite une fois par `core-L0b` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (API de crates.io, lue le 2026-11-18), dans la liste blanche | `[target.'cfg(any(target_os = "linux", target_os = "android"))'.dependencies]` du manifeste de `t3dd_frame` : le module `thread::futex` n'existe que sur le noyau Linux, Android compris (condition `linux_kernel` du script de build de rustix 1.1.6, https://github.com/bytecodealliance/rustix/blob/v1.1.6/build.rs, et https://docs.rs/rustix/1.1.6/rustix/thread/futex/index.html, lus le 2026-11-18) | `FutexDeadlineWaiter` : `thread::futex::wait_bitset` et `thread::futex::wake`, fonctions sûres (§3.16, point 7) | admise ; sous Linux, déjà dans le graphe par `t3dd_tasks` (sa clé y est Linux seulement) ; **sous Android, une dépendance nouvelle** pour `t3dd_frame`, la seule de cette cible |

Hors de Linux et d'Android, aucune. `t3dd_frame` dépend de la bibliothèque standard et de
`t3dd_base`, `t3dd_alloc`, `t3dd_collections`, `t3dd_journal`, `t3dd_math`, `t3dd_profiling`
(couche 0) ; `t3dd_tasks`, `t3dd_ecs`, `t3dd_command`, `t3dd_settings` (couche 1, aucune ne dépend
de `t3dd_frame`). `t3dd_module` dépend de `t3dd_frame`. Les voies lues par la carte graphique
sont allouées par P2 et passées en `FrameBuffer` : aucune dépendance au GPU ici. Aucun script
de build.

**La classe du conducteur (Q-W2, commit mesuré `51bdf39`, versé en `838186d`).** Le conducteur demande la classe la plus
haute de chaque plateforme par le chemin de la classe `critical` d'`ordonnanceur.md` §3.4 : rien de
neuf dans les dépendances, l'ordonnanceur pose et relit les classes avec ce qu'il a déjà (`gdt-cpus`,
`objc2`) ; la partie A de `prep-frame-attente` se rejoue dans ce mode (après la validation, DEC-223 ;
TM-F1), et c'est sur elle que se jugent les seuils de l'attente (§3.5). Machine de mesure seulement ; les autres plateformes, conçues.

**Les trois critères de DEC-102**, pour l'attente du conducteur :

| Besoin du moteur (et le chantier où il arrive) | `std` : `park_timeout` / `unpark` | `spin_sleep` 1.3.3 | attente absolue du noyau d'Apple (`mach2` 0.7.0) | canal de `std` | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-----------------------------------|--------------------|-----------------------------------------------|----------------|-----------------------------------------------|
| attendre une échéance et être réveillé (P1) | **offert** | absent : ne se réveille pas | absent | offert | — |
| réveil sans verrou ni allocation (P1) | **offert** | — | — | **absent** (verrou de `SyncWaker`) | — |
| précision sous la milliseconde (P1, P2) | **mesurée** (Q-W1, commit mesuré `51bdf39`) : environ un quart de l'attente sous macOS, jusqu'à 5 ms ; limite écrite et publiée (§3.5) | 125 µs supposés, puis cession du cœur par défaut sous macOS | la meilleure selon Apple | non mesurée (écarté pour son verrou) | une marge de boucle active ne suffit pas (mesurée, §3.5) : `frame.wait.spin_margin_us` reste à 0 |
| Linux, Windows (spécifié) | même interface (futex, attente sur adresse) ; granularité de Windows : lue dans le source de `std` 1.100.0, `park_timeout` en millisecondes (`WaitOnAddress`), `sleep` à minuteur haute résolution (§8, état de l'art ; dossier de l'attente sous Windows, ci-dessous) | minuterie haute résolution sous Windows | macOS seulement | portable | P2 |
| sans `unsafe` chez nous | **oui** | oui | **non** (bloc externe `unsafe`) | oui | une crate-frontière, non demandée |

**Retenue : `std`.** Ce que changer toucherait : `ParkWaiter` et `WakeHandle`, derrière
`ConductorWaiter`.

| Autre choix | Ce qu'il sait faire | Ce qui lui manque, et qui le complète | Ce que changer toucherait |
|-------------|---------------------|----------------------------------------|---------------------------|
| port de fin : `BoundedQueue` (`core.md`) | sans verrou, capacité fixe | le réveil : `unpark` à côté | l'intérieur du port |
| publication : `BlockOutput` de `ordonnanceur.md`, échangé contre les voies (`FrameBuffer`) de l'emplacement | une case par bloc, sans attente, ordre des blocs | — | l'intérieur du nœud de publication et de `FrameSlot` |
| état lisible : `SequencedRing` (`core.md`) | lecteurs sans verrou | — | l'intérieur de `frame.status` |
| interpolation processeur : `t3dd_math` | lerp `f64`, rotations, lots SIMD | — | rien ici |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune dépendance tierce directe | — | — | — | celles du socle (`core.md`) et de l'ordonnanceur (`ordonnanceur.md`) | admise |

Pour le banc préparatoire seulement : `spin_sleep` 1.3.3 (Apache-2.0) et, au choix de l'agent de
mesures, `cpu-time` 1.0.0 (MIT/Apache-2.0) ; chaîne contrôlée par lui.

### Frontières non Rust

**Aucune crate-frontière demandée.** Recherche du 2026-11-17 (DEC-083), pour attendre une échéance
avec précision sous macOS :

| Piste | Source | Verdict |
|-------|--------|---------|
| `std::thread::park_timeout` | source de `std` (`58cf8f9c35`) | **convient** ; précision mesurée (Q-W1) : limite écrite (§3.5) |
| `std::thread::sleep_until` | même source ; https://doc.rust-lang.org/unstable-book/library-features/thread-sleep-until.html ; essai : E0658 | instable : non |
| attente absolue du noyau, politique « à contrainte de temps » | TN2169 ; source de `mach2` 0.7.0 | appels C `unsafe` ; seulement si Q-W1 montre que l'attente sûre ne suffit pas, par amendement |
| `spin_sleep` 1.3.3 | source lu | sûre, mais ne se réveille pas sur commande ; témoin |
| classe de service du conducteur | `thread-priority` 3.1.1 (rien pour macOS) | `ordonnanceur.md` |

Bibliothèques à `unsafe` interne : la bibliothèque standard ; `crossbeam-queue` (`core.md`) ;
celles qu'apportent `ecs.md` et `ordonnanceur.md` pour leurs emprunts vérifiés.

**Seconde passe : le dossier de l'attente à haute résolution sous Windows (DEC-083, DEC-086 ;
préparé en P1 par décision du mainteneur, DEC-154 ; le code s'écrit en P2).** Ce dossier ne demande
**aucune crate-frontière en P1** : il prépare celle de la plateforme Windows de P2 (`presentation.md`),
qui portera aussi les autres appels de Windows que ce design et `ordonnanceur.md` laissent absents.

*Le besoin.* À 120 pas par seconde, un pas dure 8,33 ms ; à 480 Hz, une image dure 2,08 ms. Le
conducteur doit dormir jusqu'à une échéance précise **et** pouvoir être réveillé avant (la fin d'un lot,
une commande, une source d'horloge). Sous Windows, la résolution par défaut du minuteur du système est
de l'ordre de 15,6 ms (chiffre d'un site de la communauté, PCGamingWiki, cité par l'étude
`etude-p1-ordonnanceur-frame.md` §4 ; Microsoft dit seulement « la résolution par défaut du système ») ;
depuis Windows 10 version 2004, la demande d'une résolution plus fine (`timeBeginPeriod`) vaut par
processus et, depuis Windows 11, n'est plus garantie quand la fenêtre est cachée (Microsoft Learn,
`timeBeginPeriod`, cité par l'étude).

*Ce qui a été cherché, le 2026-11-18, et pourquoi rien ne convient tel quel :*

| Piste | Source | Ce qu'elle fait | Pourquoi elle ne suffit pas |
|-------|--------|-----------------|-----------------------------|
| `std::thread::park_timeout` | la bibliothèque standard de Rust 1.100.0 sous Windows : `park_timeout` passe par `futex_wait`, qui attend par `WaitOnAddress` avec un délai converti en millisecondes entières, arrondi au-dessus (`dur2timeout`), https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/futex/windows.rs et https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/pal/windows/mod.rs | réveillable | millisecondes entières, à la résolution du minuteur du système : trop grossier pour un pas de 8,33 ms (inférence sur la résolution, non mesurée) |
| `std::thread::sleep` | la bibliothèque standard de Rust 1.100.0 prend un minuteur à haute résolution (Windows 10 1803 et après), avec repli sur `Sleep`, https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/thread/windows.rs | précis | **ne se réveille pas sur commande** |
| `spin_sleep` 1.3.3 | https://docs.rs/crate/spin_sleep/latest (source `src/windows.rs`) | sommeil précis, repli par `timeBeginPeriod` | ne se réveille pas sur commande ; attente active en fin de sommeil |
| `wait_on_address` 0.1.4 | https://lib.rs/crates/wait_on_address | `WaitOnAddress` portable | même délai en millisecondes que la bibliothèque standard |
| `winit` | demande de fusion n° 3950, https://github.com/rust-windowing/winit/pull/3950 | a quitté `SetTimer` (retard jusqu'à 15 à 16 ms) pour un minuteur à haute résolution | c'est du code de boucle d'événements, pas une bibliothèque d'attente ; il confirme le besoin |
| `windows`, `windows-sys` | `CreateWaitableTimerExW` avec le drapeau de haute résolution, `SetWaitableTimer`, un événement, `WaitForMultipleObjects` | exactement le besoin | chaque appel est `unsafe` |

*La voie sûre retenue d'ici P2*, écrite en P1 : `HelperSleepWaiter` (§3.16, point 7) : des threads
d'aide (`frame.wait.helper_threads`, deux par défaut) font le sommeil précis par `std::thread::sleep` et réveillent le conducteur par `unpark`, qui,
lui, dort par `park()` et peut être réveillé par n'importe qui. Son prix : un réveil de thread de plus
par échéance, et une échéance avancée qui doit attendre qu'une aide soit libre (deux aides la rendent
rare) ; ni `unsafe`, ni attente active.

*Ce que la crate-frontière fera, et ses garanties*, si B1 sur une machine Windows montre que le repli
ne tient pas le seuil (retard p99 sous 250 µs sans dérive, règle de l'étude) : un objet `HighResWait`
qui crée une fois un minuteur à haute résolution et un événement, arme le minuteur à l'échéance, attend
les deux ensemble, et se réveille par l'événement ; invariants : les poignées sont créées et fermées par
le même objet, l'attente ne prend jamais de pointeur fourni par l'appelant, aucune allocation après la
création ; tests : réveil par l'événement avant l'échéance, échéance tenue, fermeture à la destruction.
Si la mesure ne le justifie pas, la crate ne porte pas cet appel (DEC-086 : un gain de vitesse ne
justifie un `unsafe` qu'en dernier recours, mesure à l'appui).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Un thread de jeu, un de rendu, un de soumission**, reliés par des jalons | répandu | chaque thread attend son voisin (FRM-F3) ; le travail ne se répartit pas (FRM-F1) |
| **Le conducteur qui lance un pas puis attend sa fin** | simple | le conducteur ne servirait plus la sortie ni les autres pistes (D3) |
| **Les sections à un thread du pas chez le conducteur** (première passe de `ecs.md`) | aucun nœud exclusif à offrir | chaque pas passerait par le conducteur entre les phases : un réveil de plus par phase, et une frontière lourde bloquerait toutes les pistes et les images |
| **Le point de service exécuté par le conducteur** (première passe de ce design) | il tient déjà tout | un `start` ou un `trim` de plusieurs millisecondes y bloquerait toutes les pistes et toutes les images (D15) ; remplacé par un lot de service borné |
| **Le monde partagé par `Arc<Mutex<…>>`** entre étages | familier | verrou sur le chemin d'une frame ; la propriété fait mieux, vérifiée par le compilateur |
| **Canal de `std`, verrou et condition** pour réveiller le conducteur | un seul objet | verrou à l'envoi vers un récepteur qui attend |
| **Sommeil puis cessions du cœur**, ou **boucle active seule** | précision | FRM-F13 ; conseil d'Apple ; énergie |
| **Pas variable par défaut** | aucun retard d'interpolation | rejeu non reproductible ; physique dépendante de la cadence |
| **Pas dû à la fin de son intervalle, interpolation à un pas de retard** (première passe) | la forme classique | ajoute un pas entier de latence à tout ce qui est simulé ; le pas dû au début de son intervalle n'ajoute que le temps de publication |
| **Simulation calée sur les images**, toujours | moins de réveils | les entrées seraient lues en paquets à la cadence des images ; le verrouillage de phase ne cale que quand les cadences s'accordent |
| **Ralenti par réduction du pas** | ralenti continu | change la simulation selon l'échelle (question 3) |
| **Interpoler tout le rendu sur le processeur, à chaque image** (première passe) | une seule voie | 18 Gio/s de mémoire à 10⁶ entités et 120 images par seconde ; la carte graphique le fait en lisant deux états de plus dans une passe qui lit déjà les transformations |
| **Garder un placement précédent dans le monde** | l'extraction ne garderait rien | 56 octets de plus par entité, immobiles comprises (`ecs.md`) ; la règle du dernier publié n'en a pas besoin |
| **Copier toutes les transformations à chaque pas** | aucune détection | contraire à D16 |
| **Colonnes à double tampon dans l'ECS** | aucune copie | couple la sortie à la disposition de l'ECS et double la mémoire de toutes les transformations ; la copie des seuls changements, mesurée à 10⁶, suffit si son seuil tient |
| **Position publiée en `f32` relative à la caméra** | 12 octets de moins | la caméra bouge à chaque image, après la publication (présentation tardive) : la position relative ne peut pas être calculée au pas ; les parties haute et basse le permettent sur la carte graphique |
| **Commandes des systèmes dans un `WorkerLocal` par participant** | déjà offert par l'ordonnanceur | ordre dépendant du vol de travail : rejeu faux sans tri |
| **Fusionner à la compilation les nœuds exclusifs voisins** (repli de la passe précédente) | une barrière de moins quand aucun nœud parallèle ne les sépare | ne couvre pas le cas fréquent où des nœuds parallèles existent mais n'ont rien à faire ce pas-ci, et perd le nom de chaque section dans les bilans ; l'enchaînement sur le même worker couvre les deux cas (`ordonnanceur.md` §3.7, §11) |
| **« Pas annulé » posé dans l'entrée pour une pause** (repli de la passe précédente) | rien à demander à l'ordonnanceur | les nœuds suivants tournent encore, plans et barrières, une fois par pause ; `EndRun` ne coûte qu'un dépôt dans le port |
| **Interroger le journal à intervalle qui s'allonge** (première passe) | aucun changement chez l'écrivain | reste une interrogation ; le réveil par l'écrivain, armé seulement quand tout dort, ne coûte rien en frame |
| **Table des pistes fixée au démarrage** (première passe) | aucune allocation | un éditeur à plusieurs aperçus la dépasse et il faudrait redémarrer |
| **Interpolation sphérique des rotations** | exacte | plus coûteuse, moins vectorisable ; l'écart de l'interpolation normalisée est borné par test |
| **Le jeu solo livré en deux pistes appariées**, pour qu'il passe par le même chemin que le multijoueur (DEC-136) | un seul mode à tester | une seconde piste, une copie de chaque action et la marche liée, payées par tout joueur solo pour rien ; le mainteneur l'a écarté (précision du 2026-11-18) : le même code de jeu et la même porte suffisent, et l'accord est prouvé par test et par banc (§12) |
| **Resimuler tout le monde à chaque correction** | rien à déclarer | hypothèse de l'étude, non mesurée : si un pas complet coûte 2 ms, 24 pas coûtent 48 ms, hors de toute image à 120 pas par seconde ; seul l'ensemble prédit rejoue (§3.15) |
| **Rejouer les effets tels quels pendant une rafale** | aucun registre | un son ou une étincelle rejoués à chaque correction ; le registre des effets émis les dédouble par clé (§3.15) |
| **Mettre le code des options dans les lots du socle de la boucle**, sous `#[cfg]` | moins de lots | ces lots appelleraient des fonctions d'`ecs.md` qui naissent après eux : une boucle entre les lots ; les points d'accroche génériques et le seul lot `frame-L9` l'évitent (§3.15) |
| **Une clé d'effet sur chaque enregistrement publié, toujours** | un seul format | le jeu solo paierait la clé et le registre pour rien ; sans l'option `rollback`, il n'y a ni l'une ni l'autre (§3.15) |
| **Une boucle locale qui sérialise déjà en P1** | elle testerait le format du fil (conseil de l'étude) | le format du fil est celui de P9 ; en écrire un en P1 en ferait deux (D12). P9 le place au même endroit, entre les deux pistes |
| **Simuler moins vite côté client pendant une rafale** (rejouer à 60 pour gagner du temps) | rafales deux fois plus courtes | change le résultat : la prédiction ne retrouverait jamais l'état du serveur (étude, « Coût d'une mauvaise prédiction ») |
| **Une cadence entière, et la vidéo à part** (seconde passe) | rien à changer | une séquence à 30 images par seconde contre une vidéo à 29,97 dérive d'environ 108 images par heure ; migrer chaque relevé et chaque document plus tard coûterait plus que deux entiers maintenant (DEC-181) |
| **Le mode image par image comme un `as_fast_as_possible` avec interpolation** (seconde passe) | aucun mode de plus | l'image dépendrait de D et de la durée des pas, donc de la machine ; `lockstep` ne devine rien : N pas, une image, la fin de l'étage attendue (§3.16) |
| **Rééchantillonner la sortie du son pour suivre l'horloge des images** (étude du son) | aucune dérive à corriger ailleurs | une hauteur qui bouge s'entend ; la dérive se corrige sur le début des sons (§3.16, point 3) |
| **Une source d'horloge par usage** (genlock, code temporel, casque, son) | chacun son chemin | quatre portes pour la même chose : un seul trait, `ExternalClockSource` (§3.16) |
| **Un quota de travail mesuré pendant le rejeu** (seconde passe) | le même régulateur partout | le rejeu dépendrait de la vitesse de la machine ; le quota d'un pas est relevé (§3.16, point 9) |
| **L'attente à minuteur réveillable de Windows écrite en P1** (seconde passe) | le bon chemin tout de suite | des appels `unsafe` sans mesure qui les justifie (DEC-086) ; le repli sûr est écrit, le dossier prêt, la crate-frontière en P2 si B1 le demande |
| **Supposer la mémoire partagée avec la carte graphique** (première passe, sur la machine de mesure) | le chemin le plus simple | faux pour une carte séparée (DEC-148) ; deux chemins écrits (§3.9) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| **C-2** | fenêtre sur 10⁴ frames de `p1-simulation` après échauffement, avec pause, frontières seules, `frame.step`, sommeil, réveil, rattrapage, changement d'échelle et de cadence de sortie (60 → 240 → 60 Hz), service sans module à installer ; hors fenêtre et comptés à part : création d'une piste, changement de la cadence de simulation, reprise d'un réglage `reload(…)` | `bench/alloc-frame` (`core.md`), test `frame_transitions_allocate_nothing` (lot `frame-L7`) | 0 dans la fenêtre ; hors fenêtre, nombre publié |
| **C-5 CPU** | (S1) piste endormie, (S2) en pause, (S3) sommeil coupé et rien ne change, à 120 pas par seconde, (S4) S1 avec `link` sans client ; 60 s, sans instrumentation ; CPU du processus, réveils vus du système, réveils du conducteur et leurs motifs, pas joués, images, allocations | banc annoncé `bench/scene-immobile-cpu` | §3.10 : comptes sur toute machine ; ≤ 1 ms/s et ≤ 25 µs par pas (S3) sur la machine de mesure ; S4 : mêmes comptes que S1 (0 réveil de plus) et CPU ≤ celui de S1 + 0,1 ms/s |
| C-5 sur une petite machine | le même banc avec l'ordonnanceur réglé à un worker de frame et un de service | `bench/scene-immobile-cpu`, profil « petite machine » | comptes de §3.10 |
| recouvrement sur quatre cœurs | `bench/frame-pipeline` avec l'ordonnanceur réglé à trois workers de frame et un de service (§3.14) | `bench/frame-pipeline`, profil « quatre cœurs » | bloqué : 0 ; D et images affamées publiés |
| recouvrement sans attente | 120 pas et 120 images par seconde (le défaut), puis 120 pas et 60 images, 10⁵ entités dont 10⁴ en mouvement : temps bloqué du conducteur, chevauchement des lots, retard des pas sur leur échéance | banc annoncé `bench/frame-pipeline` | bloqué : 0 ; retard des pas p99 ≤ 0,5 ms (TN2169) |
| rattrapage à toute cadence | un accroc de 50 ms puis de 200 ms, pas à 60, 120 et 240 Hz avec `max_ticks_per_job = auto` : pas par lot, retard rattrapé, temps abandonné | test `catchup_follows_rate` (lot `frame-L1`) ; `bench/frame-pipeline` | 4, 8 et 16 pas par lot ; 50 ms rattrapés sans abandon aux trois cadences ; 200 ms : abandon compté, au même retard (≈ 133 ms) aux trois cadences |
| fondus à toute cadence (DEC-224) | `frame.interpolation.blend_ticks` et `frame.late.blend_ticks` à `auto`, durées par défaut, pistes à 60, 120, 144 et 240 Hz ; puis un changement de cadence en marche ; puis un nombre de pas posé par l'auteur | test `blend_auto_follows_rate` (lot `frame-L6`) | 4 et 2, 8 et 4, 10 et 5, 16 et 8 pas ; nouvelle valeur au pas qui suit le nœud S6 de la nouvelle cadence ; un nombre posé reste tel quel à toute cadence |
| D et le mode `auto` | sortie d'essai à 60, 120, 144, 240 Hz (deux pas par image à 60 Hz, deux images par pas à 240 Hz) et à cadence variable simulée, pas à 120 (le défaut) et à 60 : D, α, images affamées, cas `auto` choisi, passage d'un cas à l'autre, mémoire de l'historique des images à 240 Hz | `bench/frame-pipeline` | images affamées ≤ 0,1 % ; aucun saut de τ au changement de cas ; historique des images sans allocation au passage 60 → 240 Hz |
| durée des pas, sans pic périodique (D1, `FRM-F8`) | histogramme des durées de pas et de leur retard sur l'échéance, 10⁵ pas | `bench/frame-pipeline` (lot `frame-L8`) | aucun pic à période fixe ; p99 publié |
| **C-6 face à Unreal** (fluidité) | intervalle entre deux présentations, sur CMP-1, les deux moteurs, même scène, même écran, réglages par défaut | `bench/cmp-objets-dynamiques` (P3) | écart-type et 1 % le plus lent plus faibles que ceux d'Unreal ; seuil absolu de C-6 tenu |
| **C-10** (contribution de la boucle) | images par seconde sur CMP-1, et, dans le même banc, CPU du conducteur, temps des nœuds exclusifs et de la publication par image | `bench/cmp-objets-dynamiques` (P3) | plancher de C-10 : strictement plus qu'Unreal ; part de la boucle publiée |
| **C-4** (`FRM-F2`) | efficacité parallèle du graphe du pas | `bench/ecs-scaling` (`ecs.md`) | seuil de `ecs.md` |
| coût de la boucle | §6 | `bench/frame-pipeline` | seuils de §6 |
| publication et interpolation processeur | 10³, 10⁵, 10⁶ entités en mouvement ; de 1 au nombre de workers de frame, et `frame.publish.threads` | `bench/frame-pipeline` ; test `publish_threads_default_read_at_start` (`frame-L4` : sur faits fournis, le défaut suit `memory.copy_saturation_threads` quand il est là, le niveau le plus rapide borné par les workers quand il est absent, et la mesure tourne en fond, jamais dans une frame) | publication 10⁶ ≤ 1,5 ms sur `frame.publish.threads` ; interpolation processeur proportionnelle à l'ensemble inscrit ; publié avec le débit mémoire de `prep-frame-attente` D |
| extraction sur écriture par tranche | un système qui écrit `Placement` par tranches, 10 % des valeurs changent | test `publish_copies_only_moved` | 10 % des entités publiées, pas 100 % |
| attente du conducteur | méthodes, réveils, coût d'un processus qui dort, débit mémoire | banc préparatoire `bench/prep-frame-attente`, demandé par `docs/plan/P1-bancs-preparatoires/frame.md` | Q-W1 à Q-W7 et leurs règles de décision (§3.5, §3.9, §3.10, §6) ; **mesuré sur la machine de mesure seulement** (commit mesuré `51bdf39`, versé en `838186d`) : Q-W1 et Q-W3 manquées, limites écrites ; Q-W5 tenue ; Q-W7 à remesurer au calme. **Avant la porte** : la partie A rejouée avec le conducteur en classe `critical` (Q-W2), la partie D au calme |
| rejeu exact | 10 000 pas avec un script, en temps réel à 120 images puis au plus vite, sans sortie, un worker, sommeil coupé | test `replay_is_exact_across_rates` | empreintes identiques tous les 100 pas |
| l'échelle ne change pas la simulation | 1 000 pas à l'échelle 0,25, 1 et 8 | `time_scale_does_not_change_results` | identiques |
| le sommeil est juste | `frame.idle.verify` sur 10⁴ pas | `skipped_ticks_change_nothing` | aucune écriture |
| activations | — | `clock_reader_keeps_awake`, `wake_at_wakes_on_tick` | — |
| échéance en durée | `WakeAt::after_duration` d'une demi-seconde simulée, à 60, 120 et 144 Hz ; puis un rejeu | test `wake_after_duration_is_cadence_independent` (lot `frame-L5`) | rappel au premier pas dont le début est ≥ l'instant demandé, à chaque cadence ; même pas au rejeu |
| pistes et service | deux pistes ; un service long sur l'une | `tracks_run_concurrently`, `service_does_not_stop_other_tracks`, `service_respects_budget` | chevauchement ; l'autre piste et la sortie continuent ; service coupé au budget |
| installation des graphes | une piste naît (ses deux premiers graphes compilés par le travail de fond, liés par S2), puis un module servi s'allume et s'éteint (le graphe de service change de forme) pendant que la piste joue ; un `bind` refusé par un réglage de test | test `service_graph_installed_between_lots` (lot `frame-L3`) | à la naissance, les **deux** graphes sont installés par le conducteur au retour du lot, avant le premier lot de la piste ; ensuite, le graphe de service n'est installé que par le conducteur, aucun lot de la piste en vol (`task.graph_busy` jamais rendu), le graphe de pas seulement au nœud S6 ; un `bind` refusé laisse l'ancien graphe et réessaie au service suivant |
| changement de modules | un module allumé pendant que ses graphes compilent ; au point de service suivant, S3, S6 et le conducteur agissent ensemble ; puis un arrêt, avec une liaison refusée à S6 après l'arrêt (`ordonnanceur.md`) | test `module_change_waits_for_graphs`, dans `t3dd_module`, au lot `core-L6` | rien ne bouge avant que les graphes soient prêts ; aucun pas ne joue un nœud du module arrêté, liaison refusée comprise ; aucun pas n'oublie un nœud du module installé |
| arrêt d'un module, son vidage | `module.disable` d'un module servi, au S3 du même lot que S5 (`ordonnanceur.md`) | test `stopped_module_node_plans_nothing`, dans `t3dd_module`, au lot `core-L6` | le nœud exclusif de S5 saute le module arrêté (son `ModulePresence` est à « absent ») et ne prend pour lui aucun emprunt ; S5 n'a pas de nœud par module (§3.8) |
| table des pistes | créer 20 pistes en marche | `tracks_grow_without_restart` | aucune erreur, allocations comptées hors régime |
| lot refusé | files globales réduites par un réglage de test : `run_graph_owned` rend `RunRefused` | test `refused_run_is_retried` (lot `frame-L2`) | entrée reprise, lot relancé au cycle suivant, refus compté, aucun pas perdu ni joué deux fois |
| ordre d'un pas | trace des nœuds | `step_order_is_fixed` | identique |
| budget de la frontière | `command.boundary_budget_permille` et `command.busy_retry_permille` changés par `setting.set` sur une piste, à 120 puis 60 pas par seconde ; une autre piste garde les siens | test `boundary_budget_follows_settings_version` (lot `frame-L3`) | `BoundaryInput::budget` change à la frontière qui suit l'application de la version, et seulement pour cette piste ; durées rapportées au pas nominal de la piste |
| commandes des systèmes | deux systèmes qui envoient des commandes qui ne commutent pas, 100 parties | `system_commands_order_is_total` | même ordre, même monde |
| interpolation | vérité calculée, trous, rafales, téléportation, posé ; reconstruction haute et basse à 10⁷ m ; écart de l'interpolation normalisée pour ≤ 30° par pas | `interpolation_*` | règle : écart nul ; reconstruction ≤ 1 mm ; angle publié, ≤ 0,5° proposé |
| module éteint | `module.disable` d'un module qui publie un canal | test `disabled_module_has_no_node` (lot `frame-L3`) | aucun nœud, canal rendu |
| pause et marche, même relevé (`FRM-F10`) | 100 pas joués, pause, 10 `frame.step`, reprise : les relevés de l'historique ont la même forme, une pause est un lot à zéro pas | test `pause_and_run_record_alike` (lot `frame-L6`) | mêmes champs, aucun chemin à part |
| présentation tardive et ensembles | basculer `LatePresented` et `CpuInterpolated` par `component.enable` / `component.disable`, lire par `entity.list` ; une entité immobile qui entre dans un ensemble est publiée | test `display_sets_follow_toggles` (lot `frame-L4`) | l'ensemble de l'étage de sortie égale celui du monde après chaque pas |
| deux échéances au même pas (CL-11) | deux systèmes posent `WakeAt` au même pas, dans les deux ordres | test `equal_wake_at_order_is_fixed` (lot `frame-L5`) | même ordre, même monde |
| contre-pression | sortie calée 5 puis 20 pas | `output_stall_bounded` | 5 : rien perdu ; 20 : abandon compté |
| index des segments sans croissance | sortie calée ; `frame.sim.max_ticks_per_job`, `max_backlog_ticks` et `max_pending_ticks` relevés en marche, puis `frame.sim.rate_hz` passé de 120 à 240 (le défaut dérivé de `max_ticks_per_job` double), avant et après le point de service | test `segment_index_never_grows` (lot `frame-L1`) | aucun emplacement ne porte plus de pas que sa capacité réservée ; 0 allocation avant le rechargement ; la nouvelle limite vaut après lui |
| C-8, C-9 | chaque commande de §9 appelée par le terminal, MCP et UTCP (harnais de `commandes.md`) ; chaque réglage de §9 déclaré, lu, changé, relu, refusé hors bornes (harnais de `reglages.md`) | tests `frame_commands_reachable` et `frame_settings_declared` (lot `frame-L6`) ; pour les commandes et réglages des options, `pairing_commands_reachable` (lot `frame-L9`) | 100 % |
| **solo contre pistes appariées** (DEC-136) | le même script de jeu (1 000 pas ; graine de session fixée par le test, `EngineBuilder::session_seed` ; la piste principale créée en premier dans les deux cas, donc la même `WorldSeed` pour le monde solo et pour l'autorité, recopiée au miroir ; le joueur 0 né avec chaque monde, le joueur 1 ajouté par une ligne datée `play.player.add`, appliquée au même pas dans les deux mondes de la paire ; actions datées des deux joueurs, avec `player`, `source`, `seq` et `target_tick` ; créations, destructions, tirages par `Random`) joué (1) dans un seul monde, (2) dans une paire ; empreintes par composant, rangées par nom stable et par identité, tous les 100 pas | test `solo_matches_paired`, dans `examples/p1-simulation/tests/pairing.rs` (lot `frame-L9` : il lui faut la façade et l'exemple construit avec `multiplayer-test`) | empreintes égales : solo = autorité = miroir ; `late_by` = 0 pour chaque action copiée |
| rôle `local_pair` | démarrer l'exemple construit avec `multiplayer-test`, `engine.role = local_pair` | test `local_pair_role_starts_a_pair`, dans `examples/p1-simulation/tests/pairing.rs` (lot `frame-L9`) | la piste principale créée comme en solo, puis appariée à un miroir avant le pas 0 ; le miroir est la piste principale |
| un joueur, deux sources, dans une paire | voir `commandes.md` §12 | test `script_and_ui_same_player_in_pair`, dans `examples/p1-simulation/tests/pairing.rs` (lot `frame-L9`) | mêmes empreintes dans les deux mondes, et au rejeu |
| joueurs au même pas | `play.player.add` puis `play.player.remove` envoyées au miroir, puis à l'autorité, pendant que la paire joue | test `pair_player_changes_apply_same_step` (lot `frame-L9`) | chaque changement au même numéro de pas dans les deux mondes ; aucune action refusée `play.unknown_player` à l'autorité |
| reprise d'une paire | une paire en pause ; 1 000 entités créées par l'API du monde dans le miroir seulement, `frame.resume` ; puis les mêmes créées dans l'autorité, `frame.resume` (la scène est au-dessus de la frame : le chargement d'un niveau est prouvé par `bench/session-solo`, partie « accord ») | test `pair_resumes_only_when_worlds_match` (lot `frame-L9`) | `frame.pairing_out_of_step` avec les types qui diffèrent ; puis la paire repart, au même pas dans les deux mondes |
| pause d'un groupe | deux pistes d'un même groupe (`TrackGroup`, sans l'option), l'une en avance de 6 pas ; `frame.pause`, puis `frame.step {steps: 10}`, puis `frame.resume` | test `group_pause_stops_at_common_step` (lot `frame-L6`) | les deux arrêtées au même pas, le plus avancé ; avancées ensemble de 10 pas ; reprises ensemble |
| pause d'une paire en marche | une paire qui joue, mise en pause, reprise, remise en pause, avancée de 10 pas par `frame.step` sur le miroir, reprise | test `pair_pause_step_resume_stays_matched` (lot `frame-L9`) | empreintes égales à chaque arrêt ; chaque reprise acceptée |
| marche liée sans blocage | une paire où l'autorité a 16 pas de retard (rattrapage), lots du miroir de 1 pas et de l'autorité de 8, puis l'inverse, puis des tailles tirées au hasard de 1 à 8 sur 10 000 pas ; une pause demandée pendant un rattrapage | test `pair_lockstep_never_deadlocks` (lot `frame-L9` ; `NotYet` et le réveil sont testés à `frame-L2` par `track_hook_not_yet_is_reasked`) | jamais deux pistes en attente à la fois ; avance M − A toujours entre 0 et 2J ; la pause arrête les deux au même pas ; mondes égaux |
| une horloge par paire | `frame.time_scale = 2` puis `frame.clock_mode = as_fast_as_possible` écrits sur le miroir, puis sur l'autorité ; `frame.sim.max_ticks_per_job` monté de 8 à 16 en marche, puis en pause | test `pair_follows_mirror_clock` (lot `frame-L9`) | le miroir accélère et l'autorité le suit, ses valeurs imposées ; sur l'autorité, `setting.imposed_by_authority` ; J monté en marche : aucune divergence, refus `play.pair_queue_full` comptés seulement au-delà de la file ; en pause : file réservée de nouveau, aucun refus |
| **accord entre deux builds** | le même script, avec la scène de l'exemple chargée dans chaque piste, dans `p1-simulation` construit **sans** les options du multijoueur (le jeu solo livré) puis **avec** (`paired-tracks`, `rollback`), en paire | `bench/session-solo`, partie « accord » (lot `frame-L10`) | empreintes égales tous les 100 pas ; c'est la preuve que la logique est la même |
| **coût nul en solo** | `p1-simulation` en solo à un seul monde, 64 actions de jeu par pas (la commande `demo.move` de l'exemple, `ecs.md` §14) : la porte et le nœud 1 avec l'estampille, contre un témoin du banc sans estampille ; puis le pas entier ; puis le binaire | `bench/session-solo`, parties « porte », « pas », « binaire » (lot `frame-L10`) | « porte » et « pas » : aucun écart au-delà du bruit (DEC-103) `[à mesurer : bench/session-solo]` ; « binaire » : la marque dit `rollback`, `paired-tracks`, `replication` absentes ; **aucun des marqueurs des options** n'est dans les octets du build solo livré — chaque option porte un marqueur, une chaîne `t3dd-option:<crate>:<option>` que lit (par `core::hint::black_box`) la fonction d'entrée du code de l'option ; il est donc dans le binaire si et seulement si ce code y est, sur toute plateforme et avec tout éditeur de liens, sans attribut propre à l'un d'eux (`#[used]` ne suffit pas : il ne garde une donnée que dans le fichier objet, « l'éditeur de liens reste libre de la retirer », Rust Reference, « The used attribute », https://doc.rust-lang.org/reference/abi.html, lu le 2026-11-18) ; on vérifie d'abord sa présence dans le build multijoueur, sans quoi le contrôle passerait à vide ; chaque marqueur est écrit par le lot qui écrit le code de son option (`commandes-L1` pour les deux de `t3dd_command`, `ecs-L3` pour `replication`, `ecs-L10` pour `rollback` de `t3dd_ecs`, `frame-L9` pour les deux de `t3dd_frame`) — ; et, sur un build de la même configuration qui garde ses symboles, aucun symbole témoin (`rollback_to`, `capture_nodes`, `PairQueue`, `PlayLog`, `EffectLedger`) ; seuil 0 ; tailles des deux builds publiées |
| rendre une piste `predicting` | la même partie de 1 000 pas jouée sur une piste ordinaire et sur une piste rendue `predicting` au pas 0, sans aucune entité `Predicted` ; puis `frame.resim.enable` sur le miroir et sur l'autorité d'une paire | tests `resim_enable_changes_nothing`, `resim_enable_refused_in_group` (lot `frame-L9`) | empreintes égales tous les 100 pas ; `frame.resim_in_group` pour les deux pistes de la paire |
| resimulation sans changement | une piste rendue `predicting` par `frame.resim.enable`, en portée `all` puis en portée `marked` avec des entités `Predicted` ; revenir 24 pas en arrière, rejouer les mêmes actions | `resim_without_change_is_identity` (lot `frame-L9`) | mêmes empreintes qu'avant le retour |
| resimulation sans entité prédite | une piste rendue `predicting` en portée `marked`, dont aucune entité ne porte `Predicted`, des systèmes prédits qui écrivent à chaque pas ; `frame.resim.run` de 24 pas ; puis la moitié des entités marquées, le même retour | `resim_on_unmarked_track_is_identity` (lot `frame-L9`) | monde égal à celui d'avant le retour dans les deux cas |
| rien ne sort deux fois | une rafale de 12 pas qui rejoue des actions qui émettent des effets et des sujets | `resim_has_no_outside_effects` (lot `frame-L9`) | aucune enveloppe ; aucun sujet sauf `frame.resimulated` ; une publication, au dernier pas ; effets à clé connue sautés, clé neuve émise en retard ou jetée selon `frame.effects.late_max_ms`, clé disparue annulée |
| rafale étalée | une rafale estimée à trois fois son budget | `resim_spreads_over_lots` (lot `frame-L9`) | jouée en plusieurs lots, aucun pas joué deux fois ni sauté, retard compté, monde final égal à celui d'une rafale d'un seul lot |
| rembobiner | une piste rendue `predicting`, `frame.rollback.restore` à 10 pas en arrière, avec des actions datées en attente ; puis 10 pas ; puis la même commande sur une piste qui n'est pas `predicting` | `rollback_restore_rewinds_clock_and_log` (lot `frame-L9`) | monde, horloge et journal au pas visé ; actions datées appliquées à leur pas ; refus hors fenêtre ; `frame.no_rollback_window` ; enveloppe marquée destructrice |
| rembobiner sans marquer | une piste solo rendue `predicting` en portée `all`, aucun `Predicted` posé ; 200 pas où des systèmes `predicted` font naître et détruire des entités ; `frame.rollback.restore` au pas 100 ; puis `frame.resim.enable` sur un monde où un système non prédit écrit un type prédit | test `rewind_all_scope_restores_births_and_deaths` (lot `frame-L9`) | empreinte des types `predicted` du monde rembobiné égale à celle relevée au pas 100 (les entités nées après ont disparu, les détruites sont revenues avec leur handle) ; puis `frame.resim_unpredicted_writer` |
| règle de la portée `all` | (1) un système non prédit dont le `DeferredWriter` crée un type prédit, puis un qui ne déclare pas ses types ; (2) un système prédit qui écrit une ressource non prédite ; (3) un système prédit qui fait naître une entité sans type prédit, puis un retour et une rafale ; (4) la piste rendue `predicting`, puis un module allumé qui apporte le système du cas (1) | `resim_rejects_unpredicted_structural_writer`, `resim_rejects_predicted_writer_of_local_type`, `resim_spawn_by_predicted_system_not_duplicated`, `resim_check_reruns_on_recompile` (lot `frame-L9`) | (1) et (2) : `frame.resim_unpredicted_writer`, qui nomme le système et le type ; (3) l'entité retirée au retour, refaite une seule fois ; (4) l'allumage refusé, le graphe d'avant gardé |
| rembobiner en une commande | `p1-simulation` lancé avec `--set frame.rewind.from_start=true` (le réglage n'agit qu'au lancement), 300 pas, `frame.rollback.restore {tick: 100}` seul ; puis `frame.resim.enable` sur un monde sans type prédit | `rewind_from_start_needs_one_command` (lot `frame-L9`, dans `examples/p1-simulation/tests/pairing.rs`), `resim_enable_refused_without_predicted_types` (lot `frame-L9`) | l'empreinte des types prédits égale à celle du pas 100, et la réponse compte ce qui a été remis ; puis `frame.resim_nothing_to_track` |
| position monde dans une rafale | une hiérarchie de 3 niveaux, un système prédit qui lit la position monde d'un enfant et en déduit un mouvement ; `frame.resim.run` de 24 pas | `resim_reads_world_position_like_first_pass` (lot `frame-L9`) | empreintes identiques à celles du premier passage |
| position monde après un retour | une piste en pause, `frame.rollback.restore` de 30 pas, puis `entity.get` sur des entités d'une hiérarchie | `rewind_keeps_world_position_coherent` (lot `frame-L9`) | `GlobalPlacement` égal à la propagation du `Placement` remis |
| publication après un retour | une rafale, puis un retour, sur des entités qui bougent ; lecture de la publication suivante | `rewind_publishes_a_teleport` (lot `frame-L9`) | bit de téléportation posé sur les entités remises ; aucune valeur interpolée entre l'ancienne et la nouvelle |
| retour avant un chargement | un lot d'origine `Service { owner: "scene" }` appliqué au pas 50 (le chargement d'un niveau), puis `frame.rollback.restore` au pas 40, puis au pas 60 ; puis un lot `World` d'un système prédit au pas 70 et un retour au pas 65 | `rewind_before_load_refused` (lot `frame-L9`) | au pas 40 : `ecs.rollback_before_load` avec le pas 50 et le service `scene` ; au pas 60 : accepté ; au pas 65 : accepté, le lot `World` défait |
| coupe d'un lot du jeu | un système exclusif prédit applique au pas 10 un lot `World` de 10⁵ lignes (`ecs.apply.world_batch_rows_per_step = 16 384`), joué en solo, dans une paire, puis rejoué par une rafale | `world_batch_same_cuts_solo_pair_burst` (lot `frame-L9`) | mêmes pas de coupe (7 pas) dans les trois cas, mêmes empreintes, aucun pas au-delà de la borne |
| sans allocation | copie appariée de 64 actions par pas ; nœud 1 d'une rafale ; `EffectLedger::admit` sur 10⁴ effets ; puis, dans une piste `predicting`, `frame.effects.max_per_step` + 1 effets dans un pas | `paired_forward_allocates_nothing`, `burst_boundary_allocates_nothing`, `effect_ledger_allocates_nothing`, `effects_over_step_bound_dropped` (lot `frame-L9`) | 0 allocation en régime établi ; le surplus jeté et compté, aucun effet émis deux fois |
| phase d'envoi | le gabarit du pas avec et sans un module qui y pose un nœud | `send_phase_has_no_node_without_net` (lot `frame-L3`) | sans module : aucun nœud, même nombre de nœuds que sans la phase |
| points d'accroche vides | une piste sans crochet de piste, de frontière ni de réglages, seule dans son groupe, un graphe sans variante | `hooks_cost_nothing_when_empty` (lots `frame-L2`, `frame-L3`) | même graphe et même nombre d'opérations par pas qu'avant DEC-136 |
| rafales, mesurées | sur une piste rendue `predicting` : rafales de 1, 12, 24 pas ; ensembles prédits de 2 000 et 20 000 entités parmi 100 000 ; à 120 pas par seconde | **`bench/resimulation`** (banc annoncé, lot `frame-L10`) | rafale de 24 pas sur 2 000 entités ≤ 4,2 ms, cible `[à mesurer]` ; 0 allocation |


**Tests et mesures de la seconde passe** (2026-11-18, §3.16) :

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| cadence rationnelle sans dérive | une piste à 24000/1001, 30000/1001 et 60000/1001 pendant 24 h simulées ; une à 120 | `rational_rate_never_drifts` (`frame-L1`) | instants égaux à la fraction exacte ; à 120, mêmes instants qu'avec la formule entière ; l'inverse rapporté à l'ancre (`tick_at`, §3.3) rend `k` pour `tick_start(k)` et pour `tick_start(k + 1) − 1 ns`, à chaque pas, après un changement d'ancre compris |
| coût du temps rationnel | coût par pas face à la cadence entière | **`prep-temps-rationnel`** (avec `core.md`) | règle de `core.md` §12 |
| image par image | 10⁵ images en `lockstep`, deux lancements, à 1 puis 8 workers, avec des durées d'image tirées au hasard | `lockstep_output_is_a_function_of_image_number` (`frame-L7`) ; **`prep-image-par-image`** (étude, B2 ; fiche écrite dans `docs/plan/P1-bancs-preparatoires/frame.md`, `5ba746a`) | empreintes de la sortie d'essai identiques au bit près ; aucune image sautée ; aucun temps abandonné |
| horloge extérieure | une source d'essai qui bat à 24000/1001, puis se tait, puis revient | `external_clock_drives_steps`, `clock_source_loss_falls_back_visibly` (`frame-L2`) | pas et images au battement ; `realtime` après `frame.clock.external_timeout_periods`, sujet émis ; reprise au retour |
| extraction à un instant | des instants entre deux pas, sur un pas, hors des états gardés ; un obturateur de 4 instants en `lockstep` | `sample_at_instant_is_exact_between_steps`, `shutter_instants_use_kept_steps` (`frame-L4`) | valeurs égales à la vérité calculée ; refus `frame.instant_not_kept` hors des états |
| deux étages de sortie | l'étage d'essai à 120 et à 24, chacun avec des réglages de portée `output` | `two_output_stages_keep_their_rates` (`frame-L2`) | chacun à sa cadence et à ses réglages ; un seul maître de phase ; période visée = la plus courte |
| plusieurs vues, une lecture | 1, 2 et 8 vues sur 10⁵ entités qui bougent | `publish_reads_world_once_for_n_views` (`frame-L4`) | lignes du monde lues une fois par pas, quel que soit le nombre de vues |
| code temporel comme base de temps | une source d'essai qui porte un code temporel ; une commande datée sur ce code | `timecode_source_is_a_time_base` (`frame-L6` : gabarit du pas de L3, base de temps inscrite par L6) | appliquée au pas où le code tombe ; même résultat au rejeu |
| `follow_sim` | horloge de présentation simulée à cadence variable, qui le permet puis non | `interpolation_follow_sim_when_allowed` (`frame-L4`) ; **B7** (`bench/frame-pipeline`, « allure ») | α = 1 quand permis ; refus dit sinon ; le défaut final se décide en P2 |
| marqueurs et horloge de présentation vides | une piste sans puits de marqueurs ni horloge réelle | `hooks_cost_nothing_when_empty` (étendu, `frame-L2`) | même nombre d'opérations par image qu'avant |
| précision de l'attente | 10⁴ réveils | `waiter_precision_is_reported` (`frame-L2`) ; `helper_sleep_waiter_wakes_early_and_on_time` (`frame-L2`, CI des trois systèmes) | p99 et p99,9 rendus ; réveil avant l'échéance sur commande ; échéance tenue |
| attente sous Windows et Linux | `park_timeout`, `sleep`, minuteur à haute résolution, marge de minuterie, à 120 et à 480 Hz | **B1**, partie « Windows et Linux » de `prep-frame-attente` (fiche écrite, `5ba746a`) | conçue, non mesurée ; règle : p99 sous 250 µs sans dérive, sinon l'attente propre à la plateforme |
| familles à budget | une famille à cadence « un pas sur 4 » et à quota ; un rejeu sur une machine bridée | `family_cadence_spreads_by_phase`, `family_substeps_run_n_times`, `family_never_slows_the_step`, `family_duplicate_refused` (`frame-L3`) ; `family_quota_is_recorded_and_replayed` (`frame-L6`, qui tient l'historique) | charge étalée ; même monde au rejeu ; durée du pas sous son budget, le reste reporté |
| le débogage ne change rien | 1 000 pas rejoués avec tous les outils de P1 allumés, puis éteints | `debug_tools_change_nothing` (`frame-L9`, où existe le dernier outil, `frame.pairing.compare`) | empreintes identiques |
| entrée datée d'une cellule (troisième passe) | un module témoin fait entrer une cellule au pas 50 par une fonction pure ; retour au pas 40, rafale | `dated_cell_entry_replays_under_rewind` (`frame-L9`, avec `ecs-L10`) | cellule défaite puis rejouée à l'identique ; plancher inchangé |
| étape « interface » (troisième passe) | sans module `ui` ; puis une interface témoin qui dépasse son budget | `ui_stage_absent_without_module`, `ui_stage_never_waits_over_budget` (`frame-L4`) | aucun nœud sans module ; l'image part à l'heure avec l'interface d'avant, sujet émis |
| horloge des effets (troisième passe) | 10⁶ images à cadences mêlées ; pause, échelle, saut, préchauffage ; `lockstep` à 24000/1001 avec des effets à 60 | `effect_clock_has_no_drift`, `effect_clock_lockstep_is_a_function_of_image_number` (`frame-L4`) | aucun pas perdu ni doublé ; le même nombre de pas pour le même numéro d'image |
| échange du code (troisième passe) | un double de `CodeSwap` (sans `t3dd_module`, qui vient après ce lot) qui note quand il est appelé et dort plus que le plafond | `code_swap_hook_runs_between_steps` (`frame-L3`) | appelé entre deux pas, jamais pendant ; `frame.reload_overran` au-delà du plafond ; aucun appel sans crochet |
| visée datée (troisième passe) | une visée lue au dernier instant, envoyée en commande ; rejeu | `aim_intent_dated_to_the_shown_step` (`frame-L6`) | la commande porte le pas de l'image affichée ; même résultat au rejeu |
| fenêtres de l'éditeur (troisième passe) | deux étages, l'un `on_demand` sans changement pendant 10 s, l'autre à cadence réduite | `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output` (`frame-L4`) | zéro image au repos ; chaque étage à sa cadence |
| image conduite par l'hôte (troisième passe, DEC-211) | un hôte d'essai appelle `run_one_image` à 60 Hz, piste à 120 pas par seconde, 10⁴ images | `host_driven_image_never_waits` (`frame-L2`) | deux pas par image, zéro attente, aucun pas perdu ni doublé |
| temps du GPU dans la charge | un étage d'essai qui rapporte une durée GPU simulée | `frame_load_reports_gpu_when_given` (`frame-L2`) | `FrameLoad` et `frame.status` disent le côté qui limite |
| erreur d'animation, premier pas après repos, énergie par image, profils de cœurs, 480 Hz | sortie d'essai à 60, 120, 240, 480 Hz et à cadence variable ; repos de 0,2, 1 et 5 s puis 120 pas ; énergie par image avec rotation étalonnée, nulle, fixe ; profils à 2, 4 et tous les cœurs | **B6, B7, B8** et le cas à 480 Hz, dans `bench/frame-pipeline` (`frame-L8`) | publiés ; si le premier pas après repos dépasse deux fois le suivant, un maintien de fréquence s'étudie ; la cadence de 120 reste partout jusqu'à B8 (DEC-154) |

Exemple : `examples/p1-simulation`. Ce design y apporte la piste principale, l'étage de sortie
d'essai, les réglages de projet de l'exemple et un script de rejeu.

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures préparatoires (DEC-223, qui remplace l'ordre
de DEC-107). Chaque point qui attendait une mesure porte ici **le défaut que le code prend en
attendant** (l'option la plus probable d'après les mesures et essais déjà faits, sur la seule machine
de mesure, DEC-148), **le banc qui tranchera** et **la règle qui choisira** : sauf mention, DEC-103 et
DEC-130, l'option plus rapide au-delà du bruit de la règle commune l'emporte, sans seuil relatif, et
dans le bruit le défaut reste. Chaque défaut est un réglage déclaré, ou une forme cachée derrière une
interface de ce design (DEC-105) : changer d'option plus tard est un changement de valeur, par
amendement, jamais une réécriture. Aucun nouveau banc n'est lancé avant la validation ; les parties A et
D de `prep-frame-attente` sont dans la série de nuit déjà prête.

**Points à trancher par la mesure**

| # | Point | Défaut pris en attendant | Banc qui tranche | Règle |
|---|-------|--------------------------|------------------|-------|
| TM-F1 | attente du conducteur avec sa classe posée (Q-W1, Q-W2) | `frame.wait.method = park` hors de Windows et de Xbox (`helper_sleep` là, §3.16), `frame.wait.spin_margin_us = 0` ; la précision mesurée écrite comme limite (environ un quart de l'attente, jusqu'à environ 5 ms, macOS) et publiée (§3.5) | `prep-frame-attente`, partie A rejouée avec la classe du conducteur posée (série de nuit) | budgets absolus de Q-W1 (p99 ≤ 250 µs, p99,9 ≤ 1 ms, sans dérive ; sinon la plus petite marge active sous 50 µs pour au plus 2 % d'un cœur ; aucune : `park` et sa limite) ; entre méthodes qui tiennent, DEC-130 |
| TM-F2 | colonnes à double tampon (Q-W7) | **pas de double tampon** : copie des seules entités qui ont bougé, sur `frame.publish.threads = auto` (§3.9) | `prep-frame-attente`, partie D au calme (série de nuit) | budget absolu de Q-W7 : 10⁶ entités publiées sous 1,5 ms au meilleur nombre de threads ; manqué au calme, l'amendement « colonnes à double tampon » est proposé (il touche aussi `ecs.md`) ; la publication ne lit les colonnes que par les marques et le placement d'`ecs.md`, et les voies ne changent pas |
| TM-F3 | le cycle image par image (DEC-181) | le cycle `lockstep` écrit au §3.16 point 2, codé par `frame-L2` sans attendre le banc | `prep-image-par-image` (fiche écrite, banc pas écrit) | une vérification : identité au bit près, aucune image sautée, aucun temps abandonné ; un écart est un défaut corrigé par amendement ; délai et mémoire publiés sans seuil |
| TM-F4 | durée de rattrapage (`frame.sim.catchup_span_ms`) | 67 ms, par la règle écrite au §3.6 (borne basse des défauts publiés, latence la plus basse) | `bench/frame-pipeline` (`frame-L8`), rattrapage à 60, 120, 240 Hz | **ne peut que monter** : 67 reste s'il n'abandonne aucun temps sur les retards ordinaires mesurés (p99,9, sans accroc provoqué) ; sinon la plus petite durée au-dessus qui les couvre, le retard total (deux lots) sous 333 ms, soit au plus 166 ms par lot |
| TM-F5 | valeur des fondus (`frame.interpolation.blend_span_ms`, `frame.late.blend_span_ms`) ; leur unité, la durée, est tranchée par DEC-224 (question 5 (a) ci-dessous) | 67 et 33 ms, soit `blend_ticks = auto` : 8 et 4 pas à 120 pas par seconde, 4 et 2 à 60, 16 et 8 à 240 | `bench/frame-pipeline` (aucun saut de τ à 60, 120, 144, 240 Hz) ; `bench/latence` (P2) | le plus court qui ne montre aucun saut de τ ; la latence d'entrée la plus basse au-delà du bruit (DEC-130) |
| TM-F6 | les budgets et valeurs marqués `to_measure:` ou `[à mesurer : …]` des bancs annoncés de P1 : cycle du conducteur ≤ 2 µs (§3.5), pas vide ≤ 25 µs (§3.7, §3.10), coût des barrières (risque ci-dessous, `bench/ordonnanceur`, « pas vide »), fenêtre et marges de D (§9), budget du service (§9), historique (§9), rafales et session solo (§3.15) | les valeurs écrites aux lignes de §9 et aux sections nommées | `bench/frame-pipeline`, `bench/scene-immobile-cpu` (`frame-L8`) ; `bench/resimulation`, `bench/session-solo` (`frame-L10`) ; `bench/ordonnanceur` (`ordonnanceur-L6`) | DEC-130 entre deux valeurs ; les budgets absolus restent des budgets, et un budget manqué est un défaut corrigé avant de rendre (DEC-080) |
| TM-F7 | ce qui se mesure dans un chantier suivant : seuil de la voie « processeur » de l'interpolation (P3), retard d'un son en P6b, cadence et pas des effets (P6b) | les valeurs écrites (§3.9, §3.16 point 11, §3.17 point 3) | les bancs de P3 et de P6b | celle de chaque ligne ; hors de P1 |

**Défauts corrigés le même jour** :

| Défaut | Où | Correction |
|--------|----|------------|
| la durée de rattrapage reprise de Trillion3D sans raison à elle (origine non établie, DEC-073) | §3.6, §9 | une règle écrite (borne basse des moteurs publiés : Godot, Bevy, Unity, sources lues le 2026-11-19), et la mesure qui la confirmera (TM-F4) ; la question n'est plus posée au mainteneur |
| « avant la porte » : la partie A rejouée, Q-W7, la question du double tampon, les réponses de `prep-image-par-image` attendues par `frame-L2` | §3.5, §3.9, §3.16, §10, §14 | points à trancher par la mesure, chacun avec son défaut ; `frame-L2` n'attend plus `prep-image-par-image` |

**Ce que les lots en attendent** : rien de neuf à coder. `frame-L2` code `park`, la limite publiée et
le cycle `lockstep` ; `frame-L4` la publication sans double tampon ; `frame-L6` déclare les défauts
ci-dessus, les deux réglages de durée des fondus (`frame.interpolation.blend_span_ms`,
`frame.late.blend_span_ms`) et la règle `auto` des deux fondus (question 5 tranchée en (a) par
DEC-224) ; `frame-L4` ne change pas.

### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où

Source : la relecture de cohérence des designs soumis de P1, vérifiée dans le texte et, pour les
chiffres, dans `bench/resultats/P1/prep-frame-attente.json`. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| cinq nœuds exclusifs par pas ; nœud 8 « exclusif puis parallèle » | §3.7, §5, §13 | au moins six (1, 4, 6, 8a, 8b, 10), plus les systèmes `exclusive` ; le seuil de 25 µs est un budget absolu tiré de C-5, inchangé |
| un pas jamais refermé sur une pause ou une faute | §3.7 | la pause se décide **avant** l'étape (f) du nœud 1, le pas n'est pas ouvert ; sur `Failed`, `FrameCompletionPort::finish` appelle `World::abandon_step()` sur le worker, jamais chez le conducteur ; le monde revient toujours hors d'un pas ; tests `paused_run_never_opens_step`, `failed_step_closed_before_world_returns` (`frame-L3`) |
| « plan nul » d'un nœud exclusif | §3.7, §3.8 | un nœud exclusif n'a pas de plan : sans travail, il rend `Continue` ; tout nœud d'un module absent finit sur place |
| budget de `install` égal au lot entier dans `core.md` | §3.8, §9 | les budgets des nœuds sont des parts du budget du lot ; `module.install_budget_fraction` est une part du lot, comme `core.md` le définit |
| troisième graphe sans lieur ni installeur | §3.8, §3.15 | lié et installé par S6, lié par S2 pour une piste qui naît `predicting` ; `frame.resim.enable` attend le point de service suivant |
| nom du budget du lot | §3.6 | `frame.service.budget_fraction` |
| commit de la mesure de `prep-frame-attente` | §10, §12, §13 | « commit mesuré `51bdf39`, versé en `838186d` » |
| coût du réveil éveillé | §3.5 | 68 à 119 ns (67,9 ns réveilleur qui calcule, 119,5 ns au repos) ; raccord avec le budget de `unpark` de `ordonnanceur.md` (≤ 5 µs au p99) |
| marques `[à mesurer]` et `[à vérifier]` déjà tranchées | §2, §3.5, §3.9, §3.10, §10, §13 | retirées, avec le renvoi à la mesure ou à la source ; « 68 à 119 ns » aussi au §6 |
| contre-relecture : l'appel d'`abandon_step` dans le port de `frame-L2`, qui ne dépend pas d'`ecs-L4` | §3.7, §4, §14 | crochet de fin d'exécution `RunEndHook` : l'emplacement et l'appel à `frame-L2`, le crochet du lot de pas à `frame-L3` ; tests répartis entre les deux |
| contre-relecture : S5 « plan nul » d'un module arrêté | §12 | le nœud exclusif de S5 saute le module |
| contre-relecture : corrections de `core.md` annoncées, déjà faites (`11d31d1`) | §3.8, §13 | annonces retirées |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels, du code de jeu et de l'éditeur (DEC-185 à DEC-210). P1 prévoit, il ne code pas les chantiers
suivants. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-MON-5, DEC-169, DEC-195 : une cellule entre au pas N comme une commande | §3.17 point 1 ; L9 | rien de neuf dans la boucle : la file datée, l'étape (a′), l'origine `BatchOrigin::Cell` d'`ecs.md` | `dated_cell_entry_replays_under_rewind` |
| T-UI-2 : étape « interface » à budget | §3.17 point 2, §4, §9 ; L4 | `InterfaceStage`, `frame.ui.budget_permille`, `frame.ui_over_budget` | `ui_stage_absent_without_module`, `ui_stage_never_waits_over_budget` |
| T-EFX-25 : horloge des effets | §3.17 point 3, §4, §9 ; L4 | `EffectClock`, `frame.effects.rate_hz`, `max_steps_per_image`, `follow_game_pause` | `effect_clock_has_no_drift`, `effect_clock_lockstep_is_a_function_of_image_number` |
| T-AUD-4, T-AUD-14 : horloge du son, son annulé | §3.16 points 3 et 11, §3.17 point 4 | rien de plus | tests de la seconde passe |
| T-JEU-5, T-JEU-6 : échange du code dans le lot de service | §3.17 point 5, §4, §9 ; L3 | `ServiceHook::CodeSwap`, `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille`, `frame.reload_overran` | `code_swap_hook_runs_between_steps` |
| étude du code de jeu : visée relue au dernier instant, intention datée | §3.17 point 6 ; L6 | la lecture tardive (§3.12) envoyée en commande datée | `aim_intent_dated_to_the_shown_step` |
| T-JEU-25 : un seul format de test de jeu | §3.17 point 7 | rien de neuf : relevé et empreintes | — |
| étude de l'éditeur (DEC-207) : un rythme par fenêtre, redessin à la demande, rien en dur | §3.17 point 8, §9 ; L4 | `frame.output.redraw`, `frame.output.background_rate_hz` (portée `output`) | `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output` |
| DEC-211, DEC-215, T-WEB-4 (les deux chemins de l'export web) : une image à l'heure de l'hôte, la page ou la boucle de Trillion3D | §3.17 point 9, §4 ; L2 | `ConductorDrive::Host`, `run_one_image` : une façon de conduire la boucle, pas une source d'horloge | `host_driven_image_never_waits` |
| demandes d'`ecs.md` (troisième passe) : `BatchOrigin::Cell` coupé par des comptes ; un seul plafond de pause, photo complète comprise ; âge d'un effet déduit ; interface dans un monde hors de la photo | §3.17 points 1, 2, 3, 5 | rédaction alignée | — |
| mesures de `prep-frame-attente` (commit mesuré `51bdf39`, versé en `838186d`, machine de mesure seulement, DEC-148) | §3.5, §3.9, §3.10, §5, §9, §12 | Q-W1 : retard d'un quart de l'attente, `park` reste le défaut, limite écrite, `frame.wait.spin_margin_us` à 0 ; Q-W2 : classe `critical` demandée, partie A à rejouer avant la porte ; Q-W3 : coût du réveil écrit, réveil sur demande ; Q-W5 : C-5 tenable ; Q-W7 : `frame.publish.threads`, défaut tiré du fait `memory.copy_saturation_threads` (mesuré en fond, publié par la façade, rangé par machine dans `os.user_cache_dir`), repli sur le niveau de cœurs le plus rapide borné par les workers tant qu'il est absent | `publish_threads_default_read_at_start` ; remesures A et D |
| **question ouverte** : le double tampon de colonnes (§11) (depuis : point à trancher par la mesure TM-F2, 2026-11-19) | §3.9 | ne se décide qu'après la remesure de la partie D de `prep-frame-attente` au calme | partie D au calme |
| T-JEU-5 : plafonds par rapport au pas | §3.17 point 5, §9 | `frame.reload.max_pause_steps` (en pas, remplace `frame.reload.max_pause_ms`) et `frame.reload.snapshot_max_permille` (fraction du pas, pour la photo) | `code_swap_hook_runs_between_steps` |
| remarques de la contre-relecture : Xbox sur une seule ligne de la table d'attente ; `rustix` nouveau sous Android | §3.16 point 7, §10 | table et ligne de dépendance corrigées | — |

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : DEC-181 et l'étude `etude-usages-hors-jeu.md` §9.3 ; l'étude verrouillée
`etude-p1-ordonnanceur-frame.md` (§4, lots de la boucle) et DEC-154 ; l'étude
`etude-affichage-latence.md` §7 ; DEC-173 ; DEC-142, DEC-148 ; les études du son, des PNJ, de la
physique, de l'animation et du débogage. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : `frame.sim.rate_hz` et `frame.output.rate_hz` en cadence rationnelle | §3.3, §3.16 point 1, §4, §9 ; `frame-L1`, `L6` | `Rate` dans `TrackSpec` et l'ancre ; formule en `den/num` | `rational_rate_never_drifts` ; `prep-temps-rationnel` |
| relecture de conformité de la seconde passe | §3.16 points 2, 3, 7, 9 ; §4 ; §9 ; §12 ; §14 | `frame.output.rate_hz` facultatif (vide = aucune sortie) ; le format du code temporel vient de la source ; `FamilyCadence::SubSteps` (T-PHY-2) ; un seul nom de budget par famille et la grammaire du nom (avec `ecs.md`) ; `frame.wait.method` d'une seule règle ; `frame.wait.helper_threads` ; `FutexDeadlineWaiter` sous Linux si B1 le demande ; délai de `lockstep` publié sans budget ; sources de Rust 1.100.0 ; tests déplacés (`timecode_source_is_a_time_base` et `family_quota_is_recorded_and_replayed` à L6, `debug_tools_change_nothing` à L9) ; propriété de `src/pacing/**`, `src/clock_source/**` (L2), `src/family/**` (L3) | `family_substeps_run_n_times`, `family_duplicate_refused` |
| DEC-181 : mode image par image | §3.3, §3.16 point 2, §9 ; L1, L2, L7 | `lockstep`, N pas par image, fin de l'étage attendue, rien sauté ni deviné | `lockstep_output_is_a_function_of_image_number` ; `prep-image-par-image` |
| DEC-181, étude du son : horloge dirigée de l'extérieur, dont l'horloge du son ; dérive corrigée au début des sons, jamais par rééchantillonnage | §3.16 point 3, §4, §9 ; L2 | `external`, `ExternalClockSource` sur un fil « périphérique », repli visible | `external_clock_drives_steps`, `clock_source_loss_falls_back_visibly` |
| DEC-181 : extraction à un instant arbitraire, plusieurs instants par image | §3.16 point 4, §4 ; L4 | `sample_at`, `sample_many` ; refus hors des états gardés | `sample_at_instant_is_exact_between_steps`, `shutter_instants_use_kept_steps` |
| DEC-181 : plusieurs étages de sortie | §3.16 point 5, §4, §9 ; L2 | `add_output_stage`, cadence à clé par étage, maître de phase | `two_output_stages_keep_their_rates` |
| T-LAT-8, DEC-154 : horloge de présentation et marqueurs, crochets seuls ; heure d'affichage visée ; entrée datée par le système | §3.9, §3.12, §3.13, §3.16 point 6, §4, §9 ; L2, L4 | `PresentationClock`, `PacingMarkers`, `LatePresentation` reçoit l'heure visée | `hooks_cost_nothing_when_empty` |
| T-CPU-21, DEC-154 : `follow_sim` ajouté à `auto` ; défaut en P2 | §3.9, §9 ; L4 | cinquième cas, actif seulement si l'horloge le permet | `interpolation_follow_sim_when_allowed` ; B7 |
| T-CPU-17, DEC-154 : attente précise par plateforme ; dossier d'`unsafe` de Windows préparé | §3.13, §3.16 point 7, §10 ; L2 | précision rendue ; `HelperSleepWaiter` écrit ; dossier du minuteur réveillable ; marge de minuterie sous Linux | `waiter_precision_is_reported`, `helper_sleep_waiter_wakes_early_and_on_time` ; B1 |
| écrans de 240 à 480 Hz | §3.14, §12 ; L8 | cadence lue, cas de banc à 480 Hz | `bench/frame-pipeline` |
| T-CPU-22 : bancs d'allure élargis ; cadence de 120 partout jusqu'au banc d'énergie | §12 ; L7 (repos puis reprise), L8 | erreur d'animation, premier pas après repos, énergie par image, profils | B6, B7, B8 |
| DEC-173 : le budget lit le temps du GPU | §3.16 point 8, §4 ; L2 | `FrameLoad` par étage et par image | `frame_load_reports_gpu_when_given` |
| études des PNJ, de la physique, de l'animation : famille de systèmes à cadence et à budget ; IA des PNJ système d'autorité | §3.16 point 9, §4, §9 ; L3 | `SystemFamily`, porte de cadence, quota relevé | `family_*` (trois tests) |
| DEC-144, étude du débogage : le débogage ne change rien ; contenu d'un enregistrement ; empreinte tous les M pas ; tampons de débogage par la publication | §3.11, §3.16 point 10, §9 ; L6, L7, L9 | `frame.fingerprint.every_ticks` (L6) ; contenu écrit (L6, L7) | `debug_tools_change_nothing` (`frame-L9`) |
| étude du son : `frame.effects.late_max_ms` à mesurer en P6b ; fondu de correction | §3.16 point 11, §9 ; L9 | `frame.effects.cancel_fade_ms` | P6b |
| DEC-142, DEC-148 : rien supposé de la mémoire ni de l'écran ; chemins par plateforme | §3.9, §3.16 point 12 | deux chemins (mémoire partagée, carte séparée) ; table par plateforme | tests de CI ; P2 |

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux ; les deux pistes appariées servent l'hébergement local, le test local à
plusieurs et la preuve que solo et multijoueur s'accordent, pas le jeu solo livré. Sources :
`docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md` (« Un seul serveur, trois tailles »),
l'étude `docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| rôles des pistes | `authority`, `mirror`, `predicting`, `view` (lot `frame-L1`) ; le jeu solo livré a une seule piste `authority` | §1, §3.4, §3.15, §4 |
| pas rejouable | ce qui sort d'un pas (enveloppes, sujets, publication, effets) et ce qu'il en fait quand il est rejoué ; clés et registre des effets sous l'option `rollback` seulement : le solo ne paie pas de clé | §3.15, §4 |
| actions de jeu à la frontière | étape (a′) du nœud 1, ordre des estampilles, hors budget ; accordée avec `commandes.md` §3.16 ; les entrées de P2 deviennent des actions de jeu, l'entrée brute reste à l'affichage | §3.7, §3.15 |
| pistes appariées | option `paired-tracks` (le test, et l'hébergement d'un jeu livré) : **un** miroir par autorité en P1, avec la raison ; naissance d'un miroir à côté de la piste principale (même graine de rang) ; copie des actions par la `PairQueue` avec l'estampille entière ; joueurs et réglages changés au même pas dans les deux mondes ; niveau chargé la paire en pause, reprise refusée si les mondes diffèrent ; `frame.pairing.destroy` destructrice ; `frame.pairing.max_mirrors` retiré | §3.15, §9 |
| resimulation | option `rollback` : `frame.resim.enable` et `disable` rendent une piste `predicting` en P1 ; journal des actions tenu par toute piste `predicting` et par elle seule ; troisième graphe, lot de rafale `Urgent`, budget en fraction du pas, étalement nommé et testé, déclenchement par `frame.resim.run` en P1 ; effets bornés par pas (`frame.effects.max_per_step`, `ledger_capacity`) | §3.15, §9 |
| rembobiner | `frame.rollback.restore` : monde, horloge et journal ramenés ensemble ; destructrice ; ce qu'elle devient pour un jeu solo | §3.15, §9 |
| lissage, délai d'entrée, horloge du client | renvoyés à P9, avec le mécanisme de P1 qu'ils reprennent | §3.15 |
| envoi | phase `send` réservée, sans nœud en P1 | §3.15, §4 |
| points d'accroche génériques | `TrackRole` et `TrackGroup` (L1), `TrackHook` (L2), `StepVariant`, `BoundaryHook`, `SettingsFanout` et `BoundaryInput::play_limits` (L3), reprise et pause par groupe (L6) ; tout le code des options à `frame-L9`, sans toucher les fichiers de ces lots : aucune boucle entre lots | §3.15, §4, §14 |
| exactitude | périmètre écrit : même binaire, même plateforme ; au-delà, `math.deterministic` | §3.11 |
| réglages | `frame.resim.max_latency_ms` retiré : la profondeur de retour dérive de `command.play.max_lead_ms` (un seul réglage, REG-6) ; `frame.pairing.max_mirrors` retiré (un miroir) ; `frame.effects.max_per_step`, `frame.effects.ledger_capacity` | §9 |
| preuves | accord solo contre paire, rôle `local_pair` et un joueur à deux sources (tests de l'exemple, `examples/p1-simulation/tests/pairing.rs`), joueurs au même pas, reprise d'une paire, accord entre deux builds, coût nul en solo (binaire : marqueurs des options lus par leur propre code, donc présents si et seulement si ce code l'est, vérifiés présents dans le build multijoueur ; symboles sur un build qui les garde), resimulation, effets, étalement, rembobinage, cinq tests d'allocation ou de borne ; bancs annoncés `bench/resimulation` et `bench/session-solo` | §7 (D12, D16), §12 |
| techniques, export, alternatives | `T-NET-1` (préparé) ; pistes appariées et resimulation à l'export ; huit alternatives rejetées | §8, §11 |
| pause, pas à pas, reprise d'un groupe | pas d'arrêt commun, `frame.step` sur tout le groupe, reprise depuis le pas commun ; la marche liée borne l'avance du miroir à deux lots ; contrôle de reprise au nœud S2, mondes prêtés | §3.15, §9, §12 |
| `frame.resim.enable` | ne change rien au graphe du pas ; refusée sur une piste d'un groupe | §3.15, §9, §12 |
| portée du retour et horloge d'une paire (cinquième relecture) | `frame.resim.enable {scope: all \| marked}`, `all` par défaut d'une autorité locale : rembobiner sans rien marquer, naissances et morts comprises ; condition `frame.resim_unpredicted_writer` ; J de l'autorité, file réservée à la naissance ; une seule horloge, celle du miroir, ses valeurs imposées à l'autorité (`setting.imposed_by_authority`) | §3.15, §9, §12 |
| éditions et projections (onzième relecture) | une partie éditée en direct ne se rembobine pas avant sa dernière édition (limite de P1, `ecs.rollback_before_load` nomme `scene`) ; éditions et projections vers une paire en marche refusées par la scène (`scene.pair_running`), acceptées en pause ; bornes des lots du jeu en lignes et en octets (`ecs.md` §3.8) | §3.15 |
| coupe des lots du jeu (dixième relecture) | un lot `World` se coupe par un compte, imposé au miroir, mêmes coupes en solo, en paire et en rafale | §12 |
| origine des lots (neuvième relecture) | seul un lot d'origine `Service` fait monter le plancher ; un lot `World` se défait et se rejoue ; limite pour P6 (`ecs.md` §3.17.2) | §3.15, §12 |
| position monde, téléportation, chargements (huitième relecture) | la phase `react` dans le graphe de resimulation ; `GlobalPlacement` `predicted` ; publication après un retour marquée téléportation ; jamais de retour avant un chargement (`ecs.rollback_before_load`) | §3.15, §9, §12 |
| `frame.rewind.from_start` au lancement seulement (septième relecture) | `script.run {rewindable}` retiré ; `to_measure` du réglage ; le contrôle des enregistrements nommé (`ecs-L5`, branché par `ecs-L10`) | §3.15, §9, §12 |
| règle de la portée `all` et rembobinage en une commande (sixième relecture) | trois règles sur les descripteurs (écrivains structurels déclarés, systèmes prédits n'écrivant que du prédit ou des sorties dédoublonnées, naissances d'un système prédit suivies), vérifiées à l'activation et à chaque compilation (`TrackHook::validate_graph`) ; `frame.rewind.from_start`, posé au lancement seulement ; `frame.resim_nothing_to_track` ; `frame.rollback.restore` rend ce qu'il a remis ; page `docs/manual/rewind.md` | §3.15, §4, §9, §12, §14 |
| marche liée sans blocage (quatrième relecture) | règles (a) et (b) en pas, « pas encore » (`LotChoice::NotYet { wake_on }`) redemandé à la fin de chaque lot de pas de l'autre piste, preuve écrite ; la pause coupe le lot du miroir à la frontière qui suit le pas commun ; une rafale ne rejoue et le monde ne remet que les entités `Predicted` | §3.15, §4, §12, §14 (L2, L9) |
| marqueurs des options | lus par le code de leur option (présents si et seulement si ce code l'est), un lot chacun ; `#[used]` écarté, l'éditeur de liens pouvant le retirer | §12, §14 |
| questions tranchées par le mainteneur | un miroir par paire en P1, et le jeu entre deux ordinateurs sans serveur externe en P9 (DEC-168) ; chargement dans une paire en pause en P1, chargement daté en P9 (DEC-169) | §3.15 |
| lots | `frame-L0`, `L1`, `L2`, `L3`, `L6` complétés (sans code d'option) ; **deux lots neufs** : `frame-L9` (tout le code des options) et `frame-L10` (deux bancs) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Le design reste `SOUMIS` : il sera représenté avec les résultats de ses bancs préparatoires
(DEC-107). Les `[à mesurer : …]` sont inchangés ; aucune mesure n'est faite ici.

| Réponse | Sections touchées |
|---------|-------------------|
| Q1, DEC-116 : **120 pas par seconde** par défaut (le conseil disait 60), toujours réglable | en-tête ; §3.3 (durées exactes d'un pas) ; §3.5 (précision de l'attente rapportée au pas) ; §3.6 (rattrapage en durée : `frame.sim.catchup_span_ms`, `max_ticks_per_job = auto`) ; §3.8 (budgets de service et de projection en ms à 120) ; §3.9 (coût de la publication à 120, cas du mode `auto`, tolérance de verrouillage, histogramme de D) ; §3.10 (coût d'un pas éveillé, `WakeAt::after_duration`) ; §3.12 (chaîne de latence refaite à 120, remèdes, ce que P1 fige) ; §3.13 ; §3.14 (règle de forme des défauts, la cadence jamais baissée par le moteur) ; §4 ; §5 (frise) ; §6 ; §8 (notions, export web) ; §9 (défaut de `frame.sim.rate_hz`, source « plateforme », nouveaux défauts de rattrapage, textes à 120) ; §12 (tests `catchup_follows_rate`, `wake_after_duration_is_cadence_independent`, bancs à 120) ; §13 (exigence pour `export-web.md`, risques) ; §14 (`frame-L1`, `L5`, `L6`, `L8`) |
| Découpage en lots revu avec `docs/plan/P1-lots.md` (décisions de l'agent qui conduit le chantier, points 5, 8, 11, 13, 17, 18, 21 et 22 de son §4, et `core.md` amendé) : identifiants de lots de sa table ; `frame-L3` dépend de `ecs-L6` et `commandes-L1`, `frame-L4` de `ecs-L7` ; `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` pris par `core-L6`, dans `t3dd_module` ; dépendances nommées par lot ; réglages de projet de l'exemple demandés à `reglages-L6` ; fichiers de `frame-L7` dans l'exemple, dont `src/output_stage.rs` créé vide par `core-L7` ; tests rangés en `crates/t3dd_frame/tests/l<n>_*.rs` ; « réveil armé » attendu de `core-L5` ; aucune écriture de `[workspace.dependencies]` | §12 (renvois de lots, deux tests déplacés) ; §13 (réponses à `ecs.md` : fabrique des nœuds d'application à `ecs-L5`) ; §14 |
| Complément de `commandes.md` : le nœud 1 remplit `BoundaryInput::budget` (budget de la frontière, délai de `busy`) depuis la version de réglages appliquée au monde de la piste | §3.7 (nœud 1) ; §12 (`boundary_budget_follows_settings_version`) ; §13 (réponse à `commandes.md`) ; §14 (`frame-L3`) |
| `docs/plan/P1-lots.md` points 26 et 31 : `frame-L0` attend `core-L5` (son manifeste nomme `t3dd_journal`) ; les demandes de branchement du registre de `reglages.md` §14 reprises dans `frame-L1`, `L3`, `L4`, `L6`, qui dépendent de `reglages-L1` ; `track_born(track, scene)` | §3.8 ; §14 |
| Q1, DEC-116 : à l'export web, la cadence s'adapte au moteur web et au navigateur | §8 « Export web » ; §9 (`frame.sim.rate_hz` admet la source « plateforme ») ; §13, « Exigence pour `export-web.md` » ci-dessous |
| Q2, DEC-108 : le jeu s'endort de lui-même quand rien ne bouge, et dit ce qui le garde éveillé | aucune : c'est déjà le défaut (`frame.idle.sleep = vrai`, §3.10) |
| Q3, DEC-108 : le ralenti espace les pas sans changer leur taille | aucune : c'est déjà le design (§3.3, `time_scale_does_not_change_results`) |
| Q4, DEC-108 : la caméra par défaut, et tout ce que le jeu marque, s'affichent depuis le dernier geste | aucune : c'est déjà le design (`LatePresented`, §3.12 ; la caméra active le porte par défaut) |

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| « N+1 ‖ N ‖ N-1 » se lit en images ; la simulation compte des pas | aucun | §3.6 |
| `frame.set_fixed_step` n'existe pas | une ligne de `commandes.md` | un seul chemin |
| L'indice d'application d'une commande est le numéro de pas | deux champs de `commandes.md` | rejeu exact |
| Les arguments des commandes des systèmes vivent dans leurs tampons différés | une phrase de `core.md`, de `commandes.md`, de `ordonnanceur.md` | ordre déterministe sans tri |
| `start` d'un module coupé en `prepare` et `install` | `core.md` §3.7 | aucun travail lourd au point de service (B2) |
| C-5 en comptes sur toute machine, en temps CPU sur la machine de mesure | aucun | DEC-105 |

### Risques

- **Le coût de 120 pas par seconde** (DEC-116) : tout ce qui se paie par pas se paie deux fois
  plus par seconde qu'à 60 — systèmes de simulation, frontières, publication (7,7 Gio/s à 10⁶
  entités qui bougent à chaque pas), pas éveillés sans rien changer (3 ms par seconde à 25 µs le
  pas). Ce qui le limite : le sommeil (une piste immobile ne joue aucun pas), la publication
  bornée aux entités qui ont bougé, et le réglage, qu'un projet baisse. Aucun chiffre n'est
  mesuré ; `bench/frame-pipeline` et `bench/scene-immobile-cpu` mesurent à 120.
- **Un emplacement non pris porte deux fois plus de pas** pour une même durée de calage de la
  sortie : à 120 pas, `max_pending_ticks = auto` vaut 16 pas, et la mémoire d'un emplacement
  plein est bornée par 16 publications ; à 10⁶ entités qui bougent à chaque pas, jusqu'à 1 Gio
  pendant un calage, compté (voie qui grandit au-delà de son plus haut niveau, §6). Le cas est
  rare (la sortie n'attend jamais la simulation) ; s'il gêne, `frame.sim.catchup_span_ms` le
  borne.
- **Activation déclarée fausse** : révélée par `frame.idle.verify` et `frame.idle.check`.
- **Précision de l'attente** : levé par `prep-frame-attente` ; au pire, une crate-frontière (TN2169).
- **D trop optimiste sous charge** : images affamées comptées, D remonte ; le défaut de marge se fixe
  sur le banc.
- **Le coût des barrières** (ouvert) : au moins six nœuds exclusifs par pas (1, 4, 6, 8a, 8b, 10), à
  5 µs au p50 chacun si les workers s'endormaient entre eux, feraient 30 µs et dépasseraient le seuil
  d'un pas vide. L'enchaînement sur le
  même worker de `ordonnanceur.md` (§3.7) est fait pour l'éviter, mais aucun banc ne l'a encore
  mesuré : l'essai de l'ordonnanceur ne prouve que la faisabilité. La règle de §3.10 limite
  l'exposition : une piste dont les pas ne changent rien s'endort, le pas vide n'est payé que par
  une piste éveillée. `[à mesurer : bench/ordonnanceur, « pas vide », avec et sans
  task.chain_exclusive ; seuil 25 µs de CPU par pas]`.
- **Point ouvert, `commandes.md`** : il écrit que la table d'attente des enveloppes d'une piste est
  réservée à sa création, mais son API (§4) n'a pas de fonction pour réserver et rendre les files
  et la table d'une piste. **Repli appliqué par ce design en attendant** : S2 crée la piste, et la
  première frontière de cette piste fait réserver ses files et sa table par `t3dd_command`, hors
  régime, comptées par C-2 comme la croissance de la table des pistes ; au retrait, elles sont
  rendues avec le monde. À reprendre par amendement après la porte, pour que la réservation se
  fasse au nœud S2.
- **La boucle d'événements de macOS en P2** : une boucle modale du système pourrait priver le
  conducteur de réveils s'il restait sur le thread principal `[à vérifier en P2]`.
- Après le tour d'accord final, aucun point n'attend plus l'accord d'un autre design de P1 : les
  deux demandes faites à `ordonnanceur.md` (fin anticipée, enchaînement sans sommeil) sont
  acceptées (`13a337d`).

### Réponses aux sections « Attendu de `frame.md` »

**`ecs.md`** (tour d'accord, `5734fe3`) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | phases et points d'application | **accepté** : phases `boundary`, `simulate`, `react`, `publish` ; points d'application après `simulate` et après `react` (§3.7) |
| 2 | base des versions par frame, versions par frame | **accepté, en pas** : la base appartient à la piste et avance, à chaque pas, du nombre de nœuds et de points d'application du graphe du pas ; elle est dans l'entrée du lot. la rétention du journal de structure est `ecs.log.retained_ticks` = `auto` = 2 × `frame.sim.max_backlog_ticks` (`ecs.md` §9, `15dd586`), un segment par pas, jamais coupé dans un pas, sous le plafond `ecs.log.max_bytes`, dérivé de `memory.allowed_bytes` : pris acte. À 120 pas par seconde (DEC-116), `max_backlog_ticks = auto` vaut 16 pas, donc 32 segments retenus : la même durée qu'à 60, deux fois plus de segments ; ce que cela donne est écrit par `ecs.md` (§9) |
| 3 | propagation, extraction, qui garde le précédent | **accepté et fermé** : propagation en phase `react` par `set_if_changed`, extraction en `publish`, lecture des marques réelles ; personne ne garde le précédent dans le monde (§3.9) |
| 4 | ressource d'horloge ; placement affine (l'interpolateur reçoit les deux formes) | **accepté** : `SimClock` déclarée `changes_every_step` ; le placement affine se publie en position, rotation, échelle, et une ligne cisaillée par sa décomposition polaire avec le bit « cisaillé » ; la forme matrice exacte est à P3 (§3.9) — **fermé** |
| 5 | `DeferredWriter` porte les commandes ; « par voie » devient « par bloc, dans l'ordre des blocs » | **accepté et fermé** : §3.7 décrit les voies par participant et les cases par bloc rangées dans le monde, sans tri ni fusion, non touchées par le point d'application, lues par `World::drain_sent_commands` au nœud 1 du pas suivant |
| 6 | aucun temps réel pour les systèmes de simulation | accepté |
| 7 | `World::trim` au point de service | accepté : nœud S5 du lot de service (§3.8) |
| §3.4 | qui crée un monde et sa piste | **tranché** : la commande qui crée un monde (`scene.open {into: new_track}`, un outil de test) demande sa piste, créée au nœud S2 du lot de service ; ce design ne déclare ni `world.create` ni `frame.track.create` (§3.8) |

Ce que la passe précédente demandait à `ecs.md` est fermé : « le pas a-t-il écrit ? » est
`World::written_in(step, executed)`, en O(types écrits), sans compteur partagé, `SimClock` non
comptée (§3.10 ; `World::change_counter` n'existe plus) ; les sorties rangées par bloc remplacent
le compte par tranche ; `DeferredWriter` porte les commandes ; la propagation écrit par
`set_if_changed`. La fabrique des nœuds d'application reste à `ecs.md` (`ecs-L5`).

**`ordonnanceur.md`** (tour d'accord, `13a337d`, son §13) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | lot possédé ; la suite des barrières d'un pas | **accepté** ; la suite est **confirmée et complétée** en §3.7 (lecture partagée de la frontière, phase `react` et son point d'application, échange des sorties rangées au bilan). Forme du port : une référence `&'static` demande une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite (`07-conventions-rust.md`) ; le port est inscrit une fois comme possession partagée d'infrastructure, `Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId`, comme la part du stockage de `ecs.md` (tranché, point 9) |
| 2 | le conducteur n'est pas un worker | accepté |
| 3 | classe `Critical` | accepté |
| 4 | bilan par le nœud de bilan, en `&mut` | accepté : c'est le nœud 10 |
| 5 | panique : `Failed { node, code }`, entrée rendue | accepté : la piste passe en pause, `frame.stage_failed` est émis |
| 6 | qui possède quoi | accepté |
| 7 | point de service : tâches de service, graphe recompilé, topologie | accepté : les tâches de service sont les nœuds du lot de service (§3.8) ; tout graphe est compilé hors de la frame, lié dans le lot de service (S6, ou S2 à la naissance d'une piste), puis installé : le graphe de pas par S6, le graphe de service par le conducteur au retour du lot (une prise de cellule et un échange de pointeur) ; un graphe non lié n'est jamais installé ; la relecture de la topologie est postée par le conducteur, au plus toutes les `task.topology.reread_interval_ms`, à un cycle qui a lieu de toute façon (§3.8) |
| 8 | bandes : `Urgent` pour la préparation de l'image, `Frame` pour la simulation | accepté, avec une exception : un lot de pas part en `Urgent` quand la phase est verrouillée sur les images (§3.5) |
| 9 | `prewake`, délai = rotation étalonnée | accepté (§3.5) |
| 10 | plans des racines évalués chez le conducteur | **refusé pour les lots de pas et d'image** : leur racine est un nœud exclusif, qui a toujours du travail ; une piste dont les pas ne changent rien s'endort et ne lance aucun lot (§3.7) |
| 11 | la période d'image visée | accepté : définie et transmise par le conducteur (§3.5) |
| 12 | l'emplacement de frame et ses lecteurs parallèles | accepté sous cette forme : l'emplacement reste dans l'entrée possédée ; les tâches parallèles n'y touchent pas ; elles écrivent dans un `BlockOutput` tenu depuis la construction, que le nœud exclusif de bilan échange contre les voies (§3.6, §3.9) ; dans le lot d'image, un nœud exclusif prend les emplacements, les nœuds parallèles tiennent l'état de l'interpolateur depuis leur construction |
| §3.19 | déclaration d'occupation | le conducteur déclare `CoreOccupancy::Sleeping` (§3.5) |

**Demandes faites à `ordonnanceur.md`, toutes acceptées (`13a337d`)** : (a) la fin anticipée :
`ExclusiveOutcome::EndRun`, permis à tout nœud exclusif, entrée rendue avec
`RunOutcome::Ended { node, steps_completed }` (§3.7) ; (b) l'enchaînement sans sommeil par
l'emplacement de suite du worker, `task.chain_exclusive` (§3.7) ; (c) la table de graphes qui
grandit hors exécution, `task.graphs.initial` et la garde `task.graphs.limit` (§3.4) ; (d) la
base de versions : `run_graph_owned(slot, band, version_base, input, port)` et
`RunReport::version_base_end` (§3.6) ; (e) `set_target_frame_period`, base des fractions
`task.batch_budget_fraction` et `task.background_step_budget_fraction` (§3.5) ; (f)
`Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId` (point 9).

**`reglages.md`** (seconde passe, `89b2829`) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | « immédiat » : une version déjà résolue, appliquée à l'étape 1c du pas suivant de chaque piste ; en pause, frontière seule | accepté (nœud 1, lot à zéro pas) |
| 2 | copie des ensembles de réglages dont la marque a avancé, dans l'emplacement | **accepté et fermé** : un canal de publication à lui ; le nœud 9 copie les seuls ensembles dont la marque de version a avancé depuis la dernière publication de la piste (§3.9) |
| 3 | réglages de la frame déclarés ici, pas de `frame.set_fixed_step` | accepté ; table de §9 à la forme finale de §3.3 (`machine`, `scope`, `simulation`, `writer`, `origin`) |
| 4 | point de service pour `settings_changed` et le rechargement d'un module | accepté : nœud S3 du lot de service ; l'unique écrivain du registre est le nœud S1 (§3.8) |
| — | le pas où une nouvelle cadence prend effet | **tranché** (§3.3), dans la forme de `reglages.md` : `frame.sim.rate_hz` se déclare `reload(resource("track_clock"))` ; le nœud S6 du lot de service de la piste pose la nouvelle ancre, recharge l'anneau avec les défauts `auto` dérivés recalculés, et la nouvelle cadence vaut **à partir du premier pas qui suit ce lot**, relevé pour le rejeu. `frame.sim.step_mode` reste `next_boundary` (ancre posée par le bilan du pas k) |
| — | `nom@piste` n'est qu'une adresse ; `scope = track` | accepté : `frame.sim.rate_hz`, `frame.sim.step_mode`, `frame.time_scale` et les autres réglages par monde sont `scope = track` (§9) |

**`commandes.md`** (troisième passe, `1125d30`) : ses huit réponses sont prises. La frontière en
deux nœuds — **écriture exclusive, puis lecture partagée** — est retenue (§3.7, nœuds 1 et 2) ;
`applied_at_tick` et `track` dans l'enveloppe ; budget en millièmes du pas
(`command.boundary_budget_permille`, 30) pour les seules commandes des surfaces, passé avec
`command.busy_retry_permille` dans `BoundaryInput::budget`, que le nœud 1 remplit depuis la
version de réglages appliquée au monde de la piste (§3.7) ; `CommandSender` =
`DeferredWriter::send` de `ecs.md` ; script daté par numéro de pas ; `frame.set_fixed_step` retiré ;
commandes globales exécutées dans le lot de service, sur les workers (point 2, tranché).

**`core.md`** (troisième passe, `428e254`) : **confirmé par écrit** — `start`, `stop`, `trim` et
`settings_changed` acceptés à la frontière et exécutés au point de service suivant comme tâches de
service sur les workers, jamais sur le thread du conducteur, chacune avec un `ServiceContext` qui
prête le `&mut World` des pistes rentrées qu'elle touche ; la forme en est le lot de service de
§3.8. Tranchés par le tour d'accord : `start` coupé en `prepare` et `install` (point 3) ; le
réveil du journal conditionné à « la boucle est au repos » (point 4). Accepté : la pression relue
toutes les 10 s au repos.

**`scene.md`** (seconde passe, `35b7bf8`, « Attendu de `frame.md` » et sa réponse) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | un crochet de service `apply_pending(track, &mut World, budget)` | **accepté** : c'est le nœud S4 du lot de service, après les modules et avant le vidage des caches ; **aucune session prêtée**, l'état de la scène par piste vit dans le monde ; budget : `ecs.apply.batch_budget_fraction` du pas nominal, dans la limite de ce qui reste du budget du lot ; la réservation des handles (`World::reserve_entities`) s'y fait aussi ; mode `at_once` : budget illimité pour une piste en pause, sinon `progressive` avec `scene.reveal_downgraded` ; ce que voient les autres pistes et l'étage d'images est écrit en §3.8 |
| 2 | créer une piste à l'ouverture (`into: new_track`), la retirer à la fermeture | **accepté** : nœud S2, piste créée en pause, relancée par `scene.load.resume` (`at_end` ou `never`), jamais pour une piste d'édition ; retirée au retour de son monde (§3.8) |
| 3 | la frontière donne `&mut World` à `EditCtx` ; une édition au pas k est visible des systèmes du pas k | **confirmé** : le nœud 1 est exclusif et tient le monde ; les petites projections s'y font ; les systèmes du pas k viennent après lui (§3.7) |

**Un écrivain par donnée pour un document** (point 12) : réponse de `scene.md` prise (§3.8) — la
frontière de la piste d'édition ou son nœud S4, jamais S2 ; les paquets vers les autres mondes
comme suites internes dans leur file datée.

**`presentation.md`, `renderer.md`, `gpu.md` (P2, P3)** : cadence de l'écran, instant de
présentation prévu et événement de changement d'écran (§3.9) ; attente du conducteur sur un thread
dédié ; entrées datées au nœud 1 ; présentation tardive ; voies allouées visibles par la carte
graphique ; indice d'instance ; nuanceur qui interpole ; C-6, C-7 et leur banc ; le fait « fenêtre
cachée ou minimisée » lu par l'étage de sortie (EX-7) ; pour P3, la scène CMP-1
(`bench/cmp-objets-dynamiques`) relève aussi l'intervalle entre présentations des deux moteurs
(C-6 face à Unreal) et la part de la boucle dans le temps de frame (C-10).

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu. Les
quatre premières sont tranchées le 2026-11-17 : la réponse suit chaque question, telle qu'elle a été
posée. La question 5, posée à la préparation de la validation (2026-11-19, DEC-223), est **tranchée
le même jour par DEC-224, option (a)** (recommandation suivie) : aucune question ne reste ouverte. La
durée de rattrapage de 67 ms, qui était une lecture à confirmer, est tranchée par une règle écrite
(§3.6) : elle n'est plus posée. Le double tampon de colonnes se tranche par la mesure (TM-F2).

1. **À quelle cadence le monde d'un nouveau jeu avance-t-il ?**
   (a) **recommandé** : 60 fois par seconde, comme la version web ; l'image montre le monde avec le
   seul retard du calcul, et ce que le joueur pilote suit ses gestes à chaque image ; si la mesure
   de P2 montre que le jeu réagit moins vite qu'Unreal, le défaut passe à 120 ;
   (b) 120 fois par seconde dès maintenant ;
   (c) la cadence de l'écran.
   *Pour l'auteur d'un jeu* : avec (a), son jeu demande deux fois moins de calcul et se comporte
   pareil sur le web ; avec (b), il réagit un peu plus vite mais calcule deux fois plus ; avec (c),
   une partie ne se rejoue pas pareil sur deux écrans différents. Il peut toujours changer la
   valeur.

   **Réponse du mainteneur (2026-11-17, DEC-116)** : (b), le monde d'un nouveau jeu avance 120
   fois par seconde, et l'auteur peut toujours changer la valeur. À l'export web, la cadence
   s'adapte à ce que tiennent le moteur web et le navigateur : ni 120 ni 60 ne sont imposés.
2. **Quand plus rien ne bouge, le jeu s'endort-il de lui-même ?**
   (a) **recommandé** : oui, et il dit ce qui le garde éveillé ;
   (b) non par défaut.
   *Pour l'auteur d'un jeu* : avec (a), un menu ou une scène calme ne fait presque pas chauffer la
   machine ni ne vide la batterie, sans rien écrire ; avec (b), le jeu tourne à plein même quand
   rien ne se passe.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Le jeu s'endort de
   lui-même et dit ce qui le garde éveillé.
3. **Le ralenti change-t-il la simulation ?**
   (a) **recommandé** : non ; il espace les calculs sans changer leur taille, et le mouvement reste
   fluide ;
   (b) oui : il réduit la taille de chaque calcul.
   *Pour l'auteur d'un jeu* : avec (a), un saut ou une collision donnent le même résultat au ralenti
   et à vitesse normale ; avec (b), le ralenti peut changer l'issue d'une action.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Le ralenti espace les
   calculs sans changer leur taille : il ne change pas le résultat.
4. **Ce que le joueur pilote peut-il être affiché à partir de son dernier geste, avant que le monde
   l'ait calculé ?**
   (a) **recommandé** : oui pour la caméra par défaut, et pour tout ce que le jeu marque (son
   personnage, l'objet qu'il tient) ; l'écart avec le calcul se résorbe en quelques images ;
   (b) seulement la caméra ;
   (c) rien : tout attend le calcul.
   *Pour l'auteur d'un jeu* : avec (a), son personnage répond au doigt même si le monde avance
   60 fois par seconde, au prix d'une petite fonction d'affichage à écrire ; avec (b), le
   personnage peut paraître légèrement en retard sur la caméra ; avec (c), tout est en retard du
   temps d'un calcul.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. La caméra, et tout ce
   que le jeu marque, s'affichent depuis le dernier geste du joueur.
5. **Les fondus de l'image, quand on change de cadence : comptés en pas ou en millisecondes ?**
   (lecture de l'architecte depuis le report des réponses du 2026-11-17 ; **tranchée : (a), DEC-224**,
   réponse sous la question). Deux
   fondus adoucissent ce qui se voit : le passage d'une façon d'interpoler à une autre
   (`frame.interpolation.blend_ticks`, 8 pas) et la résorption de l'écart entre ce que le joueur
   pilote et le monde calculé (`frame.late.blend_ticks`, 4 pas). Comptés en pas, ils durent 67 et
   33 ms à 120 pas par seconde, le double à 60, la moitié à 240.
   (a) **recommandé** : **en millisecondes**, comme le rattrapage : les deux réglages acceptent `auto`,
   déduit d'une durée (`frame.interpolation.blend_span_ms` = 67, `frame.late.blend_span_ms` = 33) et de
   la cadence, arrondi vers le bas, au moins 1 pas — 8 et 4 pas à 120 (ce qui ne change rien à la
   cadence par défaut), 4 et 2 à 60, 16 et 8 à 240 ; l'auteur peut toujours poser un nombre de pas. Raison
   : un fondu est ce qu'une personne voit passer dans le temps, et la règle de §3.14 met déjà en durée
   ce qui se vit en temps réel ;
   (b) les garder **en pas** : un fondu couvre le même nombre de pas à toute cadence, donc plus court à
   l'écran quand la cadence monte.
   *Pour l'auteur d'un jeu* : avec (a), un fondu dure le même temps à l'écran quelle que soit la cadence
   qu'il choisit ; avec (b), monter la cadence rend ses passages plus secs, ce qui peut se voir. Dans les
   deux cas, le code de `frame-L4` ne change pas (il lit un nombre de pas) ; seule la règle du défaut, à
   `frame-L6`, diffère. Les valeurs elles-mêmes se tranchent par la mesure (TM-F5).

   **Réponse du mainteneur (2026-11-19, DEC-224)** : (a), conseil suivi. Les fondus se comptent en
   millisecondes et durent le même temps à toutes les cadences : les deux réglages valent `auto`,
   déduits de `frame.interpolation.blend_span_ms` (67) et `frame.late.blend_span_ms` (33) et de la
   cadence — 8 et 4 pas à 120 pas par seconde, 4 et 2 à 60, 16 et 8 à 240 (§3.14, §9, `frame-L6`).
   *Précision de l'architecte en reportant la réponse* : ces nombres de pas sont ceux d'un **arrondi à
   l'entier le plus proche** ; l'arrondi « vers le bas » écrit dans l'option (a) aurait donné 3, 1 et
   7 pas pour le fondu de la présentation tardive (33 × 120 ÷ 1 000 = 3,96). La règle retenue, au §9,
   est donc l'arrondi au plus proche, au moins 1 pas, qui rend exactement les valeurs décidées.

### Exigence pour `export-web.md` (P8b), DEC-116

Le mainteneur : la cadence du web « doit s'adapter à la puissance du moteur web et du
navigateur ». L'export web ne fixe donc ni 120 ni 60.

**Ce que `export-web.md` doit faire.**

1. Choisir la cadence des pas de la sortie web selon ce que tiennent le moteur web (Trillion3D,
   dont la physique avance aujourd'hui à 1/60 s, `trillion3d-export-web.md` §4.4) et le
   navigateur : par une mesure, au moment de l'export ou au lancement dans le navigateur ; ce
   design ne tranche pas laquelle.
2. Si elle se choisit au lancement, la choisir **une fois** par partie, avant le premier pas, et
   l'écrire dans ce que la partie relève : une cadence qui changerait en marche selon la charge
   du navigateur changerait le résultat de la partie selon la machine du joueur.
3. Dire à l'auteur, dans le rapport d'export, la cadence retenue, l'écart avec le natif, et ce
   qui, dans son jeu, compte en pas (ci-dessous).

**Ce que ce design offre pour cela.**

- `frame.sim.rate_hz` est un réglage `simulation`, par piste, qui admet la source
  **« plateforme »** : une sortie (le web, une console, un appareil mobile) y pose sa cadence
  sans toucher au projet ; le projet garde la sienne pour le natif (§9).
- La cadence change par commande (`setting.set`), par un rechargement
  (`reload(resource("track_clock"))`) au lot de service de la piste : la nouvelle vaut à partir
  du premier pas qui suit ce lot, et le relevé dit lequel (§3.3). Tout ce qui en dépend suit : durées exactes des pas,
  budgets en fractions du pas, rattrapage en durée (§3.6), mode d'interpolation (§3.9).
- Les échéances en durée simulée (`WakeAt::after_duration`, §3.10) ne changent pas de sens quand
  la cadence change ; les échéances en pas, si. `SimStep` donne la durée d'un pas à tout
  système qui intègre : un système qui suppose « 60 pas par seconde » est une erreur de jeu, que
  le manuel dit.
- `frame.status` et `frame.track.describe` lisent la cadence effective et sa source.

**Le déterminisme : ce que l'écart de cadence change.** Une même cadence donne le même monde,
sur toute machine (rejeu exact, `math.deterministic`, §3.11). **Deux cadences donnent deux mondes
différents** : la taille du pas change l'intégration (une trajectoire, un rebond, une collision
peuvent différer). Ce n'est pas un défaut, c'est le sens d'un réglage `simulation`. Pour le web, il
s'ajoute à un écart qui existe déjà sans lui : le moteur web n'est pas ce moteur (sa physique est
la sienne), donc une partie native ne se rejoue jamais au bit près sur le web, quelle que soit la
cadence. Comment l'export le traite :

- un relevé (rejeu, script daté) porte sa cadence ; rejoué à une autre cadence, il est refusé,
  ou rejoué à sa cadence d'origine en `as_fast_as_possible` si la cible le peut ; jamais
  converti en silence ;
- une partie en réseau entre natif et web se joue à **une** cadence, celle de la session, que tous
  les pairs prennent ; une sortie qui ne la tient pas le dit avant la partie (`export-web.md` et le
  design du réseau la tranchent) ;
- le rapport d'export liste le code de jeu qui compte en pas (`WakeAt::after`, compteurs de pas)
  et conseille la durée ;
- l'auteur peut voir en natif ce que donne la cadence du web : il pose la même cadence dans une
  session de test, et le moteur natif la joue exactement ; seule la part propre au moteur web
  reste à essayer sur le web.

### Ce qui n'a pas pu être vérifié

- La précision de `park_timeout`, le coût d'un réveil et le débit mémoire du processeur sont
  **mesurés** sous macOS par `prep-frame-attente` (machine de mesure seulement, commit mesuré
  `51bdf39`, versé en `838186d` ; §3.5, §3.9, §3.10) ; sur les autres plateformes, non mesurés.
  Reste à mesurer, après la validation (DEC-223) : la partie A rejouée avec la classe du conducteur
  posée (Q-W2), point TM-F1.
- Les seuils de §6 et de la publication : proposés, non mesurés en P1 (la publication de 10⁶
  entités l'est, par Q-W7, §3.9) ; le seuil de C-5 en temps est montré tenable par Q-W5 (§3.10),
  et se vérifie par `bench/scene-immobile-cpu`.
- La chaîne de latence de §3.12 : des sommes de termes ; aucune n'est mesurée ; la part d'Unreal
  vient de la lecture de la spec, non mesurée non plus.
- Ce que coûtent 120 pas par seconde (DEC-116) : les chiffres de ce design à 120 sont calculés
  à partir de ceux à 60 (doublés par seconde, ou ramenés au pas de 8,3 ms), pas mesurés.
- La durée de rattrapage par défaut (67 ms) : tranchée par une règle écrite (§3.6), pas encore
  mesurée (TM-F4).
- Les fondus (`frame.interpolation.blend_ticks`, `frame.late.blend_ticks`) se comptent en durée
  depuis DEC-224 (67 et 33 ms, convertis en pas à la cadence) ; leurs valeurs ne sont pas mesurées :
  TM-F5 (`bench/frame-pipeline`, aucun saut de τ à 60, 120, 144 et 240 Hz ; `bench/latence`,
  P2).
- Le nœud exclusif, le réarmement, la fin anticipée et l'enchaînement sans sommeil : leur faisabilité est montrée par les essais de `ordonnanceur.md` (`r1-essai`, `chain-essai`, `13a337d`), pas par un essai de ce design ; leurs coûts, dont celui d'un pas vide, ne sont mesurés par aucun banc.
- L'interpolation dans le nuanceur et la reconstruction des positions hautes et basses sur la carte
  graphique : conçues, non essayées (P3). Les parties haute et basse sont une technique publiée
  (§8), lue à travers sa copie archivée et des résumés, pas en entier ; l'interpolation par la
  carte graphique n'a pas de source lue.
- La boucle d'événements de macOS pendant un redimensionnement, la minuterie de Windows, les détails
  de `CAMetalDisplayLink` au-delà de sa disponibilité (macOS 14) : P2.

## 14. Découpage en lots

Identifiants des lots : ceux de la table du §1 de `docs/plan/P1-lots.md`. `frame-L0` écrit
`crates/t3dd_frame/src/lib.rs` avec la liste des modules et crée vides les fichiers des lots
suivants, qui leur appartiennent ensuite ; il écrit le manifeste avec **toutes** les
dépendances des lots `frame-L1` à `L6`, toutes des crates du dépôt. Aucun lot de ce design
n'écrit `[workspace.dependencies]` : les clés du workspace sont écrites par `core-L0` et
`core-L0b`, une seule fois chacune. Ce design n'ajoute qu'une dépendance tierce, `rustix`, sous Linux
et Android (§10), dont la clé est celle d'`ordonnanceur.md`, écrite par `core-L0b` : le manifeste de
`frame-L0` la prend par `workspace = true` sous `cfg(any(target_os = "linux", target_os = "android"))`,
et `frame-L0` attend donc `core-L0b`. Les tests de chaque lot vivent dans
`crates/t3dd_frame/tests/l<n>_*.rs`, n étant le numéro du lot.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `frame-L0` squelette | modules déclarés, fichiers vides des lots suivants (dont `src/pairing/mod.rs` et `src/resim/mod.rs`, sous leur option, et `src/effects/mod.rs`, pour `frame-L9`), manifeste, avec les options `paired-tracks` (qui active `t3dd_command/paired-tracks`) et `rollback` (qui active `t3dd_ecs/rollback` et `t3dd_command/rollback`), éteintes par défaut ; **seconde passe** : le manifeste prend `rustix` (`workspace = true`) sous `cfg(any(target_os = "linux", target_os = "android"))`, pour `FutexDeadlineWaiter` de `frame-L2` ; crée aussi vides `src/pacing/mod.rs` et `src/clock_source/mod.rs` (à `frame-L2` ensuite) et `src/family/mod.rs` (à `frame-L3` ensuite) | `crates/t3dd_frame/Cargo.toml`, `crates/t3dd_frame/src/lib.rs` | `frame.md` validé ; `core-L0b` (seconde passe : la clé `rustix`) ; `core-L1`, `core-L3`, `core-L4`, `core-L5` (`t3dd_base`, `t3dd_alloc`, `t3dd_collections`, `t3dd_journal` : une crate naît entière dans son lot, manifeste compris, et ce manifeste les nomme toutes, `docs/plan/P1-lots.md` point 26) | `tools/check.sh` passe |
| `frame-L1` temps et pistes | `TrackRole` et le champ `role` de `TrackSpec`, `TrackGroup` et `GroupCheck` (DEC-136, sans code d'option), `SimInstant`, `SimClock`, `SimStep`, ancres (dû au début de l'intervalle), modes, échelle, pause, rattrapage (défaut dérivé de la durée et de la cadence), abandon, file datée, table des pistes qui grandit ; demandé par `reglages.md` §14 : entrée « version v » dans la file datée de chaque piste, datée au premier pas non commencé et forcée au pas relevé au rejeu, et `frame.sim.rate_hz` en `reload(resource("track_clock"))` avec les défauts `auto` qui le suivent (§3.3, §3.6) ; **seconde passe (§3.16)** : `Rate` dans `TrackSpec`, l'ancre et `SimStep` ; les modes `lockstep` et `external` dans l'horloge et l'ancre réelle ; la cadence imposée en `lockstep` ; **préparation de la validation** : `tick_at`, le pas qui contient un instant, par l'inverse corrigé `Rate::index_at_ns` de `core.md` §3.13 (`core-L1`), jamais par la forme naïve (§3.3) | `src/clock/**`, `src/track/**`, `crates/t3dd_frame/tests/l1_*.rs` | `frame-L0` ; `reglages-L1` | ancre exacte, rattrapage, abandon, reprise sans rafale, `catchup_follows_rate`, `segment_index_never_grows`, `time_scale_does_not_change_results`, `tracks_grow_without_restart` (monde factice) ; seconde passe : `rational_rate_never_drifts` |
| `frame-L2` conducteur | cycle, `ConductorWaiter`, `ParkWaiter`, `WakeHandle`, port, lots, anneau, contre-pression, constat du service ; DEC-136, sans code d'option : le crochet de piste `TrackHook` (quel graphe jouer et combien de pas, ou « pas encore » et la piste dont la fin de lot réveille ; la validation d'un graphe compilé, `validate_graph`) et plus de deux graphes par piste ; **seconde passe (§3.16)** : le cycle `lockstep` (N pas, image, fin de l'étage attendue), l'entrée d'une source d'horloge extérieure et son repli visible, plusieurs étages de sortie et le maître de phase, `PresentationClock` et `PacingMarkers` (`src/pacing/**`), `ExternalClockSource` (`src/clock_source/**`), la précision de l'attente, `HelperSleepWaiter`, `FrameLoad` | `src/conductor/**`, `src/ring/**`, `src/pacing/**` et `src/clock_source/**` (coquilles de `frame-L0`, à ce lot ensuite), `crates/t3dd_frame/tests/l2_*.rs` | `frame-L1` ; `ordonnanceur-L3` (nœud exclusif, entrée possédée, port) ; `commandes-L1` (seconde passe : le trait `TimeBase`) ; **ne dépend plus** des réponses de `prep-image-par-image` (DEC-223 : le cycle `lockstep` est codé sur sa forme écrite, le banc le vérifie après, TM-F3) | `tracks_run_concurrently`, `output_stall_bounded`, `refused_run_is_retried`, C-2 sur les passages ; `hooks_cost_nothing_when_empty`, `track_hook_not_yet_is_reasked` (DEC-136) ; seconde passe : `external_clock_drives_steps`, `clock_source_loss_falls_back_visibly`, `two_output_stages_keep_their_rates`, `waiter_precision_is_reported`, `helper_sleep_waiter_wakes_early_and_on_time`, `frame_load_reports_gpu_when_given` (`timecode_source_is_a_time_base` n'est pas ici : il demande le gabarit du pas de `frame-L3` et l'inscription de la base de temps de `frame-L6`, il vit à `frame-L6`) ; **troisième passe** : le mode conduit par l'hôte (`ConductorDrive::Host`, `run_one_image`), `host_driven_image_never_waits` ; mesures de `prep-ordonnanceur` : `conductor_never_runs_the_probe` (la sonde de `ordonnanceur.md` §3.25 point 3 tourne sur un worker, jamais chez le conducteur) ; **amendement du 2026-11-19** : l'emplacement du crochet de fin d'exécution (`RunEndHook`, un par genre de lot, vide par défaut), appelé par le port sur le worker avant le dépôt ; `run_end_hook_called_on_worker_before_deposit`, `conductor_end_hook_costs_nothing` |
| `frame-L3` graphe du pas et service | gabarit du pas, nœuds 1, 2, 9, 10, réarmement, graphe et lot de service, budget ; demandé par `reglages.md` §14 : nœud S1 « registre des réglages » et nœud S3 (`settings_changed`) du lot de service, `track_born(track, scene)` et `track_removed(track)` au nœud S2 avec les copies publiées insérées avant le pas 0, application de la version à l'étape 1c de la frontière (§3.7, §3.8) ; au nœud 1, `BoundaryInput::budget` rempli à chaque frontière depuis la version de réglages appliquée au monde de la piste (`command.boundary_budget_permille`, `command.busy_retry_permille`, §3.7) ; DEC-136, sans code d'option : étape (a′) du nœud 1 (actions de jeu datées, hors budget, par les fonctions de `commandes-L1`, avec les bornes `command.play.*` de la piste dans `BoundaryInput::play_limits`), phase `send` réservée et vide, variantes du gabarit (`StepVariant` : source des actions du nœud 1, nœuds à côté de la publication, bilan sans décision de sommeil, publication au dernier pas d'un lot), crochet de frontière (`BoundaryHook`), appel de `TrackHook::validate_graph` à chaque compilation d'un graphe de la piste, crochet de réglages au nœud S1 (`SettingsFanout`) ; le joueur 0 inséré à la naissance d'un monde où l'on joue (nœud S2) ; **seconde passe** : familles de systèmes à cadence et à budget, porte de cadence, sous-pas (`FamilyCadence::SubSteps`, T-PHY-2), quota calculé (`src/family/**`) ; le relevé du quota est à `frame-L6` | `src/step/**`, `src/service/**`, `src/family/**` (coquille de `frame-L0`, à ce lot ensuite), `crates/t3dd_frame/tests/l3_*.rs` | `frame-L2` ; `reglages-L1` ; `ecs-L6` (nœuds de systèmes, d'application) ; `commandes-L1` (le nœud 1 appelle `t3dd_command::apply_surface_writes`, le nœud 2 `boundary_read_count` et `play_boundary_reads`) | `step_order_is_fixed`, `system_commands_order_is_total`, `boundary_budget_follows_settings_version`, `service_does_not_stop_other_tracks`, `service_respects_budget`, `disabled_module_has_no_node`, `service_graph_installed_between_lots`, `send_phase_has_no_node_without_net`, `hooks_cost_nothing_when_empty`, `play_limits_follow_track_settings`. `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` ne sont **pas** ici : ils demandent l'hôte des modules, et vivent dans `t3dd_module`, au lot `core-L6`, qui dépend de `frame-L3` (`docs/plan/P1-lots.md`, point 5) ; seconde passe : `family_cadence_spreads_by_phase`, `family_substeps_run_n_times`, `family_never_slows_the_step`, `family_duplicate_refused` (`family_quota_is_recorded_and_replayed` vit à `frame-L6`, qui tient l'historique) ; **troisième passe** : le crochet `ServiceHook::CodeSwap` du lot de service et son plafond (`frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille`, déclaré à L6) ; `code_swap_hook_runs_between_steps`, avec un double de `CodeSwap` ; **amendement du 2026-11-19** : la pause décidée avant l'étape (f) du nœud 1, le crochet de fin d'exécution du lot de pas (`World::abandon_step` sur `Failed`, `ecs-L4` reçu par `ecs-L6`) ; `paused_run_never_opens_step`, `failed_step_closed_before_world_returns` |
| `frame-L4` publication et interpolation | voies, enregistrement de 64 octets, canaux, interpolation processeur, D, mode `auto`, verrouillage, présentation tardive (interface) ; demandé par `reglages.md` §14 : copie, à l'extraction, des ensembles de réglages lus par la préparation du rendu dont la marque de version a avancé (§3.9) ; **seconde passe** : cas `follow_sim` de `auto`, `sample_at` et `sample_many`, deux chemins des voies (mémoire partagée ou séparée, la copie par pas étant à P2) | `src/publish/**`, `src/interp/**`, `src/cadence/**`, `crates/t3dd_frame/tests/l4_*.rs` | `frame-L0` ; `reglages-L1` ; `ecs-L7` (placement, `GlobalPlacement`, marques de ligne) ; `core-L2` (`t3dd_math`) ; `frame-L2` (seconde passe : les types de `src/pacing/`) | `interpolation_*`, `publish_copies_only_moved`, `display_sets_follow_toggles` ; seconde passe : `interpolation_follow_sim_when_allowed`, `sample_at_instant_is_exact_between_steps`, `shutter_instants_use_kept_steps` ; `publish_reads_world_once_for_n_views` ; **troisième passe** : l'étape « interface » du graphe de l'image (`InterfaceStage`), l'horloge des effets (`EffectClock`), le redessin à la demande et la cadence de fond par étage ; `ui_stage_absent_without_module`, `ui_stage_never_waits_over_budget`, `effect_clock_has_no_drift`, `effect_clock_lockstep_is_a_function_of_image_number`, `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output` ; mesures de `prep-frame-attente` : `frame.publish.threads` et la tâche de fond qui mesure `memory.copy_saturation_threads`, `publish_threads_default_read_at_start` |
| `frame-L5` sommeil | bilan, activations, `WakeAt` (en pas et en durée), sommeil, réveil, vérification, réveil armé du journal | `src/idle/**`, `crates/t3dd_frame/tests/l5_*.rs` | `frame-L3` ; `ecs-L4` (`World::written_in`) ; `core-L5` (réveil armé du journal) | `skipped_ticks_change_nothing`, `clock_reader_keeps_awake`, `wake_at_wakes_on_tick`, `wake_after_duration_is_cadence_independent`, `equal_wake_at_order_is_fixed` |
| `frame-L6a` commandes de lecture, fondu de l'interpolation, manuel | `frame.status` (toutes les pistes sans `track`), `frame.track.list`, `frame.track.describe`, sur le tableau d'état publié en fin de cycle, qui ne bâtit que les pistes et étages marqués comme touchés et lit à part les compteurs du cycle ; `frame.interpolation.blend_span_ms` et `blend_ticks` (portée `output`) et la règle commune durée-pas (DEC-224) ; `frame.wait.helper_threads` ; `SETTING_SETS` et `declare_sets_to_show` ; la page de manuel (amendement 14 points 116 à 120 ; amendement 17 points 145 à 148) | `src/commands/**`, `src/settings/history.rs`, `crates/t3dd_frame/tests/l6_*.rs`, `docs/manual/frame.md` ; exceptions : `src/conductor/cycle.rs`, `src/conductor/waiter.rs`, `src/conductor/helper.rs`, `src/conductor/futex.rs`, `src/settings/mod.rs`, `src/lib.rs` | `levee-frame` ; `commandes-L1`, `L2` ; `reglages-L1`, `L2` | `frame_commands_reachable`, `frame_settings_declared` (C-8, C-9 pour ce qui est écrit), `blend_auto_follows_rate`, `status_board_allocates_nothing_once_warm`, `status_board_reads_only_touched_tracks`, `status_board_sees_every_change`, `conductor_record_not_written_on_an_ordinary_cycle` |
| `frame-L6b` contrôle, historique, sujets, réglages restants | pause, pas à pas et reprise d'une piste (jugés par le gestionnaire) et d'un groupe (jugés par le conducteur : pas d'arrêt commun, tenues, deux places gardées, contrôle au nœud S0 de la seule variante de service qui en a besoin, fin rendue par le nœud 1 dans un lot sans pas, toute tenue finie avec son code) ; historique des pas, du service et des images ; `frame.wait` au point d'entrée, jamais faux ; sujets émis par le tableau d'état ; `frame.idle.check` ; `frame.sim.rate_hz`, `frame.sim.step_mode`, `frame.output.rate_hz` ; `declare_sets_to_run` ; le maître de phase en marche ; les réglages de l'attente et leur lecteur ; `frame.run.*` ; `frame.history.step_times`, `frame.history.read_limit`, `read_limit_max`, `frame.command.hold_stall_ms` (amendement 14 points 121 à 139 ; amendement 17 points 149 à 169), en deux temps ; ce qu'il ne fait pas va aux lots du point 165 | `src/history/**`, `crates/t3dd_frame/tests/l6b_*.rs` ; repris après `frame-L6a` : `src/commands/**`, `src/settings/history.rs`, les deux fichiers d'essais de la surface, `docs/manual/frame.md` ; exceptions : celles de la ligne de `P1-lots.md` | `frame-L6a` ; `frame-L3b`, `commandes-L14` (premier temps) ; `frame-L4`, `frame-L5b` (second temps) | `pause_and_run_record_alike`, `group_pause_stops_at_common_step`, `crossed_controls_on_a_group_answer_once_each`, `pause_ends_a_step_short`, `a_stalled_control_ends`, `control_costs_nothing_without_a_call`, `wait_never_answers_false`, `history_records_each_step`, `topics_cost_one_read_without_subscriber`, `timecode_source_is_a_time_base`, et ceux de la ligne de `P1-lots.md` ; `family_quota_is_recorded_and_replayed` est à `frame-L7` |
| `frame-L7` exemple et rejeu | piste principale et sortie d'essai dans `p1-simulation`, script, rejeu, C-2 des transitions ; **seconde passe** : un script image par image et un mode « repos puis reprise » (une seconde de repos, puis 120 pas) pour B6 | dans `examples/p1-simulation`, dont `core-L7` est le propriétaire (`docs/plan/P1-lots.md` §3.3), ses seuls fichiers : `src/output_stage.rs`, créé vide par `core-L7` et à `frame-L7` ensuite ; `scripts/frame-replay.jsonl`, `tests/replay.rs` (`replay_is_exact_across_rates`) et `tests/frame_transitions.rs` (`frame_transitions_allocate_nothing`), fichiers neufs que `frame-L7` crée, aucun autre lot n'y écrivant ; ni le manifeste ni `src/main.rs` de l'exemple | `frame-L6` ; `core-L7` (façade, exemple et coquilles) | `replay_is_exact_across_rates` ; C-2 : `frame_transitions_allocate_nothing` ; seconde passe : `lockstep_output_is_a_function_of_image_number` (dans `tests/replay.rs`) ; `debug_tools_change_nothing` n'est pas ici : il allume `frame.pairing.compare`, de `frame-L9`, et vit à `frame-L9` |
| `frame-L8` bancs annoncés | `bench/scene-immobile-cpu/`, `bench/frame-pipeline/`, par un agent de mesures ; **seconde passe** : erreur d'animation, premier pas après repos (B6), allure à 60, 120, 240, 480 Hz et à cadence variable, `auto` contre `follow_sim` (B7), énergie par image (B8), profils à 2, 4 et tous les cœurs | `bench/scene-immobile-cpu/**`, `bench/frame-pipeline/**` | `frame-L7` | C-5 CPU, seuils de §6, histogramme des durées de pas, rattrapage à 60, 120 et 240 Hz, profils « petite machine » et « quatre cœurs » mesurés et publiés, à la cadence par défaut de 120 pas par seconde |
| `frame-L9` pistes appariées, resimulation, effets (DEC-136) | **tout le code des deux options de la crate**, branché sur les points d'accroche de L1 à L3 et L6 sans toucher leurs fichiers. Sous `paired-tracks` : `TrackPair` (un miroir), naissance du miroir au nœud S2 à côté d'une autorité qui n'a joué aucun pas (`frame.pairing.create`), groupe de la paire et son contrôle d'empreintes avant la reprise (`TrackGroup`), copie des actions par la `PairQueue` avec l'estampille entière et joueurs changés au même pas (un `BoundaryHook`), marche liée (un `TrackHook`), réglages `simulation` imposés au miroir (un `SettingsFanout`) et graine recopiée, commandes `frame.pairing.*`, réglage `frame.pairing.compare`. Sous `rollback` : `frame.resim.enable` et `disable`, la règle de la portée `all` (un `TrackHook::validate_graph`), `frame.rewind.from_start`, la page `docs/manual/rewind.md`, le `PlayLog` de `commandes-L1` tenu pour chaque piste `predicting` (rempli par le `BoundaryHook`), demande de retour et rafales (`request_resim`, un `TrackHook`), graphe de resimulation (une `StepVariant` avec les nœuds de photo d'`ecs.md`), budget et étalement, rembobinage, clés d'effet et `EffectLedger`, commandes `frame.resim.run`, `frame.resim.status`, `frame.rollback.restore`, réglages `frame.resim.budget_permille`, `frame.effects.late_max_ms`, `frame.effects.max_per_step`, `frame.effects.ledger_capacity`, sujets `frame.resimulated`, `frame.rewound`, `frame.track.role_changed`. Les marqueurs des deux options de la crate (`t3dd-option:t3dd_frame:<option>`, lus par leur code, §12). Sans option : `EffectOutbox` (sa forme solo). **Un fichier de test neuf de l'exemple**, créé par ce lot : `examples/p1-simulation/tests/pairing.rs` (les tests qui demandent la façade et l'exemple construit avec `multiplayer-test`) ; **seconde passe** : `frame.effects.cancel_fade_ms` | `src/pairing/**`, `src/resim/**`, `src/effects/**` (coquilles de `frame-L0`), `crates/t3dd_frame/tests/l9_*.rs`, `examples/p1-simulation/tests/pairing.rs` (neuf), `docs/manual/rewind.md` (neuf) | `frame-L6` ; `ecs-L10` (photo, retour, attributs `predicted`) ; `commandes-L1`, `commandes-L2` ; `reglages-L1` (valeurs imposées), `reglages-L4` ; `core-L7` (la façade, `EngineBuilder::session_seed`, l'option `multiplayer-test` de l'exemple) | dans la crate : `pair_player_changes_apply_same_step`, `pair_resumes_only_when_worlds_match`, `pair_pause_step_resume_stays_matched`, `pair_lockstep_never_deadlocks`, `pair_follows_mirror_clock`, `pair_queue_holds_a_catchup_lot`, `resim_enable_changes_nothing`, `resim_enable_refused_in_group`, `resim_on_unmarked_track_is_identity`, `rewind_all_scope_restores_births_and_deaths`, `resim_reads_world_position_like_first_pass`, `rewind_keeps_world_position_coherent`, `rewind_publishes_a_teleport`, `rewind_before_load_refused`, `world_batch_same_cuts_solo_pair_burst`, `resim_rejects_unpredicted_structural_writer`, `resim_rejects_predicted_writer_of_local_type`, `resim_spawn_by_predicted_system_not_duplicated`, `resim_check_reruns_on_recompile`, `resim_enable_refused_without_predicted_types`, `resim_without_change_is_identity`, `resim_has_no_outside_effects`, `resim_spreads_over_lots`, `rollback_restore_rewinds_clock_and_log`, `paired_forward_allocates_nothing`, `burst_boundary_allocates_nothing`, `effect_ledger_allocates_nothing`, `effects_over_step_bound_dropped`, `pairing_commands_reachable` ; dans l'exemple : `solo_matches_paired`, `local_pair_role_starts_a_pair`, `script_and_ui_same_player_in_pair`, `rewind_from_start_needs_one_command` ; la crate compile et passe ses tests sans option, avec chacune, avec les deux ; seconde passe : `debug_tools_change_nothing` (`crates/t3dd_frame/tests/l9_debug_tools.rs`, venu de `frame-L7` : tous les outils de P1, dont `frame.pairing.compare`, sur une piste d'essai de la crate) ; troisième passe : `dated_cell_entry_replays_under_rewind` (avec l'origine `BatchOrigin::Cell` d'`ecs-L10`) |
| `frame-L10` bancs du multijoueur | `bench/resimulation/`, `bench/session-solo/` (fiches, commandes, résultats ; le témoin de porte sans estampille vit dans le banc), par un agent de mesures | `bench/resimulation/**`, `bench/session-solo/**` | `frame-L9` ; `frame-L7` (l'exemple) ; `core-L7` (marque de construction, option `multiplayer-test`) ; `ecs-L8` (la commande de jeu `demo.move` de l'exemple) ; `scene-L7` (la scène de l'exemple, chargée par la partie « accord ») | cibles de §3.15 mesurées et publiées ; « accord » : empreintes égales entre les deux builds ; « porte », « pas » : écart dans le bruit, ou défaut corrigé avant de rendre (DEC-080) |

**Les réglages de projet de l'exemple** (`frame.output.rate_hz = 120`, et la cadence de
simulation par défaut) ne sont pas écrits par `frame-L7` : `examples/p1-simulation/settings/**`
appartient à `reglages-L6`. `frame-L7` **demande** à `reglages-L6` de les écrire dans le
fichier de réglages du projet de l'exemple, et, en attendant, ses tests posent ces valeurs
par la source « session ».

`frame-L1` part après `frame-L0` ; `frame-L4` attend `frame-L0` et, depuis la seconde passe, `frame-L2`
(les types du rythme des images, `src/pacing/`), sans retard : `frame-L4` attendait déjà `ecs-L7`, plus tardif ; `frame-L2` attend `frame-L1` ; `frame-L3` attend `frame-L2` ; `frame-L5` attend
`frame-L3` ; `frame-L6` attend `frame-L2` à `frame-L5` ; `frame-L7` attend `frame-L6` ;
`frame-L8` attend `frame-L7` ; `frame-L9` attend `frame-L6`, `ecs-L10` et `core-L7`, en parallèle de
`frame-L7` ; `frame-L10` attend `frame-L9`, `frame-L7` et `scene-L7`. Aucun fichier n'appartient à deux lots.

## 15. Amendements

Les reprises du design soumis sont listées au §13, la dernière datée du 2026-11-19 (« Préparation de la
validation sans les mesures »).

**Amendement 1 (2026-11-20, validé par DEC-233)** : le réveil au repos du journal (§3.5), suite de
`core.md` amendement 13, point 9. Quand le conducteur arme le réveil (`arm_idle_wake`, par les crochets de
service de la façade), il pose une barrière complète, puis relit `any_ring_pending()`. S'il reste un
enregistrement, il désarme et ne s'endort pas. Côté écrivain, la marque « en attente » se pose par un échange, et la barrière
n'est posée que quand l'échange rend « pas en attente » (`core.md` amendement 13, point 9). Au repos, aucune
écriture ne reste sans réveil. Le lot du conducteur porte le test d'une écriture faite pendant l'armement.

**Amendement 2 (2026-11-20, validé par DEC-233 et DEC-234)** : ce que le lot L0 a précisé.

- **Le manifeste grandit avec le code** (DEC-234) : L0 écrit les métadonnées (`kind = "socle"`) et les options `paired-tracks` et `rollback`, vides. Le premier lot de ce design qui ajoute la dépendance à `t3dd_command` ou à `t3dd_ecs` y ajoute aussi la ligne qui transmet l'option (`t3dd_command/paired-tracks`, `t3dd_command/rollback`, `t3dd_ecs/rollback`), une fois `commandes-L1` et `ecs-L3` fusionnés ; au plus tard frame-L9. `rustix` arrive avec frame-L2, qui l'emploie.
- **`public-deps`** : chaque lot qui ajoute une dépendance que le §4 montre dans l'API (`t3dd_base`, `t3dd_alloc`, `t3dd_collections`, `t3dd_tasks`, `t3dd_ecs`, `t3dd_command`, `t3dd_settings`) l'inscrit aussi dans `public-deps`.
- **Dépendances de test** : le lot qui écrit le premier test de non-allocation ajoute `allocation-counter` en dépendance de test (`workspace = true`).

**Amendement 3 (2026-11-20, validé par DEC-233)** : qui écrit l'armement du réveil au repos. Le §14
le met dans frame-L5 (`src/idle/`), l'amendement 1 disait « le lot du conducteur ». C'est frame-L5 :
le conducteur ne s'endort au repos qu'à partir de ce lot, qui décide le sommeil. frame-L5 écrit
l'armement (barrière complète, relecture de `any_ring_pending()`, désarmement s'il reste un
enregistrement), que le conducteur appelle avant de s'endormir, et son test
`idle_wake_sees_write_during_arming` (une écriture faite pendant l'armement réveille toujours).
frame-L2 n'en écrit rien.
- **Chemins d'accès** : chaque partie du design est un module public (`t3dd_frame::clock::SimClock`) ; `lib.rs` appartient à L0, et les lots suivants rendent visibles leurs types dans leur module, sans toucher à `lib.rs`.

**Amendement 4 (2026-11-23, validé par DEC-233)** : ce que le lot L1 (temps et pistes) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `FrameError` est `t3dd_base::EngineError` ; les codes de L1 vivent dans `t3dd_frame::track::codes` : `frame.unknown_track`, `frame.track_limit`, et `frame.group_invalid` (groupe vide, piste nommée deux fois ou déjà groupée) | §4, §9 |
| 2 | `SimSpeed` garde `frame.time_scale` en virgule fixe (2⁻³²) : l'heure où un pas est dû et le pas dû à une heure sont des inverses exacts | §3.3 |
| 3 | `TrackClock::plan_lot(now, pending) -> LotPlan`, `complete_lot(plan, completed)`, `next_due() -> Due` ; `LotPlan` (premier pas, nombre, ancre, `SimStep`, durée variable, abandon) part avec le lot, le nœud 1 en tire `SimClock` ; `TrackClock` reste au conducteur | §3.3, §4 |
| 4 | abandon : au-delà de `max_backlog_ticks` pas dus, tout le retard est abandonné sauf le pas dû maintenant (nouvelle ancre au pas courant) ; cause « sortie en retard » si l'anneau n'a plus de place, « simulation en retard » sinon | §3.4 |
| 5 | pas variable : `SimStep` est la durée de ce pas ; le temps réel n'est lu qu'en `realtime`, sinon la durée nominale ; avant l'ancre, `tick_start` et `tick_at` rendent l'ancre ; au-delà de 2⁶⁴ ns, l'instant reste à cette borne ; `SimStep` nominal arrondi au plus proche | §3.3 |
| 6 | `external` : le pas dû au battement b se déduit de b et de la cadence de la source (aucune dérive) ; délai de perte et repli en `realtime` à L2. `lockstep` : `lockstep_substeps(projet, sortie)`, `lockstep_rate(sortie, n) -> Option<Rate>`, plan `min(substeps, place libre)` ; en `lockstep`, `max_pending_ticks >= substeps` (L2 le vérifie au chargement) | §3.3, §9 |
| 7 | les règles `auto` sont des calculs purs (`ticks_per_job_for_span`, `backlog_for_job`, `CatchupLimits::derived`) ; leurs enveloppes `fn(&FactView)` et la déclaration des réglages et des cibles `track_clock`, `frame_slots` reviennent à L6 (`settings.rs`) | §9, §14 |
| 8 | `DatedItem` n'a que `Settings(TrackDelta)` ; le lot qui apporte un genre d'entrée (suites des commandes en L3, joueurs d'une paire en L9, cellules en P6) y ajoute sa variante, une ligne dans `src/track/dated.rs`, raccordée à la fusion (DEC-234) | §3.6, §14 |
| 9 | `SimTrack` ne porte que les champs de L1 (nom, rôle, état, horloge, file, groupe) ; monde, emplacements et graphes sont gardés à côté par L2 et L3 ; l'identifiant d'une piste est sa place dans la table, réemployée ; les groupes vivent dans la table (`form_group`, `dissolve_group`, `group_of`) ; `GROUP_TRACKS = 2` est une constante de format | §3.5, §4 |

**Amendement 5 (2026-11-23, validé par DEC-233)** : ce que la relecture de L1 (tour 1) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `frame.sim.step_mode = variable` est refusé en `lockstep` (le `lockstep` est à pas fixe) ; L6 le vérifie au chargement des réglages ; remplace, pour ce mode, la fin de l'amendement 4 point 5 | §3.3, §9 |
| 2 | un groupe est dissous dès qu'un de ses membres est retiré de la table | §3.5 |
| 3 | `TimeDropped.real_ns` est le retard du premier pas non commencé : `now − due_at(next)` en `realtime`, et en `external` dans le temps de la source (instant atteint au dernier battement − début du pas `next`) ; l'ancre réelle garde l'instant simulé de son pas (aucune division recalculée à chaque réveil) ; `LotPlan::clock_after(previous)` donne l'horloge d'un pas depuis celle du précédent (une division par pas) ; en `external`, l'écart entre battements est arrondi vers le haut (un battement donne exactement un pas, où que soit l'origine) et une source dont le numéro d'image recule repose l'origine | §3.3, §3.4 |

**Amendement 6 (2026-11-23, validé par DEC-233)** : ce que la conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `TrackClock` garde l'instant dû du pas suivant, rafraîchi au retour d'un lot, à une nouvelle ancre, aux changements d'échelle et de cadence ; `next_due()` le lit sans division | §3.3 |
| 2 | critère de fin de `frame-L6` : un test prouve qu'une valeur de `frame.sim.max_ticks_per_job` ou `max_backlog_ticks` relevée en marche attend le rechargement de l'anneau (la part de l'horloge est prouvée par `segment_index_never_grows` en L1) | §14 |
| 3 | « environ 133 ms de retard toléré » vaut à 60, 120 et 240 pas par seconde ; ailleurs, au plus environ 133 ms (83 ms à 24000/1001), par l'arrondi vers le bas des pas par lot | §9 |

**Amendement 7 (2026-11-24, validé par DEC-233)** : ce que les lots des autres designs ont changé depuis la validation, et que `frame-L2` et `frame-L3` doivent savoir avant de partir : le service de réglages prêté et sa passe (`reglages.md` amendement 16), le registre des commandes qui sert les commandes globales avec un état (`commandes.md` amendement 25, points 13 à 16), les minuteurs, voies et travaux de fond de l'ordonnanceur (`ordonnanceur.md` amendements 21 à 24). Il remplace, pour les réglages, ce que disent la ligne S1 du §3.8 et l'étape (c) du nœud 1 du §3.7. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le lot de service de la piste principale tient le service de réglages, et S1 ne dépose plus rien.** Le service (`SettingsService`, `reglages.md` amendement 16 point 1) est remis au conducteur par la façade, **dans une boîte** (`Box<SettingsService>` : chaque lot ne déplace qu'un pointeur, jamais la structure). Il part dans **chaque** lot de service de la piste principale, plus seulement « quand des entrées attendent » : une commande `setting.*` peut arriver à S2 à tout lot. Il est prêté à S1, à S2 (comme une ressource de `GlobalInput::lent`, qu'une commande atteint par `with_module_state::<SettingsService>`), à S3 (`take_changed_sets`, `core-L6`) et à S5 (`free_released`). **S1**, à chaque lot : `begin_lot(now, commands)` ; `give_back` de chaque tampon appliqué rapporté (point 3) et de ce qui reste de la route (point 2) ; `push` des entrées qui ne viennent d'aucune commande, que la façade remet par `ServiceSource::take` (faits nouveaux ; une entrée refusée, file pleine, lui revient par `ServiceSource::give_back` et repasse au lot suivant) ; `apply_waiting()` ; `start_due_saves(commands, now)`. **S2** : `apply_global_writes` (les commandes `setting.*` y passent au milieu des autres commandes globales, dans l'ordre total de la piste principale) ; `track_born` et `track_removed` par `registry_mut()` ; puis, à la fin de S2, `close_pass(commands)`, qui rend une version au plus pour tout le lot. Les lots de service des autres pistes ne portent pas le service, et n'ont ni S1 ni S2 (inchangé) | §3.8 (lignes S1, S2), §4 |
| 2 | **Qui publie la version, et quand.** À la fin de S2, dans le même nœud exclusif, le code du lot de service (`frame-L3`) : (a) appelle `SettingsFanout::deposited(track, &version, at)` pour chaque piste qui a un tampon, où `at` est le **premier pas non planifié** de la piste, relevé par le conducteur au lancement du lot de service (une table d'un mot par piste dans l'entrée du lot : pour une piste rentrée, son pas suivant ; pour une piste en vol, le pas qui suit le dernier pas de son lot ; une piste née dans ce lot : son pas 0) ; (b) vide la version dans la **route** (`SettingsRoute` : une liste réservée à la taille de la table des pistes plus les étages de sortie, qui ne grandit qu'avec la table) ; (c) rend tout de suite les tampons des profils (point 5) ; (d) rend la coquille vide (`give_back_version`). Au retour du lot, le conducteur **déplace** chaque tampon de la route dans la **boîte aux lettres** de sa piste ou de son étage (point 3), avec son `at` : des déplacements seulement, O(cibles), sans allocation. Le nœud 1 du lot suivant de la piste, au **premier pas k** de ce lot, avant l'étape (c), vide la boîte dans la file datée par `push_settings(delta, max(at, k))` ; l'étape (c) applique ensuite ce qui est dû au pas k, ou au pas que le tampon porte lui-même (valeurs imposées, rejeu forcé : `TrackDelta::at`, inchangé). Le pas que rend `push_settings` est celui que l'historique relève pour cette piste (`frame-L6`). La phrase du §3.8 « v est déposée dans la file datée de chaque piste, au premier pas qu'elle n'a pas commencé » se lit ainsi : le premier pas d'un lot qui n'était pas encore planifié quand la version est née. Pourquoi pas un dépôt dans le lot de service : les files datées des autres pistes voyagent avec leurs mondes, souvent en vol ; les prendre dans le lot de service arrêterait leurs pas, ce que la règle « le service d'une piste n'arrête qu'elle » refuse | §3.7 (nœud 1, étape (c)), §3.8 |
| 3 | **Boîtes aux lettres, retours, contre-pression.** Chaque piste et chaque étage de sortie a une boîte aux lettres (`SettingsMailbox`, un anneau fixe de `frame.settings.mailbox_slots` places, réservé à sa naissance) et une liste de retour (`SettingsReturns`, deux fois plus de places). La boîte part avec le lot (de pas, ou d'image pour un étage) ; le nœud 1 (le nœud racine de l'image pour un étage, point 4) range chaque tampon appliqué dans la liste de retour, qui revient avec le lot. Au lancement de chaque lot de service de la piste principale, le conducteur échange les listes de retour des pistes et des étages rentrés contre des listes vides de l'entrée du lot (un échange de trois mots chacune) ; S1 les rend au service (`give_back`), qui recycle leur capacité à l'ouverture de la passe et libère les anciens textes hors de la frame (S5). **Une piste endormie** dont la boîte reçoit un tampon est réveillée (une valeur changée peut changer ce que font ses systèmes : `reglages.md` §3.10). **Une piste en pause** reçoit au même cycle un lot de zéro pas (le nœud 1 joue (a) à (e) et finit avant (f), §3.7) : ses tampons sont appliqués à son monde en pause, sa boîte ne se remplit jamais. **Contre-pression** : tant qu'un tampon de la route attend une place dans une boîte, ou qu'une piste **en vol** est partie avec une liste de retour remplie à plus de la moitié, le conducteur ne lance pas de lot de service de la piste principale (il ne peut naître une version de plus que la piste ne saurait recevoir ou rendre) ; c'est compté (`frame.settings.held_back`, dans `frame.status`) et ne dure que le temps d'un lot de la piste en retard. À l'inverse, une piste **rentrée** dont la liste de retour dépasse la moitié demande ce lot, qui la vide (point 6). Un tampon dont la cible a disparu reste dans la route et revient au service au lot suivant. En régime : aucune allocation, ni chez le conducteur, ni au nœud 1 | §3.6, §6, §9 |
| 4 | **Les tampons des étages de sortie** (`PublishTarget::Output(nom)`). Les copies d'un étage (`PublishedCopies`) sont faites par `output_born(nom)` quand l'étage s'ajoute, et rendues par `output_removed(nom)` quand il part : avant `run`, par `add_output_stage` sur le service que tient le conducteur, hors de toute frame ; pendant `run`, par la commande qui ajoute ou retire un étage, à S2 (P2). Elles voyagent dans l'entrée du lot d'image avec la boîte de l'étage. **Le nœud racine du graphe de l'image appelle d'abord `ImageInput::apply_settings()`** (`ImageInput` : l'entrée possédée du lot d'image, nommée ici ; la fonction vide la boîte dans les copies) : c'est le contrat d'`OutputStage` (§4), et c'est ce qui fait de la frontière d'un étage « le début de son image » (§3.16, point 5). Les copies rentrent avec le lot ; le conducteur lit la cadence, le mode de redessin et la cadence de fond de l'étage dans ses copies rentrées. Un étage au repos (`frame.output.redraw = on_demand`) dont la boîte n'est pas vide reçoit une image : un réglage changé est une raison de redessiner | §3.16 (point 5), §4 |
| 5 | **Les tampons des profils, et les événements.** `PublishTarget::User(profil)` : en P1, aucun propriétaire ne tient de copies par profil (aucun module de P1 ne lit un ensemble de portée `user` hors du registre ; `setting.user.follow_platform` est lu par le registre lui-même) ; ces tampons sont donc rendus au service à la fin de S2, sans être lus. Le premier module qui lira un ensemble de portée `user` (entrées en P2, interface en P6b) nommera le propriétaire de ses copies par son design, et le prendra dans la route comme une piste. **Les événements** `setting.changed` (sa cible `EventTarget` : monde, sortie ou profil), `setting.pending.changed` (sa cible, et le genre du rechargement attendu), `setting.file.changed` et `setting.fact.changed` sont émis par le service dans `close_pass`, à la fin de S2, dans les anneaux des sujets du registre des commandes, et seulement s'ils ont un abonné (`begin_lot` le lit). La frame n'en lit aucun : ils sont lus hors de la frame par les abonnés (`event.read`, l'interface). Ils ne portent pas de pas : le pas où chaque monde applique une version se lit dans l'historique de la piste (`frame.history.read`) | §3.8, §9 |
| 6 | **L'échéance du service réveille le conducteur, sans sondage et sans minuteur.** À la fin du lot de service de la piste principale (au nœud S6), `frame-L3` lit `next_due()` et l'écrit dans le retour du lot (`ServiceDue`, un mot). Le conducteur le garde et le met dans le plus petit de ses délais de sommeil (§3.5, étape 5) ; à l'échéance, la piste principale rentrée, il lance son lot de service. `next_due()` n'est jamais appelé chez le conducteur ; son coût là est une comparaison par cycle. Pourquoi pas un minuteur de l'ordonnanceur (`arm_timer`, `wake_service_at`, `ordonnanceur.md` amendements 21 à 24) : il partirait sur un worker de service, qui devrait à son tour réveiller le conducteur ; deux réveils et une tâche pour un seul, quand le conducteur calcule déjà son échéance à chaque cycle. Le constat du service de la piste principale lance aussi le lot pour : des commandes globales remises par sa frontière (`BoundaryReport::global`) ; une demande de la façade (`ServiceSource::pending` : faits, modules) ; du travail global en attente (fins de travaux et poses, point 9) ; la liste de retour d'une piste rentrée remplie à plus de la moitié (point 3). La frame n'emploie rien d'autre de `ordonnanceur-L4` : ni voie, ni minuteur, ni `wake_service_at` ; ses nœuds ne gardent rien de l'arène d'une tâche (`scratch()`) d'une tâche à l'autre, ce que la remise à zéro de l'arène au repos (amendement 24, point 8) suppose | §3.5, §3.8 |
| 7 | **Le rejeu et le fichier du joueur : aucun drapeau dans la frame.** Un appel rejoué le sait par lui-même : sa source est dérivée (`InvocationId::source.run != 0`, `CallSource::replay` de `t3dd_command`). D'où la règle, pour la commande (`reglages-L4b`) : un `setting.user.save` venu d'un appel rejoué répond « non écrit » sans lancer de travail ; une écriture de la source utilisateur venue d'un appel rejoué ne marque aucun profil à écrire, ni ce que le registre pose de lui-même à cause d'elle ; S1 ne lance donc aucune sauvegarde pour elle. Les appels du service à lui-même (point 8), relevés comme tout appel, reviennent au rejeu par une source dérivée et n'écrivent rien. Les appels vivants pendant un rejeu (la personne à l'interface) sont sauvegardés comme d'habitude. Ce que `frame-L3` garantit : S2 passe les enveloppes intactes, source comprise, et S1 appelle `start_due_saves` à chaque lot, sans condition. **Écarté** : un drapeau « rejeu en cours » posé par la frame ; elle ne voit pas un rejeu (c'est un travail de `script.run`), et un drapeau pour tout l'hôte arrêterait aussi les sauvegardes de la personne pendant qu'un agent rejoue un script dans la même session | §3.11 |
| 8 | **La source des appels du service à lui-même.** La façade (`core-L7`) la fait au gel, avant de remettre le service : `CallSource::new(numéro, CallOrigin::Local, Grants::NONE.grant(Effect::Persist), (AuthorKind::Person, 0), false)` : origine locale, auteur `Author::FIRST_PERSON`, le seul droit `persist`. Pourquoi : la sauvegarde suit les écritures de la personne sur son propre fichier ; `FIRST_PERSON` est ce que le moteur nomme quand aucun appelant n'a fait l'appel ; `Agent` ou `Extension` diraient qu'il vient du dehors ; une sorte neuve, « moteur », changerait une liste fermée et le format du relevé pour un seul appelant. Son numéro est une source vivante comme une autre, jamais `SourceId::ENGINE` (réservé aux suites internes). En P8 (sessions partagées), l'auteur de la sauvegarde d'un profil sera la personne de ce profil (amendement à faire alors) | §3.8, §9 |
| 9 | **L'anneau global du relevé des appels est à `frame-L3`.** Il tient l'anneau des commandes globales (`SequencedRing<CallRecordEntry>`, `session.calls_capacity` places), pris une fois au démarrage au registre des commandes (qui inscrit son lecteur pour l'export, comme pour l'anneau d'une piste), gardé avec le service de la piste principale, déplacé dans chaque lot de service de la piste principale et passé à S2 par `GlobalInput`. S2 y écrit un enregistrement par commande appliquée, son rang compté dans la passe de S2 ; `GlobalInput::tick` est le dernier pas joué par la piste principale avant ce lot (celui dont la frontière a accepté la plus récente). `command.applied` porte sa phase (frontière ou S2) et c'est `t3dd_command` qui l'émet ; la frame n'émet rien. L'historique de la piste principale (`frame-L6`) range, pour un pas, les commandes de ses deux phases, la frontière d'abord. **Manque dans `commandes-L11`** : le champ de `GlobalInput` et la fonction qui ouvre l'anneau ; demandés plus bas | §3.7, §3.8, §3.11 |
| 10 | **S2 fait plus de travail** : lectures globales et essais à blanc avec l'état prêté, préparations des commandes préparées (`commandes.md` amendement 25, points 2 à 8). Ce temps compte dans le budget du lot (§3.8, « Sa borne »). `apply_global_writes` n'a pas d'échéance aujourd'hui : en attendant qu'il en ait une (demandée plus bas), `frame-L3` mesure S2, compte le dépassement (`frame.service.overrun`), et S3 à S5 prennent ce qui reste du budget, rien s'il ne reste rien (ils continuent au service suivant). Une commande qui attend (`Prepared::Later`) ne fait lancer aucun lot. Les travaux des commandes préparées tournent sur les workers de service, jamais sur ceux de frame (`ordonnanceur.md` amendement 21, point 5) | §3.8 |
| 11 | **La lecture de la pression mémoire n'est pas au conducteur** (tranche le désaccord entre `core.md` §6.4 et `ordonnanceur.md` §3.12). Sans monde, le conducteur ne poste que le vidage du journal et la relecture de la topologie (§3.8, inchangé). La lecture de la pression est un **minuteur de l'ordonnanceur** (`arm_timer`), armé par la façade, propriétaire du service de mémoire (`core-L7`) ; sa tâche s'espace elle-même au repos par `retime_timer` (un réarmement qui ne réveille personne, `ordonnanceur.md` amendement 24, point 3). Elle sait que tout dort par les crochets de service de la façade que le conducteur appelle déjà en entrant au repos et en en sortant (`arm_idle_wake`, `disarm_idle_wake`, `frame-L5`) : la façade y pose son drapeau « au repos ». Le conducteur n'a aucune échéance pour elle. Les 0,1 réveil par seconde au repos du §3.10 ne changent pas. La phrase de `ordonnanceur.md` §3.12 « le conducteur pose … relecture de la pression quand son intervalle est échu » ne tient donc plus, à aligner par son architecte | §3.8, §3.10 |
| 12 | **Réglage neuf** `frame.settings.mailbox_slots` : entier ; défaut 8 ; `machine = none` ; `reasoning:` une piste prend ses tampons à chacun de ses lots, et il naît au plus une version par lot de service de la piste principale ; huit places couvrent une piste dont un lot dure huit lots de la piste principale, au-delà la contre-pression le dit (point 3) ; bornes 2 à 1 024 ; unité : versions ; sources projet, session ; portée `global` ; prise d'effet : pour les pistes et étages qui naissent ensuite, et pour les autres au rechargement de leur anneau (`reload(resource("frame_slots"))`). Déclaré par `frame-L6` ; lu par `frame-L2` dans `FrameSettings`, au défaut, jusque-là | §9 |
| 13 | **§14, `frame-L2`** gagne, sans dépendance neuve : `SettingsMailbox`, `SettingsReturns` et leurs déplacements (boîte au départ d'un lot, retour à son retour, échange au lancement d'un lot de service de la piste principale) ; le type de la route (`SettingsRoute`, que `frame-L3` remplit), reçue au retour d'un lot de service et distribuée ; la place, dans le conducteur, de l'état du service de la piste principale (le service, l'anneau global, la route), que `frame-L3` remplit et emploie ; la place `ServiceDue` dans le délai de sommeil ; le réveil d'une piste endormie et le lot de zéro pas d'une piste en pause qui reçoivent un tampon ; la contre-pression et `frame.settings.held_back` ; `ImageInput::apply_settings()` et l'image d'un étage au repos dont la boîte n'est pas vide. Tests : `settings_mailbox_moves_allocate_nothing`, `service_due_wakes_the_conductor_once` (aucun réveil avant l'échéance, un seul à elle, piste endormie), `paused_track_takes_its_settings`, `full_mailbox_holds_back_the_main_service`, `output_settings_apply_at_image_start`. Le test existant `two_output_stages_keep_their_rates` passe par ce chemin | §14 |
| 14 | **§14, `frame-L3`** : la ligne citée par `reglages.md` amendement 16 (« S1 : `begin_lot`, `apply_waiting`, `start_due_saves` ; S2 : `apply_global_writes`, `close_pass`, dépôt, `SettingsFanout::deposited` ; S5 : `free_released` ; le constat lit `next_due()` ») se lit avec les points 1 à 3 et 6 : la publication à la fin de S2 par la route, et non un dépôt direct ; les retours rendus à S1 ; le nœud 1 qui vide la boîte au premier pas de son lot ; `next_due()` lu au nœud S6. Plus : l'anneau global et son passage à S2 (point 9), la mesure de S2 (point 10). Dépend en plus de `commandes-L11` (l'état prêté à S2, les commandes préparées) ; `reglages-L4a` y est déjà. Tests : `one_version_per_service_lot_published_after_s2`, `version_dated_at_first_unplanned_step` (une piste en vol l'applique au premier pas de son lot suivant), `fanout_gets_the_dated_step`, `applied_settings_go_back_without_allocation` (zéro allocation en régime, 1 000 versions), `user_settings_given_back_in_p1`, `setting_due_opens_the_pass_on_time` (un fait qui se pose et un fichier du joueur, avec `setting.user_save_delay_ms`), `s2_calls_written_to_the_global_ring` | §14 |

Esquisses (seulement ce qui est neuf ; `SettingsFanout` garde sa signature, seul son lieu d'appel change : la fin de S2) :

```rust
// frame-L2 (src/conductor/**)
pub struct SettingsMailbox { /* fixed ring of (TrackDelta, TickIndex), frame.settings.mailbox_slots places, reserved at birth */ }
pub struct SettingsReturns { /* fixed list of applied TrackDelta, 2 × frame.settings.mailbox_slots */ }
#[derive(Clone, Copy)] pub struct ServiceDue(pub Option<Nanos>);   // written by a service lot on its return, read in the sleep deadline
impl ImageInput { pub fn apply_settings(&mut self); }           // called first by the root node of every image graph
pub struct SettingsRoute { /* (target, TrackDelta, TickIndex), reserved to the track table plus the output stages; filled by frame-L3 */ }
// frame-L3 (src/service/**)
impl FrameConductor {
    pub fn set_settings_service(&mut self, service: Box<SettingsService>, global_record: SequencedRing<CallRecordEntry>);  // before run
}
```

Ce que cet amendement demande aux autres lots (à écrire par leurs designs) :

| Lot | Ce qui lui est demandé |
|-----|------------------------|
| `commandes-L11`, ou un lot de `commandes.md` après lui | un champ de `GlobalInput` pour l'anneau global (point 9) et la fonction qui l'ouvre en inscrivant son lecteur ; une lecture d'un mot « du travail global attend » (file globale, poses en cours, départs retenus) pour le constat du service ; le réveil du conducteur quand une fin de travail ou une pose entre dans la file globale (aujourd'hui, `Registry::wake` ne réveille que le point d'entrée) ; une échéance pour S2 (`GlobalInput`), les commandes non commencées restant dans la file, dans leur ordre |
| `reglages-L4a` | `next_due()` rend `Some(now)` quand des entrées attendent dans la file du service (les rechargements poussés par S3 et S6 après la passe, les faits remis) ; (DEC-080) `begin_lot` trouve les quatre sujets une fois, à la création du service, et ne lit plus à chaque lot que leurs nombres d'abonnés, au lieu de parcourir et comparer par nom toutes les déclarations de sujets |
| `reglages-L4b` | la règle du point 7 (appel rejoué : aucun profil marqué, aucun fichier du joueur écrit) et son test, `replayed_user_writes_write_no_file` |
| `core-L7` | le service remis dans une boîte, avec l'anneau global ; la source du point 8 ; le minuteur de la pression, son drapeau « au repos » posé par ses crochets de service (point 11) ; les faits remis par `ServiceSource` |
| `frame-L9` | `SettingsFanout::deposited` est appelé à la fin de S2, avec le `at` du point 2 : la paire impose au miroir le même `at` que celui de l'autorité |

**Amendement 8 (2026-11-24, validé par DEC-233)** : ce que l'écriture de `frame-L2` a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | l'ordonnanceur est passé aux méthodes du conducteur qui en ont besoin (`new(settings, waiter, attached, scheduler, drive)`, `add_track(scheduler, spec, world, graphs)`, `add_output_stage(scheduler, name, stage)`, `run(scheduler, services)`, `cycle(scheduler, services, now)`, `run_one_image(scheduler, services, host_time, display_at)`) : l'installation des graphes, l'inscription du port et la période visée sont sur `Scheduler` ; `add_track` reçoit ses graphes liés (`TrackGraphs`) : une piste n'existe jamais sans eux ; seul `add_output_stage` existe | §4 |
| 2 | `OutputStage` gagne `next_due()`, `rate()` et `image_done(report, copies)` ; `image_due` prend `&mut self` ; après `image_due(now)`, `next_due()` est après `now` ou vide | §4 |
| 3 | le port a, en plus du drapeau par lot, un drapeau « tout lot qui rentre réveille », posé avant de dormir quand un lot en vol changerait ce que fait le conducteur avant son échéance ; le port dépose puis lit, le conducteur pose puis relit la file : aucun réveil perdu ; le conducteur désinscrit son port à sa fermeture (`close`) | §3.5 |
| 4 | avec plusieurs étages de sortie, un emplacement publié passe d'étage en étage dans leur ordre, puis redevient libre ; ses pas comptent dans la contre-pression jusqu'au dernier étage | §3.6 |
| 5 | l'anneau (L2) ne porte que l'index des segments ; `frame-L4` ajoute ses champs (voies, canaux) à `FrameSlot` dans `src/ring/mod.rs` (exception écrite) | §3.6, §14 |
| 6 | `TrackHook::validate_graph` prend `&GraphSpec` (le type `GraphDescriptors` n'existe pas) ; `frame-L9` y lira les attributs des systèmes quand `ecs-L6` les déclare | §4 |
| 7 | `ServiceBundle` porte la charge de la façade sans nommer son type (`Box<dyn Any + Send>`, `t3dd_module` est au-dessus de `t3dd_frame`) ; `ServiceDemand` est un petit ensemble de raisons (modules, vidage, graphes, redimensionnement, faits, scène) ; `StopToken` enveloppe le `DedicatedContext` de l'ordonnanceur (`should_stop`) ; `FrameSettings` vit dans `src/conductor/config.rs` jusqu'à `frame-L6` | §4 |
| 8 | réglage neuf `frame.wait.precision_window` (entier, défaut 1 024 réveils, bornes 64 à 65 536 ; la fenêtre glissante de la précision de l'attente, §3.16 point 7), déclaré par `frame-L6` ; la capacité de l'anneau de la source d'horloge suit une règle (deux fois les battements de `frame.clock.external_timeout_periods`), sans réglage | §3.16, §9 |
| 9 | en `lockstep`, `max_pending_ticks` est relevé au nombre de pas par image quand il est plus bas (au lieu d'être vérifié au chargement), et le journal le dit ; un pas variable fait un pas par image du maître de phase (un par cycle sans étage) | §3.16 |
| 10 | un lot de pas ou de service qui échoue met la piste en pause (`stage_failed`) ; une image qui échoue est comptée ; un graphe de service refusé à l'installation est compté (`service_graphs_refused`) ; codes neufs `frame.wrong_drive`, `frame.unknown_output`, `frame.scheduler_refused` | §3.5, §9 |
| 11 | `FutexDeadlineWaiter` (Linux, Android) attend une échéance absolue sur l'horloge monotone : la clé `rustix` du workspace gagne l'option `time` (même crate, même licence), `frame-L2` l'écrit ; les instants du moteur sont convertis une fois par attente vers l'horloge du système | §3.5, §10 |
| 12 | renvoyés à d'autres lots : le réveil anticipé des workers avant un lot de pas (`prewake`) à `frame-L8`, avec ses mesures ; le saut des pas vides d'une piste endormie jusqu'à un pas à `frame-L5` ; la naissance et le retrait d'une piste au nœud S2 à `frame-L3` ; les 2 µs du cycle au banc `bench/frame-pipeline` | §14 |

**Amendement 9 (2026-11-24, validé par DEC-233)** : ce que la relecture complète de `frame-L2` a tranché. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une image en vol compte dans ce qui réveille le conducteur, quel que soit le mode de la piste : son retour le réveille dès qu'un étage a une image en vol et que son échéance suivante tombe avant celle du conducteur (ou qu'il n'en a pas) ; des pistes toutes en pause n'empêchent jamais un étage de redessiner ; un étage plus rapide que les pas rend ses images à sa cadence (DEC-069) | §3.5 |
| 2 | un pas variable devient dû dès le cycle où l'image du maître de phase part, avec une échéance : pas d'image de retard en plus | §3.16 |
| 3 | un service dû mais retenu (un tampon de la route attend une piste en vol) ne compte pas dans l'échéance du conducteur ; le retour des lots qui le retiennent le réveille ; tant que le service est retenu, la piste principale qui l'attend (`wants_service`) ne joue pas ses pas | §3.5, §3.8 |
| 4 | les réserves (`returned`, `first_unplanned`, la route, les listes de lots) se taillent par une seule règle, « au moins n en tout » (`reserve_exact(n - len)`), refaite à chaque ajout de piste ou d'étage, ce qui est en vol compris : aucune allocation dans un cycle, aucune piste refusée par la route ; le port tient `tracks_limit` lots plus un par étage | §3.5, §6 |
| 5 | en `lockstep`, le nombre de pas par image est recalculé à chaque ajout ou retrait d'étage (une piste ajoutée avant son étage ne tourne pas à demi-vitesse) | §3.16 |
| 6 | un `add_track` qui échoue rend tout ce qu'il a pris (emplacements de graphe de l'ordonnanceur, entrée, réserves) avant de rendre son erreur ; la ligne du journal du point 9 de l'amendement 8 s'écrit après le succès ; le conducteur rend aussi le port et les emplacements de graphe s'il est lâché sans `close` (`Drop`) ; un second `run` après un arrêt repart (le drapeau d'arrêt est remis à faux au départ) | §3.5, §4 |
| 7 | une image refusée rend ses emplacements dans leur ordre ; les marqueurs `RenderPrepStart`/`RenderPrepEnd` portent le numéro de l'image qu'ils encadrent ; `service_back` applique `version_base_end` (§3.6) | §3.6, §3.9 |
| 8 | l'attente par futex garde le compte de réveils vu au dernier retour (un réveil arrivé pendant que le conducteur était éveillé n'est jamais perdu) ; quand aucune aide n'est libre, le conducteur attend sur son propre fil par `park_timeout` au lieu d'attendre qu'une aide se libère ; une aide dort par `park_timeout`, jamais par `sleep`, pour que `close` la réveille et rende sa place de fil ; une attente dont l'échéance est déjà passée à l'appel ne note aucun retard (la précision publiée ne mesure que de vrais réveils) | §3.5, §3.16 point 7 |
| 9 | la source d'horloge extérieure compte son délai de perte à partir du moment où elle est posée (`ExternalClockFeed::start` lit l'horloge), jamais du dernier cycle | §3.16 |
| 10 | la marge de minuterie du système (§3.16 point 7) est posée par `frame-L6`, avec les réglages de l'attente | §3.16, §14 |
| 11 | (précise le point 6) `close` est obligatoire : le conducteur ne garde pas l'ordonnanceur et ne peut rien rendre seul ; lâché sans `close`, il écrit une ligne d'avertissement au journal (canal `frame`) ; la façade (`core-L7`) le ferme dans son ordre d'arrêt ; `close` réessaie tant que l'ordonnanceur répond « occupé » (`task.graph_busy` : un worker tient encore le port un instant après avoir rendu son lot) | §3.5, §4 |
| 12 | (précise le point 3) quand les pas de la piste principale sont retenus parce qu'elle attend son service, les pistes qui l'attendent par leur crochet sont réinterrogées au même cycle : aucune attente croisée sans fin | §3.5, §3.8 |
| 13 | en mode `external`, l'image du maître de phase part au dernier battement reçu (comme en `lockstep`), et son échéance n'entre plus dans celle du conducteur | §3.16 |
| 14 | (précise le point 4) le port trop petit pour un étage de plus est remplacé par un port plus grand, qui garde ses crochets ; l'ancien est désinscrit au retour de ses lots ; de même, l'anneau d'une piste `lockstep` dont `max_pending_ticks` monte est réservé hors de la frame à l'ajout de l'étage, puis mis en place sans allocation dès que l'ancien est rentré | §3.5, §3.16, §6 |
| 15 | (précise le point 8, toutes plateformes) une aide dort par la minuterie la plus précise du système : sous Windows et Xbox, `park_timeout` attend en millisecondes entières, une aide y dort donc par `sleep` (minuterie haute résolution) en tranches d'au plus `frame.wait.helper_slice_ms` (réglage neuf : entier, défaut 50, bornes 1 à 1 000), et relit l'arrêt entre deux tranches ; ailleurs, `park_timeout` ; `close` attend au plus une tranche | §3.5, §3.16 point 7, §9 |
| 16 | (précise le point 3) quand c'est la boîte pleine de la piste principale qui retient son service, le conducteur lui lance un lot sans pas, qui vide sa boîte : la piste et le service repartent ; une seule fonction décide si une piste joue ses pas, pour les pas fixes comme pour les pas variables | §3.5, §3.8 |
| 17 | (précise le point 3 de l'amendement 8) le drapeau « tout lot qui rentre réveille » se tient par sorte de lot (pas, service, image) : quand le conducteur attend une image, seul le retour d'une image le réveille | §3.5 |
| 18 | (précise le point 13) l'image suit les battements en mode `external` seulement quand une source est posée et pas perdue ; sinon elle suit sa cadence | §3.16 |
| 19 | (précise le point 17) quand une image attendue est en vol, un lot de pas dû après le prochain passage de son étage ne réveille pas le conducteur à son retour | §3.5 |
| 20 | (précise le point 16) le lot sans pas de la piste principale part dès que son service est retenu et que sa boîte n'est pas vide | §3.5, §3.8 |
| 21 | un lot de pas refusé par l'ordonnanceur est retenté au plus tard une période plus tard, sans cycle à vide | §3.5 |
| 22 | le marqueur `SimStart` porte le numéro de l'image qui montrera ses pas : la suivante, ou celle d'après si l'image du maître de phase part au même cycle | §3.9 |
| 23 | (précise le point 19) seul un passage de l'étage encore à venir compte, et le conducteur dort au plus jusqu'à ce passage : une image plus longue que sa période ne retarde jamais les pas (DEC-069) | §3.5 |
| 24 | (précise les points 3, 16 et 20) une piste principale retenue garde son échéance de nouvel essai ; en `lockstep`, une piste principale retenue dont la boîte est vide compte comme ayant fini ses pas pour l'image du maître : la boîte pleine de l'étage maître ne bloque jamais tout ; un lot sans pas ne marque ni `lockstep_done` ni l'image d'un pas variable | §3.5, §3.8, §3.16 |
| 25 | (précise le point 8) quand aucune aide n'est libre, le conducteur attend par la même règle que les aides (tranches sous Windows et Xbox) ; une aide dont l'attente finit tôt est réveillée ; une aide prend une attente par comparaison-échange sur la génération (aucun jeton laissé) | §3.5, §3.16 point 7 |
| 26 | (précise les points 6, 9 et 21) le drapeau d'arrêt est remis à faux à la fin de `run`, ce qui garde un arrêt demandé avant `run` ; `ExternalClockFeed::start` reçoit l'instant du conducteur (son horloge, ou celle de l'hôte qui le mène), recalé au premier `run_one_image` ; un lot de service ou une image refusés se retentent comme un lot de pas, par un seul mécanisme, au plus tard au plus court du pas et de la période ; `SimStart` est noté après le départ des images du cycle | §3.5, §3.9, §3.16 |
| 27 | (corrige le §3.6, « la simulation n'attend pas la sortie ») **un emplacement libre reste en réserve** : un lot de pas ne prend un emplacement libre que s'il en reste plus d'un, ou s'il n'y a aucun emplacement publié et pas encore pris à reprendre ; sinon il reprend le dernier publié et y ajoute ses pas. Sans cette réserve, tous les emplacements finissent publiés entre deux images, l'image suivante les prend tous, et une image plus longue que (emplacements − 1) pas bloquait la piste jusqu'à son retour (trouvé à `frame-L2` : 27 ms de retard avec les 3 emplacements par défaut, une piste à 120 Hz et une image de 30 ms). La seule contre-pression reste `max_pending_ticks`. **La réserve ne doit jamais retarder une image en régime** : un lot qui reprend un emplacement cache ses pas déjà finis à l'image qui part pendant lui ; cela n'arrive pas tant qu'une image compte moins de (emplacements − 1) pas. La valeur effective de `frame.pipeline.slots` est donc au moins **1 + pas par image + nombre d'étages**, où pas par image = ⌈cadence de la piste ÷ cadence de l'étage maître⌉ (4 à 120 Hz sous un affichage à 60 Hz ; 3 à 120 Hz sous 144 Hz), recalculée quand l'une des deux cadences change ou qu'un étage s'ajoute, l'anneau grandissant hors de la frame (au rechargement ou à l'ajout de l'étage) ; la valeur demandée (3 par défaut) n'est qu'un plancher. `frame.status` (`frame-L6`) montre la valeur demandée et la valeur effective ; `frame-L2` donne l'accès. Tests : la piste ne se bloque jamais pour une image longue, avec les 3 emplacements par défaut (un étage) et avec deux étages ; à 120 Hz sous 60 Hz, aucun pas fini n'attend une image de plus (test des marqueurs) | §3.6, §9.4 |
| 28 | (complète le point 27 pour plusieurs étages) **un étage au-delà du premier ne retient jamais la piste** : un emplacement lu par le premier étage et qui attend un étage suivant n'est ni libre ni reprenable, et une image longue de cet étage suivant bloquait la piste, quelle que soit la règle sur les cadences (le nombre d'emplacements qu'il tient dépend de la durée de son image). Quand un lot de pas ne trouve ni emplacement libre ni emplacement publié à reprendre, il reprend le plus ancien emplacement qui attend un étage au-delà du premier sans que cet étage l'ait encore pris : cet étage saute ces pas et montre les suivants, à sa cadence, comme une publication manquante (§3.9). L'étage maître ne saute jamais un pas, la simulation n'attend jamais la sortie. Pour qu'il reste toujours de quoi reprendre, une image d'un étage qui peut sauter laisse derrière elle son emplacement le plus récent quand, sans lui, la piste n'aurait ni emplacement libre ni emplacement à reprendre (un emplacement qui attend le premier étage ne compte pas) ; l'image suivante de l'étage le prend si la piste ne l'a pas repris, et l'étage lit toujours ses pas dans l'ordre. Le premier étage qui peut sauter est celui qui suit le maître et tout étage déclaré « chaque pas ». Les sauts sont comptés par étage (`frame.output.steps_skipped`, montré par `frame.status` à `frame-L6`). Un étage qui doit montrer chaque pas (un enregistrement) le déclare à son ajout : ses emplacements ne se reprennent pas, et ses pas comptent alors dans `max_pending_ticks`, seule contre-pression. Tests : deux étages, le second lent et long : aucun blocage, sauts comptés ; un étage déclaré « chaque pas » : aucun saut, la contre-pression tient | §3.6, §3.9 |
| 29 | (complète les points 27 et 28, d'après la conformité de `frame-L2`) **Ordre des étages dans l'anneau** : le maître de phase est toujours le premier étage que lit un emplacement, puis les étages déclarés « chaque pas », puis les étages qui peuvent sauter, dans l'ordre de leur ajout ; le rang d'un étage dans l'anneau ne dépend plus de son rang de déclaration, et un changement de `frame.output.phase_master` (ou l'ajout d'un étage « chaque pas ») réordonne l'anneau au point de service suivant, hors de la frame. Ainsi la règle du point 27 (1 + pas par image du maître + nombre d'étages) et la reprise du point 28 tiennent quel que soit le maître. **Un lot qui n'écrira aucun pas** (réglages seuls, piste en pause, crochet « pas encore ») ne prend aucun emplacement et n'en reprend aucun. **Le décompte des pas en attente** (`max_pending_ticks`) ne compte que le maître et les étages « chaque pas », jamais un étage qui peut sauter. **Aucune allocation dans un cycle**, même quand un étage s'ajoute alors que des emplacements sont dehors : toutes les réserves de l'anneau et des images (liste des emplacements libres comprise) sont faites à l'ajout, hors de la frame, et une image qui revient échange sa réserve contre une réserve déjà prête. **La cadence d'un étage lue au retour d'une image** qui change le nombre d'emplacements nécessaire ne fait grandir l'anneau qu'au point de service suivant ; jusque-là, l'ancien nombre tient. Renvois à `frame-L6` : recalculer le nombre d'emplacements quand une cadence change, réordonner l'anneau quand le maître change, afficher `pipeline_slots` (valeur demandée et effective) et `steps_skipped` par étage dans `frame.status`. Tests : maître déclaré au rang 1 avec une image longue (aucun blocage, aucun retard) ; un lot de réglages seuls ne prend aucun emplacement ; zéro allocation sur les passages neufs (deux étages, reprise, emplacement laissé, passage au second étage, emplacement rendu non lu) et pendant le retour d'un lot et d'une image en vol lors de l'ajout d'un étage | §3.6, §14 (`frame-L6`) |
| 30 | (d'après les corrections de la conformité de `frame-L2`) **Dans un cycle, l'image de l'étage maître part avant les lots de pas** : elle prend ce qui est publié, puis les lots prennent des emplacements libres ; un lot ne continue plus l'emplacement que le maître allait lire au même instant, et le maître ne reste jamais sans nouveauté parce que des lots tombent en même temps que ses images (l'image ne perd rien : un lot lancé dans le même cycle n'a encore rien publié). Pour que la simulation n'attende jamais, l'image du maître suit la même règle que celle d'un étage qui peut sauter (point 28) : elle laisse son emplacement le plus récent quand, sans lui, la piste n'aurait ni emplacement libre ni emplacement à reprendre ; ce pas lui arrive à l'image suivante, et cela n'arrive que si l'anneau est plein. **Un étage « chaque pas » retient la piste** soit par `max_pending_ticks`, soit par le manque d'emplacements ; les deux sont des contre-pressions voulues, comptées séparément (`pending_blocked`, `slot_blocked`, montrés par `frame.status` à `frame-L6`). **Le retour d'un lot de service n'alloue rien** quand une piste ou un étage s'ajoute pendant qu'il est dehors : ses listes sont échangées contre des listes préparées à l'ajout, comme pour l'image (point 29) | §3.6, §3.4 |
| 31 | (d'après la seconde conformité de `frame-L2`) **Une image d'un étage qui peut sauter ne prend que son emplacement le plus récent** : les emplacements plus anciens qui l'attendent sont rendus libres aussitôt, leurs pas comptés comme sautés (`steps_skipped`) ; un tel étage ne tient donc jamais plus d'un emplacement, et la piste comme le maître gardent toujours de quoi écrire et lire (une image longue d'un étage secondaire n'affame plus le maître et ne retient plus la piste, ni par manque d'emplacement ni par `max_pending_ticks`). La règle « laisser son emplacement le plus récent » des points 28 et 30 reste pour le cas où même cet emplacement manquerait. Test : un étage qui peut sauter, à 30 Hz, aux images de 40 ms puis de 200 ms : après l'échauffement, chaque image du maître montre au moins un pas nouveau, `pending_blocked == 0` et `slot_blocked == 0` | §3.6 |
| 32 | (d'après la quatrième relecture complète de `frame-L2`) **En `lockstep`, l'image du maître ne laisse aucun emplacement** : la piste y attend l'image de toute façon, la réserve du point 30 n'y servirait qu'à faire montrer à une image deux tours d'un coup ; et la bascule « pas » → « image » se décide dans la passe du maître, avant les lots, dès que toutes les pistes `lockstep` éveillées ont fini leur tour et sont à la maison (l'image part alors avant tout lot, de service compris : un service demandé à chaque cycle ne la retient jamais, et un lot d'une autre piste ne prolonge pas l'emplacement qu'elle va lire) ; la retenue de la piste principale par son service (point 24) ne compte que dans la seconde passe, quand tous les lots du cycle sont connus (jamais sur une retenue lue au cycle précédent : une image ne part jamais sans les pas de la piste principale). Test : `lockstep` avec un service redemandé à chaque retour et une écriture par lot ; les images et les pas continuent. **La liste des retours du maître est ramassée au retour de son image** (échangée contre une liste préparée hors de la frame, versée au prochain lot de service) : depuis le point 30, le maître n'est presque jamais « à la maison » quand le lot de service part, et une liste ramassée seulement là grossirait jusqu'à retenir le lot de service pour toujours (cas d'un maître dont les images durent plus que sa période). Les listes de réserve des retours (`spare_returns`) sont préparées à l'ajout d'une piste ou d'un étage, comme les autres (point 30). Limite écrite : avec un étage « chaque pas » lent, l'un des deux attend, le maître (pas de nouveauté) ou la piste (contre-pression comptée) ; c'est le choix du point 30 | §3.6 |
| 33 | (d'après les corrections du cinquième tour de relecture de `frame-L2`) **Après un lot de service, les pas dus passent avant le lot de service suivant** (le conducteur retient par piste si son dernier lot était de service) ; s'il n'y a pas de pas dû, le service repart aussitôt ; une demande de service posée par un lot de pas passe avant ses pas, comme avant. Sans cette règle, une piste dont chaque lot de service redemande le suivant (commandes envoyées en continu par un agent, chargement progressif, échéance toujours dépassée) ne jouait plus aucun pas, contre le §3.8 (« les pas de la piste attendent au plus » le budget d'un lot de service). Test : chaque lot de service demande le suivant ; sur 30 pas dus, au moins 29 pas et 29 lots de service | §3.8 |
| 34 | (d'après la conformité de `frame-L2`, DEC-148, DEC-089) **la logique du conducteur se prouve en temps simulé** (cycles menés à la main, instants donnés) : aucun blocage, un lot part au cycle de son pas, aucun réveil pour un lot dû après le passage de l'étage, nombre de réveils par image ; ces tests ne dépendent pas de la machine et restent dans les contrôles ordinaires. **La tenue de l'horaire en temps réel** (retard d'un lot, images plus longues que leur période) ne se vérifie que hors des contrôles ordinaires : une étape de `tools/check.sh` qui ne tourne que nommée, jouée au calme sur la machine de mesure (et, plus tard, le banc `bench/frame-pipeline`) ; écrit par `frame-L2` (exception pour `tools/check.sh`) Ce que l'application a montré : la lecture `FrameConductor::wakes_awaited(deadline)` (ce qui réveillerait une attente, sans dormir) et `LotKinds::has` entrent à l'interface publique, pour les tests en temps simulé ; la règle du point 30 (le maître laisse son dernier emplacement) ne se reproduit pas en temps simulé (il faut un maître dont les images reviennent en retard sur une machine chargée) : elle est prouvée par l'étape nommée `frame-realtime` ; restent dans les contrôles ordinaires les tests en temps réel qu'une machine chargée ne fait pas échouer (ils ne bornent qu'un minimum, jamais un retard). | §14 |
| 35 | ce que la conformité finale de `frame-L2` a réglé : exception de fichier à `frame-L2` pour sa ligne de `docs/manual/workspace-tools.md` (l'étape `frame-realtime`, point 34) ; **demandes à `frame-L3`** (premier lot qui reprend `t3dd_frame`) : les tests `clock_source_loss_falls_back_visibly` et `clock_source_loss_counts_from_its_pose` (`tests/l2_cases/clock_source.rs`) ne dépendent plus de la charge de la machine (délai de perte long, comme `external_beats_pace_the_images`, ou passage dans `frame-realtime`) ; le commentaire de `src/conductor/config.rs:70-71` dit que `frame.wait.precision_window` est déclaré (amendement 8 point 8) ; le nombre de sortes de lots se lit `LotKind::ALL.len()` (`cycle.rs`, `port.rs`), jamais écrit en dur | §14, P1-lots |

**Amendement 10 (2026-11-26, validé par DEC-233)** : ce que l'amendement 24 d'`ecs.md` demande à `frame-L3`. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 36 | **Sous-pas et liaison des systèmes** (`ecs.md` amendement 24 points 3 et 4). Une famille à `SubSteps(n)` a, pour chaque système, **un nœud par passage**, construit par `SystemDecl::build` avec `SystemSetup { rank, pass: k, … }` ; le gabarit range les rangs passage par passage (tous les nœuds du passage k avant ceux du passage k + 1) et pose l'arête d'ordre d'un passage au suivant : l'ordre « passage, puis clé » des changements de structure en vient, le monde n'y ajoute rien ; la porte de `StepQuota` est fausse pour un passage k ≥ n (n lu à la frontière) ; combien de passages compiler (la borne de n, ou n avec une recompilation quand il monte) est au choix de `frame-L3`, le monde n'en dépend pas. À la compilation d'un graphe, le gabarit remplit un `GraphSystems` (`add` pour chaque système, `add_node_writes` pour ses nœuds exclusifs qui écrivent, `check`) qu'il garde avec le graphe compilé ; S6, ou S2 pour une piste qui naît, appelle `World::prepare_systems(slot, &systems)` **avant** `World::storage_binding()` ; le conducteur remplit un `NodeSet::for_graph(slot, …)` pour le graphe qu'il joue. `frame-L3` dépend d'`ecs-L6b` (et non plus d'`ecs-L6`, coupé en trois lots) | §3.7, §3.8, §3.16 point 9, §14 |
| 37 | **Un pas abandonné, pour `frame-L3`** (`ecs.md` amendement 24 points 14 à 16 ; un nœud planifié plusieurs fois dans le pas, par sous-pas, revient à l'état d'avant son premier plan) : la porte de fin du passage n'appelle `World::abandon_step` qu'après la fin de tous les plans du pas (aucun plan d'un nœud du pas ne tourne encore) ; les systèmes du pas reprennent alors l'état d'avant leur plan, curseurs d'événements et échéance compris, et un test du conducteur le vérifie sur un pas en faute | §3.7 |

**Amendement 11 (2026-11-26, validé par DEC-233 et DEC-236)** : ce que l'audit « tout est réglable » du code fusionné (`t3dd_frame`, 2026-11-26) et `reglages.md` amendement 19 demandent à ce design. Le mainteneur : « je veux pas de valeurs en dur » ; tout est levé avant la fusion de `core-LT5` (DEC-236). Les points suivent la numérotation des amendements 9 et 10. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 38 | **les réglages que le conducteur fusionné tient sont déclarés tout de suite** (`reglages.md` amendement 19 points 2 et 13) : l'ensemble `FrameConductorSettings` (`#[derive(Settings)]`, `src/settings/conductor.rs`) déclare `frame.tracks.initial`, `frame.tracks.limit`, `frame.pipeline.slots`, `frame.clock_mode`, `frame.time_scale`, `frame.sim.catchup_span_ms`, `frame.sim.max_ticks_per_job`, `frame.sim.max_backlog_ticks`, `frame.pipeline.max_pending_ticks`, `frame.sim.variable.min_step_fraction`, `frame.sim.variable.max_step_ticks`, `frame.lockstep.substeps`, `frame.settings.mailbox_slots`, `frame.clock.external_timeout_periods`, `frame.output.phase_master`, `frame.pacing.markers`, `frame.wait.precision_window`, `frame.wait.helper_slice_ms` et `frame.sim.backlog_lots` (point 40), avec les défauts, bornes et prises d'effet du §9 et des amendements 7 à 9 ; `FrameSettings::default()` et les défauts de `ClockSettings` se tirent du `Default` de l'ensemble ; `HELPER_SLICE_MS` et son `clamp` disparaissent. `src/settings.rs` devient le module `src/settings/` (`mod.rs`, `conductor.rs`, et vides `service.rs`, `publish.rs`, `idle.rs`, `history.rs`, où `frame-L3`, `L4`, `L5` et `L6` déclarent chacun les réglages qu'ils lisent). `frame-L6` garde l'inscription, les commandes, `frame.sim.rate_hz`, `frame.sim.step_mode`, les règles de l'attente et le manuel. Lot : `levee-frame` | §9, §14 |
| 39 | (audit, mineur 1) la règle `auto` de `frame.sim.max_ticks_per_job` est plafonnée à la borne haute du réglage (64), lue de l'ensemble (`FrameConductorSettings::MAX_TICKS_PER_JOB_RANGE`, `reglages.md` amendement 19 point 15), jamais recopiée, dans `ticks_per_job_for_span` et `catchup_limits` ; la valeur ramenée est dite dans `frame.status` (`frame-L6`). Test `ticks_per_job_capped_at_1000_hz`. Raison : à 1 000 pas par seconde, la règle rendait 67 | §9 |
| 40 | (`reglages.md` amendement 19 point 3) `BACKLOG_LOTS`, le facteur de la règle `auto` de `frame.sim.max_backlog_ticks` (« deux lots »), devient le réglage `frame.sim.backlog_lots` : entier, 2, `machine = none`, 1 à 16, lots, piste (`track`) ; projet, scène, session ; au lot de service suivant, comme `max_backlog_ticks`. Lot : `levee-frame` | §9 |
| 41 | (mineur 2, `reglages.md` amendement 19 point 14) `SettingsMailbox::new` ne ramène plus rien : la valeur arrive contrôlée (bornes 2 à 1 024 de `frame.settings.mailbox_slots`) ; un conducteur créé sans registre contrôle ses `FrameSettings` par la déclaration et refuse avec la plage. Lot : `levee-frame` | §3.15 de `reglages.md`, §9 |
| 42 | (mineur 3) les unités viennent de `t3dd_base` (`NS_PER_SECOND`, deux fois dans la crate, `NS_PER_MS`, `MS_PER_SECOND` ; `core.md` amendement 24 point 9). Lot : `levee-frame` | §9 |
| 43 | (mineur 4) « la liste de retour a deux fois plus de places que la boîte aux lettres » (amendement 7 point 3) est une seule constante, `RETURNS_PER_MAILBOX_SLOT = 2`, `Fixed (structure)` (le double tampon : une boîte en remplissage, une en retour, si bien que la liste n'est jamais pleine), lue aux quatre endroits et par la contre-pression « plus de la moitié » de `mail.rs` ; de même, la capacité de l'anneau de la source d'horloge (deux fois les battements de `frame.clock.external_timeout_periods`, amendement 8 point 8) lit `BEATS_PER_TIMEOUT_PERIOD = 2`, `Fixed (structure)` (la fenêtre écrite et la fenêtre lue). Lot : `levee-frame` | §3.4, §9 |
| 44 | (mineur 5) entrent au tableau « Constantes gardées en dur » : quatre classes par puissance de deux de l'histogramme des retards de réveil (`Fixed (format)`, la résolution que rapporte `WaitPrecision`), les centiles 99 et 99,9 de `p99_ns` et `p999_ns` (`Fixed (format)`), `MIN_RING_SLOTS = 2` (`Fixed (structure)`, que la déclaration de `frame.pipeline.slots` nomme pour sa borne basse, `reglages.md` amendement 19 point 9), `GROUP_TRACKS`, les deux constantes ci-dessus ; les autres constantes reçoivent leur phrase avec la sorte de l'audit | §9 |
| 45 | ce que l'amendement 9 point 35 donnait à `frame-L3` dans les fichiers du conducteur passe à `levee-frame`, qui les tient : `[u64; 3]` et `0b111` tirés de `LotKind::ALL.len()` (`cycle.rs`, `port.rs`) ; le commentaire de `conductor/config.rs` qui disait `frame.wait.precision_window` non déclaré est corrigé. Lot : `levee-frame` | §14 |
| 46 | (`ecs.md` amendement 25 point 2) quand la cadence d'une piste change au lot de service (`TrackClock::reload_rate`), `frame-L3` appelle `World::apply_step_facts` avec la durée du pas et le retard toléré neufs ; le budget des lots de service et la fenêtre `auto` du journal du monde suivent. Lot : `frame-L3` | §3.6 |
| 47 | exceptions de fichiers : `levee-frame` possède `crates/t3dd_frame/src/conductor/**`, `src/clock/**`, `src/clock_source/mod.rs`, `src/ring/mod.rs`, `src/track/group.rs` et `src/settings/**` (repris de `frame-L6` jusqu'à sa fusion), et finit avant le départ de `frame-L3` ; il lance `dev.hardcoded.check` sur ses fichiers avant de rendre la main | §14 |
| 48 | (`ecs.md` amendement 24 point 28) **la clé des événements de présentation, un seul mécanisme** : le monde reçoit le pas simulé à `World::open_step` (la piste le tient ; une rafale de resimulation ouvre le pas rejoué avec le sien) ; le registre des effets (`frame-L9`) reçoit la clé d'un événement de présentation que le monde a posée (source en identité stable, type, pas, rang), ou une empreinte stable de 64 bits de (source, type, rang) que le monde fournit, avec son pas, au lieu d'en calculer une seconde ; la clé n'existe que sous l'option `rollback` (§3.15 : un jeu solo ne paie aucune clé). Lots : `ecs-L10` (la clé, et l'appel d'`open_step` changé dans `frame` avec sa signature), `frame-L9` (le registre des effets) | §3.15, §4 |
| 49 | (arrêt de l'auteur de `levee-frame`, 2026-11-27 : la déclaration ne compile pas sans la réflexion) (a) **exceptions de fichiers de `levee-frame`** : `crates/t3dd_frame/Cargo.toml`, pour faire de `t3dd_reflect` une dépendance normale (le code que produit `#[derive(Settings)]` la nomme) et l'inscrire dans `public-deps`, rien d'autre ; `crates/t3dd_frame/tests/**`, pour les tests neufs du lot et pour adapter la forme des appels qu'il change, rien d'autre. (b) **Les cinq réglages « entier ou `auto` »** (`frame.sim.max_ticks_per_job`, `frame.sim.max_backlog_ticks`, `frame.pipeline.max_pending_ticks`, `frame.sim.variable.max_step_ticks`, `frame.lockstep.substeps`) se déclarent dans la forme facultative (`Option<u32>`, `reglages.md` §3.3), vide par défaut : vide veut dire « la règle `auto` », que le conducteur applique piste par piste avec la cadence de la piste (point 39) ; la borne déclarée vaut pour une valeur écrite comme pour ce que la règle rend. `frame-L6`, qui déclare `frame.sim.rate_hz`, pourra en faire des défauts dérivés (`reglages.md` §3.3) sans changer ce que lit le conducteur. (c) **`FrameRing::new` ne relève plus rien en silence** (`reglages.md` amendement 19 point 14) : il rend un `Result` et refuse un nombre d'emplacements sous `MIN_RING_SLOTS`, en citant la plage ; la borne basse de `frame.pipeline.slots` lit cette constante de structure (`reglages.md` amendement 19 point 9) ; une seule fonction calcule les limites du retard, qui prend le nombre de lots (`frame.sim.backlog_lots`), sans seconde forme gardée pour les tests. (d) `frame.output.phase_master` est un nom (`NameId`), `main` par défaut ; un nom qui ne désigne aucun étage rend `main`, le repli du §9, et `frame.status` le dit (`frame-L6`). (e) `frame.sim.rate_hz` et `frame.output.rate_hz` ne sont pas déclarés par `levee-frame` (aucun lecteur dans ses fichiers) : `frame-L6` les déclare | §9, §14 |
| 50 | (conformité courte de `levee-command` ; précision de l'amendement 7 point 9 ; `commandes.md` amendement 32 point 30) **le pas que le conducteur passe à S2** (`GlobalInput::tick`) est le dernier pas que la piste principale a joué avant ce lot de service, jamais le suivant : un appel global accepté à la frontière du pas k est relevé au pas k, et une session exportée le rejoue à sa place. `frame-L3` le passe ainsi et le tient par un test | §3.8 |
| 51 | (conformité courte de `levee-frame`, 2026-11-27) (a) **la forme de la déclaration** (précise les points 38 et 39) : la dérivation ne prend ni structure imbriquée ni point dans un nom de champ (`reglages.md` amendement 19 point 45) ; les réglages du conducteur sont donc onze ensembles `#[derive(Settings)]` de `src/settings/conductor.rs`, un par domaine (`FrameTimeSettings`, `FrameTracksSettings`, `FramePipelineSettings`, `FrameSimSettings`, `FrameVariableStepSettings`, `FrameLockstepSettings`, `FrameMailboxSettings`, `FrameClockSourceSettings`, `FrameOutputSettings`, `FramePacingSettings`, `FrameWaitSettings`), réunis sans dérivation dans `FrameConductorSettings`, comme `TaskSettingSets` ; le lecteur est `FrameSettings::read(&FrameConductorSettings)` ; la constante du point 39 est `FrameSimSettings::MAX_TICKS_PER_JOB_RANGE`. (b) **Le mot `auto`** (précise le point 49 (b) et les cinq lignes « entier ou `auto` » du §9) : ces réglages valent un entier, ou vide (`{}` dans un fichier, `null` en JSON) pour la règle `auto` ; le mot `auto` n'est admis que pour un défaut dérivé (`reglages.md` §3.3) et reste refusé (`setting.wrong_type`, dont le message dit comment écrire la valeur vide) jusqu'à ce que `frame-L6` en fasse des défauts dérivés. (c) **`frame.output.phase_master` est une clé de nom** (corrige le point 49 (d)) : `NameKey`, la clé que portent déjà les étages et les adresses de sortie, défaut `MAIN_OUTPUT` lu de la constante ; rien à interner à la construction, `setting.get` rend `"main"`, et un texte qui n'est pas une clé est refusé à l'écriture au lieu de se replier en silence sur `main` ; `t3dd_settings` admet `NameKey` comme type de réglage (`levee-settings`, `reglages.md` amendement 19 point 45), et `levee-frame` le prend à sa refusion. (d) **Deux lignes du §9** (amendement 8 point 8, amendement 9 point 15) : `frame.wait.precision_window` : entier, 1 024, `machine = none`, environ mille réveils laissent un réveil propre au 99,9e centile, 64 à 65 536, réveils, `global` ; projet, plateforme ; `author` ; au démarrage de l'hôte (l'attente réserve sa fenêtre quand l'hôte la construit). `frame.wait.helper_slice_ms` : entier, 50, `machine = none`, une aide relit l'arrêt assez souvent pour que la fermeture de l'attente ne se sente jamais, 1 à 1 000, ms, `global` ; plateforme ; `author` ; au démarrage de l'hôte. (e) **Un réglage ne promet pas un effet qu'il n'a pas** (`commandes.md` amendement 32 point 20) : tant que le conducteur ne lit `FrameSettings` qu'à sa naissance, les réglages du point 38 déclarent `reload(host)` (« the conductor reads it when it is made »), sauf ceux dont le §9 le dit déjà ; le lot qui donne au conducteur la lecture en marche (`frame-L3` pour ce qui passe au lot de service, `frame-L6` pour le reste) remet la prise d'effet du §9, réglage par réglage, chacun avec son test, avec une exception de fichier sur `src/settings/conductor.rs`. (f) **Plus aucun relèvement en silence** (précise le point 49 (c)) : `FrameRing::new` refuse aussi une capacité sous la borne basse de `frame.pipeline.max_pending_ticks` (`FrameSlot::new` ne relève plus rien) ; le diviseur du pas variable est un `NonZeroU32` (`VariableBounds::min_step_fraction`), sans `max(1)` sur le pas ; l'attente à aides refuse zéro aide et une fenêtre de zéro réveil ; une boîte aux lettres de zéro place ne se construit pas hors de la crate. (g) **Une plage se contrôle sur la valeur écrite, avant toute conversion** : `frame.time_scale` à sa borne basse (0,001) était refusé, la conversion en vitesse à virgule fixe l'arrondissant juste en dessous ; un test tient les deux bornes de chaque réglage converti. Lot : `levee-frame` | §9, §14 |
| 52 | (premier tour de relecture complète de `levee-frame`, 2026-11-27 ; complète le point 51) (a) **`HelperSleepWaiter::with_sleep` refuse une tranche sous la borne basse de `frame.wait.helper_slice_ms`** (`setting.out_of_range`, la clé et la plage lues des constantes), à côté de son refus de zéro aide ; le relèvement à une nanoseconde part : c'était une valeur ramenée en silence (point 51 (f)), et une aide qui dort par tranches d'une nanoseconde occupe un cœur entier. (b) `SettingsReturns::new` devient `pub(crate)`, comme `SettingsMailbox::new`, avec le même essai de compilation refusée. (c) **`FrameSettings::check` refuse `frame.tracks.initial` au-dessus de `frame.tracks.limit`**, en nommant les deux clés ; un test pose chaque champ juste sous sa borne basse et juste au-dessus de sa borne haute et attend le refus qui nomme le réglage : toutes les lignes de `check`, pas quatre. (d) **La portée `track`** de dix réglages est celle du §9, mais le conducteur lit une seule valeur pour toutes ses pistes : `frame-L3` donne à chaque piste sa lecture, et `frame-L6` n'inscrit ces ensembles qu'ensuite ; d'ici là aucun ensemble `frame.*` n'est inscrit, si bien qu'aucune valeur posée sur une piste n'est acceptée sans effet. (e) Les tests `tests/l1_*.rs` et ceux de `src/clock/track_clock.rs` lisent des constantes les défauts déclarés et l'unité du socle qu'ils recopiaient : un défaut qui change ne laisse pas un test sur l'ancienne valeur (exception de fichiers : `crates/t3dd_frame/tests/l1_*.rs`). (f) Une documentation ne recopie pas une borne en chiffres : elle renvoie à la constante. (g) `frame-L6` dit dans `frame.status` le plafond des sous-pas d'une piste en `lockstep` quand il change sa cadence (comme le point 39 pour `max_ticks_per_job`), et déclare `frame.wait.helper_threads`, dont le refus « aucune aide » cite alors la plage. Lot : `levee-frame` ; (d) `frame-L3` et `frame-L6` ; (g) `frame-L6` | §3.16, §9, §12 |
| 53 | (second tour de relecture de `levee-frame` : propre ; précise le point 52) (a) **`HelperSleepWaiter::with_sleep` refuse une tranche hors de la plage de `frame.wait.helper_slice_ms`, des deux côtés**, par la fonction qui contrôle déjà les bornes du conducteur : un seul refus, écrit une fois. (b) La table du test qui essaie chaque ligne du contrôle se compare aux réglages déclarés : un contrôle ajouté sans ligne dans la table fait échouer le test. (c) Sur le chemin du registre, chaque valeur est contrôlée deux fois (à la lecture, puis à la naissance du conducteur) : c'est à la construction seulement, et rien n'est à retirer. (d) Le remplissage d'un gabarit de message à partir de ses détails est écrit dans trois crates : un constructeur partagé du socle le dira une fois (`core-LT6`). (e) **Un test ne dépend pas de la charge de la machine** : `a_slow_skipping_stage_never_starves_the_master` a échoué une fois sur `develop`, machine très chargée (son étage lent dessine sur un vrai fil, que le test n'attendait pas) ; il attend des faits au lieu du temps qu'un fil a eu (exception de fichier : `crates/t3dd_frame/tests/l2_cases/lots.rs`, pour ce test et ceux de la même forme). Lot : `levee-frame` | §3.16, §9, §12 |
| 54 | (conformité finale de `levee-frame`, 2026-11-27 ; précise les points 44, 49 (b) et 52 (c), (d), (f)) (a) **Une borne que deux réglages partagent s'écrit une fois** (`reglages.md` amendement 19 point 46) : quand la règle `auto` d'un réglage « entier ou `auto` » rend une valeur que la borne d'un autre limite, les deux déclarations nomment la même constante de borne ; écrites chacune de leur côté, il suffisait d'en monter une pour que la règle rende une valeur hors de la plage de l'autre, sans refus. (b) **La borne haute de `frame.tracks.limit` est la limite de structure des identifiants de piste** (`reglages.md` amendement 19 point 9) : la déclaration la lit de la constante au lieu de la recopier ; la table des pistes ne ramène alors plus rien en silence : une limite lui arrive contrôlée (`levee-frame` reçoit `src/track/table.rs` pour ce seul retrait et son commentaire). La dérivation ne prenant pas la constante de la table (privée, d'un autre type entier), la déclaration nomme la plus grande valeur du type de l'identifiant, et **une assertion à la compilation, dans ce même fichier, lie la borne de la déclaration à la constante de la table** : si un identifiant changeait de largeur ou si l'un d'eux était réservé, la compilation le dirait (quatrième tour de relecture). (c) **`frame.tracks.initial` ne dépasse pas `frame.tracks.limit`** : la combinaison est jugée par le registre, comme contrôle de l'ensemble `frame.tracks`, par la fonction que le constructeur du conducteur appelle déjà (point 52 (c)) : les deux chemins rendent le même verdict. (d) **Qui inscrit `frame.*`** (précise le point 52 (d), qui compte neuf réglages de portée `track`, pas dix) : aucun hôte qui fait tourner un conducteur n'inscrit ces ensembles avant `frame-L6` ; l'hôte de réglages (`core-L7a`), qui n'a ni conducteur ni piste, les inscrit pour les montrer : ils y sont contrôlés et gardés jusqu'à leur lecteur, et aucune valeur de portée `track` ne peut y être posée, faute de piste. (e) **La description d'un réglage dit ce qu'il règle** : elle ne promet pas un effet qu'un autre lot écrira et ne renvoie pas au design, que la personne qui la lit n'a pas ; ce qui n'est pris qu'à un moment donné se lit dans la prise d'effet déclarée. (f) Les constantes du point 44 se lisent dans le code, avec leur sorte et leur raison : le tableau « Constantes gardées en dur » du §9 y renvoie sans recopier leur valeur. Lot : `levee-frame` | §3.4, §9 |

**Amendement 12 (2026-11-27, validé par DEC-233)** : ce que l'arrêt de l'auteur de `frame-L3` sur dix points où ce design ne s'écrivait pas tel quel, et la conformité courte de ce qu'il a livré, ont fait trancher (étude de l'architecte du 2026-11-27, relue par l'agent qui conduit). Le lot se coupe : **`frame-L3`** reprend ce qui est livré (points 60, 61, 62, 65, 66, 67, 70) et passe sa relecture ; **`frame-L3b`** écrit la frontière, les naissances et les réglages par piste (points 55 à 59, 63, 64, 68, 69), après `commandes-L12` (`commandes.md` amendement 34) et `ecs-L8a` (`ecs.md` amendement 26). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 55 | (arrêt de l'auteur de `frame-L3`, point 1) **L'état de la frontière d'une piste voyage avec son lot** : `TrackLot` gagne `boundary: TrackBoundary` (`src/step/state.rs`) : la table des commandes de la piste (`TrackCommands`, ouverte par `Registry::open_track`), son historique de documents (`Box<dyn StepSink>`, `NoDocuments` par défaut, boîte vide sans allocation), le crochet de frontière, le budget et les bornes `command.play.*` lus, les versions des ensembles lus par le nœud 1, et les réglages de l'horloge changés (point 64). `MainServiceLoad` gagne la source des sauvegardes (amendement 7 point 8), les commandes globales de S2 (`GlobalCommands`, `commandes.md` amendement 34), le crochet de réglages (`SettingsFanout`) et le crochet d'échange du code (point 65) ; `set_settings_service` prend aussi `GlobalCommands` et la `CallSource`. Ni l'un ni l'autre ne vit dans le monde (emprunt double) ni dans une tâche (verrou). Une piste ajoutée par l'hôte est ouverte par `FrameConductor::open_boundary`, hors de la frame ; une piste qui naît, par S2 avant son pas 0 ; retirée, par S2 (`close_track`). Coût : un champ lu par pas ; rien par lot (la boîte se déplace). Exception de fichier : `src/conductor/lot.rs`, ces champs, leur valeur vide dans `TrackLot::new` et `MainServiceLoad::new`, rien d'autre | §3.6, §3.7, §3.8, §4 |
| 56 | (point 2) **le nœud 2** tient sa `StorageShare` depuis la liaison et passe la part elle-même à `play_boundary_reads` (`ecs.md` amendement 26 point 1) ; son plan lit `BoundaryReads::pending_len` par un accès typé à la ressource ; son échéance est la ressource `BoundaryDeadline` (`STEP_RESOURCES`), que le nœud 1 écrit seulement quand il a rangé des lectures : rien de plus par pas sans lecture. Lot : `frame-L3b` | §3.7 (nœud 2), §4 |
| 57 | (point 3) `BoundaryHook` et `ChangeRoute` sont des types de `t3dd_command` (`commandes.md` amendement 34 point 1) ; le nœud 1 passe le crochet de la piste (`TrackBoundary::hook`) dans `BoundaryInput::hook` ; `frame-L9` les implémente sans changer. Lot : `frame-L3b` | §3.15, §4 |
| 58 | (points 1 et 4) le nœud 1 fait (a) par `World::drain_sent_commands(&mut commands.sent_calls(…))`, puis (a′) et (b) par `apply_surface_writes`, avec la même table : un seul ordre de rangs pour la frontière ; S2 prend `waiting` et `ids` de `MainServiceLoad::global` (`GlobalCommands`), `steps` de l'historique de la piste principale, `tick` le dernier pas qu'elle a joué (amendement 11 point 50). Lot : `frame-L3b` | §3.7, §3.8 |
| 59 | (point 5) **le nœud 1 lit le budget et les bornes par le lecteur de la façade** (`BoundarySettingsReader`, deux déclarations d'ensembles et une fonction, `Copy`), pris par le gabarit à l'assemblage et par le gabarit de service pour les naissances : à l'ouverture de la table, puis seulement quand l'étape 1c a changé l'un des deux ensembles (versions notées dans `TrackBoundary`) ; sans copie, les défauts déclarés. Rien par pas quand rien ne change. Lot : `frame-L3b` | §3.7 (nœud 1), §3.15, §4 |
| 60 | (point 6) `StepTemplate::assemble(self, target: &StepTarget, systems: &[StepSystem]) -> Result<StepGraph, FrameError>` : `StepTarget` porte l'identité du monde (réservée pour une piste qui naît), ses types figés (`&FrozenTypes`) et son mode d'autorité ; `StepTarget::of(&World)` pour un monde qui tourne ; `StepSystem` est la déclaration d'un système et le drapeau de présence de son module ; le gabarit tire les nœuds d'application d'`apply_nodes` (`SystemNodes` et `ApplyNodeFactory` n'existent pas). Le graphe se compile sans le monde. Lot : `frame-L3` | §3.7, §4 |
| 61 | (point 7) le `NodeSet` du nœud 10 est fait à l'assemblage : tous les rangs du graphe, sauf les passages k ≥ 1 d'une famille à sous-pas (ils écrivent les types du passage 0) ; exact, aucune écriture par nœud dans le pas. La ligne `frame-L3` de `P1-lots.md` « `NodeSet` rempli des nœuds lancés » se lit ainsi. Lot : `frame-L3` | §3.7, §3.16 |
| 62 | (point 8) codes neufs du domaine `frame` : `frame.node_input_not_lot` (un nœud exclusif d'un pas reçoit une entrée qui n'est pas le lot d'une piste), `frame.unknown_phase` (un système déclare une phase que le pas n'a pas), `frame.order_cycle` (les contraintes d'ordre d'une phase font un cycle), `frame.segment_index_full` (un pas fermé au-delà de la place que l'emplacement a réservée : une faute du nœud 10, jamais un cas ordinaire, puisque l'index est réservé pour `max_pending_ticks`), `frame.family_unknown` (un système nomme une famille qu'aucun module n'a déclarée). Lot : `frame-L3` (déjà écrits) | §9 |
| 63 | (point 9 ; précise le §3.8, lignes S2 et S6, et l'amendement 8 point 7) **le paquet de service a une partie typée** : `ServiceBundle` gagne `graphs: Option<Box<CompiledTrackGraphs>>` (graphe de pas et graphe de service compilés pour la piste servie) et `births: Vec<TrackBirth>` (réservation de l'identité du monde, description de la piste, ses deux graphes compilés pour cette identité, nom, source de scène, refus) ; la charge de la façade reste opaque. **La place d'une piste qui naît** est réservée dans la table par le conducteur au lancement du lot, et écrite dans la naissance : S2 connaît l'identité qu'il passe à `track_born` et `open_track`. **S2**, après les commandes globales, fait naître chaque piste dans l'ordre du paquet (monde, réglages, copies, joueur 0, table des commandes, liaison des deux graphes) ; les refus du jugement remontent par le paquet rendu. **S6 lie ; le conducteur installe** les graphes de pas et de service au retour du lot, avant le lot suivant de la piste (aucun lot de la piste n'est en vol entre les deux) ; il ajoute les pistes nées à leur place, en pause. Coût d'un lot sans graphe ni naissance : deux tests d'`Option`. Exceptions de fichiers pour `frame-L3b` : `src/conductor/service.rs` (les deux champs, leur `Debug`, `NoServices`), `src/conductor/lot.rs` (`ServiceLoad::next_step_graph`, `born`), `src/conductor/cycle.rs` (la réservation au lancement, l'installation et l'ajout au retour), `src/track/table.rs` (réserver et rendre une place), rien d'autre | §3.7, §3.8, §4 |
| 64 | (point 10 ; précise l'amendement 11 points 52 (d) et 54 (d)) **chaque piste lit ses neuf réglages de l'horloge, au changement seulement** : le nœud 1, aux pas où l'étape 1c a appliqué une version qui a changé l'un des cinq ensembles de l'horloge (versions notées dans `TrackBoundary`), lit les neuf valeurs (`TrackClockSettings`) et les rend dans le lot ; au retour, le conducteur pose tout de suite celles dont la prise d'effet est `next_boundary` (`set_speed`, `set_variable_bounds`) et garde les autres en rechargement en attente (`ClockReload`), pris par le lot de service suivant de la piste : S6 réserve l'anneau neuf et le rend, le conducteur pose les limites et met l'anneau en place quand ses emplacements sont rentrés (chemin de `take_raised_ring`). Une piste qui naît les lit dans ses copies au nœud S2 ; sans copie, la valeur commune de `FrameSettings`. Rien par image quand rien ne change ; aucune allocation chez le conducteur. Exceptions de fichiers pour `frame-L3b` : `src/conductor/cycle.rs` (le retour d'un lot qui prend `TrackBoundary::clock`, la demande de service, la mise en place de l'anneau, `add_track` qui prend les réglages d'une piste), `src/conductor/config.rs` (`clock_settings` qui part d'un `TrackClockSettings`), `src/conductor/lot.rs` (`ServiceLoad::clock_reload`, `new_ring`) ; `src/clock/**` ne change pas | §3.3, §3.6, §3.8 (S6), §9 |
| 65 | (point 11) **le crochet du lot de service est un champ de l'état du service de la piste principale** (`MainServiceLoad::hook`, avec ses comptes `swaps` et `swaps_overran`, montrés par `frame.status` à `frame-L6`), jamais une ressource du monde : l'entrée d'un lot n'exige que `Send`. `set_service_hook(&mut self, hook: Option<ServiceHook>)` ne rend rien, comme le §4 : il le pose tout de suite si cet état est à la maison, sinon le garde et le pose au retour du lot (un test d'`Option` au retour) ; il ne peut plus échouer parce que la piste principale est en vol, et il suit la piste principale (l'état du service), pas un monde : changer de piste principale ne le laisse pas dans l'ancien monde. Sans crochet : un test d'`Option` par lot de service. `ServiceHooks` sort de `STEP_RESOURCES`. Lot : `frame-L3` (retouche), exception `src/conductor/lot.rs` (le champ) et `src/conductor/cycle.rs` (le crochet gardé posé au retour) | §3.17 point 5, §4 |
| 66 | (point 12) `frame.family.quota_weight`, `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille` sont déclarés par `frame-L3`, leur lecteur, dans `src/settings/service.rs` (amendement 11 point 38), avec les défauts, bornes, sources (« projet » pour `quota_weight`, « utilisateur, session » pour `frame.reload.*`), provenances (`to_measure:` `bench/pnj-…` pour `quota_weight`, `prep-recharge-code` et `prep-etat-recharge` pour `frame.reload.*`) et prises d'effet du §9 : `quota_weight` lu par le nœud 1 au changement de sa copie, `frame.reload.*` lus par le nœud du crochet au moment de l'échange ; aucun ne demande de recompiler ni de relancer. `CodeSwap::swap` rend `Result<SwapReport, FrameError>` (`SwapReport { snapshot_ns }`, la durée de la photo) : la boucle compare la pause entière à `max_pause_steps` et la photo à `snapshot_max_permille`, et dit la partie qui a dépassé. Le §14 de `frame-L6` perd `frame.reload.*` ; le sujet `frame.reload_overran` reste à `frame-L6`. Lot : `frame-L3` (retouche) Précision (2026-11-27) : la prise d'effet déclarée des deux réglages `frame.reload.*` est « à la frontière suivante » (la copie du monde principal change à la frontière, et l'échange suivant la lit : c'est le « prochain échange » du §9) ; leurs unités déclarées sont `ticks` (des pas) et un compte de millièmes du pas. | §3.17 point 5, §4, §9, §14 |
| 67 | (point 13 ; précise le §3.16 point 9) **« un pas sur n » se répartit par entité** : pour `OneIn(n)`, la porte de `StepQuota` reste ouverte à chaque pas (sauf quota nul) et `StepQuota::is_due(entité)` dit si l'entité est due à ce pas (`(index du handle + pas) mod n == 0`), une comparaison par ligne visitée, la même au rejeu ; le diviseur est préparé une fois par pas : aucune division par ligne ; le quota compte les entités servies. `Rate(r)` garde la porte fermée hors de sa cadence (plan nul). L'étalement par rang de système est retiré. Un rangement par groupe de phase (aucune ligne non due visitée) reste une voie pour P6d, à mesurer par `bench/pnj-…`. Lot : `frame-L3` (retouche) | §3.16 point 9, §4 (`StepQuota`) |
| 68 | (précise l'amendement 11 point 46 avec le point 64) **S6 appelle `World::apply_step_facts`** avec la durée du pas et `max_backlog_ticks` neufs quand le lot porte un rechargement de l'horloge (`ClockReload` : cadence ou retard toléré changé), avant de réserver l'anneau ; S2 l'appelle pour un monde qui naît, avec les valeurs de sa piste. Un refus (`Full`) laisse le monde, l'horloge et l'anneau tels qu'ils étaient : le rechargement reste en attente, compté et dit au journal, et repasse au lot de service suivant. Lot : `frame-L3b`, après la fusion de `levee-ecs-b` | §3.6, §3.8 (S2, S6) |
| 69 | (`ecs.md` amendement 24 point 39 (h), amendement 25 point 34 (c)) **le mode d'autorité qui attend se prend en deux lots de service** : S6 le lit par `World::authority_check_waiting()` (un champ, jamais `World::status`) et le note dans le lot ; au retour, le conducteur demande à la façade les graphes compilés pour ce mode ; au lancement du lot de service qui les porte, il retire le graphe de pas installé, puis S6 appelle `set_authority_check`, prépare et lie les graphes neufs, que le conducteur installe au retour. Entre les deux, la piste joue dans l'ancien mode ; aucun pas n'est joué sans graphe ; rien n'est fait dans un pas. Lot : `frame-L3b`, après `levee-ecs-b` ; la demande de graphes de la façade : `core-L6` | §3.8, §3.15 |
| 70 | (conformité courte de `frame-L3`, 2026-11-27) (a) **le nœud 9 et l'échange du nœud 10 sont à `frame-L4`**, qui tient la sortie rangée par bloc et les voies de l'emplacement (`src/publish/**`, amendement 8 point 5) ; `frame-L4` reçoit une exception sur `src/step/balance.rs` pour le seul appel d'échange ; le gabarit de `frame-L3` garde leur place. (b) **S5** : `frame-L3` appelle `World::trim` quand la demande porte le vidage (exception : `crates/t3dd_frame/Cargo.toml`, la seule dépendance à `t3dd_alloc`, que le §10 compte déjà parmi celles de la crate : `TrimScope` et `TrimReport` en viennent ; inscrite aussi dans `public-deps` si l'un des deux paraît dans l'API) ; `frame-L3b` ajoute les nœuds parallèles par magasin (`trim_nodes`) au graphe de service, compilé pour le monde (`StepTarget`) et lié par S6 ; les modules servis sont à `core-L6`, `release_capacity` des emplacements à `frame-vidage` (amendement 21 point 5). (c) **Sous-pas** : le graphe compile la borne haute de `n` ; le module donne avec sa famille la lecture de son réglage `n`, relu par le nœud 1 au changement de sa copie ; la porte est fermée pour un passage k ≥ n ; `StepQuota` gagne `passes()` et la durée du sous-pas. (d) `GraphSystems::check` est appelé à l'assemblage. (e) `FrameConductor::new` pose lui-même le crochet de fin du lot de pas (exception : `src/conductor/cycle.rs`, cette ligne) ; `place_step_hooks` sort de l'API publique. Le test de `frame-L2` `run_end_hook_called_on_worker_before_deposit` posait son propre crochet de pas sur un conducteur neuf : il attend maintenant le refus d'un second crochet de pas (« un crochet par sorte », celui du conducteur est déjà là), garde ce qu'il prouvait par le crochet du conducteur lui-même (la marque revient avec le lot, la piste demande son lot de service et se met en pause), et prouve le fil de l'appel (un worker, jamais le conducteur) par un crochet d'essai posé sur une autre sorte de lot, le mécanisme du port étant le même pour toutes (exception : `tests/l2_cases/hooks.rs`, ce test seulement). (f) (précisé le 2026-11-27 : dans le partage du quota d'une famille entre ses nœuds, chaque nœud reçoit au moins une unité, pour qu'aucun passage ne soit sauté ; le dépassement est borné par le nombre de nœuds de la famille) **Le budget d'une famille est tenu pour la famille entière**, pas par nœud : le nœud 1 partage le quota de la famille, à l'ouverture du pas, entre ses nœuds du pas (systèmes × passages), dans l'ordre de leurs rangs ; jamais par une prise atomique des nœuds parallèles, qui dépendrait de l'ordre d'arrivée des workers et ne rejouerait pas le même monde ; la moyenne se compte par unité de la famille entière ; `Families::declare` refuse un budget par défaut hors de sa plage. (g) Les tests disent ce qu'ils prouvent : le coût nul des crochets vides se prouve par un compte, une fois les crochets branchés ; le retour des tampons appliqués compte ses allocations sur mille versions (amendement 7) ; la version datée au premier pas non planifié se prouve aussi pour une piste en vol. Lots : (a) `frame-L4` ; (b) `frame-L3`, `frame-L3b`, `core-L6`, `frame-vidage` ; (c), (d), (e), (f), (g) `frame-L3` | §3.7, §3.8 (S5), §3.16 point 9, §4, §14 |
| 71 | (`ecs.md` amendement 27 points 2 et 9) **un système hors famille déclaré `passes` se compile en n passes** : le gabarit le compile comme un sous-pas (un nœud par passe, `SystemSetup::pass = k`, rangs passe par passe, arête de la passe k à k + 1), **sans** durée divisée, sans budget ni quota ; n est la valeur du réglage que la déclaration nomme, lue à la compilation du graphe ; le changer recompile le graphe. Les systèmes du socle de `t3dd_ecs` (dont `spatial.propagate`) entrent dans le graphe du pas par la liste que le monde donne. **Les coûts mesurés de la propagation** (`PropagationCosts`, avec le nombre de workers de frame et le réveil étalonné de l'ordonnanceur) sont remis à chaque monde à S2 pour un monde qui naît, puis au lot de service quand la mesure change. Si l'ordonnanceur n'expose pas en lecture son coût de réveil étalonné, le lot s'arrête et le dit (un point d'amendement de `ordonnanceur.md`). Test : `passes_system_runs_n_nodes_in_order`. Lot : `frame-L3b`, après `ecs-L7b` pour ce point | §3.7, §3.8 (S2), §3.16 point 9 |
| 72 | (`ecs.md` amendement 27 point 16) les lignes cisaillées publiées sont comptées par la publication, dans son état (`ecs.spatial.sheared_rows` ne vit pas dans `world.status`). Lot : `frame-L4` | §3.9, §9 |

**Amendement 13 (2026-11-27, validé par DEC-233)** : ce que le premier tour de relecture complète de `frame-L3`, en trois zones, a fait trancher (étude de l'architecte du 2026-11-27, relue par l'agent qui conduit ; un point de l'étude n'est pas repris : le départage de deux systèmes sans contrainte reste l'ordre de déclaration, point 77). Le plus lourd : **un nœud de famille tourne en une seule tâche** tant que sa part n'est pas une fenêtre de rangs (point 73), sans quoi le monde dépendait du nombre de cœurs. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 73 | (zone B, moyen 1) **un nœud de famille tourne en une seule tâche** : `StepQuota::build` appelle `NeedBuild::single_task`. Avant, chaque tâche d'un nœud coupé en blocs recevait la part entière du nœud : un système servait jusqu'à k fois sa part, k dépendant de la taille des blocs et du nombre de participants, donc de la machine, et le même quota relevé ne rendait plus le même monde. Le corps sert ses lignes dans l'ordre de sa première requête, qui ne dépend ni des blocs ni de la machine (`ecs.md` §3.9), à partir du curseur du module, et compte ce qu'il sert une seule fois ; le dépassement reste borné par le nombre de nœuds (70 (f)). Rien de plus par entité ; le nœud n'est plus coupé (les autres nœuds du pas restent parallèles). **Voie retenue pour rendre le parallélisme, avant le premier système de famille du moteur** : la part d'un nœud devient une fenêtre de rangs de sa première requête, que `t3dd_ecs` restreint avant de couper le nœud (`ecs.md` amendement 28 point 1), avec un curseur par membre tenu par `FamilySteps` et avancé par le nœud 1 seul ; le nœud redevient parallèle, et les lignes hors de la fenêtre ne sont plus visitées. Écartées : une part par tâche au prorata (les lignes servies dépendraient du découpage), un compteur partagé (l'ordre d'arrivée des workers déciderait), un test par entité sur un index haché (le plafond ne serait qu'approché). Le passage de « un pas sur n » des index aux rangs (retour sur le point 67 : des entités créées en motif régulier tombent aujourd'hui toutes sur le même pas) se tranche avec le banc des PNJ, à P6d. Lots : `frame-L3` (la seule tâche) ; `ecs-L12` et `frame-L11` (la fenêtre, lots neufs) | §3.16 point 9, §4 (`StepQuota`) |
| 74 | (zone B, moyen 2) **une famille de plusieurs passages tient dans une seule phase** : l'assemblage refuse une famille `SubSteps` dont les membres déclarent plusieurs phases, par le code neuf `frame.family_across_phases`, qui nomme la famille et deux de ses membres (des sous-pas s'enchaînent sans point d'application entre eux, `ecs.md` §3.9 ; sur deux phases il y en aurait deux). La place d'un nœud dans sa famille est `passage × membres + rang du membre`, calculée à la liaison (`FamilySteps::new`) et non par l'ordre où les rangs ont été poussés ; **le rang du membre se compte parmi les membres placés de la famille dans ce monde, à ce passage** (second tour de relecture, 2026-11-27 : compté dans son unité de tri, tous les membres d'une famille d'un seul passage prenaient la place 0 et le quota était dépassé à chaque pas ; un membre écarté d'un monde laissait une place vide et un passage ne jouait pas ; tests `single_pass_family_shares_its_quota_among_its_members`, `a_member_left_out_leaves_no_empty_place`) : quand le réglage n descend, les nœuds des passages < n reçoivent toute la part, ceux des passages ≥ n rien (avant, un passage était sauté et une part perdue). Une famille d'un seul passage reste permise sur plusieurs phases. Tests `family_across_phases_refused`, `lowered_passes_share_every_pass`. Lot : `frame-L3` | §3.16 point 9, §9 (codes) |
| 75 | (zone B, moyen 4) **le budget d'une famille se règle** : `frame` déclare l'ensemble `FrameFamilyBudgets`, un réglage à clé `frame.family.*.budget_permille` (`keys = "frame_families"`), dans `src/settings/service.rs`, avec les bornes, sources, portée et prise d'effet du §9 ; la clé de chaque famille et **son défaut** (celui que le module déclare avec la famille, DEC-171) sont donnés au gel par l'hôte (`reglages.md` amendement 20 point 1) ; le nœud 1 relit la copie seulement quand les réglages du monde ont changé (point 76), et range dans l'état de chaque famille le budget et sa valeur en nanosecondes ; sans copie, le défaut du module. Écartés : un défaut commun où 0 voudrait dire « celui du module » (`setting.get` montrerait une valeur qui ment), un réglage par module (le design veut un seul nom). `FAMILY_BUDGET_PERMILLE` devient une constante `Setting bound (frame.family.*.budget_permille):`, que lisent la déclaration et `Families::declare`. Le quota d'un pas reste relevé (`frame-L6`). **Précisé au départ de `reglages-defaut-par-cle` (2026-11-27)** : le budget par défaut d'une famille se donne par un `t3dd_settings::KeyDefault` (la valeur, le module, le texte de la constante), écrit par `key_default!` : `SystemFamily::default_budget_permille`, un simple nombre, perdrait le texte, et la jointure des constantes `Setting default (frame.family.<famille>.budget_permille):` ne pourrait pas se faire ; l'ensemble de clés `frame_families` ne sert que ce réglage (`reglages.md` amendement 20 point 2) ; à `frame-L3b`. Tests `family_budget_follows_its_setting`, `family_budget_default_comes_from_its_module`. Lots : `frame-L3` (la seule étiquette de la constante) ; `frame-L3b` (l'ensemble, sa lecture au nœud 1), après `reglages-defaut-par-cle` ; `core-L7b` avec `core-L6` (les clés et leurs défauts ; déplacé de `core-L7a` le 2026-11-27, qui n'attend ni `core-L6` ni `frame-L3b`) | §3.16 point 9, §9, §14 |
| 76 | (zone B, faibles) **ce que le nœud 1 paie pour les familles** : il relit les réglages des familles (`quota_weight`, les n des sous-pas, les budgets du point 75) seulement quand la version des réglages du monde a bougé depuis sa dernière lecture (une comparaison par pas, `ecs.md` amendement 28 point 3 ; d'ici là, les comparaisons par ensemble d'aujourd'hui, sous un seul emprunt), et une fois à la liaison ; il garde, par famille, le budget en nanosecondes, la durée d'un sous-pas et le partage, refaits seulement quand le pas nominal, le budget, n ou le quota changent (le pas nominal comparé une fois par pas pour toutes les familles) ; la cible de `OneIn` avance d'un pas par une comparaison et une soustraction, le reste n'étant calculé qu'au premier pas d'un lot qui ne suit pas le précédent (une ancre neuve, un retour en arrière) ; `Rate` garde l'instant de sa prochaine ouverture (une division par ouverture, plus par pas) ; la moyenne et le quota ne se recalculent que pour une famille qui a rendu un compte. Un seul emprunt de l'état des familles par pas ; le nœud 1 n'ouvre les familles que si le graphe tient au moins un système d'une famille. Une lecture ratée du réglage n et une valeur hors de la borne ont chacune leur message. Rien par entité ne change. Tests `due_target_follows_consecutive_steps`, `rate_family_opens_at_its_cadence`, `family_settings_read_again_only_when_copies_change` (`frame-L3b`). Lots : `frame-L3` ; `frame-L3b` pour l'emprunt par clé (point 80) et la comparaison unique de la version des réglages du monde **Précisé au second tour de relecture (2026-11-27)** : le partage est refait dès que le nombre de passages change, même si la famille a servi au pas d'avant et que son quota n'a pas bougé (sinon des unités se perdent quand n descend, et le budget est dépassé quand n remonte) ; la lecture à la liaison ne lit que les copies de réglages qui existent déjà (aucun avertissement pour une copie pas encore née), et le premier pas ne relit pas ce que la liaison a lu. Tests `changed_passes_redo_the_share` (un second pas après le changement, dans les deux sens) ; **`family_never_slows_the_step` reste le nom du test de l'exigence T-ANI-15** : il compare ce que le moteur sert à un compte fait à part, jamais au calcul du système d'essai. | §3.16 point 9, §6 |
| 77 | (zone A, moyens 2 et 3) **la règle d'ordre d'une phase** : une famille de plusieurs passages (et un système déclaré `passes`, point 71) est une seule unité du tri, avec l'union des contraintes de ses membres vers l'extérieur ; elle se place d'un bloc, passage par passage, ses membres rangés dans chaque passage par les contraintes qu'ils ont entre eux. Une arête vise le **dernier** nœud déjà placé du nom : « après S » suit le dernier passage de S, « avant S » précède son passage 0, et dans la famille B_k suit A_k (avant, une contrainte ne visait que le passage 0). Un cycle entre unités, dont un système qui devrait tenir entre deux membres d'un bloc de passages, est refusé par `frame.order_cycle`, qui nomme la famille et le système (avant, la contrainte était perdue sans erreur) ; les phases de tous les systèmes se vérifient avant les contraintes, pour qu'une phase inconnue soit dite par `frame.unknown_phase`. **Le départage ne change pas** : deux unités sans contrainte entre elles gardent l'ordre de déclaration (`ecs.md` §3.8, `ordonnanceur.md` §3.7), une unité prenant la place de son premier membre ; la liste remise au gabarit est dans cet ordre, les modules dans l'ordre du projet et les systèmes dans l'ordre de leur déclaration, et c'est l'hôte des modules qui le tient (`core-L6`). Le nom du système n'est pas retenu pour départager : un renommage changerait l'ordre du monde. Une contrainte vers un système absent du graphe ne lie rien (inchangé). Tests `after_a_substep_system_follows_its_last_pass`, `before_a_substep_system_precedes_its_first_pass`, `member_after_member_in_the_same_pass`, `system_splitting_a_family_is_refused`, `order_cycle_in_a_phase_is_refused`, `order_ties_follow_the_declaration_order`, `unknown_phase_named_before_order`. Lot : `frame-L3` | §3.7 (« Qui assemble le graphe »), §3.16 point 9 |
| 78 | (zone A, faible ; précise le point 61) **l'ensemble du nœud 10** contient les rangs des systèmes placés (ceux que `GraphSystems` a reçus), sauf les passages k ≥ 1, et, au lot `frame-L9`, les rangs des nœuds de côté qu'une variante déclare écrire (`GraphSystems::add_node_writes` : une variante ne peut pas encore le déclarer) ; ni le nœud 1, ni le nœud 10, ni les nœuds des points d'application : leurs écritures sont vues par le journal de structure, par les ressources écrites hors des nœuds, ou ne comptent pas (ressources « à chaque pas »). Le gabarit le fait à l'assemblage, sans lecture de plus. `StepGraph` ne garde la copie de l'ensemble que dans les builds de test (`#[cfg(test)]` : rien dans un jeu livré) : une tâche exclusive ne permet pas de relire l'ensemble dans le nœud 10 (constaté à l'écriture, 2026-11-27). Test `written_set_holds_only_system_ranks`. Lot : `frame-L3` | §3.7 (nœud 10), §3.16 |
| 79 | (zone A, faible) **la file datée d'une piste est réservée à sa naissance**, à la capacité de sa liste des retours (`frame.settings.mailbox_slots` × `RETURNS_PER_MAILBOX_SLOT`), et ne grandit jamais dans un pas : le nœud 1 ne tire de la boîte que ce que la file peut prendre, le reste attend le lot suivant (daté à son premier pas, relevé, imposé au rejeu). Avant, la première version reçue par une piste allouait sur un worker, dans un pas. Aucun réglage neuf : la file ne reçoit que ce que la boîte a reçu. Tests `first_version_of_a_track_allocates_nothing` (la version déposée dans la boîte, pas dans la file), `full_dated_queue_leaves_the_rest_in_the_mailbox`. **Précisé sur l'arrêt de l'auteur (2026-11-27)** : la file qui reçoit dans un pas est celle de la piste, tenue par la table des pistes : le conducteur l'échange avec celle du lot au lancement et la reprend au retour ; c'est donc elle que la naissance de la piste réserve (par une méthode de `SimTrack` à côté de `new`, que `add_track` appelle avec la capacité : `new` garde sa signature, que les tests d'un autre lot appellent) ; la file d'échange d'un lot ne reçoit rien dans un pas et reste sans réserve (si elle peut recevoir, elle est réservée de même). Lot : `frame-L3`, exceptions `src/track/dated.rs` (la capacité à la création, la place libre) et `src/track/table.rs` (la réserve de la file de la piste) **Noté au second tour de relecture** : une piste en pause dont la file est pleine de versions datées plus tard ferait relancer un lot sans pas à chaque cycle ; aucune version ne porte encore son propre pas : à trancher au lot `frame-L9`, qui les apporte. | §3.4, §3.7 (nœud 1), §6 |
| 80 | (zone A, faible) **le pas cherche ses ressources par clé** : le gabarit trouve à l'assemblage les clés de `SimClock` et de `FamilySteps` (`StepTarget::types`) et les garde dans le nœud 1 ; `QuotaNeed` garde la clé de `FamilySteps` trouvée à la construction du système ; le nœud 1, la porte et `fetch` passent par `resource_mut_at` et `resource_read_at` (`ecs.md` amendement 28 point 2) : plus aucune recherche par type dans une table de hachage à chaque pas ni à chaque tâche d'un nœud de famille. Lot : `frame-L3b`, après `ecs-L8a` qui les écrit | §3.7 (nœud 1), §4 |
| 81 | (zone A, notés) (a) **l'étape (a′) n'est jouée que par un lot qui ouvre le pas** : un lot sans pas (pause, ou réglages seuls) ne lit pas la source des actions ; les actions datées du pas k attendent le lot qui ouvre k ; les commandes des surfaces (b) et les éditions de scène (e) restent jouées par un lot sans pas (on édite en pause), à écrire ainsi par `frame-L3b`, qui pose (b). (b) **le crochet de fin des lots de pas abandonne le pas ouvert pour toute issue autre que `Done`** ; une issue `Ended` laissée dans un pas ouvert est un défaut d'une variante : dite au journal, la piste mise en pause comme après un échec (`frame.stage_failed`). Sur `Done`, rien de plus qu'aujourd'hui. (c) Le nœud 10 ferme le pas de la piste (`close_tick`) avant de le fermer dans le monde : un échec laisse le monde dans le pas, que le crochet abandonne. Aucun chemin réel aujourd'hui, mais `frame-L9` branchera sa source d'actions et ses nœuds de côté sans toucher ces fichiers. Tests `lot_without_step_feeds_no_action`, `ended_in_an_open_step_comes_back_out_of_it`. Lot : `frame-L3` (exception `src/conductor/cycle.rs` pour la seule ligne de la mise en pause, si elle se fait au retour du lot) | §3.7 (nœud 1, « Qui referme un pas interrompu ») |
| 82 | (zone A, faible) **`SettingsFanout` est écrit par `frame-L3b`**, avec son champ dans `MainServiceLoad` et son appel en fin de S2 (point 55) ; `frame-L3` ne le livre pas (`src/step/hooks.rs` et son export retirés) : un trait public que rien ne tient ni n'appelle est du code mort (DEC-131). Test `fanout_gets_the_dated_step` à `frame-L3b`. Lots : `frame-L3` (le retrait), `frame-L3b` (l'écriture) | §3.15, §4 |
| 83 | (zone C, moyen) **le premier pas non planifié de chaque piste se range par place** : `MainServiceLoad::first_unplanned` devient une table d'un `TickIndex` par place de la table des pistes (l'identifiant d'une piste est sa place), réservée comme les autres listes de l'état, remise à zéro par `prepare_main_load` ; S2 lit la case du tampon directement ; une piste née dans le lot lit 0, comme aujourd'hui. Avant, chaque tampon cherchait sa piste dans toute la liste : un coût en pistes × pistes pour un réglage global. Aucune allocation. Test `global_version_dated_for_each_track`. Lot : `frame-L3`, exceptions `src/conductor/lot.rs` (le type du champ et ses réserves) et `src/conductor/cycle.rs` (`prepare_main_load`) | §3.8 (S2), §6 |
| 84 | (zone C, faible) **seule une piste au graphe de service principal peut être la piste principale** : `ServiceTemplate::bound` rend `ServiceGraph { graph, main }`, que portent `TrackGraphs::service` et `ServiceLoad::next_service_graph` ; le conducteur garde le drapeau dans l'entrée de la piste ; `set_main_track` refuse une autre piste (`frame.main_service_missing`, code neuf, qui dit comment créer la piste) ; la piste principale par défaut est la première ajoutée dont le graphe est principal ; un graphe neuf non principal n'est pas installé sur la piste principale (l'ancien reste, `service_graphs_refused`, journal). Avant, les réglages et l'échange de code s'arrêtaient sans erreur. Écartés : recompiler le graphe à la volée (le conducteur ne compile rien), mettre S1, S2 et le crochet dans tous les graphes de service (trois nœuds exclusifs de plus à chaque lot de service des autres pistes). Rien par lot. Tests `main_track_needs_the_main_service_graph`, `main_track_change_keeps_settings_served`, `default_main_track_is_the_first_main_one`. Lot : `frame-L3`, exceptions `src/conductor/cycle.rs` (`TrackGraphs`, `add_track`, `set_main_track`, l'installation au retour), `src/conductor/lot.rs` (`next_service_graph`), `tests/l2_common/mod.rs` et `tests/l2_cases/reserves.rs` (la seule forme du graphe de service) | §3.8, §3.17 point 5, §4, §9 (code) |
| 85 | (zone C, faible ; précise le point 66) **`CodeSwap::swap` rend `Result<Option<SwapReport>, FrameError>`** : `Ok(None)` quand il n'y a rien à échanger (aucun compte, aucun plafond lu, l'horloge non lue) ; `swaps` compte les échanges faits, `swaps_failed` (neuf, dans `MainServiceLoad`, montré par `frame.status` à `frame-L6`) les échanges ratés, `swaps_overran` ceux qui ont passé un plafond ; les plafonds ne se lisent qu'après un échange tenté. Avant, `swaps` comptait les lots de service. Test `swap_counted_only_when_code_swapped`. Lot : `frame-L3`, exception `src/conductor/lot.rs` (le compte neuf) **Rappel du second tour de relecture** : « échange tenté » vaut pour un échange raté aussi (il est comparé à ses plafonds), et l'horloge n'est pas lue quand il n'y a rien à échanger. **Troisième tour de relecture (2026-11-27)** : la pause comparée aux plafonds est celle de l'échange seul, de juste avant `swap` à son retour, jamais celle du lot de service qui le précède (les réglages appliqués, les publications). `CodeSwap` gagne `has_pending(&self) -> bool`, un regard sans coût (une lecture) : faux, ni `swap` ni l'horloge ne sont appelés ; vrai, l'horloge est lue juste avant `swap`. Un échange raté n'a pas de durée de photo (l'erreur n'en porte pas) : il n'est comparé qu'au plafond de la pause ; à revoir avec le rechargeur (P7). Test : `swap_pause_leaves_out_the_work_of_the_lot_before_it`. **Quatrième tour (2026-11-27, propre)** : l'horloge se lit quand le regard (`has_pending`) dit vrai, juste avant l'échange ; si l'échange ne trouve alors plus rien (`Ok(None)`), cette seule lecture est payée et rien n'est compté ni comparé : « l'horloge n'est pas lue quand il n'y a rien à échanger » s'entend du regard. Le §4 porte la signature à deux fonctions. | §3.17 point 5, §4, §9 (`frame.status`) |
| 86 | (zone C, noté) **S1 lance les sauvegardes dues et S2 applique les écritures globales à `frame-L3b`**, avec la source des sauvegardes et les commandes globales de `MainServiceLoad` (point 55) ; d'ici là, aucun chemin réel (aucune piste du moteur ne reçoit d'écriture `user` hors des tests), et `frame-L3` le dit en commentaire sur S1, S2 et le module : sans ces appels, une sauvegarde due relancerait un lot de service principal à chaque cycle. Test de `frame-L3b` : `user_save_never_spins_the_service`. Lots : `frame-L3` (le commentaire), `frame-L3b` (les appels, le test) | §3.8 (S1, S2) |
| 87 | (les trois zones) **les aides d'essai de la crate sont écrites une fois** : le registre de réglages d'essai et l'écriture d'une version (`tests/l2_common/settings.rs`), le monde d'essai et ses faits (`tests/l2_common/mod.rs`), la machine à produire des versions de réglages d'essai (une seule : `TrialSettings`, dont les tests de L3 se servent ; second tour de relecture, 2026-11-27), la piste d'essai chez elle (`Rig::home_lot`), le compte des tours d'un graphe (`src/step/tests.rs`, lu par `src/service/tests.rs`) ; ce que les tests unitaires et les tests d'intégration lisent tous deux (les faits d'essai, l'hôte et les commandes d'essai) vit dans un seul fichier inclus par `#[path]`, là où le contrôle de conformité l'admet. Entre crates (les faits d'essai de l'hôte recopiés dans six crates, ceux du monde dans trois), c'est le lot `essais-communs`. Lot : `frame-L3`, exceptions `tests/l2_common/**`, `tests/l2_cases/lots.rs` (les seules copies retirées) | §14 |
| 88 | (conformité finale de `frame-L3`, 2026-11-27) (a) **un ensemble de systèmes nommé est un module** : une contrainte `after` ou `before` dont le nom n'a qu'un segment vise tous les systèmes de ce module **placés dans la même phase** que le système qui la déclare (« après `physics` » suit le dernier, « avant `physics` » précède le premier ; une famille de plusieurs passages reste une unité, point 77) ; les systèmes du module qui tournent dans une autre phase sont déjà rangés par l'ordre des phases et ne sont pas visés ; un module absent du projet, ou sans système dans cette phase, ne lie rien (comme un système absent, point 77 ; DEC-101) ; un système qui se range par rapport à son propre module est refusé par `frame.order_cycle`, comme tout cycle ; les arêtes se posent une fois, à l'assemblage du gabarit (rien par pas). Aucune déclaration neuve : le module de chaque système est déjà dans sa déclaration. Écarté : un ensemble déclaré à part par un attribut neuf (un nom de plus à tenir, sans besoin connu). Avant, la contrainte ne liait rien, sans erreur ni journal, alors que `#[system]` l'accepte et que le manuel la promet. Tests `after_a_module_follows_its_last_system`, `before_a_module_precedes_its_first_system`, `order_to_a_module_absent_or_of_another_phase_binds_nothing`, `system_ordered_against_its_own_module_is_refused`. Le manuel (`docs/manual/systems.md`) dit cette règle, les phases du pas (`simulate` par défaut, `react`, `publish`, `send`), les refus (`frame.unknown_phase`, `frame.order_cycle`) et le départage par l'ordre de déclaration. (b) **mineurs** : le code `frame.returns_full` (le nœud 1 : la liste des retours est pleine alors qu'une version est due) entre au §9, qui se lit aussi avec les codes de l'amendement 12 point 62 ; `set_settings_service` garde son `bool` dans ce lot (faux : l'état du service principal est dans un lot, rien n'est posé) et prend à `frame-L3b`, avec le point 55, la forme du crochet (gardé, posé au retour, sans valeur rendue) ; un système qui prend `StepQuota` sans être membre d'une famille reçoit une erreur qui dit que ce paramètre veut une famille, jamais « type inconnu » ; le vidage du monde écrit au journal un texte sans nom de sujet ; le fichier du nœud 10 s'appelle `src/step/close.rs`. Le §4 porte les signatures en vigueur d'`assemble` (point 60) et de `SystemFamily` (point 70 (c)). **(c) Cinquième tour de relecture (2026-11-27)** : une contrainte vers un module qui n'a **aucun** système dans la phase et dont tous les systèmes présents tournent dans une phase que la contrainte contredit (« après `net` » depuis `simulate`, quand tout `net` tourne en `send`) est refusée par `frame.order_cycle`, comme la même contrainte écrite avec un nom de système : l'auteur n'obtient jamais sans un mot l'inverse de ce qu'il a écrit ; un module absent, ou dont les systèmes des autres phases s'accordent avec l'ordre des phases, ne lie rien (inchangé). L'assemblage tient le dernier nœud placé de chaque système et ne parcourt que les systèmes de la phase : une contrainte vers un module coûte les membres visés, jamais une recherche dans tous les nœuds placés par membre. Le refus d'un système qui prend `StepQuota` hors d'une famille garde sa raison jusqu'au message de l'erreur du pas (l'auteur du jeu la lit à l'assemblage, pas seulement un code). Tests `order_to_a_module_of_a_contradicted_phase_is_refused`, `after_a_module_with_a_substep_family_follows_its_last_pass`, `quota_outside_a_family_says_why_at_assembly`. **Sixième tour (2026-11-27), précisions de (c)** : le contrôle d'une contrainte vers un module se fait sur les systèmes **déclarés** du module, jamais sur ceux qu'un monde garde : le même projet est accepté ou refusé pareil sur le client et sur le serveur. Un nom de module ne vise que les systèmes de la phase (règle (a)) : un module sans système dans la phase dont un système s'accorde avec l'ordre des phases et un autre non ne lie rien et n'est pas refusé (seul le cas où **tous** contredisent l'est, comme une faute certaine) ; le manuel le dit en ces termes. Quand le module contredit sur plusieurs phases, le message nomme la plus proche et le dit (« the nearest »). Une contrainte vers un **système** d'une phase contredite rend un message du même modèle (le système, la cible, les deux phases). **Tout refus de la construction d'un système à l'assemblage garde sa raison entière** dans le message de l'erreur du pas (le texte de l'erreur de l'ECS, bâti hors du pas, pour chaque variante : pas le seul quota ; le texte du quota vit une fois). **L'assemblage est proportionnel à ce qu'il lit**, « avant » comme « après » : une liste inverse bâtie une fois (les places dont un « avant » vise ce système), une lecture par arête ; la règle « ce que vise une contrainte » vit une fois, dans l'index ; le tri du graphe prend ses unités prêtes dans une file triée par place (le même ordre qu'aujourd'hui, au bit près), jamais un parcours de toutes les unités par unité placée. Tests `order_to_a_module_contradicted_on_two_phases_names_the_nearest`, `before_a_module_with_a_substep_family_precedes_its_first_pass`, `a_refused_system_says_why_at_assembly`. Lot : `frame-L3` | §3.16, §4, §9, §14 |
| 89 | (arrêts de l'auteur de `frame-L3b` à la fin de son premier temps, 2026-11-28 ; **précise** les points 71, 76 et 88 (b) et l'amendement 12 point 57) **(a) La cible de la compilation du graphe du pas porte ses réglages** : le point 71 disait « n est lu à la compilation du graphe » sans dire d'où ; `StepTarget::with_settings(StepSettings)` donne l'index des réglages et la lecture d'une valeur par sa clé ; sans eux, un système déclaré `passes` est refusé (`ecs.passes_refused`, avec sa raison). Forme retenue sous réserve de la conformité courte du lot (aucun générique dans cette API publique). **(b) Une version se compare « depuis la dernière comparaison », jamais par égalité** : dans un monde, la version ne bouge pas hors d'un pas ; une copie posée à la maison et une version appliquée à l'étape 1c du pas suivant portent la même version, et une comparaison par égalité manquait la seconde ; la frontière et la lecture des familles (point 76, `FamilyReads`) comparent ainsi. **(c) `open_boundary` sur une piste dont le lot est dehors** rend son propre code, `frame.track_lot_out` (une erreur qui se réessaie, à la maison), au lieu de `frame.unknown_track` : un code dit ce qui s'est passé. **(d) La liaison du graphe du pas pose les voies de changements différés du monde** : sans elles, tout système qui note un changement ou envoie une commande échouait à son premier pas (défaut de `frame-L3`, corrigé par `frame-L3b`). (e) `set_settings_service` en forme de crochet (point 88 (b)) : un champ du conducteur et une ligne de `home_main_load`. (f) L'échéance du nœud 2 se lit de `BoundaryReport::reads_deadline` (`commandes.md` amendement 37 point 16 (a), lot `commandes-reveil`) ; le coût de réveil se lit de `Scheduler::wake_cost` (`ordonnanceur.md` amendement 27 point 5). Tests : `a_change_at_the_same_version_is_seen`, `open_boundary_says_a_lot_is_out`. Lot : `frame-L3b` | §3.7, §3.8, §9 |
| 90 | (conformité courte du premier temps de `frame-L3b`, 2026-11-28 : « conforme après retouches », trois majeurs, six mineurs ; **précise** les points 55, 59, 71 et 81) **(a) Les actions de jeu datées attendent le lot qui ouvre leur pas** (point 81 (a)) : le nœud 1 dit à la frontière si le lot ouvre le pas (`commandes.md` amendement 37 point 18, lot `commandes-reveil`) ; d'ici là, le commentaire du nœud 1 dit ce que le code fait. Test : `a_dated_action_waits_for_the_lot_that_opens_its_step`, écrit à la reprise de `develop` d'après `commandes-reveil`. **(b) Une piste en pause qui a des appels de surface en attente reçoit un lot sans pas** : le conducteur ne le lançait que pour une boîte de réglages non vide, et un appel seul attendait la fin de la pause. Il lit, sans verrou, s'il reste quelque chose dans la file d'arrivée de la piste (ou sa marque de réveil) : **une lecture atomique par cycle d'une piste en pause, rien pour une piste qui joue, rien pour une piste endormie** (c'est le dépôt qui réveille). Exception : `src/conductor/cycle.rs`, pour cette seule condition. `lot_without_step_plays_the_surfaces` fait l'appel seul, sans réglage. **(c) Les commandes envoyées par les systèmes au pas d'avant sont jouées aussi par un lot sans pas** : elles sont dues à la frontière de ce pas. **(d) Une seule source pour le registre et le lecteur d'une frontière** : `StepTemplate::with_commands(Arc<Registry>, BoundarySettingsReader)` (nommée ici pour le §4) les tient ; `open_boundary` les prend du gabarit de la piste et ne les reçoit plus à part ; une piste dont le gabarit ne joue pas de commandes est refusée par son nom (`frame.track_without_commands`), jamais ouverte pour des appels qui resteraient sans réponse. **(e) Une piste en pause relit ses réglages une fois par changement, pas à chaque lot** : le repère de la comparaison avance aussi dans un lot sans pas (point 89 (b)) ; si cela demande à l'ECS un compteur qui bouge hors d'un pas, le lot s'arrête et le dit. La table « ce que paie chaque chemin » du lot le dit. **(f) Le test de l'ordre met le parallélisme à l'épreuve** : au moins deux systèmes sans contrainte entre eux qui envoient chacun, et un système à plusieurs blocs, de sorte qu'à 4 workers les envois partent de participants différents ; la comparaison 1 contre 4 reste. (g) Le commentaire qui dit l'ordre « total » dit vrai (il le sera avec `commandes.md` amendement 37 point 16 (b)) ; `NO_DEADLINE` disparaît avec `BoundaryReport::reads_deadline` et, d'ici là, dit ce qu'il est (une valeur d'attente, pas une structure). (h) Le refus d'un système `passes` sans réglages est vérifié avec sa raison ; une seule aide de test construit le registre, sa valeur nommée une fois. (i) Le réglage que nomme `passes` : `ecs.md` amendement 31 point 15. Tests : `a_paused_track_with_a_call_gets_its_lot`, `open_boundary_refuses_a_track_without_commands`, `a_paused_track_rereads_its_settings_once`. Lot : `frame-L3b` | §3.7, §3.8, §4, §9 |
| 91 | (demandé par `gpu.md` amendement 2, §13.6 et DEC-246 (g), et par `presentation.md`, 2026-11-28 ; **précise** le §3.10 (« ce qui réveille » : « en P2, une demande d'image du système »), le §3.17 point 8 (« ou qu'on le demande ») et le §4) **La demande d'image du système a une seule route, celle de la boucle.** `ImageRequests` : un mot de résumé et un drapeau par emplacement d'étage de sortie, réservés par `add_output_stage` ; il tient le `WakeHandle` du conducteur. `ImageRequestHandle` (clonable, `Send + Sync`, infrastructure hors frame) : `request(&self, stage: OutputId)` pour un étage (une fenêtre exposée, redimensionnée, changée d'échelle ou d'écran, une surface recréée) ; `request_all(&self)` pour tous (la carte graphique, au plus une fois par point de service qui a rendu une ressource prête). `FrameConductor::image_requests(&self) -> ImageRequestHandle` le donne aux modules à leur installation, hors frame. `OutputStage` gagne `fn system_image_requested(&mut self) {}` (défaut : rien), appelée par le conducteur **au plus une fois par étage et par cycle**, avant `image_due`. **Règles** : le conducteur lit le mot de résumé une fois par cycle (une lecture atomique : c'est tout ce que coûte la route quand personne ne demande), le baisse, puis appelle `system_image_requested` sur chaque étage dont le drapeau est levé ; une image demandée ainsi porte `redraw` vrai même sans pas neuf, et se dessine depuis le dernier état publié : **elle ne réveille pas la simulation d'une piste endormie** ; **au plus une image par étage entre deux images**, quels que soient le nombre de demandes et leurs sources (la règle « au plus une par point de service » de `gpu.md` et « au plus une par sortie » de `presentation.md` tiennent ensemble) ; une demande faite au repos réveille le conducteur par son `WakeHandle`, une fois tant que le mot de résumé est levé ; aucune allocation, aucun verrou ; un étage `frame.output.redraw = on_demand` dessine pour une nouveauté ou pour une telle demande, et pour rien d'autre. Tests : `a_system_image_request_draws_one_image_without_a_new_step`, `image_requests_from_several_sources_give_one_image_per_stage`, `request_all_reaches_every_stage_once`, `an_image_request_at_rest_wakes_the_conductor_once`, `an_image_request_does_not_wake_a_sleeping_track`, `no_image_request_costs_one_atomic_read_per_cycle`. Lot : `frame-demande-image` (P2, `docs/plan/P2-lots.md` : après la porte de P1 et la fusion de `frame-L3b`, `frame-L4` et `frame-L5`, qui tiennent les mêmes fichiers ; **avant `gpu-L3`** et `presentation-L2`) | §3.10, §3.16, §3.17, §4 |
| 92 | (conformité courte de `frame-L5`, 2026-11-28 : « conforme après retouches », quatre majeurs, seize mineurs ; **précise** le §3.10, l'amendement 1, l'amendement 7 point 11 et l'amendement 11 point 48) **Le sommeil d'une piste, ce que l'écriture de `frame-L5` a fait trancher.** **(a) La limite du lot, sûre** : tant que l'échéance d'un système ne se lit pas au nœud de bilan, un système qui demande un rappel garde sa piste éveillée ; aucun rappel n'est manqué, aucune piste ne dort à tort ; le lot fusionne ainsi. **(b) Le pas d'un monde est celui de sa piste**, `WakeAt` compte en pas de piste, `after_duration` part de l'instant que `SimClock` donne au pas en cours, l'ancre et la conversion vivent dans `t3dd_base` : `ecs.md` amendement 31 point 16 (lot `ecs-pas-de-piste`) ; la conversion écrite dans `src/idle/` par `frame-L5` en sort. **(c) Le nœud de bilan lit `World::next_deadline`** au dernier pas du lot : une échéance au pas suivant ou avant garde éveillé, sinon la piste dort jusqu'au plus petit de l'échéance et de la prochaine entrée datée ; les systèmes à échéance ne comptent plus parmi ceux qui gardent éveillé. Lot : `frame-L5b`. **(d) `frame.idle.verify` ne signale que les pas que le sommeil aurait sautés** : le drapeau « aurait dormi » se pose après avoir regardé l'entrée datée, la boîte et l'échéance, et tombe au pas que le sommeil aurait joué (`frame-L5`) ; il nomme les systèmes qui ont écrit, par `World::writers_in` et la table rang, nom gardée à l'assemblage, ou dit « structure », « événement », « ressource d'un nœud exclusif » (`frame-L5b`). **(e) Une commande garde éveillé** : au nœud de bilan, la piste ne s'endort pas si la frontière de ce pas a appliqué une commande, si un système a envoyé une commande dans ce pas (`World::sent_commands_pending()`, une lecture, écrite dans `crates/t3dd_ecs/src/deferred/sent.rs`), ou si des appels restent dans la table de sa piste. **(f) Une commande réveille** : une piste endormie qui a des appels dans sa table, ou dont la marque de réveil de la frontière est posée, est réveillée comme une piste dont la boîte n'est pas vide, au dernier pas dû, sans rafale ; le changement de présence d'un module passe par une commande et réveille donc la piste (`core-L6` le prouve par un test). (e) et (f) sont écrits par **le second de `frame-L3b` et `frame-L5` à fusionner**, à sa reprise de `develop` : c'est quand les deux sont fusionnés qu'une commande peut trouver une piste endormie. **(g) Le saut vaut dans tous les modes** : une piste endormie jusqu'au pas d joue le pas d à l'instant où il aurait été joué si elle n'avait pas dormi ; aucune nouvelle ancre, une entrée datée ne passe jamais plus tard pour avoir dormi. Là où l'instant d'un pas n'est connu qu'à son arrivée (source externe, pas variable), la piste ne dort que jusqu'au prochain signal de sa source, et le lot dit ce qu'il fait mode par mode. **(h) Le repos** : le conducteur arme et désarme lui-même le réveil du journal (`t3dd_frame::idle`), et le dit à la façade par `ServiceSource::rest_changed(resting: bool)`, au corps vide par défaut, appelée en entrant au repos et en en sortant (la façade y pose son drapeau « au repos » ; lot `core-L7b`). Il arme quand il va attendre sans lot en vol et sans piste éveillée, **même si un étage de sortie reste dû** (deux écritures atomiques par image dans cet état, rien en jeu) ; le compte des pistes éveillées est tenu aux changements d'état, jamais par un parcours à chaque attente ; le désarmement précède le premier lancement d'un cycle. **(i) La tâche de vidage réarme à sa fin** (précise l'amendement 1, « désarme et ne s'endort pas ») : si l'armement trouve un anneau en attente, le conducteur désarme, poste la tâche de vidage et s'endort quand même ; la tâche, à sa fin, réarme par les mêmes étapes et se reposte si un anneau attend encore, **tant que la boucle est au repos** (un drapeau tenu par le conducteur) ; un vidage déjà en cours n'empêche pas d'armer ; une tâche refusée par la file est reprise au cycle suivant, et comptée ; au plus un réveil de trop par passage du repos au jeu. **(j)** Le nœud de bilan paie, à chaque pas, une lecture atomique et une comparaison pour ses réglages (« depuis la dernière comparaison », point 89 (b)), teste d'abord l'interrupteur du sommeil, et lit un drapeau de présence par module, dédoublonné à l'assemblage ; une lecture de réglages refusée est dite, jamais avalée. **(k)** Pour `frame.status` (`frame-L6`) : le nom de chaque système qui garde la piste éveillée est gardé à l'assemblage, et les pas sautés sont comptés. Tests, `frame-L5` : `verify_says_a_skipped_step_that_wrote`, `sleep_off_keeps_awake`, `rest_drain_rearms_and_stops_at_play`, `a_record_wakes_the_loop_at_rest`, et les tests du §12 qui ne gardent pas ce que leur nom dit renommés pour ce qu'ils gardent ; `frame-L5b` : `skipped_ticks_change_nothing`, `wake_at_wakes_on_tick`, `wake_after_duration_is_cadence_independent` (avec un rejeu), `equal_wake_at_order_is_fixed` (deux ordres de pose, sans contrainte entre les deux systèmes), avec de vrais systèmes et une piste qui dort entre les deux ; le second de `frame-L3b` et `frame-L5` : `sent_command_keeps_awake`, `a_call_left_in_the_table_keeps_awake`, `asleep_track_wakes_for_a_call` | §3.10, §4, §12 |
| 93 | (arrêts de l'auteur de `frame-L3b` à la fin de sa session, second temps rendu en partie, 2026-11-28 ; **précise** les points 71, 75, 86 et 90) **(a) Les systèmes du socle** viennent de `foundation_systems` (`ecs.md` amendement 31 point 17), que ce lot écrit. **(b) Une piste en pause qui a des appels** (point 90 (b)) : le conducteur lit `Registry::calls_waiting` (`commandes.md` amendement 37 point 20 (a)), écrite par ce lot après la fusion de `commandes-reveil`. **(c) Le budget de S2** : `frame.service.budget_fraction` (§9) est déclaré par ce lot, dans `src/settings/service.rs` ; S2 donne au passage global la durée de son budget (`commandes.md` amendement 37 point 20 (b)), jamais une échéance sur une horloge qu'il ne lit pas ; d'ici la reprise de `develop`, S2 passe « sans limite » et le dit. **(d) Le défaut d'une famille est un `KeyDefault`**, comme le point 75 l'écrit : `SystemFamily` le porte, écrit par `key_default!` ; les deux fichiers d'essai qui construisent une famille (`tests/l3_cases/order.rs`, `family.rs`) suivent, pour cette seule ligne. **(e) Les notes d'une série** se lisent par `SettingsService::notes` (`reglages.md` amendement 20 point 9) et S2 les écrit au journal ; **les faits** qu'il pousse au service des réglages lui viennent de `ServiceSource` (amendement 7 : « les faits remis par `ServiceSource` », que `core-L7b` remplit) : la méthode existe au corps vide par défaut. **(f) Le point 90 (e) est retiré** : dans un monde, la version ne bouge pas hors d'un pas, et avancer le repère dans un lot sans pas ferait perdre un changement suivant à la même version. Une piste en pause relit donc ses réglages à chaque lot sans pas qui suit un changement : deux emprunts et un appel du lecteur, pour des lots qui ne partent que pour un appel ou un réglage ; rien en jeu. Aucun compteur de plus dans l'ECS ; le test `a_paused_track_rereads_its_settings_once` n'est pas écrit, et la table « ce que paie chaque chemin » du lot le dit. **(g)** Acceptés : l'aide de test partagée de `tests/l3_cases/commands.rs` et `trial.rs`, l'appel de `set_settings_service` de `tests/l3_cases/service.rs`, le paramètre de plus de `home_main_load`. Lot : `frame-L3b` | §3.7, §3.8, §9 |
| 94 | (retouches de la conformité courte de `frame-L5`, 2026-11-28 ; **précise** le point 92 (g)) **(a) Une piste ne dort que dans un mode d'horloge où le saut des pas dormis est écrit.** Il l'est pour `realtime` et `as_fast_as_possible` (une piste réveillée saute les pas dormis : son numéro de pas est celui d'une piste qui n'a pas dormi). Dans `lockstep`, `external` et le pas variable, une piste réveillée reprendrait une nouvelle ancre, et le résultat différerait avec et sans sommeil : **d'ici `frame-L5b`, une piste ne dort pas dans ces trois modes** (elle reste éveillée, et `frame.status` dit pourquoi). Test : `no_sleep_in_a_mode_without_the_jump` (`frame-L5`). Le saut dans ces trois modes est à `frame-L5b` : les sous-pas sautés à chaque tour d'image en `lockstep` (les lignes du tour d'image de `src/conductor/cycle.rs`), `TrackClock::last_due` lu par le sommeil en `external` (rendu public dans le fichier de l'horloge de la piste), et, en pas variable, un sommeil borné à la prochaine image du maître ; ce lot retire alors la règle ci-dessus, mode par mode. **(b)** L'aide de test qui cherche un texte dans le journal est écrite une fois, dans `tests/l2_common/` (exception de `frame-L5` : cette aide, et son appel dans `tests/l2_cases/lots.rs`). **(c)** `ServiceSource::rest_changed` reste à `core-L7b` (point 92 (h)). Lots : `frame-L5`, `frame-L5b` | §3.10 |
| 95 | (arrêts de l'auteur de `frame-L4` à la fin de son premier temps, 2026-11-28 ; **précise** le §3.9, l'amendement 12 points 70 et 72) **(a) La fiche d'une ligne** tire sa rotation et son échelle de `Mat3::to_scale_rotation` (`core.md` amendement 27), avec la tolérance `ecs.spatial.shear_tolerance` lue une fois par lot de publication (jamais par ligne) ; le bit « cisaillé » et le compte du point 72 viennent de son champ `sheared` ; l'interpolation mélange les positions par `WorldPosition::lerp`. Ce lot écrit ces fonctions dans `t3dd_math`. **(b) Le nœud 9 et la sortie partagée du nœud 10 se branchent** par deux lignes de `src/step/template.rs` (le nœud posé dans la phase de publication, avant les nœuds de la variante ; la sortie passée au nœud de fin) et le champ de `src/step/close.rs`, écrits par ce lot ; `frame-L5` et `frame-L3b` écrivent aussi dans ces fichiers : le lot qui fusionne après les autres reprend `develop` et garde les lignes de chacun. **(c) L'ancre réelle des pas** est posée dans l'emplacement par le conducteur au lancement d'un lot de pas : une ligne de `src/conductor/cycle.rs`, écrite par ce lot. **(d) Le nœud racine du graphe de l'image** de l'étage d'essai de P1 est à `frame-L7` (`examples/p1-simulation/src/output_stage.rs`) : il appelle `CpuInterpolation::apply`, `OutputCadence::take_slot`, `choose`, `instant` et `sample` ; `frame-L4` les prouve dans ses tests, avec un étage d'essai de ses tests. **(e) La mesure de `memory.copy_saturation_threads`** : trois réglages entrent au §9, portée moteur, sources projet et utilisateur, pris à la mesure suivante, défauts `to_measure: frame-pipeline` : `frame.publish.probe.bytes` (octets copiés par tour, tous fils confondus ; 64 Mio, le cas à 10⁶ fiches du §12 ; de 1 Mio à 1 Gio), `frame.publish.probe.rounds` (tours par nombre de fils, le meilleur débit gardé ; 5 ; de 1 à 100), `frame.publish.probe.min_gain_permille` (le gain de débit sous lequel un fil de plus « ne monte plus » ; 50 ; de 0 à 1 000). `frame-L4` écrit dans `src/publish/` ces réglages et **la règle** : le plus petit nombre de fils au-delà duquel le gain passe sous le seuil, une fonction pure des débits mesurés, testée sur des débits donnés (`copy_saturation_is_the_first_count_without_gain`). **Le lancement** (quand, sur quels fils, jamais dans une frame, tampons rendus à la fin), le rangement par machine dans `os.user_cache_dir` et la publication du fait sont au lot `demarrage-etalonnage`, qui regroupe les mesures de la machine faites au démarrage ; ce que `publish_threads_default_read_at_start` dit de la tâche de fond passe à ce lot, sa part sur faits fournis reste à `frame-L4`. **(f) `LatePresentation`** s'écrit avec `InputSinceBoundary`, par le lot de P2 qui crée ce type (`docs/plan/P2-lots.md`, `frame-presentation-tardive`) : un trait public dont un argument n'existe pas ne s'écrit pas ; il sort de `frame-L4`. **(g)** Un lot ne déclare que les réglages que son code lit (`reglages.md` amendement 19 point 13) : `frame.interpolation.render_path` est déclaré par le lot de l'étage de rendu qui le lit (P3) ; `frame.interpolation.blend_*` et `frame.late.*` par `frame-L6`. **(h)** Acceptés : `t3dd_math` dans le manifeste de la crate (une ligne de `Cargo.lock`, aucune dépendance neuve) ; `src/settings/publish.rs` et sa ligne de `src/settings/mod.rs` ; les champs de la publication dans `src/ring/mod.rs` (amendement 8 point 5). Lots : `frame-L4`, `frame-L7`, `demarrage-etalonnage` | §3.9, §9, §12 |
| 96 | (premier tour de la relecture complète de `frame-L5`, 2026-11-28 : deux défauts moyens, six faibles ; **corrige** la table du §3.3 et **précise** les points 92 (g), (h), (i) et 94) **(a) Sortir d'un sommeil sans échéance ne change pas le temps du jeu en `realtime`.** La table du §3.3 disait « nouvelle ancre » pour cette sortie : le numéro de pas et le temps simulé restaient ceux de l'endormissement, si bien que le jeu vieillissait moins avec le sommeil que sans (un résultat différent selon `frame.idle.sleep`, une entrée datée appliquée plus tard). En `realtime`, **l'ancre est gardée** : la piste reprend au dernier pas dû à l'instant du réveil ; les pas dormis sont sautés et comptés, jamais joués (aucune rafale, CL-7) ; le saut se calcule par l'horloge de la piste, il ne se parcourt pas. En `as_fast_as_possible`, où aucun pas n'est dû à une heure, la piste reprend au pas suivant : le sommeil y arrête l'horloge du jeu, et le manuel le dit. Les autres lignes de la table (démarrage, reprise après une pause, changement d'échelle, de cadence ou de mode) ne changent pas. Test : `a_sleep_without_deadline_keeps_game_time`. **(b) Un changement de mode, de cadence ou d'échelle réveille d'abord la piste** (dont une source externe perdue puis retrouvée) : il ne s'applique jamais à une piste endormie. **(c)** La règle du point 94 (a) (« ne dort pas en `lockstep`, `external` ni en pas variable ») se pose là où le conducteur applique la demande de sommeil. **(d) Une tâche de vidage du journal dont la relance est refusée réveille la boucle** (point 92 (i)) : la boucle repasse par son armement et reprend au cycle suivant ; sur un moteur au repos, aucune ligne du journal ne reste non écrite sans limite. Test : `a_refused_rest_drain_wakes_the_loop`. **(e)** Un conducteur arrêté ou fermé pendant le repos quitte le repos : le drapeau et l'armement retombent. **(f)** `frame.idle.verify` fait tomber sa fenêtre quand la boîte de la piste reçoit une entrée, quelle qu'elle soit, et à une reprise après une pause. **(g)** Au repos, une image ne paie que les deux écritures atomiques du point 92 (h). Lot : `frame-L5` | §3.3, §3.10 |
| 97 | (conformité courte du premier temps de `frame-L4`, 2026-11-28 : « conforme après retouches », cinq majeurs, neuf mineurs ; **précise** le §3.9) **(a) Les canaux des modules ont le même index par pas que les fiches** : quand un emplacement porte plusieurs pas, les valeurs d'un canal se lisent pas par pas, sans se mêler. **(b) Un seul index des segments par emplacement** : celui de l'emplacement (ses fins de segments, son pas de fermeture) ; la publication n'en tient pas un second ; l'horloge de chaque pas se range sous ce même index. **(c) La fiche porte deux bits de plus, et l'emplacement une famille de voies de plus** : les bits « dans l'ensemble `LatePresented` » et « dans l'ensemble `CpuInterpolated` », et la famille de voies des deux ensembles d'affichage, que lit le processeur. **(d) Un étage qui saute un emplacement en applique quand même les réglages** : en prenant un emplacement, l'étage applique d'abord, dans l'ordre des pas, les copies de réglages des emplacements qu'il saute ; cela ne coûte que quand une copie existe (une version a changé). Test : `a_skipped_slot_still_gives_its_settings`. **(e) Une copie de réglages qui échoue se retente** : la marque « vue » n'avance qu'après la copie ; une erreur d'écriture est comptée et dite, jamais jetée. **(f)** Un réglage de portée piste (`snap_distance_m`) se lit dans la copie de la piste, pas dans celle de l'étage. **(g)** Les règles de la mesure du retard d'affichage se rechargent à un rechargement (§9), jamais par une réallocation à l'appel. **(h)** Le carré de la distance entre deux positions du monde vient de `t3dd_math` (`core.md` amendement 27 point 3). Lot : `frame-L4` | §3.9, §9 |
| 98 | (conformité courte de la seconde moitié de `frame-L3b`, 2026-11-28 : « conforme après retouches », trois majeurs, douze mineurs ; les six arrêts de son auteur) **(a) changer de mode d'autorité ne perd jamais une piste** (précise le point 69) : au lancement du lot de service qui porte les graphes du mode attendu, le conducteur **vide** l'emplacement du graphe de pas sans le rendre (`Scheduler::clear_graph`, `ordonnanceur.md` amendement 27 point 7) et lâche l'ancien graphe ; au retour, il installe le graphe lié dans le même emplacement ; un refus d'installation garde le graphe lié (`InstallRefused` le rend), met la piste en pause, le dit au journal, le rend à la façade par le paquet, et l'installation est réessayée au lot de service suivant ; hors de ce point aussi, un refus d'installation d'un graphe de pas a son compte à lui (`ConductorStatus::step_graphs_refused`), jamais celui du graphe de service, et il est rendu à la façade ; test `authority_switch_never_loses_the_track`. **(b) les neuf réglages de l'horloge prennent effet comme le §9 le dit** (précise le point 64 et l'amendement 11 point 51 (e)) : `frame-L3b` leur remet leur prise d'effet dans `src/settings/conductor.rs`. Les trois `next_boundary` (`frame.time_scale`, `frame.sim.variable.min_step_fraction`, `frame.sim.variable.max_step_ticks`) entrent dans la version et sont pris au retour du lot qui les lit. Pour les six `reload` (cible `frame_slots` : `frame.sim.catchup_span_ms`, `frame.sim.max_ticks_per_job`, `frame.sim.max_backlog_ticks`, `frame.pipeline.max_pending_ticks`, `frame.sim.backlog_lots` ; cible `track_clock` : `frame.lockstep.substeps`), S2 du lot principal lit les valeurs en attente piste par piste (`SettingsService::pending_reloads`, `reglages.md` amendement 20 point 10) ; le conducteur les garde pour le lot de service suivant de la piste ; quand l'anneau est en place (pour `track_clock`, la nouvelle ancre posée), il range `Reloaded { target, track }` parmi les entrées que S1 pousse : la valeur devient celle qui tourne au lot où elle prend effet, jamais avant. Le test `each_setting_takes_effect_when_the_conductor_is_made` ne garde que les dix réglages lus à la naissance du conducteur ; tests `clock_settings_take_effect_as_declared` (un cas par réglage, par le vrai déclencheur, jamais un rechargement de l'hôte dit à la main) et `a_reload_is_running_once_the_ring_is_in_place`. **(c) les notes d'une série s'écrivent une fois** : S2 écrit au journal les notes que `SettingsService::notes()` rend, dès qu'il y en a (`reglages.md` amendement 20 point 10 (a) : ce ne sont plus que celles d'une série fermée dans ce lot) ; test `a_note_is_written_once_per_series` ; les lignes refusées de la scène d'une piste qui naît (`PublishedCopies::refused()`) s'écrivent de même, si elles ne passent pas déjà par ces notes. **(d) les nœuds de vidage quittent ce lot** : le point 70 (b) et le point 69 se contredisent (un nœud de vidage lié tient une part du stockage, et le mode d'autorité ne se prend que sans graphe lié) ; le vidage reste fait comme aujourd'hui ; les nœuds parallèles par magasin viennent avec la part d'entretien d'`ecs.md` amendement 31 point 19, lot **`frame-vidage`** (neuf), après `frame-L3b` et `ecs-entretien` : le graphe de service se lie au monde à S6 (à S2 pour une piste qui naît), le nœud exclusif qui précède S5 pose le drapeau « vidage demandé » quand la demande porte `TRIM` ; sans lui, aucun nœud de vidage ne parcourt rien ; test `trim_nodes_plan_nothing_without_trim`. **(e) les faits de la façade se poussent à S1** (l'amendement 7 point 1 fait foi ; le point 93 (e) se lit ainsi) : par `ServiceSource::settings_entries(track, &mut Vec<SettingsEntry>)`, corps vide par défaut ; une entrée refusée, file pleine, reste dans `MainServiceLoad::entries` et repasse la première au lot suivant. **(f) l'ordre d'une naissance** (précise le point 63) : monde, réglages et copies, faits du pas (`apply_step_facts`), coûts de la propagation, liaison des deux graphes (qui pose `BoundaryCommands`, point 90 (d)), table des commandes, joueur 0 (aux bornes que la table a lues) ; l'échec de l'ajout du joueur 0 refuse la naissance, il n'est jamais jeté. **(g) deux codes neufs au §9** : `frame.birth_outside_main_service` (une naissance remise à un lot qui n'est pas celui de la piste principale, sans sa place, ou d'une identité déjà prise) et `frame.birth_without_graphs` (une naissance sans l'un de ses deux graphes compilés) ; `frame.main_service_missing` et `task.unknown_graph` ne servent plus qu'à leur sens. **(h) rien de plus sur un cycle où rien ne change** : la comparaison des coûts de propagation par piste n'a lieu que tant qu'une piste ne les a pas pris (un compte) ; avec moins de deux workers de frame, le conducteur cesse d'attendre l'étalonnage du réveil et le dit au journal ; une piste née part avec les coûts qu'elle a reçus (aucun lot de service de plus) ; le budget du lot ne se relit qu'au changement de sa copie ; `ServiceSource::authority_waits` n'est appelé qu'au changement de ce que S6 lit ; la description de `frame.service.budget_fraction` dit ce que le réglage fait aujourd'hui (la mesure), et sa borne se dit « au plus ». **(i) les noms publics de ce lot, admis au §4** : `MainSettings`, `ServiceBundle::new`, `ServiceSource::settings_entries`, `ServiceSource::authority_waits`, `FrameConductor::set_propagation_costs` et `propagation_costs`, `LotBudget` et les champs de `MainServiceLoad` (`authority_waiting`, `costs`, `costs_due`, `entries`, `budget`, `series`, `s2_ns`, `overran`), `BornTrack`, `ServiceTemplate::compile`, `CompiledService`, `ServiceBindRefused`, `CompiledTrackGraphs::authority`, `TrackTable::fill`, `ConductorStatus::{clock_reloads_refused, births, births_refused, step_graphs_refused}`, `FrameSettings::track_clock`, `TrackBoundary::{clock_settings, clock_reads}`, `SystemFamily::default_budget_permille()`. **(j) fichiers admis** : dans `src/conductor/lot.rs`, `service.rs` et `cycle.rs`, les lignes des points 69, 71 (c), 93 (c) et (e) et de ce point ; les exports de `src/conductor/mod.rs` et de `src/settings/mod.rs` ; `src/settings/conductor.rs` (les neuf prises d'effet et son test) ; `tests/l3_cases/trim.rs` et `trial.rs` (l'aide partagée) ; deux lignes de `crates/t3dd_ecs/src/lib.rs` ; `crates/t3dd_settings/src/commands/service.rs` (les notes, les valeurs en attente) ; `crates/t3dd_tasks/src/participant/scheduler.rs` (`clear_graph`, sa ligne de statut, son test). **(k) laissé à d'autres** : le retrait d'une piste par S2 (`close_track`, point 55) s'écrit avec la commande qui le demande, lot `frame-L6` ; `family_budget_default_comes_from_its_module` (point 75) revient à `core-L7b`. Lot : `frame-L3b` | §3.8, §4, §9 |
| 99 | (corrections du premier tour de `frame-L5`, 2026-11-28 : trois arrêts de son auteur ; précise les points 94 et 96) **(a) `TrackClock::last_due_real` devient `pub(crate)`** : le réveil d'une piste (`src/idle/wake.rs`) le lit au lieu de refaire son calcul ; un mot dans le fichier de l'horloge, par exception pour `frame-L5`. **(b) `frame.idle.verify` après une reprise** (la seconde moitié du point 96 (f)) : la fenêtre de vérification tombe à une reprise après une pause par un drapeau « reprise » que `SimTrack::resume` pose et que le conducteur porte au lot (`TrackLot`) ; ces deux champs sont dans des fichiers que `frame-L3b` tient : lot `frame-L5b`, après la fusion des deux ; d'ici là, la description du réglage dit qu'une reprise après une pause peut donner une alerte de trop. **(c) le réveil avant un changement de mode se teste** : la source d'horloge externe d'essai de `tests/l2_cases/clock_source.rs` passe dans `tests/l2_common/` (une aide partagée, écrite une fois) ; test `a_mode_change_wakes_the_track_first`. **(d) la page du manuel de la boucle** n'existe pas encore : le texte du point 96 (a) (ce que devient le temps du jeu après un sommeil, par mode d'horloge) est versé par `frame-L6`, qui écrit cette page ; d'ici là il est gardé dans le rapport du lot. **(e) un changement de cadence ou d'échelle réveille d'abord la piste** (point 96 (b)) : aucun chemin du conducteur ne les change avant `frame-L3b` (les réglages d'horloge par piste, point 98 (b)) ; celui des deux lots qui fusionne en second pose le réveil sur ce chemin, avec le test `a_clock_setting_change_wakes_the_track_first`. **(f) admis** : le réveil avant un changement de mode posé aussi dans `set_clock_source` ; `SimTrack::resume` sort une piste endormie par le chemin du réveil ; le compte `sleeps_held` des sommeils refusés dans un mode sans saut ; le test d'allocation du nœud de bilan en test unitaire (un pas réel tourne sur un worker que le compteur d'un seul fil ne voit pas). Lot : `frame-L5` | §3.3, §3.10 |
| 100 | (arrêts du second auteur de `frame-L4` sur le nœud 9, 2026-11-28 ; **précise** le §3.7 (nœuds 1, 9 et 10), le §3.9, le §3.16 point 5, le §9, le §10 et le point 95 (b)) **(a) Un seul parcours, qui lit les commutateurs avec la ligne.** Le nœud 9 tient une seule requête, `QueryState<(&GlobalPlacement, Switch<LatePresented>, Switch<CpuInterpolated>, SwitchMut<Placement>), AnyRowsChanged<(GlobalPlacement, LatePresented, CpuInterpolated)>>`, avec les deux accès à commutateur d'`ecs.md` amendement 31 point 21 ; les tests du filtre lisent le bloc que l'accès a déjà emprunté. Par ligne gardée : la fiche, puis les bits « dans l'ensemble » (`is_on`), « entrée » ou « sortie » (`marked_since` et l'état du bit), « saut ». Le saut a le sens que donne la déclaration de `Placement` : « a sauté » quand le bit vaut `Placement::DECL.switched_off_at_birth` (vrai avant et après `ecs-L7c`, que ce lot n'attend pas) ; il **s'efface dans le même parcours** (`SwitchRunMut::set`), après l'écriture de la fiche (§3.12 d'`ecs.md`) ; une ligne sans `Placement` n'a pas de saut. Un bloc dont `any_on` et `any_marked_since` sont faux ne paie aucun test par ligne. Le nœud déclare ses accès par `QueryState::accesses` : lecture des trois premiers types, écriture de `Placement`, dans la phase `publish`. **(b) Le nombre de fils est le nombre de parts.** Le plan rend min(`frame.publish.threads`, blocs du plan de la requête) parts ; la part p couvre la plage contiguë de blocs [⌊p·B/P⌋, ⌊(p+1)·B/P⌋) ; une tâche ouvre une requête par part (`QueryRun::blocks` = sa plage) et écrit la case de cette part : au plus `frame.publish.threads` tâches tournent ensemble (l'ordonnanceur n'a pas de plafond de tâches par nœud, `WorkPlan` n'a que `blocks` et `rows` ; `task.min_blocks_per_batch` s'applique aux parts). La sortie est rangée **par part** (`BlockOutput` de `PUBLISH_THREADS_MOST` cases, faites à la liaison, jamais agrandies) ; l'ordre des fiches reste celui des blocs quel que soit le nombre de parts ; le nœud 10 échange au plus `frame.publish.threads` cases par famille de voies, dans l'ordre des parts, au lieu d'une par bloc changé. Au §3.7 (nœuds 9 et 10) et au §3.9, « une voie par bloc changé » se lit « une voie par part ». `ChunkView` ne change pas. **À trancher par la mesure** : une part contiguë se déséquilibre quand les mouvements se concentrent ; *défaut* : les parts ; *banc* : `bench/frame-pipeline`, cas « mouvements concentrés dans un dixième des blocs », 10⁵ et 10⁶ fiches, de 1 à `frame.publish.threads` fils ; *règle* : DEC-130 ; manqué, un amendement d'`ordonnanceur.md` donne un plafond de tâches par nœud et les parts redeviennent des blocs. **(c) Rien de plus sur un pas où rien ne bouge** : le plan lit d'abord, sans emprunt, la version des trois types (`StorageShare::type_version`) contre la dernière version publiée, tenue dans un atomique du nœud ; aucune n'a avancé : plan nul, aucune tâche, aucun emprunt, aucune lecture de réglage. **(d) Les réglages du nœud 9 lui sont remis par le nœud 1 du même pas.** Les nœuds 1, 9 et 10 partagent un pendant (`PublishFeed`, `src/publish/node.rs`, un `Arc` fait par le gabarit : ce n'est pas une donnée de jeu) ; après l'étape 1c, si les copies du monde ont bougé (`World::settings_changed_at` au-delà de sa dernière lecture) ou s'il n'a jamais lu, le nœud 1 lit `World::spatial_rules().shear_tolerance` et `frame.publish.threads` dans la copie du monde (un monde reçoit tous les ensembles) et les pose dans le pendant (deux atomiques, et une génération posée en `Release`) ; le plan du nœud 9 lit la génération (`Acquire`), les valeurs seulement quand elle a changé. Un pas où rien ne change coûte une lecture atomique au nœud 1 et une au nœud 9 ; le premier pas d'une piste lit toujours (un drapeau « jamais lu », jamais la version 0 prise pour « déjà lu ») : il ne publie jamais sous des défauts ; une version appliquée en 1c au pas k vaut pour la publication du pas k (« prochaine publication », §9). Écartés : la lecture des copies par la part du stockage (même coût, dans un fichier qu'`ecs-L6c` tient, sans autre lecteur parallèle des copies aujourd'hui) ; la remise par le lot de service (une version du pas k n'arriverait qu'au service suivant, et chaque changement coûterait un lot de service). **(e) Les réglages d'un étage sont de portée `output`**, comme le veulent le §3.16 point 5 (« chaque étage a sa cadence, son D, son cas `auto` ») et `reglages.md` §3.4 : au §9, `frame.interpolation.mode`, `delay_window_ticks`, `delay_quantile_permille`, `delay_slew_fraction`, `starved_raise_fraction`, `extrapolate_max_ticks`, `delay_margin_fraction`, `frame.cadence.lock` et `lock_tolerance_ppm` passent de `global` à `output` (sources inchangées, toutes admises par `output` ; une écriture sans adresse vaut pour tout étage, `nom@output:<étage>` pour un seul) ; `snap_distance_m` reste `track` (point 97 (f)), `render_path` reste `global` ; `blend_span_ms` et `blend_ticks` prennent `output` quand `frame-L6` les déclare (la résolution de `auto` ne change pas). Les deux ensembles ont ainsi des champs `output` : le registre en donne une copie à chaque étage, une écriture y donne une version, et `StageRules::read_changed`, inchangé, la voit au début de l'image suivante de l'étage. Écarté : une valeur pour tous lue dans des copies globales que le conducteur passerait (un second chemin de copies, contre le §3.16). **(f) L'état de plan du nœud 9 est dans un `AtomicRefCell`** (`FrameTask::plan` prend `&self`, `QueryState::plan` `&mut`, comme dans les nœuds de l'ECS). Au §10 : `atomic_refcell` 0.1.14, Apache-2.0 OR MIT, options par défaut (aucune : `portable-atomic` et `serde` éteintes, donc aucune dépendance), la clé du workspace d'`ecs.md` déjà dans `Cargo.lock` ; dernière version publiée vérifiée le 2026-11-28 (https://crates.io/api/v1/crates/atomic_refcell : 0.1.14, du 2026-04-20) ; dans le manifeste de `t3dd_frame` (`{ workspace = true }`, une ligne de `Cargo.lock`, hors de `public-deps`). Coût : par plan qui a du travail, un échange atomique sans contention et une écriture au rendu de l'emprunt ; par tâche, un incrément et un décrément ; rien sur un pas où rien ne bouge (le (c) précède l'emprunt). Un emprunt refusé est une faute de construction, dite par le code d'`EcsError::Busy`, jamais une attente. Écartés : `Mutex` et `RwLock` (un verrou sur le chemin d'une frame), `RefCell` (pas `Sync`), le nœud 9 en système de l'ECS (le même emprunt dans le nœud de l'ECS, plus sa machinerie, et sa sortie deviendrait une ressource), un état tenu par le lot (les tâches d'un nœud parallèle n'atteignent pas l'entrée). **(g) `PublishPolicy::LastOfLot` se lit** : le gabarit la passe aux nœuds 1 et 9 (le mot `publish` dans `src/step/template.rs`) ; sous elle, le nœud 1 pose dans le pendant « dernier pas du lot » (`lot.plan.ticks == 1`) et le plan du nœud 9 est nul aux autres pas ; sa version publiée ne bouge pas, si bien que le dernier pas publie tout ce que le lot a changé, et le bit de saut ne s'efface qu'à ce pas (`frame-L9` dit s'il entre dans une empreinte) ; sous `EveryStep`, le nœud 1 n'a pas ce champ. **(h) Tests** : `publish_copies_only_moved`, `display_sets_follow_toggles`, `publish_reads_world_once_for_n_views` ; `publish_walks_each_block_once` (chaque bloc gardé vu une fois par pas, à 1, 2 et 5 parts) ; `publish_records_do_not_depend_on_threads` (la même suite de fiches à 1, 2 et 5 parts) ; `publish_flags_entry_exit_and_jump` (le saut publié une fois, effacé, le pas suivant sans le bit et `GlobalPlacement` inchangé) ; `publish_plans_nothing_when_nothing_moved` ; `publish_reads_its_settings_at_the_first_step` (une piste née avec une tolérance et un nombre de fils qui ne sont pas les défauts : son pas 0 les prend) ; `publish_settings_read_once_per_change` ; `publish_runs_on_at_most_its_threads` ; `publish_last_of_lot_only` (un lot de trois pas ne publie qu'au troisième, avec tout ce que le lot a changé) ; `publish_allocates_nothing_once_warm` ; `stage_rules_read_their_output_copies` (une écriture sans adresse change les règles des deux étages à leur image suivante, `@output:wall` celles de `wall` seul, une image sans changement ne lit rien). **(i) Fichiers** : `src/publish/node.rs` (neuf) et sa ligne de `src/publish/mod.rs` ; les portées dans `src/settings/publish.rs` ; dans `src/step/template.rs`, les lignes du point 95 (b), le mot `publish` et le pendant passé au nœud 1 ; **exception** : dans `src/step/boundary.rs` (fichier de `frame-L3b`, où `ecs-pas-de-piste` touche l'appel d'`open_step`), un champ de `BoundaryNode` et un appel après l'étape 1c, le lot qui fusionne en dernier reprenant `develop` et gardant les lignes de chacun ; le manifeste et une ligne de `Cargo.lock`. Lot : `frame-L4`, son nœud 9 après la fusion d'`ecs-commutateurs` (`ecs.md` amendement 31 point 21) et de `frame-L3b` ; `frame-L6` (les deux fondus en `output`) ; `frame-L8` (le cas du banc) | §3.7, §3.9, §3.16, §9, §10, §12 |
| 101 | (arrêts du troisième auteur de `frame-L3b`, 2026-11-28 ; **précise** les points 56, 93 (b), (c), (f) et 98 (a)) **(a) L'échéance des lectures** (point 56, `commandes.md` amendement 37 point 25) : la boucle l'écrit quand le nœud 1 a rangé des lectures, ou quand des lectures laissées par une échéance d'avant attendent encore : `TrackBoundary` garde un drapeau « une échéance a été écrite depuis que la table a été vue vide » ; sur un pas sans lecture neuve, drapeau levé, une lecture de la longueur de la table décide (vide : le drapeau tombe, rien n'est écrit) ; un pas sans lecture ne paie rien de plus (`step_without_reads_touches_no_deadline`). L'échéance vit dans une ressource du pas, **`BoundaryDeadline`** (`step`, `frame.boundary_deadline`, `every_step`, `at(&self) -> Nanos`), nom admis au §4. **(b) `Registry::calls_waiting` et le passage global en durée** (points 93 (b), (c)) sont écrits par ce lot dans `crates/t3dd_command/src/`, comme `commandes.md` amendement 37 point 20 l'accorde ; tests `a_paused_track_with_a_call_gets_its_lot`, `calls_waiting_says_a_track_has_calls`, `the_global_pass_stops_at_the_end_of_its_budget`. **(c) `Scheduler::clear_graph`** (point 98 (a)) : dans `src/graph/table.rs` et `src/graph/api.rs` de `t3dd_tasks` (`ordonnanceur.md` amendement 27 point 8) ; un refus d'un graphe de pas est aussi rendu à la façade par un champ de `ServiceBundle`. **(d) Le budget d'un lot est relu au seul changement** : la version d'un monde ne bouge pas hors d'un pas, une comparaison de versions manquerait un changement appliqué pendant une pause ; le budget suit donc le repère de la frontière (le drapeau « appliqué » posé par le nœud 1), partagé dans `TrackBoundary` : relu au lot sans pas qui suit un changement, jamais sinon ; un lot où rien n'a changé ne prend aucun emprunt pour le budget. Test : `the_lot_budget_is_read_again_on_a_change_only` (dont un changement fait pendant une pause). **(e) Admis** : l'échec de l'ajout du joueur 0 refuse la naissance par `play.too_many_players` ; les lignes refusées de la scène d'une piste qui naît s'écrivent au journal à S2 ; moins de deux workers de frame : plus d'attente de la mesure, dit au journal (constante `PARALLEL_LEAST_WORKERS`, `Fixed (structure)`) ; `MainServiceLoad::series` retiré (plus de lecteur) ; la façade n'est prévenue d'un mode d'autorité en attente qu'au changement (`TrackEntry::authority_told`). Lot : `frame-L3b` | §3.3, §3.7, §4, §12 |
| 102 | (second tour de la relecture complète de `frame-L5`, 2026-11-28 ; **précise** les points 94, 96 et 99) **(a) Une pause réveille d'abord la piste** : mise en pause pendant son sommeil (un lot de service qui échoue, ou l'hôte), une piste gardait l'horloge du pas où elle s'était endormie, et la reprise repartait de là : le temps du jeu retardait du temps dormi. `SimTrack::pause` sort d'abord la piste de son sommeil par le chemin du réveil (les pas dormis sautés et comptés), puis la met en pause ; rien de plus pour une piste éveillée (un test d'un champ déjà lu). Exception : `SimTrack::pause` dans `src/track/table.rs`, à côté de `resume`. Test : `a_pause_wakes_the_track_first` (une piste endormie, mise en pause puis reprise, en `realtime` : le temps du jeu est celui d'une piste qui n'a jamais dormi). **(b) `resume` d'une piste endormie compte les pas sautés** (`steps_slept` dit ce que la piste a sauté, par tout chemin de sortie du sommeil). **(c) Le repos se quitte à toute sortie de la boucle**, une erreur de cycle comprise : un seul endroit rend le repos, que `run` finisse bien ou non. **(d) Deux commentaires de l'horloge** (`src/clock/track_clock.rs`, `src/clock/real.rs`) disent vrai : un réveil sans échéance ne refait plus l'ancre dans les modes où la piste dort ; ces deux phrases seulement, par exception. **(e) Plusieurs conducteurs dans un processus** (aucun aujourd'hui hors des tests ; demain un éditeur qui ferme un jeu et en ouvre un autre) : le drapeau du repos et la poignée de réveil sont communs au processus, donnés par le premier conducteur créé ; avec deux conducteurs, celui qui joue éteint le repos de l'autre, et un vidage refusé réveille le premier, même fermé : une ligne du journal peut rester non écrite. Le repos devient **un état par conducteur**, et un vidage refusé réveille ce que le journal réveille (une seule source, la poignée à part retirée) ; exception : le réveil du journal dans `t3dd_journal`. Test : `two_conductors_rest_and_wake_apart`. Lot : `frame-L5b`. Lot des points (a) à (d) : `frame-L5` | §3.10, §12 |
| 103 | (écriture de la fin de `frame-L3b`, 2026-11-28 ; **précise** les points 98 (a) et 101 (c)) **un changement du mode d'autorité se réessaie tant que l'ancien graphe tient le stockage** : le graphe de pas vidé par `Scheduler::clear_graph` ne rend les parts du stockage du monde qu'à la libération de son corps par la tâche de service (`ordonnanceur.md` amendement 27 point 10 (b)) ; le nœud S6 du même lot peut donc trouver le monde encore lié. Le mode reste alors **en attente**, et S6 le réessaie au lot de service suivant, sans rien perdre : la piste garde sa place, reste en pause le temps du changement, et le journal le dit une fois (pas une ligne par lot). Un lot de service sans mode en attente ne paie rien de plus. Le conducteur vide l'emplacement au lancement du changement et installe le graphe neuf **au même emplacement** au retour : plus aucune réservation d'emplacement. Test : `authority_switch_never_loses_the_track` éprouve aussi ce réessai (le monde encore lié au premier lot, le mode pris au lot suivant). Lot : `frame-L3b` | §3.8, §12 |
| 104 | (signatures de `commandes-L13`, 2026-11-28 ; **précise** le §4) **la signature du crochet de la frontière suit `commandes.md` amendement 37 point 26** : au §4, `BoundaryHook::player_change(&mut self, call: InvocationId, change: &PlayerChange) -> Result<ChangeRoute, CommandError>` (un refus fait échouer l'appel ; `ChangeRoute::DatedForGroup` porte le reçu du dépôt), et une méthode de plus, `player_changed`, vide par défaut, par laquelle chaque monde dit ce que le changement y a donné. Sans crochet : une lecture d'`Option`, inchangé. Lots : `commandes-L13` (le trait), `frame-L9` (qui l'implémente) | §4 |
| 105 | (corrections du second tour de `frame-L5`, 2026-11-28 ; **précise** le point 102 (a) à (c)) **(a) La pause prend l'instant** : `SimTrack::pause(&mut self, now: Nanos) -> TickIndex` ; pour sortir une piste de son sommeil avant de la mettre en pause, il faut l'instant de la pause (le dernier pas dû à cet instant) ; chaque appelant passe l'instant de son cycle, jamais un instant relu ; les deux pauses sur un échec de service passent par là. **(b) Le compte des pas dormis vit dans la piste** : un champ privé de `SimTrack`, lu par `steps_slept(&self) -> u64`, avancé une fois par chaque chemin de sortie du sommeil (le réveil, `resume`, `pause`) ; c'est le seul endroit où une reprise faite par l'hôte peut compter. **(c)** Le test du repos rendu sur une erreur de cycle met lui-même le conducteur au repos (aucune erreur de cycle ne survient aujourd'hui après le repos dans un même `run`) ; l'aide de mise en sommeil des tests est un fichier de `tests/l2_common/` inclus par les seuls programmes qui s'en servent. Lot : `frame-L5` ; la ligne de `tests/l3_cases/service.rs` qui appelle la pause est accordée par celui de `frame-L5` et `frame-L3b` qui fusionne en second | §3.10, §4 |
| 106 | (troisième tour de la relecture complète de `frame-L5`, 2026-11-28 ; **corrige** le point 105 (a)) **(a) Une piste endormie mise en pause s'arrête au premier pas dont l'instant n'est pas venu**, comme une piste éveillée : une piste éveillée mise en pause au milieu du pas S a déjà joué S et reprendra à S+1 ; la piste endormie, sortie de son sommeil « au dernier pas dû » puis mise en pause avant de le jouer, reprenait à S, un pas en retard. La pause saute donc aussi le pas S (compté parmi les pas dormis) et arrête la piste à S+1. Un réveil ordinaire ne change pas (il joue le dernier pas dû, point 94). Test : `a_pause_wakes_the_track_first` exige le même pas de reprise et le même temps de jeu qu'une piste qui n'a jamais dormi, pour une pause au milieu d'un pas et pile sur une frontière. **(b) Le sommeil demandé par un lot qui échoue est ignoré** : la pause sur échec ne passe jamais par un endormissement ; rien de plus pour un lot qui réussit. **(c)** Un test fait passer une piste endormie par chacune des deux pauses sur un échec de service du conducteur. Lot : `frame-L5` | §3.10 |
| 107 | (fin de l'écriture de `frame-L3b`, 2026-11-28 ; **précise** les points 98, 101 et 103, et `reglages.md` amendement 20 point 10 (b)) **(a) Le type que rend `SettingsService::pending_reloads` est exporté** : `PendingReload` rejoint la ligne `pub use service::{…}` de `crates/t3dd_settings/src/commands/mod.rs` (une fonction publique ne rend pas un type qu'on ne peut pas nommer). Exception : cette seule ligne. **(b) Le repère « version appliquée » du budget d'un lot** (point 101 (d)) vit dans `TrackBoundary`, posé dès qu'une version des réglages est appliquée, avec ou sans pas : le drapeau de la table ouverte n'existe que pour une piste qui a des commandes. **(c) Une piste qui attend son mode d'autorité** (point 103 : le monde tient encore l'ancien graphe) **ne joue aucun pas, sans être mise en pause** ; seule une installation refusée met la piste en pause (point 98 (a)). **(d) Le passage global en durée** (point 101 (b)) change la seule ligne de chaque appelant : `crates/t3dd_settings/tests/commands_calls/host.rs` et les appelants de `GlobalInput` dans les tests de `t3dd_command`. Exception : ces lignes. **(e) Reste à écrire par le lot** : les tests du refus du point 68, `a_note_is_written_once_per_series` côté boucle, `s2_calls_written_to_the_global_ring`, le test du point 50, `user_settings_given_back_in_p1`, `setting_due_opens_the_pass_on_time`, `hooks_cost_nothing_when_empty`, la place des systèmes du socle dans le graphe du pas ; le test d'une installation refusée, si un nœud lié à un fil attaché dont la boîte est trop petite peut se bâtir en essai. Lot : `frame-L3b` | §3.4, §3.9, §12 |
| 108 | (quatrième tour de la relecture complète de `frame-L5`, 2026-11-28 ; **précise** le point 106) **Ce que la règle de la pause compare** : une piste endormie mise en pause s'arrête au premier pas dont l'instant n'est pas venu, comme une piste éveillée **qui a déjà lancé le pas dû à l'instant de la pause** : c'est le cas d'une pause de l'hôte ou d'une commande, posée après les lancements d'un cycle. **Une pause sur l'échec d'un lot est reprise avant les lancements du cycle** : dans la fenêtre où un pas vient d'être dû et n'est pas encore lancé (la latence de réveil du conducteur, ou la durée du lot qui échoue), la piste endormie compte ce pas comme dormi, là où une piste éveillée s'y serait arrêtée. **Admis** : en mode `realtime`, une piste éveillée tombe elle-même sur l'un ou l'autre pas selon une course de quelques microsecondes ; le pas compté est vide (la piste dormait) et son temps de jeu suit le temps réel comme pour tout pas dormi ; un rejeu mené aux mêmes instants rend le même pas ; les modes qui ne sautent pas les pas dormis ne sont pas concernés. Tenir l'instant du dernier lancement pour lever cette fenêtre coûterait une écriture par cycle et un état de plus pour un chemin d'erreur : non retenu. Lot : `frame-L5` | §3.9 |
| 109 | (conformité finale de `frame-L5`, conforme après retouches, 2026-11-28 ; **précise** les points 99, 106 et le §4) **(a) Les noms publics du sommeil que le §4 ne nommait pas sont admis** : `idle::{RestArming, arm_at_rest, drains_refused}`, `StepGraph::systems_keeping_awake`, `FrameConductor::steps_slept`, `FrameConductor::sleeps_held`, `FrameIdleSettings` ; `idle::jumps_slept_steps` passe en `pub(crate)`. **(b) Le pas de l'échéance n'est jamais compté comme dormi** : une piste qui dormait jusqu'à une échéance et qu'on met en pause s'arrête au plus tard à ce pas, et le joue à la reprise (point 106). **(c) Ce que la page du manuel de la boucle dira du sommeil** (point 99 (d) ; la page s'écrit avec `frame-L6`), gardé ici : « *A simulation whose steps change nothing falls asleep and costs nothing. In real time it wakes at the step it would be playing awake: its game time never falls behind. As fast as possible, no step is due at a given time, so a sleep without a deadline stops the game clock: the simulation goes on at its next step when something wakes it. In lockstep, external and variable-step modes a simulation does not fall asleep.* » **(d) `frame.status`** montre les vidages refusés au repos (`drains_refused`) et les sommeils retenus par mode (`sleeps_held`) : lot `frame-L6`. **(e) Ce que `frame-L3b` tient quand il reprend `develop` après ce lot** : ses appels de `SimTrack::pause` (ceux de `src/conductor/cycle.rs` et de `tests/l3b_cases/service.rs`) prennent l'instant du cycle ; chaque changement d'état d'une piste passe par `Rest::moved` ou `Rest::recount` (sinon le compte des pistes éveillées dérive : la boucle ne se met plus au repos, ou se croit au repos pendant qu'une piste joue) ; le `recount` de fin d'`add_track` reste sur tous les chemins qui réussissent, la naissance par `fill` comprise ; sur les lignes communes, il garde `rest.wake` à la place de `sim.resume` ; et il écrit le réveil d'une piste endormie avant un changement de cadence ou d'échelle (point 99 (e)). **(f)** Les commentaires de tête des fichiers du lot renvoient aux sections du design, sans numéro de point ni d'amendement. Lots : `frame-L5`, `frame-L6`, `frame-L3b` | §3.10, §4, §9, §12 |
| 110 | (premier tour de la relecture complète de `frame-L3b`, 2026-11-29, cinq zones : deux graves, six moyens ; **précise** les points 55 à 59, 92, 98, 101 et 103) **(a) En pause, une lecture reçoit sa réponse** : dans un lot sans pas où des lectures sont rangées ou attendent, les lectures de la frontière sont jouées avant la fin du lot (le §3.8 l'attendait : « en pause, lot à zéro pas, puis les lectures de la frontière ») ; test `a_read_in_pause_is_answered`. **(b) Une piste ne s'endort pas tant que sa table tient du travail** (précise le point 92 (e)) : la décision de repos voit aussi une action datée d'un pas à venir, une lecture laissée après l'échéance des lectures, une réponse qui attend sa place dans la file de sortie ; lue au seul pas qui déciderait le sommeil ; dormir jusqu'au pas de la plus proche action datée, plutôt que rester éveillé, va à `frame-L5b` ; tests `a_dated_action_keeps_the_track_awake`, `a_read_left_keeps_the_track_awake`. **(c) Rien de plus sur un pas où aucun système n'a rien envoyé** : le nœud de la frontière appelle `World::drain_sent_commands`, qui dit s'il a joué une commande ; quand aucun rédacteur n'a rien envoyé, ce vidage fait un seul parcours de lectures, sans écriture atomique ni second parcours ; `World::sent_commands_pending` ne sert plus qu'au nœud qui ferme le pas (exception : ces lignes de `crates/t3dd_ecs/src/deferred/sent.rs`). **(d) Un lot de service qui attend ne tourne pas en boucle** (précise le point 103) : pendant l'attente du mode d'autorité, et tant qu'un graphe est gardé après une installation refusée, le lot de service n'est relancé qu'une fois son échéance de nouvel essai passée, comme les étages ; un lot demandé par la façade passe quand même ; test `a_waiting_authority_mode_launches_one_service_lot_per_retry`. **(e) Les pas par image d'une piste se lisent de ses réglages** : à l'ajout d'un étage, le conducteur relit les réglages d'horloge de la piste (sa copie, les valeurs en attente par-dessus), réveille d'abord une piste endormie, et dit le rechargement quand l'anneau est posé ; les accès de `FrameSettings` qui ne faisaient que renvoyer au réglage commun sont retirés ; test `a_track_keeps_its_own_substeps_when_a_stage_is_added`. **(f) Un rechargement de l'horloge se dit toujours** (précise le point 98 (b)) : le conducteur suit le début, le changement et la fin d'une attente (`reglages.md` amendement 20 point 11) : la valeur qu'il garde est remplacée, ou effacée à la fin ; un rechargement que le calcul suivant ne demande plus est dit rechargé ; la comparaison lit la valeur en attente quand un anneau neuf attend, et aucun anneau n'est redemandé pour la même taille ; un anneau remplacé part avec les anneaux à rendre, jamais libéré dans le cycle ; tests `a_pending_clock_value_put_back_reloads_nothing`, `a_pending_clock_value_changed_reloads_the_last`. **(g) Le coût** : la cadence du maître ne se calcule au retour d'un lot de pas que si une lecture d'horloge en revient ; une passe globale vide ne lit pas l'horloge (`commandes.md` amendement 37 point 32) ; tant que la file des réglages est pleine, le lot échange deux listes de réserve au lieu d'en créer une ; la table « ce que paie chaque chemin » est refaite. **(h) Une seule source** : une aide de `crate::settings` lit un réglage dans les copies d'un monde, à la place des quatre lectures écrites à la main ; dans `t3dd_tasks`, `clear` et `release` de la table des graphes partagent une fonction privée (exception : ces lignes de `crates/t3dd_tasks/src/graph/table.rs`) ; les neuf lectures de l'horloge passent par une aide par sorte de valeur ; la recherche dans le journal des tests vit dans `tests/l2_common/journal.rs`, généralisée (le canal, un compte, deux vidages), et `tests/l3b_cases/journal.rs` est retiré. **(i) Les tests gardent ce que leur nom dit** : `service_respects_budget` fait déborder le service par un fait et vérifie le dépassement ; `hooks_cost_nothing_when_empty` compare les nœuds du graphe et compte les allocations des pas ; `passes_system_runs_n_nodes_in_order` écrit une autre valeur que le défaut ; `boundary_steps_allocate_nothing` ne dépend plus de l'heure réelle ; les pistes d'essai restent éveillées par un système vide à elles, sans verrou. **(j) Non gardé par un essai** : une installation de graphe refusée par l'ordonnanceur ne se provoque par aucun fait ; son chemin est gardé par la lecture, et le point (d) par l'essai de l'attente du mode. Lot : `frame-L3b` | §3.5, §3.8, §3.10, §4, §12 |
| 111 | (demandé par `presentation.md` §13.6, demande 1, validé par DEC-251 ; **précise** le §3.7, nœud 1, et le §4) **Le point d'accroche des entrées, au tout début du nœud 1**, avant l'étape (a′) : `pub trait BoundarySampler: Send { fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport; }` (`SampleReport` : ce que l'échantillonneur rend au nœud 1, le compte des actions posées et celui des actions refusées ; sa forme se fixe au départ du lot, avec `presentation.md`), avec `pub struct BoundaryAt { pub track: TrackId, pub tick: TickIndex, pub now: Nanos }`. Il est appelé **pour la seule piste des entrées** ; il est **absent sans le module `input`** (une option vide, un test par pas) ; il écrit les actions du pas par le puits typé de `commandes.md` (`PlayActionSink`), que l'étape (a′) contrôle comme toute autre action. Il n'alloue rien et n'attend rien. Dans `t3dd_frame` aussi, les deux types que la présentation tardive reçoit : `pub struct LateInputValue { pub player: PlayerId, pub command: CommandId, pub value: [f32; 2] }` et `pub struct InputSinceBoundary<'a> { pub boundary_tick: TickIndex, pub newest_at: Nanos, pub newest_from_os: bool, pub values: &'a [LateInputValue] }`. `t3dd_frame` est en couche 1 et ne nomme aucun type de `t3dd_input`, qui les remplit. Une valeur tardive est nommée par le `CommandId` de `commandes.md`, sans identifiant de plus. Essais : `boundary_hook_absent_costs_one_test`, `boundary_hook_runs_before_step_a_prime`. Lot : `frame-accroche-entrees` | §3.7, §4 |
| 112 | (demande 2 de `presentation.md`) **Un marqueur de plus** : `PacingMarker::InputSample`, posé par l'échantillonneur de la frontière, toujours, comme les autres (§3.16 point 6) ; les outils des fabricants le demandent (T-LAT-13). L'énumération reste fermée ; les jalons propres au jeu vivent dans les marqueurs de `presentation.md`. Lot : `frame-accroche-entrees` | §3.16, §4 |
| 113 | (demande 3 de `presentation.md`) **Le nom du banc de C-7** : `bench/latence`, le nom du brief, partout où ce design écrivait `bench/latence-entree` (§3.12, TM-F5) ; aucune règle ne change | §3.12, §13 |
| 114 | (demande 4 de `presentation.md`, son choix au §3.6) **Où tourne le conducteur, en P2.** Dès que le module `window` est présent, la façade crée le conducteur sur un **fil dédié** (`spawn_dedicated`, puis attaché en rôle `Conductor`, classe `Critical`, `CoreOccupancy::Sleeping`) et donne le fil principal à la boucle des événements du système ; sans `window`, le conducteur reste sur le fil qui appelle `Engine::run`, comme en P1. Une fois passé sur le fil dédié, il y reste jusqu'à la fin du processus, même si `window` s'éteint en marche (`presentation.md` §3.3, écart dit). Lot : le lot de la façade qui code la remise du fil principal (`facade-fil-principal`, `core.md` amendement 25 point 24) | §3.5 |
| 115 | (second tour de la relecture complète de `frame-L3b`, trois zones, 2026-11-29 : aucun défaut grave, trois moyens dans le conducteur, neuf faibles, huit essais ; **précise** les points 108 à 110, **remplace**, au point 110 (i), ce que garde `hooks_cost_nothing_when_empty`, et au point 110 (j), l'essai du point (d)) **(a) Les anneaux retirés ne s'accumulent pas** : le conducteur lâche les anneaux retirés au début de la reprise d'un rechargement, avant d'en retirer un autre ; la liste ne tient jamais plus que ce qu'un cycle retire, sa place est réservée à la naissance de la piste, aucun ajout n'alloue pendant un cycle. **(b) Un rechargement calculé avec un ancien maître de phase est lâché** : quand le suivi du maître change les pas par image d'une piste, un rechargement de cette piste qui attend est abandonné et son horloge est marquée à relire ; il n'est jamais appliqué par-dessus les pas neufs, et l'anneau relevé n'est pas retiré à tort. **(c) Un anneau demandé prend la forme du moment où il est installé** : à la reprise d'un rechargement, l'anneau relevé est agrandi et réordonné au nombre de places et à l'ordre des sorties d'alors, comme l'anneau qui tourne ; un anneau plus petit que ce que la piste demande n'est jamais installé, aucune sortie ajoutée entre la demande et l'installation n'est perdue. **(d) Les pas par image au retour d'un lot** : une piste dont le lot de pas était dehors quand une sortie est ajoutée prend ses pas par image neufs au retour de ce lot, directement, comme une piste chez elle ; seul l'agrandissement de l'anneau passe par le rechargement. **(e) La porte de l'attente d'un mode d'autorité ne retient que sa propre redemande** : un service demandé pour une autre raison (des commandes globales acceptées, un rechargement d'horloge, un lot de pas refusé) passe, sur toute piste. **(f) Un rechargement ne met en force que la valeur rechargée** : quand la série d'un lot en vol change la valeur qui attend alors qu'un rechargement de l'ancienne est déjà annoncé, le registre ne dit en force que ce que l'horloge a vraiment rechargé, et la valeur neuve reste en attente jusqu'à son propre rechargement ; un essai le garde. **(g) Performances** : la liste de rechange des entrées d'un lot est réservée comme la première (aucune allocation aux premiers lots) ; la piste lit la table des lectures par sa clé, gardée dans sa frontière, jamais par son type ; la relecture de l'horloge lit chaque ensemble de réglages une fois ; le vidage des commandes envoyées emprunte leur table une fois par pas ; le graphe rendu est déplacé, pas copié. **(h) Les essais** : `hooks_cost_nothing_when_empty` compare les nœuds du graphe **et compte là où un crochet serait appelé** : le nœud des actions de jeu avec une action datée, le nœud des versions avec une version déposée, joués sur le fil compté par les essais de la crate ; un essai d'allocation séparé garde le chemin où le budget coupe, sans dépendre d'un délai ; `a_track_keeps_its_own_substeps_when_a_stage_is_added` gagne le cas d'une piste en `auto`, en lockstep, avec un rechargement qui attend, puis avec un lot de pas dehors ; un essai recharge l'anneau plusieurs fois sans piste ni sortie neuve et compte zéro allocation du conducteur ; un essai ajoute un étage pendant qu'un rechargement attend, puis pendant qu'il est en vol ; l'essai de l'attente d'un mode vérifie qu'un lot demandé par la façade part au même instant ; `a_pending_clock_value_put_back_reloads_nothing` vérifie que l'anneau en place reste le même ; un essai du service des réglages passe par l'ouverture de deux lots de suite. **(i) Retouches** : les commentaires devenus faux (le budget compté depuis le premier élément commencé, la fin d'une attente et sa liste) ; l'état du budget d'une passe en une seule énumération ; une recherche déjà faite n'est pas refaite ; les aides d'essai écrites une fois ; plus aucun numéro de point ni nom de lot dans les fichiers que le lot a touchés. Lot : `frame-L3b` | §3.5, §3.8, §3.10, §12 |

**Amendement 14 (2026-11-29, validé par DEC-233)** : ce que l'arrêt de l'auteur de `frame-L6` demande au design (la coupe du lot en `frame-L6a` et `frame-L6b` ; la pause, le pas à pas et la reprise d'une piste et d'un groupe ; l'historique ; `frame.wait` ; les sujets ; ce qui attend un autre lot). Étude de l'architecte du 2026-11-29 ; sa conformité se fait avant le départ de `frame-L6b`. Ce que `commandes.md` accorde : son amendement 38. **Conformité du 2026-11-29 : non conforme pour `frame-L6b` et `commandes-L14`** (trois bloquants dans la pause, le pas à pas et la reprise d'un groupe ; treize majeurs) : **aucun code de ces deux lots ne part** avant l'amendement qui les lève ; pour `frame-L6a` : conforme après retouches. **Repris par l'amendement 17.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 116 | (arrêt de l'auteur de `frame-L6`, 2026-11-29 ; **coupe** la ligne `frame-L6` du §14) **`frame-L6` devient `frame-L6a` et `frame-L6b`.** `frame-L6a` est ce que la branche `lot/P1-frame-L6` tient (`46b93dc0`, partie de `387b0f94`) : `frame.status`, `frame.track.list` et `frame.track.describe` lus sur le tableau d'état, le fondu de l'interpolation en durée et sa règle `auto`, `frame.wait.helper_threads` et le refus qui cite sa plage, l'inscription des ensembles pour les montrer, la page du manuel. Il est relu et fusionné sans attendre `frame-L3b` ni `frame-L4`, après six retouches : (a) `frame.status` sans `track` rend toutes les pistes (point 117) ; (b) `FrameLateSettings` et sa déclaration sortent du lot (point 118) ; (c) `declare_sets` devient `declare_sets_to_show` et n'est appelé que par un hôte sans conducteur (point 119) ; (d) le tableau d'état ne relit plus chaque piste à chaque cycle, et les compteurs qui changent à chaque cycle sortent de l'enregistrement du conducteur (point 120) ; (e) la page du manuel ne dit plus le fondu tardif, et ne dit aucune commande que `frame-L6a` n'écrit pas ; (f) les essais suivent (a) à (d) (point 139). `frame-L6b` est tout le reste de l'ancienne ligne, en deux temps (§14 et `P1-lots.md` : section 3) : le premier après `frame-L3b` et `commandes-L14`, le second après `frame-L4` et `frame-L5b`. L'ordre des fusions de `frame-L6a` et de `frame-L3b` n'importe pas : celui qui fusionne en second reprend `develop` et garde les lignes de l'autre dans `src/conductor/cycle.rs` (le champ du tableau et son appel en fin de cycle). | §14 |
| 117 | (précise le §9, ligne `frame.status`, et la phrase « `track` est facultatif : la piste principale par défaut ») **Une lecture d'état sans piste rend toutes les pistes**, la piste principale marquée (`main: true`) ; avec `track`, cette seule piste. La règle « la piste principale par défaut » vaut pour une commande qui agit sur une piste (`frame.pause`, `frame.step`, `frame.resume`, `frame.idle.check`, `frame.wait`, `frame.history.read`), pas pour un état : un agent voit une paire, ou une piste d'aperçu, en un seul appel. La boucle n'en paie rien : la commande lit le tableau sur le fil de l'appelant. **Écarté** : la seule piste principale, qui demande un appel par piste pour voir un groupe. | §9 |
| 118 | (précise l'amendement 13 point 95 (g) et le point 100 (e) ; réponse à la question de l'auteur sur la portée) **Le fondu de la présentation tardive garde la portée `track`** : il règle la façon dont les entités d'un monde entrent et sortent de la présentation tardive (§3.12), une propriété du monde, que la source « scène » peut porter, comme `frame.interpolation.snap_distance_m` (point 97 (f)) ; sa règle `auto` lit la cadence de cette piste. Le fondu de l'interpolation est de portée `output` (point 100 (e)) : il règle le changement de cas d'un étage, une propriété de l'étage. **Qui déclare `frame.late.blend_*`** : le lot de P2 qui lit ces deux réglages (`frame-presentation-tardive`, `docs/plan/P2-lots.md`), et non `frame-L6` : en P1, aucun code ne les lit, et un réglage sans lecteur promet un effet absent (amendement 11 point 51 (e)) ; le point 95 (g) se lit désormais « `frame.interpolation.blend_*` par `frame-L6` ; `frame.late.*` par le lot qui les lit ». `FrameLateSettings` sort de `frame-L6a` (code sans lecteur, DEC-131) ; la règle commune de conversion d'une durée en pas (`ticks_at`, au plus proche, une moitié vers le haut, au moins 1, au plus la borne haute déclarée) reste, écrite une fois, et le lot de P2 l'appelle. Les lignes du §9 de `frame.late.blend_ticks` et `frame.late.blend_span_ms` gardent leur texte ; leur colonne « Prise d'effet » gagne « déclarés par le lot de P2 qui les lit ». | §3.12, §9 |
| 119 | (précise l'amendement 11 points 52 (d) et 54 (d)) **Deux inscriptions des ensembles `frame.*`.** (a) `declare_sets_to_show(&mut SettingsBuilder)` inscrit tous les ensembles que la crate déclare, pour un hôte **sans conducteur ni piste** (l'hôte de réglages de `core-L7a`) : ils y sont contrôlés et montrés, et aucune valeur de portée `track` ne peut y être posée, faute de piste. C'est la seule inscription que `frame-L6a` écrit ; sa documentation dit qu'un hôte qui fait tourner un conducteur ne l'appelle pas. (b) `declare_sets_to_run(&mut SettingsBuilder)`, écrite par `frame-L6b` (premier temps, après `frame-L3b`), inscrit pour un hôte qui fait tourner un conducteur les seuls ensembles dont **chaque champ a un lecteur à sa portée** : un champ `track` lu par chaque piste dans les copies de son monde (point 64), un champ `output` lu par chaque étage (point 100 (e)), un champ `global` lu par le conducteur ou par l'hôte. La liste est une table constante d'un seul fichier (`src/settings/history.rs`), et l'essai `sets_to_run_have_their_readers` pose sur une piste, puis sur un étage, une valeur de chaque champ de portée `track` ou `output` qu'elle inscrit, et voit la piste ou l'étage la prendre. Un ensemble entre dans la table dans le lot qui écrit son lecteur, jamais avant. Coût : aucun dans une frame ; l'inscription a lieu une fois, au démarrage. | §9, §14 |
| 120 | (retouche de `frame-L6a` ; DEC-080 : un défaut de performance relevé se corrige) **Ce que le tableau d'état coûte à un cycle.** Le tableau tel qu'écrit relit chaque piste à chaque cycle (une quarantaine de lectures et une comparaison par piste) et écrit l'enregistrement du conducteur à chaque cycle (37 mots et deux barrières), parce que son compte de cycles change. Retouches : (a) **une piste que le cycle n'a pas touchée coûte une comparaison** : le conducteur tient la liste des pistes qu'un cycle touche (un lot rentré ou lancé, un changement d'état, de groupe ou de cadence), réservée à la taille de la table des pistes et vidée à chaque cycle ; le tableau ne bâtit l'enregistrement que de ces pistes, puis le compare au dernier écrit ; de même pour les étages (une image rentrée ou lancée) ; (b) **les compteurs qui changent à chaque cycle sont lus à part** : l'instant du cycle, le compte de cycles et les réveils par motif sont trois mots écrits par des écritures relâchées simples, lus par la commande sans garantie d'accord entre eux (des compteurs qui ne font que monter) ; l'enregistrement du conducteur n'est écrit que si un autre de ses champs a changé. Un cycle ordinaire (une piste rentrée, relancée) paie donc l'enregistrement de cette piste s'il a changé, trois écritures relâchées, et une comparaison par autre piste. Sans tableau : un test d'`Option` par cycle, comme aujourd'hui. Aucune allocation, aucun verrou, aucune lecture d'horloge. Exception de fichier : `src/conductor/cycle.rs` (la liste des pistes touchées et son remplissage aux endroits qui changent une piste). Essai : `status_board_reads_only_touched_tracks` (huit pistes, une seule qui joue : sept comparaisons, un enregistrement bâti, compté par un compteur d'essai). | §5, §9 |
| 121 | (précise le §3.7, nœud 1, et le §9 ; **remplace** la ressource du monde que proposait l'auteur) **La cellule de contrôle d'une piste vit dans son lot, et le gestionnaire l'atteint par la frontière.** `TrackLot` gagne un champ `control: TrackControl` (type de `src/commands/control.rs`, `frame-L6b`), déplacé avec le lot comme sa boîte aux lettres : `view` (ce que le conducteur sait de la piste : en marche, en pause depuis le pas `at`, endormie, son groupe et si ce groupe a un contrôle avant la reprise, la tenue en cours, point 123), écrit par le conducteur chez lui et **seulement quand cela change** ; `order` (l'ordre d'une commande : pause, pas à pas de `n`, reprise, avec l'appel gardé s'il y en a un, point 127), écrit par le gestionnaire ; `cut` (le pas où le nœud 1 a coupé le lot) ; `finish` (une réponse gardée à rendre, point 127), écrite par le conducteur. Le nœud 1 passe `&mut lot.control` à `apply_surface_writes` par l'entrée neuve de la frontière (`BoundaryInput::owner_state`, accord de `commandes.md`, amendement 38 point 1) ; les gestionnaires de `frame.pause`, `frame.step`, `frame.resume` et `frame.idle.check` (`control`, `frame_boundary`, portée `track`) l'atteignent par `ControlCtx::owner_state` et la reconnaissent par `downcast_mut` ; leur plan (essai à blanc) la lit par `ObserveCtx::owner_state`. Sans boucle (l'hôte d'essai de `t3dd_command`), elle est absente et ces commandes rendent `command.unavailable` (« no loop plays this track »). **Pourquoi pas une ressource du monde** : le gestionnaire doit savoir si la piste est en pause et dans quel groupe ; dans le monde, cela demanderait au nœud 1 d'y recopier l'état du conducteur à chaque lot, ou de lire à chaque pas si des appels attendent ; la cellule du lot porte cet état sans rien coûter ; et une ressource du monde entrerait dans l'empreinte que compare la reprise d'une paire et dans ce que photographie une piste qui prédit. **Ce que paie un pas** : rien de plus quand aucune commande n'est jouée ; après l'étape (b), et seulement si (a) ou (b) a joué une commande (le drapeau que le nœud 1 tient déjà pour le sommeil, point 92 (e) : une commande envoyée par un système, un menu de pause du jeu, est jouée en (a)), un test de l'`Option` `order`. | §3.7, §4, §9 |
| 122 | (précise le §3.7, « La pause se décide avant (f) », et le §9 `frame.pause`) **La pause d'une piste seule.** Le gestionnaire, appliqué à l'étape (b) de la frontière du pas k, lit `view` : (a) piste déjà en pause au pas `at` : `unchanged`, `{track, paused_at: at}` ; (b) piste sans groupe : il pose l'ordre « pause » et répond tout de suite `done`, `{track, paused_at: k}` : le pas k ne sera pas ouvert, c'est certain ; (c) piste d'un groupe : point 123. Le nœud 1, après (b), voit l'ordre « pause », pose `cut = k` et rend `ExclusiveOutcome::EndRun` **sans exécuter (f)** (lectures attendues jouées d'abord, comme dans un lot sans pas) : les pas d'avant k sont publiés, k n'est pas ouvert. Au retour, le conducteur lit `control` **avant** de juger le lot : un lot `Ended` qui porte `cut` est une pause, jamais un échec (la règle « fini avec des pas restants : en pause sur faute » de `frame-L3b` ne vaut plus que sans `cut`) ; `complete_lot(plan, pas joués)` rend au plan les pas non joués ; `SimTrack::pause(now)` pose la pause au pas k. **Une piste endormie** : l'appel la réveille au dernier pas dû (point 92 (f)) et la pause tombe à ce pas, celui où une piste éveillée s'arrêterait (points 106, 108, 109 (b)) ; **un lot sans pas** (réglages seuls, piste principale retenue) : rien à couper, la pause tombe au pas encore à ouvrir. Le rejeu applique l'appel à son pas relevé, donc coupe au même pas ; une pause ne change pas le monde. Coût : rien sur un pas sans appel ; le lot coupé rend son entrée par le port comme tout lot. | §3.5, §3.7, §3.10, §9 |
| 123 | (précise le §3.15, « Pause, pas à pas, reprise », et **remplace** sa phrase « un lot du miroir en cours y est coupé (son graphe n'est pas réarmé au-delà de k) ») **La pause d'un groupe : un pas d'arrêt commun, tenu par le conducteur.** Le gestionnaire, sur la piste T d'un groupe, garde sa réponse (point 127 : l'appel part `pending`, avec `applied_at_tick = k`) et pose l'ordre ; le nœud 1 coupe le lot de T au pas k comme au point 122. Au retour de T, le conducteur fixe le **pas d'arrêt commun S**, le plus grand, sur les pistes du groupe, du premier pas que chacune n'a pas encore planifié : pour T, k ; pour une piste chez elle, son prochain pas, après sa sortie de sommeil par la règle de `SimTrack::pause` (une piste endormie est d'abord sortie de son sommeil, ses pas dormis comptés) ; pour une piste dont le lot est en vol, la fin de son plan : **ce lot n'est pas coupé** (le couper demanderait une cellule partagée lue au nœud 1 de chaque pas de chaque piste d'un groupe, pour gagner au plus un lot, 8 pas au défaut ; et l'appel vise par défaut la piste principale, le miroir d'une paire, la plus avancée, dont le lot est justement coupé). Chaque piste du groupe reçoit la **tenue** `Stopping { at: S }`, gardée par le conducteur à côté de sa `SimTrack` : une piste dont le prochain pas est S passe en pause ; une autre joue ses pas jusqu'à S, à leur heure, par lots plafonnés à S moins son prochain pas (le crochet de piste garde l'ordre de la marche liée, comme d'habitude) ; **une piste qui a une tenue ne s'endort pas** (le verdict de sommeil d'un lot n'est pris que sans tenue : une comparaison, au seul retour dont le verdict dit « sommeil »). Quand toutes les pistes du groupe sont en pause au pas S, le conducteur pose la réponse à rendre dans `T.control.finish` (`done`, `{track: T, paused_at: S, group, members}`) et lance pour T un lot sans pas, comme pour un appel qui attend une piste en pause ; son nœud 1 rend la réponse (point 127). **Les pistes d'un groupe en pause sont toujours au même pas.** Coût : rien sans groupe ; avec un groupe, au retour d'un lot de l'une de ses pistes, une comparaison au pas d'arrêt et le plafond du plan ; aucune allocation chez le conducteur. | §3.15, §9 |
| 124 | (précise le §9 `frame.step` et le §3.15) **Le pas à pas.** `frame.step {steps}` exige la pause (`frame.not_paused`, lu dans `view`) ; `steps` est contrôlé contre `frame.command.step_max` lu dans la valeur en force du registre des réglages au moment de l'appel (`command.invalid_arguments`, champ `/steps`, la plage citée). Le gestionnaire garde sa réponse et pose l'ordre « pas à pas de `n` » ; le lot (sans pas, la piste est en pause) revient ; le conducteur donne à chaque piste du groupe (à la piste seule, sans groupe) la tenue `Stepping { until: at + n }` et la reprend (`SimTrack::resume(now)`, nouvelle ancre). **Les pas joués suivent le mode d'horloge de la piste** : en `realtime` à leur heure, en `as_fast_as_possible` dès que le précédent a fini, en `lockstep` avec les images, en `external` avec les battements ; les lots sont plafonnés à `until` moins le prochain pas, et la contre-pression (`max_pending_ticks`) vaut comme toujours. Au pas `until`, la piste repasse en pause ; quand toutes y sont, la réponse part (`done`, `{steps_played, last_tick, cut_short: false}`). **Un `frame.pause` ou un `frame.resume` pendant le pas à pas l'arrête** : la réponse du pas à pas part avec les pas joués et `cut_short: true`, puis l'ordre nouveau s'applique ; un second `frame.step` est refusé (point 126). Le raisonnement de `frame.command.step_max` reste juste (en `realtime`, 100 000 pas tiennent la piste près d'un quart d'heure à 120 Hz). **Écarté** : jouer les pas à pas toujours au plus vite, un second rythme à côté du mode d'horloge ; un agent qui veut aller vite pose `frame.clock_mode = as_fast_as_possible`, ce que fait déjà `script.run`. | §3.15, §9 |
| 125 | (précise le §3.15 et le §9 `frame.resume`) **La reprise.** Piste sans groupe, ou groupe sans contrôle : le gestionnaire répond `done` (`{track, resumed_at: at}`), ou `unchanged` si la piste ne l'était pas ; au retour, le conducteur reprend chaque piste au même instant du cycle (`SimTrack::resume(now)` : nouvelle ancre, aucune rafale). **Groupe qui a un contrôle** (`TrackGroup::check`, la paire de `frame-L9`) : le gestionnaire garde sa réponse ; au retour, toutes les pistes du groupe étant chez elles et en pause, le conducteur lance le **lot de service de la première piste du groupe** avec les mondes des autres déplacés dans son entrée (`ServiceLoad` gagne la liste de ces mondes, d'au plus `GROUP_TRACKS − 1` places, réservée à la formation du groupe) et la raison « contrôle du groupe » (`ServiceDemand`) ; un nœud exclusif neuf en tête du gabarit de service, **S0 contrôle du groupe**, appelle `GroupCheck::may_resume(&[&World])` sur tous les mondes, en lecture, et range le verdict dans l'entrée (sans la raison, il rend `Continue` dès sa première lecture : un appel par lot de service). Au retour, le conducteur rend les mondes à leurs pistes, puis reprend le groupe, ou laisse le groupe en pause et rend l'erreur du contrôle telle quelle (`frame.pairing_out_of_step` et les types qui diffèrent, pour une paire) ; la réponse part par `T.control.finish`. Le §3.15 disait « au nœud S2 du lot de service de l'autorité » : S2 n'est que dans le lot de la piste principale, et l'autorité d'une paire ne l'est pas ; S0 est dans tout graphe de service. Coût : rien sans contrôle ; un appel de nœud par lot de service. | §3.8, §3.15, §9 |
| 126 | (précise le §9) **Un contrôle en cours par piste ; refus.** Une piste a au plus une réponse gardée de contrôle à la fois, et une frontière applique au plus un ordre : c'est la règle qui fait que la cellule n'a qu'une place et que la table des réponses gardées de la piste en demande une seule (point 127). Un second `frame.pause`, `frame.step`, `frame.resume` ou `frame.idle.check` appliqué à la même frontière, ou pendant une tenue (`Stopping`, ou un contrôle de groupe en vol), est refusé par un code neuf, **`frame.control_in_progress`** (`retryable`, avec `details.retry_after_ms` de `command.busy_retry_permille`), sauf ce que le point 124 permet (une pause ou une reprise arrête un pas à pas). Codes de ces commandes : `frame.not_paused`, `frame.unknown_track`, `frame.control_in_progress`, `command.unavailable`, `command.invalid_arguments`, et l'erreur du contrôle d'un groupe. **Un appel envoyé par un système** (un menu de pause du jeu) suit les mêmes règles ; il n'a pas d'appelant, sa fin est relevée et ne part nulle part. **L'essai à blanc** lit `view` et dit ce que ferait l'appel (pas d'arrêt, ou « attendra le pas commun du groupe », pas à jouer, contrôle à passer), sans rien poser. | §9 |
| 127 | (demande à `commandes.md`, amendement 38 point 2) **La réponse gardée.** Une commande de la boucle qui ne peut pas répondre à sa frontière (pause ou reprise d'un groupe, pas à pas, `frame.idle.check`) appelle `CallSite::hold_answer()`, qui rend un reçu `HeldCall` (`Copy`, sans pointeur) : son enveloppe part `pending`, relevée à son rang, marquée « la réponse suit », et une enveloppe neuve, qui garde les arguments et le résultat que rend le gestionnaire, attend dans la table des appels gardés de la piste (celle de `commandes-L13`, généralisée). Le reçu va dans l'ordre (`order`). **La réponse est toujours rendue par le nœud 1 de la piste qui a reçu l'appel**, jamais chez le conducteur : le conducteur pose `finish { held, outcome }` dans la cellule (le résultat sous la forme de quelques mots, ou l'erreur) et, si la piste est en pause, lui lance un lot sans pas, comme pour un appel qui attend ; le nœud 1, après l'étape (a) et avant (b) (le rang d'une fin de travail appliquée à la frontière), appelle `TrackCommands::answer_held`, qui écrit les valeurs dans le résultat gardé, relève la fin à son rang et met l'enveloppe en sortie. La boucle ouvre la table de chaque piste avec **une** place gardée pour elle (sa règle, point 126). **Pourquoi pas chez le conducteur** : rendre une réponse, c'est relever, mettre en sortie et parfois réveiller le point d'entrée (1,2 à 1,6 µs mesurés pour un réveil, §3.5), plus que la borne de 2 µs d'un cycle ; un lot sans pas le fait sur un worker. Coût : une allocation par réponse gardée (l'enveloppe neuve), jamais sur un pas sans appel, jamais pour la pause ou la reprise d'une piste seule ; un lot sans pas par réponse rendue à une piste en pause. | §3.7, §9 |
| 128 | (précise le §9, `frame.history.read`, `frame.history.span_ms`, `frame.history.image_rate_ceiling_hz`, et le §3.8, nœud S6) **L'historique : qui écrit, quoi, où, combien.** (a) **Un enregistrement par pas joué**, écrit par le **nœud 10** (le bilan) de chaque pas, dans l'anneau de pas de la piste ; huit mots de taille fixe (format `t3dd.frame.record.v1`) : le pas ; l'instant où il était dû (du plan, aucune lecture d'horloge ; absent hors de `realtime`) ; le début du nœud 1 et la fin du nœud 10, **seulement quand `frame.history.step_times` est vrai** (point 138), absents sinon ; les drapeaux (le pas a écrit, une version de réglages appliquée à ce pas, c'est-à-dire le pas que rend `push_settings`, amendement 7 point 2, le pas coupé par une pause) ; les commandes appliquées à sa frontière (celles des systèmes et des surfaces, notées par le nœud 1 dans le lot) ; les pas sautés en dormant juste avant lui (posés par le conducteur dans le lot quand il réveille la piste) ; le lot et le rang du pas dans le lot ; la durée du pas (nominale, ou celle d'un pas variable). (b) **Un enregistrement de service** pour la piste principale, écrit par S2 dans le même anneau : le pas `GlobalInput::tick` et le nombre de commandes globales appliquées (amendement 7 point 9 : un pas, ses deux phases, la frontière d'abord). (c) **Un enregistrement par image**, écrit par le **nœud exclusif de l'image** qui prend les emplacements (`frame-L4`), dans l'anneau de l'étage : le numéro de l'image, son instant, D, α et le cas, le premier et le dernier pas montrés, les emplacements pris, affamée ou non, les pas sautés par l'étage, la charge processeur de l'image (`FrameLoad`) ; aucune lecture d'horloge de plus (l'instant vient du conducteur). (d) **Où** : chaque anneau est un `SequencedRing` de `t3dd_collections` (un écrivain, lecteurs sans verrou, la forme du tableau d'état) ; l'écrivain de l'anneau de pas voyage dans le `TrackLot`, celui de l'image dans l'entrée du lot d'image ; les lecteurs sont rangés dans une table posée une fois par numéro de piste ou d'étage, celle du tableau d'état (une seule table, écrite une fois, DEC-072). (e) **Combien** : l'anneau de pas tient ⌈`frame.history.span_ms` × cadence de la piste ÷ 1 000⌉ enregistrements (1 920 à 120 Hz, 120 Kio), réservé à la naissance de la piste (nœud S2) et réservé de nouveau par S6 quand la cadence ou `span_ms` change (`reload(resource("frame_history"))`, l'ancien anneau rendu par le lot, jamais libéré chez le conducteur) ; l'anneau d'image tient ⌈`span_ms` × `image_rate_ceiling_hz` ÷ 1 000⌉ enregistrements (16 000 au défaut, 1 Mio par étage), réservé à l'ajout de l'étage. (f) **Lire** : `frame.history.read {track?, after?, limit?, kind?}` (`observe`, `immediate`) lit l'anneau sur le fil de l'appelant ; `after` est un numéro de séquence de l'anneau ; un enregistrement écrasé pendant la lecture est relu ou dit perdu (un trou, jamais un silence) ; `kind = image` lit les étages ; une piste sans anneau (aucun pas encore) rend une liste vide. (g) **Ce que paie chaque chemin** : un pas, huit mots et les deux barrières de l'anneau, plus deux lectures d'horloge si `step_times` ; une image, de même ; un cycle du conducteur, rien ; une piste endormie ou en pause, rien (aucun pas) ; personne qui lit, rien de plus ; un pas rejoué d'une rafale (`frame-L9`) n'écrit rien. **Remplace** au §9 « début et fin de chaque nœud exclusif » par « début et fin du pas, quand `frame.history.step_times` est vrai » : deux lectures par nœud exclusif feraient au moins douze lectures d'horloge par pas ; la durée de chaque nœud se lit par `task.graph.get` (`task.node_timing`). | §3.8, §6, §9 |
| 129 | (précise le §3.16 point 9, le §3.11 et l'amendement 13 point 75 ; **déplace** un essai) **Le quota d'un pas et la durée d'un pas variable, relevés.** Le relevé a deux moitiés. (a) **Écrire** (`frame-L6b`) : le quota de chaque famille, pour chaque pas, va dans un second anneau de la piste, d'un mot par famille et par pas, réservé avec l'anneau de pas (le nombre de familles est connu à l'assemblage) ; la durée d'un pas variable est le dernier mot de l'enregistrement de pas (point 128). Le nœud 1, qui calcule le quota, l'écrit (exception : `src/family/**`). (b) **Rejouer** (`frame-L7`, qui tient le rejeu) : l'export d'un script prend ces valeurs dans les anneaux, et le rejeu les pose dans la file datée de la piste comme un genre d'entrée neuf (`DatedItem::StepValues`, amendement 4 point 8 : le lot qui apporte un genre d'entrée l'ajoute), que le nœud 1 applique au lieu de calculer : le même quota, la même durée, quelle que soit la machine. L'essai `family_quota_is_recorded_and_replayed` passe de `frame-L6` à `frame-L7`, avec `variable_step_is_recorded_and_replayed`. Le relevé est borné par `frame.history.span_ms`, comme l'historique : une session plus longue s'exporte par morceaux, ce que la page du manuel dit. | §3.11, §3.16, §14 |
| 130 | (précise le §9, `frame.wait` ; **retire** `frame.wait_requests.max`) **`frame.wait` attend au point d'entrée, pas dans la boucle.** `frame.wait {track?, une condition parmi until_tick, ticks, until_asleep, until_paused, timeout_ms}` devient `observe`, `immediate`. Le gestionnaire lit le tableau d'état : la condition vraie, il répond tout de suite (`done`, `{reached: true, tick, state}`) ; sinon il rend une **attente sur les sujets de la boucle** (accord de `commandes.md`, amendement 38 point 3) : le point d'entrée s'abonne aux sujets qu'elle lit (`frame.tick` pour un pas, `frame.slept` pour le sommeil, `frame.paused` pour la pause), relit la condition une fois abonné (rien ne se perd entre la lecture et l'abonnement), puis la juge sur chaque événement reçu, par la fonction que la boucle déclare avec la commande ; au délai, il répond `done` avec `reached: false` et l'état lu (une attente bornée n'est pas un échec, comme `job.wait`). `ticks` se change en `until_tick` à l'appel (le prochain pas lu au tableau, plus `ticks`). `timeout_ms` est borné par `event.read_wait_max_ms`. Le nombre d'attentes est borné par `event.max_subscriptions` sur ces sujets : au-delà, `frame.wait_limit`, avec le réglage à monter. **`frame.wait_requests.max` est retiré** (même défaut, 64 ; une seconde borne pour la même chose). La boucle n'en paie rien : ni table au nœud de frontière, ni échéance de plus chez le conducteur, ni réveil pour un délai ; seulement les sujets (point 133), qu'elle émet de toute façon. **Écarté** : la table fixe au nœud de frontière du §9 (une commande `observe` n'écrit rien ; le délai demanderait au conducteur de se réveiller pour un client) ; une attente chez le conducteur (même raison). | §9 |
| 131 | (précise le §3.10 et le §9, `frame.idle.check`) **`frame.idle.check {track?, ticks}`** exige la pause (`frame.not_paused`) et `ticks` ≤ `frame.command.idle_check_max_ticks` (lu à l'appel). C'est un pas à pas (point 124) dont les lots portent la vérification du sommeil (`verify` dans la cellule, lu par le nœud 10 comme `frame.idle.verify`) : dès qu'un pas dit « la piste dormirait », les pas suivants sont joués et toute écriture y est relevée, avec les systèmes qui ont écrit (`World::writers_in`, `frame-L5b`). Réponse gardée : `{ticks_played, would_sleep_from, writers: [nom du système, pas]}`, au plus `frame.command.idle_check_max_ticks` lignes, une par système et par premier pas fautif. Lot : `frame-L6b`, second temps, après `frame-L5b`. | §3.10, §9 |
| 132 | (précise le §9, réglages `frame.command.step_max` et `frame.command.idle_check_max_ticks`) **Leur lecteur est le gestionnaire**, qui lit la valeur en force du registre au moment de l'appel : leur prise d'effet devient « à l'appel suivant » (elle était `next_boundary`, qui ne veut rien dire pour une borne d'argument). Défauts, bornes et raisons inchangés. Déclarés par `frame-L6b` avec les commandes qui les lisent. | §9 |
| 133 | (précise le §9, « Sujets », et le §3.10 « La boucle le dit » ; demandé par l'arrêt E de l'auteur) **Les sujets de la boucle sont émis par le tableau d'état, à la fin du cycle, de ce qu'il voit changer.** Le tableau compare déjà l'enregistrement de chaque piste et de chaque étage touchés au dernier écrit (point 120) ; quand un champ qui porte un sujet change, il émet par `Registry::emit` (une lecture atomique et rien d'autre sans abonné ; sinon un enregistrement de taille fixe poussé dans une file sans verrou ; jamais d'allocation). Le registre et les numéros des sujets (`TopicId`) sont posés une fois, avec le tableau (`StatusBoard::with_topics`, l'hôte les donne ensemble). Charges (au plus six mots) : `frame.paused {track, at, group, members}`, l'invocation de l'appel qui l'a demandé (la tenue la porte) ; `frame.resumed {track, at}` ; `frame.stepped {track, from, to, cut_short}` ; `frame.slept {track, since, until}` ; `frame.woke {track, at, cause}` ; `frame.time_dropped {track, ticks, ns}` (l'écart des comptes) ; `frame.rate_changed {track, num, den, from_tick}` ; `frame.tick {track, first, last}`, une fois par cycle où la piste a avancé (et non par pas : le volume divisé par la taille des lots) ; `frame.stage_failed {track ou étage, genre de lot}` ; `frame.reload_overran {swaps_overran}` ; `frame.clock_source_lost`, `frame.clock_source_restored {sorte}` ; `frame.phase_master_fallback {étage pris}` ; `frame.cadence_changed {étage, période, cas}` et `frame.image_skipped {étage, images}` (second temps, avec les champs des étages de `frame-L4`). **Un sujet n'est déclaré que par le lot qui écrit son émission** : `frame.ui_over_budget` par le lot de P3b qui compte le dépassement ; `frame.track.role_changed`, `frame.resimulated`, `frame.rewound`, `frame.pairing.*` par `frame-L9` (une rafale n'émet que `frame.resimulated`, le tableau voit la marque de la rafale et se tait). Aucun nœud, aucun worker n'émet un sujet `frame.*`. Coût : sans tableau, rien ; avec, pour chaque piste qui a avancé dans le cycle, une lecture atomique pour `frame.tick` ; les autres sujets, sur leurs seuls changements. Rien ne s'émet quand la boucle dort (aucun cycle). **Écarté** : émettre à chaque endroit du conducteur où l'état change (des dizaines de lignes dans des fichiers d'autres lots, et un coût réparti partout) ; émettre dans les nœuds (plusieurs écrivains, et un pas rejoué devrait se taire). | §3.10, §5, §9 |
| 134 | (précise l'amendement 11 points 49 (b), (e) et 51 (b), l'amendement 6 point 2, et l'amendement 12 point 64) **La cadence et le mode de pas.** `frame-L6b` déclare `frame.sim.rate_hz` (`Rate`, `track`, `simulation`, `reload(resource("track_clock"))`) et `frame.sim.step_mode` (`track`, `simulation`, `next_boundary`) avec les défauts, bornes et sources du §9, et les ajoute à la lecture de l'horloge de chaque piste (point 64 : les ensembles de l'horloge, lus au changement seulement) ; un changement de cadence passe par le rechargement d'horloge que tient `frame-L3b` (`ClockReload`, S6 pose la nouvelle ancre et l'anneau rechargé, points 98, 110 (f), 115). `frame.output.rate_hz` (`output`) est déclaré au second temps, avec sa lecture par les copies de l'étage (`frame-L4`). **Les cinq réglages « entier ou `auto` » restent des entiers facultatifs** (vide = la règle, que le conducteur applique piste par piste avec la cadence de la piste ; `frame.status` dit la valeur en effet) : ils ne deviennent pas des défauts dérivés, ce qui écrirait la même règle une seconde fois dans le registre (DEC-072) ; le mot `auto` reste refusé, son message dit d'écrire la valeur vide. Essai de l'amendement 6 point 2 : `a_raised_job_cap_waits_for_the_ring` (une valeur de `max_ticks_per_job` relevée en marche ne vaut qu'une fois l'anneau rechargé ; `frame-L3b` a `a_reload_is_running_once_the_ring_is_in_place`, que cet essai prolonge par la commande `setting.set`). | §3.3, §3.6, §9 |
| 135 | (précise l'amendement 9 point 29) **Le maître de phase change en marche.** `frame.output.phase_master` prend la prise d'effet `next_boundary` (elle était lue à la naissance du conducteur) : le conducteur lit le nom au cycle où sa copie change, choisit le maître (ou se replie sur `main`, point 49 (d), et le dit), et chaque piste reprend ses pas par image et son ordre d'étages par le rechargement de son anneau, au point de service suivant, comme l'ajout d'un étage (point 115 (b) à (d)). Le nombre d'emplacements suit de même un changement de cadence (déjà fait par le rechargement d'horloge de `frame-L3b`) ; `frame.status` dit la valeur demandée et la valeur effective. Lot : `frame-L6b`, premier temps (exception `src/conductor/cycle.rs`). | §3.6, §3.16, §9 |
| 136 | (précise l'amendement 9 point 10 et le §3.16 point 7) **L'attente du conducteur.** `frame-L6b` déclare `frame.wait.method`, `frame.wait.spin_margin_us` et `frame.wait.timer_slack_ns` (défauts, bornes et sources du §9) et écrit leur lecteur dans la crate : `FrameWaitSettings::make_waiter(&self, os) -> Result<Box<dyn ConductorWaiter>, FrameError>`, que l'hôte appelle quand il monte l'attente (la façade de `core-L7`) ; la marge de minuterie est posée sur le fil du conducteur par l'ordonnanceur (Linux, Android). Le code de Linux et d'Android est écrit derrière sa cible, compilé et ses essais passés par la CI (qui tourne sous Linux), **non mesuré** : la machine de mesure ne l'exécute pas (DEC-142, DEC-148). | §3.16, §9 |
| 137 | (précise le §9 `frame.status` ; manques notés par l'auteur) **Ce que `frame.status` gagne avec `frame-L6b`.** (a) Les noms des systèmes qui gardent une piste éveillée : le nœud 10 range leurs rangs dans le lot (un petit ensemble de rangs), et le tableau les change en noms par la table rang-nom que le gabarit garde à l'assemblage (point 92 (k)), posée une fois à l'installation du graphe ; second temps, avec `frame-L5b`. (b) La valeur demandée des réglages « entier ou `auto` » et des emplacements : lue par la commande dans le registre, sur le fil de l'appelant, sans rien coûter à la boucle. (c) Le nom de chaque étage, gardé à son ajout (second temps). (d) Le temps processeur d'un cycle du conducteur, par la seconde lecture d'horloge de fin de cycle, faite seulement quand `frame.history.step_times` est vrai (le §3.5 la réservait aux relevés). (e) La tenue de chaque piste (point 123) et le reçu qu'elle porte. | §3.5, §9 |
| 138 | (complète le §9, « Réglages ») **Réglage neuf `frame.history.step_times`** : booléen ; `by_host(development = true, shipped = false)` ; `machine = none` ; `reasoning:` deux lectures d'horloge par pas (début du nœud 1, fin du nœud 10), utiles à qui développe, inutiles à un jeu livré, comme `task.node_timing` ; sources projet, session ; `author` ; portée `global` (lu par chaque piste dans les copies de son monde, au changement seulement) ; prise d'effet `next_boundary`. **Retiré** : `frame.wait_requests.max` (point 130). **Prise d'effet changée** : `frame.command.step_max`, `frame.command.idle_check_max_ticks` (point 132), `frame.output.phase_master` (point 135). Aucune autre valeur ne change. | §9 |
| 139 | (précise le §12 et le §14) **Essais.** `frame-L6a` : `frame_commands_reachable` (les trois commandes), `frame_settings_declared` (sans `FrameLateSettings`), `blend_auto_follows_rate` (le fondu de l'interpolation et la règle commune), `status_says_role_group_and_state`, `status_board_allocates_nothing_once_warm`, `status_board_reads_only_touched_tracks` (point 120), `helper_count_outside_its_bounds_is_refused`, `sets_to_show_are_all_declared`. `frame-L6b`, premier temps : `pause_cuts_the_lot_at_its_step` (un lot de huit pas, une pause appliquée au troisième : trois pas publiés, pause au pas 3, réponse 3), `pause_and_run_record_alike`, `group_pause_stops_at_common_step` (le lot d'une piste du groupe en vol n'est pas coupé, les autres jouent jusqu'à S, aucune ne s'endort entre-temps, une seule réponse), `asleep_track_pauses_where_awake_would`, `step_answers_after_its_steps` (dans chaque mode d'horloge), `pause_ends_a_step_short`, `second_control_is_refused_while_one_holds`, `group_resume_runs_its_check_in_a_service_lot` (un contrôle qui refuse : l'erreur rendue telle quelle, le groupe reste en pause), `control_costs_nothing_without_a_call` (mille pas sans appel : aucune allocation, aucun ordre lu), `held_answer_comes_from_node_1`, `history_records_each_step`, `history_read_sees_a_gap_never_a_silence`, `history_ring_follows_the_rate`, `history_costs_no_allocation`, `wait_answers_when_its_tick_comes`, `wait_times_out_without_failing`, `topics_cost_one_read_without_subscriber`, `paused_topic_carries_the_common_step`, `sets_to_run_have_their_readers`, `a_raised_job_cap_waits_for_the_ring`, `master_change_reorders_the_rings`, `timecode_source_is_a_time_base`. Second temps : `idle_check_names_writers`, `image_history_records_d_and_alpha`, `blend_follows_the_stage_copy`, `output_rate_follows_the_stage_copy`, `status_names_the_systems_keeping_awake`. `family_quota_is_recorded_and_replayed` passe à `frame-L7` (point 129). | §12, §14 |

**Amendement 15 (2026-11-29, validé par DEC-233)** : ce que les corrections du second tour de la relecture complète de `frame-L3b` font dire à ce design.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 140 | (rendu par l'auteur, 2026-11-29 ; **précise** le point 115) **(a) L'essai de l'ordre des commandes jouées en parallèle vérifie l'ordre complet** (chaque bloc envoie une valeur à lui) ; il ne prouve pas que plusieurs fils ont joué les blocs : rien dans l'ordonnanceur ne dit quel fil a joué une tâche, et le partage dépend de la charge, donc un essai qui l'exigerait dépendrait d'un délai. Écarté : un compte des fils d'un lot dans `RunReport`, une écriture de plus à chaque lot pour un seul essai. **(b) Le nœud S1 n'échange ses deux listes d'entrées que lorsqu'une entrée est refusée** : aucune liste de rechange à tailler d'avance, aucune allocation aux premiers lots ; c'est ainsi qu'est tenu ce que le premier tour demandait (zone A, F3). **(c)** `a_refused_reload_waits_for_the_next_lot_of_service` tourne seul parmi les essais : il compte une ligne du journal que d'autres essais écrivent aussi. **(d)** La fin d'une attente de rechargement se dit quelle que soit sa fin : `reglages.md` amendement 20 point 15. Lot : `frame-L3b` | §3.16, §12 |
| 141 | (troisième tour de la relecture complète de `frame-L3b`, deux zones, 2026-11-29 : aucun grave, deux moyens, trois faibles, quatre essais manquants) **(a) Une piste en lockstep qui ne joue pas ne rythme pas le maître.** Seules les pistes en lockstep éveillées comptent parmi celles qui rythment le maître de phase. Quand aucune ne joue (toutes en pause : un lot en échec, un graphe de pas refusé à l'installation, une piste née ou ajoutée en pause, une pause de l'hôte), le maître suit sa cadence, puis la règle « du neuf à montrer », et sa prochaine échéance borne le sommeil du conducteur. Avant, l'image du maître partait à chaque cycle et son retour relançait la suivante : la même image refaite sans fin, processeur à fond, alors que rien ne changeait à l'écran (défaut plus ancien que ce lot ; un coût pendant le jeu). Rien de plus sur un cycle où une piste en lockstep joue. **(b) Une valeur redite à l'identique garde son « rechargé ».** Le « rechargé » d'une cible n'est retiré que si les attentes de cette cible ont changé (la part des sous-pas en lockstep pour l'horloge de la piste, les autres pour les emplacements d'image) ; alors l'horloge est remise à relire, recharge et le redit. Avant, une valeur remise puis redonnée dans le même lot de service retirait le « rechargé » sans rien relancer : `setting.get` disait « en attente » une valeur que l'horloge jouait déjà, jusqu'au prochain changement d'un réglage de l'horloge. **(c) Performance** : la vidange des commandes envoyées par les systèmes (`t3dd_ecs`) emprunte sa table par l'accès exclusif qu'elle a déjà, sans échange atomique ni branche d'échec que rien n'atteint, à chaque frontière de chaque piste. **(d) Essais** : `a_paused_lockstep_track_does_not_pace_its_master` (le conducteur dort jusqu'à l'échéance du maître, aucune image sans du neuf ; l'essai qui attendait « un fait » exige que le repos soit atteint) ; `a_value_told_again_unchanged_keeps_its_reloaded` ; `a_reload_is_told_before_the_entries_of_the_facade` (la façade des essais donne une liste d'entrées de réglage ; une écriture poussée dans le service passe avant elles et ne sert pas à cet essai) ; `a_pending_clock_value_put_back_reloads_nothing` vérifie que l'anneau reste le même ; `master_moved_with_steps_out` vérifie que le lot dehors est un lot de pas ; l'essai de l'ordre des commandes n'envoie que des valeurs dans la borne déclarée. **(e) Retouches** : les commentaires que le balayage des numéros a rendus faux ou vides, et le style relevé. Lot : `frame-L3b` | §3.4, §3.16, §12 |

**Amendement 16 (2026-11-29, validé par DEC-233)** : ce que les arrêts de l'auteur de `core-L6` (la crate des modules) demandent à ce design : le gabarit du lot de service reçoit les nœuds d'une crate au-dessus de lui (`core.md` amendement 25 points 37 à 53). Le statut et le bloc « Validation » ne changent pas. **Conformité du 2026-11-29 : non conforme** (avec `core.md` amendement 25 points 37 à 53 : quatre bloquants, treize majeurs) ; un architecte reprend ces lignes : seul ce que la reprise confirme se code. **Repris le 2026-11-29 : `core.md` amendement 25 points 56 à 84.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 142 | (A1 de `core-L6`, 2026-11-29) **Le gabarit du lot de service reçoit des nœuds d'une crate au-dessus de lui.** `ServiceTemplate::with_node(self, place: ServicePlace, name: &'static str, owner: ModuleName, task: Box<dyn ExclusiveTask>) -> Self`, avec `pub enum ServicePlace { BeforeTrim, AfterTrim }` ; `ServiceTemplate::is_main(&self) -> bool`. `assemble` les place, dans l'ordre des appels, entre le crochet (ou la tête, hors de la piste principale) et le nœud exclusif S5 pour `BeforeTrim`, entre S5 et S6 pour `AfterTrim` ; chacun après le précédent, origine `Template`, sans `presence`. Exclusifs par leur type : un nœud parallèle n'y entre pas. La place de S4 (scène, P3) sera `BeforeTrim`, après S3. Coût : rien au gabarit sans nœud ajouté ; un appel par nœud ajouté et par lot. Écarté : `with_module_nodes(serve, trim)`, qui ferait connaître à la frame les deux nœuds d'un client précis et obligerait à rouvrir le gabarit pour la scène. Lot : `core-L6`, exception sur `crates/t3dd_frame/src/service/template.rs` et la ligne d'export de `service/mod.rs`, après la fusion de `frame-L3b` | §3.8, §4 |
| 143 | (même arrêt) `CompiledTrackGraphs` gagne `pub module_generation: u64` (0 : graphes compilés sans hôte de modules) : le nœud S3 compare cette génération à celle de l'hôte (`core.md` amendement 25 point 45) ; rien d'autre ne la lit. Lot : `core-L6`, exception sur `crates/t3dd_frame/src/service/birth.rs`, ce seul champ | §3.8 |
| 144 | (même arrêt ; **précise** la ligne S3 du tableau du §3.8) **En P1, S3 et le vidage des modules ne sont que dans le graphe de service de la piste principale** : l'hôte des modules n'est prêté qu'à ses lots. L'installation d'un module dans le monde d'une autre piste (pistes appariées, `frame-L9`, `frame-L10`) n'est pas tranchée : question ouverte, à faire trancher par un architecte avant ces lots (les lignes `frame-L9` et `frame-L10` du plan la portent) | §3.8 |

**Amendement 17 (2026-11-29, validé par DEC-233)** : ce que la conformité de l'amendement 14 fait dire au design (trois bloquants, treize majeurs, vingt mineurs) : un contrôle à la fois par groupe, tranché par le conducteur ; deux places gardées par piste ; la fin de toute tenue ; l'attente de `frame.wait` qui ne répond jamais faux ; le tableau d'état qui ne réécrit que ce qui a bougé ; la table de renvoi. Ce que `commandes.md` accorde : son amendement 40. **Conformité de cet amendement à faire : aucun code de `frame-L6b` ni de `commandes-L14` ne part avant.** Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 145 | (**précise** le point 116 ; **remplace** sa parenthèse « (§14 et `P1-lots.md` : section 3) » et sa dernière phrase « L'ordre des fusions … en fin de cycle). » ; m1, M2, M3) **La coupe : renvois, retouches et ordre des fusions.** Lire « en deux temps (§14 et `P1-lots.md`) ». Les retouches de `frame-L6a` sont les six du point 116, plus (g) la liste publiée des ensembles (point 147) et (h) les marques des pistes et des étages touchés, les compteurs du cycle à part et les centiles de l'attente lus par la commande (point 146) ; leur liste prête pour un auteur est dans la ligne du plan. **L'ordre des fusions de `frame-L6a` et de `frame-L3b` n'importe pas, sous une règle dite aux deux lots** : tout endroit du conducteur qui écrit un champ que lit l'enregistrement d'une piste ou d'un étage pose la marque de cette piste ou de cet étage (point 146). Celui des deux lots qui fusionne en second reprend `develop`, garde les lignes de l'autre (le champ du tableau, son appel en fin de cycle, les marques) et pose la marque à chaque endroit d'écriture qu'il ajoute ; la garde de construction de débogage du point 146 fait échouer les essais de la crate si une marque manque, quel que soit l'ordre. **Où tombent les marques** : `src/conductor/cycle.rs`, où le conducteur écrit sa table des pistes, ses entrées et ses étages (lancement d'un lot, refus, blocage faute de place ; retour d'un lot de pas, de service ou d'image ; réveil ; pause ; rechargement d'horloge ; ajout et retrait d'une piste ou d'un étage ; groupe, rôle, maître de phase) ; une écriture trouvée ailleurs (`src/conductor/service.rs`, `src/conductor/output.rs`, `src/track/table.rs`) reçoit sa marque par une exception d'une ligne, dite au rapport du lot qui l'écrit. | §14 |
| 146 | (**remplace** le point 120 ; M1, M2, m14 ; DEC-080) **Ce que le tableau d'état coûte à un cycle.** (a) **Les marques** : le conducteur tient un ensemble de bits des pistes touchées et un des étages touchés (`BitSet` de `t3dd_collections`), réservés à l'ajout d'une piste ou d'un étage, jamais dans un cycle ; chaque endroit du point 145 pose le bit (un OU dans un mot, sans branchement, qu'un tableau existe ou non). Le tableau parcourt les mots de bits, bâtit l'enregistrement des seules pistes et étages marqués, le compare au dernier écrit, l'écrit s'il diffère, puis remet les mots à zéro. Une piste non touchée ne coûte que sa part d'un mot lu (64 pistes par mot) : ni enregistrement bâti, ni comparaison. (b) **La garde** : en construction de débogage (`debug_assertions`), le tableau rebâtit aussi chaque piste et chaque étage non marqués et vérifie qu'ils égalent le dernier écrit ; une marque oubliée fait échouer l'essai qui exerce son chemin ; rien n'en reste dans une construction livrée. (c) **Les champs du conducteur qui bougent à chaque cycle ordinaire** sortent de son enregistrement : l'instant du cycle (`now`), l'échéance du prochain sommeil (`deadline`), le compte de cycles, les réveils à échéance (`wakes_at_deadline`), les réveils avant échéance (`wakes_woken`), les lots en vol (`in_flight`), les battements de la source extérieure (`source_beats`) : sept mots atomiques écrits par des écritures relâchées simples, lus par la commande sans garantie d'accord entre eux (des compteurs qui ne font que monter, et deux instants). (d) **La précision de l'attente** (`wait_samples`, `wait_p99_ns`, `wait_p999_ns`) n'est plus calculée par le tableau, qui parcourait à chaque cycle les classes de la fenêtre des retards, deux fois : la fenêtre (`LatenessWindow`) tient son remplissage et ses comptes par classe en mots atomiques relâchés (les mêmes écritures qu'aujourd'hui, une ou deux par réveil à échéance), partagés par `Arc` avec le lecteur du tableau ; la commande calcule les centiles sur le fil de l'appelant. (e) **Le reste de l'enregistrement du conducteur** (refus, échecs, rétentions, lots de réglages seuls, blocages, graphes refusés, piste principale, maître et repli, méthode d'attente, période visée, état et comptes de la source, vidanges refusées, échanges : une trentaine de mots) est bâti et comparé au dernier écrit à chaque cycle, et n'est écrit, avec ses deux barrières, que s'il a changé. **Écarté** : marquer aussi ces champs-là (une marque à chacun de leurs endroits, dans les fichiers de `frame-L3b`, pour gagner une trentaine de lectures et de comparaisons sans écriture). (f) **Ce que paie un cycle** : sans tableau, un OU par piste ou étage touché, rien d'autre ; avec, en plus : le parcours des mots de bits, l'enregistrement de chaque piste et étage marqués (bâti, comparé, écrit s'il change), sept écritures relâchées, l'enregistrement lent du conducteur bâti et comparé ; aucune allocation, aucun verrou, aucune lecture d'horloge. Exceptions de fichiers de `frame-L6a` : `src/conductor/cycle.rs` (les marques, l'appel du tableau), `src/conductor/waiter.rs` (la fenêtre en mots atomiques et son lecteur), `src/conductor/helper.rs` et `src/conductor/futex.rs` (la ligne qui rend le lecteur de leur fenêtre). Essais : point 167. | §5, §9 |
| 147 | (**précise** le point 119 (a) ; M3 ; `core.md` amendement 25 points 35 (b) et 36) **La liste publiée des ensembles `frame.*`.** `t3dd_frame` publie `pub static SETTING_SETS: &[&SettingSetDecl]`, exportée à la racine de la crate, comme `t3dd_project::SETTING_SETS`, `t3dd_settings::SETTING_SETS` et `t3dd_tasks::TASK_SETS` : chaque ensemble que la crate déclare, une fois. `declare_sets_to_show` la parcourt et n'inscrit rien d'autre ; la façade de l'hôte sans piste et l'essai `every_declared_set_inscribed_once` lisent cette liste. Un ensemble y entre dans le lot qui le déclare (les `frame.late.*` avec le lot de P2 qui les lit, point 118). La table de `declare_sets_to_run` (point 119 (b)) est une seconde liste constante du même fichier, contenue dans la première, ce qu'un essai vérifie. Retouche (g) de `frame-L6a`. | §9, §14 |
| 148 | (**précise** le point 118 ; m13) **Pourquoi le fondu de l'interpolation reste dans `frame-L6a` et le fondu tardif en sort.** Le lecteur du fondu de l'interpolation est en P1 (l'étage, au second temps de `frame-L6b`, après `frame-L4`) ; d'ici là il n'est inscrit que pour être montré (`declare_sets_to_show`), jamais pour tourner (il n'entre dans la table de `declare_sets_to_run` qu'avec son lecteur, point 119 (b)). Le fondu tardif n'a aucun lecteur avant P2 : il sort. | §9 |
| 149 | (**remplace** la dernière phrase du point 121, « Ce que paie un pas … », et **précise** ce que porte `view` ; B1, M8) **Ce que la cellule dit au gestionnaire, et ce que paie un pas.** `view` est exacte pour ce qui ne dépend que de la piste (en marche, endormie, en pause depuis `at` ; la tenue d'une piste seule, que seul le conducteur écrit, chez lui) ; pour une piste d'un groupe, la tenue du groupe peut avoir changé depuis le départ du lot (au retour d'une autre piste du groupe) : le gestionnaire ne tranche donc rien de ce qui touche un groupe (point 151). **Un groupe ne se forme, ne change et ne se défait que pour des pistes chez elles** (règle du conducteur, tenue par `frame-L9` : la naissance d'un miroir attend que l'autorité soit rentrée) : le groupe que dit `view` est donc toujours exact. **Ce que paie un pas** : le nœud 1 ne teste l'`Option` `order` que si `played` est vrai (le booléen que les étapes (a) et (b) calculent déjà pour le sommeil, point 92 (e)) : sur un pas sans commande, un branchement prévu sur une valeur déjà en registre, et rien d'autre ; `finish` n'est jamais lu dans un lot qui ouvre un pas (point 156). Aucune forme sans aucun test n'existe (une information du gestionnaire au nœud 1 se lit au moins une fois) ; celle-ci se lit sur le booléen déjà calculé. | §3.7, §9 |
| 150 | (**précise** le point 122 ; M8, B1) **Tout ordre coupe le lot ; le conducteur ne lit l'ordre que d'un lot `Ended`.** Le nœud 1 qui trouve un ordre après l'étape (b) (pause, pas à pas, reprise, vérification du sommeil) pose `cut = k` et rend `EndRun` sans ouvrir le pas k, quel que soit l'ordre (sur une piste en pause, le lot est déjà sans pas). Au retour, le conducteur ne regarde `control` que si le lot a fini par `Ended`, le test qu'il fait déjà pour juger l'échec : un lot ordinaire ne lit rien de plus. Un lot coupé pour un ordre que le conducteur refuse ensuite (point 154) rend ses pas non joués au plan, qui les replanifie : rien n'est perdu, un lot de plus, pour une commande rare. Le reste du point 122 tient : une piste seule en pause répond tout de suite `done` avec `paused_at = k`, ce qu'aucun autre appel ne peut changer (la piste n'a pas de groupe, et sa tenue ne change que chez elle). | §3.7, §9 |
| 151 | (**remplace** le point 123 ; B1, B3, m3) **La pause d'un groupe : le gestionnaire pose, le conducteur tranche.** Sur une piste T d'un groupe, `frame.pause`, `frame.step`, `frame.resume` et `frame.idle.check` font la même chose au gestionnaire : il garde sa réponse (`hold_answer`, point 156 ; table pleine : `frame.control_in_progress`) et pose l'ordre avec son reçu ; il ne répond jamais tout de suite, pas même `unchanged`, puisque seul le conducteur voit le groupe. Le nœud 1 coupe le lot de T (point 150). Au retour de T, le conducteur juge l'ordre contre l'état du moment par la table du point 154. **Le pas d'arrêt commun S**, quand une pause ouvre une tenue : le plus grand, sur les pistes du groupe, du premier pas que chacune n'a pas encore planifié (pour T, k ; pour une piste chez elle, son prochain pas, après sa sortie de sommeil, ses pas dormis comptés ; pour une piste dont le lot est en vol, la fin de son plan : ce lot n'est pas coupé). **Convention, partout dans le design** : une piste « en pause au pas p » a joué jusqu'à p − 1 et n'a pas ouvert p ; `paused_at` rend p. Chaque piste reçoit la tenue `Stopping { at: S }` : une piste dont le prochain pas est S passe en pause ; une autre joue jusqu'à S, à son heure, par lots plafonnés à S moins son prochain pas ; une piste coupée plus tôt par un ordre croisé rejoue depuis son pas de coupe ; une piste tenue ne s'endort pas. Quand toutes les pistes du groupe sont en pause au pas S, le conducteur pose dans la cellule de chaque piste qui tient un reçu de la tenue sa fin (`done`, `{track, paused_at: S, group, members}`) et lui lance un lot sans pas ; son nœud 1 la rend (point 156). Une tenue qui ne peut pas finir finit par le point 155. **Les pistes d'un groupe mises en pause par une commande sont au même pas**, sauf une fin en échec (point 155), qui le dit. Coût : rien sans groupe ; avec un groupe, au retour d'un lot d'une piste tenue, une comparaison au pas d'arrêt, l'instant du dernier progrès, et au lancement le plafond du plan (un minimum de plus : sans tenue il vaut l'infini) ; aucune allocation chez le conducteur (les reçus d'une tenue tiennent dans une table fixe de `LOOP_HELD_PLACES × GROUP_TRACKS` places). **Remplace** aussi, au §3.15, la définition « le plus avancé des pas déjà commencés dans le groupe … l'arrêt a lieu à la frontière qui suit le pas k » par ce pas S et cette convention ; au §3.15, table des lots, ligne `frame-L6`, « (le plus avancé des pas commencés) » par « (le premier pas non planifié de la plus avancée) » ; au §12, ligne « pause d'un groupe », « au même pas, le plus avancé » par « au même pas S, le premier pas non planifié de la plus avancée ». | §3.15, §9, §12 |
| 152 | (**remplace** le point 124 depuis « Un `frame.pause` ou un `frame.resume` pendant le pas à pas l'arrête » ; B2, m18) **Le pas à pas, et ce qui l'arrête.** Le pas à pas d'un groupe qui a un contrôle **passe le contrôle**, comme une reprise (point 153 : un pas à pas fait jouer le groupe) ; refusé, la réponse est l'erreur du contrôle et le groupe reste en pause. Une piste seule : `frame.step` exige la pause, lue dans `view` (exacte, point 149). **Une pause pendant un pas à pas** : piste seule, le gestionnaire répond tout de suite `done` (`paused_at = k`) et, au retour, le conducteur rend la réponse du pas à pas (`done`, `{steps_played, last_tick: k − 1, cut_short: true}`) par la cellule ; groupe, l'ordre change la tenue `Stepping` en `Stopping { at: S }` (S comme au point 151) ; quand toutes y sont, la fin du pas à pas (`cut_short: true`, `last_tick: S − 1`, `steps_played: S − at`) puis celle de la pause (`paused_at: S`) sont posées, dans cet ordre, et rendues au même rang. **Une reprise pendant un pas à pas** : la tenue est retirée et chaque piste continue en marche depuis son pas (aucune n'est arrêtée ; aucune nouvelle ancre : elles jouaient déjà, à leur heure) ; la fin du pas à pas (`cut_short: true`, les pas planifiés par la piste qui l'a reçu depuis le départ) puis celle de la reprise (`done`, `resumed_at`, le prochain pas de la piste qui l'a reçue) ; le contrôle n'est pas repassé (il l'a été au départ). Une piste seule : la reprise répond tout de suite. **Deux places gardées par piste** (point 156) : une pour le contrôle en cours, une pour celui qui l'arrête ; c'est ce qui permet à une pause ou une reprise d'arriver sur la piste même qui tient le pas à pas. `frame.idle.check` suit les mêmes règles (c'est un pas à pas). | §3.15, §9 |
| 153 | (**remplace** le point 125 depuis « **Groupe qui a un contrôle** » ; M7, m18) **La reprise d'un groupe, et son contrôle au seul lot qui en a besoin.** Piste seule : `done` tout de suite (`resumed_at: at`), ou `unchanged`. Groupe : gardée, jugée par le conducteur (point 154) ; sans contrôle, le conducteur reprend chaque piste au même instant du cycle (`SimTrack::resume(now)`) et rend `done`. **Groupe qui a un contrôle** (`TrackGroup::check`) : le conducteur pose la tenue `Checking` et lance le lot de service de la première piste du groupe (`group.tracks[0]`) avec, dans son entrée, les porteurs des lots des autres pistes (`ServiceLoad::group_lots`, au plus `GROUP_TRACKS − 1` boîtes, une table fixe, sans allocation) et la boîte du contrôle elle-même (`ServiceLoad::group_check: Option<Box<dyn GroupCheck>>` ; `GroupCheck` est `Send`, et la boîte ne sert qu'à un fil à la fois : prise dans la table des groupes au lancement, lue sur le worker par S0, rendue à la table au retour ; aucun `Sync` n'est demandé), et la raison `ServiceDemand::GroupCheck`. **S0 n'est que dans le graphe de service de la première piste d'un groupe qui a un contrôle** : le gabarit de service gagne une variante (`ServiceVariant`, choisie à la compilation du graphe comme `StepVariant`), compilée hors de la frame par le lot de service qui forme le groupe et installée à son retour comme `next_service_graph` ; le groupe défait, la variante sans S0 revient de même. S0 appelle `may_resume(&[&World])` sur les mondes, en lecture, et range le verdict dans l'entrée ; sans la raison, il rend `Continue` à sa première lecture. Au retour : les porteurs rendus à leurs pistes, la boîte au groupe ; puis le groupe reprend, ou reste en pause et l'erreur du contrôle part telle quelle. **Coût** : un jeu sans groupe, ou un groupe sans contrôle, ne paie rien (aucun S0 dans aucun graphe) ; la première piste d'un groupe qui a un contrôle paie un nœud par lot de service (un test de la raison). **Remplace** « S0 est dans tout graphe de service » et « Coût : rien sans contrôle ; un appel de nœud par lot de service ». **Écarté** : un graphe d'un seul nœud, lancé pour le seul contrôle (une sorte de lot de plus chez le conducteur et une place de graphe tenue par paire, pour gagner un test par lot de service d'une seule piste). | §3.8, §3.15, §9 |
| 154 | (**remplace** le point 126 ; B1, B2) **Un contrôle à la fois par groupe, tenu par le conducteur ; la table des décisions.** Une frontière applique au plus un ordre : un second appel de contrôle à la même frontière trouve `order` pris et est refusé, `frame.control_in_progress`. **Piste seule**, le gestionnaire juge sur `view`, exacte : pause : en pause, `unchanged` (`paused_at`) ; en marche ou en pas à pas, `done` tout de suite (points 150, 152) ; reprise : pas en pause ni en pas à pas, `unchanged` ; sinon `done` tout de suite ; pas à pas et vérification : pas en pause, `frame.not_paused` ; pendant un pas à pas, `frame.control_in_progress`. **Groupe**, au retour de la piste X qui porte l'ordre, le conducteur juge contre la tenue H du groupe à cet instant et rend sa décision par la cellule de X. Sans tenue : pause : groupe déjà en pause, `unchanged` ; sinon tenue `Stopping` (point 151) ; pas à pas et vérification : groupe pas tout en pause, `frame.not_paused` ; sinon contrôle (point 153), puis tenue `Stepping` ; reprise : pas en pause, `unchanged` ; sinon reprise (point 153). H = `Stopping` : pause : **rejoint** la tenue (son reçu ajouté, la même réponse au pas S ; X, coupée plus tôt, rejoue jusqu'à S) ; autre ordre : `frame.control_in_progress`. H = `Stepping` : pause ou reprise : arrête le pas à pas (point 152) ; pas à pas, vérification : `frame.control_in_progress`. H = `Checking` : pause : `unchanged` (le groupe est en pause) ; autre ordre : `frame.control_in_progress`. H = `Failing` (point 155) : tout ordre : `frame.control_in_progress`. `frame.control_in_progress` est `retryable`, avec `details.retry_after_ms` (de `command.busy_retry_permille`) et `details.hold` (le genre de la tenue, son pas, le nombre de ses reçus) : un agent sait s'il doit d'abord mettre en pause. **Aucune réponse perdue ni rendue deux fois** : chaque reçu est dans une seule cellule, celle de la piste qui a reçu l'appel ; il sort de la tenue quand sa fin est posée ; `answer_held` le rend une fois (un reçu déjà rendu échoue, `commandes.md` amendement 38 point 2 (c)). Une piste tient au plus deux reçus à la fois (le contrôle et ce qui l'arrête, ou deux pauses jointes) ; un troisième appel trouve la table pleine (`command.busy` de `hold_answer`), que le gestionnaire rend `frame.control_in_progress`. **Un appel envoyé par un système** (un menu de pause du jeu) suit les mêmes règles ; sa fin est relevée et ne part nulle part. **L'essai à blanc** dit ce que ferait l'appel : piste seule, la réponse ; groupe, « jugé par le conducteur au retour du lot », avec la tenue lue dans `view`, sans promesse. **Codes** de ces commandes : `frame.not_paused`, `frame.unknown_track`, `frame.control_in_progress`, `frame.control_lot_failed`, `frame.control_stalled`, `frame.control_group_changed` (point 155), `command.unavailable`, `command.invalid_arguments`, `command.cancelled` (table fermée), et l'erreur du contrôle d'un groupe. | §3.15, §9 |
| 155 | (neuf ; B3) **Toute tenue finit, et chaque fin a son code.** (a) **Un lot d'une piste tenue échoue** (pause sur faute au pas f, pendant `Stopping`, `Stepping` ou une vérification), ou une piste est déjà en pause sur faute quand la tenue commence : la tenue passe en `Failing` ; les autres pistes ne visent plus S ni `until` : chacune s'arrête à son premier pas non planifié (un lot en vol finit, aucun n'est coupé) ; quand toutes sont en pause, chaque reçu reçoit `failed`, `frame.control_lot_failed` (non `retryable`), `details` : la piste et le pas de la faute, le code de la faute, le pas de pause de chaque piste ; pour un pas à pas, les pas joués. Une pause de l'hôte sur une piste d'un groupe passe par la même règle qu'un ordre de pause (elle ouvre ou rejoint `Stopping`). (b) **Une piste sort du groupe, le groupe est défait, ou une piste est retirée**, pendant la tenue : elle sort du compte (« toutes les pistes du groupe » compte les membres du moment). Piste retirée : sa table de commandes, fermée, a rendu ses reçus (`command.cancelled`, `commandes.md` amendement 38 point 2 (d)) ; le conducteur les retire de la tenue sans rien poser. Piste vivante sortie du groupe : ses reçus reçoivent `failed`, `frame.control_group_changed` (non `retryable`) ; elle s'arrête à son premier pas non planifié. La tenue continue pour les autres pistes ; sans piste ni reçu, elle est retirée. (c) **Une tenue qui n'avance plus** (une piste en `lockstep` sans image à venir : étage arrêté, fenêtre cachée ; une piste en `external` dont la source est perdue ; une piste bloquée faute de place dans son anneau) : le conducteur note l'instant du dernier progrès de la tenue (un lot d'une de ses pistes lancé ou rentré) ; quand aucune de ses pistes n'a de lot en vol et que `frame.command.hold_stall_ms` est passé depuis, la tenue finit : chaque piste en pause à son premier pas non planifié ; chaque reçu : `failed`, `frame.control_stalled` (non `retryable`), `details` : par piste, son pas de pause et ce qu'elle attendait (une image, un battement, une place, son heure) ; pour un pas à pas, les pas joués. Cette échéance entre dans le calcul du sommeil du conducteur (un minimum de plus) seulement tant qu'une tenue existe et qu'aucun de ses lots n'est en vol. (d) **Un très long pas à pas** (100 000 pas en `realtime`) avance : ce n'est pas un calage ; il finit à `until`, par une pause ou une reprise (toujours admises, point 152), ou par (a) à (c). L'appelant qui l'attend par MCP reçoit `pending` à l'échéance de son hôte (`commandes.md` amendement 40 point 2) ; l'action continue, sa fin est relevée et dite par `frame.stepped`, et `frame.status` montre la tenue. (e) **La table de commandes d'une piste fermée ou rouverte** (fin de la boucle, piste rouverte) rend ses reçus `command.cancelled` ; le conducteur retire d'abord de toute tenue les reçus de cette piste et ne pose plus rien pour eux. (f) **L'annulation d'un appel par son client** ne défait pas une commande appliquée à sa frontière (`commandes.md` amendement 33 point 11 (c)) : la place de l'hôte est rendue tout de suite (`commandes.md` amendement 40 point 2), la tenue continue, sa fin ne trouve personne et reste relevée ; arrêter l'action, c'est `frame.pause` ou `frame.resume`. Réglage neuf : `frame.command.hold_stall_ms` (point 160). **Écarté** : arrêter la tenue quand le client annule (un drapeau partagé, lu par le conducteur à chaque retour d'un lot tenu, et une annulation qui défait une action déjà appliquée, contraire à la règle des frontières). | §3.15, §9 |
| 156 | (**remplace** le point 127, qui garde le reste de son texte ; B2, M8, m7, m9) **La réponse gardée : deux places, une fin rendue dans un lot sans pas.** (a) **Deux places par piste** : la boucle ouvre la table de chaque piste avec `held_places = LOOP_HELD_PLACES`, constante de `t3dd_frame` (`Fixed (structure)`, 2 : un contrôle en cours, et la pause ou la reprise qui l'arrête, ou une pause jointe ; la table du point 154 n'en admet jamais trois). Mémoire : deux pointeurs par piste dans la table des appels gardés et deux places de plus dans la table d'attente de sortie ; rien par pas. (b) **`finish` tient jusqu'à `LOOP_HELD_PLACES` fins** (`InlineVec`), rendues dans l'ordre où le conducteur les pose (la fin du pas à pas avant celle de la pause qui l'arrête). (c) **Une fin n'est rendue que dans un lot sans pas** : le conducteur qui a une fin à rendre à une piste lui lance un lot sans pas avant tout lot de pas (piste en pause : comme aujourd'hui ; piste en marche, après une reprise ou un refus : son prochain lot part sans pas, les pas suivent au lot d'après) ; le nœud 1 lit `finish` dans la branche « lot sans pas » du test sur `opens_step` qu'il fait déjà avant l'étape (b) (celui de l'étape (a′)), et appelle `answer_held` pour chaque fin, au rang d'une fin de travail appliquée (après (a), avant (b)). Un lot qui ouvre un pas ne paie aucun test de plus. Le conducteur tient le nombre de fins à rendre : à zéro (tout jeu sans contrôle en cours), il n'en regarde aucune. Coût : une allocation par réponse gardée (l'enveloppe neuve), jamais sur un pas ; un lot sans pas par contrôle fini ; un test d'un compte par cycle. (d) **Pourquoi pas chez le conducteur** (corrige le renvoi) : rendre une réponse, c'est relever, mettre en sortie et parfois réveiller le point d'entrée ; le réveil d'un fil n'est mesuré ici que pour le conducteur (§6 : 1,2 à 1,6 µs sur la machine de mesure), celui du point d'entrée n'a pas de mesure ; un réveil de cet ordre dépasse la borne de 2 µs d'un cycle ; un lot sans pas le fait sur un worker. | §3.7, §9 |
| 157 | (**précise** le point 128 ; M11, M12, m5, m6) **L'historique : formats, anneau qui change, lecture.** (a) **Format `t3dd.frame.record.v1`, huit mots** (72 octets avec le mot de tampon de l'anneau) : 1 le pas ; 2 l'instant dû (le mot d'absence hors de `realtime`) ; 3 le début du nœud 1 et 4 la fin du nœud 10 (absents si `step_times` est faux) ; 5 tassé : les drapeaux (8 bits : écrit, version de réglages appliquée, coupé par une pause, enregistrement de service), le rang du pas dans le lot (16 bits), le nombre de commandes appliquées à sa frontière (32 bits, saturé) ; 6 le numéro du lot ; 7 les pas sautés en dormant juste avant lui ; 8 la durée du pas (ns). L'enregistrement de service (S2) a ce format, drapeau « service », le mot 5 portant le nombre de commandes globales appliquées. L'anneau de pas à 120 Hz : 1 920 enregistrements, 135 Kio (au lieu de « 120 Kio »). **Format `t3dd.frame.image.v1`, dix mots** (88 octets) : le numéro de l'image ; son instant ; D (ns) ; α (les bits d'un `f64`) ; tassé : le cas (8 bits), affamée (1 bit), les emplacements pris (16 bits), les pas sautés par l'étage (32 bits) ; le premier pas montré ; le dernier ; le temps processeur ; le temps du processeur graphique (ou absent) ; la période (les trois de `FrameLoad`). L'anneau d'image au défaut : 16 000 enregistrements, 1,34 Mio par étage (au lieu de « 1 Mio »). (b) **Le chemin de l'écrivain** : une piste a un seul porteur de lot (`TrackLot`), qui sert à ses lots de pas et à ses lots de service, et un seul lot d'une piste est dehors à la fois ; l'écrivain de l'anneau de pas est un champ de ce porteur, que le nœud 10 et S2 atteignent par le lot. (c) **L'anneau réservé de nouveau, et son lecteur, sans verrou du côté de la boucle** : chaque piste et chaque étage a une boîte de publication posée une fois à sa naissance dans la table des lecteurs (`HistoryPost`, partagée par `Arc`) : une file bornée sans verrou d'une place (`BoundedQueue` de `t3dd_collections`), et, du côté des lecteurs seulement, le lecteur courant et le précédent, chacun avec son numéro de base, sous un `Mutex` que seules les commandes prennent, sur le fil de l'appelant. S6, qui réserve le nouvel anneau, pousse dans la file le lecteur neuf avec son numéro de base (le dernier numéro de l'ancien anneau plus un) ; si la file est pleine (un lecteur neuf qu'aucune lecture n'a pris), il retire d'abord celui-là (l'écrivain est seul : deux tours au plus) ; puis il passe l'écrivain au nouvel anneau, et l'ancien est lâché sur le worker. Une lecture prend le verrou des lecteurs, vide la file (le courant devient le précédent), et lit avec des numéros continus d'un anneau à l'autre (numéro global = base + numéro dans l'anneau) : un `after` d'avant la base se lit dans le précédent, puis dans le courant ; ce qui n'y est plus est dit perdu. Aucun silence ; la boucle ne paie rien de plus hors d'une nouvelle réserve. (d) **`frame.history.read {track?, output?, after?, limit?, kind?}`** : `kind`, `tick` par défaut, ou `image` ; `track` (pour `tick`) : la piste principale par défaut ; `output` (pour `image`) : le nom de l'étage, par défaut l'étage maître de phase en effet ; `track` avec `kind = image`, ou `output` avec `tick` : `command.invalid_arguments` ; `limit` : défaut `frame.history.read_limit`, au plus `frame.history.read_limit_max` (au-delà : `command.invalid_arguments`, champ `/limit`, la plage citée) ; `after` : par défaut, le plus ancien encore lisible. Réponse : les enregistrements, le dernier numéro, les trous (`lost`). **Remplace** au §9 la ligne de `frame.history.read` (arguments et réponse). | §3.8, §9 |
| 158 | (**précise** le point 129 (a) ; M8) **Le quota n'est relevé que quand il change.** Le nœud 1 garde, pour chaque famille, le dernier quota écrit (dans l'état des familles du lot) et n'écrit un enregistrement (`t3dd.frame.quota.v1`, deux mots : le pas ; la famille sur 16 bits et le quota sur 32 bits) que quand il change ; le rejeu (`frame-L7`) pose à chaque pas la dernière valeur connue : le même quota, sur toute machine. L'anneau du quota tient ⌈`span_ms` × cadence ÷ 1 000⌉ × familles + familles enregistrements (assez pour que la valeur en force au début de la fenêtre y soit encore), réservé avec l'anneau de pas, absent sans famille. Coût par pas : une comparaison par famille ; une écriture seulement au changement ; rien sans famille. | §3.11, §3.16 |
| 159 | (**remplace** le point 130 ; M4, M6, m17) **`frame.wait` attend au point d'entrée, et ne répond jamais faux.** `frame.wait {track?, until_tick?, ticks?, until_asleep?, until_paused?, wait_ms?}` (`observe`, `immediate`) : exactement une condition parmi `until_tick`, `ticks`, `until_asleep`, `until_paused` (aucune, ou deux : `command.invalid_arguments`) ; `track` : la piste principale par défaut ; `ticks` change en `until_tick` à l'appel (le prochain pas lu au tableau, plus `ticks`) ; `wait_ms` : 0 par défaut (comme `event.read` et `job.wait` : la réponse tout de suite, avec l'état lu), ramené à `event.read_wait_max_ms` au-delà (comme `event.read`). L'argument s'appelle `wait_ms` parce que c'est la clé à laquelle une surface reconnaît une attente (`commandes.md` amendement 33 point 6). Le gestionnaire lit le tableau d'état : condition vraie, `done`, `{reached: true, tick, state}` ; sinon, il rend une attente sur les sujets de la boucle (`commandes.md` amendement 40 point 3) : `frame.tick` pour un pas, `frame.slept` pour le sommeil, `frame.paused` pour la pause. **La condition** est une valeur statique de `t3dd_frame` (`&'static dyn TopicCondition`) : `holds` la juge sur le tableau publié (`published::<StatusReader>(registry)`), `met` sur un événement (son pas, son genre), `answer` fait la réponse `{reached, tick, state, lost}`. **Jamais faux** : la condition est jugée sur le tableau une fois l'attente comptée (l'ordre total du `commandes.md` amendement 40 point 3 et la barrière du point 161), à chaque événement de ses sujets, après chaque trou (événements perdus) et avant de répondre au délai ; au délai, `reached` est ce qu'elle lit alors, et `lost` dit les événements perdus pendant l'attente (une pause brève tombée dans un trou est dite possible, jamais tue). **La borne** : une attente n'est pas un abonnement et ne prend aucune place de `event.max_subscriptions` (qui ne compte que les abonnements, sujet par sujet) ; elle compte parmi les attentes de sa source, bornées par `command.max_waiting_calls` (256 au défaut) ; table pleine : `command.busy`, `retryable`, comme `event.read`. **Retirés** : `frame.wait_requests.max` (son objet, une table au nœud de frontière, n'existe plus) et le code `frame.wait_limit`. La boucle n'en paie que la barrière du point 161, qu'elle paie pour tout lecteur. **Écarté** : la table fixe au nœud de frontière du §9 ; une attente chez le conducteur ; une attente qui prendrait un abonnement (elle ôterait aux clients des places de `event.max_subscriptions`). | §9 |
| 160 | (**remplace** le point 132 et, au point 138, la phrase « **Prise d'effet changée** … » ; M10, m4) **Prises d'effet, et trois réglages neufs.** `frame.command.step_max` et `frame.command.idle_check_max_ticks` gardent `next_boundary` ; leur colonne « Prise d'effet » ajoute « lu par le gestionnaire au moment de l'appel, dans la valeur en force du registre ». `frame.output.phase_master` : sa prise d'effet reste `next_boundary`, « lue en marche, comme le §9 le disait ; le code la lisait à la naissance du conducteur » (point 135). **`frame.command.hold_stall_ms`** : entier ; 5 000 ; `machine = none` ; `reasoning:` cinq pas à la cadence la plus lente que `frame.sim.rate_hz` admet (1 Hz) sans qu'aucune piste tenue ne lance de lot, ce qu'aucune marche réelle ne fait ; dix fois moins que `job.wait_max_ms` (50 000), pour qu'un appelant par MCP apprenne le calage dans le même appel ; bornes 100 à 3 600 000 ; ms ; projet, session ; author ; `global` ; `next_boundary` (lu par le conducteur dans sa copie des réglages globaux, à son changement). **`frame.history.read_limit`** : entier ; 240 ; `machine = none` ; `reasoning:` deux secondes de pas à la cadence par défaut (120 Hz), ce qu'un agent relit autour d'un accroc vu dans `frame.status` ; bornes 1 à `frame.history.read_limit_max` (vérifié par la déclaration, comme `event.read_limit`) ; enregistrements ; projet, session ; author ; `global` ; `next_boundary` (lu par le gestionnaire au moment de l'appel). **`frame.history.read_limit_max`** : entier ; 16 000 ; `machine = none` ; `reasoning:` un anneau d'image entier au défaut (`span_ms` 16 000 × `image_rate_ceiling_hz` 1 000 ÷ 1 000), lu en une fois ; bornes 1 à 1 000 000 ; enregistrements ; projet ; author ; `global` ; `next_boundary` (lu par le gestionnaire au moment de l'appel). Les trois sont déclarés par `frame-L6b`, premier temps. | §9 |
| 161 | (**précise** le point 133 ; M4 (1), m8) **Les sujets : l'ordre avec une attente, et l'invocation de `frame.paused`.** (a) Le tableau écrit les enregistrements du cycle puis, s'il a au moins un sujet candidat (un champ porteur de sujet changé), pose **une barrière `SeqCst`** avant sa première lecture du compte des lecteurs d'un sujet (`Registry::emit`) ; une attente se compte parmi les lecteurs, pose la même barrière, puis lit le tableau (`commandes.md` amendement 40 point 3) : des deux, l'un voit l'autre (le motif « écriture puis lecture » des deux côtés n'est sûr qu'ainsi, sur toute architecture). Coût : une barrière complète par cycle où un sujet est candidat (en pratique, chaque cycle où une piste a avancé, pour `frame.tick`) ; rien sur un cycle sans changement ; rien sans tableau ; non mesuré. **Écarté** : aucune barrière, et la relecture de la condition au seul délai (la réponse serait juste, mais tardive de tout `wait_ms`) ; une barrière asymétrique du système (propre à chaque plateforme, absente de certaines, et hors du Rust sûr). (b) **L'invocation de `frame.paused`** est celle de l'appel qui a mis la piste en pause : le conducteur la garde dans l'entrée de la piste (`paused_by`) quand il pose la pause (au retour d'un lot coupé ; à la fin d'une tenue, celle de son premier reçu) ; une pause de l'hôte ou sur faute porte l'invocation nulle ; le tableau la lit avec l'enregistrement de la piste (**remplace** « (la tenue la porte) »). | §3.10, §5, §9 |
| 162 | (**précise** le point 136 ; m15) **Ce que la CI fait du code de Linux et d'Android.** Linux : le code est compilé, passé au linter et essayé par la tâche Linux de la CI (`build`, sur `ubuntu-latest`), non mesuré. Android : écrit derrière sa cible, **ni compilé ni essayé par la CI** aujourd'hui (l'étape `mobile-targets` ne compile pour `aarch64-linux-android` que les crates du socle, et `t3dd_frame` est de la couche 1) ; le chemin commun à Linux et à Android (`target_os = "linux"` ou `"android"`) est compilé sous Linux. **Remplace** « compilé et ses essais passés par la CI (qui tourne sous Linux) ». | §3.16 |
| 163 | (**précise** le point 137 (d) ; m19) **Qui lit `frame.history.step_times`.** Deux lecteurs : chaque piste (nœuds 1 et 10, dans les copies de son monde, au changement seulement) et le conducteur, dans sa copie des réglages globaux, mise à jour au retour du lot de service de la piste principale, gardée en un booléen. Éteint : un test de ce booléen par cycle. Allumé : une lecture d'horloge de plus en fin de cycle. | §3.5, §9 |
| 164 | (neuf ; m16) **`frame.run.stop_after_ticks` et `frame.run.stop_after_ms`** (§9, `frame-L6b` premier temps) : lus par le conducteur dans sa copie des réglages globaux ; `stop_after_ticks` non nul : au retour d'un lot de la piste principale, si ses pas joués l'atteignent, la boucle s'arrête comme par `ConductorStop` (tables fermées, appels tenus rendus, point 155 (e)) ; `stop_after_ms` non nul : une échéance de plus dans le calcul du sommeil, l'instant de démarrage plus la durée, puis le même arrêt. À 0 (le défaut), rien n'est lu au retour d'un lot ni ajouté au sommeil (le conducteur garde un booléen « un arrêt est demandé », changé avec la copie). | §3.5, §9 |
| 165 | (**précise** le point 116 et l'amendement 13 point 98 (k) ; M9) **Ce que `frame-L6b` ne fait pas, et où cela va.** `frame.clock_source.list` et `frame.clock.external_source` : `xr-L1` (P2), le premier lot qui offre une source réelle (`XrRuntime`) ; les sources d'audio (P6b) et de genlock, de code temporel et de PTP (P9c) s'y inscrivent ensuite ; `frame.output.redraw`, `frame.output.background_rate_hz` et `frame.background.sim` : `presentation-L2` (P2 : le rythme de la fenêtre et du lien d'affichage) ; `frame.pacing.vendor_sleep` : `basse-latence-L1` (P2) ; l'essai `aim_intent_dated_to_the_shown_step` : `exemple-L2` (P2 : la caméra lue au début de l'image, après `entrees-L2`) ; `frame.ui.*` et le sujet `frame.ui_over_budget` : le lot de P3b qui compte le temps de l'interface ; `frame.effects.*` : P6b ; `frame.fingerprint.every_ticks` et le rejeu des valeurs de pas : `frame-L7` ; `frame.late.blend_*` : `frame-presentation-tardive` (P2) ; **le retrait d'une piste par S2** (`close_track`, points 55 et 98 (k)) : le lot qui écrit la commande qui ferme un document ouvert dans une piste neuve (P3b, le premier éditeur qui ouvre plusieurs documents) ; aucune commande `frame.track.*` ne retire une piste. Le point 98 (k) se lit : « le retrait d'une piste par S2 s'écrit avec la commande qui le demande, dans le lot qui ferme un document ouvert dans une piste neuve (P3b) ». Chaque lot receveur porte la ligne dans son plan ; l'essai `frame_surface_has_a_lot_for_every_name` (point 167) lit cette liste. | §9, §14 |
| 166 | (**remplace**, dans le paragraphe d'ordre qui suit la table du §14, « `frame-L6` attend `frame-L2` à `frame-L5` ; `frame-L7` attend `frame-L6` » et « `frame-L9` attend `frame-L6` » ; m2, m11) « `frame-L6a` attend `levee-frame` ; `frame-L6b` attend `frame-L6a`, `frame-L3b` et `commandes-L14`, puis, pour son second temps, `frame-L4` et `frame-L5b` ; `frame-L7` attend `frame-L6b` (premier temps) » ; « `frame-L9` attend `frame-L6b` (premier temps) ». Et, après « Aucun fichier n'appartient à deux lots » : « sauf les fichiers de `frame-L6a` que `frame-L6b` reprend après sa fusion (`src/commands/**`, `src/settings/history.rs`, les deux fichiers d'essais de la surface, `docs/manual/frame.md`) ». | §14 |
| 167 | (**remplace** le point 139 ; M13, m16, et les essais des points 145 à 164) **Essais.** `frame-L6a` : `frame_commands_reachable` (les trois commandes), `frame_settings_declared` (sans `FrameLateSettings`), `blend_auto_follows_rate`, `status_says_role_group_and_state`, `status_board_allocates_nothing_once_warm`, `status_board_reads_only_touched_tracks` (essai de la crate, dans `src/commands/board.rs`, compté par un compteur sous `cfg(test)` : huit pistes, une qui joue : un enregistrement bâti, sept ni bâties ni comparées), `status_board_sees_every_change` (chaque champ changé par son chemin : lancement, retour, sommeil, réveil, pause, rechargement d'horloge, ajout et retrait, image ; `frame.status` le dit ; la garde de débogage active), `conductor_record_not_written_on_an_ordinary_cycle` (essai de la crate : une piste rentrée puis relancée, aucun enregistrement du conducteur écrit ; les sept compteurs avancent), `wait_centiles_read_by_the_command` (les centiles que calcule la commande égalent ceux de la fenêtre), `helper_count_outside_its_bounds_is_refused`, `sets_to_show_are_all_declared` (lit `SETTING_SETS` : chaque ensemble une fois). `frame-L6b`, premier temps : `pause_cuts_the_lot_at_its_step`, `pause_and_run_record_alike`, `group_pause_stops_at_common_step`, `asleep_track_pauses_where_awake_would`, `step_answers_after_its_steps` (dans chaque mode d'horloge), `pause_ends_a_step_short` (une piste seule ; puis un groupe, la pause sur la piste même qui tient le pas à pas : deux réponses, celle du pas à pas d'abord), `resume_ends_a_step_short`, `crossed_controls_on_a_group_answer_once_each` (pause sur le miroir, pause sur l'autorité pendant son lot : une réponse chacune, au même S ; pas à pas sur l'un, reprise sur l'autre au même cycle : une décision de la table, une réponse chacune), `third_control_on_a_track_is_refused`, `second_control_is_refused_while_one_holds`, `group_resume_runs_its_check_in_a_service_lot`, `group_step_runs_its_check`, `no_group_check_node_without_a_checked_group` (le graphe de service d'un jeu seul n'a pas de S0 ; la première piste d'une paire l'a), `a_failed_lot_ends_the_control`, `a_member_leaving_ends_its_receipts`, `a_stalled_control_ends` (lockstep sans image ; source extérieure perdue), `a_closed_table_answers_its_receipts_once`, `control_costs_nothing_without_a_call` (mille pas sans appel : aucune allocation ; `order` jamais lu, `finish` jamais lu, `control` jamais lu au retour d'un lot qui n'a pas fini par `Ended`, comptés sous `cfg(test)`), `held_answer_comes_from_node_1`, `history_records_each_step`, `history_read_sees_a_gap_never_a_silence`, `history_ring_follows_the_rate`, `history_read_follows_a_new_ring` (la cadence changée entre deux lectures : numéros continus, rien de tu), `history_read_limit_is_bounded`, `history_costs_no_allocation`, `quota_written_only_when_it_changes`, `wait_answers_when_its_tick_comes`, `wait_times_out_without_failing`, `wait_never_answers_false` (une émission placée entre la lecture et le compte de l'attente), `wait_rechecks_after_a_gap`, `waits_take_no_subscription_place`, `topics_cost_one_read_without_subscriber`, `paused_topic_carries_the_common_step` (et l'invocation de l'appel), `sets_to_run_have_their_readers`, `a_raised_job_cap_waits_for_the_ring`, `master_change_reorders_the_rings`, `timecode_source_is_a_time_base`, `run_stops_after_its_ticks_and_ms`, `waiter_made_from_its_settings` (`make_waiter` pour chaque méthode), `status_says_hold_and_asked_values` (point 137 (b), (d), (e)). Second temps : `idle_check_names_writers`, `image_history_records_d_and_alpha` (et `kind = image` avec `output`), `blend_follows_the_stage_copy`, `output_rate_follows_the_stage_copy`, `status_names_the_systems_keeping_awake`. **C-8 et C-9 à chaque temps** : `frame-L6b` étend `frame_commands_reachable` et `frame_settings_declared` (exceptions de fichier : les deux fichiers d'essais de `frame-L6a` où ils vivent) à ses commandes et réglages, à chaque temps ; et `frame_surface_has_a_lot_for_every_name` : chaque commande, réglage et sujet du §9 est déclaré par la crate ou nommé dans la table de renvoi du point 165 avec son lot. `family_quota_is_recorded_and_replayed` et `variable_step_is_recorded_and_replayed` sont à `frame-L7`. | §12, §14 |
| 168 | (**complète** le §9, « Codes d'erreur » ; points 154, 155, 159) **Codes neufs** : `frame.control_lot_failed` (un lot d'une piste tenue a échoué ; `details` : piste, pas et code de la faute, pas de pause de chaque piste) ; `frame.control_stalled` (la tenue n'a plus avancé pendant `frame.command.hold_stall_ms` ; `details` : par piste, son pas de pause et ce qu'elle attendait) ; `frame.control_group_changed` (une piste est sortie du groupe pendant la tenue) ; tous trois non `retryable`. `frame.control_in_progress` gagne `details.hold`. **Retiré** : `frame.wait_limit`. | §9 |
| 169 | (**précise** les points 121, 127, 128, 133 et le critère de `frame-L6b` ; M8) **Ce que paie chaque chemin, sans rien oublier.** Un pas sans commande : le test du booléen `played` (point 149) ; l'enregistrement d'historique (huit mots et le tampon : neuf écritures relâchées, une barrière de publication, deux écritures de publication) ; le compte des commandes appliquées, une écriture dans le lot ; deux lectures d'horloge si `step_times` ; une comparaison par famille de quota (point 158). Un pas avec commande : en plus, le test de l'`Option` `order`. Un lot : au retour, `control` lu seulement d'un lot `Ended` (point 150) ; une fin rendue seulement dans un lot sans pas (point 156). Un cycle du conducteur sans tenue ni fin à rendre : le test de deux comptes à zéro (tenues, fins), un OU par piste ou étage touché ; avec tableau, le point 146 (f), plus une barrière `SeqCst` par cycle qui a un sujet candidat et une lecture atomique par sujet candidat (point 161). Un cycle avec une tenue : au retour d'un lot d'une piste tenue, une comparaison et l'instant du dernier progrès ; au lancement, un minimum pour le plafond ; dans le sommeil, l'échéance du calage. Un lot de service : rien, sauf la première piste d'un groupe qui a un contrôle (un nœud S0 qui teste la raison). Un jeu sans groupe : rien pour les groupes. Personne qui lit l'historique : rien de plus. Un anneau réservé de nouveau (rare) : une poussée dans une file sans verrou et la libération de l'ancien sur le worker de S6. Le critère de fin de `frame-L6b` dit cette liste à la place de « un pas paie l'enregistrement d'historique (huit mots, deux barrières) et rien d'autre ». | §5, §6, §9 |

**Amendement 18 (2026-11-29, validé par DEC-233)** : les deux arrêts de l'auteur de `frame-L3b` à ses corrections du troisième tour, et les lignes qu'il touche hors du lot. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 170 | (arrêt de l'auteur de `frame-L3b`, 2026-11-29 ; **retire** le point 141 (c)) **La vidange des commandes envoyées garde son échange atomique.** La table des commandes est partagée avec chaque nœud lié au monde ; l'accès exclusif que le point 141 (c) supposait n'existe pas pendant un pas, et s'en passer demanderait un `unsafe`, que rien ne justifie ici. Coût gardé : un échange atomique non disputé par frontière. Écarté pour l'instant : un drapeau par monde qui éviterait l'échange quand rien n'a été envoyé ; `bench/frame-pipeline` dira s'il vaut d'être écrit. Lot : `frame-L3b` (rien à coder) | §3.7 |
| 171 | (même arrêt ; **précise** le point 141 (d)) **Le nombre de rechargements de l'horloge se lit** : `ConductorStatus::clock_reloads: u64`, augmenté une fois à chaque rechargement que le conducteur joue (jamais sur un pas ni sur un cycle sans rechargement : aucun coût par image). L'essai `a_pending_clock_value_put_back_reloads_nothing` attend que ce compte ne bouge pas : c'est ce qui dit « l'anneau reste le même ». `frame.status` le montre (champ `clock_reloads`, lot `frame-L6a`, une ligne de plus à ses retouches). Lot : `frame-L3b` (le compte et l'essai) | §4, §12 |
| 172 | (reprise de `develop` par `frame-L3b`, 2026-11-29 ; exception de fichiers) **La boucle de service sans piste de la façade donne à la passe ce qui reste du budget du lot** (`crates/t3dd_engine/src/service_only/mod.rs`) : comme le nœud S2 de la boucle, elle lit l'horloge une fois par lot et passe le temps restant ; ce que la passe ne commence pas avant la fin du lot attend le lot suivant. Écarté : ne pas lire l'horloge et laisser la passe dépasser la fin du lot (un hôte sans image n'a pas de pas à protéger, mais ses commandes attendraient). Les essais venus de `develop` qui ouvrent un pas (`crates/t3dd_ecs/tests/l5_world/commands.rs`, `tests/l2_cases/hooks.rs`) donnent le temps du pas par une aide commune. Lot : `frame-L3b`, ces seules lignes | §3.8 |

**Amendement 19 (2026-11-29, validé par DEC-233)** : les retouches de la conformité de l'amendement 17 (conforme après retouches : aucun bloquant, cinq majeurs, cinq mineurs) : la liste des ensembles que l'hôte lit, une pause pendant le contrôle d'un groupe, le calage, plus aucune barrière mémoire dans la boucle, un groupe arrêté à des pas différents. Lots : `frame-L6a`, `frame-L6b`. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 173 | (**précise** le point 147 ; M-A, m-b ; `core.md` amendement 25 point 35 (b)) **La façade lit `SETTING_SETS`, et ce que devient `CONDUCTOR_SETS`.** `frame-L6a` change aussi la façade de `t3dd_engine`. Dans `crates/t3dd_engine/src/settings/mod.rs`, la boucle qui inscrivait `t3dd_frame::settings::CONDUCTOR_SETS` sous le module `frame` inscrit `t3dd_frame::SETTING_SETS`, et l'import suit. Dans `crates/t3dd_engine/tests/l7a_host.rs`, `every_declared_set_inscribed_once` lit `t3dd_frame::SETTING_SETS`. C'est la retouche R12. **`CONDUCTOR_SETS` reste, mais n'est plus publique** (`pub(crate)`) : c'est la liste des ensembles que le conducteur lit à sa construction. Son essai `each_setting_takes_effect_when_the_conductor_is_made` la parcourt toujours, et rien hors de la crate ne la lit : une seule liste publique. `SETTING_SETS` contient chacun de ses ensembles, ce que vérifie `sets_to_show_are_all_declared`. Quand la façade fera tourner un conducteur (`core-L7b`), elle inscrira la table de `declare_sets_to_run`, et non `SETTING_SETS` (point 147). **L'essai de la liste de `declare_sets_to_run`** (« contenue dans la première ») se nomme `sets_to_run_are_among_sets_to_show` (`frame-L6b`, premier temps). Exceptions de fichiers de `frame-L6a` : ces deux fichiers, ces seules lignes. Si `core-L7b` tient l'un d'eux quand `frame-L6a` fusionne, le second des deux à fusionner garde la ligne de l'autre. | §9, §14 |
| 174 | (**précise** le point 154, case `Checking`, et le point 155 (a) ; M-B) **Une pause pendant le contrôle d'un groupe gagne.** Quand H = `Checking` (une reprise ou un pas à pas déjà accepté, dont le contrôle tourne dans le lot de service), une pause n'est plus répondue `unchanged`. La tenue note « pause demandée » et garde son reçu s'il vient d'un appel. Au retour du lot du contrôle, le groupe reste en pause, quel que soit le verdict. Le reçu de la reprise ou du pas à pas reçoit `failed`, `frame.control_superseded` (non `retryable`, `details` : l'invocation de la pause, nulle pour l'hôte). Le reçu de la pause reçoit `unchanged`, `{paused_at, members}`. Une pause de l'hôte pendant `Checking` fait de même, sans reçu. Pendant `Failing`, une pause d'un appel reste refusée `frame.control_in_progress`. Une pause de l'hôte n'y fait rien, puisque toutes les pistes vont s'arrêter. **Code neuf** (s'ajoute au point 168) : `frame.control_superseded` (une pause arrivée pendant le contrôle d'un groupe a gardé le groupe arrêté ; `details` : l'invocation de la pause). Essai : une case de plus à `crossed_controls_on_a_group_answer_once_each` (reprise d'une paire, pause pendant son contrôle : la paire reste en pause, deux réponses, une chacune). | §3.15, §9 |
| 175 | (**remplace** le point 155 (c) et, au point 160, la raison du défaut de `frame.command.hold_stall_ms` ; M-C) **Ne cale que ce qui n'avance plus, quel que soit le rythme.** Une piste tenue, chez elle et sans lot en vol, attend toujours une chose. **Son heure** (`Due::At`, en `realtime`, à toute échelle de temps) ne cale jamais : l'horloge la fera venir. **Une image** (`lockstep`, pas variable) cale seulement si aucun étage n'a d'image à venir : pas de maître, ou un maître sans passe prévue (arrêté, ou fenêtre cachée sans cadence de fond). **Un battement** (`external`) cale seulement si la source est dite perdue. **Une place de son anneau** ou la contre-pression calent seulement si aucune image n'est en vol ni à venir pour la libérer. Le délai `frame.command.hold_stall_ms` court à partir de l'instant où **toutes** les pistes de la tenue sont dans un cas qui cale. Il repart de zéro dès qu'une seule ne l'est plus : une image prévue de nouveau, une source retrouvée, un lot lancé. Au bout du délai, la tenue finit comme le disait le point 155 (c) (`frame.control_stalled`, mêmes `details`, puis le point 177). Une tenue au ralenti (`frame.time_scale` 0,001 : un pas toutes les 8,3 s à 120 Hz) ne cale donc jamais. Coût : seulement tant qu'une tenue existe, un test par piste tenue chez elle à chaque cycle, sur ce que `launch_steps` a déjà calculé (sa cause d'attente) ; rien sans tenue. **Raison du défaut, remplacée** : « le temps qu'une fenêtre peut rester cachée, ou une source perdue, avant qu'une commande abandonne ; il ne dépend d'aucune cadence ni de l'échelle de temps, puisque l'attente de l'heure ne cale jamais ; 5 000, dix fois moins que `job.wait_max_ms` (50 000), pour qu'un appelant par MCP l'apprenne dans le même appel ». Défaut, bornes (100 à 3 600 000 ms), sources, portée et prise d'effet inchangés. Essai : `a_slow_control_does_not_stall` (`frame.time_scale` 0,001, `hold_stall_ms` 100 : un pas à pas de deux pas finit à `until`, sans calage). | §3.15, §9 |
| 176 | (**remplace** le point 161 (a) ; **précise** les points 159 (« jamais faux ») et 169 ; M-D) **Aucune barrière dans la boucle : c'est l'attente qui demande une publication.** (a) **Le mot des demandes.** Le drapeau d'arrêt du conducteur (`ConductorStop`) devient un mot de demandes, avec deux bits : arrêter, publier l'état. Il est lu une fois par cycle, au début de `cycle_with`, et la boucle de la conduite propre (`cycles`) lit ce que le cycle a lu, au lieu de relire le drapeau. (b) **Ce que fait une attente.** Inscrite, son condition fausse (`commandes.md` amendement 41 point 1), elle pose le bit « publier l'état » (`fetch_or`, `Release`) et réveille le conducteur (`WakeHandle`). Les deux lui sont donnés par l'état publié de la boucle : `StatusReader` porte une poignée de demande, partagée par `Arc`. (c) **Ce que fait la boucle.** Le cycle qui trouve le bit le retire. En fin de cycle, après les enregistrements du tableau, il émet le sujet neuf `frame.state_published {cycle}` (une lecture atomique, puis un enregistrement poussé, comme tout sujet). Ce sujet est émis **seulement à la demande**, jamais autrement. (d) **Pourquoi c'est juste.** La pose du bit suit, dans l'attente, son compte parmi les lecteurs des sujets. La lecture du mot par le conducteur (`Acquire`) voit donc ce compte. L'émission de `frame.state_published` part donc. Tous les enregistrements du tableau écrits avant elle sont visibles de l'attente qui reçoit l'événement (la chaîne file, tri, point d'entrée). L'attente rejuge alors la condition sur le tableau, et une transition manquée pendant l'inscription est vue au cycle suivant, jamais au délai. Si le conducteur dort, le réveil lui fait faire ce cycle. Une boucle arrêtée ne change rien, et la relecture au délai suffit. (e) **Ce que cela coûte.** Personne n'attend : rien sur une conduite propre (la seule lecture du mot était déjà faite pour l'arrêt). Sur une conduite par l'hôte, une lecture d'un mot qu'aucun pas n'écrit, sans barrière, par cycle. Aucune barrière, aucun compte de lecteurs lu en plus, aucun sujet émis en plus. Quelqu'un attend : par `frame.wait` qui n'est pas vrai tout de suite, un `fetch_or` et un réveil côté point d'entrée, hors de toute frame. Côté boucle, au plus un cycle de plus si elle dormait, et une émission. Les sujets ordinaires gardent leur coût (point 161 : une lecture atomique par sujet candidat). **Retire** la barrière `SeqCst` du point 161 (a), et au point 159 « La boucle n'en paie que la barrière du point 161, qu'elle paie pour tout lecteur ». (f) **Sujet neuf** (§9, « Sujets ») : `frame.state_published {cycle}`, déclaré par `frame-L6b` (premier temps) avec son émission. La condition de `frame.wait` le suit en plus de son sujet : deux sujets par attente, au plus. **Écarté** : la barrière par cycle (son coût sur presque chaque cycle, sans personne qui attende, PIL-10, DEC-080) ; lire à chaque cycle le compte des lecteurs des sujets attendus (trois lectures par cycle, quand personne n'attend). Essais : `wait_never_answers_false` (l'émission placée entre la lecture et le compte : la réponse vient au cycle suivant, pas au délai), `waits_cost_the_loop_nothing_without_a_waiter` (mille cycles sans attente : aucun `frame.state_published`, aucun compte de lecteurs lu hors des sujets candidats). | §3.5, §3.10, §5, §9 |
| 177 | (**remplace**, au §3.15, « Les pistes d'un groupe en pause sont donc toujours au même pas » ; **précise** les points 154 et 155 ; M-E) **Un groupe arrêté à des pas différents se réaligne avant de rejouer.** Remplacer la phrase par : « Les pistes d'un groupe mises en pause par une commande sont au même pas. Après une fin en échec, un calage, ou une pause sur faute hors de toute tenue, elles peuvent ne pas l'être. `frame.status` le dit (`aligned: false`, et le pas de chaque piste), et le prochain pas à pas ou la prochaine reprise du groupe commence par les réaligner. » **La règle** : un `frame.step`, un `frame.idle.check` ou un `frame.resume` sur un groupe dont les pistes en pause ne sont pas au même pas pose d'abord la tenue `Stopping { at: S }`, S étant le plus grand des pas de pause. Les pistes en retard jouent jusqu'à S, à leur heure, y compris une piste en pause sur faute, qui repart. Ensuite seulement viennent le contrôle du groupe (pour une paire, `may_resume` compare des mondes au même pas) puis l'ordre : `until = S + n` pour un pas à pas, la reprise au pas S. Si le réalignement échoue (nouvelle faute, calage), l'ordre finit par ce code (`frame.control_lot_failed`, `frame.control_stalled`), et le groupe reste désaligné. Le suivant réessaie, et rien ne bloque une fois la cause partie. **Cases de la table du point 154**, groupe désaligné et sans tenue : pause : `unchanged`, `{members: [{track, paused_at}], aligned: false}` ; pas à pas, vérification, reprise : réalignement, puis l'ordre ; la réponse dit `realigned_from` (les pas de départ). Coût : rien sans groupe ; rien pour un groupe aligné (le test « alignés ? » n'est fait qu'au jugement d'un ordre). Essai : `misaligned_group_is_realigned_before_it_resumes` (une paire calée en marche liée, fenêtre cachée : désalignée ; la fenêtre revient ; `frame.resume` réaligne, passe le contrôle, reprend, une réponse). | §3.15, §9, §12 |
| 178 | (**précise** les points 146 (a) et (c) ; m-d) **La marque, et les compteurs du cycle.** Une marque est `BitSet::insert` sous la capacité réservée à l'ajout de la piste ou de l'étage : un test de capacité bien prédit, puis la lecture et l'écriture du mot. Elle ne fait jamais grandir l'ensemble dans un cycle, et la garde de débogage vérifie qu'aucune marque ne dépasse la capacité. Lire « un test prédit et un OU dans un mot » au lieu de « un OU dans un mot, sans branchement ». Au (c), lire « des compteurs qui montent, sauf `in_flight`, un nombre du moment, et deux instants » au lieu de « des compteurs qui ne font que monter, et deux instants ». | §5 |
| 179 | (**précise** le point 169, ligne « Un cycle du conducteur » ; m-a, et points 175, 176) **Ce que paie un cycle, complété.** Ajouter : le test du booléen `step_times` (point 163) ; le test du booléen « un arrêt est demandé » (point 164), fait au retour de chaque lot de la piste principale et dans le calcul du sommeil ; la lecture du mot des demandes (point 176), déjà faite pour l'arrêt dans une conduite propre ; et, tant qu'une tenue existe, le test de calage par piste tenue chez elle (point 175). Retirer : la barrière `SeqCst` par cycle qui a un sujet candidat. | §5, §9 |
| 180 | (**précise** le point 166 ; m-c, côté `t3dd_frame`) **Ordre des fichiers partagés.** `src/settings/history.rs` : `frame-presentation-tardive` (chemin de la fenêtre, DEC-258) le prend d'abord, et `frame-L6b` ne part qu'après sa fusion. Si `frame-presentation-tardive` n'est pas parti quand `frame-L6b` est prêt, il attend la fusion du premier temps de `frame-L6b`. `src/service/template.rs` : le premier parti de `core-L6` et de `frame-L6b` le tient, et l'autre ne part qu'après sa fusion. | §14 |
| 181 | (**complète** le point 167 ; points 173 à 177) **Essais ajoutés à `frame-L6b`, premier temps** : `sets_to_run_are_among_sets_to_show`, `a_slow_control_does_not_stall`, `waits_cost_the_loop_nothing_without_a_waiter`, `misaligned_group_is_realigned_before_it_resumes`, et la case « pause pendant le contrôle » de `crossed_controls_on_a_group_answer_once_each`. | §12, §14 |

**Amendement 20 (2026-11-29, validé par DEC-233)** : ce que la reprise de l'hôte des modules demande à ce design (`core.md` amendement 25 points 68 à 84 ; il reprend l'amendement 16) : aucun champ de plus dans les graphes compilés, une compilation sans l'ordonnanceur en main, la place du nœud des modules dans le graphe de service de la piste principale, la règle de P1 pour les autres pistes. **Conformité du 2026-11-29 : non conforme** (`core.md` amendement 25 point 115) : retouches chez un architecte. Le statut et le bloc « Validation » ne changent pas. **Retouches versées le 2026-11-29 : points 186 à 188.** **Points 189 et 190 versés le 2026-11-29.** **Point 191 versé le 2026-11-29.** **Points 192 et 193 versés le 2026-11-29.** **Points 194 à 204 versés le 2026-11-30** (la fusion de `frame-L3b` : ce que le code fusionné fait, là où le texte ne le disait pas).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 182 | (B1, M9 ; **retire** le point 143) `CompiledTrackGraphs` ne gagne aucun champ : la génération que porte un lot est posée sur l'hôte par la façade (`core.md` amendement 25 point 68) | §3.8 |
| 183 | (M6) **Compiler sans l'ordonnanceur en main** : `StepTemplate::compile_with(self, compiler: &GraphCompiler, …)` et `ServiceTemplate::compile_with(self, compiler: &GraphCompiler)`, qui lisent sur `GraphCompiler` ce qu'elles lisaient sur `Scheduler` (les places des participants, l'horloge) et compilent par lui (`ordonnanceur.md` amendement 30 point 4). Les `compile(self, scheduler: &Scheduler, …)` existants deviennent `compile_with(&scheduler.graph_compiler(), …)` : aucun appelant ne change. `OwnedStepTarget` est la forme possédée de `StepTarget` (types gelés, règles, mode d'autorité), que garde la façade et que le travail de compilation reçoit. Coût : aucun hors de la compilation. Essai : `compile_with_gives_the_graph_compile_gives`. Lot : `core-L6`, exceptions de `core.md` amendement 25 point 84 | §3.7, §3.8, §4 |
| 184 | (B2, m8 ; **précise** le point 142) Dans le graphe de la piste principale, le nœud S3 est placé **dès qu'un hôte existe** (`core.md` amendement 25 point 70). La place du nœud S4 est `BeforeTrim`, après S3 ; elle est **écrite en P1 par `scene-L4`** (« projection, chargement, nœud S4 »), et non en P3 | §3.8 |
| 185 | (M12 ; **remplace** le point 144) la règle de P1 est `core.md` amendement 25 point 74 : aucun système de module dans le graphe de pas d'une piste qui n'est pas la principale, et ni S3 ni le vidage des modules dans son graphe de service | §3.8 |
| 186 | (B1 (b) à (d)) **Le conducteur dit chaque graphe de pas qu'il installe** : `ServiceSource::step_graph_installed(&mut self, track: TrackId)`, une méthode au corps vide par défaut (aucun appelant ne change). Elle est appelée quand un graphe porté par un lot est installé à son retour, et quand un graphe gardé pour un mode d'autorité est réinstallé. Coût : un appel par installation. Lot : `core-L6`, exception sur `crates/t3dd_frame/src/conductor/service.rs` (la méthode) et `conductor/cycle.rs` (ses deux appels). Essai : `installed_step_graphs_are_told` | §3.8, §4 |
| 187 | (Mc ; **remplace** dans le point 183 « `StepTemplate::compile_with` ») la forme est `StepGraph::compile_with(self, compiler: &GraphCompiler, hook: Option<(TrackId, &mut dyn TrackHook)>)` ; `compile(self, scheduler, hook)` devient `compile_with(&scheduler.graph_compiler(), hook)`. `OwnedStepTarget` et `OwnedStepSettings` (`core.md` amendement 25 point 118) s'exportent par `step/mod.rs` ; `StepTarget::of_owned(&OwnedStepTarget) -> StepTarget<'_>` les prête. Essai : `compile_with_gives_the_graph_compile_gives` | §4 |
| 188 | (Mk ; **remplace** dans le point 184 l'ordre par les appels) `ServicePlace::BeforeTrim(rank: u8)` : `core.md` amendement 25 point 125 | §3.8 |
| 189 | (majeur 3 de la seconde relecture de l'hôte ; **précise** le point 187) `OwnedStepTarget::types` est un `Arc<FrozenTypes>` et `OwnedStepSettings::index` un `Arc<DeclIndex>` (`core.md` amendement 25 point 148). `StepTarget::of_owned` prête `&*types` et `&*index` | §4 |
| 190 | (mineur 3 de la seconde relecture de l'hôte) Le code `frame.hook_needs_owned_check` entre au §9. Il refuse de poser un crochet de piste sur la piste principale d'un hôte qui a des modules, jusqu'à `frame-L9`. Lot : `core-L7b` (la façade le rend) | §9 |
| 191 | (`frame.md`, précision) **`ExternalClockSource::run` reçoit `&DedicatedContext`** (`ordonnanceur.md` amendement 30 point 19) : `fn run(&mut self, out: &mut SpscRing<ExternalTick>, wake: &WakeHandle, stop: &DedicatedContext)`. L'enveloppe `StopToken` de `t3dd_frame` (`src/clock_source/mod.rs`) est retirée. La phrase « `StopToken` enveloppe le `DedicatedContext` de l'ordonnanceur (`should_stop`) » de l'amendement 8, ligne 7, est remplacée par un renvoi à cette ligne. La source d'essai (`tests/l2_common/source.rs`) suit. Coût : nul, la même lecture atomique. Lot : `frame-jeton-arret`, hors du chemin de la fenêtre ; rien n'en dépend. | `frame.md` §4 ; §15 |
| 192 | (écart 4 de `frame-L6a` ; **précise** le point 146 (d)) **Un attendeur écrit hors de `t3dd_frame` tient sa propre fenêtre de retards.** `LatenessWindow` devient publique, exportée par `t3dd_frame::conductor`, avec `new(window: NonZeroUsize)`, `outcome(&mut self, after: Nanos, deadline: Option<Nanos>) -> WakeCause`, `record(&mut self, late_ns: u64)` et `reader(&self, method: WaitMethod) -> LatenessReader`, tous `#[inline]` comme aujourd'hui. Un attendeur extérieur la crée à sa naissance, avec la taille lue à `frame.wait.precision_window`. Il appelle `outcome` au retour de chaque attente, et rend `reader(…)` dans `lateness()`. `LatenessReader` garde ses méthodes internes : seul le tableau le lit. Aucun générique ; rien de plus par cycle, ce sont les appels que font déjà les trois attendeurs de la crate. Lot : `frame-L6a`, dans ses retouches (`src/conductor/waiter.rs`, `src/conductor/mod.rs`). S'il a fusionné avant, c'est `presentation-L1`, par exception sur ces deux fichiers. Essai : `an_outside_waiter_feeds_the_board` (un attendeur d'essai écrit dans `tests/`) | §3.6, §4 |
| 193 | (écart 3 de `frame-L6a` ; **précise** le point 173) **`CONDUCTOR_SETS` reste, interne à la crate et seulement dans la construction des essais (`#[cfg(test)]`).** C'est le sous-ensemble que l'essai `each_setting_takes_effect_when_the_conductor_is_made` parcourt, et rien hors des essais ne la lit. Ce n'est pas un doublon de la liste publique : `sets_to_show_are_all_declared` vérifie que chacun de ses ensembles est dans `SETTING_SETS`. **Écarté** : faire lire `SETTING_SETS` à cet essai, qui éprouverait alors des ensembles que le conducteur ne lit pas à sa construction | §9, §14 |
| 194 | (fusion de `frame-L3b`, conformité finale, écart mineur 1 ; **corrige** la fin du point 64) La phrase « `src/clock/**` ne change pas » se lit : **`src/clock/**` ne change pas, sauf les appelants de `FrameSettings::track_clock` dans les essais de `crates/t3dd_frame/src/clock/track_clock.rs` (le point 110 (e) retire `FrameSettings::clock_settings`) et ses commentaires.** Les exceptions de fichiers du lot que le plan et les points 64, 90, 110 et 172 ne nommaient pas, chacune suite obligée d'un point ou retrait de numéros de point, aucune n'appartenant à un autre lot : `crates/t3dd_frame/tests/l1_allocation.rs`, `l1_catchup.rs` et `l1_tracks.rs` (les appelants des accès retirés au point 110 (e), des commentaires) ; `crates/t3dd_frame/tests/l2_common/mod.rs` (`Rig::sim_mut`, `Rig::settle_with`, `cycle_with` rendue publique, et `first_step_time` pour le point 172) ; `crates/t3dd_frame/tests/l2_cases/lots.rs` (l'essai `a_paused_lockstep_track_does_not_pace_its_master` du point 141 (d) et la fermeture `set_paused` qu'il emploie) ; `crates/t3dd_settings/tests/commands_service.rs` (l'essai `the_next_lot_releases_the_waits_a_lot_said` et des commentaires) ; `crates/t3dd_ecs/src/spatial/calibrate.rs` (des commentaires seuls, dont la mention d'un nom de lot retirée). Lot : `frame-L3b` | §3.3, §14 |
| 195 | (fusion de `frame-L3b`, écart mineur 3 ; **précise** le point 172) **Le nœud S2 lit l'horloge deux fois par lot de service principal quand l'hôte a des commandes globales (`MainSettings`)**, en deux endroits qui ne se remplacent pas : la première lecture donne au passage global ce qui reste du budget du lot après ce que S1 a pris, parce que `GlobalInput::budget` est une durée et non un instant (le changer changerait une signature publique de `t3dd_command`) ; la seconde, à la fin de S2, mesure `s2_ns` et `overran` après la passe, les naissances et la fermeture de la passe, que la première ne voit pas. Reprendre la première pour la mesure rendrait `s2_ns` faux. Une passe globale vide ne se sait pas d'avance (`t3dd_command` n'expose aucun « rien à faire »), elle lit donc l'horloge comme une autre. **Sans commandes globales (hôte sans `MainSettings`), une seule lecture**, celle de la mesure. Hors d'un pas, rien par image. La table « ce que paie chaque chemin » du lot le dit. Lot : `frame-L3b` | §3.8, §14 |
| 196 | (fusion de `frame-L3b` ; **précise** les points 59, 63, 90 (d) et 98 (f)) **La liaison d'un graphe de pas pose `BoundaryCommands` dans le monde de la piste, s'il le déclare, et le retire quand le graphe neuf ne joue pas de commandes** (`CompiledStep::bind` appelle la fonction privée `place_commands` de `crates/t3dd_frame/src/step/template.rs`) : l'ouverture de la frontière (`TrackBoundary::open`) prend là le registre et le lecteur, une seule source ; un graphe sans commandes ne laisse donc jamais l'ancien registre à un graphe qui n'en a plus, et la piste est refusée par `frame.track_without_commands`. Un monde qui ne déclare pas la ressource n'en reçoit ni n'en perd. **Une naissance qu'un lot n'a pas faite rend sa place** (`TrackTable::release`) : au retour du lot de service principal, une place réservée pour une naissance qui n'a pas donné de piste est libre de nouveau, et la naissance est refusée et comptée (`ConductorStatus::births_refused`) ; de même quand le port refuse le lot, où les places réservées pour ses naissances sont rendues et la naissance reprise au cycle suivant. Une naissance remise sans place, c'est-à-dire à un lot dont le nœud S2 ne fait aucune piste, est refusée par `frame.birth_outside_main_service` et comptée de même. Lot : `frame-L3b` | §3.6, §3.7, §3.8 |
| 197 | (fusion de `frame-L3b`, écart mineur 4 ; **précise** les points 75 et 80) **Le budget d'une famille a un défaut commun : `FAMILY_BUDGET_DEFAULT_PERMILLE`, 100 millièmes du pas nominal (un dixième du pas)**, dans `crates/t3dd_frame/src/family/mod.rs`. Il ne sert qu'à une clé `frame.family.<famille>.budget_permille` dont le module n'a rien donné : un module qui déclare une famille donne son propre défaut avec elle (`SystemFamily`, un `KeyDefault`), et celui-là passe d'abord. Bornes : `FAMILY_BUDGET_LEAST` (1) à `FAMILY_BUDGET_MOST` (1 000, le pas entier), réunies dans `FAMILY_BUDGET_PERMILLE`. Provenance déclarée par `FrameFamilyBudgets` : `to_measure:` des deux bancs qui mesurent le défaut de chaque module, `bench/pnj-…` (P6d) et `bench/physique-…` (P5), avec la raison du nombre dans le texte : un coût de calcul par pas se dit en part du pas, et dix familles sans défaut remplissent un pas au plus. Le préfixe de provenance n'en admet qu'un : `to_measure:` remplace `reasoning:`. Lot : `frame-L3b` | §9 |
| 198 | (fusion de `frame-L3b`, majeur 1 de la conformité finale ; **précise** le point 64 (« aucune allocation chez le conducteur ») et le point 115 (a) et (h)) **Le premier rechargement d'une horloge n'alloue rien, ni chez le conducteur ni à S2** : la liste `reloaded` du conducteur et celle de l'état principal (`MainServiceLoad::reloaded`) ont chacune la place de deux entrées par piste (`reloads_for(tracks)` = le nombre de pistes fois `CLOCK_RELOADS.len()` ; un étage n'est jamais rechargé et ne prend aucune place), et `MainServiceLoad::clock_waits` celle d'une entrée par piste. Elles sont réservées à la construction et à l'ajout d'une piste (`reserve_owners`, `MainServiceLoad::reserve_for`, qui prennent le nombre de pistes), dans `SpareOwnerLists` quand l'état est dehors (échangées au retour par `exchange_room`) ; **rien n'est réservé pendant un cycle** : une piste née reçoit sa place une seule fois, à son ajout, au retour du lot de sa naissance, avant le premier rechargement qui la touche. **Les deux listes `reloaded` changent de place au départ du lot principal** (échange, jamais un `splice`) ; S1 pousse d'abord cette liste, puis `entries`, qui ne reçoit plus rien du conducteur : le « rechargé » passe avant toute entrée, même celles qu'un refus a laissées. **Quand le lancement du lot principal est refusé, les deux listes reprennent leur place avant le retour de l'état principal** : le « rechargé » part au premier lot lancé, sans lot de plus (essai `a_reload_said_leaves_with_the_first_main_lot_launched_after_a_refusal`). `MainServiceLoad::reloaded` et `CLOCK_RELOADS` (`[FRAME_SLOTS, TRACK_CLOCK]`, « Fixed (structure) », qui remplace deux tableaux écrits à la main) sont internes à la crate (`pub(crate)`) : aucun nom public neuf. Essais : `ring_reloads_allocate_nothing_on_the_conductor` (`crates/t3dd_frame/tests/l3b_cases/clock.rs`) recharge à chaque tour l'anneau et l'horloge de chaque piste, compte chaque rechargement, le premier compris, et vérifie chaque tour ; `reloads_after_tracks_added_while_the_main_lot_is_out_allocate_nothing` ajoute des pistes pendant que le lot principal est dehors, jusqu'à faire grandir la table puis la remplir ; `the_waits_of_a_ring_reload_take_the_room_reserved` (essai interne, `src/service/tests.rs`) vérifie, sur l'état que fait un vrai conducteur, que la capacité de `clock_waits` ne change pas pendant le lot qui la remplit. **Ce dernier couvre la réservation faite à la construction du conducteur, pas celle refaite à l'ajout d'une piste**, qui est écrite et relue. Lot : `frame-L3b` | §3.6, §3.8, §6, §12 |
| 199 | (fusion de `frame-L3b`, écart mineur 2 ; **complète** le point 98 (i)) **Les noms publics du lot qui n'avaient pas leur place au §4**, tous sans générique (seulement des durées de vie dans `StepTarget<'a>` et `StepSettings<'a>`, et un `&dyn Fn`) : `MainServiceLoad::budget_reads: u64` (les relectures du budget du lot, pour `frame.status`) ; `ServiceLoad::born: Vec<BornTrack>`, `ServiceLoad::next_step_graph: Option<BoundGraph>`, `ServiceLoad::new_ring: Option<FrameRing>`, `ServiceLoad::clock_reload: Option<ClockReload>` ; `ServiceBundle::step_graph_refused: Option<FrameError>` (le champ que le point 101 (c) décrivait sans le nommer) ; `ClockReload` (copiable) et ses six champs `limits: CatchupLimits`, `substeps: u32`, `step: NanoDuration`, `facts: bool`, `ring: Option<(usize, RingOrder)>`, `done: bool` ; `TrackBoundary::open(&mut self, track: TrackId, world: &mut World, rate: Rate) -> Result<(), FrameError>`, `is_open(&self) -> bool`, `commands(&self) -> Option<&TrackCommands>`, `budget(&self) -> Option<BoundaryBudget>`, `play_limits(&self) -> Option<PlayLimits>`, et ses champs `steps: Box<dyn StepSink>` et `hook: Option<Box<dyn BoundaryHook>>` ; `BoundaryCommands` (type public, champs `pub(crate)`) ; `TrackTable::reserve(&mut self) -> Result<TrackId, FrameError>` et `TrackTable::release(&mut self, id: TrackId)` (le point 63 dit « réserver et rendre une place ») ; `CompiledTrackGraphs::is_empty(&self) -> bool` ; `TrackBirth::new(world: ReservedWorldId, types: FrozenTypes, rules: EcsRules, spec: TrackSpec, graphs: CompiledTrackGraphs) -> Self` et ses champs `world`, `types`, `rules`, `spec`, `name`, `scene`, `graphs`, `place`, `clock`, `refused` ; `BornTrack` et ses champs `place`, `spec`, `world`, `graphs`, `boundary` ; `FamilySteps::budget_permille(&self, name: &str) -> Option<u32>` ; les constantes `FAMILY_BUDGET_LEAST`, `FAMILY_BUDGET_MOST`, `FAMILY_BUDGET_DEFAULT_PERMILLE` (`src/family/mod.rs`) et `SERVICE_BUDGET_FRACTION_LEAST`, `SERVICE_BUDGET_FRACTION_MOST` (`src/settings/service.rs`) ; les ensembles `FrameServiceSettings` et `FrameFamilyBudgets` ; le champ public `StepTarget::settings: Option<StepSettings<'a>>` ; `SystemFamily` perd `Copy` (son défaut devient un `KeyDefault`) et reste `Clone`. **Trois champs que le point 98 (i) range dans `MainServiceLoad` sont dans `ServiceLoad`**, à juste titre puisqu'ils servent toute piste : `ServiceLoad::authority_waiting: Option<AuthorityCheck>`, `ServiceLoad::costs: Option<PropagationCosts>`, `ServiceLoad::costs_due: bool`. `MainServiceLoad::series` n'existe plus (point 101 (e)). Lot : `frame-L3b` | §4 |
| 200 | (fusion de `frame-L3b` ; **complète** les points 90 (d), 98 (g) et 98 (b)) **Les quatre codes neufs, rendus ainsi** : `frame.track_lot_out` (`FrameConductor::open_boundary` : le lot de la piste est dehors, en vol ; ce qui l'attend est réessayé quand il revient) ; `frame.track_without_commands` (`TrackBoundary::open` : le graphe de pas de la piste ne joue aucune commande, la frontière n'a pas de table à ouvrir) ; `frame.birth_outside_main_service` (une naissance remise à un lot qui n'est pas celui de la piste principale, sans sa place réservée, ou dont l'identité du monde est déjà prise) ; `frame.birth_without_graphs` (une naissance sans l'un de ses deux graphes compilés, de pas ou de service). **La raison de prise d'effet des neuf réglages d'horloge, telle que `src/settings/conductor.rs` la déclare** : `frame.time_scale`, `frame.sim.variable.min_step_fraction` et `frame.sim.variable.max_step_ticks` en `next_boundary` ; `frame.pipeline.max_pending_ticks`, `frame.sim.catchup_span_ms`, `frame.sim.max_ticks_per_job`, `frame.sim.max_backlog_ticks` et `frame.sim.backlog_lots` en `reload(resource("frame_slots"))`, raison « the ring of the track and its bounds of catching up are taken at its next lot of service » ; `frame.lockstep.substeps` en `reload(resource("track_clock"))`, raison « the steps per image are taken with a new anchor of the clock, at the next lot of service of the track ». **Ce que `frame.status` montrera à `frame-L6a`**, tenu aujourd'hui sans commande : de `ConductorStatus`, `births`, `births_refused`, `step_graphs_refused`, `clock_reloads_refused` et `clock_reloads` (compté une fois, quand le rechargement est fait) ; de `MainServiceLoad`, `overran`, `s2_ns` et `budget_reads`. Aucune commande neuve dans ce lot. Lot : `frame-L3b` | §9 |
| 201 | (fusion de `frame-L3b` ; **précise** le point 110 (j) et le point 115 (h)) **Les essais que le §12 donne à `frame-L3` sont à `frame-L3b`** : `service_graph_installed_between_lots` (`crates/t3dd_frame/tests/l3b_cases/birth.rs`) et `boundary_budget_follows_settings_version` (`tests/l3b_cases/boundary.rs`) ; `hooks_cost_nothing_when_empty` est aux lots `frame-L2` (`tests/l2_cases/hooks.rs`) et `frame-L3b` (`tests/l3b_cases/boundary.rs`) : deux essais de même nom, de contenus différents, que le rapport ne confond pas ; de même `reads_over_budget_wait_next_step` est à `t3dd_command` (`crates/t3dd_command/src/tests/lot.rs`) et à `frame-L3b` (`tests/l3b_cases/boundary.rs`). **Essais neufs du lot** : `ring_reloads_allocate_nothing_on_the_conductor` ; `a_global_call_is_recorded_at_the_step_that_accepted_it` (le test du point 50, `tests/l3b_cases/global.rs`) ; `foundation_systems_lead_their_phase` (`tests/l3b_cases/foundation.rs`) ; `only_a_new_value_takes_back_what_was_said_reloaded` (`src/step/clock.rs`) ; `boundary_steps_cut_by_the_budget_allocate_nothing` (`src/step/tests.rs`) ; `a_refused_reload_waits_for_the_next_lot_of_service` (le refus du point 68, `tests/l3b_cases/clock.rs`) ; `master_moved_with_steps_out`, `a_reload_is_told_before_the_entries_of_the_facade` et `a_value_told_again_unchanged_keeps_its_reloaded` (même fichier) ; `a_paused_lockstep_track_does_not_pace_its_master` (`tests/l2_cases/lots.rs`, point 141 (d)). `each_setting_takes_effect_when_the_conductor_is_made` (`src/settings/conductor.rs`) garde les prises d'effet des réglages lus à la construction du conducteur ; `service_at_rest_allocates_nothing` (`src/service/tests.rs`) joue le lot avec `MainSettings` complet (passage global et sauvegardes). **L'installation de graphe refusée n'a pas d'essai** (point 110 (j)) : aucun fait ne la provoque ; son chemin est gardé par la lecture. `a_paused_track_rereads_its_settings_once` (point 93 (f)), `trim_nodes_plan_nothing_without_trim` (point 98 (d), à `frame-vidage`) et `family_budget_default_comes_from_its_module` (point 98 (k), à `core-L7b`) ne sont pas à ce lot. Lot : `frame-L3b` | §12 |
| 202 | (fusion de `frame-L3b` ; ligne qui manquait au tableau) **Ligne de `frame-L3b` au §14.** Contenu : la frontière de piste (nœuds 1 et 2 sur la part du stockage, crochet de frontière, `BoundaryDeadline`, un seul ordre de rangs des commandes des systèmes puis des surfaces), les naissances par le nœud S2 avec le paquet typé du service et les places de la table, les neuf réglages d'horloge lus piste par piste au changement seulement et leurs rechargements en attente, le budget du lot de service (`frame.service.budget_fraction`) et celui des familles (`frame.family.<famille>.budget_permille`), le mode d'autorité qui attend, les notes d'une série au journal. Fichiers possédés : `src/step/**` (sauf `close.rs`), `src/service/**`, `crates/t3dd_frame/tests/l3b_*.rs` ; exceptions : `src/conductor/lot.rs`, `service.rs`, `cycle.rs`, `config.rs`, `mod.rs`, `src/track/table.rs` (`reserve`, `release`), `src/family/mod.rs`, `src/family/quota.rs`, `src/settings/service.rs`, `src/settings/conductor.rs`, `src/settings/mod.rs`, `src/idle/decide.rs`, `crates/t3dd_engine/src/service_only/mod.rs`, et celles que le point 194 nomme ; hors de la crate, les seules lignes des points 92, 93, 98 (j), 101, 107, 110 et 115 (i) dans `t3dd_ecs`, `t3dd_command`, `t3dd_settings` et `t3dd_tasks`. Dépend de : `frame-L3` ; `commandes-L12` ; `ecs-L8a` ; `levee-ecs-b` ; `ecs-L7b` ; `reglages-defaut-par-cle` ; `commandes-reveil`. Essais : ceux des points 198 et 201, plus les essais nommés à la ligne de `frame-L3b` de `docs/plan/P1-lots.md` ; un pas où rien ne change, un lot de service sans graphe ni naissance et un premier rechargement d'horloge n'allouent rien chez le conducteur. Lot : `frame-L3b` | §14 |
| 203 | (fusion de `frame-L3b`) **La ligne `frame-L3` du §14 perd ce qui est passé à `frame-L3b`** : la frontière, les naissances, les réglages par piste et les essais que point 201 nomme (`service_graph_installed_between_lots`, `boundary_budget_follows_settings_version`, et `hooks_cost_nothing_when_empty` pour sa part de `frame-L3b`) ; elle garde le gabarit du pas, les familles, les nœuds de lot de service livrés et ses essais `l3_*`. Lot : `frame-L3b` | §14 |
| 204 | (fusion de `frame-L3b` ; **demande à** `frame-L6b`) **La table d'inscription des ensembles de `frame-L6b` (`declare_sets_to_run`) prend `FrameServiceSettings`, `FrameFamilyBudgets` et les cinq ensembles de l'horloge** (`FrameTimeSettings`, `FrameSimSettings`, `FramePipelineSettings`, `FrameVariableStepSettings`, `FrameLockstepSettings`), dont `frame-L3b` écrit les lecteurs (`src/step/clock.rs`, `src/settings/service.rs`) mais qu'aucun hôte n'inscrit encore : le lot ne fait aucune inscription d'ensembles (`declare_sets_to_*`). Lot : `frame-L6b`, à qui ce point s'adresse | §14 |

**Amendement 21 (2026-11-29, validé par DEC-233)** : ce que les quatre arrêts du troisième auteur de `frame-L4` sur le nœud qui publie font trancher (étude d'un architecte, relue par l'agent qui conduit) : la publication complète qui ouvre toute suite, les disparitions lues au journal, le saut sur place, la suite rompue réparée par le conducteur, la mémoire des emplacements libres (points 1 à 6) ; et ce que la seconde conformité courte de `frame-L4` demande (points 7 à 11) ; les retouches de sa propre conformité, versées le 2026-11-30 (points 12 à 23). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (arrêt 2 du troisième auteur de `frame-L4`, 2026-11-29 : une entité posée avant le premier pas et jamais bougée n'était jamais publiée ; **précise** le §3.9, le point 100 (c) et (d), le point 97 (b)) **Une vue tient l'état d'une piste par la suite de ses publications, et toute suite s'ouvre par une publication complète.** (a) **La règle, une pour tous les cas** : un consommateur (étage d'essai, interpolateur du processeur, carte graphique en P3) n'a d'une piste que ce que ses publications lui ont donné. Ce qui ne bouge pas, il l'a reçu une fois, par la publication complète qui ouvre sa suite ; chaque publication suivante lui donne ce qui a changé depuis la précédente : mouvements, entrées et sorties des ensembles, disparitions (point 2). Une suite rompue se reprend au point de la rupture, et par une publication complète quand ce point est « jamais » (point 4). La règle vaut au premier pas d'une piste, pour une piste née plus tard, pour un monde neuf ou remplacé (un monde neuf a des graphes neufs, donc un nœud 9 qui n'a jamais publié), pour un étage qui arrive après des pas joués (point 4) et après un trou du journal (point 2). Un monde chargé, ou une partie sauvegardée reprise, dans un monde qui tourne ne demande rien de plus : ce que le chargement crée, écrit ou détruit hors d'un pas est marqué à la version de la frontière, plus grande que la dernière publiée, et journalisé ; la publication suivante le donne. (b) **La publication complète.** Le curseur du pendant (`PublishFeed::published`) prend une valeur réservée, « jamais » (`u64::MAX`), à la construction du pendant et quand le nœud 1 la reçoit (point 4). Le plan du nœud 9 compare à « jamais » le curseur qu'il lit déjà, avant les versions des types. « Jamais » donne un parcours de toutes les lignes qui ont `GlobalPlacement`, sans filtre de changement, par une seconde requête que le nœud tient (les mêmes accès, aucun filtre), planifiée seulement là et coupée en parts comme l'autre. Une marque posée à la version 0 (une entité née avant le premier pas) y est vue. Le journal n'y est pas lu (point 2). Les bits « dans l'ensemble » sont posés, les bits d'entrée et de sortie ne le sont pas. Le saut s'efface comme d'ordinaire. Le nœud 10 marque le pas « complet » dans l'index des segments (un drapeau de `SlotStep`, écrit avec l'entrée), puis rend au curseur la version du plan. Une publication complète sans aucune ligne marque son pas quand même. (c) **Ce que fait le consommateur** : en appliquant un pas « complet », il remplace d'abord tout son état de la piste (ensembles, états gardés), puis prend les fiches ; chacune entre sans glisser d'un état ancien. `PublishedStep` porte le drapeau ; `CpuInterpolation::apply` le porte dans sa file, et `take` vide l'état au moment où ce pas s'applique. (d) **Ce que paie chaque chemin.** Un pas où rien ne bouge : rien de plus, la comparaison porte sur un mot déjà lu, avant tout emprunt. Une publication ordinaire : rien de plus, ni par ligne ni par publication. Une publication complète : un parcours de toutes les lignes placées, le coût d'une publication où tout a bougé (Q-W7 : 1,68 ms pour 10⁶ lignes sur 8 fils, sur la machine de mesure seulement), une fois par ouverture de suite. La seconde requête ne coûte hors de là que la mémoire de son plan. Aucune allocation en régime : les voies gardent leur capacité, une croissance au-delà du plus haut niveau est comptée (C-2). (e) **Écartés** : commencer les versions du monde à 1 (la base des pas d'une piste part de 0 et `open_step` veut un début au-dessus de la version du monde : un changement entre deux crates pour un cas que la publication complète couvre déjà ; le cas général des autres lecteurs est `ecs.md` amendement 31 point 44) ; republier tout à chaque saut d'un étage (point 4 ne republie que ce qui a changé pendant les pas sautés). (f) **Essais** : `a_row_born_before_the_first_step_is_published` (une entité posée à l'origine, sans rotation, avant le premier pas, jamais bougée : publiée au premier pas, plus jamais ensuite) ; `a_complete_step_replaces_the_state` (un consommateur qui tient une entité absente du pas complet ne la tient plus) ; `a_complete_publication_without_rows_still_marks_its_step` ; `publish_plans_nothing_when_nothing_moved` et `publish_allocates_nothing_once_warm` inchangés et passants. Les essais du nœud ne font plus naître leurs entités après un premier pas : la précaution de `world()` se retire. Lot : `frame-L4`, retouche du premier temps, dans ses fichiers (`src/publish/node.rs`, `src/publish/lanes.rs`, `src/interp/cpu.rs`) et dans l'exception déjà admise sur `src/ring/mod.rs` (le drapeau de `SlotStep`, un champ de la publication) | §3.6, §3.9, §4, §12 |
| 2 | (arrêt 3 ; **précise** le §3.9, les drapeaux d'apparition et de disparition, et le point 100 (a) et (c)) **Ce qui disparaît se dit, lu au journal de structure ; ce qui apparaît se reconnaît.** (a) Quand le plan du nœud 9 a du travail et que le curseur n'est pas « jamais », il lit le journal de structure après le curseur (`StorageShare::log_since`). Il écrit dans une voie de tête du pendant, avant toute part, deux tampons à capacité gardée, un par famille de voies : une fiche de disparition (`VANISHED`, l'indice de l'entité, le reste à zéro et jamais lu) pour chaque destruction et chaque retrait de `GlobalPlacement` ; une fiche de sortie (`LATE_OUT` ou `CPU_OUT`, de même forme) pour chaque retrait du composant `LatePresented` ou `CpuInterpolated`. Une disparition va dans les deux familles, une sortie dans celle des ensembles. Le nœud 10 échange la voie de tête la première : dans un pas, la disparition d'un indice précède toujours la fiche de son nouvel occupant. Le journal ne dit pas si une entité détruite avait un placement : un consommateur ignore la disparition d'un indice qu'il ne tient pas (ce que fait déjà `CpuInterpolation::take`). Une fiche redite par une reprise (point 4) est un état, pas un événement : sans effet pour une vue qui l'avait. (b) **Un trou du journal** (`LogRead::gap` : le curseur est plus ancien que la fenêtre gardée, ce que la borne `ecs.log.max_bytes` peut causer sous une destruction de masse ; la fenêtre par défaut, deux fois `frame.sim.max_backlog_ticks`, couvre un lot sous `PublishPolicy::LastOfLot`) fait de cette publication une publication complète (point 1) : rien n'est perdu, rien n'est deviné. (c) **L'apparition n'est pas posée par la publication** : une fiche d'un indice que le consommateur ne tient pas est une entrée, qui ne glisse d'aucun état ancien ; le bit `APPEARED` reste réservé au format. Le dire par le journal coûterait une recherche par ligne publiée. (d) **Ce que paie chaque chemin.** Un pas où rien ne bouge : rien, le journal ne se lit qu'après le test des versions (une destruction ou un retrait avance déjà la version du type, et c'est par elle que le plan voit qu'il y a à dire). Une publication ordinaire : par publication, un emprunt partagé du journal et la lecture de sa tête ; rien par ligne. Une destruction ou un retrait : une fiche de 64 octets (deux pour une disparition), écrite par le plan sur un worker, jamais chez le conducteur. Aucune allocation en régime. (e) Le nœud 9 lit le journal comme les réactions de la phase `react` : après 8b, dernier nœud qui l'écrit dans le pas, et avant le nœud 10. (f) **Écartés** : un crochet sur chaque destruction (un coût sur le chemin de la destruction, quand le journal existe déjà) ; la marque d'ajout de `GlobalPlacement` pour poser `APPEARED` (une lecture de plus par ligne publiée). (g) **Essais** : `publish_says_destroyed_rows_once`, `publish_says_a_set_left_by_removal`, `a_vanished_index_comes_before_its_new_owner`, `a_log_gap_makes_the_publication_complete`, `a_publication_without_removal_writes_no_front_record`, `cpu_interpolation_drops_a_vanished_entity`. Lot : `frame-L4`, retouche du premier temps (`src/publish/node.rs`, `src/publish/lanes.rs`, `src/interp/cpu.rs` s'il faut) | §3.9, §4, §12 |
| 3 | (arrêt 4 ; **précise** le §3.9, « le saut voulu se lit par le bit de téléportation ») **Un saut est toujours publié, même sur place.** Rien ne change au nœud 9 : la propagation marque `GlobalPlacement` d'une ligne dont le bit de saut dit « a sauté », même si la valeur ne change pas (`ecs.md` amendement 31 point 43). La ligne est donc gardée par le filtre, publiée avec `TELEPORT`, et le bit s'efface dans le même parcours. Un saut sur place ne se voit pas (la fiche redit l'état), et le mouvement suivant de l'entité n'est plus pris pour un saut. Coût pour la publication : une fiche par saut, rien d'autre. **Écartés** : ajouter `Placement` au filtre du nœud 9 (une marque de plus lue par ligne de chaque bloc changé, et toute écriture de `Placement` réveillerait le plan) ; effacer le bit à la propagation quand rien ne change (la propagation écrirait un type de plus). Essai côté publication : `a_jump_in_place_is_published_once`, écrit par celui de `frame-L4` (second temps) et d'`ecs-L7c` qui fusionne en second | §3.9 |
| 4 | (arrêt 2, la question entière ; **précise** point 1, le §3.16 point 5 et l'amendement 9 points 28 et 31) **Le conducteur répare une suite rompue ; le nœud 1 remet le curseur.** (a) **Où la suite se rompt** : un étage qui s'ajoute (avant `run`, ou par la commande de S2 en P2) n'a rien reçu ; un étage qui saute des emplacements (point 31 : il ne prend que le plus récent, les plus anciens sont libérés sans être lus) ou dont l'emplacement est repris par un lot de pas (point 28) perd les fiches de ces pas. Ces trois gestes sont ceux du conducteur : il voit chaque rupture sans qu'un étage la lui dise. (b) **Ce que porte un emplacement** : le nœud 10 y écrit, au premier pas qui publie, le curseur d'après lequel il publie (`after`), et à chaque pas qui publie la version publiée (`through`) ; deux mots de `SlotPublication`, écrits seulement par un pas qui publie. (c) **Ce que le conducteur tient par piste** : une reprise en attente (un curseur facultatif) et le dernier `through` revenu avec un lot de pas. Un étage ajouté pose la reprise à « jamais » pour chaque piste qu'il montre. Un emplacement sauté ou repris qui avait publié la pose au plus ancien de sa valeur et de son `after`, par `PublishCursor::older`, où « jamais » est plus ancien que toute version (amendement 21 point 15). L'installation d'un graphe de pas neuf pour le même monde (module allumé ou éteint, système ajouté, mode d'autorité changé), sans autre reprise en attente, la pose au dernier `through` : le pendant neuf, né « jamais », reprend où l'ancien s'est arrêté, sans publication complète. (d) **Le passage** : le lot de pas suivant de la piste porte la reprise (un champ de `TrackLot`) ; le nœud 1, au premier pas du lot, la pose dans le pendant si elle est là ; le nœud 9 publie alors tout ce qui a changé depuis, ou tout si « jamais ». Toutes les vues reçoivent la même publication ; les fiches redites sont des états, sans effet pour une vue qui les avait. Une reprise après un saut ne coûte que les lignes changées pendant les pas sautés ; la vue qui a sauté les montre une image plus tard, comme une publication manquante (§3.9). (e) **Une piste qui ne joue pas** : une piste endormie dont la reprise est « jamais » est réveillée comme pour une entrée (§3.10 ; le temps du jeu ne change pas, point 96 (a)) ; une piste en pause garde sa reprise jusqu'à son pas suivant (reprise ou pas à pas), et un étage ajouté pendant la pause ne la montre qu'alors. (f) **Ce que paie chaque chemin** : un lot ordinaire, un champ vide lu par le nœud 1 ; un cycle du conducteur, rien ; un saut d'étage, la comparaison de deux entiers ; une installation de graphe, une écriture. Aucune allocation, aucun verrou : tout passe par l'entrée possédée du lot. (g) **Écartés** : appliquer dans l'image les emplacements sautés (l'étage tiendrait plusieurs emplacements, contre le point 31) ; un contrôle de continuité chez chaque vue et une route de demande depuis l'image (le conducteur sait déjà) ; une table de la dernière fiche de chaque entité tenue par le nœud 10 (un coût par ligne publiée). (h) **Essais** : `a_stage_added_late_receives_the_still_rows`, `a_skipping_stage_gets_what_it_skipped`, `a_taken_back_slot_is_published_again`, `a_new_step_graph_publishes_no_complete_state`, `an_asleep_track_wakes_for_a_new_stage`, `an_ordinary_lot_carries_no_resume`. Lot neuf **`frame-suite-publication`**, après la fusion de `frame-L3b` et de `frame-L4`, hors du chemin de la première fenêtre (un seul étage, qui ne saute jamais : d'ici là, un graphe neuf publie complet, juste, une fois) | §3.6, §3.9, §3.16, §4, §12 |
| 5 | (arrêt 1 ; **précise** le §3.8, nœud S5, et l'amendement 12 point 70 (b)) **Les emplacements libres d'une piste se vident au lot de service, jamais chez le conducteur.** (a) **Quand** : seulement si la demande du lot de service porte le vidage, pour une portée qui couvre les tampons (`TrimScope::Buffers`, `All`, `Allocator`), et là où la mémoire rendue revient au système (le fait `memory.returns_to_system`, la règle de `World::trim`) ; sinon aucun emplacement ne part. (b) **Comment ils voyagent** : l'anneau tient deux listes, réservées pour sa taille effective là où il naît et grandit (`FrameRing::new`, `grow_to`), hors de la frame : ses emplacements libres, et celle du lot de service. Au lancement d'un lot de service qui vide, le conducteur passe tous les emplacements libres de la piste dans la liste du lot (`Vec::append`, sans allocation) ; pendant ce lot la piste ne joue aucun lot de pas (§3.8), et une image qui rend un emplacement le remet dans la liste des libres, réservée pour tous ; au retour du lot, le conducteur les remet de même. Aucune attente, aucun verrou, aucune mémoire rendue sur le fil du conducteur (comme l'anneau d'historique, point 128 (e)). (c) **Combien garder, une règle** : le nœud exclusif de S5 appelle sur chacun `FrameSlot::release_capacity_keeping(keep_permille)`, qui remplace `release_capacity(keep)` : chaque voie garde `keep_permille` millièmes de ce qu'elle tenait à son dernier lot (sa longueur avant d'être vidée, son besoin) et rend le reste. C'est ce que `TrimScope::Buffers` promet, « la capacité au-dessus du besoin » : un lot de la même taille n'alloue rien après le vidage. (d) **Le réglage**, au tableau du §9 : `frame.pipeline.trim_keep_permille` ; entier ; défaut 1 000 ; `machine = none` ; `reasoning:` un vidage rend ce qui dépasse le besoin du dernier lot de chaque emplacement, pour qu'un lot de la même taille n'alloue pas ensuite ; un projet qui veut tout rendre pour une piste mise de côté le baisse ; plage 0 à 1 000 ; unité ‰ ; sources projet, utilisateur ; author ; portée `track` ; prise d'effet `next_boundary`, lu par S5 au vidage suivant ; sans effet sur la simulation. Déclaré par le lot qui le lit. (e) **Ce que paie chaque chemin** : un pas, une image, un cycle du conducteur, rien ; un lot de service sans vidage, le test de la demande qu'il fait déjà ; un vidage, deux `append` chez le conducteur et, sur un worker, un `shrink_to` par voie des emplacements libres. Les cases de la sortie du nœud 9 et la voie de tête vivent dans le graphe de pas, que le vidage n'atteint pas : elles gardent leur plus haut niveau, au plus la plus grande part d'un pas pour une case et le plus de sorties d'une publication pour la voie de tête, et le rendent quand le graphe tombe. (f) **Écartés** : rendre la mémoire chez le conducteur (point 128 (e)) ; un nombre de fiches à garder (il ne suit pas la taille du monde) ; tout rendre par défaut (le lot suivant réallouerait). (g) **Essais** : `free_slots_are_trimmed_on_a_worker` (le fil qui rend la mémoire n'est jamais le conducteur), `a_trim_keeps_the_last_need` (après un vidage, un lot de la même taille n'alloue rien ; à 0 ‰, tout est rendu), `no_slot_moves_without_the_trim_request`, `no_slot_moves_where_memory_never_returns`. Lot : **`frame-vidage`**, qui tient déjà S5, après la fusion de `frame-L4` en plus de ses dépendances ; exceptions : `src/conductor/cycle.rs` (le passage au lancement et au retour), `src/ring/mod.rs` (la seconde liste, sa réserve), `src/publish/lanes.rs` (`release_capacity_keeping`), l'ensemble des réglages de l'anneau dans `src/settings/` | §3.8, §6, §9 |
| 6 | (corrections en place, suite de points 1 et 5) Dans le point 70, remplacer « `release_capacity` des emplacements à `frame-L4` » par « `release_capacity` des emplacements à `frame-vidage` (amendement 21 point 5) ». Dans le point 70, remplacer « (b) `frame-L3`, `frame-L3b`, `core-L6`, `frame-L4` » par « (b) `frame-L3`, `frame-L3b`, `core-L6`, `frame-vidage` ». Au §3.9, remplacer « Les entités immobiles ne coûtent rien. » par « Les entités immobiles ne coûtent rien, une fois reçues par la publication complète qui ouvre la suite (amendement 21 point 1). » | §3.9, §15 |
| 7 | (conformité courte n° 2 de `frame-L4`, mineur 4 ; **précise** le point 100 (b) et le §6) **Les cases de la publication suivent les workers de frame, pas la borne du réglage.** La sortie du nœud 9 a autant de cases que le fait `task.frame_workers` lu à l'assemblage du graphe de pas, hors de la frame. Elle n'en a plus `PUBLISH_THREADS_MOST` (4 096, la borne de `task.max_participants`) : au plus ce nombre de tâches tourne ensemble, donc une case de plus ne servirait jamais. Les parts valent min(`frame.publish.threads`, cases, blocs). Un changement du nombre de workers prend effet à l'assemblage suivant du graphe ; d'ici là, les parts sont bornées par les cases. **Poids** : une case de 128 octets par worker de frame et par graphe de pas (1 Kio à 8 workers, contre 512 Kio aujourd'hui), compté sous le compte `frame.publish`. Il se paie aussi quand le monde ne publie rien : c'est une réserve fixe, faite une fois. Les tampons des fiches naissent vides et ne grandissent qu'en publiant. Aucun nombre en dur : le compte vient d'un fait lu. Essai : `publish_cases_follow_the_frame_workers`. Lot : `frame-L4`, retouche du premier temps | §3.9, §6 |
| 8 | (mineur 10 ; **précise** le point 72 et le §9, `frame.status`) **Le compte des lignes cisaillées se lit par `frame.status`.** Le nœud 10 ajoute le compte de ses parts à un compteur de la piste porté par le `TrackLot`, seulement quand une part a compté (rien sur un pas sans ligne cisaillée). Le tableau d'état le prend au retour du lot, comme les autres compteurs de la piste. `frame.status` le montre par piste (`sheared_rows`, cumulé depuis la naissance de la piste). Le compte de l'emplacement (`SlotPublication::sheared_rows`) reste celui que lit le rendu (P3). Essai : `status_counts_sheared_rows`. Lots : `frame-L4` pour le compte rendu par la ronde ; `frame-L6b`, second temps, pour le reste et l'essai (amendement 21 point 17) | §3.9, §9 |
| 9 | (mineur 11 ; **corrige** le §9 selon le point 100 (e)) **La table des réglages du §9 se lit avec la portée `output` pour les neuf réglages d'un étage** : `frame.interpolation.mode`, `delay_window_ticks`, `delay_quantile_permille`, `delay_slew_fraction`, `starved_raise_fraction`, `extrapolate_max_ticks`, `delay_margin_fraction`, `frame.cadence.lock`, `frame.cadence.lock_tolerance_ppm`. Correction en place : dans chacune de ces neuf lignes du tableau des réglages du §9, et seulement là, remplacer la cellule de portée « `global` » par « `output` ». Le texte « `global` » revient dans d'autres lignes, donc il ne se remplace pas d'un seul coup dans le fichier | §9 |
| 10 | (mineur 7 ; **précise** le point 100 (d)) **Un monde sans copie de `frame.publish` est une faute de construction, jamais une valeur inventée.** Un monde reçoit tous les ensembles (point 100 (d)), donc ce cas ne vient que d'un monde mal construit. Le défaut de `frame.publish.threads` est dérivé de faits que le nœud 1 n'a pas : il ne peut pas le refaire. Règle : à sa première lecture, si la copie manque, le nœud 1 rend une faute nommée, `frame.publish_settings_missing` (nouveau code au §9). Le pas est abandonné comme tout pas en faute (crochet de fin, piste en pause, `frame.stage_failed` au journal) ; « lu » n'est jamais posé. La tolérance de cisaillement garde son défaut déclaré quand sa copie manque, car c'est une valeur fixe et non dérivée. Les essais donnent la copie au monde (l'aide de `tests/l2_common/settings.rs`). Essai : `a_world_without_publish_settings_fails_its_first_step`. Coût : aucun hors de la première lecture. Lot : `frame-L4`, retouche du premier temps | §3.7, §9 |
| 11 | (mineurs 5 et 6 ; **précise** le point 100 (b) et (c)) **Deux chemins d'erreur.** (a) **Un pas raté après le nœud 9** : la ronde de la sortie appartient à son pas. Quand le nœud 10 trouve des cases, il vérifie que la version planifiée est dans les versions de son pas : c'est une comparaison, seulement sur le chemin qui a des cases, rien sur un pas immobile. Sinon, il vide les cases (fiches jetées, capacité gardée), ne remet rien à l'emplacement et laisse `published` tel quel : les lignes du pas raté restent marquées au-dessus du curseur, et la publication suivante les redonne. Rien de plus n'est dit : la faute du pas l'est déjà (`frame.stage_failed`). Essai : `a_failed_step_hands_over_nothing`. (b) **La requête de la publication ne se construit pas** : seul « un type absent » (`UnknownType` : un monde sans placement ni ensemble d'affichage) donne « ce monde ne publie rien ». C'est dit une fois au journal, à l'assemblage (`frame.publish_absent`, nouveau code d'information au §9). Toute autre erreur est rendue par `Publication::of` et refuse l'assemblage du graphe avec son propre code. Essai : `publication_refuses_a_query_error`. Lot : `frame-L4`, retouche du premier temps | §3.7, §9 |
| 12 | (conformité de l'amendement 21, majeur A et mineur 5 ; **remplace** l'amendement 21 point 7) **Les cases de la publication suivent les places des participants, données par celui qui compile.** (a) **D'où vient le nombre** : celui qui compile le graphe de pas le donne au gabarit, `StepTemplate::publish_cases(n: NonZeroU32)`, avant `assemble`. Ce nombre est celui des places de participants de l'ordonnanceur qui jouera le graphe : `Scheduler::participant_slots`, ou la même lecture sur `GraphCompiler` quand `compile_with` existe (amendement 20 point 183). Ce n'est pas un fait ni un réglage : c'est l'ordonnanceur en place qui le dit. Il vaut au moins 1, car `NonZeroU32` le garantit par son type. Un gabarit qu'on n'a pas réglé fait une case. `StepGraph::compile` lit déjà ces places pour les voies des écrivains ; quand les cases sont moins nombreuses, il l'écrit une fois au journal, hors de la frame (`frame.publish_cases_short`, code neuf au §9, information) : la publication est alors coupée en moins de parts, jamais en silence. (b) **Les parts** valent min(`frame.publish.threads`, cases, blocs). Un ordonnanceur à 0 worker de frame (les essais de la crate, ou une machine d'un seul cœur où le graphe tourne sur le fil appelant) a au moins une place : la publication tourne, en une part. Un essai qui coupe en 5 parts règle 5 cases par `publish_cases`, sans ordonnanceur de 5 workers : c'est le cas de `publish_walks_each_block_once`, `publish_records_do_not_depend_on_threads` et `publish_runs_on_at_most_its_threads`. (c) **Poids** : une case de 128 octets par place et par graphe de pas, comptée sous le compte `frame.publish` par `MemoryAccount::block_taken` à la naissance du pendant et par `block_given_back` quand il tombe (`impl Drop` du pendant, `src/publish/node.rs`) ; `BlockOutput` n'a pas de compte à lui. Ce poids se paie même quand le monde ne publie rien : c'est une réserve fixe, faite une fois, hors de la frame. Les tampons des fiches naissent vides et ne grandissent qu'en publiant. (d) **Qui le donne en marche** : le chemin de compilation de l'hôte, par le lot qui écrit la façade (point 16) ; d'ici là, aucun monde de l'hôte ne publie (point 16). Essai : `publish_cases_follow_the_participant_places` (un gabarit réglé à n donne n cases ; un gabarit non réglé, une case ; moins de cases que de places, une note). Lot : `frame-L4`, retouche du premier temps (`src/step/template.rs`, dans son exception ; `src/publish/node.rs`) | §3.9, §4, §6, §9 |
| 13 | (conformité de l'amendement 21, majeur B et mineur 3 ; **précise** l'amendement 21 point 2 (a) et (d) ; **remplace** dans son (d) le coût d'une publication ordinaire) **La publication ne lit que les sorties du journal.** (a) Le plan du nœud 9 lit `StorageShare::removals_since(curseur)` (`ecs.md` amendement 31 point 45) au lieu de `log_since`. Il ne voit que les destructions et les retraits, jamais les créations, les ajouts ni les liens. Sans sortie depuis le curseur, il ne lit qu'un mot, sans emprunter le journal. (b) **Le vrai coût** : une publication ordinaire paie une lecture atomique, puis, s'il y a des sorties, une passe sur les seules sorties depuis le curseur, en série sur le fil du plan, avant que les parts partent. Une destruction écrit deux fiches de 64 octets, pour toute entité détruite du monde, placée ou non : le journal ne dit pas si elle avait un placement, et le rendu (P3) lira ces fiches comme `CpuInterpolation`, en ignorant un indice qu'il ne tient pas. Une naissance de masse ne coûte rien à la publication. (c) **Un emprunt du journal refusé** (`Busy`) est une faute de construction, rendue par le code `ecs.busy` : jamais un journal sauté, jamais une attente. (d) **Ce qui attend** : les disparitions (amendement 21 point 2) s'écrivent quand `ecs-journal-sorties` a fusionné, au second temps de `frame-L4`. Aucune lecture du journal entier n'est écrite d'ici là. Une vue garde une entité détruite jusque-là : cela ne se voit pas tant qu'un seul étage d'essai dessine. (e) Le banc `bench/frame-pipeline` (`frame-L8`) gagne le cas « naissance de masse » (10⁵ créations en un pas, puis 10⁵ destructions) : la publication du premier pas ne lit aucune sortie, celle du second lit 10⁵ sorties. Essais : `a_mass_birth_reads_no_removal`, `a_refused_log_borrow_is_a_fault`. Lot : `frame-L4`, second temps, après `ecs-journal-sorties` ; `frame-L8` pour le cas du banc | §3.9, §12 |
| 14 | (conformité de l'amendement 21, majeur C ; **précise** l'amendement 21 points 1 (b), 2 (a) et 11 (a)) **La ronde est celle du plan, pas celle des cases.** Dès que le plan a du travail (des fiches de tête, une publication complète, ou des parts), il ouvre la ronde avec au moins une case, même sans part, et note la version planifiée ; il ne pose plus le curseur lui-même. Le nœud 10, qui lit déjà le nombre de cases de la ronde, remet la voie de tête, puis les cases dans l'ordre des parts, marque le pas « complet » s'il l'est, et pose le curseur. Un monde dont toutes les lignes placées viennent d'être détruites (un niveau déchargé) remet donc chaque disparition. Un pas raté vide aussi la voie de tête : ses fiches sont jetées avec les cases, le curseur ne bouge pas, et la publication suivante redonne tout depuis lui. Coût : rien sur un pas immobile (aucune ronde) ; une case vide ouverte quand le plan a du travail sans part. Essais : `a_world_emptied_of_placed_rows_says_every_disappearance` (au second temps, avec le point 2), `a_complete_publication_without_rows_still_marks_its_step` (inchangé), `a_failed_step_hands_over_nothing` (la voie de tête comprise). Lot : `frame-L4`, retouche du premier temps pour la ronde ; la voie de tête au second temps, avec point 13 | §3.9 |
| 15 | (conformité de l'amendement 21, majeur D ; **précise** l'amendement 21 point 1 (b) ; **corrige** le point 4 (c)) **« Jamais » l'emporte toujours.** Le curseur de la publication est un type interne de la crate (`PublishCursor`), avec une seule constante, « jamais » (codée `u64::MAX` dans l'atomique du pendant, jamais comparée autrement), et une seule fonction de fusion, `PublishCursor::older(a, b)` : elle rend le plus ancien, et « jamais » est plus ancien que toute version. Toute fusion de curseurs passe par elle : la reprise du conducteur (amendement 21 point 4 (c)), l'`after` d'un emplacement sauté, la reprise que pose le nœud 1. Une publication complète en attente ne se perd donc jamais. Coût : nul, la fusion n'a lieu qu'aux ruptures. Essai : `never_wins_every_merge` (« jamais » fusionné avec une version, dans les deux ordres, rend « jamais »). Lot : `frame-L4`, retouche du premier temps (le type, la constante et la fonction, dans `src/publish/node.rs`) ; leurs emplois au conducteur, `frame-suite-publication` | §3.9 |
| 16 | (conformité de l'amendement 21, majeur E ; **précise** l'amendement 21 point 10) **L'hôte inscrit les ensembles de la publication et déclare les ensembles d'affichage ; d'ici là, il ne publie pas.** (a) La règle de l'amendement 21 point 10 (« un monde reçoit tous les ensembles ») ne vaut que pour les ensembles que l'hôte inscrit. Aujourd'hui, la liste que la façade inscrit (`CONDUCTOR_SETS`, lue par `t3dd_engine/src/settings/mod.rs`) n'a ni `FramePublishSettings`, ni `FrameInterpolationSettings`, ni `FrameCadenceSettings`, ni `FramePublishProbeSettings`. (b) **`frame-L4`** les range dans une liste publique de la crate, `PUBLISH_SETS` (`src/settings/publish.rs`, son fichier), à côté des autres. (c) **`core-L7b`** (le reste de la façade, qui crée le conducteur et les mondes de l'hôte) fait trois choses, dans le même lot pour qu'elles arrivent ensemble : il inscrit `PUBLISH_SETS` comme il inscrit `CONDUCTOR_SETS` (`t3dd_engine/src/settings/mod.rs`, une boucle) ; il déclare `DISPLAY_SET_TYPES` dans les types de chaque monde de l'hôte, à côté des types du placement ; il donne au gabarit le nombre de cases (point 12 (d)). `core-L7b` attend donc aussi `frame-L4`. (d) **D'ici là, l'hôte ne publie pas** : sans les types d'affichage, l'assemblage écrit `frame.publish_absent` et ne pose aucun nœud de publication. Le refus de l'amendement 21 point 10 ne peut donc pas faire échouer le premier pas d'un jeu : il ne vise qu'un monde qui a les types sans la copie. Essai, à `core-L7b` : `a_host_world_publishes_its_first_step` (un monde de l'hôte, avec une entité née avant le premier pas, la publie au premier pas, sans `frame.publish_settings_missing`). Lots : `frame-L4` (la liste), `core-L7b` (l'inscription, les types, le nombre de cases) | §3.9, §9, §14 |
| 17 | (conformité de l'amendement 21, majeur F ; **remplace** le partage des lots de l'amendement 21 point 8) **Le compte des lignes cisaillées : `frame-L4` le rend, `frame-L6b` le montre.** `frame-L4` fait rendre par `PublishFeed::hand_over` le compte de sa ronde, dans son fichier, au premier temps. Tout le reste est à `frame-L6b`, dans son second temps, qui attend déjà `frame-L4` : un champ `sheared_rows` de `TrackLot` (`src/conductor/lot.rs`) ; l'ajout du compte rendu au champ, par le nœud 10 (`src/step/close.rs`, une ligne, seulement quand le compte n'est pas nul) ; la lecture du champ par le tableau d'état au retour du lot ; `sheared_rows` dans `frame.status`, par piste ; l'essai `status_counts_sheared_rows`. Dans l'amendement 21 point 8, remplacer « Lots : `frame-L4`, second temps, pour le compteur et l'ajout du nœud 10 ; l'affichage, par le lot qui tient `frame.status` (`frame-L6a`, ou `frame-L4` par exception s'il a déjà fusionné) » par « Lots : `frame-L4` pour le compte rendu par la ronde ; `frame-L6b`, second temps, pour le reste et l'essai (amendement 21 point 17) » | §9 |
| 18 | (conformité de l'amendement 21, mineur 1 ; **remplace** la correction de l'amendement 21 point 9) **Les neuf réglages d'un étage portent `output` au tableau du §9**, par neuf corrections en place, une par ligne du tableau, faites mot pour mot ; le point 9 est fait par elles | §9 |
| 19 | (conformité de l'amendement 21, mineur 2 ; **précise** l'amendement 21 point 3 et `ecs.md` amendement 31 point 43) **Le coût d'un saut, et une question ouverte.** (a) Effacer le bit de saut au nœud 9 marque la ligne de `Placement` : la propagation la revoit au pas suivant, une ligne par saut, sans rien marquer, puisque le bit est effacé et la valeur inchangée. Le coût d'un saut est donc une fiche, plus une ligne revue par la propagation au pas qui suit. (b) **Question ouverte, pour `ecs.md`** : les enfants d'un parent qui saute changent de place sans bit de saut, et l'image les fait glisser à travers le monde (l'arme d'un personnage qui réapparaît). La propagation doit-elle transmettre le saut aux descendants qu'elle recalcule ? D'ici à une réponse, ils glissent : c'est un défaut d'affichage seulement, jamais un faux résultat de la simulation. À trancher avant le premier étage qui dessine des objets composés (P3) | §3.9, §13 |
| 20 | (conformité de l'amendement 21, mineur 4 ; **corrige** l'amendement 21 point 5 (e)) Dans le point 5 de l'amendement 21, remplacer « Les cases de la sortie du nœud 9 tournent avec les voies (échange au nœud 10) : vider les emplacements libres suffit. » par « Les cases de la sortie du nœud 9 et la voie de tête vivent dans le graphe de pas, que le vidage n'atteint pas : elles gardent leur plus haut niveau, au plus la plus grande part d'un pas pour une case et le plus de sorties d'une publication pour la voie de tête, et le rendent quand le graphe tombe. » | §3.8, §6 |
| 21 | (conformité de l'amendement 21, mineur 6 ; **précise** l'amendement 21 points 1 (f) et 10) **Les essais du lot qui changent.** `publish_flags_entry_exit_and_jump` : au premier pas, une publication complète, les entités nées dans leurs ensembles portent `LATE_MEMBER` et `CPU_MEMBER`, sans `LATE_IN` ni `CPU_IN` ; l'entrée et la sortie se prouvent à partir du deuxième pas, par une bascule. Les essais de `tests/l4_publication.rs` dont le monde n'a pas de copie de `frame.publish` la reçoivent par l'aide de `tests/l2_common/settings.rs`, faute de quoi leur premier pas tomberait en `frame.publish_settings_missing`. Les trois essais à 5 parts règlent leurs cases (point 12 (b)). Lot : `frame-L4`, retouche du premier temps | §12 |
| 22 | (conformité de l'amendement 21, mineur 7 ; **précise** l'amendement 21 point 5 (d)) **`frame.pipeline.trim_keep_permille` entre au tableau du §9**, par une ligne insérée juste après celle du réglage `frame.pipeline.slots`. Déclaré par `frame-vidage`, qui le lit | §9 |
| 23 | (décision de l'agent qui conduit, 2026-11-30 : la fenêtre d'abord, DEC-258 ; **remplace** le partage des lots des points 2 et 13) **Les disparitions sont un lot à part, `frame-disparitions`**, pour que `frame-L4` ne dépende pas du lot du stockage qui range les sorties du journal (`ecs-journal-sorties`, `ecs.md` amendement 31 point 45). Ce lot écrit tout le point 2 tel que les points 13 et 14 le précisent : les disparitions et les sorties par retrait lues par `removals_since`, la voie de tête remise la première par le nœud 10, le trou du journal qui rend la publication complète, un emprunt refusé du journal traité comme une faute, le consommateur qui lâche une entité disparue ; et leurs essais. `frame-L4` n'écrit ni la lecture du journal ni la voie de tête : sa ronde (point 14) s'ouvre pour une publication complète et pour des parts. **D'ici la fusion de `frame-disparitions`, une entité détruite reste dans la vue** : sans effet tant qu'aucun étage ne dessine d'entités ; le lot passe donc avant le premier lot qui en dessine. Il dépend de `frame-L4` et d'`ecs-journal-sorties` | §3.9, §14 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
