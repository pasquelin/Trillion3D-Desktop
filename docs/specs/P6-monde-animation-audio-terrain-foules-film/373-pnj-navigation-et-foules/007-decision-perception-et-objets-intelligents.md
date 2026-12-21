# PNJ, navigation et foules — 3.28 à 3.38 : décision, perception, objets intelligents (partie 4/6)
Index : [Sommaire et validation](003-pnj-navigation-et-foules-sommaire-et-validation.md)

La décision suit une pile à trois étages (T-IA-3) : l'**emploi du temps** dit où être et quoi faire
à l'heure du monde ; le **programme de comportement** réagit, choisit par utilité et exécute ; le
**planificateur** (module éteint) ordonne des tâches longues. Aucun script visuel : un programme
s'écrit en Rust ou en données (DEC-190).

### 3.28 Le programme de comportement (`PNJ-F5`, EX-10)

Un **programme** est un arbre d'états hiérarchique : chaque état a des enfants, des tâches et des
transitions. C'est la seule forme de décision du moteur ; il couvre l'arbre de comportement
(séquence, sélecteur) et la machine à états.

- **États** : un état actif par niveau de la pile (profondeur bornée, `npc.program.max_depth`).
  Entrer dans un état lance ses tâches ; en sortir les arrête.
- **Tâches** : unités de travail typées (aller à, attendre, viser, jouer une animation, parler,
  réserver un objet, utiliser un objet, demander un chemin). Chaque tâche rend `Running`, `Done` ou
  `Failed`. Une tâche se fournit par le moteur, par `npc_basics` ou par le Rust du jeu (029).
- **Transitions** : une garde (condition) et une cible. Les gardes sont des **programmes de
  conditions de 029** (`ConditionProgram`, §3.13 de 029), compilés en postfixe, sans allocation ;
  leurs prédicats d'IA (« voit une cible », « a entendu un bruit », « santé sous », « dans la zone »)
  s'inscrivent comme sources de 029 (`ConditionSourceDecl`).
- **Sélection** : à l'entrée d'un état parent, l'enfant choisi est, au choix de l'auteur, le premier
  dont la garde passe, ou celui de meilleure **utilité** (§3.29), ou un tirage pondéré par la graine.
- **Réveil par événement** (`PNJ-F9`, D16) : un PNJ dont toutes les tâches attendent (minuterie,
  événement, fin de chemin) dort. Il pose un `WakeAt` (P1) ou s'abonne à ses événements ; la famille
  `npc_decide` ne le visite pas. Un PNJ éveillé n'évalue que les gardes de ses états actifs.
- **Données ou Rust** : en données, un programme est un fichier de la sorte `npc_program`, compilé au
  chargement en tables plates (états, tâches, gardes en index) ; en Rust, le même programme se
  construit par un constructeur typé et donne les mêmes tables. Les deux s'éditent en texte et se
  rechargent à chaud, l'état actif du PNJ gardé si son chemin dans l'arbre existe encore
  (`program_reload_keeps_npc_state`).
- **Partage** : un programme est une donnée commune ; chaque PNJ n'a que son état actif, ses
  minuteries et sa mémoire.

### 3.29 L'utilité et la trace de décision (T-IA-3, T-IA-10)

- **Considérations** : une utilité est un produit de facteurs entre 0 et 1, chacun une entrée lue
  (distance, santé, faim, menace, heure) passée par une **courbe** en données (linéaire, puissance,
  logistique, points). Un bonus d'inertie (`npc.utility.commitment`) garde le choix courant.
- **Trace** : chaque changement d'état d'un PNJ écrit un enregistrement fixe dans un anneau par PNJ
  (`npc.trace.depth`) : pas, ancien état, nouvel état, garde ou meilleure utilité, entrées lues. Le
  journal visuel de 365 la reçoit (catégorie `ai.decision`). `npc.trace.read` la rend ;
  `npc.trace.why` dit en une phrase pourquoi l'état courant a été choisi.
- **Rejeu** : `npc.trace.replay` rejoue un PNJ depuis une photo du monde (§3.38) avec le même binaire ;
  la trace rejouée est identique, bit à bit (`decision_replay_is_identical`).

### 3.30 Les emplois du temps

