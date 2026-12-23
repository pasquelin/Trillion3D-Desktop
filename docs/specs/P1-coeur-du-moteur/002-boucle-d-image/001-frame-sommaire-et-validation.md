# Design — La boucle de frame : conducteur, pas fixe, emplacements de frame, interpolation, sommeil

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (seconde passe : DEC-105, contestations de l'agent qui conduit le chantier ; puis tour d'accord final entre les sept designs de P1 : lot de service, registre des réglages, prise d'effet d'une cadence, table des réglages à la forme de `reglages.md` §3.3 ; puis alignement sur `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `5734fe3`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` `13a337d` et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` `35b7bf8`, et reprise des écarts de la relecture de conformité ; clôture sur `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `15dd586` (noms, part du stockage, commutateurs, journal) et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `0ccf7b2` (naissance d'une piste) ; demande de bancs : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` ; les choix marqués `[à mesurer : …]` attendent un banc ; aucun point n'attend plus l'accord d'un autre design ; puis report des réponses du mainteneur du 2026-11-17 : 120 pas par seconde par défaut, DEC-116 ; questions 2 à 4 tranchées comme conseillé, DEC-108 ; ce qui a changé est listé en tête du §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : le pas comme unité rejouable sans effet au-dehors, effets datés par pas, pistes appariées (autorité et client dans un processus), resimulation par rafales, phase d'envoi réservée, et rien de cela dans un jeu solo qui ne prend pas les modules du réseau ; §3.15 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : rôles `authority`, `mirror`, `predicting`, `view`, clés d'effet sous l'option seulement, points d'accroche génériques et tout le code des options à `frame-L9`, rembobinage, tests nommés ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (un miroir par paire, changements au même pas, reprise des mondes égaux, `frame.resim.enable`, points d'accroche complets, tests de l'exemple, effets bornés, marqueurs des options) ; puis la troisième relecture de conformité de DEC-136 reprise (pause d'un groupe à un pas commun, pas à pas du groupe, `frame.resim.enable` sans effet sur le jeu, marqueurs lus par leur code, DEC-168) ; puis la quatrième relecture de conformité de DEC-136 reprise (marche liée sans blocage, en pas et dans les deux sens) ; puis la cinquième relecture de conformité de DEC-136 reprise (portée du retour `all` ou `marked`, horloge et J d'une paire) ; puis la sixième relecture de conformité de DEC-136 reprise (règle de la portée `all` vérifiée à chaque compilation, rembobinage en une commande, horloge imposée) ; puis la septième relecture de conformité de DEC-136 reprise (`frame.rewind.from_start` au lancement seulement) ; puis la huitième relecture de conformité de DEC-136 reprise (phase `react` rejouée, téléportation après un retour, jamais avant un chargement) ; puis la neuvième relecture de conformité de DEC-136 reprise (seul un lot de service fait monter le plancher) ; puis la dixième relecture de conformité de DEC-136 reprise (coupe des lots du jeu) ; puis la onzième relecture de conformité de DEC-136 reprise (éditions vers une paire en marche refusées, limite du rembobinage) ; puis, le 2026-11-18, la **seconde passe d'amendement** : cadence rationnelle, modes `lockstep` et `external`, extraction à un instant donné, plusieurs étages de sortie, horloge de présentation et marqueurs, cas `follow_sim`, attente précise par plateforme et repli sûr de Windows, temps GPU dans le budget, familles de systèmes à cadence et à budget, débogage qui ne change rien, horloge du son, rien supposé de la mémoire (DEC-142, DEC-148, DEC-154, DEC-173, DEC-181, études de l'affichage, du son, des PNJ, de la physique, de l'animation et du débogage) ; §3.16 nouvelle, table en tête du §13) ; 2026-11-18, troisième passe d'amendement : entrée datée d'une cellule, étape « interface », horloge des effets, échange du code dans le lot de service, visée relue au dernier instant (DEC-185 à DEC-206) ; §3.17 nouvelle, table en tête du §13 ; 2026-11-19, quatrième passe d'amendement : écarts de la relecture de cohérence avec `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` corrigés (six nœuds exclusifs, pause décidée avant d'ouvrir le pas et pas abandonné sur une faute, budgets des nœuds comme parts du lot, troisième graphe lié et installé, commits et chiffres de `prep-frame-attente`, marques tranchées retirées) ; table en tête du §13 ; 2026-11-19, préparation de la validation sans les mesures (DEC-223) : chaque point qui attendait une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; la durée de rattrapage tranchée par une règle écrite ; la question des fondus posée au mainteneur (question 5) ; table en tête du §13 ; puis, le même jour, la question 5 tranchée en (a) par DEC-224 (fondus en millisecondes, réglages `auto`, deux réglages de durée) et l'inverse de `core.md` §3.13 (`Rate::index_at_ns`) repris au §3.3, au §4 (`tick_at`) et à `frame-L1` |
| **Specs d'entrée** | `docs/specs/000-etudes/002-core-boucle-de-frame/etude-reference.md` ; à connaître : `docs/specs/000-etudes/011-affichage-a-l-ecran-et-latence/etude-reference.md` (ce que P2 reprend), `docs/specs/000-etudes/005-core-taches-threads/etude-reference.md` (6.9), `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md` |
| **Crates concernées** | `t3dd_frame` |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`d740c20`), `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`1773564`), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`d740c20`), `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`d26ac42`), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (`2b6b613`) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité ; en aval : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (P1, `d26ac42`), `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` (P2), `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (P3) |

Sources de ce design, lues le 2026-11-17 : la spec ci-dessus en entier, sans s'appuyer sur ce
qu'elle marque `[à vérifier]` ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md` ; les décisions DEC-083, DEC-086,
DEC-091 à DEC-105 ; les designs `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`,
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` et leurs sections « Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` » ; le source de la bibliothèque
standard de Rust au commit de la toolchain 1.99.1 (`58cf8f9c35`) pour l'attente, le réveil,
l'horloge et les canaux ; le source de `spin_sleep` 1.3.3, `mach2` 0.7.0 et `thread-priority`
3.1.1 ; la documentation d'Apple et les sources publiques citées en §8. Trois essais compilés
hors du dépôt (toolchain 1.99.1, édition 2024, `unsafe_code = "forbid"`, `crossbeam-queue`
0.3.14), décrits là où ils servent (§3.3, §3.5, §3.9). Rien ici ne vient du source de l'app de référence : les
constats sur l'app de référence sont ceux de la spec.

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


## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [014-decoupage-en-lots.md](014-decoupage-en-lots.md) | 14. Découpage en lots |
| [002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md) | 3. Architecture … 3.6 Lots, emplacements de frame, et pourquoi aucun étage n'attend |
| [003-graphe-d-un-pas.md](003-graphe-d-un-pas.md) | 3.7 Le graphe d'un pas |
| [004-point-de-service-et-publication.md](004-point-de-service-et-publication.md) | 3.8 Le point de service : un lot, pas le conducteur … 3.9 Publication par pas et interpolation |
| [005-scene-immobile-et-latence.md](005-scene-immobile-et-latence.md) | 3.10 La scène immobile : la simulation s'endort et le dit … 3.14 Ce que le design ne suppose pas de la machine (DEC-105) |
| [006-multijoueur-par-defaut.md](006-multijoueur-par-defaut.md) | 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136) |
| [007-temps-du-film-et-horloges.md](007-temps-du-film-et-horloges.md) | 3.16 Seconde passe : le temps du film, les horloges dirigées, plusieurs sorties, le rythme par plateforme, les familles à budget, le débogage … 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, … |
| [008-api-publique.md](008-api-publique.md) | 4. API publique |
| [009-surface-de-commande.md](009-surface-de-commande.md) | 9. Surface de commande |
| [010-reglages.md](010-reglages.md) | Réglages … Dans l'éditeur |
| [011-plan-de-tests-et-mesures.md](011-plan-de-tests-et-mesures.md) | 12. Plan de tests et de mesures |
| [012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md) | 13. Écarts, risques, questions ouvertes … Risques, Propositions à valider par le mainteneur |
| [013-reponses-aux-attendus.md](013-reponses-aux-attendus.md) | Réponses aux sections « Attendu de frame.md » … Ce qui n'a pas pu être vérifié |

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
| Fenêtre, boucle d'événements du système, entrées, présentation, synchronisation verticale, mesure de la cadence de l'écran, C-6, C-7 | P2, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; ce design lui laisse des points d'accroche précis (§3.12) |
| L'étage GPU, ses frames en vol (T-LAT-2), le nuanceur qui interpole | P2 `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, P3 `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` ; ce design fixe ce qu'il reçoit (§3.9) |
| Les workers, le vol de travail, la compilation et l'exécution d'un graphe | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` |
| Les systèmes, leurs accès, la détection de changement, l'application des changements différés, la propagation du placement | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` |
| Le chargement d'une scène dans un monde | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |

**En quoi ce système fait mieux que l'app de référence.** Ce design ne produit pas d'image : C-11 est sans
objet direct. Il touche à trois choses que l'on mesure face à l'app de référence, chacune avec sa scène et son
banc, nommés dans la table ci-dessous et en §12 : la **régularité** du mouvement (C-6, lu face à
L'app de référence sur la scène de comparaison CMP-1), le **temps de frame** (C-10 sur CMP-1 : aucun étage
n'attend un autre, aucun thread ne bloque sur le chemin d'une frame, et le processeur ne touche, à
chaque pas, que ce qui a changé, jamais à chaque image), et la **latence d'entrée** (C-7).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une scène immobile ne coûte presque rien : aucun pas, aucune image, aucun réveil périodique de la boucle ; au plus 1 réveil par seconde pour tout le processus (0,1 attendu du socle : journal réveillé par l'écrivain, pression relue toutes les 10 s au repos) | `FRM-F4`, CL-1 : les 29 étapes de la frame tournent à chaque cycle | **C-5** CPU, banc annoncé `bench/scene-immobile-cpu` (§12) |
| Les étages se recouvrent **sans aucune attente bloquante** : le conducteur décide et dort, la propriété des données passe d'un étage à l'autre ; la seule contre-pression est comptée et dite | `FRM-F3` : jalons d'attente bloquants en fin de frame, qui se répercutent sur le pas de temps | `bench/frame-pipeline` : temps bloqué du conducteur = 0, recouvrement visible dans l'historique |
| Le pas fixe n'ajoute pas un pas entier de retard : l'image montre l'état d'il y a « le temps de calculer un pas », mesuré, et ce que le joueur pilote peut être affiché depuis l'entrée la plus récente | `FRM-F5`, `FRM-F11`, CL-9 : latence d'entrée de plus d'une frame, non mesurée | chaîne de §3.12 ; C-7 en P2 (`bench/latence`), face à l'app de référence |
| La simulation garde sa cadence, en temps entier : un rejeu donne **le même monde** quels que soient l'écran, le ralenti, le nombre de workers ou la machine (maths déterministes) | `FRM-F5` : rejeu non reproductible hors pas fixe | test `replay_is_exact_across_rates` |
| L'attente d'une échéance passe par un sémaphore, sans cession du cœur ni attente active | `FRM-F6`, `FRM-F13` | `prep-frame-attente`, puis `bench/frame-pipeline` |
| Pause, ralenti, pas-à-pas, cadence : des commandes du moteur ; le ralenti ne change jamais la taille du pas, donc pas la simulation | `FRM-F14`, CL-12 | C-8 ; test `time_scale_does_not_change_results` |
| Plusieurs mondes avancent **en parallèle**, sans monde « courant » global | `FRM-F9` | test `tracks_run_concurrently` |
| **Fluidité** : le mouvement affiché est plus régulier que l'app de référence sur la même scène — pas fixe en temps entier, D mesuré au lieu d'un pas de retard, verrouillage de phase quand les cadences s'accordent, aucune attente entre étages qui se répercute sur le pas (`FRM-F3`) | `FRM-F3`, `FRM-F5`, `FRM-F6` : pas variable sans interpolation, jalons d'attente bloquants, attente de cadence peu précise | **C-6 face à l'app de référence** sur CMP-1 en P3 (`bench/cmp-objets-dynamiques`, les deux moteurs, même scène, même cadence d'écran) : écart-type de l'intervalle entre deux présentations et 1 % le plus lent, plus faibles que ceux de l'app de référence ; en plus du seuil absolu de C-6 (< 0,5 ms) |
| **Temps de frame** : plus d'images par seconde que l'app de référence, ce design y apportant une boucle qui ne coûte rien de proportionnel au monde chez le conducteur et une publication bornée aux entités qui ont bougé | `FRM-F1`, `FRM-F3`, `FRM-F4` | **C-10** sur CMP-1 en P3 (`bench/cmp-objets-dynamiques`) ; la part de la boucle se lit dans le même banc : CPU du conducteur, temps des nœuds exclusifs et de la publication par image, publiés à côté du rapport des images par seconde |

## 2. Exigences reprises des specs

