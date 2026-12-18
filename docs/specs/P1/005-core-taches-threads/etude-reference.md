# Spec — Ordonnancement des tâches et gestion des threads (Core)

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 ; compléments du 2026-11-17 (6.7, 6.9, 14, 15, 16) |
| **Modules UE parcourus** | Core (tâches, HAL, conteneurs sans verrou), Launch (démarrage des pools, lecture ciblée) |
| **Design associé** | `docs/specs/P1/005-core-taches-threads/spec-technique/ordonnanceur.md` |

## 1. Périmètre

Cette spec couvre : le TaskGraph et le système de tâches plus récent qui le sous-tend ;
l'ordonnanceur bas niveau et ses workers ; les threads nommés (jeu, rendu, RHI) vus comme
destinations de tâches ; les pools de threads à file d'attente (travail long, I/O, arrière-plan) ;
les boucles parallèles ; le nombre de workers, les priorités et l'affinité, avec l'accent sur
macOS / Apple Silicon ; les primitives de synchronisation et les structures sans verrou du
socle ; l'instrumentation par tâche.

Elle laisse à d'autres specs : l'enchaînement des phases d'une frame et la synchronisation
jeu/rendu (`core-boucle-de-frame`), la file de commandes de rendu (`render-graph`), la mémoire et
les allocateurs (`core-memoire-conteneurs`). Les renvois sont signalés au fil du texte.

## 2. Rôle du système

1. **Exécuter** du travail asynchrone sur un ensemble de workers partagés par tout le moteur.
2. **Exprimer des dépendances** : une tâche attend des prérequis, peut engendrer des tâches
   imbriquées dont elle ne s'achève qu'après, et peut être enchaînée en file ordonnée.
3. **Router** certaines tâches vers un thread précis (jeu, rendu, RHI) au lieu d'un worker.
4. **Attendre** des tâches sans immobiliser inutilement un thread : en les exécutant soi-même
   (rétraction) ou en bloquant avec compensation du nombre de workers actifs.
5. **Paralléliser des boucles** en lots, avec participation du thread appelant.
6. **Fournir des pools** de threads dédiés au travail long, à l'I/O et à l'arrière-plan.
7. **Offrir les verrous, événements et files sans verrou** dont dépend tout le reste du moteur.
8. **Tracer** chaque tâche (création, lancement, début, fin, attente) pour les outils de profilage.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| TaskGraph | Première génération de tâches : graphe de dépendances, destinations par thread nommé | Aujourd'hui une façade de compatibilité au-dessus de la seconde génération |
| Système de tâches (Tasks) | Seconde génération : tâches à compteur de verrous, prérequis, imbrication, séquenceurs | Porte la logique de dépendances et d'attente |
| Ordonnanceur bas niveau | Moteur d'exécution : workers, files locales, file globale, vol, sommeil | Ne connaît ni prérequis ni threads nommés |
| Threads nommés | Threads dédiés : jeu, rendu, RHI | Chacun a des files propres, hors ordonnanceur |
| (pas de terme public) | séquenceur de tâches : chaîne de tâches non concurrentes entre elles | Présenté comme remplaçant léger des threads nommés |
| (pas de terme public) | jalon manuel : jalon déclenchable à la main, utilisable comme prérequis | Ne bloque aucun worker |
| (pas de terme public) | boucle parallèle : boucle exécutée par lots sur plusieurs workers | |
| (pas de terme public) | file de travail : pool de threads consommant une file prioritaire | Trois pools globaux : travail, I/O, arrière-plan |
| (pas de terme public) | workers de réserve : création ou réveil de workers supplémentaires quand un worker se bloque | Plafonné par un ratio |
| L'app de référence Insights | Outil de traces | Consommateur de l'instrumentation |

## 4. Flux de bout en bout

### 4.1 Lancer une tâche avec prérequis puis l'attendre (chemin nominal)