Un **emploi du temps** est une table en données : plages de l'heure du monde → lieu ou sorte de lieu,
activité, programme à jouer. Il donne au niveau 2 et 3 leur seule décision, et aux niveaux 0 et 1 un
fond que les réactions interrompent. Il lit l'heure du monde (horloge du monde de P1) et les
étiquettes des lieux (objets intelligents, §3.36). Il se tire par graine pour les figurants : deux
boulangers n'ont pas la même journée.

### 3.31 Le planificateur hiérarchique (module `npc_plan`, éteint)

Un planificateur de réseau de tâches hiérarchique ordonne des tâches longues (« préparer une
embuscade » : prendre l'arme, aller au poste, attendre). Domaine en données : tâches composées,
méthodes à préconditions (programmes de conditions), tâches primitives qui sont les tâches du §3.28.
Le plan est **une tâche** du programme : il tourne en fond, sous le quota de `npc_decide`, et ne
bloque rien. Recherche bornée (`npc.plan.max_expansions`). La question de sa présence dans la
première version est Q-PNJ-1.

Il ne prend jamais une transcription de parole en entrée (T-NON-13, brevet US 12,403,402).

### 3.32 La mémoire typée (`PNJ-F8`, EX-11)

La mémoire d'un PNJ est un **schéma** en données : une liste de cases nommées et typées (booléen,
entier, réel, point, entité, étiquette). Au chargement, chaque nom se résout en un indice dans un
bloc de taille fixe par PNJ ; un programme qui lit une case absente ou d'un autre type est refusé au
chargement, avec son nom et sa ligne (`memory_key_resolved_at_load`). Aucune lecture par nom au pas.
La mémoire est un composant (`NpcMemory`) répliqué selon ses marques (§3.38).

### 3.33 La perception : la vue (`PNJ-F4`, EX-13, T-IA-7)

Chaîne en lots, par la famille `npc_perceive`, dans l'ordre :

1. **Candidats** : les cases de l'**index unique du monde** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19) dans le rayon de vue
   (`npc.sight.range_m` par profil de sens) ; aucune grille propre (027 §3.8.8).
2. **Cône et distance** : filtre vectoriel (SIMD) : angle, distance, étiquette d'équipe.
3. **Priorité** : les couples (PNJ, cible) se trient par importance du PNJ et intérêt de la cible ;
   au plus `npc.sight.rays_per_step` rayons par pas (budget, pas un plafond codé).
4. **Rayons** : une demande groupée à la porte de requêtes de 027 (`QueryBatch`, non prédite, à
   quota, fenêtre W2) ; résultats lus au pas suivant.
5. **Délai de réaction** : une cible vue n'est « perçue » qu'après `npc.sight.reaction_s` de vue
   continue, réduit par la proximité et la lumière (si 015 publie l'éclairement de la cible).
6. **Souvenir** : une cible perdue reste en mémoire `npc.memory.forget_s`, à sa dernière position.

Un PNJ sans cible possible (aucun candidat dans ses cases) ne coûte qu'une lecture d'index. Le
niveau 1 a une vue réduite (rayon, cadence) ; les niveaux 2 et 3 n'ont pas de vue.

### 3.34 La perception : l'ouïe et les autres sens (`PNJ-F3`, EX-12)

- **Bruits** : un **événement de bruit** de l'autorité (`NoiseEvent` : point, intensité, étiquette,
  auteur) se range dans l'index de cases. L'audio ne fournit jamais l'ouïe : le mélangeur n'écrit pas
  dans l'état de jeu (020, partie 013). Le jeu émet les bruits (pas, tir, porte) ; les événements de pas de
  019 peuvent en émettre selon un réglage du jeu.
- **Propagation** : un bruit se propage dans le **graphe de zones et de portails** (§3.16), par un
  parcours borné depuis sa zone : l'atténuation suit la distance du chemin et l'ouverture des
  portails. Le résultat est un niveau par zone, gardé le temps du bruit. Un PNJ lit le niveau de sa
  zone : coût linéaire en nombre de bruits plus nombre d'auditeurs, jamais leur produit.
- **Contact, dommage, équipe** : événements du jeu (027 contacts, 029 dommages), reçus par le PNJ
  touché ; un PNJ peut partager une cible avec son équipe (événement `TeamShare`).
