# frame — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 2/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

### Réponses aux sections « Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` »

**`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`** (tour d'accord, `5734fe3`) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | phases et points d'application | **accepté** : phases `boundary`, `simulate`, `react`, `publish` ; points d'application après `simulate` et après `react` (§3.7) |
| 2 | base des versions par frame, versions par frame | **accepté, en pas** : la base appartient à la piste et avance, à chaque pas, du nombre de nœuds et de points d'application du graphe du pas ; elle est dans l'entrée du lot. la rétention du journal de structure est `ecs.log.retained_ticks` = `auto` = 2 × `frame.sim.max_backlog_ticks` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9, `15dd586`), un segment par pas, jamais coupé dans un pas, sous le plafond `ecs.log.max_bytes`, dérivé de `memory.allowed_bytes` : pris acte. À 120 pas par seconde (DEC-116), `max_backlog_ticks = auto` vaut 16 pas, donc 32 segments retenus : la même durée qu'à 60, deux fois plus de segments ; ce que cela donne est écrit par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§9) |
| 3 | propagation, extraction, qui garde le précédent | **accepté et fermé** : propagation en phase `react` par `set_if_changed`, extraction en `publish`, lecture des marques réelles ; personne ne garde le précédent dans le monde (§3.9) |
| 4 | ressource d'horloge ; placement affine (l'interpolateur reçoit les deux formes) | **accepté** : `SimClock` déclarée `changes_every_step` ; le placement affine se publie en position, rotation, échelle, et une ligne cisaillée par sa décomposition polaire avec le bit « cisaillé » ; la forme matrice exacte est à P3 (§3.9) — **fermé** |
| 5 | `DeferredWriter` porte les commandes ; « par voie » devient « par bloc, dans l'ordre des blocs » | **accepté et fermé** : §3.7 décrit les voies par participant et les cases par bloc rangées dans le monde, sans tri ni fusion, non touchées par le point d'application, lues par `World::drain_sent_commands` au nœud 1 du pas suivant |
| 6 | aucun temps réel pour les systèmes de simulation | accepté |
| 7 | `World::trim` au point de service | accepté : nœud S5 du lot de service (§3.8) |
| §3.4 | qui crée un monde et sa piste | **tranché** : la commande qui crée un monde (`scene.open {into: new_track}`, un outil de test) demande sa piste, créée au nœud S2 du lot de service ; ce design ne déclare ni `world.create` ni `frame.track.create` (§3.8) |

Ce que la passe précédente demandait à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` est fermé : « le pas a-t-il écrit ? » est
`World::written_in(step, executed)`, en O(types écrits), sans compteur partagé, `SimClock` non
comptée (§3.10 ; `World::change_counter` n'existe plus) ; les sorties rangées par bloc remplacent
le compte par tranche ; `DeferredWriter` porte les commandes ; la propagation écrit par
`set_if_changed`. La fabrique des nœuds d'application reste à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`ecs-L5`).

**`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`** (tour d'accord, `13a337d`, son §13) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | lot possédé ; la suite des barrières d'un pas | **accepté** ; la suite est **confirmée et complétée** en §3.7 (lecture partagée de la frontière, phase `react` et son point d'application, échange des sorties rangées au bilan). Forme du port : une référence `&'static` demande une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite (`07-conventions-rust.md`) ; le port est inscrit une fois comme possession partagée d'infrastructure, `Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId`, comme la part du stockage de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (tranché, point 9) |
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

**Demandes faites à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, toutes acceptées (`13a337d`)** : (a) la fin anticipée :
`ExclusiveOutcome::EndRun`, permis à tout nœud exclusif, entrée rendue avec
`RunOutcome::Ended { node, steps_completed }` (§3.7) ; (b) l'enchaînement sans sommeil par
l'emplacement de suite du worker, `task.chain_exclusive` (§3.7) ; (c) la table de graphes qui
grandit hors exécution, `task.graphs.initial` et la garde `task.graphs.limit` (§3.4) ; (d) la
base de versions : `run_graph_owned(slot, band, version_base, input, port)` et
`RunReport::version_base_end` (§3.6) ; (e) `set_target_frame_period`, base des fractions
`task.batch_budget_fraction` et `task.background_step_budget_fraction` (§3.5) ; (f)
`Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId` (point 9).

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** (seconde passe, `89b2829`) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | « immédiat » : une version déjà résolue, appliquée à l'étape 1c du pas suivant de chaque piste ; en pause, frontière seule | accepté (nœud 1, lot à zéro pas) |
| 2 | copie des ensembles de réglages dont la marque a avancé, dans l'emplacement | **accepté et fermé** : un canal de publication à lui ; le nœud 9 copie les seuls ensembles dont la marque de version a avancé depuis la dernière publication de la piste (§3.9) |
| 3 | réglages de la frame déclarés ici, pas de `frame.set_fixed_step` | accepté ; table de §9 à la forme finale de §3.3 (`machine`, `scope`, `simulation`, `writer`, `origin`) |
| 4 | point de service pour `settings_changed` et le rechargement d'un module | accepté : nœud S3 du lot de service ; l'unique écrivain du registre est le nœud S1 (§3.8) |
| — | le pas où une nouvelle cadence prend effet | **tranché** (§3.3), dans la forme de `reglages.md` : `frame.sim.rate_hz` se déclare `reload(resource("track_clock"))` ; le nœud S6 du lot de service de la piste pose la nouvelle ancre, recharge l'anneau avec les défauts `auto` dérivés recalculés, et la nouvelle cadence vaut **à partir du premier pas qui suit ce lot**, relevé pour le rejeu. `frame.sim.step_mode` reste `next_boundary` (ancre posée par le bilan du pas k) |
| — | `nom@piste` n'est qu'une adresse ; `scope = track` | accepté : `frame.sim.rate_hz`, `frame.sim.step_mode`, `frame.time_scale` et les autres réglages par monde sont `scope = track` (§9) |