### `core-boucle-de-frame.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` ordre des phases documenté, un seul point d'écriture de l'horloge, même delta pour tous | §3.7 : le graphe d'un pas fixe l'ordre, vérifié par test ; le nœud de frontière écrit `SimClock` une fois par pas, avant tout système ; le conducteur lit l'horloge monotone une fois par cycle pour décider |
| `EX-2` dépendances déclarées | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; entre étages : chaque lot **possède** ce qu'il touche, le compilateur refuse que deux étages touchent la même donnée (§3.6) |
| `EX-3` sans changement : ni pas, ni commande de rendu, ni dessin | §3.10 : sommeil de la piste ; aucune publication ; aucune image demandée ; **pour tout hôte, jeu compris** : `frame.output.redraw = on_demand` par défaut, une image ne part que sur une nouveauté (A22) |
| `EX-4` avance bornée, réglable, mesurable | §3.6 : emplacements et pas en attente bornés par réglages exprimés en pas ; lus dans `frame.status` et l'historique ; l'étage GPU : P2 |
| `EX-5` pas variable, fixe, plafonné ; découplage dit | §3.3 ; interpolation (§3.9) |
| `EX-6` cadence précise, sans latence ajoutée, méthode documentée | §3.5 : attente par sémaphore ; mesurée par `prep-frame-attente` Q-W1 (commit mesuré `51bdf39`) : seuil manqué sous macOS (environ un quart de l'attente, jusqu'à 5 ms) : **EX-6 n'est pas tenu, c'est un défaut ouvert, pas une limite acceptée** (A22 : voies à mesurer, lots `frame-attente-mesure` puis `frame-attente-precise`) ; le retard reste publié ; verrouillage de phase sur l'écran quand les cadences s'accordent (§3.9) ; la cadence d'affichage elle-même : P2 |
| `EX-7` pause, arrière-plan, minimisation, sans fenêtre : même structure | §3.7 : une pause est un lot à zéro pas ; arrière-plan : la sortie cesse, la simulation suit `frame.background.sim` ; **minimisation** : la même structure que l'arrière-plan — l'étage de sortie ne rend plus d'image due (`image_due` rend `None` tant que la fenêtre est cachée, fait fourni par P2), aucun lot d'image ne part, aucune attente du GPU n'est ajoutée, et la simulation suit `frame.background.sim` ; sans fenêtre : pas d'étage de sortie |
| `EX-8` plusieurs mondes sans état global | §3.4 |
| `EX-9` coût attribué par phase, système, monde ; marqueurs de latence | §3.13, §9 : historique par pas et par image, bilan de l'ordonnanceur par nœud ; marqueurs d'échéance, de frontière, de publication, de début d'image ; ceux de l'entrée et de la présentation : P2 |
| `EX-10` aucune allocation dans les phases chaudes | §6 ; C-2, y compris pendant pause, pas-à-pas, sommeil et réveil |
| `EX-11` rejeu reproductible | §3.11 |
| `EX-12` tout sans interface | §9 |
| `EX-13` accès déclarés et vérifiés | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (emprunts vérifiés sans attente), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; entre étages : la propriété |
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
| Point ouvert `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` / `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : où vivent les arguments d'une commande envoyée par un système | **tranché** (§3.7, point 5 du tour d'accord) : dans le paramètre `DeferredWriter` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§3.8, `5734fe3`), avec la clé par rang de bloc des changements différés ; lues par `World::drain_sent_commands` au nœud 1 du pas suivant |
| Sections « Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` » de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | réponses point par point en §13 |