- **Prédiction** (sixième sens) : pour une cible perçue ou en souvenir, le PNJ estime où elle sera
  dans t secondes : dernière position vue plus dernière vitesse vue fois t, avec t au plus
  `npc.predict.max_s`. Le point se **projette sur le maillage** (`project`, en lot) ; un point hors
  maillage s'arrête au dernier point marchable du segment (`raycast`). La décision le lit pour
  intercepter, viser ou chercher. Coût : une multiplication et une requête en lot par cible.
  Essai : `prediction_stays_on_navmesh`.
- **Rumeurs** (étude de base) : un bus d'événements de groupe (« alarme dans la cour ») touche les
  PNJ d'un groupe ou d'une zone, niveau 2 compris : c'est la seule perception de la foule.

### 3.35 Les requêtes de lieux

Une **requête de lieux** cherche le meilleur point pour une action (couverture, point de tir, place
assise). Générateur (points sur le maillage autour d'un centre, places d'objets, voies), tests en
données (distance, visibilité par rayons en lots, chemin atteignable, étiquette), score pondéré. Elle
tourne en fond, sous le quota de `npc_decide`, en plusieurs pas si besoin ; elle rend ses k meilleurs
points ou un échec motivé. C'est une tâche du programme, pas un système à part (Q-5 de `001`).

La vue `ai.place_query` montre chaque point candidat, son score, et pour un point rejeté le test qui
a échoué. La commande `npc.place_query.run` lance une requête de lieux hors d'un PNJ et rend les mêmes
données. Les deux sont livrées par le lot L16.

### 3.36 Les objets intelligents (module `npc_smart_objects`, `PNJ-F11`, EX-15)

Un **objet intelligent** est une entité du monde qui annonce ses **places** : banc (trois places
assises), comptoir (une place « vendeur », quatre « client »), porte. Chaque place a des étiquettes,
un programme d'usage (tâches à jouer), une pose d'arrivée (lue par 019), des conditions (inventaire,
capacités de 029).

- **Chercher et réserver en une opération** : `claim_nearest(étiquettes, centre, rayon)` cherche dans
  l'index de cases et réserve la place dans la même opération ; deux PNJ ne réservent jamais la même
  place (`claim_is_atomic_under_contention`). Les réservations du pas se résolvent en fin de famille,
  dans l'ordre des identifiants : déterministe.
- **Libération** : à la fin du programme d'usage, à l'échec, à la descente au niveau 3 ou à la
  destruction de l'objet ; une réservation porte une échéance (`npc.smart_object.claim_timeout_s`).
- **Lien avec la foule** : les places d'attente des carrefours (§3.23) et les places des emplois du
  temps sont des objets intelligents.

### 3.37 L'interface du PNJ à modèle de langage (module `npc_language`, DEC-172, T-IA-9)

Ce design fixe seulement l'interface. La mise en œuvre vient après P8 ; le module est éteint.

- **Rôle** : le modèle **propose** ; il ne décide jamais. Il produit une réplique ou une intention
  dans une liste fermée (les tâches et les répliques permises par le programme courant). Le
  programme valide et joue. Une proposition hors liste est refusée et comptée.
- **Entrées** : la mémoire du PNJ, son état, ses souvenirs, les lignes de dialogue de 029 (§3.61),
  la réplique du joueur en texte. Aucune entrée de parole brute dans un réseau de tâches
  (T-NON-13).
- **Hors du pas** : la requête part en tâche de fond ; la réponse arrive des pas plus tard ; le PNJ
  joue une tâche d'attente (« réfléchit ») bornée par `npc.language.timeout_s`, puis une réplique
  écrite de repli.
- **Déterminisme** : « même binaire, même machine » (DEC-172) ; la réponse reçue est un événement
  relevé, donc rejouée telle quelle ; jamais recalculée au rejeu.
- **Module de 029** : le dialogue par modèle de langage de 029 (§3.63) passe par cette interface.
- **Brevets** : relecture du conseil avant le code (DEC-172).

### 3.38 Le réseau, le déterminisme et la photo du monde (T-IA-8, EX-17, D12)

- **L'IA est un système d'autorité** : elle tourne sur le serveur ou l'hôte ; le client ne décide
  pas (DEC-136). Elle n'est jamais prédite (027 : perception « non prédite, à quota »).
- **Graine par PNJ** : `NpcSeed` (graine du monde, clé de cellule, rang) ; tout tirage passe par
  `Random` sans état de P1, indexé par (graine, pas, usage). Mêmes entrées → mêmes décisions.