**`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`** (troisième passe, `1125d30`) : ses huit réponses sont prises. La frontière en
deux nœuds — **écriture exclusive, puis lecture partagée** — est retenue (§3.7, nœuds 1 et 2) ;
`applied_at_tick` et `track` dans l'enveloppe ; budget en millièmes du pas
(`command.boundary_budget_permille`, 30) pour les seules commandes des surfaces, passé avec
`command.busy_retry_permille` dans `BoundaryInput::budget`, que le nœud 1 remplit depuis la
version de réglages appliquée au monde de la piste (§3.7) ; `CommandSender` =
`DeferredWriter::send` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; script daté par numéro de pas ; `frame.set_fixed_step` retiré ;
commandes globales exécutées dans le lot de service, sur les workers (point 2, tranché).

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (troisième passe, `428e254`) : **confirmé par écrit** — `start`, `stop`, `trim` et
`settings_changed` acceptés à la frontière et exécutés au point de service suivant comme tâches de
service sur les workers, jamais sur le thread du conducteur, chacune avec un `ServiceContext` qui
prête le `&mut World` des pistes rentrées qu'elle touche ; la forme en est le lot de service de
§3.8. Tranchés par le tour d'accord : `start` coupé en `prepare` et `install` (point 3) ; le
réveil du journal conditionné à « la boucle est au repos » (point 4). Accepté : la pression relue
toutes les 10 s au repos.

**`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`** (seconde passe, `35b7bf8`, « Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` » et sa réponse) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | un crochet de service `apply_pending(track, &mut World, budget)` | **accepté** : c'est le nœud S4 du lot de service, après les modules et avant le vidage des caches ; **aucune session prêtée**, l'état de la scène par piste vit dans le monde ; budget : `ecs.apply.batch_budget_fraction` du pas nominal, dans la limite de ce qui reste du budget du lot ; la réservation des handles (`World::reserve_entities`) s'y fait aussi ; mode `at_once` : budget illimité pour une piste en pause, sinon `progressive` avec `scene.reveal_downgraded` ; ce que voient les autres pistes et l'étage d'images est écrit en §3.8 |
| 2 | créer une piste à l'ouverture (`into: new_track`), la retirer à la fermeture | **accepté** : nœud S2, piste créée en pause, relancée par `scene.load.resume` (`at_end` ou `never`), jamais pour une piste d'édition ; retirée au retour de son monde (§3.8) |
| 3 | la frontière donne `&mut World` à `EditCtx` ; une édition au pas k est visible des systèmes du pas k | **confirmé** : le nœud 1 est exclusif et tient le monde ; les petites projections s'y font ; les systèmes du pas k viennent après lui (§3.7) |

**Un écrivain par donnée pour un document** (point 12) : réponse de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` prise (§3.8) — la
frontière de la piste d'édition ou son nœud S4, jamais S2 ; les paquets vers les autres mondes
comme suites internes dans leur file datée.

**`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (P2, P3)** : cadence de l'écran, instant de
présentation prévu et événement de changement d'écran (§3.9) ; attente du conducteur sur un thread
dédié ; entrées datées au nœud 1 ; présentation tardive ; voies allouées visibles par la carte
graphique ; indice d'instance ; nuanceur qui interpole ; C-6, C-7 et leur banc ; le fait « fenêtre
cachée ou minimisée » lu par l'étage de sortie (EX-7) ; pour P3, la scène CMP-1
(`bench/cmp-objets-dynamiques`) relève aussi l'intervalle entre présentations des deux moteurs
(C-6 face à l'app de référence) et la part de la boucle dans le temps de frame (C-10).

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
   de P2 montre que le jeu réagit moins vite que l'app de référence, le défaut passe à 120 ;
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
   `frame-L6a`, diffère. Les valeurs elles-mêmes se tranchent par la mesure (TM-F5).

   **Réponse du mainteneur (2026-11-19, DEC-224)** : (a), conseil suivi. Les fondus se comptent en
   millisecondes et durent le même temps à toutes les cadences : les deux réglages valent `auto`,
   déduits de `frame.interpolation.blend_span_ms` (67) et `frame.late.blend_span_ms` (33) et de la
   cadence — 8 et 4 pas à 120 pas par seconde, 4 et 2 à 60, 16 et 8 à 240 (§3.14, §9, `frame-L6a`).
   *Précision de l'architecte en reportant la réponse* : ces nombres de pas sont ceux d'un **arrondi à
   l'entier le plus proche** ; l'arrondi « vers le bas » écrit dans l'option (a) aurait donné 3, 1 et
   7 pas pour le fondu de la présentation tardive (33 × 120 ÷ 1 000 = 3,96). La règle retenue, au §9,
   est donc l'arrondi au plus proche, au moins 1 pas, qui rend exactement les valeurs décidées.

### Exigence pour `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b), DEC-116