## 3. Architecture
[002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md)
### 3.1 Vue d'ensemble
[002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md)
### 3.2 Module au choix ou socle (DEC-101)
[002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md)
### 3.3 Le temps : réel, simulé, pas
[002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md)
### 3.4 Les pistes de simulation
[002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md)
### 3.5 Le conducteur
[002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md)
### 3.6 Lots, emplacements de frame, et pourquoi aucun étage n'attend
[002-architecture-conducteur-et-lots.md](002-architecture-conducteur-et-lots.md)
### 3.7 Le graphe d'un pas
[003-graphe-d-un-pas.md](003-graphe-d-un-pas.md)
### 3.8 Le point de service : un lot, pas le conducteur
[004-point-de-service-et-publication.md](004-point-de-service-et-publication.md)
### 3.9 Publication par pas et interpolation
[004-point-de-service-et-publication.md](004-point-de-service-et-publication.md)
### 3.10 La scène immobile : la simulation s'endort et le dit
[005-scene-immobile-et-latence.md](005-scene-immobile-et-latence.md)
### 3.11 Le rejeu exact
[005-scene-immobile-et-latence.md](005-scene-immobile-et-latence.md)
### 3.12 La latence, de l'entrée à l'image (B3)
[005-scene-immobile-et-latence.md](005-scene-immobile-et-latence.md)
### 3.13 Ce que P1 livre et mesure, ce qui est prévu pour P2
[005-scene-immobile-et-latence.md](005-scene-immobile-et-latence.md)
### 3.14 Ce que le design ne suppose pas de la machine (DEC-105)
[005-scene-immobile-et-latence.md](005-scene-immobile-et-latence.md)
### 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136)
[006-multijoueur-par-defaut.md](006-multijoueur-par-defaut.md)
### 3.16 Seconde passe : le temps du film, les horloges dirigées, plusieurs sorties, le rythme par plateforme, les familles à budget, le débogage
[006-multijoueur-par-defaut.md](006-multijoueur-par-defaut.md)
### 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant
[006-multijoueur-par-defaut.md](006-multijoueur-par-defaut.md)
## 4. API publique
[008-api-publique.md](008-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| cycle du conducteur | thread attaché `Conductor` | à chaque réveil | aucune ; état lisible publié dans un `SequencedRing` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| attente du conducteur | même thread | entre deux réveils | sémaphore du système |
| lot de pas | workers de frame | pas dus, monde rentré | entrée possédée ; nœuds exclusifs ; emprunts sans attente (forme B) |
| nœuds exclusifs du pas (1, 4, 6, 8a, 8b, 10, et les systèmes `exclusive`) | un worker | dans le graphe | l'ordonnanceur garantit qu'aucun autre nœud du graphe ne tourne ; entrée en `&mut` |
| publication | workers, une plage de blocs par tâche | nœud 9 | cases de la sortie rangée par bloc, une par bloc, sans attente ; échangées contre les voies par le bilan |
| lot de service | workers de frame (bande `Frame`) | monde rentré et service demandé | entrée possédée ; budget |
| préparation lourde d'un module (`prepare`) | famille de service, bande `Deferred` | avant `module.enable` effectif | aucune avec la frame |
| lot d'image | workers de frame | image due et nouveauté | état de l'interpolateur possédé |
| vidage du journal | tâche de service | point de service, ou écriture dans un anneau vide quand tout dort | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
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
à un thread de l'application des changements (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8), le bilan (réarmement et retour) — et
le nœud exclusif du lot de service. Aucun n'est un rendez-vous entre étages ; entre étages, il n'y
a que des passages de propriété.

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin d'une frame ? |
|--------|------------|--------------|-----------------------------|
| état du conducteur, table des pistes | tas ; table qui double quand une piste s'ajoute (commande) | session | lu et écrit sans allocation en régime |
| port de fin | `BoundedQueue` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), capacité = lots en vol possibles : `frame.tracks.limit` + 1 (une piste n'a jamais qu'un lot en vol, de pas ou de service ; l'étage de sortie un lot d'image ; en P2, l'étage GPU ajoute ses images en vol, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; réservée au démarrage, refaite hors de l'image à la reprise de `frame.tracks.limit`, la file d'avant rendue quand aucun lot n'est plus en vol par elle (`010-reglages.md`, précision de la limite en marche) | session | une poussée, un retrait |
| emplacements, voies | `FrameBuffer` ; sur la machine de mesure, tampons visibles par le GPU (P2) ; index des segments réservé pour `max_pending_ticks` pas (§3.6) | piste | sans allocation passé l'échauffement ; une voie qui dépasse son plus haut niveau grandit une fois, comptée |
| cases de la publication, sauts reportés | `BlockOutput` du pendant : une case alignée sur `CacheAligned` par place de participant et par graphe de pas (point 12) ; la liste des sauts reportés, un `FrameBuffer<u32>` né vide (point 33) ; toutes deux sous `frame.publish` | graphe de pas | les cases réservées à la naissance du pendant, hors de la frame ; la liste ne grandit qu'après une faute, comptée, et garde sa capacité jusqu'à la chute du graphe, que le vidage n'atteint pas (point 20) |
| tampons de commandes des systèmes | ceux des changements différés (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | système | idem |
| interpolation processeur | `RetainedVec` en SoA, plus un `FastMap` entité → rang pour l'ensemble inscrit, ses places libres et la file des pas pris avec leurs seules fiches de l'ensemble suivi, le tout compté sous le compte de l'interpolation (la table par ses entrées ; `004-point-de-service-et-publication.md` A21.40) | sortie | idem |
| historique des images | un `SequencedRing` par étage de sortie, réservé une fois pour `span × frame.history.image_rate_ceiling_hz` enregistrements (16 000 par défaut) | session | une écriture par image ; **jamais redimensionné quand la cadence des images change** : à une cadence plus basse, l'anneau couvre plus que `span`, et au-delà du plafond, un peu moins, sans allouer |
| historique des pas | un `SequencedRing` par piste, `span × frame.sim.rate_hz` enregistrements (1 920 à 120 pas par seconde et 16 s) | piste | une écriture par pas ; refait seulement quand la cadence de **simulation** de la piste change (réglage `simulation`, rare, appliqué au service) : événement hors régime, compté par C-2 comme la croissance de la table des pistes, et hors de la fenêtre du test de C-2 |
| retards de la mesure de D | anneau de `delay_window_ticks` valeurs, histogramme de 64 classes fermées et une ouverte, file monotone de la classe ouverte (`delay_window_ticks` entrées) (§3.9) | étage de sortie | réservés quand le réglage prend effet ; aucune allocation par image |

**Budget en régime établi** : 0 allocation du tas (C-2), y compris en pause, pas-à-pas, sommeil,
réveil, service sans module à installer ; 0 verrou ; aucune I/O.
Pour le conducteur, le premier cycle compte aussi, même dans un build instrumenté. Un site de zone
de profilage alloue une fois, quand il est construit : le conducteur construit le sien à sa
création. Les zones des tâches, des systèmes et des parcours construisent le leur à leur premier
passage, dans un build instrumenté seulement : c'est l'échauffement que C-2 admet.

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
| D9 | non | Aucune logique interprétée ne passe par la boucle : les systèmes sont du Rust compilé (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), la fonction de présentation tardive aussi (P7) ; la boucle n'a rien à interpréter | — |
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
| `FRM-F2` parallélisme facultatif | le parallélisme n'est pas une option par fonction : chaque système est un nœud du graphe du pas, placé par ses accès, et son travail est découpé en lots de blocs répartis sur tous les workers (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) ; il n'existe pas de chemin « une tâche par fonction » à allumer | C-4 : `bench/ecs-scaling` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) |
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
| `T-CPU-4` topologie | MUST | non ici | classe `Critical` du conducteur par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | adaptée |
| `T-CPU-8` changements différés en lot | SHOULD | oui (place) | nœuds 4 à 8 | mesurable |
| `T-CPU-7` grandes pages | SHOULD | non | les tampons de la boucle sont petits (l'emplacement le plus gros, 64 Mio à 10⁶ entités changées en un pas) et alloués par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ou, visibles par la carte graphique, par P2 ; aucune grande page n'est offerte à un programme sur Apple Silicon (`core.md` §6.3) | spécifiée seulement |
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
| `T-FILM-3` séquenceur à pistes : temps en entiers, commandes datées sur la séquence | MUST | en partie (la boucle) | une séquence se joue sur le temps de la boucle : un `RationalTime` converti exactement en instant de pas, les commandes datées par une base de temps (§3.16, points 3 et 4) ; le format des pistes : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`prep-pistes`), le séquenceur : P6e | `prep-pistes` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) |
| `T-PV-3` code temporel comme base de temps | MUST | oui (la boucle) | une source qui porte un code temporel s'inscrit comme `TimeBase`, son format vient d'elle (§3.16, point 3) ; la lecture du code audio (LTC) : P9c | `timecode_source_is_a_time_base` |
| `T-CAO-4` grandes maquettes : rendu relatif à la caméra, plusieurs vues | MUST | oui (pour l'extraction) | le monde lu une fois par pas pour N vues, chaque vue relative à sa caméra (§3.16, point 4) ; la projection partielle : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | `publish_reads_world_once_for_n_views` |
| `T-PHY-2` sous-pas de physique réglables, budget en millisecondes | MUST | oui (la boucle) | `FamilyCadence::SubSteps(n)` et le budget de famille (§3.16, point 9) ; les sous-pas par îlot, la détection continue : P5 | `family_substeps_run_n_times` ; `prep-physique-solveur` (P5) |
| `T-PHY-6` retour en arrière sans état caché, resimulation | MUST | oui (la boucle) | la resimulation de l'option `rollback` (§3.15) ; le quota des familles prédites est un compte fixe ou celui de l'autorité (§3.16, point 9) ; la photo : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | `prep-physique-retour` (P5) |
| `T-ANI-14` état d'animation de classe A, identique entre machines | MUST | oui (le quota) | une famille d'autorité rejoue le quota relevé, jamais la vitesse de la machine (§3.16, point 9) ; les classes A et B : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, P6b | `family_quota_is_recorded_and_replayed` |
| `T-ANI-15` budget d'animation lu par la boucle, dégradation avant ralentissement | MUST | oui | budget de famille traduit en quota, « le pas ne ralentit jamais » (§3.16, point 9) ; la version GPU du lot : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (DEC-173) | `family_never_slows_the_step` ; `prep-anim-budget` (P6b) |
| `T-IA-8` IA des PNJ système d'autorité | MUST | oui (la boucle) | famille à cadence et à quota, écrit l'état, ordres en commandes (§3.16, point 9) | `bench/pnj-photo` (P6d) |
| `T-CPU-18` conseil de performance au système | SHOULD | oui (les données) | la boucle donne à la cale `PerfHintSink` de l'ordonnanceur la durée visée (la période la plus courte des étages) et la durée réelle de chaque cycle (`FrameLoad`, §3.16, points 5 et 8) | conçu (Android, P7) |
| `T-MON-5` une cellule entre au pas N, comme une commande datée (troisième passe) | MUST | oui (la place) | file datée et étape (a′) du nœud 1 ; origine `BatchOrigin::Cell` : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; la commande et le contenu : P6 (§3.17, point 1) | `dated_cell_entry_replays_under_rewind` |
| `T-UI-2` étape « interface » à budget, hors de la photo du monde (troisième passe) | MUST | oui | `InterfaceStage`, `frame.ui.budget_permille`, l'étape n'attend jamais (§3.17, point 2) ; la mise en page : P3b | `ui_stage_never_waits_over_budget` |
| `T-EFX-25` pas fixe des effets, horloge à part (troisième passe) | MUST | oui | `EffectClock`, accumulateur exact, pause, échelle, saut, préchauffage (§3.17, point 3) ; la simulation des effets : P6b | `effect_clock_has_no_drift`, `effect_clock_lockstep_is_a_function_of_image_number` |
| `T-AUD-4` horloge du son comme source extérieure, dérive corrigée au début des sons (troisième passe) | MUST | oui (déjà) | §3.16 point 3, §3.17 point 4 | `external_clock_drives_steps` |
| `T-AUD-14` son annulé en fondu, `frame.effects.late_max_ms` à mesurer (troisième passe) | MUST | oui (les réglages) | §3.16 point 11 ; l'écoute : P6b | P6b |
| `T-JEU-5`, `T-JEU-6` échange du code entre deux pas, plafonné, après une photo de rechargement (troisième passe) | MUST | oui (la place) | `ServiceHook::CodeSwap`, `frame.reload.max_pause_steps` (en pas) et `frame.reload.snapshot_max_permille` (fraction du pas), comme le veut T-JEU-5 (§3.17, point 5) ; le rechargeur : P7 | `code_swap_hook_runs_between_steps` |
| `T-JEU-25` un seul format de test de jeu (troisième passe) | MUST | oui (déjà) | le relevé du rejeu et les empreintes tous les M pas (§3.11, §3.16 point 10, §3.17 point 7) ; l'outil : P7 | `replay_is_exact_across_rates` |
| `T-WEB-4` la boucle appelée par l'hôte, une image à l'heure externe, l'entrée lue avant la simulation (troisième passe, chemins 1 et 2, DEC-215) | MUST | oui (le mode) | `ConductorDrive::Host`, `run_one_image` (§3.17, point 9) : l'hôte est la page (chemin 2) ou la boucle de Trillion3D (chemin 1) ; ce qui reste à lire de Trillion3D : `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b) | `host_driven_image_never_waits` |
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
| interpolation des instances par la carte graphique, à partir de deux états et d'un seul nombre par image | conçue ici à partir de la règle de §3.9 ; aucune source publique lue qui la décrive pour un moteur : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` fait sa propre recherche | processeur constant par image | **oui**, conçu ici pour P3 | P3 : coût processeur par image de 10³ à 10⁶ |
| plusieurs frames en vol, mémoire par frame | GDC 2015, https://gdcvault.com/play/1022187/Parallelizing-the-Naughty-Dog-Engin | — | **oui, en Rust**, par la propriété | `bench/frame-pipeline` |
| boucle de retour en arrière : un pas ordinaire sauve puis avance ; une correction charge un état ancien puis enchaîne « avancer, sauver » jusqu'au pas courant (GGRS 0.13, `GgrsRequest`) | https://docs.rs/ggrs/0.13.0/ggrs/enum.GgrsRequest.html (lu le 2026-11-18) ; étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` | resimuler | **dépassé** : la rafale est un lot du graphe du pas réarmé n fois, sans repasser par le conducteur ; seuls les systèmes et les entités prédits rejouent ; aucun effet ne ressort deux fois (§3.15) | `bench/resimulation` ; `resim_has_no_outside_effects` |
| prédiction réservée à ce que le client touche, le reste suivant l'état reçu (Unity Netcode for Entities, « prediction switching ») ; entités hors de la zone non simulées dans les frames prédites (Photon Quantum 3, « prediction culling ») | https://docs.unity3d.com/Packages/com.unity.netcode@1.5/manual/prediction-switching.html ; https://doc.photonengine.com/quantum/v3/video-tutorials/prediction-culling (lus le 2026-11-18) | une rafale qui tient dans l'image à 120 pas par seconde | **oui** : graphe de resimulation limité aux entités `Predicted` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) | `bench/resimulation` |
| Seconde passe (2026-11-18) : heure de présentation demandée et heure réelle rendue (`VK_EXT_present_timing`, billet Khronos du 2025-12-04) ; file d'images attendable de DXGI ; lien d'affichage de Metal ; bibliothèque de rythme d'Android | études `etude-p1-ordonnanceur-frame.md` §2.6 et `etude-affichage-latence.md` §4 | D mesuré sur l'heure réelle d'affichage, sur toute plateforme | **oui**, un contrat commun, `PresentationClock` (§3.16) | P2 |
| « Erreur d'animation » : l'écart entre l'intervalle des images affichées et le temps simulé qu'elles montrent (PresentMon 2.x) | étude `etude-p1-ordonnanceur-frame.md` §2.9 | voir une saccade que le temps d'image régulier cache | **oui**, calculée chez nous, sur toute plateforme | B7 |
| `std::thread::sleep` sous Windows : minuteur à haute résolution depuis Windows 10 1803, repli sur `Sleep` ; `park_timeout` en millisecondes (`WaitOnAddress`) | https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/thread/windows.rs (`sleep` sur `WaitableTimer::high_resolution`) ; https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/thread_parking/futex.rs, https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/futex/windows.rs et https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/pal/windows/mod.rs (`park_timeout` → `futex_wait` → `WaitOnAddress`, délai par `dur2timeout`, arrondi au-dessus en millisecondes) ; bibliothèque standard de Rust 1.100.0, la toolchain du projet (lus le 2026-11-18) | un pas à l'heure sous Windows sans attente active | **oui** : le repli sûr `HelperSleepWaiter` s'appuie dessus (§3.16) | B1 Windows |
| Temps rationnel des outils de montage (OpenTimelineIO) ; rendu image par image des outils de film | étude `etude-usages-hors-jeu.md` §2.1, §2.2 | aucune dérive, une image identique à chaque lancement | **oui** (§3.16) | `prep-temps-rationnel`, `prep-image-par-image` |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Pas fixe de 1/60 s, rattrapage de 4 pas au plus (`trillion3d-export-web.md` §4.4 ; origine non établie, DEC-073) | **dépassé** pour la cadence : le natif avance à 120 pas par seconde par défaut (DEC-116) ; **point de départ** de la durée de rattrapage par lot, `frame.sim.catchup_span_ms` (4 pas de 1/60 s, 67 ms), gardée en durée et non en pas | `bench/frame-pipeline` |
| La page lit la physique avec 5 pas de retard, 83 ms à 60 Hz (même étude) | **dépassé** : retard d'affichage = retard de publication mesuré | C-7 en P2 |
| Une image immobile est « tenue » (`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md`) | **retenu et étendu** à la simulation | C-5 |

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
| pause, ralenti, pas-à-pas | gardée | gardée | correspondance tenue par `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` au chemin 1 |
| mode variable | perdue | perdue | export refusé, avec la raison |
| historique, état lisible | perdue | gardée | chemin 2 : nos commandes |