1. Un thread quelconque crée une tâche (via l'une ou l'autre génération) : un objet est alloué
   sur le tas, avec compteur de références (une référence pour l'appelant, une pour le système),
   un verrou initial « pas encore lancé » et le corps de la tâche stocké dedans.
2. Il ajoute des prérequis : pour chacun, la tâche s'enregistre dans la liste des suivants du
   prérequis (sous un petit verrou), augmente son compteur de verrous et conserve une référence
   sur le prérequis. Si le prérequis est déjà terminé, l'ajout échoue et le verrou est relâché.
3. Au lancement, le verrou initial est relâché. Si le compteur tombe à zéro, la tâche est planifiée.
4. Planification : selon la priorité étendue, la tâche part (a) en exécution immédiate sur le
   thread qui la débloque (« inline »), (b) vers la file d'un thread nommé, (c) vers
   l'ordonnanceur bas niveau.
5. Côté ordonnanceur : si le lanceur est un worker, la tâche va dans sa file locale (par
   priorité) ; sinon, ou si la file locale est pleine, dans la file globale (par priorité). Un
   worker endormi est réveillé selon la règle de réveil (§6.3).
6. Un worker exécute la tâche : il prend le droit d'exécution par un échange atomique unique,
   libère ses références de prérequis, positionne la « tâche courante » du thread, exécute le corps
   dans le contexte hérité de l'appelant, puis relâche son verrou d'exécution.
7. Si aucune tâche imbriquée n'est en attente, la tâche se ferme : la liste des suivants est
   fermée atomiquement et chaque suivant est débloqué. Le premier suivant devenu prêt est placé
   dans la file locale du worker courant (il sera pris ensuite sans réveil ni file globale) ; les
   autres vont à la file globale avec réveil. Les chaînes de fermeture profondes sont
   dépilées en itératif au-delà d'une profondeur de 128.
8. L'appelant qui attend la tâche tente d'abord de la rétracter (§6.4). S'il n'y parvient pas, il
   tourne brièvement (40 cessions de processeur) puis s'endort sur un compteur d'événements,
   réveillé à chaque changement d'état de la tâche pour retenter la rétraction.

### 4.2 Tâche destinée à un thread nommé

La tâche reçoit une priorité étendue désignant un thread nommé, une priorité haute ou normale, et
éventuellement la file « locale ». Au déblocage, elle est poussée dans la file du thread cible ; si
le lanceur est ce thread, c'est un simple ajout, sinon l'ajout peut réveiller le thread par un
événement (une seule fois tant que la file est non vide). Le thread nommé vide ses files dans son
propre code de boucle, tâche par tâche, et s'endort sur un événement s'il n'a plus rien.

### 4.3 Chemin « rien à faire »

Un worker sans travail passe par deux étapes : annoncer qu'il va dormir, revérifier les files, puis
valider le sommeil. Avant de s'endormir réellement, il tourne 53 itérations d'attente courte
(durée par itération propre à chaque worker, de l'ordre de plusieurs centaines à quelques milliers
de cycles) pour laisser une chance d'être réveillé par un simple échange atomique plutôt que par
un appel noyau. Il s'endort ensuite sur un événement individuel. Un thread nommé sans travail dort
sur un événement, sans rotation.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Lancer une tâche (corps, nom de débogage, priorité, prérequis) | tout le moteur | très haute | Deux API : récente (poignées typées avec résultat) et TaskGraph (classes de tâche, jalons de complétion) |
| entrée | Jalon manuel | tout le moteur | haute | Remplace l'événement système pour la signalisation entre tâches |
| entrée | Ajouter une tâche imbriquée à la tâche courante | corps de tâche | moyenne | Évite de bloquer un worker en fin de tâche |
| entrée | Séquenceur de tâches | systèmes à ressource partagée | moyenne | Exécution séquentielle sans thread dédié |
| entrée | Limiteur de concurrence | systèmes bornant leur parallélisme | moyenne | Créneaux libres dans une file bornée sans verrou |
| entrée | Boucle parallèle (taille, lot minimal, drapeaux, contextes par worker) | simulation, rendu, animation, etc. | haute | Participation du thread appelant |
| entrée | Travail asynchrone « fire and forget » à choix d'exécution (TaskGraph, thread nommé, thread dédié, pool) | gameplay, outils | moyenne | Enveloppe à promesse/futur |
| entrée | Travail en file de pool (priorité à 6 niveaux, rétractable) | I/O, outils | moyenne | |
| sortie | Résultat de tâche, état d'achèvement, attente avec ou sans délai | appelants | haute | Attente de toutes ou de n'importe laquelle |
| sortie | Événement « limite de sur-souscription atteinte » | outils | rare | Pour détecter les workers tous bloqués |
| sortie | Traces par tâche (création, lancement, début, fin, attente, relations) | outil de profilage | par tâche | Voir §10 |
| entrée | Démarrage / arrêt / redémarrage des workers, nombre, priorités, affinité, pile | boucle d'initialisation | une fois | Seul le thread de jeu peut le faire |

## 6. Modèle d'exécution

### 6.1 Deux générations, une relation de délégation

Le système récent détient la logique : compteur de verrous (prérequis puis imbrication), listes de
suivants, rétraction, séquenceurs, événements, traces. L'ordonnanceur bas niveau ne reçoit que des
objets « prêts » avec une priorité. Le TaskGraph est une couche de compatibilité : ses tâches et
ses jalons de complétion sont des tâches du système récent ; sa conversion des destinations
historiques (thread nommé + priorité de thread + priorité de tâche + file) en priorités étendues est
faite à la création. Ce que le TaskGraph conserve en propre : les threads nommés et leurs boucles,
les attentes qui pompent un thread nommé, l'API d'attache d'un thread externe comme thread nommé, et
une diffusion lente d'un appel à tous les threads. Il ne gère plus les workers anonymes : il
démarre l'ordonnanceur bas niveau et lui délègue tout.

### 6.2 Threads nommés et workers : qui exécute quoi

- Trois destinations nommées : RHI, jeu, rendu. Le « rendu » désigne soit un thread de rendu réel,
  soit le thread de jeu quand le rendu n'est pas threadé. Ce choix est un réglage global lu au
  moment de planifier.
- Chaque thread nommé a **deux files** (principale et locale), chacune à **deux priorités**
  (haute et normale), un événement de réveil, une garde contre la réentrance de sa boucle et des
  drapeaux de sortie. La file « locale » sert à pomper un sous-ensemble de tâches pendant une
  attente sans exécuter tout le reste.
- Les threads nommés **ne passent pas par l'ordonnanceur** : leurs tâches sont exécutées par la
  boucle de leur propre thread. Le thread de jeu est un thread externe attaché ; le rendu et le RHI
  sont créés ailleurs (hors périmètre) puis attachés.
- Les workers sont répartis en **deux familles** : premier plan et arrière-plan. Les workers
  d'arrière-plan peuvent exécuter toutes les priorités ; ceux de premier plan ne prennent jamais les
  priorités d'arrière-plan. Priorités de tâche : deux de premier plan (haute, normale), trois
  d'arrière-plan (haute, normale, basse), plus une valeur « hériter de la tâche lanceuse ».
- Priorité de thread des workers : légèrement sous la normale pour le premier plan, sous la normale
  pour l'arrière-plan. Par défaut, une tâche d'arrière-plan exécutée à la racine par un worker
  abaisse temporairement la priorité de son thread pour la durée de la tâche, puis la rétablit
  (deux appels système par tâche concernée).
- Dimensionnement par défaut : nombre de workers = cœurs physiques moins un, plafonné à 4 pour un
  jeu (sans plafond pour l'éditeur), jamais moins de 2. **Origine du plafond (lu)** : il est écrit
  en dur dans le calcul générique du nombre de workers, utilisé par macOS ; les implémentations
  Windows et Linux ont leur propre calcul, sans plafond pour un jeu (plafond de 4 seulement pour un
  serveur dédié ; sur ces deux systèmes : cœurs logiques moins 2 si l'hyperthreading est présent,
  sinon cœurs moins 1). Le plafond de 4 touche donc la plateforme de référence, pas les autres.
  Réglages : aucun réglage direct du total ; une limite à la compilation, une commande de console
  qui masque des workers par banque pour le tuning (la documentation de la commande recommande de
  figer ensuite la valeur dans le code de plateforme), le nombre de workers de premier plan en ligne
  de commande, et une configuration de threads par rôle (priorité, affinité) lue dans la
  configuration du moteur ou posée par commande, appliquée **en redémarrant l'ordonnanceur** après
  avoir immobilisé le thread de rendu. Les réglages de ratio, de priorité dynamique, de création à
  la demande et de pile ne sont lus qu'après la création initiale des workers : s'ils ont été
  modifiés, les workers sont donc détruits puis recréés au démarrage. Règle : un petit nombre de workers est de premier plan, le reste est d'arrière-plan, avec au moins un worker de chaque famille. Résultats : 4 workers donnent 2 de premier plan et 2 d'arrière-plan ; 3 workers donnent 1 et 2 ; 2 workers donnent 1 et 1. Sur la machine de référence, où un jeu est plafonné à 4 workers, seuls 2 workers sur 4 sont donc de premier plan ; les 2 autres, d'arrière-plan, exécutent toutes les priorités. Chaque famille peut en outre disposer de threads supplémentaires gardés en réserve, jusqu'à deux fois son nombre normal. Les threads sont créés à la demande sur
  poste de bureau.

### 6.3 Création, files, vol, réveil

- Chaque worker (et le thread de jeu) possède une **file locale par priorité**, tableau borné
  (1 024 créneaux par priorité sur macOS ; 512 en mode d'économie mémoire), tampon circulaire dont
  chaque créneau est aligné sur deux lignes de cache. Le propriétaire empile et dépile à la même
  extrémité (ordre **dernier entré, premier sorti**) ; les voleurs prennent à l'extrémité opposée,
  donc la tâche la plus ancienne. Un voleur qui trouve un créneau en cours de vol par un autre
  reboucle en tournant sans limite (la limite de tentatives avec cession est désactivée à la
  compilation). Sur Apple Silicon la ligne de cache fait 128 octets : un créneau occupe 256 octets,
  soit environ 256 Ko par priorité et 1,25 Mo par file locale (cinq priorités), par worker et pour
  le thread de jeu (constat calculé d'après les tailles lues). Si la file locale est pleine,
  l'élément déborde vers la file globale de même priorité : file sans verrou à plusieurs
  producteurs et consommateurs faite de nœuds de 1 024 pointeurs, protégée par des pointeurs de
  danger dont chaque file locale détient un enregistrement par priorité (alignés sur deux lignes de
  cache). Au plus 1 024 files locales peuvent être enregistrées ; aucune ne l'est jamais retirée
  avant l'arrêt global.
- Ordre de prise d'un worker : pour chaque priorité, de la plus haute à la plus basse, d'abord le
  vol dans la file locale du thread de jeu puis sa propre file puis la file globale de cette
  priorité ; **toutes les priorités sont ainsi épuisées sur ces trois sources proches avant le
  moindre vol** dans les files des autres workers. Dans la phase de vol, la boucle est organisée
  par file puis par priorité : elle prend, dans la première file qui contient quelque chose, la
  tâche de plus haute priorité qu'elle y trouve, sans comparer les priorités d'une file à l'autre.
  **Le parcours des files commence toujours à la
  première file enregistrée** (celle du thread de jeu, créée la première) : l'indice aléatoire
  mémorisé est avancé mais ne sert pas de point de départ à la boucle, il ne randomise donc pas
  la victime. Le coût d'une recherche infructueuse est linéaire en nombre de files × priorités.
  La localité prime donc sur la priorité : une tâche normale locale (ou de la file globale) est
  exécutée avant une tâche haute encore en attente dans la file d'un autre worker ; et, pendant un
  vol, une tâche de priorité basse située dans une file d'indice faible est prise avant une tâche
  haute située dans une file d'indice plus élevé.
- Le thread de jeu a toujours sa file locale, mais ne la dépile jamais lui-même : tout lancement
  depuis le thread de jeu force un réveil de worker.
- Un worker d'arrière-plan lance toujours vers lui-même en local ; un lancement de tâche
  d'arrière-plan depuis un worker de premier plan va en file globale avec réveil obligatoire. Les
  workers de réserve envoient toujours en file globale avec réveil.
- **Réveil** : un seul worker est réveillé par lancement (sauf besoin explicite) ; si aucun worker de
  la famille visée ne dort et que la tâche est de premier plan, la famille d'arrière-plan est
  sollicitée. Un thread externe qui lance (non worker) publie un drapeau « réveil en cours »
  entouré de barrières mémoire (asymétriques quand la plateforme les offre) pour que l'arrêt ou le
  redémarrage ne perde pas de réveil.
- **Sommeil et réveil (lu en détail)** : un worker inactif s'inscrit d'abord comme « en pré-attente »
  par une seule opération atomique sur un état partagé de 64 bits (pile de dormeurs, nombre de
  pré-attentes, signaux en attente, compteur anti-ABA), revérifie les files, puis valide le sommeil
  ou récupère un signal déjà posé. Les deux familles de workers ont chacune leur état. Un lanceur
  qui notifie dépile un dormeur (un seul par défaut), ou convertit une pré-attente en signal sans
  appel noyau. Seul un dormeur réellement endormi déclenche un événement individuel : le coût noyau
  est évité si le worker est encore en train de tourner. Avant le sommeil, la rotation d'attente
  utilise sur ARM une boucle d'instructions d'indication de céder, dont la durée dépend de la
  fréquence du cœur (aucun compteur de cycles lisible en mode utilisateur sur ARM) ; sur x86 elle est
  calibrée sur un compteur de cycles. Les workers de réserve ont une pile d'attente distincte
  (compte de threads actifs dans l'état) et se mettent en veille dès que le ratio retombe.
- Le coût de planification d'une tâche déjà prête est : une allocation de tâche (bloc de 256 octets
  maximum pris dans des paquets de blocs avec cache par thread, sinon allocateur général) ; quelques
  opérations atomiques (verrou, état, file) ; éventuellement un réveil noyau. L'état de la tâche
  tient dans un mot machine (état, priorité, drapeaux, pointeur de nom de débogage tronqué).

### 6.4 Attente : rétraction, attente active, sur-souscription

- **Rétraction** : celui qui attend une tâche tente de l'extraire du système et de l'exécuter lui-même.
  Si la tâche est bloquée par des prérequis, il tente d'abord de rétracter ceux-ci, récursivement
  (profondeur plafonnée à 200), puis exécute la tâche, puis rétracte ses tâches imbriquées. Les
  prérequis dont la rétraction échoue sont « consommés » et ne seront pas retentés dans cet appel.
  Un drapeau par tâche peut l'exclure de la rétraction. L'attente sur une tâche en cours
  d'exécution par le même thread est détectée comme interblocage fatal.
- **Attente bloquante** : après la rétraction, rotation courte puis sommeil sur un événement qui
  est notifié à chaque changement d'état (planifiée ou fermée) pour retenter la rétraction.
- **Threads nommés** : attendre depuis un thread nommé peut pomper les tâches de ce thread jusqu'à
  ce que la tâche attendue soit finie (une tâche de retour est ajoutée en suivant de la tâche
  attendue). Pomper n'est pas systématique : c'est le comportement par défaut du TaskGraph, un
  réglage en lecture seule le généralise pour le système récent. Par défaut, une attente du système
  récent sur un thread nommé ne pompe pas, ce qui expose à l'interblocage si la tâche attendue est
  destinée à ce même thread.
- **Sur-souscription** : toute attente bloquante sur un événement système depuis un worker
  (attente d'événement, événement manuel) prévient l'ordonnanceur, qui augmente un compteur de
  compensation : un thread de réserve est réveillé ou créé pour garder le nombre de workers actifs.
  Plafond : ratio 2,0 du nombre normal par famille. Au-delà, un événement public signale la limite.
  À la fin de l'attente, les threads excédentaires se remettent en réserve dès qu'ils ont fini leur
  tâche en cours. Les attentes sur verrou n'entrent pas dans ce mécanisme (jugées trop courtes), ni
  l'endormissement d'un worker inactif, ni la création de thread.
- **Priorité** : la priorité d'un thread ne remonte pas l'attente. Une tâche haute en attente d'une
  tâche basse n'a pas de mécanisme d'héritage : seule la rétraction (exécuter la tâche basse soi-même)
  limite l'inversion.

### 6.5 Boucles parallèles

- Le nombre de tâches auxiliaires est : min(workers actifs, (N + lot minimal / 2) / lot minimal),
  +1 si l'appelant n'est pas un worker (il participe), plafonné au nombre de cœurs logiques, au
  moins 1. En mode mono-tâche ou si N ≤ 1, tout est exécuté sur le thread appelant.
- En mode équilibré, la taille de lot est choisie pour obtenir entre environ 1 et 6 lots par worker :
  on essaie 6 lots par worker, puis 5, … jusqu'à ce que le nombre de lots atteigne le nombre de
  workers. En mode « déséquilibré », un lot = un élément (distribution fine, plus de synchronisation).
- Les lots sont pris par un compteur atomique partagé. Le premier worker auxiliaire est lancé
  **avant** le travail préalable de l'appelant ; chaque worker lancé relance le suivant tant qu'il
  reste au moins deux lots (propagation en chaîne, pas un lancement massif). L'appelant garde le
  dernier lot pour éviter un événement s'il termine le dernier. Sinon il attend un événement
  manuel, qui entre dans la sur-souscription (réglage global pour l'interdire).
- Priorité : tâche haute si le lanceur est un thread latence-sensible (jeu, rendu, RHI, UI,
  initialisation statique) ; arrière-plan normal si demandé ; sinon héritée. Les tâches
  d'arrière-plan s'interrompent et se replanifient après 8 ms pour laisser passer des tâches plus
  prioritaires.
- Option de pomper le thread de rendu pendant l'attente (attente par tranches d'1 ms).
- Les données partagées sont allouées sur un allocateur linéaire concurrent, les tâches
  auxiliaires sont des sous-objets préalloués (pas d'allocation par worker).

### 6.5 bis Séquenceurs et limiteur de concurrence

- **Séquenceur** : un pointeur atomique vers la dernière tâche du séquenceur et un compteur de tâches. Une tâche
  de séquenceur a un verrou supplémentaire jusqu'à ce que ses prérequis soient finis ; à ce moment
  seulement (et non à la création) elle prend sa place : échange atomique du pointeur de dernière
  tâche, puis enregistrement comme suivant de la précédente. L'ordre est donc celui du déblocage, pas
  celui du lancement, dès qu'il y a des prérequis. Si la précédente est déjà finie, la tâche est
  planifiée directement. Chaque tâche de séquenceur est une tâche complète (allocation, ordonnancement) :
  une chaîne de n tâches coûte n planifications en série, le suivant étant pris en file locale du
  worker qui finit le précédent. Un séquenceur garde une référence sur sa dernière tâche (libérée à son
  remplacement ou à sa fin) et fournit une attente de vidage fondée sur le compteur d'événements. Une
  pile de séquenceurs en cours d'exécution par thread permet de savoir si le code courant s'exécute dans un séquenceur donné (seul le
  sommet de pile compte). La barrière à la fin de chaque tâche publie les données produites au
  suivant, d'un thread à l'autre, sans autre synchronisation.
- **Limiteur de concurrence** : N créneaux numérotés dans une file bornée sans verrou (bibliothèque
  tierce) ; les travaux poussés vont dans une liste sans verrou FIFO. Un push prend un créneau libre
  s'il y en a et lance une tâche ordinaire (file globale avec réveil) ; en fin de travail, le worker
  récupère le prochain travail et le lance en file locale **sans réveil** (affinité de cache), et
  tout travail supplémentaire trouvé repart avec réveil. Le créneau suit un travail et peut changer
  de thread d'un travail à l'autre. Une attente de fin parcourt les créneaux, rétracte et exécute
  elle-même les travaux déjà planifiés (pour éviter l'interblocage quand tous les workers sont pris
  par autre chose), reboucle tant qu'il en reste, puis attend un événement unique (le jalon de fin
  est lui aussi à usage unique : une fois à zéro il ne se réarme pas). Chaque travail poussé alloue
  un objet à compte de références sur le tas.

### 6.6 Pools de threads à file d'attente

Trois pools globaux : travail général, I/O, arrière-plan. Hors éditeur, le pool général n'a pas de
threads propres : il planifie sur l'ordonnanceur bas niveau (travail rétractable, priorité
mappée). En éditeur, un grand pool est adossé à l'ordonnanceur et le pool général en est une
vitrine à concurrence limitée. Le pool I/O compte 4 threads (2 sur serveur) à priorité au-dessus
de la normale et pile de 96 Ko ; le pool d'arrière-plan en compte 2 (1 sur serveur) à la priorité
la plus basse. Un pool classique garde une file prioritaire (6 niveaux) sous une section
critique unique, une pile de threads libres, et réveille le thread le plus récemment endormi (cache
chaud) ; chaque thread du pool dort sur un événement.

### 6.7 Priorités et affinité par plateforme (Apple en premier)

- **Priorités (lu)** : traduites en valeurs de planification de la plateforme ; sur Apple, du plus
  bas au plus haut : 20, 25, 30, 31, 37, 45, 47. Le thread de rendu demande le niveau critique (47),
  le RHI le niveau « le plus haut » (45), les workers de premier plan 30 et d'arrière-plan 25, le
  pool d'arrière-plan et le pool I/O leurs niveaux propres. Elles sont appliquées par l'interface de
  planification des threads POSIX, en conservant la politique courante du thread. Le réglage de la
  priorité du thread **appelant** (utilisé pour le thread de jeu au démarrage) **n'est pas
  implémenté sur macOS** : l'appel est un no-op générique, quelle que soit la valeur demandée.
  Le thread de jeu n'en reste pourtant pas à la priorité par défaut : sur macOS il tourne sur un
  thread dédié, séparé du thread principal de l'application (choix fixé à la compilation), et ce
  thread se donne lui-même, à son démarrage, la priorité 45 par l'interface POSIX, en gardant sa
  politique de planification courante (c'est la valeur du niveau « le plus haut » de la liste
  ci-dessus). Sur Windows, jeu, rendu et RHI demandent tous « au-dessus de la normale ».
  L'effet réel de ces valeurs sur le planificateur d'Apple Silicon est du comportement de
  l'OS, non lisible dans le source du moteur [à mesurer sur la machine de référence]. La lecture
  des en-têtes de macOS ajoute un fait (voir 6.9) : demander une priorité par cette interface
  POSIX met le thread **définitivement hors** du système de classes de qualité de service. Les
  workers de l'app de référence, qui passent par elle, n'ont donc aucune classe de qualité de service, et le
  thread de jeu non plus, puisqu'il se donne lui aussi une priorité par cette interface
  [déduit de l'en-tête et de la lecture ci-dessus].
- **Cœurs (lu)** : le comptage s'obtient par la requête du système sur les cœurs physiques ; sur
  Apple Silicon, sans multithreading simultané, physiques et logiques sont égaux et le total mêle
  cœurs de performance et d'efficacité [constat d'après le code ; la valeur renvoyée par l'OS
  est constatée sur la machine de référence : 12 cœurs physiques et 12 logiques, soit 8 de
  performance et 4 d'efficacité mêlés, voir 6.9]. Sur cette machine, le calcul du nombre de
  workers lu plus haut donne donc 4 pour un jeu (onze cœurs, plafonnés à 4), sans égard au type
  de cœur. Un recensement de tous les fichiers de la couche plateforme, du module
  Core, de Launch et des programmes ne trouve **aucune** lecture de niveaux de performance
  (cœurs P/E), **aucune** classe de qualité de service et **aucun** état thermique ou de mode
  basse consommation sur macOS (ces deux derniers n'existent que pour iOS, hors cible). La limite de
  cœurs en ligne de commande n'est pas honorée par macOS (seuls Windows et Linux la lisent). Un
  drapeau permet de compter les cœurs logiques à la place des physiques.
- **Affinité (lu)** : les masques par rôle valent « aucune contrainte » sur Mac. Le réglage
  d'affinité de thread de macOS transmet le masque comme **étiquette** de regroupement (un groupe de
  threads de même étiquette est placé de préférence ensemble) et non comme ensemble de cœurs ; il
  n'est appelé que si le masque diffère de « aucune contrainte », donc jamais par défaut, y compris
  pour les workers. L'interface plus récente d'affinité par groupe de processeurs retourne « non
  pris en charge » sur macOS. La garantie réelle sur Apple Silicon, où le placement est décidé
  par l'OS, reste à mesurer [à mesurer] ; l'en-tête de la plateforme dit seulement que c'est
  une indication (voir 6.9). Sur iOS (hors cible), des masques par nombre de
  cœurs existent, ce qui confirme que le moteur sait en poser quand il le veut.
- Sous Windows : prise en compte des groupes de processeurs ; les workers au-delà du premier groupe
  ne sont pas épinglés ; priorité des threads de rendu, RHI et jeu au-dessus de la normale. Sous
  Linux : le calcul du nombre de workers est identique à celui de Windows ; le reste (priorités,
  affinité) n'a pas été lu en détail.
- Pile par défaut d'un thread sur Mac : 4 Mo ; pile du pool I/O : 96 Ko ; thread RHI : 512 Ko.
- **Thread de rendu (survol, hors périmètre)** : créé hors de l'ordonnanceur avec la priorité
  critique d'Apple ; le réglage de réveil périodique a pour valeur déclarée 1 ms, mais **cette
  valeur n'est jamais appliquée au démarrage** : le rappel de changement qui active le sondage
  n'est exécuté que lorsque quelqu'un modifie le réglage (console, fichier de configuration,
  ligne de commande) ; l'enregistrement du réglage n'exécute pas le rappel, et les
  deux variables globales qu'il pilote valent « sondage coupé » et −1 à l'initialisation. Par
  défaut, le thread de rendu inactif attend donc **sans limite de temps** et est réveillé
  explicitement par les lanceurs ; il ne sonde que si le réglage est changé en cours de route ou
  fixé par configuration. Quand le sondage est actif, il se réveille à la période choisie pour
  interroger sa file, et le moteur le réveille de force avant le dessin d'une scène. Aucun fichier
  de configuration du moteur lu ne fixe ce réglage. Conclusion tirée de la lecture de l'enregistrement des réglages de console, du chargement de configuration et de l'initialisation des deux variables. Le chemin de démarrage a été relu le 2026-11-17 : le rappel n'est appelé que par la modification d'un réglage ; aucun fichier de configuration, de profil ou de plugin livré avec le moteur ne fixe ce réglage ; aucun autre chemin ne l'appelle. Reste seulement une configuration ou une ligne de commande propre à un projet, hors du source livré : le constat vaut pour un moteur non configuré. Le thread RHI est créé avec 512 Ko de pile.

### 6.8 Primitives de synchronisation et files sans verrou

- Verrous de base : mutex d'un octet non équitable (rotation de 40 itérations avec cession, puis
  parking par adresse), mutex d'un mot, mutex récursifs, partagés/exclusifs ; section critique
  historique sur Mac = mutex récursif Apple.
- **Parking par adresse (lu)** : table de hachage globale, taille initiale de 32 seaux, croissant par
  puissances de deux, dont les anciennes versions ne sont jamais libérées ; chaque seau est une file
  de threads protégée par un mutex d'un mot ; chaque thread qui attend possède un nœud (une ligne de
  cache) avec un événement manuel et un compteur de références, recyclé par une liste libre sous
  mutex. Une attente évalue une condition sous le verrou du seau puis dort ; un réveil en sort un
  (ou plusieurs) en FIFO. Les attentes sur verrou, mutex d'un mot et compteur d'événements en
  dépendent. Sur Apple, l'événement du nœud est la version générique (condition + mutex) : un réveil
  coûte donc une signalisation de condition en plus de la gestion du seau.
- Mutex d'un mot : rotation de 40 itérations puis file de nœuds sur la pile du thread qui attend,
  chaînés par pointeurs, dépilés sous un verrou de file ; non équitable.
- Mutex récursif / section critique sur Mac : verrou d'OS non équitable avec rotation adaptative
  (disponible à partir de macOS 15, version dégradée sinon), identifiant de thread et compteur de
  récursion ; verrou partagé/exclusif = verrou lecture-écriture POSIX.
- Événements : événement système manuel/auto, événement manuel léger (condition + mutex sur
  Apple, pas d'attente par adresse du noyau), compteur d'événements pour attente sans perte de réveil.
- Structures : file à un consommateur à vider en bloc, file MPSC, file MPSC fermable, file SPSC,
  liste sans verrou à compteur anti-ABA, allocateur sans verrou de blocs de taille fixe avec cache
  par thread, file bornée sans verrou (créneaux du limiteur), file de tâches de thread nommé à
  blocage.
  Détails lus : (a) la file MPSC non intrusive alloue un nœud par élément et libère le nœud sentinelle
  à chaque retrait ; (b) la file SPSC non bornée recycle ses nœuds consommés (cache interne) et ne
  libère qu'à la destruction ; (c) la file MPSC fermable alloue un nœud par élément, ne se consomme
  qu'une fois, en bloc, en FIFO ; (d) la liste sans verrou (pile et FIFO) utilise des liens
  indexés dans un pool global jamais libéré, plafonné à 2 puissance 26 liens (soit 67,1 millions) (au-delà, arrêt fatal), un
  compteur anti-ABA de 38 bits dans le mot de 64 bits, et un nœud-lien par élément même pour une
  file de pointeurs ; (e) la file des threads nommés est une file FIFO par priorité sur ces liens
  plus un masque de threads endormis dans un état unique : un ajout réveille un dormeur choisi par
  le bit le plus bas, un retrait en attente s'inscrit comme dormeur ; (f) l'allocateur de blocs fixes
  distribue par paquets en cache par thread (paquet partiel et paquet plein), les paquets pleins
  retournent à une pile globale, la mémoire n'est jamais rendue ; un bloc libéré par un autre thread
  que son allocateur change de cache.
- Les attentes sur verrou désactivent explicitement la sur-souscription.

### 6.9 Fait de plateforme : topologie et placement sur la machine de référence (macOS, Apple Silicon)

Cette section ne décrit pas de l'app de référence, qui n'utilise rien de ce qui suit sur macOS (TSK-F6) : c'est
un **fait de plateforme**, lu dans le SDK de macOS installé sur la machine (macOS 27.0) et
constaté sur la machine de référence (MacBook Pro M2 Max). Chaque fait dit sa source :
**en-tête** (commentaire de documentation du SDK), **manuel** (page de manuel installée),
**constaté** (réponse de la machine à une lecture sans privilège, compte ordinaire),
**non établi**. Aucun programme de charge ni de mesure n'a été lancé ; seules des lectures ont
été faites.

**Topologie.**

| Fait | Valeur | Source |
|------|--------|--------|
| Niveaux de cœurs | 2 | constaté ; la clé est décrite en en-tête |
| Niveau 0, nommé « Performance » | 8 cœurs (physiques = logiques : pas de multithreading simultané) ; cache de niveau 1 de 192 Kio pour les instructions et 128 Kio pour les données ; cache de niveau 2 de 16 Mio ; 4 cœurs se partagent un cache de niveau 2, donc deux groupes de 4 | constaté |
| Niveau 1, nommé « Efficiency » | 4 cœurs ; niveau 1 : 128 Kio d'instructions, 64 Kio de données ; niveau 2 de 4 Mio partagé par les 4, donc un seul groupe | constaté |
| Cache de niveau 3 | **aucun cache de niveau 3 annoncé par le système** : les clés de niveau 3 répondent vide. La clé qui dit quels niveaux partagent un même cache de niveau 2 est absente, ce qui, d'après l'en-tête, veut dire qu'aucun niveau n'en partage avec un autre. Un éventuel cache placé ailleurs dans la puce n'est pas décrit par ces clés : non établi | constaté ; en-tête |
| Ordre des niveaux | le niveau 0 est toujours le plus performant ; les niveaux se numérotent de 0 au nombre de niveaux moins 1 | en-tête |
| Cœurs « disponibles » et « maximum » | l'en-tête distingue les cœurs disponibles dans le mode de gestion d'énergie courant et le maximum possible depuis le démarrage ; ici les deux valent 8 et 4 | en-tête ; constaté |
| Total des cœurs | 12, par les clés non qualifiées (processeurs, physiques, logiques, actifs) : elles mêlent les deux niveaux | constaté |
| Ligne de cache ; page | 128 octets ; 16 384 octets | constaté (la ligne de cache est décrite en en-tête) |
| Clés de cache **non qualifiées** | elles donnent les valeurs du niveau d'**efficacité** (64 Kio, 128 Kio, 4 Mio), pas celles du niveau de performance : piège de lecture | constaté ; la raison n'est pas documentée |
| Numérotation des cœurs, vue du firmware | cœurs 0 à 3 : type efficacité, un groupe ; cœurs 4 à 7 : type performance, premier groupe ; cœurs 8 à 11 : type performance, second groupe | constaté, par lecture de l'arbre de description matérielle (outil `ioreg`), sans privilège ; **interface non documentée en en-tête** : sa stabilité d'une version à l'autre est non établie |
| Numéro du cœur courant d'un thread | une fonction POSIX le donne, dans l'intervalle de 0 au nombre de processeurs ; la valeur peut être périmée dès son retour | en-tête |
| Nom de l'ordonnanceur du noyau ; cœurs recommandés | le noyau se déclare de type « edge » ; un masque de cœurs recommandés vaut 4095 (douze bits, tous recommandés) | constaté ; **aucune documentation lue** : sens et usage non établis |

Tout ce tableau se lit sans privilège ; les clés par niveau et les clés non qualifiées sont toutes
décrites en en-tête, et le manuel de l'outil d'interrogation ne les liste pas (manuel).

**Classes de qualité de service.** Cinq classes demandables, plus « non spécifiée » (en-tête) :

| Classe | Valeur | Ce que l'en-tête en dit |
|--------|--------|-------------------------|
| interactive pour l'utilisateur | 0x21 | travail critique pour l'interaction (boucle d'événements, dessin, animation) ; demande presque toute la bande passante CPU et d'entrées-sorties même en cas de contention ; « pas économe en énergie pour de grosses tâches » ; usage à limiter |
| initiée par l'utilisateur | 0x19 | en dessous de la précédente, au-dessus du reste ; opérations assez courtes pour que l'utilisateur attende ; pas économe non plus |
| défaut | 0x15 | classe d'un thread créé sans attribut de classe ; « pas faite pour classer un travail », seulement pour propager ou restaurer |
| utilitaire | 0x11 | l'utilisateur n'attend pas le résultat sur-le-champ ; à exécuter de façon économe en énergie et en chaleur |
| arrière-plan | 0x09 | travail que l'utilisateur ignore ; en dessous de tout ; manière la plus économe |

- **Ce que chaque classe promet (en-tête).** Une classe fixe une priorité maximale de
  planification pour sa bande, plus des caractéristiques de latence de minuteur, de débit CPU,
  de débit d'entrées-sorties et de réseau. Toutes reçoivent des ressources au mieux ; la
  dégradation n'apparaît qu'en cas de contention, proportionnellement à la classe. Les classes
  « utilisateur » visent le débit maximal ; les autres visent l'efficacité énergétique et
  thermique **même sans contention**. Une classe ne permet pas de dépasser les limites posées
  au processus entier.
- **Sur quels cœurs un thread de chaque classe peut tourner : non établi.** Aucun en-tête et aucune
  page de manuel lus ne le dit ; ils ne parlent même pas de cœurs d'efficacité. Que l'arrière-plan
  reste sur les cœurs d'efficacité et que les classes hautes préfèrent ceux de performance est une
  idée courante, **non lue ici** [à mesurer : voir la liste en fin de section].
- **Priorité relative** dans la classe : un décalage négatif de 0 à −15 par rapport au maximum de la
  classe, propre au processus (en-tête).
- **Où la poser** : sur le thread courant, ou **dans les attributs de création** d'un thread (il
  naît alors dans sa classe) ; la classe demandée se relit sur n'importe quel thread (en-tête).
- **Exclusion avec l'interface POSIX de priorité** (en-tête) : appeler la fixation de politique et
  de priorité POSIX sur un thread, jugée « incompatible » avec les classes, **annule** la classe ;
  le thread est alors **définitivement sorti** du système de classes, et toute demande de classe
  ultérieure échoue avec une erreur de permission. C'est l'un ou l'autre, par thread.
- **Élévation contre l'inversion de priorité** (en-tête) : on peut élever **temporairement** un
  autre thread à la classe et à la priorité d'un travail en attente qui dépend de lui ; il tourne
  alors au maximum de ses demandes et des élévations en cours ; l'élévation n'est visible dans
  aucune lecture de la classe ; oublier de la terminer laisse le thread élevé **définitivement** et
  fuit la ressource. Cela touche Q-6.
- **Au-dessus du thread** : l'outil de politique de tâche (manuel) montre que le système borne aussi
  un processus entier (plafonds utilitaire, arrière-plan, maintenance ; paliers de débit et de
  latence). L'interface de bas niveau offre deux politiques de thread de paliers de latence et de
  débit ; l'en-tête de la politique de tâche définit six paliers, numérotés de 0 à 5 pour chacune
  des deux, et en fixe un par défaut au lancement (le palier 3). Ce que l'en-tête **ne documente
  pas** est le sens de chaque palier en temps : non établi.
- **Temps réel** : une politique de contrainte de temps existe (période, durée de calcul, échéance,
  en unités de temps absolu), décrite en en-tête pour des
  threads à échéance temps réel. Sur quels cœurs elle place : non établi.
- **Groupes de travail** (en-tête) : un thread peut **rejoindre** un groupe pour que le système
  sache qu'il coopère à une charge ; rejoindre et quitter sont sûrs en temps réel. Un type
  « parallèle » existe, ainsi qu'une fonction qui donne **la recommandation du système pour le
  nombre maximal de threads** d'une charge, selon le matériel et le groupe, sans tenir compte de la
  charge courante. La valeur renvoyée sur la machine de référence n'a pas été lue (il faudrait un
  programme) : non établie. Les groupes « à intervalle » ne sont admis, pour l'instant, que pour
  l'audio (en-tête). L'effet d'un groupe sur le placement : non établi.

**Épinglage strict : aucun n'est exposé.**
- L'unique réglage d'affinité de thread est une **étiquette** : les threads qui la partagent sont
  placés pour **partager un cache de niveau 2 si possible** ; l'en-tête le qualifie d'**expérimental**
  et d'indication au planificateur. Ce n'est pas un ensemble de cœurs (en-tête).
- Aucune interface de masque ou d'ensemble de cœurs par thread n'apparaît dans les en-têtes du SDK
  (recherche des noms usuels : seules des occurrences sans rapport, de traçage, et l'affectation
  ci-dessous).
- Les ensembles de processeurs : l'affectation d'un **processeur** à un ensemble existe encore dans
  les définitions de l'interface du noyau, sous un commentaire qui dit que toute cette famille sera
  « probablement retirée ». L'affectation d'un **thread** à un ensemble (et sa lecture) est, elle,
  marquée « retirée du noyau » dans les mêmes définitions : le côté serveur du noyau la saute,
  bien que l'en-tête des actions sur threads en déclare encore la fonction. Ni l'une ni l'autre ne
  se considère (en-tête).
- Un épinglage qui existerait sans être documenté ne se découvre pas par la lecture, et rien n'a
  été essayé : **non établi** au sens strict, mais rien de documenté ne l'offre. Le design doit
  supposer qu'un thread peut migrer.
- Sur cette machine, l'étiquette aurait pour sens de grouper des threads dans un même groupe de
  4 cœurs de performance (un même cache de niveau 2 de 16 Mio) ; son effet réel sur Apple Silicon
  est [à mesurer].

**Ce que cette lecture établit sur l'orientation du placement par les classes de qualité de service**
(règle T-CPU-4 de `docs/regles/03-techniques-de-pointe.md`) : les classes sont le **seul levier documenté** qui distingue le
travail critique du travail d'arrière-plan, et l'épinglage strict est bien absent des interfaces
documentées. Mais elles déclarent une **intention** (priorité, latence, énergie), jamais un cœur :
aucune documentation lue ne lie une classe à un type de cœur. Le design peut donc exprimer « ce
travail est critique pour la latence » ou « ce travail est de l'arrière-plan », pas « sur ce
cœur ». L'étiquette d'affinité est le second levier, plus faible. La formule de la règle est donc à
nuancer : le placement n'est pas piloté, il est **influencé** ; la part de l'influence est à mesurer.

**Ce que cela impose ou permet au design** (sans solution) :
- Le moteur connaît la topologie par niveau, et sa variation selon le mode d'énergie : les clés
  documentées l'offrent (niveaux, cœurs par niveau, caches, partage de cache de niveau 2). Le total des cœurs mêle les niveaux et ne suffit pas à dimensionner ;
  les tailles de cache à utiliser sont celles **du niveau** du cœur concerné, pas des clés non
  qualifiées. Il faut prévoir un seul niveau (autres plateformes, machines homogènes).
- Un thread qui reçoit une priorité POSIX perd sa classe : le choix est à faire **par rôle de
  thread** (EX-6, EX-13), et la classe est posée avant toute priorité POSIX.
- Vérifier l'application (EX-13) est possible : la classe se relit, et le cœur courant donne un
  échantillon de placement, périmé dès qu'il est lu.
- Les cœurs d'efficacité forment un groupe à part : caches de données de 64 Kio, un L2 de 4 Mio qui
  n'est pas celui des cœurs de performance. Une tâche volée par un worker d'efficacité s'exécute dans
  ces conditions ; le coût d'un transfert de travail entre les trois groupes (deux de performance,
  un d'efficacité) est à mesurer.

**À mesurer sur la machine de référence** (par le design et ses bancs, pas par cette lecture) :
(1) le cœur courant relevé pour des threads de chaque classe, en charge légère puis pleine, avec et
sans priorité relative ; (2) l'effet de l'étiquette d'affinité sur le groupe de cœurs occupé ;
(3) la valeur de la recommandation du nombre de threads d'un groupe de travail ; (4) l'effet du mode
basse consommation sur le nombre de cœurs « disponibles » ; (5) le comportement d'un thread resté à
la classe par défaut, ou sorti du système de classes par une priorité POSIX ; (6) le coût d'un
réveil sur un cœur d'efficacité comparé à un cœur de performance ; (7) la stabilité de la
numérotation du firmware d'une version de macOS à l'autre ; (8) si le numéro rendu par la fonction
qui donne le cœur courant suit la numérotation de l'arbre matériel : rien ne l'établit.

## 7. Mémoire

- **Par tâche** : une allocation (corps + compteur + verrou + deux listes à capacité inline d'un
  élément + objet bas niveau + événement de changement d'état + identifiant de trace). Les tâches
  de 256 octets ou moins utilisent un allocateur de blocs fixes à cache par thread (paquets de blocs,
  jamais rendus à l'OS) ; les plus grosses l'allocateur général ; les tâches TaskGraph et les données de boucle parallèle
  utilisent un allocateur linéaire concurrent par blocs de 64 Ko. Les jalons de complétion du TaskGraph ont un
  allocateur à taille fixe avec cache par thread. Les listes de prérequis et de suivants dépassent
  leur capacité inline dès le deuxième élément (allocation tas supplémentaire).
- **Par lancement** : le corps est déplacé dans l'objet ; l'objet bas niveau tient sur une ligne de
  cache. Le contexte hérité (traçage, tag, etc.) est capturé à la création.
- **Par worker** : files locales de 1 024 créneaux de 256 octets × 5 priorités sur Apple Silicon
  (environ 1,25 Mo), plus un nœud d'overflow global de 1 024 pointeurs par priorité qui s'ajoute
  quand une file déborde ; événement de
  sommeil ; zone locale de thread allouée avant l'allocateur principal (non suivie).
- **Boucle parallèle** : une allocation de données partagées + un tableau de sous-tâches ; pile de
  marque mémoire par worker.
- **Indirections** : suivre des pointeurs de tâche pour prérequis/suivants ; accès par thread à une
  structure locale pour savoir quel type de worker on est ; une indirection virtuelle pour exécuter
  le corps.
- **Allocateur et caches par thread** : les workers signalent à l'allocateur leur mise en
  sommeil/réveil pour vider/restaurer leur cache local.

## 8. Invariants

- **INV-1** Une tâche s'exécute au plus une fois ; un seul thread obtient le droit d'exécution
  (échange atomique unique), qu'il vienne d'un worker ou d'une rétraction.
- **INV-2** Une tâche n'est achevée qu'après son corps et toutes ses tâches imbriquées.
- **INV-3** Les prérequis ne peuvent être ajoutés qu'avant le lancement ; les tâches imbriquées
  qu'en cours d'exécution de la tâche mère.
- **INV-4** Un suivant ajouté à une tâche déjà terminée est refusé, et le compteur est restitué.
- **INV-5** Les tâches d'un même séquenceur ne s'exécutent jamais simultanément ; l'ordre est FIFO sans
  prérequis.
- **INV-6** Les workers de premier plan n'exécutent jamais de tâche d'arrière-plan.
- **INV-7** Seul le thread de jeu démarre et arrête les workers ; un redémarrage ne perd aucune
  tâche en file globale.
- **INV-8** Un thread qui attend une tâche qu'il exécute lui-même est un interblocage fatal.
- **INV-9** Le nombre de workers actifs ne dépasse jamais le plafond de sur-souscription.
- **INV-10** La mémoire produite par une boucle parallèle est publiée (acquire/release) à la sortie.

## 9. Cas limites et pièges

- **CL-1 Attente depuis un thread nommé sans pompage.** UE : par défaut, une attente du système
  récent depuis un thread nommé ne vide pas ses files. Piège : si la tâche attendue est destinée
  à ce thread, interblocage ; un réglage de compatibilité permet de pomper.
- **CL-2 Attente sur worker.** UE : un worker qui bloque sur un événement déclenche la création/
  réveil d'un thread de réserve. Piège : masque les attentes superflues, coûte des threads et des
  commutations, et peut aggraver la contention (d'où le réglage pour l'interdire en boucle
  parallèle).
- **CL-3 Tâche bloquante dans le pool de workers.** UE le déconseille mais ne l'interdit pas : la
  compensation évite la famine, mais jusqu'au plafond seulement ; atteint, tous les workers peuvent
  être bloqués.
- **CL-4 File locale pleine.** Débordement silencieux vers la file globale : perd la localité, ajoute
  un point de contention.
- **CL-5 Rétraction partielle.** Les prérequis dont la rétraction échoue sont consommés ; si un autre
  prérequis débloque entre-temps, on retombe dans l'attente bloquante plutôt que de retenter.
- **CL-6 Débordement de pile.** Fermetures en cascade et rétractions récursives plafonnées (128 et
  200) : seuil arbitraire, avec contournement itératif seulement pour la fermeture.
- **CL-7 Priorité dynamique.** Abaisser/rétablir la priorité de thread à chaque tâche d'arrière-plan
  racine ajoute deux appels système par tâche et dépend de la politique de planification de l'OS.
- **CL-8 Réveil depuis thread externe.** Le thread de jeu force toujours un réveil, même si des
  workers tournent déjà.
- **CL-9 Rendu = jeu.** Le thread « rendu » peut être le thread de jeu ; le routage dépend d'un
  réglage global atomique lu à chaque planification, modifiable à tout moment par le code qui
  crée ou arrête le thread de rendu : une tâche en vol peut avoir été routée avec l'ancienne valeur.
- **CL-10 Redémarrage des workers.** Exige d'attendre qu'aucun lanceur externe ne soit en cours de
  réveil (boucle de cession) : arrêt non borné dans le temps.
- **CL-11 Attente de n'importe quelle tâche.** Alloue largement (par tâche d'entrée) ; l'API le note
  elle-même.
- **CL-12 Séquenceur et prérequis.** Une tâche de séquenceur avec prérequis prend sa place dans le séquenceur au
  moment du déblocage, pas du lancement : deux tâches lancées dans l'ordre A puis B peuvent
  s'exécuter dans l'ordre B puis A si les prérequis de A finissent plus tard.
- **CL-13 Limiteur : attente active de rétraction.** L'attente du limiteur reboucle tant qu'elle
  trouve des travaux à rétracter et tant qu'il en reste, sans dormir : un thread appelant peut
  tourner à plein cœur le temps qu'un travail soit planifié ; le jalon de fin ne se réarme pas.
- **CL-14 Vol biaisé.** Le parcours de vol commence toujours à la même file : la file du thread de
  jeu est visitée en premier à chaque recherche infructueuse, ce qui concentre les voleurs sur elle.
- **CL-15 Priorité du thread de jeu sur macOS.** La demande de priorité faite pour le thread appelant
  est sans effet ; un réglage de configuration ne change donc rien à ce thread sur cette plateforme. Le thread de jeu a cependant déjà reçu à son démarrage, de lui-même, une priorité POSIX fixe (6.7).
- **CL-16 Rotation d'attente sur ARM.** La durée de la rotation avant sommeil est un nombre
  d'instructions d'indication, pas un temps : elle varie avec la fréquence et le type de cœur
  (efficacité ou performance) qui exécute le worker.
- **CL-17 Pool de liens épuisé.** Le pool global de liens des listes sans verrou est plafonné ;
  l'épuisement est une erreur fatale, non récupérable.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Allocation d'une tâche (tas ou bloc linéaire) | allocation | chaque tâche | nombre de tâches |
| Deux listes dynamiques par tâche, verrouillées par un mutex d'un octet | verrou, allocation | prérequis > 1, suivants > 1 | nombre de dépendances |
| Compteur atomique de verrous + CAS d'exécution + états | indirection, atomique | chaque tâche | nombre de tâches, contention sur tâches populaires |
| Réveil d'un worker par événement noyau | thread | lancement depuis le thread de jeu ou un thread externe, tâche de premier plan avec arrière-plan seul | fréquence de lancement |
| Rotation avant sommeil (53 itérations) | travail inutile | worker sans travail | nombre de workers |
| Vol : parcours des files de tous les workers × 5 priorités, toujours depuis la première | indirection | worker sans travail local | nombre de workers (linéaire), contention sur les premières files |
| Réveil périodique d'un thread de rendu (sondage) | thread | thread de rendu inactif, **seulement si le réglage a été modifié** (inactif par défaut effectif) | durée (temps) |
| Mémoire des files locales (≈ 1,25 Mo par worker sur Apple Silicon) | allocation | démarrage de chaque worker | nombre de workers, dont ceux de réserve |
| Nœud de lien global par élément des files sans verrou et file des threads nommés | allocation | chaque ajout à une file de thread nommé | nombre de tâches nommées |
| Parking : verrou de seau + condition POSIX par réveil sur Apple | verrou, thread | chaque attente sur verrou contendu ou compteur d'événements | contention |
| Limiteur : un objet à comptage de références par travail, boucle de rétraction active à l'attente | allocation, travail inutile | chaque push et chaque attente | nombre de travaux |
| Séquenceur : planification complète par maillon | allocation, thread | chaque tâche de séquenceur | longueur de la chaîne |
| Abaissement/rétablissement de la priorité d'un thread | thread (appel système) | chaque tâche d'arrière-plan racine | nombre de tâches d'arrière-plan |
| Capture et restauration du contexte hérité par tâche | travail inutile | chaque tâche | nombre de tâches |
| Traçage : identifiant, événements de création/lancement/planification/début/fin/relation | travail inutile | chaque tâche, version non finale avec trace active | nombre de tâches |
| Compteurs et événements de profilage dans les boucles de thread nommé | travail inutile | collecte de stats active | par tâche nommée |
| Attente sur événement avec sur-souscription | thread | attentes bloquantes | nombre d'attentes simultanées |
| Pool classique : une section critique pour file + liste de threads libres | verrou | chaque ajout et chaque fin de tâche | nombre de lanceurs |
| Boucle parallèle : une allocation + n-1 lancements en chaîne + un événement manuel | allocation, thread | chaque boucle | workers, lots |

Instrumentation : la trace de tâche n'est compilée que hors version finale et hors programmes ;
quand elle est compilée, chaque lancement vérifie si le canal est actif avant de calculer ses
paramètres, mais l'identifiant de trace est généré à la création quel que soit l'état du canal.
Les statistiques par tâche du TaskGraph (compteur de cycles lié à un identifiant de stat) ne
s'ajoutent que si la tâche déclare un identifiant ; leur coût dépend de la collecte active.

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `TSK-F1` | Une allocation par tâche (bloc de 256 octets en pool à cache par thread, sinon allocateur général), plus allocations pour listes au-delà d'un élément | Objet de tâche créé à chaque lancement, listes à capacité inline de 1, blocs libérés sur un autre thread migrant de cache | Pression allocateur par frame, surcoût sur graphes denses ; aucun recyclage garanti par frame ; mémoire jamais rendue | D4 | haute |
| `TSK-F2` | Dépendances par pointeurs, listes sous mutex, références comptées atomiques sur chaque prérequis | Chaque prérequis détient une référence, ajout au suivant sous verrou | Contention sur les tâches très référencées, sauts mémoire, pas de graphe de frame précalculé | D2, D4 | moyenne |
| `TSK-F3` | Threads nommés hors ordonnanceur avec files et boucles propres | Les tâches « jeu / rendu / RHI » passent par un second système de files | Deux mondes de planification ; le thread de jeu est un goulot par conception ; priorités non comparables | D2 | haute |
| `TSK-F4` | Attente depuis un thread nommé sans pompage par défaut | Choix historique, réglage en lecture seule pour le généraliser | Interblocages possibles, comportement différent selon la génération d'API | hors liste | haute |
| `TSK-F5` | Compensation par threads supplémentaires (sur-souscription) au lieu de continuations | Toute attente bloquante en worker en crée un | Plus de threads, commutations, migration de cache ; masque les attentes évitables | D2 | haute |
| `TSK-F6` | Aucune topologie CPU hétérogène sur Apple Silicon (constat sur tout Core, Launch et programmes) | Comptage des cœurs physiques sans distinction P/E ; aucune classe de qualité de service ; affinité jamais posée par défaut et de type étiquette ; priorité du thread appelant non implémentée ; limite de cœurs de ligne de commande ignorée | Placement laissé entièrement à l'OS avec des valeurs de priorité POSIX dont l'effet n'est pas garanti ; tâches critiques possiblement sur cœurs d'efficacité, travail d'arrière-plan sur cœurs de performance | hors liste | haute |
| `TSK-F7` | Nombre de workers plafonné à 4 en jeu sur macOS | Plafond figé dans le calcul générique utilisé par macOS ; Windows et Linux n'ont pas ce plafond | Passage à l'échelle limité sur la machine de référence (la plus parallèle des cibles est la plus bridée) ; l'éditeur et le jeu ne se comportent pas pareil ; aucun réglage direct, seulement une commande de tuning et une limite de compilation | D2 | haute |
| `TSK-F8` | Vol linéaire dans tous les workers, par file puis par priorité, après épuisement des sources locales | Parcours de toutes les files locales × priorités ; la boucle commence toujours à la première file, l'indice aléatoire n'y sert pas | Coût de recherche en O(workers × priorités) quand l'on est inactif ; tâche haute d'un autre worker laissée en attente tant que du travail local ou global de priorité inférieure existe, et, pendant le vol, priorités non comparées d'une file à l'autre ; concentration des voleurs sur les premières files (dont celle du thread de jeu) | D2 | moyenne |
| `TSK-F9` | Pool de threads classique à section critique unique | File prioritaire + liste de threads libres sous un verrou | Contention sur ajouts fréquents, réveil systématique d'un thread dédié | D2 | moyenne |
| `TSK-F10` | Priorité de thread modifiée par tâche d'arrière-plan | Abaissement et rétablissement autour du corps | Appels système par tâche, politique OS opaque | hors liste | basse |
| `TSK-F11` | Rotation d'attente fixe en cycles (53 itérations) et durées par worker en table | Valeurs figées, non adaptées à la plateforme | Gaspille du temps de cœur d'efficacité, surtout sur machine peu chargée | hors liste | basse |
| `TSK-F12` | Contexte hérité capturé à chaque tâche et traçage dès la création | Capture systématique, identifiants générés même sans consommateur | Travail par tâche sans client connecté | D16 | basse |
| `TSK-F13` | Aucun mécanisme d'héritage de priorité | La rétraction est la seule parade | Inversion de priorité possible si la tâche basse n'est pas rétractable (déjà en cours, ou drapeau d'exclusion) | hors liste | moyenne |
| `TSK-F14` | Deux API de lancement à sémantiques voisines, plus pools et travail asynchrone à choix d'exécution | Couches historiques cumulées | Surface large, comportements d'attente et de priorité différents selon la porte d'entrée | hors liste | moyenne |
| `TSK-F15` | Événement manuel Apple sur condition + mutex | Pas d'attente par adresse du noyau ; le parking par adresse s'appuie dessus | Réveils plus coûteux que nécessaire sur la plateforme de référence, jusque dans les verrous contendus | hors liste | basse |
| `TSK-F16` | Réglage de sondage du thread de rendu : valeur déclarée (1 ms) différente de l'état effectif au démarrage (sondage coupé) | Le rappel qui applique le réglage n'est exécuté qu'à un changement ; si le réglage est modifié, attente à délai court au lieu d'un sommeil jusqu'au signal | Le comportement dépend de l'historique des modifications du réglage et non de sa valeur lue (piège de diagnostic) ; une fois activé, environ 1 000 réveils par seconde à 1 ms même sans travail, sur un thread à priorité critique | D16 | basse |
| `TSK-F17` | Files locales surdimensionnées en mémoire | 1 024 créneaux de 256 octets par priorité et par worker sur Apple Silicon, ×5 priorités, plus pointeurs de danger alignés sur deux lignes de cache | Environ 1,25 Mo par worker (et par worker de réserve), pollution de cache, pression mémoire proportionnelle au nombre de workers ; priorités rarement utilisées payées pareil | hors liste | basse |
| `TSK-F18` | Redémarrage complet des workers pour appliquer la configuration de threads | Réglages lus après la création initiale, application en immobilisant le thread de rendu puis en détruisant/recréant les workers | Coût et risque (attente non bornée) au démarrage ; création de threads deux fois | hors liste | basse |
| `TSK-F19` | Pool de liens global pour les files sans verrou, un nœud-lien par élément, non libéré, plafonné | Pool indexé jamais rendu, 2^26 liens, erreur fatale à l'épuisement | Mémoire croissante irréversible ; échec dur sous charge extrême | D4 | basse |
| `TSK-F20` | Séquenceurs : une tâche complète par maillon | Chaque tâche de séquenceur est allouée, ordonnancée, et son ordre dépend du déblocage | Un pipeline séquentiel de petits maillons paie n planifications ; ordre surprenant avec prérequis | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Les threads nommés comme destinations de tâches ordinaires et le rôle « rendu = jeu » commuté par
  un réglage global : contrainte historique de l'architecture à thread de jeu central.
- La compensation systématique par sur-souscription : elle rend tolérable un code qui bloque dans
  les workers, au prix de threads supplémentaires.
- Une API de compatibilité dont les destinations sont encodées dans un entier à champs de bits
  (thread, file, priorité de thread, priorité de tâche) : illisible et sujette aux combinaisons non
  valides.
- Le plafond de 4 workers en jeu et la répartition fixe entre workers de premier plan et d'arrière-plan : valeurs historiques liées
  à des plateformes à peu de cœurs.
- La section critique unique du pool classique.
- Les réglages de test intégrés au chemin de production (délais aléatoires, bascule de familles de
  threads) : utiles mais déguisés en réglages courants.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **L'unification** des dépendances, de l'imbrication et des séquenceurs sous un compteur de verrous simple
  à un seul point d'exécution : correct, testé, et couvre le besoin d'ordre sans thread dédié.
- **L'imbrication de tâches** (la tâche mère se termine après ses enfants sans bloquer) : remplace
  l'attente par continuation.
- **La rétraction** : l'attendeur exécute ce qu'il attend ; réduit les attentes et les interblocages.
- **Les files locales avec vol** et la prise du premier suivant en local : localité de cache, zéro
  réveil sur chaînes.
- **Le sommeil en deux phases** (annonce puis validation) avec rotation courte : évite les réveils perdus.
- **La boucle parallèle** : lancement en chaîne, thread appelant qui participe, dernier lot réservé
  à l'appelant, contexte par worker, réajustement de la priorité d'arrière-plan.
- **Les séquenceurs et le limiteur de concurrence** comme alternatives légères aux threads dédiés.
- **Le jalon manuel** sans blocage de worker.
- **L'instrumentation** : nom de débogage par tâche, relations prérequis/suivants, temps d'attente,
  événement de limite de sur-souscription, état « worker cherche du travail ».
- **La documentation d'intention** : l'API récente décourage explicitement les tâches bloquantes.
- **Les primitives** : mutex d'un octet non équitable avec parking, compteur d'événements, files
  MPSC/SPSC, allocateur sans verrou à cache par thread.

## 14. Exigences et questions pour le design

**Exigences**

- **EX-1** Un seul ordonnanceur pour tout le travail, threads « nommés » compris : aucune seconde file
  dont les priorités ne soient pas comparables.
- **EX-2** Dépendances exprimées sans bloquer un worker : prérequis, imbrication, séquenceur, jalon manuel.
- **EX-3** Attendre doit pouvoir exécuter du travail utile plutôt que bloquer ; toute attente
  bloquante doit être visible (compteur, trace) et le nombre de workers maîtrisé.
- **EX-4** Zéro allocation par tâche sur le chemin chaud d'une frame stable (D4), vérifiable par test.
- **EX-5** Le nombre de workers suit le matériel, sans plafond fixe, et distingue les classes de cœurs
  sur Apple Silicon : tâches critiques en latence vs travail d'arrière-plan.
- **EX-6** Priorités de threads et classe de service définies par rôle et par plateforme ; un thread
  critique ne peut pas être relégué sur un cœur d'efficacité sans que ce soit une décision explicite.
- **EX-7** Boucle parallèle : participation de l'appelant, granularité adaptative, pas d'allocation par
  worker, interruption des tâches d'arrière-plan.
- **EX-8** Traçage et statistiques : coût nul quand aucun client n'écoute (D16) ; identifiants de
  tâche et noms de débogage disponibles quand il y en a un.
- **EX-9** Détection d'interblocage : attente d'une tâche par son propre thread = erreur identifiable.
- **EX-10** Tout réglage (nombre de workers, priorités, ratio de sur-souscription, plafonds) est
  lisible et modifiable par commande (voir §16).
- **EX-11** Test de passage à l'échelle avec le nombre de cœurs, incluant une machine à cœurs
  hétérogènes.
- **EX-12** Aucun plafond de workers propre à une plateforme sans justification mesurée ; la valeur
  retenue et sa règle de calcul sont lisibles par commande (voir §16).
- **EX-13** Les priorités demandées doivent être effectivement appliquées par plateforme : un
  réglage sans effet sur une plateforme (comme celui du thread appelant sur macOS) est une erreur
  de conception, pas un no-op silencieux ; l'application doit être vérifiable par lecture de l'état
  du thread.
- **EX-14** Les threads qui n'ont rien à faire dorment jusqu'à un signal : pas d'interrogation
  périodique par défaut (D16) ; la valeur par défaut déclarée d'un réglage doit être la valeur effective au démarrage (leçon de TSK-F16).
- **EX-15** La recherche de travail à voler ne doit pas être biaisée vers une file fixe et ne doit
  pas coûter proportionnellement au nombre total de workers quand rien n'est à voler.
- **EX-16** Un séquenceur de tâches non concurrentes doit garantir un ordre documenté et
  stable, y compris avec prérequis.
- **EX-17** Toute structure sans verrou à nœuds doit avoir une borne mémoire explicite et un
  comportement défini à l'épuisement autre que l'arrêt brutal, ou ne pas allouer par élément.

**Questions pour le design**

- **Q-1** Comment représenter les threads « spéciaux » (jeu, rendu, RHI, audio) dans un
  ordonnanceur unique sans les faire passer par un chemin séparé, tout en gardant la garantie
  qu'une tâche donnée tourne sur le thread qui possède la donnée ?
- **Q-2** Comment éviter l'allocation par tâche : réutilisation par frame, arène, ou autre ?
  Quelle durée de vie pour les poignées de tâche ?
- **Q-3** Quel mécanisme d'attente remplace la sur-souscription : continuations, attente
  coopérative, rétraction seule ? Quel plafond d'attente bloquante tolérer ?
- **Q-4** Comment répartir les classes de cœurs Apple (performance, efficacité) entre les familles
  de workers, et comment l'exprimer à l'OS puisque l'affinité n'y est qu'une étiquette expérimentale
  et que les classes de qualité de service déclarent une intention sans nommer de cœur (6.9) ?
- **Q-5** Quelle politique de réveil minimise le coût d'un lancement depuis le thread de jeu sans
  laisser de cœur inactif ?
- **Q-6** Quelle politique d'héritage ou d'élévation de priorité contre l'inversion ?
- **Q-7** Faut-il conserver un pool séparé pour l'I/O et le travail bloquant, et selon quelles bornes ?
- **Q-8** Comment lier tâches et graphe de systèmes d'une frame (renvoi à `core-boucle-de-frame`) sans
  recréer des tâches individuelles pour des dépendances connues d'avance ?
- **Q-9** Quelles primitives de synchronisation rendre disponibles aux données de jeu, étant donné
  l'objectif d'éviter verrous et comptage atomique partagé ?
- **Q-10** Quelle taille de file locale (nombre de créneaux, nombre de priorités) est suffisante, et
  comment la borner en mémoire par worker sur une machine où la ligne de cache fait 128 octets ?
- **Q-11** L'attente d'un worker avant sommeil doit-elle se mesurer en temps plutôt qu'en nombre
  d'instructions, et faut-il la désactiver sur les cœurs d'efficacité ?
- **Q-12** Quelle politique d'attribution des rôles aux niveaux de cœurs, sachant que la distinction
  P/E se lit par les clés par niveau du système (6.9), que le numéro de cœur d'un thread se lit
  mais que sa correspondance avec un type passe par une interface non documentée, que rien
  n'établit que ce numéro suive la numérotation de l'arbre matériel [à mesurer], et que rien
  n'assure qu'un thread reste sur son cœur ?
- **Q-13** Faut-il un chemin de séquencement (séquenceur) distinct de l'ordonnanceur, ou une propriété
  des tâches ordinaires ?
- **Q-14** Chaque rôle de thread choisit-il une classe de qualité de service ou une priorité POSIX,
  jamais les deux (6.9) ? Comment vérifier au démarrage que la demande a été prise, sachant qu'une
  priorité POSIX antérieure rend la classe définitivement refusée ?

## 15. Limites de cette spec

- **Lu en détail** : ordonnanceur bas niveau (files, vol, sommeil en deux phases, sur-souscription),
  base des tâches (verrous, rétraction, fermeture), boucle parallèle, boucle des threads nommés, séquenceur,
  limiteur de concurrence, parking par adresse, mutex d'un octet et d'un mot, compteur d'événements,
  files MPSC / SPSC / fermable, liste sans verrou et file des threads nommés, allocateur de blocs
  fixes, pool classique et enveloppes, couche plateforme Apple/Mac (priorités, affinité, comptage des
  cœurs, verrou récursif, événement), origine et réglage du nombre de workers sur Mac, Windows et
  Linux, démarrage des pools, configuration de threads, création des threads de rendu et RHI
  (survol).
- **Point tranché par lecture (réveil du thread de rendu)** : le sondage à 1 ms n'est pas actif par défaut (voir 6.7 et TSK-F16) ; seule une modification du réglage l'active. Le chemin de démarrage a été relu (2026-11-17) sans en trouver d'autre : ne reste qu'une configuration propre à un projet, hors du source livré.
- **Point tranché par lecture (accès distant)** : l'accès à distance n'est pas dans le socle (Core). Il existe un module d'extension de contrôle à distance, non chargé par défaut (serveur désactivé au démarrage), qui expose par HTTP et WebSocket des propriétés et des fonctions d'objets, et qui peut exécuter une commande de console seulement si un réglage de sécurité, éteint par défaut, l'autorise ; un second module, réservé à l'éditeur sous Windows, exécute des commandes de console envoyées par un outil externe : il est **chargé par défaut**, mais son canal (un tube nommé) est éteint tant qu'un réglage de console ou une option de ligne de commande ne l'ouvre pas. Aucune route ni aucun schéma ne vise l'ordonnanceur : on le règle par ces seuls canaux de console (voir 16). Lu en survol des routes et des réglages de sécurité, pas en détail [à vérifier hors Core pour le détail des routes].
- **Lu hors de l'app de référence (2026-11-17)** : la topologie des cœurs, les classes de qualité de service et l'affinité de macOS se lisent dans le SDK et sur la machine, pas dans l'app de référence, qui ne les utilise pas sur macOS (TSK-F6). Le résultat est en 6.9, avec sa source pour chaque fait. Sources : en-têtes du SDK de macOS (classes de qualité de service, politique de threads, groupes de travail, clés d'interrogation du système), pages de manuel de la politique de priorité POSIX et de l'outil de politique de tâche, réponses de la machine.
- **Hors d'atteinte de la lecture** (comportement de l'OS, **à mesurer** sur la machine de référence ; la liste précise est en fin de 6.9) : sur quels cœurs un thread de chaque classe tourne ; l'effet réel des valeurs de priorité POSIX et de l'étiquette d'affinité sur Apple Silicon ; la recommandation du système pour le nombre de threads d'un groupe de travail ; le sens du nom d'ordonnanceur du noyau et du masque de cœurs recommandés ; la stabilité de la numérotation des cœurs vue du firmware ; la valeur des paliers de latence et de débit d'un thread ; la façon dont l'OS place un thread resté à la classe par défaut. Ce sont des questions de mesure pour le design et ses bancs, pas de lecture.
- **Non lu** : le thread de rendu et le thread RHI eux-mêmes (boucle, cycle de vie) — ils relèvent
  de `core-boucle-de-frame` et `render-graph` ; l'audio ; la création des threads Linux et Windows
  au-delà de la formule de comptage ; les tests unitaires de l'ordonnanceur ; l'algorithme
  des pointeurs de danger (lu en en-tête seulement) ; les mutex partagés et récursifs non Apple.
- **Dépend d'une autre spec** : la place du thread de rendu dans la frame, les attentes de fin de
  frame, la mémoire des allocateurs (`core-memoire-conteneurs`).
- Aucune mesure n'a été faite ; toutes les durées et tailles sont des valeurs par défaut lues ou
  calculées d'après les tailles lues.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Le canal dominant dans UE est la console de
réglages ; tout le reste est du code C++ appelé depuis le moteur.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Nombre de workers de premier plan | réglage | console (lecture seule en cours de route), ligne de commande | partiel | Prise en compte seulement au redémarrage de l'ordonnanceur |
| Nombre total de workers | réglage | code (calculé au démarrage) | non | Aucun réglage direct ; dépend du matériel et du mode de lancement |
| Ratio de sur-souscription | réglage | console (lecture seule), ligne de commande | partiel | Fixé au démarrage |
| Création dynamique de threads | réglage | console (lecture seule), ligne de commande | partiel | Fixé au démarrage |
| Priorité dynamique des tâches d'arrière-plan | réglage | console, ligne de commande | oui | |
| Taille de pile des workers | réglage | console | partiel | Au démarrage |
| Limite de nouvelles tentatives de vol | réglage | console | oui | |
| Utilisation des threads d'arrière-plan / haute priorité | réglage | console (marqué triche) | oui | Pour réglage de performance |
| Priorité de thread des workers | action | commande de console | oui | Redémarre l'ordonnanceur |
| Nombre de threads ignorés par banque | action | commande de console | oui | Outil de diagnostic |
| Bascule des familles de threads pour test A/B | action | commande de console | oui | |
| Délais aléatoires de test | action | commande de console | oui | Diagnostic d'interblocages |
| Pompage des threads nommés en attente | réglage | console (lecture seule) | partiel | Au démarrage |
| Attente ou délai d'abandon de la boucle parallèle d'arrière-plan | réglage | console | oui | |
| Interdire la sur-souscription pendant l'attente d'une boucle parallèle | réglage | console | oui | |
| Priorités par système (réglable par chaîne de caractères) | réglage | console | oui | Format de trois caractères, sans découverte |
| Configuration de threads par rôle (priorité, affinité : jeu, rendu, RHI, workers, arrière-plan) | réglage | fichier de configuration du moteur (lu au démarrage) et commande de console (relecture à chaud, redémarre l'ordonnanceur) | oui | Seul canal de réglage des priorités ; sur macOS la priorité du thread de jeu n'a pas d'effet (CL-15) |
| Réveil périodique du thread de rendu inactif | réglage | variable de console (modifiable à chaud, appliquée par une commande de rendu) | oui | Valeur déclarée 1 ms, mais effet nul tant que le réglage n'est pas modifié (voir TSK-F16) |
| Limite de cœurs, usage des cœurs logiques, mode mono-thread, forçage des threads de performance | réglage | ligne de commande | oui | La limite de cœurs n'est pas lue par macOS |
| Limite de threads de l'ordonnanceur | réglage | définition à la compilation | non | |
| Priorité et affinité effectives actuelles d'un worker | lecture | journal à la suite d'une commande de configuration seulement | partiel | Pas de requête dédiée |
| Lancer, attendre, annuler une tâche, séquenceurs, limiteurs | action | code seulement | non | Aucune commande utilisateur pour soumettre un travail |
| Liste des workers, taille des files, nombre de tâches en cours | lecture | statistiques de thread, compteurs de profilage CSV | partiel | Pas d'interrogation structurée ; la sur-souscription est un compteur CSV |
| Traces par tâche, relations, attentes | lecture | outil de traces (l'app de référence Insights), trace en direct | partiel | Nécessite un outil graphique pour l'analyse ; l'enregistrement se pilote par ligne de commande |
| Événement « limite de sur-souscription atteinte » | événement | code (délégué) | non | Aucun relais vers un client distant |
| Nombre de cœurs, topologie | lecture | journal de démarrage | partiel | Une ligne de journal, pas de requête. Sur macOS, la plateforme offre elle-même la lecture par niveau (6.9), que l'app de référence n'exploite pas |
| État d'un séquenceur / d'un pool (travaux en file) | lecture | code seulement | non | |

Ce qui n'est accessible que par du code : soumission, attente, annulation, séquenceurs, événements,
tailles de files, topologie. Ce qui n'est pilotable que par la console : les réglages, sans schéma
ni découverte. Un accès par API distante existe hors du socle, dans un module d'extension non chargé par défaut
(voir 15) : il atteint les réglages et commandes de console, sous un réglage de sécurité éteint par
défaut, mais aucune route ne vise l'ordonnanceur ; le détail des routes n'a pas été lu [à vérifier hors Core].
Un second module, chargé par défaut mais réservé à l'éditeur sous Windows, accepte des commandes de
console par un canal éteint par défaut (voir 15).