Le mainteneur : la cadence du web « doit s'adapter à la puissance du moteur web et du
navigateur ». L'export web ne fixe donc ni 120 ni 60.

**Ce que `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` doit faire.**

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
  les pairs prennent ; une sortie qui ne la tient pas le dit avant la partie (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` et le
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
- La chaîne de latence de §3.12 : des sommes de termes ; aucune n'est mesurée ; la part de l'app de référence
  vient de la lecture de la spec, non mesurée non plus.
- Ce que coûtent 120 pas par seconde (DEC-116) : les chiffres de ce design à 120 sont calculés
  à partir de ceux à 60 (doublés par seconde, ou ramenés au pas de 8,3 ms), pas mesurés.
- La durée de rattrapage par défaut (67 ms) : tranchée par une règle écrite (§3.6), pas encore
  mesurée (TM-F4).
- Les fondus (`frame.interpolation.blend_ticks`, `frame.late.blend_ticks`) se comptent en durée
  depuis DEC-224 (67 et 33 ms, convertis en pas à la cadence) ; leurs valeurs ne sont pas mesurées :
  TM-F5 (`bench/frame-pipeline`, aucun saut de τ à 60, 120, 144 et 240 Hz ; `bench/latence`,
  P2).
- Le nœud exclusif, le réarmement, la fin anticipée et l'enchaînement sans sommeil : leur faisabilité est montrée par les essais de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`r1-essai`, `chain-essai`, `13a337d`), pas par un essai de ce design ; leurs coûts, dont celui d'un pas vide, ne sont mesurés par aucun banc.
- L'interpolation dans le nuanceur et la reconstruction des positions hautes et basses sur la carte
  graphique : conçues, non essayées (P3). Les parties haute et basse sont une technique publiée
  (§8), lue à travers sa copie archivée et des résumés, pas en entier ; l'interpolation par la
  carte graphique n'a pas de source lue.
- La boucle d'événements de macOS pendant un redimensionnement, la minuterie de Windows, les détails
  de `CAMetalDisplayLink` au-delà de sa disponibilité (macOS 14) : P2.

#### Précisions de conception

- (A21.19) **Question ouverte, pour `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : le saut des enfants.** Les enfants d'un parent qui saute changent de place sans bit de saut, et l'image les fait glisser à travers le monde (l'arme d'un personnage qui réapparaît). La propagation doit-elle transmettre le saut aux descendants qu'elle recalcule ? D'ici à une réponse, ils glissent : c'est un défaut d'affichage seulement, jamais un faux résultat de la simulation. À trancher avant le premier étage qui dessine des objets composés (P3).

- (A55.12) **Ce qui n'est pas sûr.** (a) **Les voies ne sont pas encore des tampons que la carte lit.** Le §3.9 promet deux chemins (mémoire partagée : les voies sont des tampons visibles par la carte, alloués par P2 ; mémoire séparée : une copie par pas) ; aujourd'hui les voies sont des `FrameBuffer` du processeur, et aucun lot écrit ne les fait allouer par `gpu`. Ce lot donne au consommateur **les tampons eux-mêmes, sans copie** ; tant qu'ils ne sont pas visibles par la carte, le renderer les envoie par son anneau d'envoi (une copie par pas, jamais par image, des seules fiches changées) : à dire à `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` et au lot qui branchera l'allocation des voies par `gpu`, que ce lot n'écrit pas. (b) **La forme exacte de `ChannelOut`** dépend de la façon dont un module donne ses systèmes de publication au gabarit du pas (`StepSystem`) : écrite ici par son besoin (une case par bloc, échangée au nœud 10), écrite par le lot `frame-canaux-modules` (A56.1). (c) **Plusieurs cartes et plusieurs preneurs** : refusés par conflit (`002-architecture-conducteur-et-lots.md` A55.5 (b)) jusqu'au design qui en a besoin

- (A58.21) **Le cas rare « `lane_mut` et `ChannelOut` sur un même canal dans un même pas »** est traité : la voie ouverte à la main est une voie à elle, jamais celle d'un écrivain ; elle garde le rang de son ouverture dans le pas, et les voies des écrivains gardent leur ordre