## 9. Surface de commande
[009-surface-de-commande.md](009-surface-de-commande.md)
### Réglages
[009-surface-de-commande.md](009-surface-de-commande.md)
### Dans l'éditeur
[009-surface-de-commande.md](009-surface-de-commande.md)
## 10. Stack et dépendances

**Une seule dépendance tierce, depuis la seconde passe, et seulement sous Linux et Android** :

| Crate | Version | Options | Licence | Cibles | Pour quoi | Statut |
|-------|---------|---------|---------|--------|-----------|--------|
| `rustix` | 1.1.6 (publiée le 2026-10-27) | `default-features = false`, `thread`, `std` : la clé du workspace d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §10, la même, écrite une fois par `core-L0b` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (API de crates.io, lue le 2026-11-18), dans la liste blanche | `[target.'cfg(any(target_os = "linux", target_os = "android"))'.dependencies]` du manifeste de `t3dd_frame` : le module `thread::futex` n'existe que sur le noyau Linux, Android compris (condition `linux_kernel` du script de build de rustix 1.1.6, https://github.com/bytecodealliance/rustix/blob/v1.1.6/build.rs, et https://docs.rs/rustix/1.1.6/rustix/thread/futex/index.html, lus le 2026-11-18) | `FutexDeadlineWaiter` : `thread::futex::wait_bitset` et `thread::futex::wake`, fonctions sûres (§3.16, point 7) | admise ; sous Linux, déjà dans le graphe par `t3dd_tasks` (sa clé y est Linux seulement) ; **sous Android, une dépendance nouvelle** pour `t3dd_frame`, la seule de cette cible |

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
| précision sous la milliseconde (P1, P2) | **mesurée** (Q-W1, commit mesuré `51bdf39`) : environ un quart de l'attente sous macOS, jusqu'à 5 ms ; **défaut ouvert**, publié, que ferment `frame-attente-mesure` puis `frame-attente-precise` (§3.5, A22.6 à 8) | 125 µs supposés, puis cession du cœur par défaut sous macOS | la meilleure selon Apple | non mesurée (écarté pour son verrou) | une marge de boucle active ne suffit pas (mesurée, §3.5) : `frame.wait.spin_margin_us` reste à 0 |
| Linux, Windows (spécifié) | même interface (futex, attente sur adresse) ; granularité de Windows : lue dans le source de `std` 1.100.0, `park_timeout` en millisecondes (`WaitOnAddress`), `sleep` à minuteur haute résolution (§8, état de l'art ; dossier de l'attente sous Windows, ci-dessous) | minuterie haute résolution sous Windows | macOS seulement | portable | P2 |
| sans `unsafe` chez nous | **oui** | oui | **non** (bloc externe `unsafe`) | oui | une crate-frontière, non demandée |