- **Ordre fixe** : les écritures des familles s'appliquent dans l'ordre des identifiants ; aucune
  réduction dont le résultat dépend du nombre de workers (`decisions_same_on_1_and_n_workers`).
- **Quota relevé** : le quota de chaque famille est relevé (P1) ; le rejeu joue le même quota, donc
  les mêmes niveaux et les mêmes décisions, sur toute machine.
- **Ce qui voyage** (028 §3.12) : PNJ de niveaux 0 et 1 un par un (position, `MoveIntent`, état actif
  réduit à un indice, cible) ; foule semée par (graine de cellule, heure du monde) seulement ;
  exceptions un par un ; état des liens, des carrefours et des réservations comme états répliqués. La
  mémoire et la trace ne voyagent pas, sauf les cases marquées `replicated`.
- **Photo du monde** : l'état d'IA entre dans la photo de P1 (programme actif, minuteries, mémoire,
  réservations, files de chemins) ; une photo rechargée reprend la même suite
  (`npc_snapshot_resumes_identically`). Le banc `pnj-photo` en mesure le coût et la taille.
- **Rejeu par 365** : le retour dans le temps de 365 relit la trace et la photo ; il ne rejoue jamais
  une requête de modèle de langage.

### 3.39 La politique apprise (module `npc_learned`, éteint)

Un PNJ peut jouer une **politique apprise** : un petit réseau de neurones qui lit des observations et
rend une action. C'est **une tâche** du programme (§3.28), pas un système à part : le programme
choisit quand la politique joue, et peut toujours la reprendre (garde, minuterie, échec).

- **Pour quoi** : conduite d'un véhicule, combat rapproché, gardien de but, mouvement d'animal ; là où
  écrire des règles coûte plus que montrer.
- **Observations** : une liste fixe en données (rayons du maillage en lots, perception, mémoire,
  vitesse), normalisée ; la même liste à l'entraînement et en jeu. Une observation absente refuse la
  politique au chargement.
- **Actions** : la sortie remplit `MoveIntent` (vitesse, cap, posture) et des actions discrètes de la
  liste fermée du programme. Une sortie hors bornes est bornée et comptée.
- **Enregistrement de démonstrations** : la commande `npc.learned.record` enregistre, pour un PNJ ou
  le joueur, les couples (observation, action) à chaque pas de décision, dans un fichier de données.
  Le jeu ne change pas pendant l'enregistrement.
- **Entraînement hors du jeu** : un outil en Rust, hors du moteur livré (`t3dd_learn_tool`). Deux
  voies : l'imitation (clonage de comportement sur les démonstrations), puis le renforcement sur des
  mondes sans rendu, lancés en lots. Le mélange d'imitation puis de renforcement suit la pratique de
  SEED (EA, 2024-2025). L'outil écrit un modèle au format ONNX, cuit comme une donnée (P4).
- **Inférence en jeu** : sous le budget de `npc_decide`, **en lot** : tous les PNJ d'une même
  politique passent dans un seul appel par pas de décision. Réseaux visés : perceptrons de quelques
  couches, de l'ordre de 10^3 à 10^6 paramètres (ordres de grandeur publiés, étude `002`). Moteur
  d'inférence candidat : `tract-onnx` 0.23.12 (MIT OU Apache-2.0, pur Rust, sur processeur) ; `burn`
  0.22.1 et `candle-core` 0.11.1 (MIT OU Apache-2.0) sont comparés par le banc `pnj-politique`.
- **Déterminisme** : même binaire, même machine (comme DEC-172) ; l'inférence se fait en `f32` avec un
  ordre de calcul fixe ; un réseau ne lit jamais l'horloge.
- **Au-delà du budget** : les PNJ non servis gardent leur dernière action un pas de plus, puis le
  programme reprend la main (repli écrit par l'auteur).

Vérifié sur internet le 2026-12-19 : arXiv 2501.00078 (2025, imitation sur un processeur, quelques
millisecondes par décision) ; arXiv 2307.11105 (décision sous 100 µs en production) ; arXiv 2606.20210
(2026, perceptron de 5 couches, 200 µs par appel) ; EA SEED (imitation puis renforcement) ; crates.io
pour les versions et licences des trois moteurs.