**Retenue : `std`.** Ce que changer toucherait : `ParkWaiter` et `WakeHandle`, derrière
`ConductorWaiter`.

| Autre choix | Ce qu'il sait faire | Ce qui lui manque, et qui le complète | Ce que changer toucherait |
|-------------|---------------------|----------------------------------------|---------------------------|
| port de fin : `BoundedQueue` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | sans verrou, capacité fixe | le réveil : `unpark` à côté | l'intérieur du port |
| publication : `BlockOutput` de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, échangé contre les voies (`FrameBuffer`) de l'emplacement | une case par bloc, sans attente, ordre des blocs | — | l'intérieur du nœud de publication et de `FrameSlot` |
| état lisible : `SequencedRing` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | lecteurs sans verrou | — | l'intérieur de `frame.status` |
| interpolation processeur : `t3dd_math` | lerp `f64`, rotations, lots SIMD | — | rien ici |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune dépendance tierce directe | — | — | — | celles du socle (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) et de l'ordonnanceur (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | admise |

Pour le banc préparatoire seulement : `spin_sleep` 1.3.3 (Apache-2.0) et, au choix de l'agent de
mesures, `cpu-time` 1.0.0 (MIT/Apache-2.0) ; chaîne contrôlée par lui.

### Frontières non Rust

**Aucune crate-frontière demandée d'office** ; une seule, conditionnelle : `t3dd_apple_wait`, seulement
si les voies sûres manquent la règle de Q-W1, dossier fait et inscrite avant le banc (A22
points 7 et 8 (b), recherche du 2026-11-30). Recherche du 2026-11-17 (DEC-083), pour attendre une
échéance avec précision sous macOS :

| Piste | Source | Verdict |
|-------|--------|---------|
| `std::thread::park_timeout` | source de `std` (`58cf8f9c35`) | **convient** pour réveiller ; sa précision mesurée sous macOS manque Q-W1 : **défaut ouvert**, pas une limite (§3.5 ; `002-architecture-conducteur-et-lots.md` A22.6 à 8 : les voies sûres A1, A2, A2', A4' d'abord) |
| `std::thread::sleep_until` | même source ; https://doc.rust-lang.org/unstable-book/library-features/thread-sleep-until.html ; essai : E0658 | instable : non |
| attente absolue du noyau, politique « à contrainte de temps » | TN2169 ; source de `mach2` 0.7.0 | appels C `unsafe` ; seulement si Q-W1 montre que l'attente sûre ne suffit pas : c'est A22 (points 7 et 8 (b), la crate-frontière conditionnelle `t3dd_apple_wait`) |
| `spin_sleep` 1.3.3 | source lu | sûre, mais ne se réveille pas sur commande ; témoin |
| classe de service du conducteur | `thread-priority` 3.1.1 (lue dans son source le 2026-11-30 : sous macOS, une politique POSIX, `SCHED_FIFO` ou `SCHED_RR`, par `pthread_setschedparam`, pas la classe « interactive pour l'utilisateur » ni la politique à contrainte de temps ; la classe du conducteur vient d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; `SCHED_FIFO` est la voie A4' à mesurer, `002-architecture-conducteur-et-lots.md` A22.7) | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` |

Bibliothèques à `unsafe` interne : la bibliothèque standard ; `crossbeam-queue` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ;
celles qu'apportent `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` pour leurs emprunts vérifiés.

**Seconde passe : le dossier de l'attente à haute résolution sous Windows (DEC-083, DEC-086 ;
préparé en P1 par décision du mainteneur, DEC-154 ; le code s'écrit en P2).** Ce dossier ne demande
**aucune crate-frontière en P1** : il prépare celle de la plateforme Windows de P2 (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`),
qui portera aussi les autres appels de Windows que ce design et `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` laissent absents.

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
| **Les sections à un thread du pas chez le conducteur** (première passe de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | aucun nœud exclusif à offrir | chaque pas passerait par le conducteur entre les phases : un réveil de plus par phase, et une frontière lourde bloquerait toutes les pistes et les images |
| **Le point de service exécuté par le conducteur** (première passe de ce design) | il tient déjà tout | un `start` ou un `trim` de plusieurs millisecondes y bloquerait toutes les pistes et toutes les images (D15) ; remplacé par un lot de service borné |
| **Le monde partagé par `Arc<Mutex<…>>`** entre étages | familier | verrou sur le chemin d'une frame ; la propriété fait mieux, vérifiée par le compilateur |
| **Canal de `std`, verrou et condition** pour réveiller le conducteur | un seul objet | verrou à l'envoi vers un récepteur qui attend |
| **Sommeil puis cessions du cœur**, ou **boucle active seule** | précision | FRM-F13 ; conseil d'Apple ; énergie |
| **Pas variable par défaut** | aucun retard d'interpolation | rejeu non reproductible ; physique dépendante de la cadence |
| **Pas dû à la fin de son intervalle, interpolation à un pas de retard** (première passe) | la forme classique | ajoute un pas entier de latence à tout ce qui est simulé ; le pas dû au début de son intervalle n'ajoute que le temps de publication |
| **Simulation calée sur les images**, toujours | moins de réveils | les entrées seraient lues en paquets à la cadence des images ; le verrouillage de phase ne cale que quand les cadences s'accordent |
| **Ralenti par réduction du pas** | ralenti continu | change la simulation selon l'échelle (question 3) |
| **Interpoler tout le rendu sur le processeur, à chaque image** (première passe) | une seule voie | 18 Gio/s de mémoire à 10⁶ entités et 120 images par seconde ; la carte graphique le fait en lisant deux états de plus dans une passe qui lit déjà les transformations |
| **Garder un placement précédent dans le monde** | l'extraction ne garderait rien | 56 octets de plus par entité, immobiles comprises (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; la règle du dernier publié n'en a pas besoin |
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
| **Mettre le code des options dans les lots du socle de la boucle**, sous `#[cfg]` | moins de lots | ces lots appelleraient des fonctions d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` qui naissent après eux : une boucle entre les lots ; les points d'accroche génériques et le seul lot `frame-L9` l'évitent (§3.15) |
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
[011-plan-de-tests-et-mesures.md](011-plan-de-tests-et-mesures.md)
## 13. Écarts, risques, questions ouvertes
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Écarts
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Risques
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Propositions à valider par le mainteneur (anciens brouillons 70 à 72)
[012-ecarts-risques-et-questions.md](012-ecarts-risques-et-questions.md)
### Réponses aux sections « Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` »
[013-reponses-aux-attendus.md](013-reponses-aux-attendus.md)
### Questions pour le mainteneur
[013-reponses-aux-attendus.md](013-reponses-aux-attendus.md)
### Exigence pour `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b), DEC-116
[013-reponses-aux-attendus.md](013-reponses-aux-attendus.md)
### Ce qui n'a pas pu être vérifié
[013-reponses-aux-attendus.md](013-reponses-aux-attendus.md)
## 14. Découpage en lots

[014-decoupage-en-lots.md](014-decoupage-en-lots.md)

## 15. Décisions intégrées

Ce design dit la règle actuelle, sans récit : chaque ancien amendement est écrit dans la partie qui le porte, en puces étiquetées `(A<n>.<p>)` sous « Précisions de conception ». Cette table dit seulement où lire chacun ; la colonne « Parties » donne le numéro du fichier de la partie (`NNN-…`). Les trois derniers (A70 à A72) étaient des brouillons jamais validés : ils ne sont pas des règles, ils sont proposés au mainteneur dans la partie 012, section « Propositions à valider par le mainteneur ».

| Ancien amendement | Sujet | Parties |
|---|---|---|
| A1 | réveil au repos du journal, armement | 002 |
| A2 | manifeste, dépendances publiques, dépendances de test | 014 |
| A3 | lot du conducteur : armement du réveil, chemins d'accès | 014 |
| A4 | temps et pistes précisés par le premier lot | 002, 008, 009 |
| A5 | relecture du premier lot, tour 1 | 002 |
| A6 | conformité du premier lot | 002, 009, 014 |
| A7 | service de réglages prêté, route, boîtes aux lettres | 002, 003, 004, 005, 007, 008, 009, 014 |
| A8 | ce que l'écriture du lot L2 a montré | 002, 007, 008, 014 |
| A9 | relecture complète du lot L2 | 002, 004, 007, 014 |
| A10 | sous-pas, liaison des systèmes, pas abandonné | 003 |
| A11 | tout est réglable : réglages du conducteur | 002, 004, 006, 007, 009, 014 |
| A12 | frontière, gabarit et naissances du lot L3 | 002, 003, 004, 006, 007, 009 |
| A13 | un pas sur n, relectures de L3, L3b, L4 et L5, entrées, marqueur, fil dédié | 002, 003, 004, 005, 006, 007, 008, 014 |
| A14 | coupe L6a et L6b, pause, pas à pas, historique, attente, sujets | 002, 003, 004, 005, 006, 007, 008, 009, 011, 014 |
| A15 | retouches du second tour du lot L3b | 002, 007 |
| A16 | gabarit de service ouvert aux nœuds de core-L6 | 004 |
| A17 | conformité : tenues, réponses gardées, historique, essais, coût de chaque chemin | 002, 003, 004, 005, 006, 009, 011, 014 |
| A18 | vidange gardée, rechargement d'horloge, service sans piste | 003, 004, 007 |
| A19 | pause pendant un contrôle, calage, demande de publication | 002, 006, 009, 011, 014 |
| A20 | hôte des modules, lot L3b fusionné, façade des ensembles | 002, 004, 008, 009, 011, 014 |
| A21 | publication complète, disparitions, vidage, demande d'image | 002, 003, 004, 005, 008, 009, 011, 012, 014 |
| A22 | dessin à la demande, repos d'un étage, attente précise | 002, 005, 007, 011, 014 |
| A23 | destruction d'une paire et restauration sans retour | 006, 009 |
| A24 | rembobinage gardé et rejouable, marques de retour | 006, 008, 009, 011, 014 |
| A25 | demande de service par piste (poignée de service) | 002, 004, 008, 011, 014 |
| A26 | la pompe d'un fil attaché refuse les tâches | 002 |
| A27 | le fil du conducteur est l'attache du conducteur | 002, 014 |
| A28 | le repos en tours remplace les crochets de repos | 005, 008 |
| A29 | fabrique d'attente et réglages de l'attente au lot core-L7b | 002, 007, 008, 014 |
| A30 | service sans boucle à vide : horloge, marque globale, progression | 004, 005, 009, 011, 014 |
| A31 | écarts du lot : borne de l'appel, progression par nœud | 004, 005, 011, 014 |
| A32 | réveil à drapeau, horloge de S2, banc B1F | 002, 004, 007, 014 |
| A33 | nœuds parallèles liés par la place de stockage du nœud | 003 |
| A34 | conducteur sans worker, tranches, arrêt en ordre | 002, 007, 008, 009, 011 |
| A35 | règles du banc B1F, noms publics, coûts de propagation | 002, 004, 005, 008, 009, 011, 014 |
| A36 | étage au repos : redessin, tableau, effacement, anneau | 004, 008, 009, 011, 014 |
| A37 | graphe de service compilé pour le monde, vidage des emplacements | 004, 008, 009, 011, 014 |
| A38 | suite par vue : publication, scénarios, invariants, état de l'art | 004, 008, 009, 011, 014 |
| A39 | étages ajoutés et retirés par le tableau des sorties, groupes d'images | 002, 004, 007, 008, 009, 014 |
| A40 | table des systèmes, mondes prêtés, événements de structure, regel | 003, 004, 014 |
| A41 | le conducteur aide le service hors des images | 002, 008 |
| A42 | précisions de l'écriture des étages en marche | 002, 007, 008, 009, 011 |
| A43 | une réponse en attente laisse dormir la piste | 005, 011 |
| A44 | une place réservée à l'arrêt | 003, 004 |
| A45 | précisions de l'écriture des disparitions | 004, 011 |
| A46 | une piste se retire pendant que le conducteur tourne | 002, 004, 008, 011 |
| A47 | l'étage des essais à la demande, écrit une fois | 011 |
| A48 | la façade, la fin d'un cycle et l'attente | 002, 011 |
| A49 | demandes du service et sortes de lots par macro | 008 |
| A50 | nom du module de la boucle et du réglage de cadence | 008 |
| A51 | tables des choix de la cadence, écrites une fois | 002, 008, 011 |
| A52 | neuf réglages de l'horloge d'une piste tenus dans un champ | 008 |
| A53 | parts de l'enregistrement du conducteur dans l'état | 009 |
| A54 | nom de la cadence d'une piste par sa déclaration | 008 |
| A55 | indice d'entité dans la fiche, consommateurs des emplacements | 002, 003, 004, 005, 008, 009, 012, 014 |
| A56 | précisions des consommateurs, canaux d'un module reportés | 002, 004, 008, 009, 014 |
| A57 | canaux d'un module : paramètre de sortie, curseur, voies, essais, lot | 002, 003, 004, 008, 009, 010, 011, 014 |
| A58 | précisions du lot des canaux : reprise, vidage, refus | 002, 003, 004, 008, 009, 011, 012, 014 |
| A59 | canal du journal de la boucle nommé une fois | 002, 008 |
| A60 | contexte de service de la piste principale pour les essais | 002, 008, 014 |
| A61 | commandes de la boucle nommées par leur déclaration | 002, 009 |
| A62 | part de mémoire du retour, étalonnage de la photo, lot L9 | 002, 006, 014 |
| A63 | précisions du lot L5b : sommeil, repos, échéances, images | 002, 005, 014 |
| A64 | système du cœur du moteur écrit une fois | 008 |
| A65 | lot L6b, premier temps : cellule de contrôle, pause, pas à pas | 002, 003, 009, 010, 011 |
| A66 | lot L6b, second temps : groupes, pas d'arrêt commun, calage | 002, 004, 009, 010, 011 |
| A67 | lot L6b, troisième temps : historique, sujets, attente | 002, 004, 009, 011, 014 |
| A68 | génération de la place de l'étage dans l'entrée d'image | 002, 008 |
| A69 | lot L6b, quatrième temps : anneaux, demandes, réglages, essais | 002, 005, 009, 010, 011, 014 |
| A70 | brouillon : lot L7, étage d'essai, monde vide, dépendances | 012 |
| A71 | brouillon : publication sans allocation sous naissances, réserve de voies | 012 |
| A72 | brouillon : joueur 0 de la piste principale dès l'ouverture ; à l'ouverture, réserve de l'anneau des empreintes (`012-ecarts-risques-et-questions.md` A72.7) | 012 |
| F1 | validé le 2026-12-21 : remplacer le graphe d'un étage en marche (lot `frame-graphe-remplace`, spec 400) | 008, renvois en 009, 010, 011, 014 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).

## Choix du mainteneur

- Quand les pas manquent, le retard d'affichage D augmente au plus une fois par pas reçu, jamais à chaque image. L'image repart aussitôt après une longue pause (2026-12-22, par questionnaire : « Une fois par pas » ; §3.9 et 343, point 24).
