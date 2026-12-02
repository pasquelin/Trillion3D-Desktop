# Design — L'ordonnanceur : topologie, classes de threads, workers, graphe de frame

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (seconde passe : DEC-105, contestations de l'agent qui conduit le chantier, accord avec `ecs.md`, `frame.md`, `reglages.md` ; reprise après la relecture de conformité de `13a337d` : classes ramenées à ce que `gdt-cpus` offre, affinité des threads critiques, installation d'un graphe sans verrou, débordement par poseur, réveils au repos, provenances, essais cités sans chiffre ; tour d'accord final : fin anticipée d'une exécution, enchaînement des nœuds exclusifs sur un même worker, deux graphes par piste, port de fin inscrit une fois, lot de service, forme des réglages, `prepare` et `install` ; les choix marqués `[à mesurer : …]` attendent le banc préparatoire `prep-ordonnanceur` ou le banc annoncé `bench/ordonnanceur` ; puis report des réponses du mainteneur du 2026-11-17 : questions 1 à 4 tranchées comme conseillé, DEC-108 ; 120 pas par seconde par défaut dans `frame.md`, DEC-116 ; ce qui a changé est listé au §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : rafales de resimulation, troisième graphe d'une piste qui prédit, beaucoup de pistes pour les canaux d'un serveur, travaux du réseau hors de la frame ; aucun mécanisme neuf, §3.22 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : rôle `predicting`, file entre deux pistes nommée, état de l'art et techniques ; puis la quatrième relecture de conformité de DEC-136 reprise (marche liée réglée dans le conducteur, dans les deux sens) ; puis la cinquième relecture de conformité de DEC-136 reprise ; puis, le 2026-11-18, la **seconde passe d'amendement** : domaines de cache et de mémoire, cœurs inégaux sous Windows et Linux, conseil de performance, fin de nœud, minuteurs regroupés et travail de fond qui cède à l'énergie, fil « périphérique », classe temps réel du son, version GPU d'une tâche, table des chemins par plateforme (DEC-142, DEC-148, DEC-154, DEC-173, DEC-181, étude du son) ; §3.23 nouvelle, table en tête du §13) ; 2026-11-18, troisième passe d'amendement : panique attrapée par système, cœur du son gardé, écriture de fond sans risque pour l'image, deux versions d'une tâche pour les effets (DEC-185, DEC-202, DEC-204) ; §3.24 nouvelle, table en tête du §13 ; 2026-11-19, quatrième passe d'amendement : écarts de la relecture de cohérence entre `ordonnanceur.md`, `frame.md` et `ecs.md` corrigés (bande du lot de service, lecture de Q-S2, six nœuds exclusifs, pas refermé, seuils relatifs retirés, rapport entre niveaux mesuré, forme de S5, troisième graphe, règle de B4, noms et renvois) ; table en tête du §13 ; 2026-11-19, préparation de la validation sans les mesures (DEC-223) : chaque point qui attendait une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; les questions 5 à 7 deviennent des points à trancher ; retrait des boucles interrompues, trois niveaux, fils matériels, `-b` ; table en tête du §13 |
| **Specs d'entrée** | `docs/specs/core-taches-threads.md` (dont 6.9, topologie et classes de macOS, relue sur la machine) ; à connaître : `core-boucle-de-frame.md` (graphe d'une frame, pipelining), `core-memoire-conteneurs.md` (arènes de tâche) |
| **Crates concernées** | `t3dd_topology` (couche 0), `t3dd_tasks` (couche 1) |
| **Designs dont celui-ci dépend** | les six autres designs de P1, dans leur état aux commits suivants, avec les points qui touchent ce design : `core.md` `d740c20` (`prepare` et `install`, minuteur de la pression, journal réveillé par l'écrivain), `commandes.md` `1773564`, `ecs.md` `d26ac42` (§3.5, §3.8, §3.9, §3.12, §13 ; part de stockage, déplacements dans le plan, propagation étalonnée), `frame.md` `d740c20` (§3.4 à §3.10, §13 ; lot de service en six nœuds S1 à S6, port de fin), `reglages.md` `2b6b613` (§3.3, §3.6, §13 ; fait `cpu.occupied_units`, baisse de moyens appliquée tout de suite), `scene.md` `d26ac42` (§3.12, §13) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité ; ce que ce design attend de chacun et ce qu'il leur répond : §13 |

Sources de ce design, lues le 2026-11-17 : la spec ci-dessus ; `docs/plan/P1-coeur.md` en
entier ; les décisions DEC-083, DEC-086, DEC-091 à DEC-105 ; les designs ci-dessus ; le
source des bibliothèques candidates aux versions citées en §10 (registre de Cargo) ; le
source de la bibliothèque standard de la toolchain 1.99.1 (commit `58cf8f9c35`) pour le
sommeil des threads, l'attente active et `available_parallelism` ; la documentation d'Apple,
de Linux, de Windows et les autres sources citées en §8 et §10. Six projets d'essai compilés
hors du dépôt (toolchain 1.99.1, édition 2024, `unsafe_code = "forbid"`) étayent les choix :
un graphe de frame sur des workers à nous (§3.8), la classe d'un thread posée et relue
(§3.4), la règle des nombres de workers jouée sur 22 topologies injectées (§3.3), le prêt
d'une entrée possédée et son retour (§3.7, forme rejetée), et la forme retenue pour le monde
pendant une étape — entrée déplacée, nœuds exclusifs, pas réarmés (§3.7) —, et le graphe d'un
pas de `frame.md` dont les nœuds exclusifs s'enchaînent sur un même worker quand rien ne les
sépare, avec la fin anticipée d'un lot (§3.7, essai `chain-essai`). Rien ici ne vient
du source d'Unreal : les constats sur Unreal sont ceux de la spec.

## 1. Objectifs et non-objectifs

Ce design donne au moteur **un seul ordonnanceur** pour tout le travail CPU, qui **ne
suppose jamais la machine sur laquelle il tourne** (DEC-105) :

- **la topologie** : ce que le processus a le droit d'utiliser (cœurs permis, quotas,
  masques), rangé par niveaux de cœurs avec leur capacité relative quand le système la
  donne, et ses changements en marche ; lisible par commande, remplaçable par une topologie
  donnée pour les tests (`t3dd_topology`) ;
- **les classes de threads** : chaque rôle demande au système une classe de qualité de
  service, jamais une priorité POSIX, et le moteur **relit** ce que le système a pris ;
- **les workers**, en deux familles dont les nombres sont **une règle, pas un nombre** : une
  fonction pure de la topologie (§3.3), rejouée à chaque changement du matériel disponible,
  sans redémarrer (§3.15) ; leurs files à capacité fixe quel que soit le nombre de
  participants (§3.7), le vol de travail, le sommeil sans interrogation périodique ;
- **le graphe d'une étape** : nœuds parallèles et **nœuds exclusifs** (barrières qui
  reçoivent le monde en `&mut`), compilé une fois, exécuté sans allocation, réarmé pas après
  pas sans repasser par le conducteur (§3.7) ;
- **les autres formes de travail**, dans le même ordonnanceur et avec des priorités
  comparables : tâches à charge fixe, voies ordonnées, jalons, minuteurs et tâches de
  service, travaux de fond découpés en pas (que les workers de frame prennent aussi entre
  deux étapes : un écran de chargement a toute la machine), threads attachés et dédiés.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Quels systèmes composent une étape, leurs accès aux composants, la détection de changement, le stockage du monde | `ecs.md` ; ce design reçoit des nœuds, leurs ensembles d'accès et leur plan de travail (§3.7) |
| L'ordre des phases d'un pas, le pas fixe, la profondeur du pipelining, le rythme | `frame.md` ; ce design exécute les étapes qu'on lui soumet et dit quand elles finissent |
| Entrées-sorties asynchrones (fichiers, Metal IO) | P4, `io-et-streaming.md` ; en P1, une tâche bloquante est déclarée et ne tourne que sur la famille de service (§3.13) |
| Le thread audio temps réel (politique de contrainte de temps, groupe de travail du système) | P6b, `audio.md` ; sa place dans la règle des workers est prévue dès maintenant (§3.19) |
| La boucle d'événements du thread principal, le thread de soumission au GPU | P2, `presentation.md` et `gpu.md` : ils s'attachent à l'ordonnanceur et déclarent s'ils occupent un cœur (§3.11, §3.19) |
| Le mode jeu de macOS (clé du paquet de l'application) | P7, `application-native.md` (§8, état de l'art) |
| Le panneau de l'éditeur qui montre les workers | P3c au plus tôt ; il n'appellera que les commandes du §9 |

**En quoi ce système fait mieux qu'Unreal.** L'ordonnanceur ne touche pas à l'image :
C-11 est sans objet. Il touche directement au temps de frame CPU (C-10, banc `cmp-1` à
partir de P3). Unreal fixe le nombre de workers d'un jeu par une formule figée, plafonnée à
quatre sous macOS, sans distinguer les cœurs (TSK-F7, TSK-F6), et lit ses réglages de
threads au démarrage seulement (TSK-F18). Ici, le nombre de workers est une règle sur ce
que le processus a le droit d'utiliser, rejouée en marche. **Exemple de ce que la règle
donne** (§3.3, table complète) : sur la machine de mesure (8 cœurs performance, 4
efficacité), 8 workers de frame et 4 de service ; sur un PC de 16 cœurs d'un seul niveau,
15 et 1, et les 15 prennent aussi le travail de fond entre deux étapes ; dans un conteneur
limité à 2,5 processeurs, 2 et 1.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Aucune allocation par tâche** : une tâche du graphe est une référence de 64 bits, les files ont une capacité fixe qui ne dépend pas du nombre de workers, les tâches à charge fixe viennent d'une réserve allouée au démarrage | `TSK-F1`, `TSK-F2`, `TSK-F19` | C-2 (test bloquant, sonde par tâche) ; `bench/ordonnanceur`, « allocations » |
| **Le nombre de workers suit ce que le processus a le droit d'utiliser**, sans plafond, sur toute forme de machine (un cœur, deux niveaux, trois niveaux, cent vingt-huit cœurs, conteneur limité), et suit ses changements en marche ; chaque classe est **relue** auprès du système | `TSK-F6`, `TSK-F7`, `TSK-F18` ; `CL-15` (demande de priorité sans effet, en silence) | test de la règle sur les topologies de §3.3 et des topologies tirées au hasard (§12) ; C-4 (≥ 80 % d'efficacité à 8 workers sur la machine de mesure) ; suite de tests jouée à 1, 2, 3, 64 et 256 participants forcés (§12) ; test « classe relue » |
| **Un seul monde de files, la priorité avant la localité** : toutes les files rangent les mêmes bandes de priorité ; un participant prend toujours la bande la plus haute qui a du travail | `TSK-F3`, `TSK-F8` | test « urgence d'abord » ; `bench/ordonnanceur`, « inversion » : retard d'une tâche urgente borné par le budget de lot, et chaque dépassement nommé (§3.20) |
| **Chercher du travail ne coûte rien quand il n'y en a pas, et un worker qui n'a rien à faire dort** ; attente active bornée en temps, étalonnée au démarrage sur le coût d'un réveil de la machine où l'on tourne ; aucun réveil périodique de l'ordonnanceur lui-même : au repos, seuls les minuteurs que les modules déclarent réveillent un thread (0,1 réveil par seconde dans la composition par défaut, §3.9) | `TSK-F8`, `TSK-F11`, `TSK-F16` | `bench/ordonnanceur`, « recherche vide » et « repos » (avec les modules par défaut : autant de réveils que les minuteurs déclarés en demandent, §3.9) ; C-5 (`bench/scene-immobile-cpu`, `frame.md`) : ≤ 1 réveil par seconde pour tout le processus au repos ; un lot de pas où rien ne change coûte un réveil de worker, quel que soit le nombre de pas (test « enchaînement », §12) ; une piste immobile s'endort et ne lance plus de lot (`frame.md` §3.10) |
| **8 Kio de files par participant** au lieu d'environ 1,25 Mio, quel que soit le nombre de workers | `TSK-F17` | `task.worker.list` |

## 2. Exigences reprises des specs

### `core-taches-threads.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` un seul ordonnanceur, aucune seconde file aux priorités non comparables | §3.6 : quatre bandes de priorité communes à toutes les files ; les threads attachés (thread principal, conducteur de frame) ont une boîte de réception rangée par les mêmes bandes (§3.11) ; aucun thread n'a de boucle de files à lui |
| `EX-2` dépendances sans bloquer un worker : prérequis, imbrication, séquenceur, jalon manuel | prérequis : arêtes du graphe et départ d'une exécution après une autre (§3.7) ; imbrication : une tâche ajoute des enfants comptés dans son nœud, qui ne finit qu'après eux (§3.7) ; séquenceur : voie à une place (§3.14) ; jalon : nœud que l'on termine de l'extérieur (§3.7) |
| `EX-3` attendre fait du travail utile ; toute attente bloquante visible ; nombre de workers maîtrisé | attente coopérative : celui qui attend exécute des tâches (§3.10) ; aucune attente dans une tâche ; aucune compensation par threads de réserve ; les attentes bloquantes (threads extérieurs, tâches déclarées bloquantes) sont comptées et lisibles (`task.status`) |
| `EX-4` zéro allocation par tâche sur le chemin chaud | §3.5, §6 ; C-2 et sonde par tâche (§12) |
| `EX-5` nombre de workers suivant le matériel, sans plafond ; classes de cœurs distinguées | §3.3 : une fonction pure des **unités que le processus a le droit d'utiliser** (cœurs permis, quota, masque) : la famille de frame a tous les cœurs rapides libres et au moins la moitié des unités, la famille de service le reste, au moins un ; jouée sur 22 topologies injectées (un cœur, trois niveaux, 128 cœurs, conteneur) ; rejouée quand le matériel disponible change (§3.15) ; §3.4 : les deux familles demandent des classes différentes |
| `EX-6` classes par rôle et par plateforme ; un thread critique n'est pas relégué sans décision explicite | §3.4 : table rôle → classe, chaque classe est un réglage ; jamais de priorité POSIX. Limite écrite : sans épinglage, le système peut placer un thread critique sur un cœur efficacité sous forte charge ; le moteur demande, vérifie que la demande est prise, mesure le placement (`prep-ordonnanceur` A) ; il ne peut pas l'interdire |
| `EX-7` boucle parallèle : l'appelant participe, granularité adaptative, pas d'allocation par worker, interruption du travail de fond | un thread attaché de rôle `Participant` exécute des tâches de l'exécution qu'il attend (§3.10) ; le conducteur de `frame.md`, lui, ne participe pas : il dort jusqu'à la fin de l'étape, choix de `frame.md` ; lots calculés à chaque exécution depuis le plan du nœud (§3.7) ; aucune donnée par worker allouée ; un travail de fond découpé en pas cède sa place quand une bande plus haute attend (§3.13) |
| `EX-8` traçage et statistiques sans coût quand personne n'écoute | zones de profilage compilées seulement dans un build instrumenté ; durée par nœud coupée par défaut dans un jeu livré ; compteurs de base sur des lignes privées, sans opération atomique de lecture-modification-écriture, mesurés et coupables (§3.17) |
| `EX-9` attente d'une tâche par son propre thread = erreur identifiable | `task.wait_inside_task` et `task.wait_on_worker` (§3.10), rendus tout de suite, jamais une attente |
| `EX-10` tout réglage lisible et modifiable par commande | §9, réglages `task.*`, par `setting.get` et `setting.set` (`reglages.md`) |
| `EX-11` test de passage à l'échelle, machine hétérogène comprise | `bench/ecs-scaling` (C-4) et `bench/ordonnanceur` à 1, 2, 4, 8 workers de frame, puis avec les workers de service, sur la machine de mesure ; suite de tests à 1, 2, 3, 64 et 256 participants forcés et règle jouée sur des topologies injectées (§12, §3.21) |
| `EX-12` aucun plafond propre à une plateforme sans mesure ; valeur et règle lisibles | aucun plafond ; `task.topology.get` rend la règle, ses paramètres et les nombres qu'elle donne ; `task.topology.plan` dit ce qu'elle donnerait sur une autre machine (§9) |
| `EX-13` priorité effectivement appliquée et vérifiable | §3.4 : classe relue par `NSThread::currentThread().qualityOfService()` après la demande (essai : relecture exacte pour les cinq classes) ; écart → état `refused` du thread, événement `task.thread.class_refused`, journal ; jamais en silence |
| `EX-14` dormir jusqu'à un signal, sans interrogation ; défaut déclaré = valeur effective | §3.9 ; les réglages sont lus et appliqués au démarrage, puis à chaque changement (§9) ; aucun minuteur n'existe sans tâche à faire |
| `EX-15` recherche de vol non biaisée, coût indépendant du nombre de workers quand rien n'est à voler | §3.6 : un masque « file peut-être non vide » par bande, départ tiré au hasard parmi ses bits ; une seule lecture jusqu'à 64 participants, puis une de plus par tranche de 64 : le coût ne dépend que du nombre de mots du masque, pas du nombre de files à parcourir (écart à « indépendant », écrit) |
| `EX-16` séquenceur à ordre documenté et stable, prérequis compris | §3.14 : ordre de dépôt, toujours ; un élément dont le prérequis n'est pas fini bloque la voie au lieu d'être doublé |
| `EX-17` structure sans verrou bornée, comportement défini à l'épuisement | §3.6, §3.5 : aucune structure à nœuds ; tout est de capacité fixe ; file locale pleine → file globale ; file globale pleine → selon le poseur et la bande (§3.6) : un participant de frame exécute sur place une tâche de frame, toute autre tâche est refusée à l'appelant, jamais exécutée sur place par le conducteur ni sur un worker de frame ; un lot lié à un thread a sa place réservée à l'installation ; réserve de tâches pleine → erreur `task.pool_full` ; chaque cas compté |

| Question | Réponse |
|----------|---------|
| `Q-1` threads « spéciaux » sans chemin séparé, tâche liée au thread qui possède la donnée | Un thread qui possède une donnée s'**attache** à l'ordonnanceur (§3.11) : il reçoit une boîte de réception rangée par les mêmes bandes, et un nœud du graphe peut porter « ce thread-là » comme affinité. Il vide sa boîte dans sa propre boucle (`pump`) et, si son rôle le permet, vole du travail quand il n'a rien. Il n'y a pas de seconde file de priorités : la boîte est une file de plus dans le même ordre de prise |
| `Q-2` éviter l'allocation par tâche ; durée de vie des poignées | Trois formes de tâches (§3.5) : nœud de graphe (référence `u64`, rien d'alloué), tâche à charge fixe (emplacement d'une réserve fixe, 32 octets de charge), tâche en boîte (fermeture allouée : hors de la frame seulement, C-2 le refuse dedans). Une poignée d'exécution (`RunTicket`) est générationnelle : elle survit sans danger à la réutilisation de son emplacement |
| `Q-3` ce qui remplace la sur-souscription ; plafond d'attente bloquante | L'attente coopérative (un thread attaché de rôle `Participant` exécute des tâches en attendant ; le conducteur de `frame.md` n'attend pas : la fin lui arrive par son port) et l'interdiction d'attendre dans une tâche (on déclare une dépendance à la place). Aucune compensation par threads. Attente bloquante : seulement hors des workers de frame, comptée ; les tâches bloquantes de la famille de service sont plafonnées (`task.service.max_blocking`) |
| `Q-4` répartir les cœurs performance et efficacité entre familles ; comment le dire au système | La règle de §3.3 range les unités rapides dans la famille de frame (classe `Critical`, interactive pour l'utilisateur) et donne le reste au service (classe `Economy`, utilitaire, sur une machine à plusieurs niveaux ; `Standard` sur un seul) ; là où le système ne donne pas la capacité des niveaux, la famille de frame a au moins la moitié des unités et la classe oriente le placement. Sous macOS, on l'exprime par la classe seule, la seule voie documentée (spec 6.9) ; l'étiquette d'affinité n'est pas utilisée (§10). Sous Linux et Windows, par l'affinité des workers de frame au masque des niveaux rapides (`task.pin_workers`, §3.4), conçue, non mesurée. Ce que le système en fait réellement, mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère) : la classe exprime une intention, le système place selon la charge ; l'utilitaire n'envoie que 7,3 % du service sur les cœurs efficacité à 4 threads (§3.25 point 1) |
| `Q-5` réveil le moins coûteux depuis le thread qui lance, sans laisser un cœur inactif | Réveiller un seul worker, et seulement si personne ne cherche déjà ; celui qui trouve du travail réveille le suivant (§3.9). Le conducteur peut **réveiller d'avance** les workers juste avant le début d'une frame, quand `frame.md` sait quand elle commence. Politique « en chaîne » ou « d'un coup » : mesurée (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`), dans le bruit, donc en chaîne, le repli (§3.25 point 4) |
| `Q-6` héritage ou élévation de priorité | Aucun mécanisme : l'inversion est évitée par construction. Aucune tâche n'attend une autre (les dépendances sont des arêtes) ; aucun verrou ; un nœud de frame ne peut pas dépendre d'un travail de fond (refusé à la compilation du graphe) ; une tâche urgente est prise au prochain lot fini par n'importe quel participant : son retard est borné par le budget de lot, et chaque dépassement est nommé (§3.20 ; `bench/ordonnanceur`, partie « inversion »). C'est aussi ce que demande Apple : ne pas faire dépendre un travail de haute classe d'un travail de basse classe (§8) |
| `Q-7` un pool séparé pour l'I/O et le travail bloquant ? | Non en P1 : la famille de service exécute les tâches déclarées bloquantes, plafonnées par `task.service.max_blocking` ; elles sont refusées dans les bandes de frame. Les entrées-sorties sans thread bloqué viennent avec P4 |
| `Q-8` lier tâches et graphe de systèmes sans recréer des tâches individuelles | Le graphe est compilé une fois quand ses nœuds changent (§3.7) : tableaux plats des prédécesseurs et des suivants, compteurs remis à leur valeur par chaque nœud quand il finit ; chaque frame ne fait que poser les racines |
| `Q-9` primitives pour les données de jeu | Aucun verrou. `WorkerLocal<T>` (une valeur par participant, réduite par un nœud suivant ; réductions entières exactes seulement), `BlockOutput<T>` (une case par bloc, lue dans l'ordre des blocs : §3.18), le tampon de frame et l'arène de tâche de `core.md`, les emprunts vérifiés à l'exécution de l'ECS (§3.8), des compteurs atomiques alignés (`CacheAligned`) |
| `Q-10` taille de file locale ; borne mémoire par worker | 256 emplacements de 8 octets par bande (4 bandes) : 8 Kio par participant, **quel que soit le nombre de participants** : un nœud est posé comme une plage coupée en deux à la demande, qui n'occupe que ⌈log₂ k⌉ emplacements (§3.7) ; la file globale et la réserve de tâches suivent le nombre maximal de participants (`auto`) |
| `Q-11` attente avant sommeil en temps ? coupée sur les cœurs efficacité ? | En temps, oui : la rotation est bornée par une durée lue à l'horloge monotone, réglée par famille ; défaut `auto` : étalonné au démarrage sur le coût d'un réveil **de la machine où l'on tourne** pour la frame (§3.9) ; **aucune** rotation pour le service sur une machine à cœurs lents |
| `Q-12` attribution des rôles aux niveaux de cœurs | Par niveau seulement (clés documentées `hw.perflevel*`) ; le moteur ne s'appuie sur **aucun** numéro de cœur, ni sur la numérotation du firmware : sans épinglage, un thread peut changer de cœur à tout instant, donc un numéro ne dirait rien d'utile (§3.3) |
| `Q-13` un séquenceur distinct, ou une propriété des tâches ordinaires ? | Une voie (§3.14) : une file ordonnée et un nombre maximal de tâches simultanées ; séquenceur = voie à une place, limiteur = voie à n places. Ses éléments sont des tâches à charge fixe ordinaires : aucune planification complète par maillon (`TSK-F20`) |
| `Q-14` une classe ou une priorité POSIX par rôle ; vérifier au démarrage | La classe, toujours, posée par le thread sur lui-même dès sa création, avant toute autre chose ; aucun code du moteur ne pose une priorité POSIX (l'outil qui le ferait, la politique à tourniquet, est un réglage de classe à part, refusé par défaut : §3.4). Vérification : relecture immédiate (§3.4) |

### Ce que le brief de P1 et les deux premiers designs demandent en plus

| Demande | Réponse |
|---------|---------|
| Contrat de l'arène de tâche, `core.md` §6.1 | **Honoré au niveau (a)**, tel que l'essai A de `core.md` le prouve : la boucle de chaque participant possède son `WorkerArena` et prête un `TaskScratch<'t>` à chaque tâche, une lecture atomique du numéro d'étape par tâche (§3.16). **Niveau (b) non offert** : ce design n'a pas de portée (§3.8) ; ce qui passe d'une tâche à une autre va dans un `FrameBuffer`, un `BlockOutput` ou un `WorkerLocal`, selon le contrat de §3.18 |
| Démarrage des modules en deux temps, `core.md` §3.7 (`428e254`) : `prepare`, puis `install` | **`prepare`** (lire, décoder, allouer, sans le monde) : tâches en boîte de bande `Deferred` (travail de fond), les modules d'un même rang en parallèle, hors de tout lot de pas ; au démarrage, avant le premier lot, la famille de frame les prend aussi (aucune étape ne peut encore en souffrir) et la façade attend leur fin de façon coopérative (§3.10) ; à l'allumage en jeu, seule la famille de service les prend, et les pistes continuent pendant ce temps (§3.13). **`install`** (poser dans le monde) : nœud exclusif du **lot de service** de la piste (§3.12), dans l'ordre du tri ; `stop`, `trim` et `settings_changed` passent par le même lot |
| Tâches de service hors du graphe (journal, pression mémoire, vidage des caches), `core.md` §3.5, §6.4 | journal et pression : bande `Service`, minuteurs et dépôt au point de service (§3.12) ; le **vidage des caches** n'est pas une tâche de la bande `Service` : c'est le nœud S5 du **lot de service** de la piste, qui part en bande `Frame` (§3.12, `frame.md` §3.6 et §3.8 ; amendement du 2026-11-19) |
| Sonde d'allocation par tâche du mode diagnostic de C-2, `core.md` §12 | option de compilation `allocation-probe` de `t3dd_tasks` : la boucle enveloppe chaque tâche de frame dans une portée de comptage par thread et garde le nom de la tâche fautive (§3.17) |
| Thread dédié du point d'entrée, sa classe, sa pile ; travaux de fond annulables ; ce qui réveille quoi, `commandes.md` §5 et §13 | `spawn_dedicated` (§3.11, classe `Economy`, pile réglable) ; `JobRunner` implémente `BackgroundRunner` (§3.13) ; réveils : §3.9 et §5 |
| Un module éteint n'a aucun système ordonnancé et ne coûte rien (DEC-101) | ses nœuds sortent du graphe recompilé à la frontière ; ses minuteurs sont retirés à son étape `stop` (§3.7, §3.12) |
| Exceptions de l'instrumentation (DEC-093), « Reçu de P0 » | prises comme un fait : dans un build instrumenté, le client du profileur garde ses threads hors de l'ordonnanceur, et ses verrous (marque de frame, zones GPU) restent admis ; chaque participant nomme son thread pour le profileur et ouvre une zone par tâche ; aucun chiffre publié ne vient d'un build instrumenté (§3.17) |

## 3. Architecture

### 3.1 Deux crates

```text
couche 0  t3dd_topology   topologie par niveau de cœurs, état d'énergie, classes de threads (poser, relire)
                          (t3dd_base ; gdt-cpus ; sur les systèmes d'Apple : sysctl, objc2, objc2-foundation)
couche 1  t3dd_tasks      participants, files fixes, vol, sommeil, graphe de frame, tâches à charge fixe,
                          voies, minuteurs et service, travaux de fond, threads attachés et dédiés,
                          compteurs, commandes task.*
                          (t3dd_base, t3dd_alloc, t3dd_collections, t3dd_journal, t3dd_topology,
                           t3dd_profiling, t3dd_command, t3dd_settings)
```

`t3dd_topology` reste en couche 0 parce que `t3dd_alloc` et `t3dd_journal` n'en ont pas
besoin, mais que tout ce qui crée un thread en a besoin. Elle ne crée aucun thread.
`t3dd_tasks` ne connaît ni l'ECS, ni la frame : elle exécute des nœuds que d'autres lui
décrivent (§3.7). Aucune des deux n'a de script de build (DEC-094) ; aucune ne contient
`unsafe`.

### 3.2 Module au choix ou socle (DEC-101)

**Les deux crates sont du socle** (`core.md` §3.2 les y range) : aucun projet ne tourne
sans exécuter ses systèmes, et le thread qui conduit la frame est attaché à
l'ordonnanceur (ou créé par lui en P2). Ce qu'elles coûtent quand rien ne tourne : des workers endormis dans une
attente du système (zéro CPU, zéro réveil), 8 Kio de files et une arène par participant,
la réserve des tâches à charge fixe (§6). Ce qu'un **module éteint** y laisse : rien — ses
nœuds ne sont plus dans le graphe, ses minuteurs sont retirés, ses voies sont fermées par
son étape `stop` (`core.md` §3.7) ; test « module éteint » (§12).

### 3.3 La topologie, et la règle des nombres de workers

**Le principe (DEC-105).** Le moteur ne suppose rien de la machine. Il lit ce que le
**processus a le droit d'utiliser**, pas ce que la machine possède ; il en tire les nombres
de workers par une **fonction pure** ; il rejoue cette fonction quand ce qu'il a le droit
d'utiliser change (§3.15). Un chiffre de la machine de mesure ne paraît ici que comme
exemple de ce que la règle donne.

**Ce qui est lu.** `CpuTopology` est une valeur lue hors de toute frame par
`read_topology()`, ou **donnée** par un test ou un réglage de développement (§3.21).

| Ce qui est lu | macOS (mesurable ici) | Linux (conçu, non mesuré) | Windows (conçu, non mesuré) |
|---------------|-----------------------|---------------------------|-----------------------------|
| niveaux de cœurs, du plus rapide au plus lent | `hw.nperflevels`, `hw.perflevelN.name` (par `gdt-cpus` et `sysctl`) ; si ces clés manquent (Mac à processeur Intel, certaines machines virtuelles), la topologie compte un seul niveau, fait de tous les cœurs que donne `available_parallelism` `[à vérifier sur ces machines : aucune n'est disponible ici]` | `gdt-cpus` : capacité de chaque cœur (`cpu_capacity`, 0 à 1 024) | `gdt-cpus` : classe d'efficacité de chaque cœur |
| **capacité relative** d'un niveau | **non donnée** : seuls l'ordre et le nom des niveaux le sont | donnée (capacité moyenne du niveau ÷ celle du niveau 0) | non donnée (un rang seulement) |
| **cœurs permis** au processus, par niveau | les cœurs disponibles de chaque niveau (`hw.perflevelN.logicalcpu`), bornés par `available_parallelism`. Aucune interface de masque d'affinité d'un processus n'est documentée sous macOS (spec 6.9 : pas d'épinglage) `[à vérifier : documentation d'Apple]`. Mais le système **peut borner un processus entier** (plafonds de classe d'un processus lancé en arrière-plan ou bridé, spec 6.9) : les cœurs disponibles ne le montrent pas. Le moteur le voit par la **relecture de la classe** de chaque worker (§3.4) : une classe relue plus basse que demandée met le worker en état `refused` et émet `task.thread.class_refused` ; la règle ne change pas ses nombres pour autant (risque, §13 ; mesuré, A5, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : la classe relue ne suffit pas, d'où la sonde de vitesse, §3.25 point 3). Le mode basse consommation ne change pas `logicalcpu` (E2, basculé par le mainteneur, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : 12, 8, 4 des deux côtés) ; il ralentit les cœurs performance d'environ 16,5 %, sur batterie, à remesurer sur secteur (§3.25 point 9) | le masque d'affinité lu par `gdt-cpus` `current_affinity` (c'est le masque **du thread** appelant ; lu par le thread de démarrage avant toute pose d'affinité par le moteur, il vaut le masque hérité du processus) croisé avec les cœurs de chaque niveau ; le quota du groupe de contrôle, que `std::thread::available_parallelism` lit (cgroup v1 et v2 : documentation de la bibliothèque standard au commit `58cf8f9c35`) | les processeurs que liste `gdt-cpus` (`CpuInfo`, tous les groupes) ; le masque lu par `current_affinity` ne porte qu'**un** groupe de 64 processeurs (masque du thread, par conception du système) : le moteur suppose que le processus a droit à tous les groupes listés, ce qui est le défaut depuis Windows 11 et Windows Server 2022 ; un masque de processus restreint à d'autres groupes, ou un objet de travail qui limite le processeur, n'est pas lu : risque (§13) |
| maximum de cœurs, à vie du processus | `hw.perflevelN.logicalcpu_max` | cœurs en ligne possibles (`gdt-cpus`) | processeurs que `gdt-cpus` liste, tous groupes compris |
| fils matériels par cœur | 1 (pas de multithreading simultané sur Apple Silicon) | `gdt-cpus` | `gdt-cpus` |
| caches par niveau, ligne de cache, page | clés par niveau, **jamais** les clés non qualifiées (spec 6.9) ; ligne et page lues une fois par `t3dd_alloc` | `gdt-cpus` | `gdt-cpus` |
| mode basse consommation, état thermique | `NSProcessInfo` par `objc2-foundation`, interface sûre | non lu en P1 | non lu en P1 |

Relevé sur la machine de mesure le 2026-11-17 (exemple) : 2 niveaux ; « Performance »,
8 cœurs, 4 par L2 de 16 Mio ; « Efficiency », 4 cœurs, L2 de 4 Mio ; ligne de 128 octets ;
page de 16 384 octets.

**La règle** (`plan_workers`, fonction pure de `t3dd_topology` ; tous ses paramètres sont
des réglages, §9) :

1. `N` = unités permises : les cœurs permis (ou leurs fils matériels si la constante de
   règle `COUNT_HARDWARE_THREADS` le dit), bornés par le quota de processeur **arrondi
   au-dessus**. Pourquoi au-dessus : au-dessus de la partie entière, le travail en plus est
   celui de la famille de service, qui dort le plus souvent ; arrondir en dessous laisserait
   la fraction sans emploi en permanence. Le prix : quand toutes les familles travaillent en
   même temps, le processus dépasse son quota et le système le freine jusqu'à la période
   suivante — risque écrit (§13), conçu sous Linux, non mesuré.
2. Niveaux **rapides** : le niveau 0, plus tout niveau dont la capacité relative est connue
   et au moins `FAST_LEVEL_MIN_CAPACITY` (0,6). Là où le système ne donne que des
   noms (macOS), seul le niveau 0 est rapide : la règle ne range jamais d'office un niveau
   inconnu dans le travail de fond, elle laisse la classe de qualité de service orienter le
   placement (§3.4). `F` = unités permises des niveaux rapides.
3. `occ` = threads attachés ou dédiés qui **déclarent occuper un cœur** pendant la frame
   (thread de soumission au GPU, thread audio : §3.19) ; `A = max(1, N − occ)`.
4. Si `A = 1` : un worker de frame et un worker de service (un thread de plus que d'unités :
   le worker de service dort tant qu'il n'a pas de travail de fond, le conducteur aussi).
5. Sinon : plancher de service `S₀ = max(1, ⌈A × SERVICE_MIN_SHARE⌉)` (1/16) ;
   famille de frame `f = clamp(max(F − occ, ⌈A × FRAME_MIN_SHARE⌉), 1, A − S₀)`
   (part minimale : 1/2) ; famille de service `s = A − f`.
6. Tâches bloquantes permises : `max(1, ⌊s × BLOCKING_SHARE⌋)` (1/2).

**Les paramètres de la règle sont des constantes nommées, pas des réglages.** Les nombres
qu'elle donne sont des réglages à défaut `derived(…)` (§9) ; or une règle dérivée de
`reglages.md` §3.3 ne lit que des **faits**, jamais d'autres réglages. Ses paramètres
sont donc des constantes de `t3dd_topology`, chacune avec sa raison et la mesure qui peut
la changer par amendement :

| Constante | Valeur | Raison | Ce qui la changerait |
|-----------|--------|--------|----------------------|
| `FRAME_MIN_SHARE` | 1/2 | sur une machine dont le système ne donne que des noms de niveaux, la frame a au moins la moitié des unités, quelle que soit la forme ; en dessous, une machine à 2 cœurs rapides et 8 lents laisserait l'image à 2 workers | `bench/ordonnanceur`, « aide » et D2 sur la machine de mesure ; conçu ailleurs |
| `SERVICE_MIN_SHARE` | 1/16 | un worker de fond par seize unités, pour que le fond progresse sur une très grosse machine sans prendre plus d'un seizième à l'image | `bench/ordonnanceur`, « fond » |
| `FAST_LEVEL_MIN_CAPACITY` | 0,6 | un niveau qui fait au moins 60 % du plus rapide termine ses lots sans allonger la fin d'une étape de plus que l'écart entre lots ; seulement là où la capacité est donnée (Linux) | conçu, non mesuré : aucune machine à capacités connues ici |
| `BLOCKING_SHARE` | 1/2 | au moins la moitié des workers de service restent libres pour les tâches qui ne bloquent pas | `bench/ordonnanceur`, « fond » avec lectures de fichiers |
| `COUNT_HARDWARE_THREADS` | faux | un worker par cœur vaut partout ; compter les fils matériels ne se décide que mesure à l'appui | `bench/ordonnanceur`, « fils matériels », sur une machine qui en a |

L'auteur ne règle pas ces constantes : il règle les nombres eux-mêmes
(`task.frame_workers`, `task.service_workers`, `task.service.max_blocking`), qui
acceptent un nombre ou `auto`. Si `reglages.md` permet un jour à une règle dérivée de lire
des réglages de son propre ensemble, ces constantes redeviendront des réglages (demande non
bloquante, §13).

Le conducteur de `frame.md` n'est compté nulle part : il ne calcule pas, il décide et dort.
Un thread attaché qui **participe** (rôle `Participant`) n'est pas un cœur de plus : il
prend la place d'un worker de frame pendant qu'il attend.

**Ce que la règle donne** — calculé par l'essai `rule-essai` (la fonction ci-dessus en Rust
sûr, jouée sur des topologies injectées, sans matériel) ; chaque ligne dit si elle est
mesurée sur une vraie machine :

| Machine (unités permises) | Frame | Service | Bloquantes | Statut |
|---------------------------|:---:|:---:|:---:|--------|
| 1 cœur | 1 | 1 | 1 | simulé par test ; deux threads pour un cœur, voir plus bas |
| 2 cœurs, un niveau | 1 | 1 | 1 | simulé |
| 4 cœurs, un niveau | 3 | 1 | 1 | simulé |
| 2 rapides + 8 lents (noms seulement) | 5 | 5 | 2 | simulé |
| 4 + 4 | 4 | 4 | 2 | simulé |
| 6 + 6 | 6 | 6 | 3 | simulé |
| 4 + 6 | 5 | 5 | 2 | simulé |
| **8 + 4 (machine de mesure)** | **8** | **4** | **2** | **mesurable ici** (classes relues ; placement : `prep-ordonnanceur` A) |
| 8 + 4, un thread de soumission au GPU déclaré occupant | 7 | 4 | 2 | simulé |
| 1 + 3 + 4, capacités 1 / 0,85 / 0,4 (Linux) | 4 | 4 | 2 | simulé |
| 1 + 3 + 4, noms seulement | 4 | 4 | 2 | simulé |
| 8 cœurs / 16 fils, cœurs comptés (défaut) | 7 | 1 | 1 | simulé |
| 8 cœurs / 16 fils, fils comptés | 15 | 1 | 1 | simulé |
| 16 cœurs / 32 fils, cœurs comptés | 15 | 1 | 1 | simulé |
| 16 cœurs / 32 fils, fils comptés | 30 | 2 | 1 | simulé |
| 8 rapides (2 fils) + 16 lents (capacité 0,45), cœurs comptés | 12 | 12 | 6 | simulé |
| même machine, fils comptés | 16 | 16 | 8 | simulé |
| 64 cœurs | 60 | 4 | 2 | simulé |
| 128 cœurs | 120 | 8 | 4 | simulé |
| hôte de 16 cœurs, conteneur limité à 2,5 processeurs | 2 | 1 | 1 | simulé ; la lecture du quota est conçue, non mesurée |
| hôte de 12 cœurs, masque d'affinité de 4 cœurs rapides | 3 | 1 | 1 | simulé ; lecture du masque conçue, non mesurée |
| machine virtuelle, 2 processeurs virtuels, un niveau | 1 | 1 | 1 | simulé |

Ce que la table montre : sur toute forme de machine, la famille de frame a au moins la
moitié des unités permises et tous les cœurs rapides qui ne sont pas occupés ; le travail de
fond a toujours au moins un worker ; aucun cœur permis n'est sans emploi (sur un seul
niveau, le worker de service aide aussi la frame : §3.6 ; entre deux étapes, les workers de
frame prennent le travail de fond : §3.13).

**Plus de threads que de cœurs** : seulement quand `A = 1` (un thread de plus). Le worker de
service, de classe plus basse, et le conducteur dorment tant qu'ils n'ont rien ; quand tout
travaille, le système partage le cœur, et un nœud ne peut jamais attendre une tâche de
service (§3.7), donc rien ne se bloque. Le test « un cœur » le vérifie (§12).

**Cœurs ou fils matériels** (constante de règle `COUNT_HARDWARE_THREADS`, défaut : cœurs ; l'auteur qui veut compter les fils règle `task.frame_workers`). Deux fils d'un
même cœur partagent ses unités de calcul : pour des systèmes de calcul serré, le second fil
rapporte peu et allonge la queue des lots ; le défaut « cœurs » est le choix prudent, le banc
annoncé (« fils matériels », conçu, mesurable seulement sur une machine qui en a) le
confirme ou le renverse. Sur la machine de mesure, sans objet.

**Windows au-delà de 64 processeurs logiques** : les processeurs sont rangés en groupes de
64 ; avant Windows 11 et Windows Server 2022, un processus est confiné à un groupe par
défaut, et `available_parallelism` peut sous-compter ou sur-compter (documentation de la
bibliothèque standard, même commit). Le moteur compte les processeurs de tous les groupes
que liste `gdt-cpus` ; il place ses workers de frame par l'**affinité souple** (ensembles de
processeurs, `gdt_cpus::set_thread_soft_affinity`, le seul outil de `gdt-cpus` qui traverse
les groupes : lu dans son source 0.2606.1), selon `task.pin_workers` (§3.4). C'est conçu,
non mesuré, et écrit en risque (§13).

**Aucun numéro de cœur sous macOS.** macOS n'expose aucun épinglage (spec 6.9) : ni le vol
par groupe de cache, ni un placement par cœur n'y ont de sens. Sous Linux et Windows, le
placement des threads critiques est conçu en §3.4 (« Affinité des threads critiques »), non
mesuré.

### 3.4 Les classes de threads, posées et relues

Le moteur nomme ses classes par ce qu'elles demandent ; chaque classe est posée par **un
seul niveau de `gdt-cpus`** (`ThreadPriority`), que la bibliothèque traduit pour chaque
système. Ce tableau dit ce que `gdt-cpus` 0.2606.1 fait réellement (lu dans son source,
modules `scheduling_policy` de chaque système), **et rien de plus** : sous Linux, elle ne
pose que la gentillesse ; sous Windows, que la priorité de thread. Ni la borne
d'utilisation de Linux (`uclamp`), ni le mode « Eco » de Windows (limitation d'énergie
d'un thread) ne sont offerts : ce design ne les emploie pas (pourquoi, et ce qu'il faudrait
pour les avoir : « Frontières non Rust », §10).

| `ThreadClass` | Ce qu'elle demande | niveau `gdt-cpus` | macOS (mesurable) | Linux (conçu, non mesuré) | Windows (conçu, non mesuré) |
|---------------|--------------------|-------------------|-------------------|---------------------------|-----------------------------|
| `Critical` | latence et débit maximaux : le chemin de la frame | `Highest` | interactive pour l'utilisateur, décalage 0 | gentillesse −10 si le système la permet ; sinon le thread garde la sienne, et `gdt-cpus` le rend (état « dégradé », relu) | `THREAD_PRIORITY_HIGHEST` |
| `Prompt` | l'utilisateur attend le résultat | `Normal` | initiée par l'utilisateur | 0 | `THREAD_PRIORITY_NORMAL` |
| `Standard` | sans intention particulière | `BelowNormal` | défaut | 5 | `THREAD_PRIORITY_BELOW_NORMAL` |
| `Economy` | débit avec économie d'énergie : service, point d'entrée, travaux de fond | `Lowest` | utilitaire | 10 | `THREAD_PRIORITY_LOWEST` |
| `Idle` | travail que personne n'attend | `Background` | arrière-plan | 19 | `THREAD_PRIORITY_IDLE` |
| `RealtimeAudio` (seconde passe) | un bloc de son à l'heure, toujours : le fil de l'appareil | — (aucun niveau de `gdt-cpus` ne la porte) | groupe de travail de l'appareil (P6b) | rtkit ou FIFO (P6b) | MMCSS « Pro Audio » (P6b) ; en P1, partout : refusée et dite, repli `task.realtime_audio_fallback_class` (§3.23, point 7) |
| `FixedRealtime` | priorité fixe, sans décroissance | `TimeCritical` | tourniquet POSIX 47 : **sort le thread des classes pour de bon** (spec 6.9) | gentillesse −20 si permise (le tourniquet temps réel de Linux passe par `promote_thread_to_realtime`, non employé) | `THREAD_PRIORITY_TIME_CRITICAL` |

Sous Linux et Windows, une priorité de thread n'oriente pas vers un type de cœur : c'est
l'**affinité** (ci-dessous) qui le fait.

**Rôles et défauts** (chaque défaut est un réglage, §9) :

| Rôle | Classe par défaut | Pourquoi |
|------|-------------------|----------|
| conducteur de frame (attaché, `frame.md`) | `Critical` | il décide et lance chaque étape ; un retard chez lui retarde toute la frame |
| worker de frame | `Critical` | travail de frame ; classe que la documentation d'Apple réserve au travail que l'utilisateur voit (§8) ; le mainteneur a choisi de garder cette classe du système (question 2, DEC-108) : `FixedRealtime` reste un réglage que l'auteur peut prendre, jamais le défaut, même si `prep-ordonnanceur` A la trouve meilleure |
| thread principal (attaché) | `Critical` (le système le lui donne déjà : relu « interactive » dans l'essai) | boucle d'événements (P2) |
| worker de service | `auto` : sur une machine qui a des niveaux plus lents, **`Idle` sous macOS, défaut pris en attendant la remesure** (à trancher par la mesure, TM-1 ; §3.25 point 1, §13) : la règle commune le lit dans la mesure faite ; dans le bruit à la remesure, `Economy`, le repli (la combinaison `Idle` pendant qu'une image calcule et `Economy` sinon reste une candidate, seulement là où elle est mesurée) ; ailleurs, `Economy`, conçu, non mesuré ; `Standard` sur une machine d'un seul niveau, où ses workers aident la frame (§3.6) | la documentation d'Apple : utilitaire = équilibre entre réactivité, vitesse et énergie ; arrière-plan = un thread qui peut ne pas tourner du tout pendant longtemps. Mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère) : un thread seul, de quelque classe, tourne aussi vite qu'un interactif tant que la machine n'est pas occupée ; à N = 4, l'utilitaire n'envoie que 7,3 % du service sur les cœurs efficacité, l'arrière-plan 74 % ; la classe exprime donc une intention, et le système place selon la charge. Sur un seul niveau, il n'y a pas de cœurs lents vers lesquels l'orienter, et une classe basse le ralentirait quand il aide la frame |
| thread dédié du point d'entrée (`commandes.md`) | `Economy` | demandé par `commandes.md` §5 : il ne doit pas prendre un cœur performance au repos |
| travail de fond très long et sans attente de l'utilisateur | reste sur les workers de service, à leur classe (`task.service_class` : `Idle` sous macOS en attendant TM-1, `Economy` ailleurs) ; aucun thread n'est posé `Idle` en dehors de cette règle | l'exposé technique d'Apple prévient qu'un thread en arrière-plan peut ne pas tourner du tout pendant longtemps (§8) : c'est pourquoi les workers de frame prennent les pas de fond entre deux exécutions (§3.13) et pourquoi TM-1 se tranche au calme, avec le repli `Economy` dans le bruit |

**Poser.** Chaque thread créé par l'ordonnanceur pose sa classe **sur lui-même, en
premier**, avant tout autre code (le système ne permet de la poser que sur le thread
courant, ou dans les attributs de création, que la bibliothèque standard ne donne pas) :
`gdt_cpus::set_thread_priority` (interface sûre ; traduction lue dans son source : §10).
Aucun code du moteur n'appelle une interface de priorité POSIX : seule la classe
`FixedRealtime`, réglage à part, jamais par défaut (DEC-108), y conduit, et seulement quand
l'auteur la choisit.

**Relire (EX-13).** Juste après, le thread relit sa classe par
`NSThread::currentThread().qualityOfService()` (`objc2-foundation`, interface sûre).
Essai du 2026-11-17 : pour chacune des cinq classes posées par `gdt-cpus`, la relecture
rend exactement la classe posée ; la priorité relue par l'interface POSIX
(`pthread_getschedparam`) vaut 31 dans tous les cas, elle ne sert donc pas à vérifier ;
`NSThread::setQualityOfService` sur un thread déjà lancé reste sans effet (relu
« défaut »), il ne sert donc pas à poser. Une relecture qui diffère de la demande met le
thread dans l'état `refused` (`task.thread.list`), émet `task.thread.class_refused` et
écrit au journal ; le moteur continue avec ce que le système a pris. Le décalage relatif
dans une classe ne se relit pas (la relecture ne le porte pas) : il est rendu tel que
demandé, marqué « non relu ».

**Relire sous Linux et Windows.** `gdt-cpus` rend la priorité **appliquée**
(`AppliedPriority` : demandée, effective, refusée et pourquoi) ; c'est ce que le moteur
garde. Sous Linux, une gentillesse négative refusée faute de droit laisse le thread à sa
valeur, et le rapport le dit : `task.thread.class_refused` comme sous macOS. Conçu, non
mesuré.

**Affinité des threads critiques (`T-CPU-4`).** Le réglage `task.pin_workers` (choix :
`off`, `level`, `level_soft`, `core`) dit comment les **workers de frame** sont placés.

| Valeur | Ce qu'elle fait | Appel (`gdt-cpus` 0.2606.1, interfaces sûres) | Où |
|--------|-----------------|-----------------------------------------------|----|
| `off` | rien : la classe seule oriente le placement | — | macOS (seul choix : aucun épinglage n'existe, spec 6.9) ; toute machine d'un seul niveau |
| `level` | chaque worker de frame reçoit pour masque **les cœurs des niveaux rapides** (§3.3), jamais un cœur précis : il ne peut pas tomber sur un cœur lent, et le système garde la liberté de le déplacer entre cœurs rapides | `set_thread_affinity` (Linux : `sched_setaffinity` ; masque du thread) | Linux, machine à plusieurs niveaux de capacité connue |
| `level_soft` | la même préférence, en affinité **souple** : le système préfère ces cœurs mais peut déplacer le thread sous contention ; seul outil qui traverse les groupes de 64 processeurs | `set_thread_soft_affinity` (ensembles de processeurs) | Windows, machine à plusieurs niveaux |
| `core` | un cœur par worker, en suivant les groupes de cache ; c'est ce qui donnerait un sens à `task.range_affinity = seeded` et au vol par groupe de cache (§3.6) | `pin_thread_to_core` | Linux et Windows, sur mesure seulement |

Défaut : `derived(pin_rule, reads = [os, cpu.levels])` — `off` sous macOS, **sous Android** (seconde passe : le système déplace lui-même les threads, §3.23) et sur une machine
d'un seul niveau ; `level` sous Linux quand plusieurs niveaux ont une capacité connue ;
`level_soft` sous Windows quand il y a plusieurs niveaux ; `core` jamais par défaut. Le
masque se recalcule quand la topologie change (§3.15), et le worker le repose sur lui-même
à son prochain repos. Statut : **conçu, non mesuré** (Linux et Windows ne sont pas
exécutables ici) ; la CI compile ces chemins. `[à mesurer : bench/ordonnanceur, partie
« affinité », sur une machine Linux ou Windows à deux niveaux, quand le projet en aura une]`.
Sous macOS, `T-CPU-4` reste un écart (§13).

**Changer la classe d'un rôle en marche.** Un réglage de classe prend effet sans
redémarrer : chaque thread du rôle repose sa classe sur lui-même à son prochain passage
au repos, et la relit (`TSK-F18` dépassé).

### 3.5 Trois formes de tâches

| Forme | Ce qu'elle est | Allocation | Où elle sert |
|-------|----------------|------------|--------------|
| **nœud de graphe** | un lot d'un nœud d'un graphe compilé : `TaskRef` de 64 bits (emplacement du graphe, nœud, lot) | aucune | les systèmes d'une étape de frame (§3.7) |
| **tâche à charge fixe** | une `TaskKind` statique (nom, fonction) et une charge de 4 × `u64` (handles, indices, petits nombres), dans un emplacement d'une réserve fixe allouée au démarrage | aucune en régime établi ; réserve pleine → `task.pool_full` | enfants d'un nœud, éléments d'une voie, tâches de service, minuteurs |
| **tâche en boîte** | une fermeture `Box<dyn FnOnce(&TaskContext) + Send>` | une par tâche | démarrage des modules, travaux de fond des commandes, outils ; **jamais dans une frame** : C-2 le refuse |

Une tâche à charge fixe ne porte **aucune référence** : ce qu'elle doit lire, elle
l'atteint par un handle ou un indice (un `FrameBuffer`, un `WorkerLocal`, une donnée de
l'ECS). C'est ce qui la rend `'static` et donc exécutable par n'importe quel worker sans
`unsafe`.

**Format d'une `TaskRef`** (constante de structure, §9) : 2 bits de forme, 14 bits
d'emplacement (graphe, ou bloc de la réserve), 16 bits de nœud ou d'emplacement, 32 bits
de plage de blocs (16 de début, 16 de fin : §3.7). Une `TaskRef` tient dans un `AtomicU64` : c'est ce qui permet des files sans
verrou écrites en Rust sûr (§3.6).

### 3.6 Bandes de priorité, files, ordre de prise, vol

**Quatre bandes**, les mêmes pour toutes les files du moteur :

| Bande | Contenu | Servie par |
|-------|---------|------------|
| `Urgent` | ce qui est sur le chemin de la latence d'entrée à l'image (étapes que `frame.md` marque urgentes) | famille de frame, threads attachés qui y participent |
| `Frame` | les autres nœuds des graphes de frame | famille de frame, threads attachés qui y participent |
| `Service` | tâches de service sans monde (vidage du journal, relecture de la pression et de la topologie, minuteurs) ; le lot de service d'une piste, vidage des caches compris (nœud S5), n'y est **pas** : il part en bande `Frame` (§3.12) | famille de service |
| `Deferred` | travaux de fond (commandes, outils, chargement) | famille de service ; famille de frame entre deux étapes, pour les travaux écrits en pas (§3.13) |

**Qui aide qui** (des règles, réglables) :

- La famille de service **vole** dans les bandes de frame (`task.service_helps_frame`,
  défaut `auto`) quand ses cœurs sont rapides au sens de §3.3 (machine d'un seul niveau, ou
  niveaux de capacité connue proche du plus rapide) : un lot pris par elle ne ralentit pas
  la fin de l'étape, et aucun cœur ne reste sans emploi. Sur une machine à cœurs lents, non
  par défaut : un lot pris par un cœur lent peut allonger la fin de l'étape, d'autant plus
  que l'écart de vitesse entre niveaux est grand (mesuré, partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : rapport de vitesse des deux niveaux de 4,03, 503,2 M contre 124,9 M
  itérations par seconde ; `bench/ordonnanceur`, « aide », décide). La décision mesurée sur la machine de mesure ne vaut que pour les
  machines dont les niveaux n'ont **pas** de capacité connue (comme elle) ; là où la
  capacité est donnée, la règle de §3.3 décide (DEC-105, point 4).
- La famille de frame prend les **pas de travail de fond** quand aucune étape ne tourne
  (`task.frame_helps_background`, défaut `between_runs`, §3.13) : un écran de chargement a
  toute la machine.

**Les files.**

| File | Forme | Capacité | Pleine |
|------|-------|----------|--------|
| file locale d'un participant, **une par bande** (quatre, que le participant serve la bande ou non : un worker de service qui aide la frame, un worker de frame qui prend un pas de fond, un thread attaché `Participant` reposent leurs moitiés de plage dans leur propre file de la bande de la tâche) | file de vol à capacité fixe, à nous, en Rust sûr : emplacements `AtomicU64`, sommet et base alignés sur 128 octets ; algorithme de Chase et Lev dans sa forme pour modèles mémoire faibles (Lê, Pop, Cohen, Zappa Nardelli, PPoPP 2013, §8) ; le propriétaire pose et reprend à la base (dernier entré, premier sorti), les voleurs prennent au sommet | `task.local_queue_slots` (256 : 2 Kio par bande, 8 Kio par participant) | la tâche part à la file globale de sa bande |
| file globale, une par bande | `BoundedQueue<u64>` de `core.md` (`crossbeam-queue` `ArrayQueue`) | `task.global_queue_slots` | selon qui pose et quelle bande (tableau suivant) : jamais d'attente, jamais de perte |
| emplacement de suite d'un participant | une `TaskRef`, non volable : la première tâche rendue prête par la fin d'un nœud (idée reprise de l'emplacement « tâche suivante » de Tokio, §8) | 1 | — |
| boîte de réception d'un thread attaché, une par bande servie | `BoundedQueue<u64>` | `task.attached_inbox_slots` (256) | pour un nœud de graphe : **ne peut pas déborder**, la place est réservée à l'installation (tableau suivant) ; pour une tâche à charge fixe : refus rendu à l'appelant |

**Quand la file globale est pleine : un comportement par poseur et par bande.**

| Qui pose | Quoi | Ce qui se passe | Test |
|----------|------|-----------------|------|
| un participant qui sert les bandes de frame (worker de frame, worker de service qui aide, thread `Participant`) | une tâche de bande `Urgent` ou `Frame` (lot, moitié de plage, enfant d'un nœud) | il l'exécute **tout de suite** : c'est le travail de frame qu'il ferait de toute façon ; compté `overflow_inline` | `frame_overflow_runs_inline` |
| un worker de frame | une tâche `Service` ou `Deferred`, bloquante ou non | **jamais exécutée sur place** : refus `task.queue_full` rendu à l'appelant (`spawn_*` rend l'erreur), compté ; l'appelant la garde et la repose à son cycle suivant | `background_never_runs_on_frame_worker` |
| un worker de service | une tâche `Service` ou `Deferred` | refus `task.queue_full` rendu à l'appelant, compté (même règle : une tâche bloquante exécutée sur place dépasserait `task.service.max_blocking`) | même test |
| un thread qui ne participe pas (conducteur, thread dédié, thread attaché d'un autre rôle) | toute tâche, départ d'une exécution compris | **jamais exécutée sur place** : refus `task.queue_full`, compté ; `run_graph_owned` rend alors l'entrée avec l'erreur (`RunRefused`), et le conducteur relance au cycle suivant (le lot est en retard, compté comme tout retard par `frame.md`) | `overflow_never_runs_on_conductor` |

**Un nœud lié à un thread ne perd jamais un lot.** Un nœud dont l'affinité est un thread
attaché n'est ni découpé ni volé : c'est **une** tâche par exécution, posée dans la boîte
de ce thread. À l'installation d'un graphe, `install_graph` réserve une place par nœud lié
dans la boîte du thread visé, pour tous les graphes installés qui peuvent tourner en même
temps ; s'il n'y a pas la place, l'installation est refusée (`task.inbox_too_small`), hors
de toute frame, et rien ne tourne avec une boîte trop petite. Une tâche à charge fixe posée
vers un thread attaché (`spawn_fixed` avec affinité) n'a pas de place réservée : boîte
pleine, refus `task.inbox_full` rendu à l'appelant, qui garde la tâche. Test :
`bound_batch_never_lost` (graphe à nœuds liés, boîte à la taille juste, 10⁵ exécutions).

Une file qui grandit est refusée : celle de `crossbeam-deque` 0.8.8 double son tampon
quand il est plein et le réduit de moitié quand il tombe au quart, et sa file globale
alloue un bloc tous les 63 éléments (lu dans son source) ; un graphe dont la taille varie
d'une frame à l'autre y alloue en régime établi : confirmé par `prep-ordonnanceur` partie C
(§3.25 point 6 : 6,0 et 19,8 allocations par frame à n = 200 et 1 000).

**L'ordre de prise d'un participant : la priorité avant la localité.** Pour chaque bande
qu'il sert, de la plus haute à la plus basse : son emplacement de suite si la tâche qu'il
porte est de cette bande, sa file locale, sa boîte de réception (thread attaché), la file
globale, puis le vol. Il s'arrête à la première tâche trouvée. Une bande vide se reconnaît
**sans parcourir les files** : chaque bande a un masque « file peut-être non vide », un
mot de 64 bits par tranche de 64 participants ; le propriétaire pose son bit quand il
pose dans une file vide et l'enlève quand il la trouve vide ; seul le propriétaire
l'enlève, donc un bit ne peut jamais manquer pour une file qui a du travail. Une
recherche dans une bande sans travail coûte une lecture par mot du masque, plus une
lecture de la longueur de la file globale : **une seule lecture de masque jusqu'à 64
participants**, puis une de plus par tranche de 64 (deux à 128, quatre à 256) ; elle ne
dépend pas du nombre de files à parcourir (EX-15, `TSK-F8`).

**Le vol.** Le voleur tire un point de départ au hasard (générateur par participant) et
essaie les bits posés à partir de là ; une prise ratée par conflit se retente
`task.steal_retries` fois (défaut 1), puis il passe. Au plus la moitié des participants d'une famille cherchent en même temps
(`task.max_searching_ratio`) : les autres s'endorment au lieu de se disputer les mêmes
files (règle de Tokio, §8). Vol par groupe de cache : seulement avec
`task.pin_workers = core` (§3.4), où le participant épinglé connaît son groupe et y vole
d'abord ; conçu pour Linux et Windows, non mesuré, sans objet sous macOS.

### 3.7 Le graphe d'une étape

**Ce qu'on lui donne.** Un `GraphSpec` : des nœuds dans un ordre de déclaration, chacun avec
un nom statique, le module qui le possède, sa bande, son affinité éventuelle (un thread
attaché), son **ensemble d'accès** (`AccessKey` lus et écrits : les clés du monde, attribuées
par `ecs.md` §3.4) et des contraintes d'ordre, et sa **sorte** :

| Sorte de nœud | Ce qu'il reçoit | Combien de tâches | Exemples |
|---------------|-----------------|-------------------|----------|
| **parallèle** (`FrameTask`) | `TaskContext` et une plage de blocs ; il atteint le stockage par la part qu'il tient depuis la liaison du graphe (§3.7, §3.8) | autant que de lots (ci-dessous) | les systèmes de `ecs.md`, l'application des changements différés « un nœud par magasin », la publication |
| **exclusif** (`ExclusiveTask`) | `&mut` sur l'**entrée** de l'exécution (le monde de la piste et ce qui va avec : §3.8), par un emprunt contrôlé qui n'attend jamais | une | la frontière de commandes et l'horloge, le plan d'application des changements différés, la table des entités et le journal, le bilan du pas, la création en lot, les systèmes déclarés `exclusive` par `ecs.md` |
| **jalon** | rien ; il finit quand quelqu'un appelle `signal_milestone` | aucune | une fin de chargement attendue par une étape |

Qui construit le `GraphSpec` (accord de ce passage avec `ecs.md` §3.9 et `frame.md` §3.7) :
`frame.md` fixe les phases d'un pas et leurs barrières ; `ecs.md` fournit les nœuds de
systèmes, leurs accès et `conflicts` ; ce design compile (hors de la frame), lie (dans le lot de
service, hors d'un pas), installe (S6 pour le graphe de pas, le conducteur pour le graphe de
service, au retour du lot) et exécute : les trois temps ci-dessous, et non « installé à la
frontière », formule d'une passe précédente (corrigée le 2026-11-19).

**Compilation** (hors de la frame ; elle alloue) :

1. arêtes : deux nœuds parallèles sont ordonnés s'ils sont en conflit (`conflicts` de
   `ecs.md`) ; le premier déclaré passe avant ; plus les contraintes d'ordre ; **un nœud
   exclusif est une barrière** : il passe après tous les nœuds déclarés avant lui et avant
   tous ceux déclarés après lui ; deux nœuds exclusifs ne sont jamais concurrents
   (`task.graph_exclusive_unordered` sinon) ; un cycle est refusé (`task.graph_cycle`) ; un
   nœud de bande de frame qui dépend d'un nœud de bande de service ou de fond est refusé
   (`task.graph_band_inversion`) ;
2. réduction transitive des arêtes ;
3. tableaux plats : prédécesseurs, suivants, compteurs atomiques par nœud ;
4. **rang** de chaque nœud : sa place dans l'ordre topologique où les égalités se départagent
   par l'ordre de déclaration. Le rang est stable tant que le `GraphSpec` ne change pas ; il
   change, avec le numéro de version du graphe, quand le graphe est recompilé. `ecs.md` s'en
   sert comme version d'un système et comme clé d'ordre de ses changements différés
   (`NodeRank`, donné par `TaskContext`).

Le même `GraphSpec` donne toujours le même graphe.

**Exécution** (zéro allocation) :

1. **départ** : le soumetteur remet le compteur de nœuds restants, écrit la **base de
   versions** de l'exécution (ci-dessous), et pose **une seule** tâche de départ dans la
   bande de l'exécution, ce qui réveille au plus un worker. Il n'évalue **aucun plan** et
   n'exécute rien : c'est le worker qui prend le départ qui traite les racines. Pour un pas
   ou un lot de service de `frame.md`, la racine est un nœud exclusif, qui a toujours du
   travail (accord de `frame.md` §3.7 : le conducteur garde sa borne, indépendante du nombre
   de systèmes, et une piste dont les pas ne changent rien s'endort au lieu de lancer des
   lots vides) ;
2. **un nœud devient prêt** quand son dernier prédécesseur finit, et c'est le worker qui a
   fini ce prédécesseur qui le traite aussitôt, dans l'ordre des rangs : si le nœud porte un
   indicateur de présence de module (`ModulePresence`, ci-dessous) qui dit « absent », le
   nœud finit sur place sans plan ni tâche ; sinon il évalue le **plan** d'un nœud
   parallèle ; un plan nul finit le nœud **sur place** (ni file, ni
   réveil), et ses suivants sont traités de même, par une pile de nœuds finis réservée à la
   compilation (sa taille est le nombre de nœuds ; aucune récursion, aucune allocation) ; le
   **premier** nœud prêt qui a du travail — un nœud exclusif, ou la plage d'un nœud
   parallèle — va dans l'**emplacement de suite** de ce worker (§3.6), sans passer par une
   file ; les suivants vont dans sa file locale, ce qui réveille un dormeur si personne ne
   cherche (§3.9). Quand une fin rend prêts plus de `task.inline_plans_max` nœuds d'un coup
   (une phase de centaines de systèmes), les plans au-delà ne sont pas évalués en série :
   ils forment une **plage de nœuds à planifier**, posée et coupée en deux à la demande
   comme une plage de blocs, que les autres participants volent ;
3. un nœud parallèle dont le plan rend `k` blocs devient **une seule tâche de plage**
   `[0, k)` ; celui qui la prend en garde la moitié basse et repose la moitié haute, jusqu'à
   arriver à la taille d'un lot (ci-dessous), qu'il traite ; un voleur prend toujours
   la moitié la plus ancienne, donc la plus grosse. Une plage de `k` blocs n'occupe jamais
   plus de ⌈log₂ k⌉ emplacements d'une file, **quel que soit le nombre de participants** :
   les files restent de taille fixe (A2, ci-dessous) ;
4. un lot fini décrémente le compteur de lots de son nœud ; le dernier finit le nœud : il
   remet ses compteurs à leur valeur de départ, **décompte le nœud** de l'exécution, **puis**
   libère ses suivants (dans cet ordre : l'essai `r1-essai` a montré qu'en libérant d'abord
   les suivants, le nœud final pouvait finir et réarmer le graphe avant ce décompte, et le
   pas suivant finissait un nœud trop tôt) ;
5. un nœud exclusif rend l'une de quatre suites : `Continue` (le graphe continue) ;
   `RepeatStep`, réservé au nœud final (vérifié à la compilation) : **réarmer** le même graphe
   pour le pas suivant — remettre le compteur de nœuds, avancer la base de versions, traiter
   la racine **sur le même worker**, sans allocation, sans file, sans passer par le
   conducteur ; `Finish`, au nœud final : l'entrée et le bilan partent dans le port de fin ;
   **`EndRun`**, permis à **tout** nœud exclusif : l'exécution **finit tout de suite**, sans
   jouer les nœuds qui restent (ci-dessous, « Fin anticipée »).

**Fin anticipée d'une exécution** (demande de `frame.md` §3.7 : une pause appliquée par le
nœud de frontière au pas k). Un nœud exclusif est une barrière : quand il tourne, aucune
tâche de l'exécution n'est en vol, et aucun nœud qui le suit n'a été rendu prêt, donc leurs
compteurs sont intacts. `EndRun` n'a donc rien à défaire : le nœud remet son propre
compteur, l'entrée et le bilan partent aussitôt dans le port, avec
`RunOutcome::Ended { node, steps_completed }`. Coût : celui d'un dépôt dans le port, rien
de plus. `EndRun` ne joue pas le bilan du propriétaire : ce que l'entrée laisse ouvert, le
propriétaire le referme dans son port de fin (§3.8, « Qui referme… » ; pour un pas,
`frame.md` §3.7 décide la pause avant d'ouvrir le pas). Un nœud parallèle ne peut pas finir l'exécution (il n'a pas l'entrée, et d'autres
lots du même nœud peuvent tourner) ; s'il doit l'obtenir, il le dit par une donnée que le
nœud exclusif suivant lit. Un essai compilé hors du dépôt (`chain-essai`, Rust sûr, graphe
du pas de `frame.md`, alors compté à cinq nœuds exclusifs ; il en a au moins six, §3.8) montre que la forme s'écrit sans `unsafe` et
tourne : une pause posée au milieu d'un lot arrête l'exécution à la frontière, aucun nœud
suivant ne tourne, le monde revient et le lot suivant joue tous ses pas — essai, pas une
mesure ; le test « fin anticipée » de §12 en prend la place.

**Enchaîner les nœuds exclusifs sur un même worker, sans s'endormir** (demande de
`frame.md` §3.7 : un pas a **au moins six** nœuds exclusifs, 1, 4, 6, 8a, 8b et 10, plus un par
système déclaré `exclusive` ; à 5 µs la barrière, un pas vide coûterait 30 µs, au-delà du seuil de
25 µs ; compte corrigé le 2026-11-19, il était de cinq). C'est la conséquence des étapes 2 et 5, pas un mode à part :

- quand tous les nœuds parallèles entre deux nœuds exclusifs ont un plan nul, le worker qui
  finit le premier nœud exclusif finit sur place les nœuds vides, trouve le nœud exclusif
  suivant prêt, le met dans **son** emplacement de suite et l'exécute aussitôt. Rien ne passe
  par une file, donc personne n'est réveillé, et rien ne peut le lui voler (l'emplacement de
  suite n'est pas volable) ;
- le nœud final réarme le pas et la racine suivante prend le même chemin : **un lot de n pas
  où rien ne change tourne entier sur un seul worker, pour un seul réveil** (celui du
  départ) ;
- dès qu'un nœud parallèle a du travail, sa plage est prise par ce même worker, qui la coupe
  et pose les moitiés dans sa file : les autres sont réveillés **seulement** à ce moment ;
- coût d'un pas vide : la somme des sections exclusives, des plans, et des fins de nœuds
  (deux écritures et une décrémentation par nœud, §5) ; aucune barrière, aucun réveil.

Le même essai compilé (`chain-essai`) montre que l'enchaînement s'écrit en Rust sûr et
tourne : sur des lots de pas où rien ne change, seul le départ passe par une file, et les
pas se jouent sans faute ; quand des systèmes travaillent, la plage se répartit entre les
participants — essai, pas une mesure. Ce que coûte un pas vide, avec et sans enchaînement,
et le seuil de `frame.md` (≤ 25 µs de CPU par pas où rien ne change, tous threads), se
jugent au banc `bench/ordonnanceur`, partie « pas vide » (§12).

**La base de versions** (`frame.md`, demande (d) ; `ecs.md` §3.6). Une exécution ne reçoit
plus d'indice d'image : elle reçoit la **base de versions de la piste**, un entier 64 bits
que le conducteur garde d'un lot à l'autre. `TaskContext::version()` rend la base plus le
rang du nœud (`NodeRank`) ; à chaque réarmement, l'ordonnanceur avance la base du nombre de
nœuds du graphe ; le bilan (`RunReport::version_base_end`) rend la base atteinte, que le
conducteur garde pour le lot suivant. Les versions restent ainsi croissantes d'un pas à
l'autre, d'un lot à l'autre, et quand le graphe est recompilé avec un autre nombre de nœuds.

**Les lots et la taille des files, à toute échelle (A2).** Le nombre de lots d'un nœud est
`max(1, min(k, participants × task.batches_per_participant))`, chaque lot faisant au moins
`task.min_blocks_per_batch` blocs ; il ne remplit plus de file, puisque la plage se coupe
à la demande. Avec 64 participants, un nœud de 4 096 blocs à 4 lots par participant donne
256 lots de 16 blocs : la file de celui qui le prend contient au plus 8 moitiés en attente
(log₂ 256), pas 256 lots. Avec 256 participants : 1 024 lots, au plus 10 moitiés. Les 256
emplacements d'une file locale suffisent donc à toute échelle ; la file globale ne reçoit
que les dépôts des threads qui ne sont pas des participants et les débordements, et sa
taille suit le nombre maximal de participants (`auto` : 16 par participant, au moins
1 024) ; la réserve de tâches à charge fixe aussi (`auto` : 64 par participant, au moins
4 096). La suite de tests tourne à 64 et 256 participants forcés (§12).

**Plages de blocs et ordre stable (`ecs.md`).** La plage d'un lot est faite de **blocs**
contigus (l'unité de stockage de `ecs.md`) ; le découpage en lots dépend du nombre de
participants, les blocs non : tout ce qui doit être identique d'une exécution à l'autre
(changements différés, réductions) se range par **rang de bloc**, jamais par lot ni par
worker (§3.18). Qu'une même plage revienne au même worker d'une frame à l'autre n'est **pas**
promis : sans épinglage, un worker n'est attaché à aucun cœur, donc ni à un cache ; c'est
proposé comme réglage mesuré (`task.range_affinity`, défaut `off`, §13) ; le rapprochement
par groupe de quatre cœurs est sans objet sous macOS.

**Ordre mélangé, pour les tests (`ecs.md`, attente 7).** Le réglage de développement
`task.test.shuffle_seed` mélange, à graine donnée, l'ordre des nœuds prêts en même temps et
l'ordre de prise des lots : une dépendance non déclarée change alors le résultat. Coupé, il
ne coûte qu'une comparaison par nœud prêt ; absent d'un jeu livré.

**Plusieurs exécutions en même temps.** Chaque graphe a son emplacement et ses compteurs ;
deux graphes différents peuvent tourner ensemble (simulation N+1 et préparation du rendu
N, D3). Un même graphe ne tourne qu'une fois à la fois (`task.graph_busy`). Une exécution
peut être armée pour partir à la fin d'une autre (`run_graph_after`).

**Deux graphes par piste** (`frame.md` §3.4, A3). Chaque piste a son graphe de **pas** et son
graphe de **service** (§3.12) ; ils ne tournent jamais en même temps (le monde de la piste
est dans l'entrée de l'un ou de l'autre), mais les graphes de pistes différentes, oui.

**Changer le graphe à chaud : une seule suite, en trois temps.** Un module éteint n'a plus
aucun nœud (DEC-101). Tout graphe — de pas ou de service, premier ou remplaçant — passe par
les trois mêmes temps, dans cet ordre, et l'ordre est tenu par les types :

1. **Compilé** (`Scheduler::compile_graph(GraphSpec) -> CompiledGraph`) hors de la frame,
   par un travail de fond, **sans le monde** : l'ordre, les conflits, les nœuds, chacun avec
   une **place vide** là où il tiendra sa part du stockage.
2. **Lié** (`CompiledGraph::bind(self, binding: &mut dyn Any) -> Result<BoundGraph,
   BindRefused>`) dans le lot de service, **hors d'un pas**, le monde étant dans l'entrée du
   lot : chaque nœud qui atteint le stockage reçoit sa `StorageShare`, une fois. C'est là, et
   seulement là, que les parts se prennent — **au nœud S6 pour une piste qui tourne, au nœud
   S2 pour une piste qui naît**.
3. **Installé** (`Scheduler::install_graph(slot, BoundGraph)`) : le graphe de pas par S6,
   juste après l'avoir lié ; le graphe de service par le conducteur, au retour du lot.
   `install_graph` ne prend qu'un `BoundGraph` : **un graphe qui n'est pas lié n'est jamais
   installé**, et c'est le compilateur qui le garantit.

**Le mécanisme du temps 2, en Rust sûr, sans que `t3dd_tasks` voie le stockage et sans
générique entre crates.** Avant d'être installé, un graphe compilé est une valeur possédée
par celui qui le tient (une boîte dans l'entrée du lot de service) : `bind` prend `self`, donc
`&mut` sur chacun de ses nœuds, sans cellule ni compteur. Pour chaque nœud, dans l'ordre des
rangs, il appelle `FrameTask::bind(&mut self, binding: &mut dyn Any)` (et
`ExclusiveTask::bind`, de même) ; la méthode a un défaut qui ne fait rien, pour un nœud qui
n'atteint pas le stockage. Ce que contient `binding`, `t3dd_tasks` l'ignore : c'est une
valeur de `ecs.md`, la **`StorageBinding`**, que le nœud qui lie obtient par
`World::storage_binding(&self) -> Result<StorageBinding, EcsError>` (hors d'un pas
seulement, `EcsError::ShareInStep` sinon) ; un nœud de `ecs.md` la retrouve par
`binding.downcast_mut::<StorageBinding>()` et y prend sa part par
`StorageBinding::share(&mut self) -> StorageShare`. `StorageBinding` est `'static` (elle
tient la possession privée du stockage, sans l'exposer), n'est pas `Clone`, et ne vit que le
temps de la liaison : S6 ou S2 la crée, lie, puis la rend. Un nœud qui ne trouve pas la
valeur attendue (une autre valeur, un monde dans un pas) rend `BindError`, et le graphe
entier est refusé : `BindRefused` rend le `CompiledGraph`, pour un nouvel essai au service
suivant, et le journal nomme le nœud (`task.bind_failed`). Coût : un appel par nœud et une
part par nœud qui atteint le stockage, seulement quand un graphe change ; jamais dans un
pas.

**Ce que coûte la place vide à l'exécution.** Rien de mesurable. Un nœud d'`ecs.md` tient sa
part dans un champ à lui (`Option<StorageShare>`) ; un graphe non lié n'est jamais installé,
donc l'exécution ne voit jamais un nœud dont la place est vide : la lecture du champ est une
comparaison toujours vraie, sur une donnée déjà dans la ligne du nœud, prédite sans faute.
Si elle était fausse, ce serait un défaut nommé (`task.node_unbound`), jamais une attente ni
un accès.

**Qui installe quoi, et quand.**

- **Le graphe de pas** d'une piste qui tourne est lié puis installé par le nœud exclusif S6
  du **lot de service** de la piste (`frame.md` §3.8) : à ce moment, aucune exécution du
  graphe de pas de cette piste n'est en vol, puisque le monde de la piste est dans l'entrée
  du lot de service. **S6 est le seul endroit où un graphe de pas est remplacé.**
- **Le graphe de service d'une piste est installé par le conducteur, entre deux lots de cette
  piste : avant son premier lot, puis au retour de son lot de service, quand aucun de ses
  lots n'est en vol.** S6 ne le remplace jamais : il appartient lui-même au graphe de service,
  qui est en vol. S6 **lie** le graphe de service suivant, et le rend dans la sortie du lot ;
  le conducteur l'installe **au cycle où ce lot rentre, avant de lancer le lot suivant de la
  piste** : `install_graph` sur l'emplacement du graphe de service, une prise exclusive de la
  cellule et un échange de pointeur, sans allocation ni compilation ; la prise réussit,
  puisque le monde de la piste est revenu chez lui et qu'aucune exécution de cet emplacement
  n'est en vol. Le graphe de service change de forme quand un magasin apparaît ou disparaît (le
  nœud S5 a **un nœud parallèle par magasin, puis un nœud exclusif** qui vide les modules servis
  l'un après l'autre, `frame.md` §3.8 ; un module servi qui apparaît ou disparaît ne change donc
  pas la forme du graphe ; forme alignée le 2026-11-19, ce qui ferme le point ouvert du §13) : le lot de service le relève et le rend dans son bilan ; un travail de fond le
  recompile (temps 1). Un graphe qui n'est pas encore compilé à un lot de service attend le
  suivant ; l'ancien graphe, complet, sert d'ici là — vrai pour un **ajout** (un magasin neuf
  attend le service suivant pour son vidage, ce qui ne coûte rien) ; pour un **retrait**,
  voir « Changer le jeu de modules d'une piste », ci-dessous.
- **Naissance d'une piste** : **une commande qui crée une piste n'arrive au nœud S2 qu'avec
  les deux premiers graphes de la piste déjà compilés**, par le travail de fond qui prépare la
  piste (avec leurs deux emplacements, réservés par `reserve_graph_slot` hors de la frame).
  S2 crée le monde et **lie les deux graphes** ; le conducteur **les installe tous les deux**
  au retour du lot, avant le premier lot de la piste. Ce sont des premières installations,
  dans des emplacements neufs, pas des remplacements : S6 reste le seul endroit où un graphe
  de pas est remplacé. **Une piste n'existe jamais sans ses graphes** : si l'un des deux
  manque ou ne se lie pas, S2 refuse la commande (sa réponse le dit) et aucune piste n'est
  ajoutée.

**Changer le jeu de modules d'une piste : en deux temps.**

- **D'abord**, les graphes qui correspondent au nouveau jeu de modules (pas et service) sont
  compilés, hors de la frame, par un travail de fond. Les nœuds d'un module sont connus dès la
  fin de son `prepare` (ses systèmes sont dans sa valeur préparée, `core.md` §3.7 : `install`
  ne fait que les inscrire), ce qui permet de compiler avant que le module soit installé.
  Tant que ces graphes ne sont pas prêts, le changement attend (`module.enable` ou
  `module.disable` restent `pending`), et rien n'a bougé dans le monde.
- **Puis, à un même point de service** : S3 arrête ou installe le module ; S6 lie et installe
  le graphe de pas, et lie le graphe de service ; le conducteur installe le graphe de service
  au retour du lot. **Le pas suivant ne joue donc jamais un nœud d'un module arrêté**, et
  n'oublie jamais un nœud d'un module installé.
- **Tout nœud d'un module absent a un plan nul et ne prend aucun accès — nœuds de pas
  compris.** C'est ce qui tient la règle précédente même quand le nouveau graphe ne s'installe
  pas : si, au point de service où S3 vient d'arrêter un module, la liaison ou l'installation
  du graphe de pas est refusée à S6 (`BindRefused`, `task.inbox_too_small`), l'ancien graphe
  sert jusqu'au service suivant, mais ses nœuds du module arrêté ne font rien. De même, dans
  le lot de service en vol, le nœud exclusif de S5 saute un module que le S3 du même lot vient
  d'arrêter (son `ModulePresence` est à « absent »).
  **L'indicateur de présence, une seule forme** :
  - **ce que c'est** : `ModulePresence`, un type de `t3dd_tasks` qui ne sait rien des
    modules — une valeur atomique booléenne partagée (une possession partagée
    d'infrastructure, comme le port de fin : son compte ne bouge qu'à la création et à la
    compilation d'un graphe). Fonctions : `ModulePresence::new_absent() -> ModulePresence`,
    `set_present(&self)`, `set_absent(&self)`, `is_present(&self) -> bool` ; `Clone` copie la
    poignée, pas la valeur ;
  - **qui le crée** : l'hôte des modules (`core.md`, `t3dd_module`), **une fois par module**,
    à son étape `declare`, à « absent » ; il le garde toute la vie du moteur ;
  - **qui le pose** : le nœud S3, et lui seul — à « présent » quand `install` du module a
    réussi, à « absent » au début de `stop`, avant que `stop` ne rende quoi que ce soit ;
    aucun pas de la piste ne tourne à ce moment (son monde est dans le lot de service), et le
    lot de service en vol voit la nouvelle valeur aux nœuds qui suivent S3 ;
  - **qui le tient** : chaque nœud d'un module, dès sa compilation : `NodeSpec::presence`
    reçoit une copie de la poignée du module qui fournit le nœud (aucune pour un nœud du
    socle) ;
  - **ce que lit l'ordonnanceur, pas le nœud** : au moment où un nœud devient prêt (étape 2
    de §3.7), le worker lit `is_present()` **avant** d'appeler le plan ; « absent » finit le
    nœud sur place, comme un plan nul : le plan n'est pas appelé, aucune tâche n'est posée,
    aucun emprunt n'est pris ; un nœud exclusif d'un module absent est sauté de même. Le nœud
    n'a rien à écrire pour cela ;
  - **son coût** : une lecture atomique relâchée par nœud de module et par exécution, sur une
    ligne qui n'est écrite qu'à S3 ; rien pour un nœud du socle.
  **Un magasin, lui, ne disparaît pas d'un monde en marche** : d'après `ecs.md` (`0da3e15`, §3.2,
  §3.4), les types d'un module sont déclarés à `declare`, qu'il soit allumé ou non, et restent
  au registre gelé ; arrêter un module vide ses magasins `runtime` sans les retirer. La règle
  ne vaut donc, en P1, que pour les modules ; elle vaudra pour un magasin le jour où le
  registre se regèle en marche (P7, rechargement du code).
- Tests. **Ici, lot `ordonnanceur-L3`, avec des faux** (un graphe dont des nœuds portent un
  `ModulePresence`, sans module ni conducteur réels) : `absent_node_plans_nothing` (indicateur
  à « absent » : le plan n'est jamais appelé, aucune tâche, aucun emprunt, un nœud exclusif
  sauté, les suivants libérés ; remis à « présent », le nœud tourne de nouveau) et
  `refused_bind_keeps_absent_nodes_idle` (une liaison refusée après la pose à « absent » :
  l'ancien graphe tourne 10³ pas sans exécuter aucun nœud marqué absent). **Dans
  `t3dd_module`, au lot `core-L6`**, qui les prend (`docs/plan/P1-lots.md`, point 5), et qui a l'hôte des
  modules et dépend de `frame-L3` (S3, S6, le conducteur) — `t3dd_module` dépend de
  `t3dd_frame`, pas l'inverse : ces tests ne peuvent pas vivre dans `t3dd_frame` —
  : `module_change_waits_for_graphs` (un module allumé pendant
  que ses graphes compilent : rien ne bouge avant qu'ils soient prêts ; au point de service
  suivant, S3, S6 et le conducteur agissent ensemble ; aucun pas ne joue un nœud du module
  arrêté, aucun pas n'en oublie un du module installé ; une liaison refusée à S6 après
  l'arrêt : le pas suivant ne joue aucun nœud du module) et
  `stopped_module_node_plans_nothing` (le nœud exclusif de S5 saute le module arrêté par le S3
  du même lot, et ne prend pour lui aucun emprunt).

**Le mécanisme sans verrou de l'emplacement, et le retrait de l'ancien graphe.**

| Pièce | Forme | Qui y touche, quand |
|-------|-------|---------------------|
| emplacement de graphe | un numéro de version (`AtomicU64`, sur sa propre ligne) et `AtomicRefCell<Option<Arc<GraphBody>>>`. **L'`Arc` naît à la compilation**, dans le travail de fond qui compile (temps 1, qui alloue de toute façon) : `CompiledGraph` porte un `Arc<GraphBody>` dont il est le seul possesseur ; `CompiledGraph::bind` atteint les nœuds par `Arc::get_mut`, qui réussit toujours puisque personne d'autre ne le tient (sinon `task.bind_failed`, un défaut nommé) ; `BoundGraph` porte le même `Arc`. `install_graph` ne fait donc que **déplacer** cet `Arc` dans la cellule : un échange de pointeur, **sans allocation**, chez S6 comme chez le conducteur (corrigé le 2026-11-19 : la passe précédente mettait le graphe « sous `Arc` » à l'installation, ce qui aurait alloué chez le conducteur) | écrit seulement par `install_graph` : prise **exclusive** de la cellule, qui réussit toujours puisque aucune exécution de cet emplacement n'est en vol (si elle échoue, c'est un défaut nommé, `task.graph_busy`, jamais une attente) ; le nouveau graphe remplace l'ancien, la version avance |
| cache d'un participant | une petite table à lui, `task.graph_cache_entries` entrées (emplacement, version, `Arc<GraphBody>`) | à chaque tâche, il compare la version de l'emplacement à celle de son entrée : **une lecture**, aucune écriture, sur une ligne qui n'est écrite qu'à l'installation. Si elle diffère (ou s'il n'a pas d'entrée), il prend la cellule en **partagé**, clone l'`Arc`, rend la cellule : trois opérations atomiques, **une fois par participant et par installation** |
| ancien graphe | gardé par l'ordonnanceur dans une liste de retraits, avec le numéro d'installation | rendu (libéré) par une **tâche de service**, quand chaque participant a annoncé, à son passage au repos, qu'il a vidé de son cache les entrées dont la version est dépassée ; celui qui prend une place y écrit d'abord la dernière installation, avant de lire un graphe, et ne tient donc jamais un graphe que la tâche croit libre (amendement 31 point 36). Ainsi la dernière référence n'est jamais celle d'un participant : aucune libération sur un worker, aucune dans une frame. Il est toujours libéré : la tâche qui remet un graphe relit les annonces après une barrière et refait un tour si plus personne n'est en retard, le repos qui annonce lit la liste après une barrière, l'installation qui range un graphe lève le drapeau sans relire la liste (amendement 31 point 40), et la tâche efface son drapeau par un échange, une seule fois, à son début ; elle est postée comme un jeton, jamais refusé, qu'une étagère pleine garde dans sa liste des reprises (amendement 31 points 30, points 32 et 33) |

Ce que cela coûte, et le compte de références : en régime établi, **une lecture par tâche**
et aucune opération sur un compte ; à une installation, chaque participant qui exécute
ensuite une tâche de ce graphe clone l'`Arc` une fois (une opération atomique sur le compte,
hors régime établi), puis le rend quand il purge son cache au repos. Le compte bouge donc à
l'installation et au retrait d'un graphe, **jamais en régime établi** — et non « jamais dans
une frame », comme l'écrivait la passe précédente. Une bibliothèque d'échange de pointeur
(`arc-swap`) aurait évité le cache, mais au prix d'une dépendance de plus, à `unsafe`, et
sans régler la libération hors des workers : écartée (§11). Tests :
`graph_reinstall_under_load` (10⁴ installations pendant que d'autres pistes tournent, chaque
tâche voit un graphe complet, l'ancien est libéré par une tâche de service),
`graph_count_steady` (compte inchangé sur 1 000 frames sans installation),
`service_graph_replaced_between_lots` (côté ordonnanceur, lot `ordonnanceur-L3` : le graphe de service
d'une piste remplacé 10³ fois par le conducteur entre deux lots, un module servi de plus puis
de moins à chaque fois, pendant que d'autres pistes tournent : jamais `task.graph_busy`, le
lot suivant part avec le nouveau graphe, un graphe pas encore compilé attend le lot suivant,
l'ancien est libéré par une tâche de service ; **et une piste qui naît** : ses deux graphes,
compilés d'avance, liés par S2, installés par le conducteur avant son premier lot ; une
création sans ses deux graphes compilés est refusée, et aucune piste n'existe sans graphe ;
`frame.md` a son propre test, `service_graph_installed_between_lots`, dans son lot `frame-L3`),
`unbound_graph_cannot_be_installed` (test de compilation qui doit échouer : `install_graph`
avec un `CompiledGraph`), `bind_refused_returns_graph` (une liaison faite dans un pas, ou avec
une autre valeur, rend `BindRefused` avec le graphe, nomme le nœud, et rien n'est installé).

**La table des graphes grandit hors exécution, sans plafond fixé au démarrage.** Elle part de
`task.graphs.initial` emplacements ; quand il en faut plus, un **segment** de taille double
du précédent est alloué par la tâche de compilation (hors de la frame) et ajouté au bout.
La table est un tableau fixe de 32 `OnceLock<Box<[GraphSlot]>>` (un par segment possible) :
un segment s'écrit une seule fois, et le lire ne coûte qu'une lecture. Les segments ne
bougent jamais : une référence prise sur un emplacement reste valable, aucun participant
n'attend, rien n'est recopié (même forme que la table des pistes de `frame.md`,
qui double). Les emplacements des graphes d'une piste retirée sont repris, avec une
génération qui invalide les anciens `RunTicket`. La seule borne, `task.graphs.limit`, est une
garde contre une boucle qui créerait des mondes sans fin ; elle se change à chaud ; au-delà,
`task.too_many_graphs`. La limite de structure est celle du format d'une `TaskRef` : 14 bits
d'emplacement, soit 16 384 graphes vivants à la fois : 8 192 pistes qui ne prédisent pas (deux
graphes chacune), 5 461 pistes qui prédisent (trois graphes chacune, §3.22), un mélange entre les
deux sinon (corrigé le 2026-11-19).

### 3.8 Le monde pendant une étape : une seule forme pour les trois designs

**Le trou que la seconde passe ferme.** Un lot de simulation (`frame.md` §3.6) joue n pas ;
chaque pas a des sections qui exigent l'accès exclusif au monde (frontière de commandes,
horloge, plan d'application, table des entités, bilan), écrites « un thread, `&mut World` »
par `ecs.md` ; les systèmes, eux, tournent en parallèle sur les workers. La première passe
ne donnait aux tâches qu'un accès partagé à l'entrée, sans dire comment une section
exclusive obtient `&mut`.

**La forme commune** (direction R1 de l'agent qui conduit le chantier, essayée et retenue) :

| Question | Réponse |
|----------|---------|
| Qui possède le monde entre deux lots ? | le **conducteur** (`frame.md`) : la valeur `World` de `ecs.md`, qui tient la possession partagée de son stockage |
| Comment part-il ? | **déplacé** dans l'emplacement de l'exécution : `run_graph_owned(slot, band, version_base, input, port)`, où `input` est une `Box` (pour un pas : le monde, la file de commandes datées, l'emplacement de frame ; pour un lot de service : les mondes des pistes rentrées, les modules prêtés, le registre) et `port` l'identifiant d'un port inscrit une fois (ci-dessous) ; déplacer une boîte copie un pointeur, rien n'est alloué. Le conducteur ne peut plus y toucher : c'est le compilateur qui le dit (essai : E0382) |
| Comment les systèmes parallèles atteignent-ils le stockage ? | **pas par l'entrée** : chaque nœud parallèle tient une **part de stockage** (`StorageShare` de `ecs.md` §3.9 : opaque, sans `Clone`), reçue **une fois, à la liaison du graphe** (temps 2 de §3.7 : `CompiledGraph::bind`, par S6 ou S2, dans le lot de service, donc hors d'un pas) ; avant la liaison, le nœud a une place vide, et un graphe non lié n'est jamais installé ; il emprunte ses blocs par des emprunts contrôlés qui n'attendent jamais. **Aucune opération atomique par tâche sur l'entrée** |
| Comment une section exclusive obtient-elle `&mut World` ? | c'est un **nœud exclusif** : sa tâche emprunte l'entrée en exclusif (une prise et un rendu atomiques) ; l'emprunt est libre par construction, puisque le nœud est une barrière et que les nœuds parallèles ne touchent pas l'entrée |
| Et s'il la trouve prise ? | c'est un défaut de construction du graphe (deux nœuds exclusifs concurrents, ou un lecteur partagé de l'entrée oublié) : la tâche ne fait rien, l'exécution finit en `RunOutcome::Failed { node }` avec le nom du nœud, et **l'entrée revient quand même** au conducteur. Jamais d'attente, jamais de blocage (essai : faute nommée, monde rendu) ; la compilation refuse déjà le cas des deux nœuds exclusifs non ordonnés |
| Comment revient-il ? | à la fin de l'exécution (ou à sa fin anticipée, §3.7), aucune tâche n'est en vol et personne ne tient l'entrée : le dernier nœud la dépose **aussitôt** dans le port de fin (`CompletionPort` de `frame.md`), avec le bilan (`RunReport`) |
| Qui referme ce que l'entrée laisse ouvert, quand l'exécution finit avant son bilan (`Ended`, `Failed`) ? | **pas ce design** : il ne connaît pas le sens de l'entrée. L'exécution finit sans bilan du propriétaire ; l'état que l'entrée porte (pour un pas : le monde « dans un pas », `ecs.md` §3.9) est refermé par **le propriétaire de l'entrée, dans son port de fin** : `CompletionPort::finish` est appelé sur le worker qui finit l'exécution, jamais chez le conducteur, et reçoit l'issue. Pour un pas, `frame.md` §3.7 le tient : une pause est décidée par le nœud 1 **avant** qu'il ouvre le pas, donc `Ended` ne laisse rien d'ouvert ; sur `Failed`, son port appelle `World::abandon_step` avant de déposer le monde, qui revient donc toujours au conducteur hors d'un pas (amendement du 2026-11-19) |
| Qui tient le port ? | **l'ordonnanceur, en possession partagée**, inscrit **une fois** : `Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId`, au démarrage du conducteur, hors de toute frame ; chaque exécution ne porte que le `PortId` (un indice dans une table fixe de `task.ports.max` entrées, réservée au démarrage ; pleine : `task.port_table_full`, à l'inscription, hors de toute frame). Une référence `&'static` demanderait une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite (`07-conventions-rust.md`) : refusée (accord avec `frame.md` §13, point 1). Le compte de l'`Arc` ne bouge qu'à l'inscription et au retrait du port, jamais dans une frame. C'est la même lecture de la règle sur `Arc` que pour le stockage partagé du monde (ci-dessous) |
| Comment le conducteur retrouve-t-il l'accès exclusif au stockage, à la frontière ? | `World` en `&mut` : ses méthodes prennent chaque magasin en exclusif (une opération atomique par magasin, sans attente : rien ne tourne) ; si un nœud tournait encore, la prise échouerait (`EcsError::Busy` de `ecs.md`) : un défaut d'ordonnancement nommé, jamais une course |
| Combien de pas par lot ? | le nœud de bilan réarme le graphe (§3.7) : n pas sans repasser par le conducteur |

**Un pas, dans cette forme** (proposé ici, **confirmé et complété** par `frame.md` §3.7, le
tour d'accord le tranche) : frontière et horloge ▪ → lectures de la frontière → systèmes
→ plan d'application ▪ → un nœud par magasin → entités et journal ▪ → phase `react` et son
point d'application ▪ → publication → bilan ▪, qui réarme, rend, ou — à la frontière, quand
une pause s'applique — finit l'exécution (▪ : nœud exclusif ; au moins six par pas — 1, 4, 6, 8a, 8b, 10 —, enchaînés sur un
même worker quand rien de parallèle ne les sépare, §3.7). `frame.md` fournit le gabarit et
ses nœuds 1, 2, 9 et 10, `ecs.md` les nœuds de systèmes et la fabrique des nœuds
d'application, ce design compile et exécute.

**L'essai `r1-essai`** (2026-11-17, Rust sûr, workers persistants, tâches `'static`) : le
monde est déplacé dans l'emplacement de l'exécution et rendu par un port ; quatre nœuds
exclusifs obtiennent `&mut World` ; les nœuds parallèles passent par une possession partagée du stockage
pris à leur construction ; le nœud de bilan réarme quatre pas par lot.
- Constat (essai, pas une mesure) : la forme s'écrit sans `unsafe` ; elle a tourné
  1 400 pas sans faute, à 1 et à 8 participants ; à la fin de chaque lot, le conducteur
  reprend l'accès exclusif à chaque bloc du premier coup. L'absence d'allocation se prouve
  par C-2 (§12), pas par l'essai.
- Graphe mal construit exprès (deux nœuds exclusifs concurrents) : la faute est rendue avec
  le nom du nœud, le monde revient, rien ne se bloque. Quand les deux nœuds ne se recouvrent
  pas dans le temps, l'exécution ne le voit pas : c'est pourquoi la compilation du graphe
  est la vraie garde, l'emprunt contrôlé n'étant que le filet.

**Coût d'un nœud exclusif** : une prise et un rendu atomiques de l'emprunt de l'entrée ; et
surtout la **barrière** elle-même : les participants qui n'ont plus rien attendent la fin de
la section exclusive (ils s'endorment après leur rotation), puis sont réveillés quand les
nœuds suivants arrivent. Budget proposé, sur la machine de mesure : surcoût d'une
barrière (fin du dernier lot avant elle → premier lot après elle, section exclusive vide)
≤ 5 µs au p50 et ≤ 30 µs au p99 `[à mesurer : bench/ordonnanceur, « barrière »]`. Ce budget
ne vaut que quand du travail parallèle précède la barrière : sinon les nœuds exclusifs
s'enchaînent sur le même worker et la barrière ne coûte que la fin des nœuds vides (§3.7,
essai `chain-essai`). C'est aussi la raison de garder les sections exclusives courtes.

**`TaskContext::input()` en partagé** : **retiré**. Les rares lecteurs de l'entrée hors du
stockage (la file de commandes datées, l'emplacement de frame) sont des nœuds exclusifs,
ou tiennent eux-mêmes, depuis leur construction, ce qu'ils lisent. Accord de `frame.md`
§13 (point 12) : l'emplacement de frame reste dans l'entrée possédée ; les tâches de
publication écrivent dans une `BlockOutput` tenue depuis la construction, que le nœud
exclusif de bilan échange contre les voies de l'emplacement. Ainsi aucune tâche parallèle ne
touche l'entrée, et le retour de l'entrée n'attend personne.

**La forme rejetée, et pourquoi (B2).** La première passe prêtait l'entrée aux participants :
chacun prenait un emprunt partagé à sa première tâche de l'exécution, le rendait avant de
dormir ou à la fin, et le dernier à rendre déposait l'entrée. Un essai compilé hors du
dépôt (`lend-essai`) l'a joué avec deux politiques, sur deux exécutions concurrentes dont
l'une a un long lot pris par un participant qui tenait déjà l'emprunt de l'autre. Constat
(essai, pas une mesure) : en gardant l'emprunt jusqu'au repos, le retour de la première
attend **la fin du long lot de la seconde** ; en le rendant dès que la tâche suivante est
d'une autre exécution, et toujours avant de dormir, il n'attend plus.

La seconde politique tient, mais elle coûte deux opérations atomiques sur une ligne partagée
à chaque changement d'exécution, un protocole de « dernier qui dépose » à prouver, et elle
n'offre toujours pas `&mut`. La forme commune n'a rien de tout cela.

**« Pas de `Rc` ni d'`Arc` dans les données de jeu » (`07-conventions-rust.md`), tel que ce
design l'applique.** La règle vise le graphe d'objets de jeu tenus par des pointeurs
comptés (D1). Ici, il y a **une** possession partagée du stockage par monde (dans `ecs.md`, elle ne sort de `t3dd_ecs` que sous la forme d'une `StorageShare` opaque, sans `Clone`, comptée par `world.status`), créée
avec le monde et tenue par l'infrastructure (la valeur `World` et les nœuds de systèmes
compilés), et une par graphe compilé (tenue par l'emplacement du graphe et, une fois par
installation, par le cache de chaque participant : §3.7) : aucune entité, aucun composant,
aucune donnée de jeu ne tient un `Arc` ; leurs comptes ne bougent qu'à la création d'un
monde, à la compilation, à l'installation et au retrait d'un graphe, **jamais en régime
établi** (test `graph_count_steady` : compte inchangé pendant 1 000 frames sans
installation). C'est la même lecture que `ecs.md`
§3.9 ; la conformité en juge.

**Ce que Rust sûr refuse, et ce que cela décide** (essais de la première passe, toujours
valables) : remettre à des workers persistants un nœud qui emprunte une donnée locale est
refusé (E0597) ; une portée à nous, qui le permettrait, ne s'écrit qu'avec `unsafe`, que
DEC-083 n'admet pas puisque cette forme existe ; `rayon-core`, qui offre une portée, est
écarté pour ses verrous et ses allocations (§10). Le contrat de l'arène de `core.md` §6.1
reste honoré au niveau (a) (§3.16) ; le niveau (b) n'est pas offert. Le premier essai
compilé (`sched-essai`) montre que les files et le sommeil s'écrivent en Rust sûr et
tournent sans faute de 1 à 8 participants — essai, pas une mesure ; C-2 et
`bench/ordonnanceur` en prennent la place.

### 3.9 Sommeil, réveil, rotation : un worker qui n'a rien à faire ne coûte rien

**Primitive.** `std::thread::park` et `Thread::unpark` : sous macOS, un sémaphore de
libdispatch derrière un état atomique ; `unpark` d'un thread qui ne dort pas coûte un
échange atomique, et un seul appel au système s'il dort (lu dans le source de la
bibliothèque standard au commit `58cf8f9c35` de la toolchain 1.99.1). Ni verrou ni
allocation. `crossbeam-utils` `Parker` est écartée : elle prend un verrou et une variable
de condition (lu dans son source, 0.8.23). Mesuré (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : **budget manqué**, de 6,96 à
83,8 µs au p99 côté réveilleur pour 5 µs, sans allocation (§3.25 point 4).

**S'endormir, en deux temps, sans perdre un réveil.**

1. **Rotation bornée en temps** : tant que la durée de rotation de sa
   famille n'est pas écoulée (horloge monotone lue toutes les 64 itérations), le
   participant relit les masques des bandes qu'il sert et la longueur des files globales,
   avec `std::hint::spin_loop` entre deux lectures (sur aarch64, une barrière
   d'instructions `isb sy`, lu dans le source de `core`). C'est la règle classique qui
   borne le gâchis : on ne tourne pas plus longtemps que ce que coûterait de s'endormir et
   d'être réveillé. Or ce coût dépend de la machine (DEC-105) : le défaut est donc `auto`,
   **étalonné au démarrage**. Pendant que les modules se déclarent (hors de toute frame),
   deux workers fraîchement créés se réveillent l'un l'autre
   `task.spin_calibration.round_trips` fois (défaut 200 ; `park`/`unpark`, aller et
   retour) — deux workers de frame, ou, quand la règle n'en donne qu'un (une ou deux unités,
   petit conteneur, machine virtuelle à deux processeurs), le worker de frame et le worker
   de service, qui existe toujours (§3.3) ; si la machine n'a qu'une unité, les deux se
   partagent le cœur et l'étalonnage mesure ce partage, ce qui est le coût réel d'un réveil
   sur cette machine. La rotation vaut `task.spin_before_sleep_ratio.frame` fois la
   médiane d'un réveil (défaut 1), plafonnée à `task.spin_before_sleep_max_fraction` de la
   période d'image visée (défaut 1/256 : 33 µs à 120 images par seconde, ce que donne aussi un
   hôte sans écran à la cadence de simulation par défaut de `frame.md`, DEC-116 ; 65 µs à 60) : ni
   l'une ni l'autre n'est une durée fixe. Si la dispersion est trop forte (p90 au-delà de
   `task.spin_calibration.max_dispersion` fois la médiane, défaut 4 : machine chargée,
   virtualisée), la médiane est remplacée par le centile
   `task.spin_calibration.fallback_percentile` (défaut 10 : le réveil quand rien ne le
   gêne) et `task.status` le signale ; ces trois défauts sont **mesurés** par
   `prep-ordonnanceur` B4 (§3.25 point 5, commit mesuré `51bdf39`) : gardés par le repli,
   l'étalonnage mesurant 1,17 µs (un aller et retour à chaud) là où B1 mesure 7,5 µs pour le
   réveil d'un thread endormi depuis 50 µs. **La règle de décision est celle de §3.25 point 5,
   et elle seule** (DEC-130) : la méthode la plus proche de B1 au-delà du bruit l'emporte, dans
   le bruit l'étalonnage actuel reste ; seule la borne de 20 ms de durée reste absolue. La
   condition écrite ici auparavant (± 30 % de B1 dans 90 % des démarrages, sinon 400
   allers-retours) est **manquée** (0 % des démarrages) et **remplacée** (amendement du
   2026-11-19) ;
   l'étalonnage se refait à chaque relecture de la topologie qui change un fait, et sa
   valeur se lit (`task.topology.get`). Pesé contre un
   nombre par plateforme : un nombre ne suit ni la fréquence des cœurs, ni une machine
   virtuelle, ni le mode d'énergie, et il faudrait une machine de chaque sorte pour le
   fixer ; l'étalonnage coûte quelques millisecondes au démarrage, hors frame. Retenu :
   l'étalonnage, avec un repli. Famille de service : **0** sur une machine à cœurs lents
   (on s'y endort tout de suite), la valeur étalonnée sur un seul niveau. Mesuré (partie B,
   §3.25 points 4 et 5) : la médiane étalonnée ne tombe **pas** près de la médiane du banc
   (1,17 µs contre 7,5 µs) ; la rotation reste bornée par son plafond de 1/256, et
   `ordonnanceur-L6` rejoue la méthode. Apple déconseille l'attente active et le fait de céder le cœur (§8) :
   la rotation est courte, réglable jusqu'à 0, et le moteur n'appelle jamais une cession
   du processeur.
2. **Annoncer** : le participant pose son bit dans le masque des dormeurs de sa famille
   (opération séquentiellement cohérente), **revérifie** les masques et les files, et
   seulement alors appelle `park`. Celui qui pose une tâche fait l'inverse : il pose, puis
   lit le masque des dormeurs (barrière séquentiellement cohérente entre les deux). L'un
   des deux voit forcément l'autre : aucun réveil ne se perd. Un `unpark` arrivé avant le
   `park` laisse un jeton : le `park` rend tout de suite.

**Réveiller juste ce qu'il faut** (Q-5) : après avoir posé du travail, un participant ne
réveille quelqu'un **que si personne de la famille ne cherche déjà** ; il prend alors un
bit du masque des dormeurs (une comparaison-échange) et réveille ce thread. Celui qui
trouve du travail en cherchant, s'il était le dernier à chercher, réveille le suivant :
la montée en charge suit le travail. Politique `chain` (celle-ci) ou `burst` (réveiller
d'un coup autant de dormeurs que de tâches posées, jusqu'à `task.wake_burst_ratio` des workers de la famille) :
mesuré (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : 20,5 contre 16,3 µs, dans le bruit (15,9 µs), donc le repli `chain`.

**Réveil d'avance.** Le conducteur peut appeler `prewake(n)` un peu avant le début d'une frame
(`frame.md` connaît l'échéance) : n workers sortent du sommeil et tournent pendant leur
rotation, prêts quand les racines arrivent. Sans appel, rien ne change. Délai : la
rotation étalonnée (accord de `frame.md` §13, point 9).

**Le gardien du temps.** Les minuteurs de service (§3.12) n'ont pas de thread à eux : le
dernier worker de service qui s'endort, s'il reste un minuteur armé, dort avec une
échéance (`park_timeout`) jusqu'au plus proche ; armer un minuteur plus proche le réveille
pour qu'il recalcule. **Sans minuteur armé, tous les workers dorment sans échéance : zéro
réveil par seconde.**

**Au repos, avec les modules par défaut, ce n'est pas zéro, et le design le dit.** Les
réveils au repos sont exactement ceux des minuteurs que les modules actifs déclarent. Dans
la composition par défaut de P1, il n'en reste qu'un : la lecture de la pression mémoire de
`core.md` (§6.4), dont l'intervalle double au repos jusqu'à
`memory.pressure.idle_poll_max_ms` (10 s) : **0,1 réveil par seconde**. Le journal n'a plus
de minuteur : l'écrivain qui remplit un anneau vide réveille le conducteur, seulement quand
la boucle est au repos (« réveil armé », `core.md` §3.5). C'est ce que `frame.md` retient
pour C-5 (≤ 1 réveil par seconde pour tout le processus, 0,1 attendu du socle). Le test
« repos » se joue dans cette composition : seuil = la somme des cadences déclarées par les
minuteurs armés, lue par `task.timer.list`.

### 3.10 Attendre

| Qui attend | Comment | Coût |
|------------|---------|------|
| un thread attaché de rôle **`Participant`** (la façade au démarrage, un test, un outil) attend une exécution | **coopératif** : il exécute des tâches de son graphe (et des bandes qu'il sert) ; plus rien à faire et l'exécution pas finie : rotation de sa famille, puis `park` ; le dernier nœud fini l'`unpark` | aucune attente si son graphe a du travail ; un réveil par étape au plus |
| le **conducteur** de `frame.md` | il n'attend pas : la fin de l'étape arrive par son port de fin avec l'entrée possédée (§3.8) ; il dort dans son propre réveil | aucun |
| un thread attaché qui ne participe pas (thread principal) | il demande `is_done(ticket)` à chaque tour de sa boucle, ou attend avec `wait`, qui vide sa boîte de réception pendant l'attente | — |
| un thread extérieur (point d'entrée, outil) | `wait` bloquant, compté (`blocking_waits`) | un `park` |
| une **tâche**, quelle qu'elle soit et quel que soit le fil qui la joue (amendement 32) : de la réserve, d'un graphe, un pas d'un travail, le vidage d'une voie, **un rappel de minuteur** (joué par un worker, ou par le gardien du temps sur un fil attaché), **une tâche d'amorçage** (jouée par un worker, ou par un fil attaché à son attache et à l'entrée de `wait_for` et de `pump`) | **refusé** : `task.wait_inside_task`, rendu tout de suite (EX-9) ; on déclare une dépendance, un enfant ou un jalon à la place. **L'attache aussi** : `attach_current_thread` demandé depuis une tâche est refusé de même, avant toute prise et quel que soit le rôle (amendement 32) | — |
| un **worker** hors d'une tâche | **refusé** : `task.wait_on_worker`, rendu tout de suite, pour une attente comme pour une attache. Son seul cas : le récepteur du conseil de performance (`set_perf_hint`), que le worker de service au repos appelle hors d'une tâche (amendement 32) | — |
| **l'arrêt de l'ordonnanceur** (`stop`, ou la chute du dernier `Arc<Scheduler>`) demandé depuis une tâche ou sur un worker (amendement 34) | **il n'attend aucun worker** : il écrit l'arrêt, réveille tout le monde et revient ; `StopReport::workers_left` compte chaque worker encore en place, le fil appelant compris ; un worker part ensuite par son chemin ordinaire, à son tour suivant. Il n'attend que si le fil peut attendre : le fournisseur le permet et ce fil n'est ni dans une tâche ni un worker (la règle de cette table). **Le démarrage** (`start`) suit la même règle : depuis une tâche ou sur un worker, il n'attend ni ses workers, ni l'étalonnage, ni la mesure du rapport des niveaux, qui est demandée et jouée plus tard par les workers au repos (amendement 34 point 17) | deux lectures locales au fil et une lecture atomique par autre attache du fil, à l'arrêt et au démarrage seulement |

Qui attend une tâche de la réserve qui a paniqué reçoit `task.task_panicked` ; si une tâche plus récente de la même place a paniqué avant sa lecture, `task.outcome_lost` (amendement 34 points 7 à 9) : la fin d'une tâche est un garde, quelle que soit sa sortie, et l'attente ne dure jamais au-delà.

Aucune sur-souscription, aucun thread de réserve (`TSK-F5`, CL-2, CL-3) : rien dans le
moteur n'immobilise un worker de frame. Une tâche déclarée **bloquante** (une écriture
de fichier dans un travail de fond, en P1) n'est acceptée que dans les bandes `Service`
et `Deferred` ; au plus `task.service.max_blocking` tâches bloquantes tournent en même
temps, les autres attendent leur tour dans une voie (§3.14) ; chaque attente bloquante est
comptée par thread.

### 3.11 Threads attachés, threads dédiés

**Thread attaché** (`attach_current_thread(role, occupancy)`, l'occupation d'un cœur étant déclarée : §3.19) : un thread que l'ordonnanceur n'a pas
créé mais qui possède une donnée ou une boucle — le thread principal (fenêtre et
événements en P2), le conducteur de frame (`frame.md`), plus tard le thread de soumission au
GPU. Il reçoit sa classe (posée et relue), son inscription au journal et au profileur ;
s'il exécute des tâches (rôles `Main` et `Participant`), un indice de participant, une
arène et une boîte de réception par bande servie. Ce qu'un `Conductor` soumet part dans
la file globale de la bande (il n'a pas de file locale). Un nœud
du graphe peut porter son affinité : ses lots vont dans sa boîte et le réveillent par son
`unpark`, ou par le rappel de réveil que son rôle fournit (le thread principal d'une
application macOS dort dans la boucle d'événements du système : P2 fournira le rappel qui
y poste un événement). Son rôle (`AttachedRole`) dit s'il exécute des tâches :

| Rôle | Exécute des tâches ? | Exemple |
|------|----------------------|---------|
| `Conductor` | **non** : il soumet des exécutions, reçoit leur fin par son port, dort le reste du temps ; il n'a ni arène ni file locale | le conducteur de `frame.md` (`frame.md` §3.5 : « il n'est pas un worker ») |
| `Main` | seulement les tâches liées à lui (sa boîte), à chaque tour de sa boucle (`pump`) ; il ne vole pas, pour rester réactif | le thread principal (P2) |
| `Participant` | oui : il vole du travail des bandes de frame pendant qu'il attend une exécution | la façade au démarrage des modules, un test, un outil |

**Thread dédié** (`spawn_dedicated`) : un thread que l'ordonnanceur crée pour un code qui
doit bloquer dans le système (attente d'une socket : le point d'entrée de `commandes.md`).
Il porte un nom (`t3dd-link-accept`…), une classe (`Economy` par défaut), une taille de
pile (réglage par rôle), son inscription au journal et au profileur. Il ne prend aucune
tâche des files. Il est listé par `task.thread.list`, borné par
`task.max_dedicated_threads`, et s'arrête par son jeton d'arrêt quand le module qui l'a
créé s'arrête. C'est la seule façon de créer un thread dans le moteur
(`07-conventions-rust.md`, « pas de thread hors de l'ordonnanceur »).

### 3.12 Tâches de service et minuteurs

- **Au point de service** d'une piste (`frame.md` §3.8 : le moment entre deux lots de pas où
  son monde est rentré), **le conducteur ne fait que décider** ; il n'exécute rien et
  n'évalue aucun plan. Si quelque chose attend, il lance le **lot de service** de la piste :
  un `run_graph_owned` sur le second graphe de la piste (§3.7, « deux graphes par piste »),
  dont l'**entrée possédée** contient les mondes des pistes rentrées que le lot touche et les
  modules prêtés par la façade (leurs `install`, `stop`, `trim`, `settings_changed`), le
  registre des réglages quand des entrées attendent, et les commandes de portée globale. Ses
  nœuds exclusifs reçoivent tout cela en `&mut` (c'est le `ServiceContext` de `core.md`) ;
  ses nœuds parallèles (vidage des caches, un nœud par magasin) tiennent les cellules du monde
  depuis la liaison de leur graphe, comme ceux d'un pas (§3.7, §3.8). Le lot part en bande
  `Frame`, servie par la famille de frame (`frame.md` §3.6, « Lots ») : il tient le monde de la
  piste en `&mut`, et les pas de cette piste attendent sa fin, au plus son budget ; servi par la
  famille de service en classe `economy`, il allongerait cette attente (amendement du
  2026-11-19, qui corrige « bande `Service` »). Ses graphes et son budget sont ceux de
  `frame.md` §3.8 (six nœuds, S1 à S6 ; `frame.service.budget_fraction`, un quart du pas
  nominal par défaut). Tout graphe y passe par trois temps
  (§3.7) : compilé hors de la frame, **lié** dans le lot de service (S6 pour une piste qui
  tourne, S2 pour une piste qui naît), installé ; son nœud S6 lie et installe le graphe de
  **pas**, et lie le graphe de **service** suivant, que le conducteur installe au retour du
  lot, avant le lot suivant de la piste ; tout revient par le port de fin, faute comprise. Ce design n'en connaît que la
  forme : une entrée possédée, des nœuds, un port.
- **Sans monde**, au même cycle du conducteur (retour d'un lot, qui a lieu de toute façon :
  aucun réveil n'est ajouté) : le conducteur pose en bande `Service` des **tâches à charge
  fixe** — vidage du journal quand un anneau est non vide (le conducteur le lit au retour d'un
  lot, ou l'écrivain l'a réveillé), relecture de la pression quand son intervalle est échu,
  et **relecture de la topologie** au plus une fois par
  `task.topology.reread_interval_ms` (§3.15). Une relecture complète coûte 2,96 µs au p99
  (partie E, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`), plus que la borne d'un cycle du conducteur : elle ne se fait jamais chez lui.
  `frame.md` §3.8 la poste hors du lot de service, puisqu'elle n'a pas besoin d'un monde ;
  rien n'empêche de la poser comme nœud du lot quand un lot part au même cycle.
- **Tâches de service qui possèdent leurs tampons** (`scene.md` §13, attente 1) : une tâche à
  charge fixe ne porte qu'un handle ; une tâche en boîte (`spawn_boxed`, bande `Service` ou
  `Deferred`) est `'static` et **possède** ce qu'elle lit et écrit (un tampon d'octets, un
  lot décodé) ; elle rend son résultat par une file de fin que son propriétaire lui donne
  (`BoundedQueue` de `core.md`, ou un `CompletionPort` à lui) et que le conducteur lit à son
  cycle. Rien n'est emprunté à une autre tâche, rien n'est attendu. Une tâche **déclarée
  bloquante** (`TaskFlags::BLOCKING` : lecture ou écriture d'un fichier en P1) suit la même
  forme ; elle n'est prise que par la famille de service, au plus
  `task.service.max_blocking` à la fois (règle de §3.3) ; au-delà, elle attend son tour dans
  la file, sans occuper de worker.
- **Annuler un travail de fond** (`scene.md` §13, attente 2) : `JobHandle::cancel()` (et la
  commande `job.cancel` de `commandes.md`) pose un drapeau atomique ; le travail le lit par
  `TaskContext::is_cancelled()` (une lecture relâchée) **entre deux pas**, et une tâche
  bloquante entre deux lectures. Annuler n'interrompt jamais un pas en cours ; le travail
  rend ce qu'il possède et finit par `JobStep::Done` ; un travail qui n'a pas commencé est
  retiré de sa file sans tourner. Le délai d'une annulation est donc au plus un pas (§3.13).
- **Combien de workers de service** (`scene.md` §13, attente 3) : `Scheduler::worker_counts()`
  rend les nombres appliqués (frame, service, tâches bloquantes permises), et la commande
  `task.worker.list` les mêmes ; chaque changement (règle rejouée, réglage écrit) émet
  `task.workers.changed` avec les anciens nombres, les nouveaux et la cause. Une valeur
  `auto` d'un autre design peut se calculer sur ces nombres ; mieux, quand c'est possible, le
  travail se découpe en morceaux indépendants du nombre de workers, que la famille prend à
  mesure. C'est ce que fait `scene.md` : ses chargements sont des tranches d'octets, et
  `scene.load.max_concurrent` n'est **pas** `auto` : `machine = none`, défaut 2 (`scene.md` §9 ;
  corrigé le 2026-11-19), puisqu'un seul chargement occupe déjà toute la machine.
- **Minuteurs** : table fixe (`task.max_timers`), chacun avec une `TaskKind`, une charge,
  une période ou une échéance. Exemple : la lecture de la pression
  (`memory.pressure.poll_interval_ms`, `core.md`), seul minuteur armé au repos dans la
  composition par défaut (§3.9). Table pleine : `task.timer_table_full`, à l'armement, hors de
  toute frame. Un minuteur appartient à un module ; l'étape `stop`
  du module le retire. Armé ou non, il ne coûte rien sur les workers de frame.

### 3.13 Travaux de fond : toute la machine quand aucune étape ne tourne

`JobRunner` implémente le `BackgroundRunner` de `commandes.md` : `spawn(JobTask)` dépose une
tâche en boîte dans la bande `Deferred` (la boîte est allouée par l'appel de la commande,
hors de la frame). Le travail reçoit un `TaskContext` qui donne `is_cancelled()`,
`publish_progress(ratio, étape)` et `should_yield()`.

**Le problème (B1).** Avec la première passe, le travail de fond n'avait que les workers de
service : un seul sur un PC de 16 cœurs d'un seul niveau ; quatre cœurs lents sur la machine
de mesure pendant qu'un écran de chargement laisse dormir les huit rapides. Le temps de
chargement est un critère face à Unreal (C-S2, P4).

**La règle.** Un travail de fond est écrit **en pas** : chaque appel fait un morceau et rend
`JobStep::Continue` ou `JobStep::Done`. Les workers de frame prennent ces pas **quand aucune
exécution de graphe de bande `Urgent` ou `Frame` n'est en cours** (`task.frame_helps_background`,
défaut `between_runs`) ; dès qu'une exécution est soumise, ils finissent le pas en cours et
passent aux nœuds. Un pas qui travaille plus que son budget (ci-dessous) sans
rendre la main est compté et nommé (`task.step_overran`, §3.20) : le budget est un contrat
vérifié, pas une préemption.

**La borne écrite.** Le retard qu'un pas de fond peut infliger au début d'une étape est au
plus **le budget d'un pas** (plus le réveil, si le worker dormait). Ce budget est une
**fraction de la période d'image visée** (`task.background_step_budget_fraction`, défaut un
seizième : 0,52 ms à 120 images par seconde, 1,04 ms à 60, 4,2 ms pour un éditeur en arrière-
plan à 15 images par seconde), jamais une durée fixe : la période vient du conducteur, qui la
donne par `Scheduler::set_target_frame_period` (`frame.md` §3.5 : la sortie, l'écran, ou le
pas quand il n'y a pas de sortie), et le budget suit quand elle change. Sans écran, la période
est le pas de la piste principale : 8,3 ms à la cadence par défaut de 120 pas par seconde
(`frame.md`, DEC-116), donc un pas de fond de 0,52 ms.

**Entre deux pas, à 120 pas par seconde** (DEC-116). Un lot de pas part toutes les 8,3 ms au
lieu de 16,7 : les plages où les workers de frame prennent du fond entre deux exécutions sont
deux fois plus nombreuses et deux fois plus courtes, et le budget d'un pas de fond suit la
période. Ce que cela change : deux fois plus de rendus de main (`should_yield`) par seconde pour
le même travail, donc un léger surcoût par pas de fond, que la partie « fond » de
`bench/ordonnanceur` mesure à 120 ; et, à travail égal par pas, deux fois plus de pas par
seconde laissent moins de temps au fond pendant le jeu qu'à 60. Une piste endormie ne lance aucun
lot : le fond prend alors toute la machine, quelle que soit la cadence. Un travail qui ne
sait pas se couper (bloquant, ou en un seul appel) ne tourne jamais sur un worker de frame :
il reste à la famille de service.

**Ce qu'un travail doit respecter pour que les workers de frame le prennent** (réponse à
`scene.md`, pour le décodage d'une scène, et à tout travail de fond) :

| Règle | Pourquoi | Comment le moteur le voit |
|-------|----------|---------------------------|
| écrit **en pas** (`JobTask::step`, qui rend `JobStep::Continue` ou `Done`) et **reprenable** : un curseur dans ses propres données (rang de l'objet, position dans la tranche), pas une pile d'appels à retrouver | un worker de frame doit pouvoir rendre la main au milieu d'une tranche | un travail en un seul appel n'a pas `step` : il est rangé à la famille de service |
| chaque pas s'arrête quand `TaskContext::should_yield()` le dit, et le consulte souvent : au moins à chaque objet ou à chaque millier d'octets décodés. `should_yield` est vrai quand le budget du pas est dépensé ou qu'une bande plus haute a du travail ; il coûte une lecture d'horloge et une lecture de masque `[à mesurer : bench/ordonnanceur, coûts par opération]` | c'est ce qui borne le retard d'un pas de simulation | `task.step_overran` nomme le travail qui dépasse (§3.20) ; `task.step_overruns_before_demotion` dépassements de suite le rangent à la famille de service jusqu'à sa fin, et le journal le dit |
| **aucune attente bloquante** : ni fichier, ni verrou, ni attente d'une autre tâche ; les octets sont lus avant, par une tâche **déclarée bloquante** de la famille de service, qui passe le tampon au décodage | un worker de frame ne s'endort jamais au milieu d'un pas | `TaskFlags::BLOCKING` refusé aux pas pris par la famille de frame (`task.blocking_on_frame_worker`) |
| **possède** ses entrées et ses sorties (`'static`) ; rend le résultat par sa file de fin ; ne touche à aucun monde (la projection passe au lot de service, nœud exclusif) | aucun emprunt ne peut traverser un pas qui change de worker | le compilateur (le travail est `'static + Send`) |
| lit `is_cancelled()` entre deux pas | l'annulation coûte au plus un pas | — |

Un décodage de scène découpé en tranches d'octets (`scene.md`) qui suit ces règles est pris
par **tous** les workers quand aucun pas ne tourne, et par la famille de service seule
pendant le jeu si `task.frame_helps_background = loading_only`.

**L'écran de chargement.** Aucune étape de simulation ne tourne (une piste en pause ne lance
aucun lot, une piste immobile s'endort : `frame.md` §3.10) : tous les workers, de frame et de service, prennent
les pas de chargement ; sur la machine de mesure, douze cœurs chargent au lieu de quatre ;
sur le PC de 16 cœurs, seize au lieu d'un. Pendant le jeu, les mêmes workers prennent des pas
entre deux étapes, quand le rythme d'image leur laisse du temps.

**La mesure qui tranche** (`bench/ordonnanceur`, partie « fond », banc annoncé : il faut le
code du moteur) : une charge de chargement découpée en pas (lecture en mémoire et décodage
simulés, 500 ms de travail sur un cœur) avec `task.frame_helps_background` à `never` et à
`between_runs` ; on relève le temps total, et pendant un rythme de 120 pas et 120 images par
seconde (la cadence par défaut de `frame.md`, DEC-116), puis de 60, le retard du début de
chaque étape (p50, p99, max). Règles (préparation de la validation, DEC-223 ; DEC-130 retire
l'ancien seuil « temps de chargement divisé au moins par 2 », un seuil relatif entre deux options) :
retard du début d'étape ≤ budget du pas + 20 µs au p99 (un budget absolu) ; si le retard dépasse, le
défaut passe à `loading_only` (seulement quand aucune piste ne simule) ; si le chargement n'est pas
plus court au-delà du bruit avec l'aide des workers de frame, à `never`. **À trancher par la mesure
(TM-11, §13)** : défaut `between_runs`. Sur une machine d'un seul niveau, conçu, non mesuré
(DEC-105, point 4).

Une tâche bloquante y reste permise sur la famille de service seule (§3.10), dans la limite
des tâches bloquantes permises (règle de §3.3).

**Un pas qui panique** (accordé par l'amendement 34 point 27) : le worker survit et le travail
est rendu en faute à celui qui l'a lancé. Un travail par étapes du moteur se lit
`SteppedJobState::Failed { code: task.job_panicked }` ; un travail de commande est fermé en
échec par le registre, qui répond à l'appelant (`commandes.md` amendement 44 point 8).

### 3.14 Voies : séquenceur et limiteur, un seul mécanisme

Une **voie** (`LaneSpec { name, max_concurrent, capacity, band }`) est une file ordonnée de
tâches à charge fixe et un nombre maximal de tâches de la voie qui tournent ensemble.
`max_concurrent = 1` : un **séquenceur** (INV-5 : jamais deux à la fois) ; `n` : un
**limiteur**.

- Déposer : l'élément entre dans la file de la voie (`BoundedQueue<u64>`, capacité fixe ;
  pleine → `task.lane_full`) ; si la voie a une place libre (compteur atomique), une
  tâche de vidage est posée dans la bande de la voie.
- Vider : la tâche de vidage exécute les éléments **dans l'ordre de dépôt**, l'un après
  l'autre, puis rend sa place en revérifiant la file (aucun élément n'est oublié).
- **Prérequis** : un élément peut porter un `RunTicket` à attendre. Si l'élément de tête
  n'a pas son prérequis, la voie **s'arrête** (elle ne double jamais un élément) et repart
  quand le prérequis finit. L'ordre est donc toujours l'ordre de dépôt, prérequis compris
  (EX-16 ; `CL-12` dépassé), au prix d'un blocage en tête documenté.
- Aucune allocation par élément (`TSK-F20` et la file du limiteur de la spec dépassés).

### 3.15 Suivre le matériel en marche (DEC-105, point 3)

**Par défaut, en mode `auto`, les deux familles suivent la topologie** : quand ce que le
processus a le droit d'utiliser change, la règle de §3.3 est rejouée et les familles
grandissent ou rétrécissent, sans redémarrer. Ce n'est pas une option conditionnée par une
mesure ; la mesure (`prep-ordonnanceur` E) ne décide que de la façon d'apprendre le
changement et de sa cadence.

**Comment le moteur l'apprend, sans interrogation périodique (D16).**
- macOS prévient d'un changement de mode d'énergie et d'état thermique par deux
  notifications (`NSProcessInfoPowerStateDidChangeNotification`,
  `NSProcessInfoThermalStateDidChangeNotification`). Recherche du 2026-11-17 (DEC-083) :
  `objc2-foundation` 0.3.2 offre les deux noms, mais les deux façons de s'y abonner
  (`addObserverForName_object_queue_usingBlock`, `addObserver_selector_name_object`) sont
  des fonctions `unsafe` (lu dans son source) ; aucune bibliothèque à interface sûre
  trouvée (registre de Cargo, recherche sur le web : seules des liaisons de bas niveau). Le
  moteur ne s'y abonne donc pas en P1, et ne demande pas de crate-frontière pour cela (§10).
- À la place, la **relecture est une tâche de service** (à charge fixe, bande `Service`) que
  le conducteur pose à un cycle qui a lieu de toute façon (le retour d'un lot), au plus une
  fois par `task.topology.reread_interval_ms` (défaut 2 000 ms, mesuré par
  `prep-ordonnanceur` partie E, §3.25 point 8 : une relecture complète coûte 2,96 µs au p99,
  sous les 50 µs de la règle, d'où la cadence de 2 000 ms) ; il ne la fait
  jamais lui-même (§3.12). Aucun réveil de plus ; quand tout dort, rien n'est relu, et la
  relecture se fait au premier lot qui suit le réveil. Sous
  Linux (quota et masque, par `available_parallelism` et `gdt-cpus`) et Windows (masque),
  même chemin ; conçu, non mesuré.
- Commande : `task.topology.reread` (classe `control` : elle peut changer les nombres de workers) ; `task.topology.get` ne fait que lire.

**Ce qui se passe quand les nombres changent** (sans redémarrer, `TSK-F18` dépassé) :

| Changement | Ce qui se passe | Délai avant effet |
|------------|-----------------|-------------------|
| des workers arrivent | une tâche de service crée les threads (création hors de la frame) ; ils posent leur classe, la relisent, et volent | une frontière, plus la création d'un thread |
| des workers partent | chacun est marqué « sur le départ » : il finit **la tâche en cours** (jamais interrompue), ne prend plus rien, rend ses emprunts, laisse voler ce qui reste dans ses files (au plus ⌈log₂ k⌉ moitiés de plage par nœud en cours) et sort à son prochain repos | la fin de sa tâche en cours : rien ne la borne d'office ; le budget de lot la rend observable et nomme le nœud qui le dépasse (§3.20) |
| un worker de frame devient de service (ou l'inverse) | il repose sa classe sur lui-même à son prochain repos, et la relit | son prochain repos |

Ce qui en dérive suit seul : le nombre de lots d'un nœud se calcule à chaque exécution sur
le nombre de participants **du moment** ; les tâches bloquantes permises et le budget de pas
de fond se recalculent avec la règle. Les files et les emplacements de participants sont
réservés au démarrage pour le **maximum** (`task.max_participants`, défaut `auto` : le
maximum d'unités à vie du processus, `cores_max` de chaque niveau, plus
`task.attached_participants_max`), jamais pour les cœurs disponibles à l'instant : sinon
rien ne pourrait grandir à la sortie du mode basse consommation.

**Les faits pour les réglages** (accord avec `reglages.md` §3.6). La topologie et l'état
d'énergie sont des **faits** (`cpu.levels`, `cpu.allowed_units`, `cpu.quota`,
`cpu.available_total`, `power.low_power_mode`, `power.thermal_state`), fournis par
`t3dd_topology`. Une relecture qui change un fait le pousse au registre comme un changement ;
le registre recalcule les seuls défauts `derived(…)` qui lisent ce fait (les `task.*` de §9)
et les rend à ce design par `settings_changed`, au lot de service suivant ; la façade les
passe à `Scheduler::apply`. `task.topology.changed` est émis avec les faits changés. Un fait
qui bat (mode d'énergie qui va et vient) est lissé par `reglages.md` (`0ccf7b2`, §3.6), pas
ici, avec la même règle des deux côtés : **une baisse de moyens s'applique tout de suite**
(des workers sont retirés au lot de service suivant), **seule une hausse attend**
`setting.fact_settle_ms` avant d'ajouter des workers. Le moteur ne garde donc jamais plus de
workers que la machine ne lui en laisse, et ne recrée pas de threads à chaque battement.

### 3.16 Le contrat de l'arène de tâche (`core.md` §6.1), honoré

| Niveau | Ce que fait ce design | Coût |
|--------|-----------------------|------|
| (a) une arène de tâche | chaque participant (worker, ou thread attaché qui participe) possède son `WorkerArena` dans sa boucle ; à chaque tâche, il lit le numéro d'étape (`stage_epoch`, une lecture atomique) ; s'il a changé, il appelle `end_stage` (accès exclusif, aucune tâche en cours) ; puis il prête `TaskScratch<'t>` à la tâche par `TaskContext::scratch()`. C'est la forme A de l'essai de `core.md`, refaite dans l'essai de §3.8 | une lecture atomique par tâche ; aucun verrou ; aucune opération atomique par allocation |
| (b) partage entre les tâches d'une étape | **non offert** : pas de portée (§3.8) | — |
| demande de vidage (`trim_requested_epoch`) | lue une fois par étape, à la remise à zéro | une lecture par étape |

Un thread dédié n'a pas d'arène : il n'exécute pas de tâche.

### 3.17 Compteurs, durées, profilage, sonde

- **Compteurs de base** (toujours compilés) par participant, sur sa propre ligne de 128
  octets, écrits par lui seul avec des écritures relâchées simples (lecture puis
  écriture, aucune opération de lecture-modification-écriture) : tâches exécutées par
  bande, vols réussis et ratés, recherches vides, sommeils, réveils reçus, temps de
  rotation, débordements, attentes bloquantes. Coût visé : moins de 1 ns par tâche
  `[à mesurer : banc annoncé]` ; coupables (`task.counters`).
- **Durée par nœud** (deux lectures d'horloge par lot) : `task.node_timing`, allumée en
  développement, coupée dans un jeu livré ; elle sert l'attribution du coût par système
  (EX-9 de `core-boucle-de-frame.md`) et `task.graph.get`.
- **Profileur** (build instrumenté seulement, DEC-093) : chaque participant nomme son
  thread (`t3dd_profiling`), chaque tâche ouvre une zone au nom de son nœud ou de sa
  `TaskKind`. Coût nul sans la feature (`t3dd_profiling`, P0). Les threads du client du
  profileur restent hors de l'ordonnanceur et ses verrous restent admis, dans ce seul
  build ; aucun chiffre publié n'en vient.
- **Sonde d'allocation par tâche** (`core.md` §12) : feature `allocation-probe` de
  `t3dd_tasks`, compilée seulement dans le binaire de test de C-2. La boucle exécute
  chaque tâche de frame dans une portée de comptage par thread (`allocation-counter`,
  `core.md` §10) et note, dans une table fixe, le nom de chaque tâche qui a alloué et
  combien. Sans la feature, rien n'est compilé.

### 3.18 Mêmes résultats à 1, 2 ou 8 workers : le contrat de `WorkerLocal` et des sorties rangées

Ce qu'un participant accumule dépend de qui a volé quoi, et le découpage en lots dépend du
nombre de participants. `frame.md` promet un rejeu exact, `ecs.md` le même monde à 1 et à 8
workers : d'où trois règles, écrites dans la documentation de chaque type.

| Ce qu'on veut produire | Par quoi | Ce qui est stable |
|------------------------|----------|-------------------|
| une réduction **exactement** commutative et associative : somme, minimum, maximum d'**entiers** ; ou, et, ou exclusif de bits ; compte ; minimum d'un couple (valeur, rang de bloc) pour départager les égalités | `WorkerLocal<T>` : une cellule par participant, réduite par un nœud suivant (exclusif, ou un nœud de réduction) | le résultat, quel que soit le nombre de participants et l'ordre (l'arithmétique entière est exacte) |
| tout le reste : somme de **flottants**, liste ordonnée, premier trouvé, tampon de sortie | **sortie rangée par bloc** (`BlockOutput<T>`) : une case par bloc du plan (le plan rend `k` blocs, la sortie a `k` cases), écrite par le lot qui traite ce bloc ; le nœud suivant parcourt les cases **dans l'ordre des blocs** | le résultat : les blocs ne dépendent pas du nombre de participants ; seul le regroupement des blocs en lots en dépend, et il ne change pas l'ordre de lecture |
| ce qui ne doit pas dépendre de l'exécution du tout (changements différés) | la clé d'ordre de `ecs.md` : rang du nœud, rang du bloc, rang dans la tâche | l'ordre d'application |

Ce que `WorkerLocal<T>` n'a **pas** le droit de porter : un flottant qu'on additionne, une
liste dont l'ordre compte, quoi que ce soit dont le nœud suivant lirait l'ordre des cellules.
Le type ne peut pas l'interdire au compilateur ; il le documente, le relecteur le vérifie,
et le test suivant l'attrape :

**Test « mêmes résultats »** (§12) : un graphe de trois systèmes qui produisent une
réduction entière par `WorkerLocal`, une somme de flottants par `BlockOutput` et des
changements différés ; joué à 1, 2, 3, 8, 64 et 256 participants forcés, et avec
`task.test.shuffle_seed` sur dix graines : l'empreinte du résultat est identique au bit
près dans tous les cas. Une réduction de flottants faite par erreur dans un `WorkerLocal`
fait échouer le test d'au moins une graine (exemple fautif gardé dans les tests).

**`BlockOutput<T>` : qui le construit, qui le possède, qui le remet à zéro.** C'est un
conteneur ordinaire, sans lien avec le `Scheduler` (contrairement à `WorkerLocal`, qui compte
les participants) : **n'importe qui le construit** (`BlockOutput::with_capacity(cases)`, hors
d'une frame : il alloue), et **celui qui le tient le possède** — un nœud depuis sa
construction, ou le monde, qui le range dans son stockage partagé pour que d'autres nœuds le lisent
(la sortie d'un `DeferredWriter`, lue par les nœuds d'application puis à la frontière du pas
suivant, `ecs.md` §3.8). Une cellule par case, à capacité gardée ; ses règles :

| Opération | Par qui, quand | Coût |
|-----------|----------------|------|
| `begin(&self, cases)` : fixe le nombre de cases de ce tour et les marque vides, **sans allocation** sous la capacité | un nœud exclusif qui précède les écrivains (barrière : aucun lot ne tourne), ou le plan du nœud écrivain ; refusé (`task.output_busy`) si une case est encore empruntée, jamais une attente | une écriture par case marquée |
| au-delà de la capacité | `begin` rend `NeedsGrowth` ; celui qui a `&mut` le fait grandir (`grow`, une allocation comptée par C-2 comme un événement hors régime, comme un archétype neuf) ; dans le stockage partagé du monde, il le garde dans une cellule qu'un nœud exclusif prend en exclusif à la barrière | une allocation, hors régime établi |
| `write(&self, block, …)` | le lot qui traite ce bloc, seul à toucher cette case | deux opérations atomiques sur la ligne de la case |
| `read_in_order(&self)` | un nœud suivant (exclusif, ou parallèle s'il ne fait que lire) | lecture des cases dans l'ordre des blocs |
| remise à zéro | le `begin` du tour suivant ; le contenu des cases garde sa capacité | — |

Rien n'est lié à une exécution : la sortie peut être écrite à un pas et lue au pas suivant,
puisque seuls les nœuds qui la tiennent y touchent, et que chaque `begin` se fait à une
barrière.

### 3.19 Les threads qui occupent un cœur sans exécuter de tâches

En P2, le thread de soumission au GPU, et en P6b le thread audio, travailleront pendant la
frame sans prendre de tâches. Avec autant de workers `Critical` que de cœurs rapides, l'un
d'eux serait délogé, et la frame attendrait son lot. Dès maintenant, tout thread attaché ou
dédié déclare, à sa création, **s'il occupe un cœur pendant la frame** (`CoreOccupancy::
DuringFrame` ou `Sleeping`, champ de `DedicatedSpec` et de `attach_current_thread`), et la
règle de §3.3 le retire des unités disponibles pour la famille de frame (`occ`). Exemple de
la table : 8 + 4 avec un thread de soumission occupant → 7 workers de frame. Le thread qui se
déclare `Sleeping` (le point d'entrée de `commandes.md`, le conducteur de `frame.md`) n'est
pas compté. La déclaration est lisible par `task.thread.list` ; une déclaration fausse se
voit sur le banc de l'étape concernée (temps de frame avec et sans le thread), pas par une
lecture en marche (lire le temps de processeur d'un thread demande un appel au système
qu'aucune dépendance retenue n'offre aujourd'hui). P2 et P6b n'ont donc pas à amender ce
design : ils déclarent.

### 3.20 Le budget d'un lot : rendre la borne observable

« Le retard d'une tâche urgente est borné par la durée d'un lot » ne vaut que si la durée
d'un lot est connue. Rien ne la borne d'office : c'est le système qui la fait. Ce design la
rend **observable et pilotable** :

- `task.batch_budget_fraction` (défaut un seizième **de la période d'image visée**, que le
  conducteur donne par `set_target_frame_period`, comme le pas de fond) : la durée qu'un lot
  ne devrait pas dépasser, une fraction de la cadence et jamais une durée fixe (0,52 ms à 120
  images par seconde, ou sans écran à 120 pas par seconde, la cadence par défaut de
  `frame.md`, DEC-116 ; 1,04 ms à 60) ;
- le découpage s'en sert : le plan d'un nœud peut donner son nombre de lignes (`WorkPlan {
  blocks, rows }`) ; avec le **coût par ligne appris** pour ce nœud (ci-dessous), le nombre
  de blocs par lot est réduit pour tenir le budget ; sans estimation, il reste celui de §3.7 ;
- chaque lot qui dépasse le budget est compté par nœud (`task.graph.get` : dépassements,
  durée la plus longue), et émet `task.batch_overran` avec le nom du nœud, la durée et le
  budget, au plus une fois par nœud et par `task.overflow_report_interval_ms` ;
- la mesure se fait avec les deux lectures d'horloge de `task.node_timing` : quand ce
  réglage est coupé (jeu livré), les dépassements ne sont pas vus, et `task.status` le dit.

La borne d'une tâche urgente devient : **au plus le budget de lot, et chaque fois qu'elle ne
tient pas, le nœud fautif est nommé**. Même règle pour les pas de fond (§3.13 :
`task.step_overran`).

**Le coût par ligne appris, et la règle « réveiller ou garder pour soi »** (réponse à
`ecs.md` `15dd586`, qui a retiré son seuil `ecs.apply.parallel_min_moves` : un nœud de
magasin rend `WorkPlan { blocks: 1, rows: Some(déplacements) }`, et c'est l'ordonnanceur,
seul à découper, qui décide).

- **Apprendre.** Pour chaque nœud, l'ordonnanceur garde le coût d'une ligne : une moyenne
  glissante (poids `task.cost_learning_weight`, défaut 1/8) de la durée d'un lot divisée
  par ses lignes. Avec `task.node_timing` allumé, chaque lot est relevé ; coupé (jeu livré),
  un lot sur `task.cost_sample_period` (défaut 64) l'est, soit deux lectures d'horloge pour
  64 lots. Le coût appris se lit par `task.graph.get`. Il suit la machine où l'on tourne,
  par construction : aucun seuil n'y est supposé (DEC-105).
- **Décider.** Quand une fin de nœud rend prêts des nœuds qui ont du travail (étape 2 de
  §3.7), le worker en garde le premier dans son emplacement de suite ; pour les suivants, il
  calcule leur coût estimé (lignes × coût par ligne appris). Si la somme reste sous
  `task.wake_worth_ratio` fois le coût d'un réveil **étalonné sur cette machine** (§3.9 ;
  défaut 2 : un réveil ne vaut la peine que si le travail qu'il fait gagner dépasse ce qu'il
  coûte, aller et retour), il les pose dans sa file locale **sans réveiller personne** et les
  enchaîne lui-même ; sinon il réveille selon la politique de §3.9, et les autres volent.
  Un nœud sans estimation (pas de `rows`, ou pas encore de coût appris) compte comme « vaut
  un réveil » : c'est le comportement de §3.9, sans changement.
- **Un nœud d'un seul bloc** (`blocks: 1`, le cas d'un nœud de magasin) n'est jamais coupé ;
  la règle ne décide que de qui l'exécute. Plusieurs nœuds de magasin d'un même point
  d'application sont donc répartis quand ils sont lourds, enchaînés sur un worker quand ils
  sont légers, sur le seul critère de leur coût estimé face au réveil de la machine.
- Test : `light_nodes_stay_on_one_worker` (cent nœuds de magasin d'une ligne : aucun réveil),
  `heavy_nodes_spread` (huit nœuds de 10⁵ déplacements : au moins deux participants).
  `[à mesurer : bench/ordonnanceur, « équilibrage », pour `task.wake_worth_ratio`]`.

### 3.21 Une topologie donnée, pour les tests et les autres machines

`read_topology` est remplaçable par une topologie **donnée** :

- en test : `CpuTopology::from_description(&TopologyDescription)` construit une topologie
  depuis une description (niveaux, cœurs, fils, capacités, quota, masque), sans lire le
  système ; `plan_workers` est une fonction pure, testée sur la table de §3.3 (essai
  `rule-essai`) ;
- pour jouer une autre machine sur celle-ci : **un seul mécanisme, celui des faits donnés**
  de `reglages.md` §3.6 — `setting.facts_override` (un fichier de faits au format des
  machines synthétiques, `writer = author`, rechargement de l'hôte), `--fact` au lancement,
  `setting.fact.simulate` en marche. La façade construit alors la topologie par
  `CpuTopology::from_description` à partir des faits donnés au lieu de la lire, et les défauts
  dérivés des `task.*` suivent ces faits comme ils suivraient la machine. Ce design n'a
  **plus** de réglage `task.topology.override` : deux façons de décrire une autre machine,
  dont l'une échapperait aux défauts dérivés, seraient une source d'écart. `task.topology.get`
  dit d'où vient la topologie (`read`, `given`) ; `task.topology.plan`, en lecture seule, dit
  ce que la règle donnerait pour une description passée en argument, sans rien changer ;
- les nombres de workers se forcent aussi directement (`task.frame_workers = 64`), pour la
  suite de tests jouée à 1, 2, 3, 64 et 256 participants (exactitude, pas vitesse : sur une
  machine de 12 cœurs, 256 participants s'y partagent le temps).

### 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136)

Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du
serveur et ne paie rien pour eux (DEC-136 et sa précision du 2026-11-18). Ce que cela demande à
l'ordonnanceur se fait **avec ce qu'il a déjà** ; cette section le dit, et ce qu'il faut tester.

**Une rafale de resimulation est une exécution ordinaire** (`frame.md` §3.15). Le lot de rafale
d'une piste qui prédit part par `run_graph_owned` sur son **graphe de resimulation**, en bande
`Urgent` (l'image suivante attend l'état corrigé, §3.6) ; son premier nœud exclusif ramène le
monde au pas visé ; le nœud final réarme le graphe n fois (`RepeatStep`, §3.7), sans repasser par
le conducteur, sur le même worker quand les pas rejoués ont peu à faire (l'enchaînement de §3.7).
Une rafale étalée sur deux lots s'arrête par `Finish` avec ses pas joués, et la suivante repart
de là. **La base de versions continue de croître** à travers une rafale, alors même que le
monde revient en arrière : les lignes remises sont marquées à des versions neuves (`ecs.md`
§3.17), jamais à d'anciennes, et aucune marque ne recule.

**Un troisième graphe par piste qui prédit.** Une piste qui prédit (rôle `predicting`, `frame.md` §3.15) a son graphe de pas, son graphe
de service et son graphe de resimulation (« deux graphes par piste », §3.7, devient « deux, et
un troisième pour une piste qui prédit »). Les trois ne tournent jamais en même temps : le monde
de la piste est dans l'entrée de l'un d'eux. Le troisième est compilé, lié et installé comme les
autres (trois temps, §3.7) : compilé hors de la frame par un travail de fond ; **lié et installé
par S6** du lot de service, comme le graphe de pas (aucune rafale n'est alors en vol), ou **lié
par S2** pour une piste qui naît `predicting`, et installé par le conducteur au retour du lot,
avec ses deux autres graphes ; `frame.resim.enable` attend le point de service suivant
(`frame.md` §3.15 ; amendement du 2026-11-19) ; la table des graphes grandit par segments, rien de
neuf. Une piste qui ne prédit pas n'en a pas : un jeu solo, un serveur et une piste d'autorité
n'en paient rien.

**La marche liée de pistes appariées** (`frame.md` §3.15) se règle **dans le conducteur, dans les
deux sens**, pas dans l'ordonnanceur : avant chaque lot de pas de l'une ou l'autre piste, le
crochet de la paire dit combien de pas lancer, ou « pas encore ». L'autorité ne joue que des pas
que le miroir a finis ; le miroir ne prend jamais plus de 2 × `frame.sim.max_ticks_per_job` pas
d'avance ; une piste qui attend est redemandée à la fin de chaque lot de pas de l'autre, et
`frame.md` §3.15 montre que les deux ne peuvent pas attendre ensemble. L'ordonnanceur ne voit
que des lots ordinaires, lancés par `run_graph_owned` quand le conducteur les décide ; il n'a
ni attente entre lots à tenir ni `run_graph_after` à armer pour cela. Les actions copiées d'un
miroir vers son autorité passent par la `PairQueue` de `commandes.md` §3.16 : une voie
`SpscRing` (`core.md`) par commande de jeu, un seul producteur (le nœud 1 du miroir) et un seul
consommateur (le nœud 1 de l'autorité), sans verrou, sur des workers qui peuvent être
différents ; la règle (a) garantit que le consommateur ne lit un pas qu'après que le producteur
l'a fini. Rien à tenir pour l'ordonnanceur, et c'est voulu : la règle tient en un seul endroit.

**Beaucoup de pistes : les canaux d'un serveur** (P9b, plusieurs mondes par processus). Chaque
piste a au plus un lot en vol ; le conducteur lance les lots dans l'ordre de leurs échéances
(`frame.md` §3.5) ; dans une bande, leurs tâches se volent comme les autres. Aucune piste n'en
affame une autre : un lot est borné (`frame.sim.max_ticks_per_job` pas), et un worker libre prend
la plus ancienne moitié de plage disponible, d'où qu'elle vienne (§3.6). Ce que ce design donne
de plus à P9b : la durée par nœud (§3.17) se lit par graphe, donc **par piste et par canal**
(`task.graph.get`). Cible, à mesurer : 64 pistes d'un petit monde à 120 pas par seconde, retard
p99 de chaque piste sur son échéance au plus un pas nominal tant que la charge totale reste sous
80 % des workers `[à mesurer : bench/ordonnanceur, partie « canaux »]`.

**Les travaux du réseau hors de la frame** (P9). Le transport tourne sur des **threads dédiés**
(`spawn_dedicated`, §3.11), classe `Economy` ou `Normal` selon sa mesure, reliés à la frontière
de chaque piste par des files bornées sans verrou (`BoundedQueue` de `core.md`), réveillés comme
le point d'entrée de `commandes.md` (`OutboundWaker`) : la même forme que `t3dd_link`, rien à
ajouter ici. Le travail « que dire à qui » est un nœud parallèle par destinataire, qui lit le
monde sans l'écrire et range ses sorties dans un `BlockOutput` (§3.18). Le simulateur de
conditions réseau de P9 est un décorateur du transport, sur le même thread.

**L'ordre reste indépendant des workers** pour tout ce qui entre dans le monde (§3.18) : il vaut
dans le graphe de resimulation comme dans le graphe du pas.

### 3.23 Seconde passe : domaines, cœurs inégaux, énergie, conseils au système, fils de périphérique et du son, versions GPU

Ce que la seconde passe d'amendement (2026-11-18) ajoute, sur l'étude verrouillée
`docs/references/etude-p1-ordonnanceur-frame.md` (§4, lots de l'ordonnanceur), DEC-154, la règle
d'or (DEC-142, DEC-148), DEC-173, DEC-181 et ce que demandent les études du son, des PNJ, de la
physique, de l'animation et des usages hors jeu. Ce qui est déjà au meilleur niveau ne change
pas (étude, §3 : files de Chase et Lev, plage coupée, pas de fibres, pas de files à blocs ni de
battement par thread, T-NON-11).

**1. Domaines de cache et de mémoire (T-CPU-19, DEC-154 : la règle en P1, la mesure plus tard).**
Le « niveau » d'un cœur ne dit pas quels cœurs partagent un cache : un processeur à deux complexes
dont un seul porte un grand cache, ou un serveur à deux sockets, en a deux, et voler d'un complexe
à l'autre fait voyager les lignes de cache. `CpuTopology` porte donc des **domaines de cache** (les
unités qui partagent le dernier niveau de cache) et des **nœuds mémoire**, et `plan_workers` rend en
plus une **affectation des workers aux domaines**, fonction pure, sans matériel. Lecture : Linux,
`/sys/devices/system/cpu/cpu*/cache/index*/shared_cpu_list` et `/sys/devices/system/node/node*/cpulist`,
par la bibliothèque standard ; macOS, les groupes de cœurs d'un niveau qui partagent un cache
de second niveau (clés par niveau, spec 6.9 : 4 cœurs performance par cache sur la machine de
mesure), un seul nœud ; Windows, les caches par `gdt-cpus`, les nœuds **non lus en P1** (une seule
voie trouvée, `windows-topology-sys` 0.2.0, MIT, interface sûre, ne marche qu'à partir de
Windows 11 et Windows Server 2025 et fait échouer le chargement ailleurs, d'après sa documentation
lue le 2026-11-18 : écartée comme défaut, gardée pour la crate-frontière de Windows de P2) ; un seul
nœud supposé, et `task.topology.get` le dit. **Vol « domaine d'abord »** : un participant qui connaît
son domaine vole d'abord dans les files de son domaine, puis ailleurs après `task.steal_retries`
échecs ; réglage `task.steal.domain_first` (`auto` : actif quand la topologie a deux domaines ou
plus **et** que les workers sont placés par affinité, `task.pin_workers` différent de `off`, sans
quoi un worker ne sait pas où il tourne ; sous macOS, donc jamais par défaut). L'arène d'un worker
est créée et touchée par son propre thread, donc sur son nœud (`core.md` §6.7). Les topologies
injectées passent de 22 à 30 : deux domaines de cache dont un plus gros ; deux nœuds mémoire ; trois
niveaux de téléphone (1 + 3 + 4) ; Windows avec des unités allouées à un autre processus ; 64
cœurs sur deux nœuds ; 256 cœurs sur quatre nœuds ; un conteneur qui ne voit qu'un nœud ; une
machine virtuelle sans cache annoncé. Tests : `plan_workers_assigns_domains`,
`domain_first_steals_local_then_remote`, `domains_read_from_sample_sysfs` (§12). Banc :
`bench/ordonnanceur`, partie « domaines » (B5), **conçue sans être mesurée** tant qu'aucune machine
à plusieurs domaines n'existe.

**2. Cœurs inégaux sous Windows et Linux (T-CPU-20).** Sous Windows, la classe d'efficacité de
chaque cœur vient de `gdt-cpus` (déjà) ; ce qui manque, ce sont les drapeaux des ensembles de
processeurs qui disent qu'un cœur est **alloué à un autre processus** ou réservé au nôtre : un
processus qui demande un ensemble alloué ailleurs est ignoré en silence par le système (étude,
§4, d'après Microsoft Learn), le défaut que ce design combat (CL-15). Recherche du 2026-11-18
(DEC-083) : `windows` et `windows-sys` n'offrent l'appel que `unsafe` ; `windows-topology-sys` 0.2.0
ne rend pas ces drapeaux ; aucune autre bibliothèque trouvée. Le fait `cpu.units_allocated_elsewhere`
est donc **absent** en P1, et `task.topology.get` le dit avec sa raison ; la règle le prend quand il
est fourni (topologie injectée, `--fact`) ; la première crate-frontière des appels de Windows (P2)
le lira, comme la limite de l'objet de tâche de `core.md` §6.3. Sous Linux, la capacité de chaque
cœur suit une **chaîne de repli écrite** : `cpu_capacity` (Intel hybride depuis le noyau 6.16,
d'après l'étude), puis la fréquence maximale (`cpufreq/cpuinfo_max_freq`), puis le type de cœur
(les listes de cœurs des deux familles d'un processeur hybride, `/sys/devices/cpu_core/cpus` et
`/sys/devices/cpu_atom/cpus`), puis les noms seuls ; `task.topology.get` dit laquelle a servi. Test :
`capacity_fallback_chain_on_sample_sysfs`, sur des textes d'exemple, dans la CI des trois systèmes.
**Android** : la règle de Google est de ne poser aucune affinité, le système déplace les threads
selon la charge (étude, §2.4) : `task.pin_workers` vaut `off` sous Android par sa règle dérivée.

**3. Le conseil de performance au système (T-CPU-18, DEC-154 : la cale en P1, vide).** Android
donne une « session de conseil » par groupe de threads : la durée visée d'un cycle et la durée
réelle de chacun, pour que le système monte la fréquence à temps au lieu de l'apprendre en environ
200 ms (étude, §2.4). Le trait `PerfHintSink` (créer une session pour une liste de threads et une
durée visée, rapporter une durée réelle, changer la durée visée, fermer) est appelé par
l'ordonnanceur : session créée pour la famille de frame et le conducteur, durée visée = la période
d'image visée (`set_target_frame_period`, déjà), durée réelle = la durée de chaque lot de pas et
d'image que le port de fin rapporte. **Par défaut, une cale vide** sur toutes les plateformes
(`NoPerfHint`, un test de pointeur nul par lot). Le chemin d'Android, P2 ou P7 : aucune liaison sûre
trouvée le 2026-11-18 (`ndk` 0.9.0, MIT OR Apache-2.0, n'a pas de module de conseil de performance,
https://docs.rs/ndk/latest/ndk/ ; l'interface est celle de l'en-tête C du NDK,
https://developer.android.com/ndk/reference/group/a-performance-hint), donc un dossier DEC-083 à
ce moment. Avant une rafale de resimulation (`frame.md` §3.15), le conducteur annonce sa durée par
le même trait. Réglage `task.perf_hint` (`auto`, `off`). `task.status` dit l'état de la session
(absente, active, refusée). Tests : `perf_hint_receives_targets_and_actuals` (cale d'essai),
`perf_hint_empty_costs_nothing`. Banc B10 sur Android : conçu sans être mesuré.

**4. La fin d'un nœud sur cœurs inégaux (T-CPU-23, NICE).** Quand la famille lente aide la frame
(`task.service_helps_frame = steal`), les derniers lots d'un nœud ne vont qu'aux workers de la
famille rapide, pour que la fin de l'étape n'attende pas un cœur lent. Réglage `task.tail_fast_only`
(`auto` : actif seulement quand les deux familles volent dans la frame et que leurs niveaux
diffèrent ; `off`). Mesure : `bench/ordonnanceur`, partie « queue » (B4 : 8 + 4 cœurs ici, PC
hybride plus tard) ; **retirée** (code et réglage, DEC-131) si elle ne raccourcit pas la fin de nœud
au-delà du bruit.

**5. Minuteurs regroupés et travail de fond qui cède à l'énergie (T-CPU-24).** Chaque minuteur a une
**tolérance** (`TimerSpec::tolerance`, par défaut la fraction `task.timer.tolerance_fraction` de sa
période) : le gardien du temps fait partir ensemble les minuteurs dont les fenêtres se recouvrent,
donc moins de réveils, sans changer leur ordre. C'est fait chez nous, sur toutes les plateformes ; le
système n'en sait rien sauf sous Linux, où les threads de service reçoivent en plus une marge de
minuterie (`rustix::thread::set_current_timer_slack`, fonction sûre, rustix 1.1.6, option `thread`,
licence Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT, docs.rs lu le 2026-11-18 ;
`task.service.timer_slack_us`). Sous macOS et Windows, la tolérance du système ne se pose que par
des appels `unsafe` (`dispatch2`, `SetWaitableTimerEx`) : non retenue, le regroupement à nous
suffit. Sous Windows, l'attente d'un minuteur de service par `park_timeout` se fait en millisecondes
entières (dans la bibliothèque standard de Rust 1.100.0, `park_timeout` passe par
`futex_wait`, qui appelle `WaitOnAddress` avec un délai arrondi au-dessus en millisecondes par
`dur2timeout` :
https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/thread_parking/futex.rs,
https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/futex/windows.rs et
https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/pal/windows/mod.rs, lus le 2026-11-18) :
assez pour un service, jamais pour le conducteur, dont l'attente précise est à `frame.md` §3.16.
**Le travail de fond cède quand l'énergie ou la chaleur le demandent** : quand le fait
`power.thermal_state` atteint `task.background.pause_at_thermal` ou que le mode d'économie
d'énergie est actif, les pas de la bande `Deferred` ne sont plus pris (les travaux en cours finissent
leur pas, rien n'est perdu) jusqu'au retour ; réglage `task.background.respect_energy` (vrai). Le
fait se lit sous macOS et iOS (`NSProcessInfo`, déjà) ; sous Linux, l'alimentation et la
température par `/sys/class/power_supply` et `/sys/class/thermal` (conçu) ; sous Windows et Android,
**absent en P1** (appels `unsafe` ou API native, P2 et P7), dit par `task.topology.get`. **Le seuil se lit sur une échelle à nous**, de quatre niveaux nommés
par ce qu'ils disent de la machine : `cool` (rien ne bride), `warm` (le système peut commencer à
brider, sans gêne visible), `hot` (le système bride, le jeu doit alléger), `overheat` (le système fait
tout pour refroidir). Chaque plateforme y range ses propres niveaux ; un niveau que la plateforme ne
donne pas se lit comme le niveau inférieur. Le fait `power.thermal_state` de `reglages.md` §3 prend ces
quatre noms (demande à l'architecte de `reglages.md`) :

| Plateforme | Source | `warm` | `hot` | `overheat` | État |
|------------|--------|--------|-------|------------|------|
| macOS, iOS, iPadOS | `NSProcessInfo.thermalState` | `fair` | `serious` | `critical` | lu en P1 |
| Android | `PowerManager.getCurrentThermalStatus` (https://developer.android.com/reference/android/os/PowerManager, lue le 2026-11-18) | `LIGHT` | `MODERATE` et `SEVERE` | `CRITICAL`, `EMERGENCY`, `SHUTDOWN` | P7, absent en P1 |
| Linux | zones de `/sys/class/thermal` et leurs points de déclenchement (https://docs.kernel.org/driver-api/thermal/sysfs-api.html) | — | un point `passive` atteint dans une zone | un point `hot` ou `critical` atteint | conçu |
| Windows, Xbox | aucun état thermique public pour une application ; seul le mode d'économie d'énergie du système (mode d'alimentation effectif) se lit | — | — | — | P2 ; le fait reste absent, `respect_energy` agit seul |
| consoles, web | le kit ; la page | — | — | — | non vérifié ; P8b |

Tests :
`timers_coalesce_within_tolerance`, `background_yields_when_hot` (§12 ; écrit avec un double des
faits, voir §12) ; banc « repos ».

**6. Le fil « périphérique » (DEC-181, `core.md` §3.13).** `spawn_dedicated` reçoit le rôle
`DedicatedRole::Peripheral { clock }` : un thread qui attend un appareil (carte de capture, paquet du
réseau, code temporel, casque). Il ne prend aucune tâche, se déclare `Sleeping`, rend ce qu'il lit par
un `SpscRing` et un réveil. Sa classe est un réglage : `task.dedicated_class.peripheral` (`prompt`)
et, pour une horloge extérieure qui dirige la boucle (`clock: true`, `frame.md` §3.16),
`task.dedicated_class.peripheral_clock` (`critical`) : un retard de ce fil est un retard de chaque
image. Test : `peripheral_thread_declared_and_listed`.

**7. Le fil temps réel du son (étude `docs/references/etude-audio.md` §2.1 et §4).** Le son demande
un bloc toutes les quelques millisecondes (128 échantillons à 48 kHz : 2,67 ms) ; un seul retard
s'entend. Une classe de plus, **`ThreadClass::RealtimeAudio`**, que pose le module du son (P6b) sur
le thread que lui donne la bibliothèque de l'appareil (le rappel de l'appareil tourne sur un thread
créé par le système ou par la bibliothèque, que le module attache en rôle `Peripheral`, §3.11). Ce
thread **occupe un cœur pendant la frame** (`CoreOccupancy::DuringFrame`, §3.19), donc aucun worker
de frame n'est prévu sur son cœur. Ce que la classe demande, par plateforme :

| Plateforme | Ce qui est demandé | Voie | Repli quand c'est refusé | État en P1 |
|------------|--------------------|------|--------------------------|------------|
| macOS, iOS, iPadOS | rejoindre le **groupe de travail** du fil d'entrée-sortie de l'appareil, avec sa politique à contrainte de temps | appels du système, `unsafe` (aucune voie sûre trouvée, §10) | `Critical` | écrit en interface ; posé en P6b, dossier DEC-083 dans `audio.md` |
| Windows | la tâche de classe « Pro Audio » du service multimédia du système (MMCSS), ou sa file de travail temps réel (étude, d'après Microsoft Learn) | appels du système, `unsafe` | `FixedRealtime` si le réglage le permet, sinon `Critical` | idem |
| Linux | priorité temps réel par le service du bureau (rtkit) ou ordonnancement FIFO si le processus en a le droit | bus du bureau, ou appel du système `unsafe` | `Critical` | idem |
| Android | le rappel à haute priorité que l'audio à faible latence du NDK donne lui-même | rien à poser : le système le fait | — | le module le constate et le relit |
| Web | le fil du processeur audio du navigateur | rien à poser | — | P8b |
| consoles | celle du kit | sous accord | `Critical` | non vérifié |

Comme toute classe, elle est **posée puis relue** (§3.4) : refusée (pas de droit, rtkit absent,
système plus ancien), le thread passe en état `refused` avec la raison, `task.thread.class_refused`
est émis, le repli (`task.realtime_audio_fallback_class`, défaut `critical`) est pris et
`task.thread.list` le dit : **bloqué et visible, jamais retiré en silence** (DEC-142). En P1, aucune
voie n'est écrite : la pose rend « non disponible sur cette plateforme » partout, ce que le test
`realtime_audio_refusal_is_visible` vérifie. `audio_thread_priority`, que l'étude a trouvée derrière
l'option `realtime` de `cpal`, est sous MPL-2.0, refusée (DEC-061) ; `thread-priority` (MIT, 3.1.1)
sera essayée par `audio.md` avant tout `unsafe`.

**8. Une tâche qui a une version GPU (DEC-173 : la place en P1, le répartiteur en P2).** Un
`NodeSpec` et un travail de fond peuvent **déclarer une version GPU** (`gpu_variant`, un identifiant
que le module enregistre) et le **déterminisme** qu'ils exigent (`Determinism::Required` ou `Free`,
donné par leur propriétaire). En P1, la version GPU n'est **jamais choisie** (il n'y a pas de carte
graphique) : la déclaration est gardée, compilée, et se lit par `task.graph.get`. La compilation d'un
graphe **refuse** une version GPU sur un nœud dont le déterminisme est exigé
(`task.gpu_variant_on_deterministic_node`) : la simulation qui doit être identique d'une machine à
l'autre reste sur le processeur (DEC-173, DEC-174). Ce que P2 en fera : son répartiteur lit le temps
du GPU (que `frame.md` reçoit, §3.16) et déplace un nœud libre vers sa version GPU, sans jamais
relire son résultat dans la même image. Tests : `gpu_variant_declared_never_chosen_in_p1`,
`gpu_variant_refused_on_deterministic_node`.

**9. Ce que l'existant couvre déjà, et pourquoi rien de plus.**

- **Écriture d'une suite d'images dans l'ordre** (film, P6e) : une voie (§3.14) de capacité bornée
  écrit les fichiers dans l'ordre des numéros d'image, avec contre-pression (la voie pleine refuse,
  l'étage attend son tour au lieu d'allouer) (étude `etude-usages-hors-jeu.md` §9.7).
- **Rendu par accumulation qui se coupe et se reprend** : un travail de fond écrit en pas, reprenable
  et annulable (§3.13).
- **Tuiles de navigation et chemins des PNJ** (étude `etude-pnj-navigation.md` §8) : la bande
  `Deferred`, une voie pour borner leur nombre, l'annulation entre deux pas, le résultat rendu par une
  file de fin et lu à un pas suivant. **Pas de cinquième bande** : chaque bande coûte une lecture de
  masque à chaque recherche (§3.6), et l'ordre dans une voie suffit à faire passer un chemin urgent.
- **Physique** (étude `etude-physique.md` §6) : les tâches qu'un moteur physique sait découper
  deviennent des **enfants** du nœud qui l'appelle (l'imbrication, §3.7), par un adaptateur que P5
  écrira ; plusieurs mondes en parallèle sont plusieurs pistes ; le regroupement par cache est le
  point 1.
- **Lots de personnages** (étude `etude-animation.md` §6) : un nœud dont le plan découpe par groupe
  (`group_by` d'`ecs.md`), avec une version GPU déclarée (point 8) ; son budget est celui de la
  famille de systèmes à budget de `frame.md` §3.16.

**10. Les chemins de l'ordonnanceur, par plateforme (DEC-142, DEC-148).** Rien ne suppose la
machine de mesure ; ce qui ne s'y exécute pas est compilé et testé en CI par des topologies et des
textes d'exemple, et « conçu sans être mesuré ».

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-------------|-------------|-----|-------|------|
| niveaux de cœurs | classe d'efficacité (`gdt-cpus`) | kit, non vérifié | capacité, puis fréquence, puis type, puis noms (point 2) | idem Linux | `hw.perflevel*` | `hw.perflevel*` | kit, non vérifié | aucun : les workers de la page (P8b) | un seul niveau | macOS mesuré ; le reste conçu |
| cœurs alloués ailleurs | **absent en P1** (point 2), crate-frontière de P2 | kit, non vérifié | masque et quota | masque et quota | — | — | kit, non vérifié | — | tous les cœurs listés, dit | conçu |
| domaines de cache | `gdt-cpus` | kit, non vérifié | `sysfs` | `sysfs` | groupes par cache de second niveau | idem macOS | kit, non vérifié | un domaine | un domaine | conçu ; macOS lu sans vol par domaine |
| nœuds mémoire | **un seul en P1**, dit | un seul | `sysfs` | `sysfs` | un seul | un seul | kit, non vérifié | un seul | un seul | conçu |
| placement | affinité souple par niveau | kit, non vérifié | masque par niveau | **aucun** (Google) | aucun (classes seules) | aucun (classes seules) | kit, non vérifié | aucun | aucun | conçu ; macOS mesuré |
| classes | priorité (`gdt-cpus`) ; mode « Eco » non retenu (§10) | kit, non vérifié | gentillesse ; marge de minuterie pour le service | gentillesse | classes de qualité de service, relues | idem macOS | kit, non vérifié | aucune | la classe du thread qui crée | macOS mesuré |
| classe temps réel du son | MMCSS (P6b) | kit, non vérifié | rtkit ou FIFO (P6b) | rappel de l'audio du NDK | groupe de travail (P6b) | groupe de travail (P6b) | kit, non vérifié | le fil audio de la page (P8b) | `critical`, dit (point 7) | refus visible en P1 |
| conseil de performance | — | kit, non vérifié | — | session de conseil (P2/P7) | — | — | kit, non vérifié | — | cale vide | conçu |
| énergie et chaleur | **absent en P1** (mode d'alimentation effectif, P2) | kit, non vérifié | `sysfs` | **absent en P1** (P7) | `NSProcessInfo` | `NSProcessInfo` | kit, non vérifié | — | aucun arrêt du fond, dit | macOS mesuré |
| attente d'un minuteur de service | millisecondes entières | non vérifié | futex | futex | sémaphore | sémaphore | kit, non vérifié | la page (P8b) | — | macOS mesuré |

### 3.24 Troisième passe : panique attrapée par système, cœur du son, écriture de fond, effets (DEC-185, DEC-202, DEC-204)

Sources : les études verrouillées de l'audio, des effets visuels et du code de jeu ; DEC-185, DEC-202,
DEC-204 ; T-AUD-3, T-EFX-1, T-EFX-29, T-JEU-8, T-JEU-17, T-BUILD-1 amendé. P1 prévoit, il ne code pas
les chantiers suivants.

**1. Une panique dans un système est attrapée à la frontière du système (DEC-204, T-JEU-8).** Dans un
jeu livré, un système fautif ne doit pas arrêter le jeu :
- **où** : chaque exécution d'un lot d'un nœud de système (les nœuds que les modules déclarent par
  `SystemDecl`, `ecs.md`) passe par `std::panic::catch_unwind`, en code sûr (`AssertUnwindSafe` autour
  de l'appel : les données du monde ne sont touchées que par les emprunts du nœud, rendus par `Drop`
  pendant le déroulement) ;
- **ce qui se passe** : le lot rend « paniqué » au lieu de « fini » ; les lots du même nœud qui n'ont pas
  commencé ne sont pas pris (plan nul), ceux qui tournent finissent ; le nœud est **fini** pour le
  graphe, ses suivants tournent comme d'habitude. Ce que le système a déjà écrit au pas reste écrit
  (rien n'est défait : le monde reste sûr, il peut être faux pour ce système). À partir du pas
  suivant, le nœud est **suspendu** : son plan est nul, comme celui d'un module arrêté
  (`stopped_module_node_plans_nothing`, §3.13). Le sujet `task.system_suspended` (système, module,
  pas, message de la panique) est émis une fois, le journal l'écrit au niveau `error`, `task.status`
  liste les systèmes suspendus, et `task.system.resume` en relance un (sur le poste ; sous la portée
  `admin` dans un jeu livré). Le chemin de la panique peut allouer (le message en alloue déjà) : il
  n'est pas le chemin chaud ;
- **ce qui n'est pas suspendu** : les nœuds du gabarit du pas (`frame.md` §3.7 : nœuds 1, 2, 9, 10) et
  les nœuds exclusifs du lot de service ne sont pas des systèmes du jeu ; une panique là arrête le
  moteur dans l'ordre, avec son rapport (`engine.stopped_on_panic`) ;
- **le réglage** `task.panic.on_system` (`suspend`, défaut ; `stop`, qui arrête le moteur dans l'ordre
  à la première panique d'un système, pour un banc ou une intégration continue qui veut échouer net) ;
- **le profil** : la récupération n'existe que si le binaire déroule. Le jeu livré est compilé avec le
  profil `game-release` (`panic = "unwind"`, `workspace.md` §15.18) ; les outils et les bancs gardent
  `panic = "abort"` (T-BUILD-1 amendé), où une panique arrête le processus, comme avant. La bibliothèque
  de tests de Rust déroule toujours : les tests de ce point tournent dans tous les profils. Sous
  WebAssembly, le profil `web-release` (`panic = "abort"`, `workspace.md` §15.18) ne déroule pas : la
  panique arrête la page (chemin 2) ou le module de jeu (chemin 1), et c'est dit ; rien du moteur ne
  dépend de la reprise, les erreurs restent des valeurs, la reprise n'est qu'un filet du jeu natif ;
- **le multijoueur** : un système `predicted` ou d'autorité suspendu sur une seule machine fait
  diverger ses mondes ; le contrôle d'empreintes de la paire le voit (`frame.md` §3.15) et le dit ; la
  réponse du réseau (resynchroniser, quitter) est à P9 ;
- **le coût** : aucun travail de plus sur le chemin heureux ; le prix est la taille de l'exécutable et
  ce que le déroulement empêche d'optimiser. Le banc `prep-panne-systeme` mesure la taille, la vitesse
  d'un graphe de systèmes et la durée de la récupération ; si le surcoût sort du bruit, le choix revient
  au mainteneur avec la mesure (DEC-204, DEC-130).
Tests : `panicking_system_is_suspended_others_run` (L3 : trois systèmes, l'un panique au pas 5 ; les
deux autres tournent 100 pas, le sujet est émis une fois, les emprunts sont rendus),
`panic_in_template_node_stops_in_order` (L3), `suspended_system_listed_and_resumed` (L5).

**1 bis. Une tâche de la réserve qui panique hors d'un nœud, et le worker qui la joue (amendement 34).** La
fin d'une tâche de la réserve est un garde : quelle que soit sa sortie (retour, panique attrapée, panique qui
traverse), sa place revient dans sa liste libre, qui l'attend est réveillé et reçoit `task.task_panicked`, sa
place bloquante est rendue, sa marque `running` remise ; sans allocation, sans verrou, et sans une instruction
de plus pour une tâche qui ne panique pas. Sur un fil attaché, la panique continue vers l'appelant de `pump`,
`wait_task`, `wait` ou `run_here`, le fil sain (ses comptes de recherche rendus). Sur un worker, **le worker
survit** : une frontière par worker, autour de sa boucle de tours, écrit la panique au journal (`error`, avec
la pile selon `task.panic.capture_backtrace`) et reprend au début d'un tour ; rien n'est payé par tâche.
Elle ne reprend que la panique d'un appel au code de l'application qu'un garde a rendu ; une panique du code de
la crate, ou d'un site non couvert, n'est pas reprise (le worker rend sa place et finit), et
`task.panic.on_system = stop` ne reprend rien ; `worker_panics` et `task.worker_panicked` les montrent
(amendement 34 points 21 et 22).
Essais : ceux de l'amendement 34 point 13 (lot `tasks-fin-sans-blocage`).

**Ce que ce design tranche pour le banc `prep-panne-systeme`** (fiche `docs/plan/P1-bancs-preparatoires/
ordonnanceur.md`, « Troisième passe », questions 1 à 5, tranchées avant la mesure) :
1. **La taille.** La lecture stricte de DEC-204 reste : **tout écart de taille va au mainteneur**, sans
   seuil ni catégorie (DEC-130 : tout gain au-delà du bruit compte), et toujours présenté de la même
   façon : l'écart en Kio et en % de l'exécutable témoin, sur la masse de code (C contre A) ; le détail,
   sections de code et tables de déroulement ; les chiffres de vitesse (F, G) et de récupération (R) ; le
   repli par nœud de la règle 2, comme option. L'écart de D sur A sur la maquette se publie en Kio, pour
   information : la maquette est trop petite pour une part qui veuille dire quelque chose.
2. **La masse de code.** Les charges chronométrées de `prep-ecs` (bibliothèques tierces seulement, avec
   des génériques et des destructeurs comme notre code) **conviennent sans le code du moteur** (depuis DEC-223, mesurées après la validation, TM-12). Après les lots,
   l'étape `game-release` de LT6 (`workspace.md` §15.18) construit `p1-simulation` dans les deux profils
   et publie l'écart de taille réel, qui va au mainteneur, présenté comme au point 1.
3. **La récupération** : publiée **sans seuil**. Le chemin de la panique n'est pas le chemin chaud ; une
   panique est rare et coupe déjà un système : un pas long ce pas-là est acceptable. Les contrôles de la
   partie R (un événement par panique, tous les gardes rendus, les autres systèmes ont tourné) restent
   obligatoires.
4. **La frontière par nœud**, la combinaison prête pour la règle 2 : elle tient les promesses de ce point
   **à deux conditions**, écrites ici avant la mesure. Une frontière par nœud est un `catch_unwind` par
   worker autour de la suite des lots d'un même nœud qu'il prend (un seul nœud n'est jamais attrapé d'un
   seul tenant, ses lots tournant sur plusieurs workers). (a) **Les lots qu'un worker a déjà réservés et
   que la panique abandonne comptent comme finis** dans le compteur de fin du nœud ; sinon le nœud ne
   finit jamais et le graphe s'arrête. (b) **L'événement n'est émis qu'une fois par nœud et par pas**
   (un drapeau échangé atomiquement), puisque deux workers peuvent paniquer dans le même nœud ; c'est
   déjà vrai par lot. Les autres promesses tiennent telles quelles : les lots non pris ne le sont plus,
   ceux qui tournent sur d'autres workers finissent, les emprunts sont rendus par `Drop`.
5. **La pile d'appels : oui.** Le crochet de panique du jeu livré **capture la pile d'appels** par
   `std::backtrace::Backtrace::force_capture`, sans la résoudre : la bibliothèque standard de Rust 1.100.0
   ne résout les symboles que plus tard, à l'affichage (`library/std/src/backtrace.rs`, lu le
   2026-11-18). Les adresses partent dans le journal avec le message ; elles se résolvent hors du jeu,
   avec le fichier de symboles que la construction garde (le jeu livré est sans symboles, T-BUILD-1).
   Réglage `task.panic.capture_backtrace` (vrai). La mesure « avec capture » de la partie R devient donc
   **la mesure principale**, et « sans capture » l'information.
**Aucun lot n'attend ce banc** : il précède la porte de ce design. Le code qu'il confirme est dans
`ordonnanceur-L3`, `ordonnanceur-L5` et `core-L0` (le profil `game-release`), avec l'étape `game-release`
de LT6 ; si le mainteneur choisit autrement après une mesure hors du bruit, ces lots changent par
amendement avant leur lancement.

**2. Le cœur du fil du son reste au son (T-AUD-3).** C'est déjà la règle du §3.23, point 7 : le fil
`RealtimeAudio` occupe un cœur pendant la frame (`CoreOccupancy::DuringFrame`), et `plan_workers` ne
prévoit aucun worker de frame sur ce cœur. Là où la plateforme laisse placer un thread (Linux,
Windows : masque et affinité souple), le cœur gardé est retiré du masque des workers de frame ; là où
elle ne le laisse pas (macOS, iOS, Android), seul le compte des workers de frame baisse d'un. Rien
n'est gardé quand le module du son est absent : aucun fil de cette classe n'existe. Le dossier
d'`unsafe` de la priorité temps réel est à P6b (`audio.md`, DEC-083) ; `audio_thread_priority` reste
refusée (MPL-2.0, DEC-061). Test `audio_core_kept_free_of_frame_workers` (L1, sur topologies
injectées : avec et sans placement).

**3. L'écriture de fond ne touche jamais l'image (T-JEU-17, DEC-205).** Une écriture de sauvegarde
(la photo de l'autorité, prise à la frontière du pas par `scene.md`, puis écrite par `persist`) est une
**tâche déclarée bloquante** (`TaskFlags::BLOCKING`, §3.13) : seule la famille de service la prend, au
plus `task.service.max_blocking` à la fois, jamais un worker de frame, et elle ne compte dans aucun
budget de l'image. Rien de neuf : la règle existe ; la troisième passe la nomme pour la sauvegarde.
**La bande de fond est `Deferred`** (§3.6) : elle sert les travaux de `JobPriority::Background` de
`commandes.md` (import, cuisson, vignettes, indexation) et, par la famille de service, l'écriture des
sauvegardes ; elle ne prend jamais une tranche d'une étape de frame. **Le lot qui la porte est
`ordonnanceur-L2`** (les bandes et les files), qui porte aussi le cas « zéro fil de travail » (point 6) :
`ecs-L5` en dépend, ainsi que `commandes-L8`, qui joue `background_job_on_real_band` sur la vraie
bande (`commandes-L1` joue d'abord `background_job_never_takes_frame_time` avec une doublure de la bande).
Test `blocking_write_never_runs_on_a_frame_worker` (L4).

**4. L'éditeur et son interface : aucune classe de plus (étude `etude-editeur.md` §5, DEC-207).** L'étude
demande une classe « éditeur / interface » à priorité propre, qui ne prenne jamais le temps de la frame
du jeu. **Ce n'est pas la bande de fond** de la sauvegarde (point 3), et il n'y a pas besoin d'une
bande de plus :
- **le jeu ne tourne pas dans l'éditeur** : « Jouer » lance un processus enfant (DEC-207). L'éditeur et
  le jeu ont chacun leur ordonnanceur ; aucun worker n'est partagé, donc aucune tâche de l'éditeur ne
  peut prendre une tranche de la frame du jeu dans le même processus ;
- **dans l'éditeur, son interface est sa frame** : elle passe par les bandes `Urgent` et `Frame` de
  son propre graphe d'image (`frame.md` §3.17, point 8), et ses travaux longs (import, cuisson,
  vignettes, indexation) par `Deferred`, annulables (§3.13) ;
- **entre les deux processus**, c'est le système qui partage les cœurs : pendant que le jeu enfant
  tourne au premier plan, l'éditeur pose sur ses propres workers de frame la classe
  `task.editor.class_while_playing` (défaut `standard`, sous la classe `critical` du conducteur du jeu),
  et la reprend à la fin du jeu. Le réglage n'a d'effet que dans l'hôte `editor`.
Test `editor_lowers_its_class_while_child_plays` (L5, sur un hôte `editor` témoin qui reçoit le début
et la fin d'un jeu enfant par commande). Coût dans un jeu : aucun, le réglage n'y est pas lu.

**5. Les effets : deux versions d'une tâche et un budget à eux (T-EFX-1, T-EFX-29, DEC-173).** La
simulation des effets est la tâche type de DEC-173 : son nœud déclare une version GPU (`gpu_variant`)
et la version processeur à grille réduite, avec `Determinism::Free` (un effet est de la présentation,
jamais de l'autorité, T-EFX-27). Son budget est celui d'une famille de la boucle,
`frame.family.effects_sim.budget_permille` (`frame.md` §3.16, point 9), et son pas est l'horloge des
effets (`frame.md` §3.17, point 3). Les effets de fond quand la carte graphique a du temps libre sont au
répartiteur de P2. Rien ne s'ajoute à l'ordonnanceur ; rien ne coûte sans le module `effects`.

**6. Les fils viennent d'un fournisseur ; zéro fil de travail est un cas normal (DEC-211, DEC-215,
étude `etude-export-web.md` §6).** Pour le **chemin 2** de l'export web (notre moteur dans le
navigateur, `export-web-webgpu.md`, P8b) et pour le module WebAssembly d'un jeu du **chemin 1** (par
Trillion3D) s'il calcule, l'ordonnanceur ne crée plus ses threads lui-même : il les demande à un
**fournisseur de fils** (`ThreadProvider`), choisi une fois au démarrage par la façade :
- **natif** (`NativeThreads`) : `std::thread`, ce que fait le moteur aujourd'hui, inchangé ;
- **aucun** (`NoThreads`) : **zéro fil de travail**. Le thread qui appelle (le conducteur, attaché en
  `Participant`) est le seul participant : les graphes tournent sur lui, par tranches, et les tâches de
  service passent entre deux images, sous le budget du lot de service. Une tâche déclarée bloquante y
  est refusée (`task.blocking_without_worker`) : là où il n'y a pas de fil, il n'y a pas d'entrée-sortie
  synchrone non plus (le stockage asynchrone de `reglages.md` et `scene.md`) ;
- **réserve de Workers du navigateur** (P8b) : des fils qui partagent la mémoire quand la page est
  isolée ; la variante à un seul fil de DEC-211 prend `NoThreads`.
**Le fil principal du navigateur n'attend jamais** : `Atomics.wait` y est interdit. Le fournisseur dit
si le fil appelant peut attendre (`caller_may_block`) ; s'il ne le peut pas, aucune attente bloquante
n'y est faite : une attente coopérative exécute des tâches ou rend « pas encore » à l'hôte, et le
conducteur n'y dort jamais (la boucle est conduite par l'hôte, `frame.md` §3.17, point 9). Les réglages
`task.frame_workers` et `task.service_workers` admettent **0** (le seul appelant). Tests
`zero_worker_threads_run_everything_on_caller` (L2 : les graphes de frame et de service, un double de
l'attente qui compte les attentes bloquantes, toutes à zéro) et `caller_that_may_not_block_never_waits`
(L2). **Coût pour un jeu natif** : aucun ; le fournisseur natif fait ce que faisait l'ordonnanceur, et il
n'est appelé qu'à la création d'un fil, jamais sur le chemin d'une tâche.

### 3.25 Ce que les mesures de `prep-ordonnanceur` imposent (commit mesuré `51bdf39`, résultats versés en `6312072`)

Sources : la fiche `docs/plan/P1-bancs-preparatoires/ordonnanceur.md`, « Dépouillement de la mesure
(2026-11-18) », son tableau de quinze amendements, et les deux fichiers de résultats
`bench/resultats/P1/prep-ordonnanceur.json` et `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` (E2). **Les
chiffres valent pour la machine de mesure seulement** (MacBook Pro M2 Max, macOS ; DEC-148 : elle n'est
pas une référence), et la mesure a été prise **sous charge étrangère** : les autres programmes chargeaient
la machine de 125 à 427 %. Les autres plateformes restent conçues, à mesurer. Les verdicts se lisent selon
DEC-130 (§12).

1. **La classe du service (Q-S2) : la règle commune donne `idle`, défaut pris en attendant la
   remesure** (amendement du 2026-11-19, qui corrige une lecture fausse du fichier de résultats ;
   préparation de la validation du 2026-11-19, DEC-223 : l'ancienne question 7 devient le point
   « à trancher par la mesure » TM-1 du §13). Chiffres de
   `bench/resultats/P1/prep-ordonnanceur.json`, partie A, médiane des médianes des 8 threads de frame :
   **seuls, à côté du mélange utilitaire, 502 516 127 itérations par seconde, écart interquartile
   2 510** ; **dans le mélange avec 4 threads utilitaires, 502 098 565, écart interquartile 0**. L'écart
   vaut **417 562 it/s** (0,083 %, environ quatre pas d'horloge d'une tranche de 200 µs) ; le bruit vaut
   2 × 2 510 = **5 020 it/s**. La règle commune (`bench/shared/src/noise.rs`, DEC-103) le lit **hors du
   bruit** : l'un des deux écarts interquartiles n'est pas nul, le cas « sous la résolution de
   l'horloge » ne s'applique donc pas. Avec 4 threads d'arrière-plan, 503 040 000 des deux côtés : écart
   nul, et les threads d'arrière-plan avancent (au moins 2 564 tranches par seconde). La règle de ce
   design (§12, ligne A) donne donc **`idle`** sur cette machine. L'ancienne lecture, « l'écart
   interquartile vaut 0, le bruit n'est pas lisible, l'écart est dans le bruit », prenait l'écart
   interquartile du seul mélange ; elle est retirée. Hors médiane, le p10 des threads de frame tombe à
   125 M avec l'utilitaire contre 406 M avec l'arrière-plan, leur part sur cœur performance à 0,834
   contre 0,904 : ces écarts vont dans le même sens, bien plus grands. Ce qui pèse en face : la charge
   étrangère pendant la mesure ; l'écart ne vaut qu'environ quatre pas d'horloge, au-dessus du cas
   « sous la résolution » de la règle commune (moins de 1,5 pas) mais de peu ; et Apple prévient qu'un
   thread en arrière-plan peut ne pas tourner du tout pendant longtemps, ce dont pâtirait la bande
   `Deferred` (commandes, chargement, `prepare`). Ce dernier risque est borné par le design lui-même :
   les workers de frame (`critical`) prennent les pas de fond entre deux exécutions
   (`task.frame_helps_background = between_runs`, §3.13), et tous les workers chargent quand aucune
   étape ne tourne ; seuls les travaux qui ne savent pas se couper et les tâches bloquantes restent
   à la famille de service. Le service en arrière-plan est **lent
   par construction** : p10 de 13 M contre 122 M itérations par seconde pour l'utilitaire à N = 8 ; il
   avance (au moins 2 564 tranches par seconde et par thread dans le mélange), lentement.

   **À trancher par la mesure (TM-1, §13).** *Défaut pris en attendant* : la valeur que la règle
   commune lit dans la mesure faite, **`idle` sous macOS** sur une machine à niveaux plus lents ;
   `economy` sur les autres systèmes à niveaux plus lents (conçu, non mesuré) ; `standard` sur un seul
   niveau. C'est la sortie de la règle dérivée `service_class_rule` de `task.service_class` (§9) :
   changer d'option plus tard change la valeur que rend la règle, rien d'autre. *Banc qui tranche* :
   la remesure au calme de `bench/prep-ordonnanceur` (commande 6, course `calm`, de la série de nuit
   déjà prête), partie A à tranches de 2 000 µs (environ 48 000 pas d'horloge : les quatre pas de
   l'écart d'aujourd'hui y pèsent dix fois moins), et partie Aservice (trois séries : `economy`, `idle`,
   la combinaison). *Règle* : DEC-103 et DEC-130, par la règle commune de `bench_runner` (cas de
   l'horloge compris) : l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; dans le
   bruit, `economy`, le repli. **C'est une exception écrite à « dans le bruit, le défaut reste »** : au
   sens de DEC-103, l'option en place est `economy`, le défaut que ce design avait avant la mesure et
   le repli écrit dans la règle de la partie A (§12) ; `idle` n'est pris en attendant que parce que la
   règle commune le lit dans la mesure faite. Si la remesure, plus fine, ne lit plus d'écart au-delà du
   bruit, rien ne justifie plus `idle`, et l'avertissement d'Apple (un thread en arrière-plan peut ne
   pas tourner du tout pendant longtemps) fait revenir à l'option en place, qui garde le travail de
   fond en marche. Le verdict d'Aservice ne compte que si la part de la période calculée par
   les threads de frame, au calme, ne perd pas plus d'une tranche d'Aservice par image sur la part
   demandée (la perte que la construction du banc admet : une tranche qui finirait après la part de
   calcul n'est pas commencée ; 0,5 demandé et des tranches de 1 000 µs à 120 images par seconde donnent
   au moins 0,38) ; les essais chargés donnaient 0,13 à 0,19 (note du banc, `bench/prep-ordonnanceur/
   README.md`, essai sur `51ce822`, non publié comme mesure), ce qui, au calme, dira si c'était la charge
   (hypothèse de la note) ou la méthode. Si la part reste en dessous, Aservice ne tranche pas : la
   lecture de A seule décide, et la fiche du banc est reprise.
   - **Candidate, la combinaison** (DEC-130 : chacune gagne sur un point), **hors du choix fermé de P1
     tant que le banc ne l'a pas mesurée** (§13) : `idle` pendant qu'une image calcule (le service ne prend
     alors rien à la frame), `economy` le reste du temps (la bande `Deferred` avance). Son mécanisme : le
     conducteur publie un **drapeau atomique « image en cours »** ; **à chaque prise de tâche**, un worker de
     service lit ce drapeau et pose `idle` si une image calcule, `economy` sinon, **seulement si sa classe
     doit changer**. Le coût d'un changement de classe est mesuré et publié par le complément du banc. Elle
     ne s'écrit pas à `ordonnanceur-L5`.
   - **Le complément du banc, au calme, à une résolution suffisante** (la remesure de la série de nuit, commande 6),
     compare trois séries : `economy`, `idle` et la combinaison ; la règle dérivée prend la gagnante
     au-delà du bruit de la règle commune, `economy` dans le bruit.
   - **La règle lit `reads = [os, cpu.levels]`** : `idle` n'est possible que sur les systèmes où il a été
     mesuré ; ailleurs, `economy`, « conçu, non mesuré ».
   - **Risque** (§13) : l'utilitaire n'envoie que **7,3 %** du service sur les cœurs efficacité à
     4 threads, pour 90 % attendus ; l'arrière-plan l'y envoie entièrement dans le mélange (74 % à N = 4
     seul).
2. **La classe de frame** ne change pas : interactive (`critical`, DEC-108). Le manuel dit ce que
   `fixed_realtime` fait gagner sur cette machine, **avec sa réserve** : p10 de 499 M contre 342 M
   itérations par seconde à 8 threads, part sur cœur performance 0,993 contre 0,906 ; mais **sous charge
   étrangère**, où le tourniquet passe devant les autres programmes ; **à égalité à N = 4** (497 M
   contre 494 M) ; **non lisible à N = 1** (479 M contre 477 M : un seul thread, une seule série, aucun
   écart interquartile entre threads, la règle commune ne peut rien y lire ; amendement du 2026-11-19). Ce que l'auteur perd : le thread sort des classes du
   système (il se relit « défaut »), le système ne le ménage plus pour l'énergie ni la chaleur.
3. **Le bridage (Q-S10, A5) : une sonde de vitesse, sur un worker au repos.** Le processus du banc, lancé
   sous `taskpolicy -c utility` puis `-b`, mélange 8 + 4 (une série chacun) : sous les deux plafonds, **les
   workers relisent « interactive »** du début à la fin ; leur vitesse tombe pourtant : part sur cœur
   performance 0,318 et p10 de 112,5 M (la vitesse d'un cœur efficacité) sous `-c utility`, part 0,000 et p10
   de 8,3 M (15 fois sous la référence efficacité) sous `-b`. Seul **le thread principal** relit
   « utility », sous `-c utility` ; sous `-b`, il relit « interactive ». La classe relue ne suffit donc
   pas, et la vitesse est nécessaire pour `-b`.
   - **La boucle témoin** (L1) : une boucle entière sans mémoire, chronométrée par l'horloge monotone ; elle
     rend la durée et son rapport à sa référence. **Sa longueur se dérive au démarrage** du fait
     `clock.resolution_ns` (lu par la façade, `core.md` §3.16 point 8) : la boucle est étalonnée jusqu'à
     durer au moins `task.throttle.min_resolution_multiple` fois la résolution (défaut 100), sans dépasser
     le plafond déclaré de `task.throttle.probe_iterations` (la borne haute du réglage). Une horloge à
     100 ns (Windows) donne une boucle d'au moins 10 µs, une horloge à quelques dizaines de nanosecondes une
     boucle plus courte ; là où même le plafond ne suffit pas (le navigateur), la sonde est bloquée, et
     c'est dit. **La boucle s'arrête d'elle-même** dès que sa durée dépasse `task.throttle.slowdown_factor`
     fois la référence : sous bridage, une sonde ne coûte pas plus que ce seuil.
   - **Sa référence, son propre étalonnage** : la **meilleure durée vue** de la boucle depuis le
     démarrage, qui **ne remonte jamais** ; elle n'a rien à voir avec l'étalonnage de la rotation (point 5),
     qui mesure un aller et retour de réveil.
   - **Où et quand elle tourne** (L2) : sur **un worker de frame au repos, juste avant qu'il ne dorme, hors
     de tout lot**, au plus une fois par `task.topology.reread_interval_ms`. Elle ne tourne **jamais chez
     le conducteur**, dont le cycle reste borné à 2 µs (`frame.md` §3.5, §3.8 ; §3.8 de ce design :
     rien de long chez lui), ne réveille jamais personne, et **ne tourne jamais dans une frame**.
   - **« En vol », défini** : un graphe de frame a une exécution ouverte (un pas, une image ou un lot de
     service lancé et pas encore fini, quel que soit le nombre d'étapes en recouvrement, D3), ou le worker
     tient un lot. La sonde n'a lieu que si rien n'est en vol, **sans exception**. **Si aucun moment hors
     exécution ne vient** (une charge continue), la sonde ne tourne pas : l'âge de la dernière sonde dépasse
     `task.throttle.max_probe_age_ms`, et **le fait `cpu.throttled` devient absent** — l'issue visible,
     dite par `task.topology.get` avec l'âge de la dernière sonde ; il redevient présent à la sonde
     suivante. `max_probe_age_ms` = 0 est **refusé** (hors des bornes) : un fait qui ne vieillirait jamais
     cacherait une sonde arrêtée.
   - **Hystérésis** : `cpu.throttled` passe à vrai après `task.throttle.confirmations` sondes **de suite**
     plus lentes que `task.throttle.slowdown_factor` fois la référence, et repasse à faux après autant de
     sondes de suite plus rapides que `task.throttle.release_factor` fois la référence (un seuil de
     retour distinct, plus bas). **Combinaison invalide** (REG-6) : `release_factor` ≥ `slowdown_factor`,
     refusée par la fonction `check` de l'ensemble `task.throttle.*` (`setting.invalid_combination`, qui
     nomme les deux réglages).
   - **Le facteur est strictement au-dessus du rapport entre niveaux** (DEC-105), par une marge déclarée,
     `task.throttle.factor_margin` (défaut 0,25) : facteur = rapport × (1 + marge). Un thread sain qui
     tombe sur le cœur le plus lent de la machine tourne au rapport entre niveaux, jamais au-delà : la
     sonde ne le prend donc pas pour un bridage, même sans hystérésis ; la marge couvre ce qui ralentit un
     cœur sain sans le brider (une fréquence baissée par l'énergie ou la chaleur, de l'ordre de
     20 % au plus : 1 ÷ 0,8 = 1,25). Le rapport se lit dans `cpu.levels` : sur une machine à plusieurs
     niveaux de **capacité donnée** (Linux, Windows), celui du plus rapide au plus lent ; sur une machine
     **d'un seul niveau**, 1, d'où un facteur de 1,25 ; sur des niveaux **sans capacité donnée** (macOS, iOS,
     iPadOS), le rapport n'est pas donné : il est **mesuré au démarrage** (amendement du 2026-11-19,
     ci-dessous), d'où un facteur de rapport × 1,25 ; les bridages légers se voient par le second
     indice (ci-dessous).
   - **Le rapport, mesuré là où le système ne le donne pas** (amendement du 2026-11-19 ; DEC-142,
     DEC-105 point 1, DEC-148 point 2). Le défaut fixe de 4 (`task.throttle.assumed_level_ratio`) était le
     rapport d'un seul M2 Max (4,03 entre ses cœurs performance et efficacité, noyau de débit de la
     partie A) : il aurait valu pour tout macOS et tout iOS, quelle que soit la puce, et il était pris
     d'un autre noyau que la boucle de la sonde. **Il est retiré, sans repli numérique** (décision de
     l'agent qui conduit le chantier, 2026-11-19). La règle : `task.throttle.level_ratio` = `auto` lit
     le fait **`cpu.level_ratio`**, mesuré par la **méthode saturée** du banc (partie A, troisième
     méthode), **avec la boucle de la sonde elle-même** : les workers des deux familles et le thread
     qui démarre (au plus un participant par cœur physique permis, ou par processeur logique quand la
     topologie ne distingue pas les deux : ci-dessous, « Les fils matériels ») font tourner la boucle
     témoin pendant `task.throttle.level_calibration_ms`, chacun dans une place réservée avant le
     départ, hors de toute frame : `max(level_least_durations, ⌈level_calibration_ms ÷ d⌉ + 1)` durées,
     où `d` est la meilleure durée de la boucle vue à son étalonnage (la règle de §9 ; aucune durée
     n'est perdue faute de place, le minimum tient toujours, et `task.topology.get` dit la taille) ; **les boucles interrompues sont retirées d'abord**, comme
     le fait le banc (`bench/prep-ordonnanceur`, sa sonde de vitesse ; fiche : son `README.md`,
     « Le rapport des niveaux de cœurs, jamais supposé ») : seules restent les durées au-dessous de
     `task.throttle.level_interrupt_factor` (défaut 2) fois **la plus grande des médianes des
     participants qui ont gardé au moins `task.throttle.level_least_durations` durées** (défaut 64).
     Cette limite est la médiane du niveau le plus lent sur lequel l'un d'eux a surtout tourné : un
     niveau lent garde ainsi toutes ses durées, si lent soit-il, même visité par un fil que le système
     déplace d'un cœur rapide vers un cœur lent ; une interruption (des millisecondes contre quelques
     microsecondes de boucle) reste bien au-delà ; un participant qui perd son cœur juste après le
     départ et ne rend qu'une ou deux longues durées ne fixe pas la limite des autres. Le nombre de
     boucles retirées est gardé et dit par `task.topology.get`. Sans ce retrait, une traîne de boucles
     interrompues (une machine chargée, ou douze participants sur quatre cœurs lents sous un plafond
     de classe) capterait la coupure. **Aucun participant au minimum** : pas de limite, donc pas de
     rapport, le fait est absent (raison `no_participant_at_least_durations`). Puis les durées
     restantes sont coupées en groupes (la coupure qui laisse le moins de dispersion dans chacun, sur
     le logarithme ; deux groupes, ou autant que de niveaux lus, ci-dessous) ; le rapport est celui des
     médianes du groupe le plus lent et du groupe le plus rapide. Le fait est **absent** si ces deux
     groupes ne se séparent pas au-delà du bruit
     (règle commune, `bench/shared/src/noise.rs`, sur les médianes et leurs écarts interquartiles), si
     les participants ne couvrent pas tous les cœurs permis (un participant par cœur, ci-dessous), si
     aucun participant n'a gardé le minimum de durées, si la mesure a été coupée
     (ci-dessous), ou si la sonde est éteinte (alors rien n'est mesuré, DEC-101). **Fait absent : la
     sonde est bloquée et le dit**, comme quand l'horloge est trop grossière : `cpu.throttled` est
     absent, et `task.topology.get` donne la raison `level_ratio_unmeasured`. L'auteur qui connaît la
     puce de sa cible peut poser `task.throttle.level_ratio` lui-même, par le fichier de réglages de sa
     plateforme : la sonde le prend alors, et `task.topology.get` dit que le rapport vient du projet.
     **Quand il se mesure, et jamais avec quoi.** Au démarrage, pendant que les modules se déclarent,
     hors de toute frame : **d'abord** l'étalonnage de la rotation (§3.9, deux workers qui se
     réveillent l'un l'autre), **puis** cette mesure ; l'un après l'autre, **jamais ensemble** (la
     mesure saturée occupe tous les cœurs et fausserait l'aller et retour). Un démarrage demandé depuis une
     tâche ou sur un worker n'attend pas (amendement 34 point 17) : il demande la mesure, qu'un worker de
     frame lance au repos, rien n'étant en vol et l'étalonnage fini, comme une remesure. Après une relecture de la
     topologie qui change un fait, il se remesure **seulement quand rien n'est en vol** (la porte de
     la sonde, « en vol » défini ci-dessus), et la mesure **s'arrête dès qu'un lot est posé** :
     chaque participant regarde les masques des bandes de frame entre deux tours de la boucle
     témoin (une lecture), si bien qu'un lot ne part jamais plus tard que d'un tour de boucle ; le fait
     n'est alors pas changé, et la mesure n'est retentée qu'à l'intervalle de relecture suivant. En jeu,
     où les lots se suivent à quelques millisecondes, elle n'aboutit donc pas : elle aboutit **au
     chargement suivant** (un écran de chargement ou un repos, où rien n'est en vol pendant plus que
     `level_calibration_ms`). Jamais une mesure de tous les cœurs ne retarde un pas : à 20 ms, elle
     figerait le jeu environ 2,4 pas à 120 pas par seconde. D'ici là, l'ancien fait reste, et
     `task.topology.get` le dit à remesurer.
     Pourquoi pas un nombre fixe : aucun nombre ne vaut pour toutes les puces d'Apple (rapports
     différents d'une génération et d'une gamme à l'autre), et le rapport dépend du noyau mesuré — les
     essais à blanc du banc du 2026-11-19 (`bench/prep-ordonnanceur/README.md`, indicatifs, machine
     chargée, non publiés comme mesures) donnent **de 1,31 à 1,36** pour la boucle entière de la sonde
     (cinq mesures de 20 ms à 1,3645 et une mesure de 10 s à 1,3645 sur `87aeea1` ; cinq de 1,3058 à
     1,3110 sur `e06ab69`), contre 4,11 pour le noyau `chain` de la partie A dans un essai antérieur
     (4,03 pour le noyau de débit de la mesure publiée). Coût : au plus `level_calibration_ms`
     de calcul sur tous les cœurs, au démarrage et, rarement, au repos ou à un chargement ; rien dans
     une frame. Le fait arrive au registre comme `cpu.throttled` (ci-dessous) : `t3dd_tasks` le mesure
     (L1) et en tient la valeur (L2), la façade l'écrit (`core-L7`) ; `reglages.md` doit le déclarer
     parmi les faits. Tests `level_ratio_measured_with_probe_loop`,
     `probe_blocked_when_level_ratio_unmeasured` (L1, sur une horloge et des vitesses d'essai : fait
     absent, `cpu.throttled` absent, raison `level_ratio_unmeasured` ; un rapport posé par le projet
     débloque la sonde) ; `level_calibration_after_spin_calibration_never_together` et
     `level_remeasure_waits_for_nothing_in_flight` (L2, où vivent les workers et l'étalonnage de la
     rotation : une relecture qui change un fait pendant
     qu'une exécution est en vol ne lance aucune mesure ; un lot posé pendant la mesure la coupe, part
     avec au plus un tour de boucle de retard, et le fait reste inchangé).
     **Ce que le banc fait déjà** (`bench/prep-ordonnanceur`, depuis le lot
     `lot/P1-ordonnanceur-rapport-niveaux`, `29bf5cf`, puis `b7f9e29` ; le `PROBE_ASSUMED_LEVEL_RATIO` = 4
     d'avant est retiré, sans repli) : il mesure le rapport par la méthode saturée **avec la boucle de la
     sonde**, sur `PROBE_LEVEL_CALIBRATION_MS` (20 ms, le défaut de `level_calibration_ms`), boucles
     interrompues retirées d'abord (`A_INTERRUPT_FACTOR` = 2, `PROBE_LEVEL_LEAST_DURATIONS` = 64, les
     défauts des deux réglages ci-dessus) ; quand la coupure ne sépare pas, il publie la sonde
     « bloquée » (`level_ratio_unmeasured`), sans verdict de bridage ; il publie le rapport, sa durée et
     sa dispersion sur cinq mesures courtes, comparée par une variante de la règle commune à une mesure
     saturée de 10 s ; il rejoue A5 et le taux de fausses alertes avec ce facteur. Rien n'en est encore
     mesuré au calme : la commande 6 de la série de nuit le fera.

     **À trancher par la mesure (TM-2, §13) : la durée de l'étalonnage.** *Défaut pris en attendant* :
     `task.throttle.level_calibration_ms` = 20 (les essais à blanc donnent le même rapport à 20 ms et à
     10 s, « sous la résolution de l'horloge »). *Banc* : commande 6 (`calm`), partie Aprobe, cinq mesures
     de 20 ms contre une de 10 s. *Règle* : DEC-103, DEC-130 ; seul un écart « apart » au-delà du bruit
     change le défaut ; dans le bruit ou sous la résolution de l'horloge, 20 ms reste.

     **Ce que le design fait dans les cas que la coupure en deux ne couvre pas** (points ouverts de la
     fiche du banc, « Ouverts, à l'architecte », lus avec DEC-148 : aucun trait de la machine n'est
     supposé) :
     - **Une machine à trois niveaux ou plus.** Couper en deux groupes fusionnerait deux niveaux : le
       groupe lent mêlerait le niveau moyen et le plus lent, sa médiane tomberait entre les deux, le
       rapport serait sous-estimé et un thread sain sur le cœur le plus lent pourrait passer le facteur
       (fausse alerte). Conduite : le nombre de niveaux est lu (`cpu.levels` ; sous macOS et iOS, le
       nombre de niveaux de performance que donne le système, sans leur capacité) ; les durées sont
       coupées en **autant de groupes que de niveaux lus**, par le même critère (la dispersion la plus
       faible sur le logarithme, soit un partage optimal en k groupes sur une seule dimension, calculé
       exactement par programmation dynamique en O(k · n) après le tri : Grønlund et al., « Fast Exact
       k-Means, k-Medians and Bregman Divergence Clustering in 1D », 2017, arXiv:1701.07204 ; Wang et
       Song, « Ckmeans.1d.dp », The R Journal 3(2), 2011) ; le rapport est celui des médianes du groupe
       le plus lent et du plus rapide ; il compte si **ces deux** groupes se séparent au-delà du bruit
       (deux niveaux voisins presque égaux n'empêchent pas la mesure). Niveaux non lus : deux groupes,
       comme aujourd'hui. Conçu, non mesuré : aucune machine de mesure n'a trois niveaux ; test
       `level_ratio_cut_in_as_many_groups_as_levels` (L1, durées d'essai à trois niveaux).
     - **Les fils matériels (hyperthreading) sur une machine hybride.** Deux participants sur les deux
       fils d'un même cœur se ralentissent l'un l'autre et formeraient un groupe qui n'est pas un niveau.
       Conduite : **un participant par cœur physique permis**, non par processeur logique, quand la
       topologie distingue les deux (`cpu.levels` porte, par niveau, cœurs et fils matériels, §3.3) ; la
       condition de couverture porte alors sur les cœurs ; un système qui place les fils en tenant compte
       des fils matériels (Linux, Windows) les répartit d'abord sur des cœurs distincts. Si la topologie ne
       distingue pas cœurs et fils, un participant par processeur logique, comme aujourd'hui, et
       `task.topology.get` le dit (`level_ratio_hardware_threads_not_told`). En pratique la mesure ne
       tourne que là où le système ne donne pas la capacité des niveaux (macOS, iOS, iPadOS), dont les
       puces hybrides d'aujourd'hui n'ont pas de fils matériels ; la règle est écrite pour celles qui en
       auraient. Conçu, non mesuré ; test `level_ratio_one_participant_per_core` (L1, topologie injectée
       à fils matériels).
     - **La fréquence quand tous les cœurs tournent.** La mesure saturée lit chaque niveau à la fréquence
       qu'il tient quand tous les cœurs sont chargés, plus basse pour le niveau rapide qu'avec un seul
       thread ; or la référence de la sonde est la meilleure durée vue, prise seule. Le rapport est donc
       **sous-estimé**, d'environ 5 % sur la machine de mesure (estimation de l'agent qui conduit le
       chantier, 2026-11-19, d'après les essais du banc ; non mesurée). Conduite : la marge
       `task.throttle.factor_margin` (0,25) l'absorbe ici (1,25 ÷ 1,05 ≈ 1,19 : le facteur reste
       strictement au-dessus du rapport d'un thread seul) ; une machine dont le niveau rapide perd bien
       plus en charge le verrait par des fausses alertes au repos, publiées par la sonde
       (`task.topology.get`, nombre de sondes au-dessus du facteur) ; l'auteur relève alors la marge. Une
       mesure non saturée, niveau par niveau, demanderait d'épingler un thread sur un cœur, ce que macOS
       ne permet pas (spec 6.9). **À trancher par la mesure (TM-3, §13)** : *défaut* `factor_margin` =
       0,25 ; *banc* : commande 6, partie Aprobe (fausses alertes sans charge et avec charge sur tous les
       processeurs logiques), puis la commande 8 (E2 sur secteur, un ralentissement qui n'est pas un
       bridage) ; *règle, qui ne peut que monter* : 0,25 reste si ces phases sans bridage ne donnent
       aucune suite de `confirmations` sondes au-dessus du facteur (un taux de fausses alertes nul, pas
       une comparaison de vitesse) ; sinon, la plus petite marge au-dessus de 0,25 qui rend ce taux nul.
       Elle ne descend pas : la mesure ne vaut que pour la machine de mesure (DEC-148), et une marge plus
       basse donnerait des fausses alertes là où un cœur sain ralentit plus.
   - **`-b` posé après le départ : non détecté de façon sûre, conduite écrite** (essais à blanc du banc,
     `bench/prep-ordonnanceur/README.md`, 2026-11-19, machine chargée, non publiés comme mesures). Avec
     le rapport de la boucle elle-même (1,31 à 1,36, donc un facteur de 1,63 à 1,71), la sonde tourne
     sous `-b` à environ 1,65 fois sa référence au p50 ; 43 à 50 % des sondes passent le facteur, et 7 à
     18 % des suites de trois possibles se finissent, à l'écart joué par le banc (2 ms, non celui du
     design, 2 000 ms : ce taux en suite ne vaut que pour cet écart). Un processus confiné aux cœurs
     lents ressemble à un thread sain tombé sur un cœur lent : la vitesse d'une sonde seule ne le
     distingue pas sûrement. **Ce que fait le moteur dans ce cas** : la sonde applique sa règle sans
     chemin particulier ; `cpu.throttled` peut rester faux, ou passer à vrai tard (une suite de
     `confirmations` sondes au-dessus du facteur), et une fois vrai il y reste tant que trois sondes de
     suite ne repassent pas sous le seuil de retour (environ 1,33 ici, à mi-chemin entre 1 et le
     facteur, à peu près la vitesse d'un cœur lent sain) ;
     `task.topology.get` dit la limite (`confined_to_slow_cores_not_told_apart`). En P1, le moteur ne
     réduit pas ses workers sur ce fait (ci-dessous) : un fait faux ne change ni l'image ni le pas, il
     dit seulement mal l'état. **Un troisième indice, écrit et coupé par défaut** (DEC-142 : écrit,
     pas absent) : `task.throttle.confined_probes` (entier, défaut 0 = coupé) ; posé à N > 0,
     `cpu.throttled` passe à vrai quand **les N dernières sondes** sont toutes plus lentes que
     `release_factor` fois la référence, c'est-à-dire qu'aucune n'est revenue à la vitesse du niveau
     rapide (un worker sain qui va dormir sur une machine au repos retombe tôt ou tard sur un cœur
     rapide ; un processus confiné jamais) ; une seule sonde rapide le remet à faux. **À trancher par la
     mesure (TM-4, §13)** : *défaut* 0 (coupé, la limite écrite ci-dessus) ; *banc* : commandes 6 et 7
     (Aprobe sans bridage, sans et avec charge ; A5 sous `-c utility` et sous `-b`), le banc publiant
     par phase la plus longue suite de sondes au-dessus du seuil de retour (complément de fiche) ;
     *règle* : le plus petit N qui ne donne aucune fausse alerte dans les phases sans bridage et qui
     voit `-b` ; aucun N ne le fait : 0 reste et la limite aussi. Sur une **très grosse machine** (beaucoup de cœurs, plusieurs domaines de
     cache), la règle ne change pas : la boucle n'a pas de mémoire, elle ne mesure que la vitesse du cœur
     qui la fait. **La remesure de A5 fait jouer la sonde elle-même** et publie son taux de fausses alertes
     (`P1-lots.md` §1.8).
   - **Bridé dès le lancement : une limite écrite.** La référence étant prise bridée, la vitesse seule ne
     voit rien. Le **second indice** est la classe relue du **thread principal** au démarrage (« utility »
     sous `-c utility`) : elle fait passer `cpu.throttled` à vrai d'emblée.
   - **Bridage léger posé après le lancement** : la classe du thread principal **se relit à chaque sonde,
     sur le thread principal lui-même** (une relecture coûte 0,035 µs au p50 et 0,036 µs au p99, partie E,
     machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`). La sonde poste cette relecture dans la boîte de réception du thread principal (un
     thread attaché, §3.11) ; il la fait **à son point de service**, celui de la façade ou de l'hôte, au
     rythme de la sonde, **jamais pendant une exécution ouverte**. Là où le thread principal n'a **aucun
     point sûr** (il n'est pas attaché, ou il appartient à une boucle qui n'est pas la nôtre : la page du
     navigateur, la boucle de Trillion3D au chemin 1 de l'export web, une boucle d'interface du système), la
     relecture ne se fait pas : un bridage léger posé après le lancement **n'est pas vu**, c'est une limite,
     écrite dans le tableau ci-dessous et dite par `task.topology.get` (`main_thread_reread: unavailable`).
     Tests `main_thread_class_reread_at_probe_rhythm` (L2) et `no_main_thread_service_point_reported` (L5). Sous `-b`, où le thread
     principal se relit « interactive », un lancement bridé n'est **pas détecté** tant que le plafond ne
     se lève pas : c'est la limite, dite par `task.topology.get`. Test
     `throttled_from_start_seen_by_main_thread_class` (L1).
   - **Éteinte, elle ne coûte rien** (DEC-101) : `task.throttle.probe` (`auto`, `off`) ; `off`, et aussi
     `task.topology.reread_interval_ms` = 0, n'exécute ni la boucle ni la lecture de l'horloge, et le fait
     est absent. Test `throttle_probe_off_costs_nothing` (L2).
   - **Qui fournit le fait, et comment il arrive au registre** : `t3dd_tasks` (`ordonnanceur-L2`), là où sont
     l'hystérésis et les confirmations, tient l'état de la sonde dans une valeur atomique (vrai, faux ou
     absent, avec le rapport et l'âge) ; `t3dd_tasks` ne dépend pas de `t3dd_settings` à ce lot. La façade
     (`core-L7`) inscrit au démarrage un fournisseur de fait qui lit cette valeur au point de service et
     n'écrit le fait `cpu.throttled` dans le registre des réglages que quand il change ; c'est un **fait
     dérivé** au sens de `reglages.md` (il lit les réglages `task.throttle.*`). Les sujets
     `task.throttled` et `task.unthrottled`, le rapport et l'âge dans `task.topology.get` sont à L5. En P1,
     le moteur le dit et ne réduit pas ses workers ; une réaction se décidera sur mesure.
   - **Par plateforme** (DEC-142, DEC-148) :

   | Plateforme | Ce qui bride | Ce qui se lit, par quel chemin | Repli | État |
   |------------|--------------|--------------------------------|-------|------|
   | macOS | plafond de classe du processus (`taskpolicy`, lancement en arrière-plan), mode basse consommation, chaleur | la sonde, avec le rapport entre niveaux mesuré au démarrage (`cpu.level_ratio`, capacité des niveaux non donnée ; non mesuré : sonde bloquée, raison `level_ratio_unmeasured`, sauf rapport posé par le projet) ; la classe du thread principal relue à chaque sonde à son point de service ; `NSProcessInfo` (§3.23 point 5) | la sonde seule | mesuré (A5) ; lancement sous `-b` non détecté (limite) ; `-b` posé après le départ non détecté de façon sûre (limite ; troisième indice `task.throttle.confined_probes` écrit, coupé, TM-4) ; sans point de service sur le thread principal, bridage léger après le lancement non vu (limite) |
   | iOS, iPadOS | chaleur, économiseur d'énergie, application en arrière-plan | `NSProcessInfo.thermalState` et `isLowPowerModeEnabled` ; la sonde, avec le rapport entre niveaux mesuré au démarrage (`cpu.level_ratio`, capacité des niveaux non donnée ; non mesuré : sonde bloquée, raison `level_ratio_unmeasured`, sauf rapport posé par le projet) ; la classe du thread principal relue s'il est attaché, sinon pas (limite : bridage léger après le lancement non vu) | la sonde | conçu, non mesuré |
   | Windows | EcoQoS (bridage d'énergie d'un processus), plafond de taux processeur d'un objet de tâche | la sonde ; ce que le processus a demandé lui-même : **à instruire en P2 selon DEC-083** (une interface sûre cherchée d'abord) ; ce que le système impose seul ne se lit que par la sonde | la sonde | conçu, non mesuré |
   | Linux | quota d'un groupe de contrôle (`cpu.max`), fréquence | le fait `cpu.quota` (§3.3) dit le quota ; **la sonde ne le voit pas** : un quota coupe le processus par périodes (100 ms par défaut), une boucle courte passe entre deux coupures ; la sonde voit la fréquence | `cpu.quota` pour le quota, la sonde pour le reste | conçu, non mesuré |
   | Android | chaleur, économiseur d'énergie | l'état thermique (§3.23 point 5) et le mode d'économie ; la sonde | la sonde | conçu, non mesuré (P7) |
   | Xbox, PlayStation | le kit | le kit | la sonde | non vérifié |
   | navigateur (chemin 2 de l'export web) | la page en arrière-plan, l'économiseur | le thread principal est celui de la page, sans point de service à nous : pas de relecture de classe (limite) ; l'horloge de la page est trop grossière (de quelques à une centaine de microsecondes, selon le navigateur et l'isolation) : la boucle devrait durer plus que son plafond déclaré ; **la sonde y est bloquée, et c'est dit** (`task.topology.get`) | aucune | bloqué, visible |

   - **Coût** : une boucle d'au moins cent fois la résolution de l'horloge et au plus le plafond déclaré,
     arrêtée sous bridage dès le seuil franchi, au plus une fois par intervalle de relecture, sur un
     worker qui allait dormir ; rien chez le conducteur ; rien dans une frame ; rien quand elle est éteinte.
   Tests : `throttle_probe_detects_injected_slowdown`, `throttled_from_start_seen_by_main_thread_class`,
   `probe_length_follows_clock_resolution`, `probe_loop_stops_at_threshold` (L1, sur une horloge et des
   classes d'essai) ; `throttle_probe_never_runs_in_flight`, `stale_probe_makes_fact_absent`,
   `throttle_probe_off_costs_nothing`, `throttle_hysteresis_needs_consecutive_probes` (L2) ;
   `main_thread_class_reread_at_probe_rhythm` (L2) ; `release_not_below_slowdown_refused`, `topology_get_reports_probe_age` et `no_main_thread_service_point_reported` (L5) ;
   `conductor_never_runs_the_probe` (`frame-L2`) ; préparation de la validation (2026-11-19) :
   `level_ratio_drops_interrupted_loops`, `level_ratio_absent_without_participant_at_least_durations`,
   `level_ratio_cut_in_as_many_groups_as_levels`, `level_ratio_one_participant_per_core` (L1, sur des
   durées et des topologies d'essai) ; `confined_probes_off_by_default`,
   `confined_probes_flag_when_no_probe_comes_back_fast` (L2).
4. **Le réveil (Q-S3).** Budget du réveilleur **manqué** : `park`/`unpark` coûte au réveilleur de **6,96 à
   83,8 µs** au p99, pour 5 µs, sans allocation. Budget de latence **manqué** aussi : 660 µs au p99 pour un
   réveil après 50 µs de sommeil, pour 50 µs. **Aucun dossier d'`unsafe` (DEC-083) n'est ouvert avant la
   remesure de la partie B au calme**. **À trancher par la mesure (TM-5, §13 ; l'ancienne question 6)** :
   *défaut pris en attendant* : `park`/`unpark` de la bibliothèque standard (sûr, sans allocation),
   derrière la primitive de sommeil de `t3dd_tasks` (`src/sleep.rs`, L2), seule à la connaître ; *bancs* :
   la remesure de la partie B au calme (commande 6), puis, si le budget reste manqué, `atomic-wait`
   (interface sûre) mesurée contre `park` dans `bench/ordonnanceur` (L6) ; *règle* : les budgets
   absolus de 5 µs (réveilleur, p99) et de 50 µs (latence, p99) ; entre deux primitives sûres, la plus
   rapide au-delà du bruit (DEC-130) ; un dossier d'`unsafe` seulement si aucune primitive sûre ne
   tient le budget (DEC-083, DEC-086), et il revient alors au mainteneur avec la mesure. Le plafond de rotation reste à
   **1/256** de la période : 32,55 µs, contre un p99 de 29,38 µs pour le réveil d'une frame à la suivante
   (après 1 ms de sommeil), soit une marge de 3,2 µs. `task.spin_before_sleep_ratio.service` vaut **0**
   (latence p50 du service au pire 13,1 µs, sous 1 ms). `task.wake_policy` reste **en chaîne**, par le
   repli : 20,5 µs contre 16,3 µs, dans le bruit (15,9 µs).
5. **L'étalonnage de la rotation (B4, Q-S9).** Gardé par le repli du bruit, mais il mesure **1,17 µs** (un
   aller et retour à chaud) là où la partie B mesure **7,5 µs** pour le réveil d'un thread qui vient de
   s'endormir, et **0 %** des démarrages tombent à ± 30 % de B1. **Amendement du banc, fait dans un lot**
   (`ordonnanceur-L6`, partie « étalonnage » de `bench/ordonnanceur`) : l'étalonnage actuel face à un
   étalonnage qui mesure **un réveil après un court sommeil** (50 µs, la référence de B4). **Règle, selon
   DEC-130** : la méthode **la plus proche de B1 au-delà du bruit** l'emporte, quelle que soit l'avance ;
   dans le bruit, l'étalonnage actuel reste (le repli). Seule la borne de **20 ms** de durée de
   l'étalonnage reste un budget absolu. **À trancher par la mesure (TM-6, §13)** : *défaut* l'étalonnage
   actuel (allers et retours à chaud, `task.spin_calibration.*`) ; *bancs* : la remesure de B4 au calme
   (commande 6), puis la partie « étalonnage » de `bench/ordonnanceur` (L6) ; *règle* : ci-dessus. La
   méthode est cachée derrière l'étalonnage de L2 : en changer ne touche que lui.
6. **Les files (Q-S5).** **Confirmées, chiffres à l'appui** : la file qui grandit alloue en régime établi
   (C1 : 6,0 et 19,8 allocations par frame à n = 200 et 1 000 ; C2 : 15,9 à 27,7 pour 1 000), donc la file
   fixe et la file globale bornée à nous restent (§3.6, §10). **C3 manque le budget de 20 µs (278,5 µs)** au
   p99,9 à 12 producteurs, avec 20 threads pour 12 processeurs. **Écart à la règle de ce design** (§12,
   ligne C : « moins de producteurs la partagent ») : elle est déclenchée et **pas appliquée**, parce que la
   série mettait plus de threads que de processeurs sous une charge étrangère ; la règle reste
   **candidate**. **La remesure au calme garde la série actuelle et en ajoute une** où producteurs et
   consommateurs ensemble ne dépassent pas le nombre de processeurs ; la règle s'applique si cette
   seconde série manque aussi le budget. **À trancher par la mesure (TM-7, §13)** : *défaut* une file
   globale par bande, partagée par tous les producteurs (§3.6) ; *banc* : la partie C
   remesurée au calme (commande 6), les deux séries ; *règle* : le budget absolu de 20 µs au p99,9 ; si la
   seconde série le manque aussi, moins de producteurs par file. Le partage des files globales vit dans
   `src/queue/**` (L2) : le changer ne touche pas l'API.
7. **La barre des bibliothèques (Q-S6, partie D).** Chiffrée (§10, §12) : **`rayon-core` avec `join`,
   0 allocation, 79,8 % (D1) et 82,4 % (D2) d'efficacité à 8 threads** ; l'allocation qu'on prêtait à
   `rayon-core` vient de `scope` (200 allocations par frame), pas de `join` ; `chili` alloue de 4,3 à 75,7
   fois par frame et fixe la barre des petites tâches. **Le choix entre une bibliothèque et notre boucle
   attend `bench/ordonnanceur`**, comme prévu (DEC-102). **À trancher par la mesure (TM-8, §13 ;
   l'ancienne question 5)** : *défaut pris en attendant* : **notre boucle**, celle de ce design, codée
   par les lots L2 à L4 ; *banc* : `bench/ordonnanceur` (L6), notre boucle face à la barre de D
   (`rayon-core` `join`, `chili`, et `forte`, `bevy_tasks` quand D2nd est mesuré) dans le même harnais ;
   *règle* : DEC-130, la plus rapide au-delà du bruit au p50 et au p99, sans allocation dans la frame ;
   dans le bruit, notre boucle reste. **Ce qui reste derrière l'interface** pour qu'un changement ne
   touche pas le reste : tout ce qui est public dans §4 (`Scheduler`, graphes, `FrameTask`,
   `ExclusiveTask`, `WorkerLocal`, `BlockOutput`, voies, minuteurs, `JobRunner`) ne nomme aucun type
   d'une bibliothèque de tâches (DEC-102) ; seule la boucle des participants (`src/participant/**`,
   `src/queue/**`, `src/sleep.rs`) changerait, et les bandes, les deux familles, l'arène prêtée et le
   sommeil sans verrou qu'une bibliothèque n'a pas restent à nous (§10).
8. **La relecture de la topologie (Q-S7)** : `task.topology.reread_interval_ms` = **2 000 ms**, la
   relecture complète coûtant 2,96 µs au p99.
9. **Le mode basse consommation (E2).** Il ne change pas le nombre de cœurs (12, 8, 4 des deux côtés), mais
   les cœurs performance ralentissent d'environ **16,5 %** (420,2 M contre 503,2 M). L'effet n'est pas
   isolé : E2 tournait sur batterie ; **E2 se remesure sur secteur** (commande 8 de la série de nuit ;
   depuis DEC-223, après la validation, et non plus avant la porte). La relecture garde
   l'état thermique (§3.23, point 5) ; l'hystérésis et le facteur de la sonde (point 3) ne prennent pas ce
   ralentissement pour un bridage. **À trancher par la mesure (TM-9, §13)** : *défaut* : le mode basse
   consommation ne change pas les nombres de workers (les cœurs disponibles ne changent pas) ; la sonde
   ne le prend pas pour un bridage ; *banc* : E2 sur secteur (commande 8) ; *règle* : si les cœurs
   disponibles changent, la règle de §3.3 les suit déjà (fait relu) ; si la sonde y lève des fausses
   alertes, TM-3 relève la marge.
10. **La seconde passe est écrite, pas mesurée** : `forte`, `bevy_tasks` (D2nd), C4 et C5 sont dans le
    banc depuis sa seconde passe (`74d5c95`) ; la file à blocs n'a pas de forme publiée et admissible, et
    attend `bench/ordonnanceur`. T-NON-11 reste **ni confirmé ni infirmé**. **À trancher par la mesure
    (TM-10, §13)** : *défaut* : Chase–Lev à plage coupée pour les files locales, file fixe et file globale
    bornée à nous (§3.6) ; *banc* : la seconde passe de `prep-ordonnanceur` (C4, C5, D2nd), de la série
    de nuit ; *règle* : DEC-130 ; dans le bruit sur la charge réelle, Chase–Lev reste.
11. **Le poids (Q-S8, partie F)** : +0,18 s au build à froid (5,86 contre 5,68 s), +50 784 octets : dans
    le bruit, sous les 3 s ; rien à signaler au rapport de P1.

## 4. API publique

Esquisses. Les seuls génériques publics sont des conteneurs (`WorkerLocal<T>`,
`BlockOutput<T>` : la justification de `core.md` §4 vaut ici) et les petites méthodes qui
délèguent. Les frontières entre crates passent par des objets-traits (`FrameTask`,
`ExclusiveTask`, `RunInput`, `CompletionPort`) et des types concrets.

```rust
// t3dd_topology
pub struct CpuTopology { /* levels, permitted units, quota, line_bytes, page_bytes, source */ }
pub enum TopologySource { Read, Given }                                      // Given: setting.facts_override, --fact, setting.fact.simulate
pub struct CoreLevel { pub rank: u8, pub label: LevelLabel, pub capacity: Option<f32>,
                       pub cores_permitted: u16, pub cores_max: u16, pub threads_per_core: u8,
                       pub cores_per_l2: u16, pub l1d_bytes: u32, pub l2_bytes: u64 }
pub fn read_topology(line_bytes: u32, page_bytes: u32) -> Result<CpuTopology, TopologyError>; // never in a frame
impl CpuTopology { pub fn from_description(d: &TopologyDescription) -> Result<Self, TopologyError>; }
pub struct WorkerRules { /* the rule constants of §3.3; a test may pass other values to explore a rule change */ }
pub struct WorkerPlan { pub frame: u32, pub service: u32, pub blocking: u32, pub oversubscribed: bool }
pub fn plan_workers(topology: &CpuTopology, occupying: u32, rules: &WorkerRules) -> WorkerPlan; // pure
pub struct EnergyState { pub low_power: Option<bool>, pub thermal: Option<ThermalLevel> }
pub fn read_energy_state() -> EnergyState;
pub enum ThreadClass { Critical, Prompt, Standard, Economy, Idle, FixedRealtime, RealtimeAudio }   // RealtimeAudio: second pass, refused everywhere in P1 (§3.23)
pub struct ClassReport { pub requested: ThreadClass, pub read_back: ReadBack, pub mechanism: ClassMechanism }
pub enum ReadBack { Exact(ThreadClass), Differs(ThreadClass), NotReadable }
pub fn apply_class_to_current_thread(class: ThreadClass) -> Result<ClassReport, TopologyError>;
pub fn current_thread_class() -> ReadBack;

// t3dd_tasks
pub enum Band { Urgent, Frame, Service, Deferred }
pub enum Family { Frame, Service }
pub enum CoreOccupancy { DuringFrame, Sleeping }                            // §3.19
pub struct SchedulerConfig { /* resolved task.* settings, built by the façade (reglages.md) */ }
pub struct Scheduler; // owns the participants; created by the façade (core.md)
impl Scheduler {
    pub fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Result<Scheduler, TaskError>;
    pub fn apply(&self, config: &SchedulerConfig, topology: &CpuTopology) -> Result<ApplyReport, TaskError>; // §3.15, from settings_changed
    pub fn set_target_frame_period(&self, period: Nanos);                    // from the conductor (frame.md §3.5): budgets are fractions of it
    pub fn worker_counts(&self) -> WorkerCounts;                             // applied numbers; task.workers.changed when they change
    pub fn register_port(&self, port: Arc<dyn CompletionPort>) -> Result<PortId, TaskError>;  // once, off-frame (§3.8)
    pub fn unregister_port(&self, port: PortId) -> Result<(), TaskError>;    // no run in flight on it
    pub fn reserve_graph_slot(&self) -> Result<GraphSlot, TaskError>;        // may grow the table by a segment: off-frame (§3.7)
    pub fn release_graph_slot(&self, slot: GraphSlot) -> Result<(), TaskError>; // a removed track's graphs; generation bumped
    pub fn compile_graph(&self, spec: GraphSpec) -> Result<CompiledGraph, GraphError>;      // time 1: background work, no world; allocates
    pub fn install_graph(&self, slot: GraphSlot, graph: BoundGraph) -> Result<(), TaskError>; // time 3: step graph by node S6; service graph by the conductor, between two lots of the track
    pub fn attach_current_thread(&self, role: AttachedRole, occupancy: CoreOccupancy) -> Result<AttachedThread, TaskError>; // refused at once from a task (task.wait_inside_task) or on a worker outside a task (task.wait_on_worker): amendment 32
    pub fn spawn_dedicated(&self, spec: DedicatedSpec,
                           body: Box<dyn FnOnce(&DedicatedContext) + Send>) -> Result<DedicatedThread, TaskError>;
    pub fn spawn_fixed(&self, kind: &'static TaskKind, payload: TaskPayload, band: Band) -> Result<(), TaskError>;
    pub fn spawn_boxed(&self, band: Band, traits: TaskTraits,
                       body: Box<dyn FnOnce(&TaskContext<'_>) + Send>) -> Result<TaskHandle, TaskError>; // off-frame only
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError>;
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError>;
    pub fn signal_milestone(&self, milestone: MilestoneRef);
    pub fn job_runner(&self) -> JobRunner;                                   // implements commandes.md's BackgroundRunner
    pub fn status(&self) -> SchedulerStatus;                                 // read by task.* commands, never in a frame
    pub fn stop(self) -> StopReport;                                     // also the drop of the last Arc; from a task or a worker it waits for no worker (amendment 34)
    pub fn stop_here(&self) -> StopReport;                               // the host's stop, whatever other handles live; waits as stop does (amendment 34 point 20)
}
pub struct AttachedThread; // !Send: belongs to the thread that attached
impl AttachedThread {
    /// frame.md's lots (step or service): the input is moved in, without allocation, and comes back
    /// through the registered port with the report, whatever happens (end, early end, fault).
    /// Posts one start task; evaluates no plan, runs nothing.
    pub fn run_graph_owned(&mut self, slot: GraphSlot, band: Band, version_base: VersionBase,
                           input: Box<dyn RunInput>, port: PortId) -> Result<RunTicket, RunRefused>;
    pub fn run_graph(&mut self, slot: GraphSlot, band: Band, version_base: VersionBase) -> Result<RunTicket, TaskError>;
    pub fn run_graph_after(&mut self, slot: GraphSlot, band: Band, after: RunTicket) -> Result<RunTicket, TaskError>;
    pub fn wait(&mut self, ticket: RunTicket) -> Result<WaitReport, TaskError>; // cooperative for a Participant
    pub fn is_done(&self, ticket: RunTicket) -> bool;
    pub fn pump(&mut self, budget: NanoDuration) -> Result<PumpReport, TaskError>; // tasks bound to this thread; task.wait_inside_task from a task (amendment 34 point 24)
    pub fn prewake(&self, family: Family, count: u32);
}
pub struct RunRefused { pub error: TaskError, pub input: Box<dyn RunInput> } // queue full, unknown port...: the input comes back; retry next cycle
pub struct VersionBase(pub u64);                                            // the track's; advanced by the node count at each re-arm
pub struct PortId(u16);
pub struct WorkerCounts { pub frame: u32, pub service: u32, pub blocking_allowed: u32 }
pub trait FrameTask: Send + Sync + 'static {                                // holds what it reaches since it was built
    fn plan(&self, input: &PlanInput) -> WorkPlan;                          // blocks this run; 0 = nothing to do
    fn run(&self, ctx: &TaskContext<'_>, blocks: core::ops::Range<u32>) -> Result<(), TaskFault>;
    fn finish(&self) {}                                                     // once per execution, by the worker of the last batch
    fn bind(&mut self, binding: &mut dyn core::any::Any) -> Result<(), BindError> { let _ = binding; Ok(()) } // time 2; default: needs nothing
}
pub struct CompiledGraph { /* Arc<GraphBody>, made at compile time (background work) and held alone until installed; nodes with an empty place for their storage share */ }
impl CompiledGraph {
    /// Time 2, in the service lot, out of a step: Arc::get_mut on the body (sole owner), then bind on every node, in rank order; no allocation.
    pub fn bind(self, binding: &mut dyn core::any::Any) -> Result<BoundGraph, BindRefused>;
}
pub struct BoundGraph { /* the same Arc<GraphBody>; the only thing install_graph accepts, which moves the Arc into the slot: a pointer swap, no allocation */ }
pub struct BindRefused { pub node: &'static str, pub error: BindError, pub graph: CompiledGraph } // retry at the next service
pub struct BindError { pub code: ErrorCode }
pub struct WorkPlan { pub blocks: u32, pub rows: Option<u32> }              // rows: occupied rows, optional (ecs.md §3.9)
pub enum ExclusiveOutcome { Continue, RepeatStep, Finish, EndRun }          // RepeatStep, Finish: final node only; EndRun: any exclusive node
pub trait ExclusiveTask: Send + Sync + 'static {
    fn run(&self, ctx: &TaskContext<'_>, input: &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>;
    fn bind(&mut self, binding: &mut dyn core::any::Any) -> Result<(), BindError> { let _ = binding; Ok(()) }
}
pub struct GraphSpec { pub nodes: Vec<NodeSpec> }
pub struct NodeSpec { pub name: &'static str, pub module: ModuleName, pub band: Band, pub affinity: Option<AttachedId>,
                      pub access: AccessSet, pub order: Vec<OrderConstraint>, pub kind: NodeKind,
                      pub presence: Option<ModulePresence> }   // None: an engine-core node; Some: read before the plan
#[derive(Clone)] pub struct ModulePresence { /* shared AtomicBool: infrastructure, not game data */ }
impl ModulePresence {
    pub fn new_absent() -> Self;          // by the module host, once per module, at declare
    pub fn set_present(&self);            // node S3, after the module's install succeeded
    pub fn set_absent(&self);             // node S3, at the start of the module's stop
    pub fn is_present(&self) -> bool;     // read by the worker before a node's plan: one relaxed load
}
pub enum NodeKind { Parallel(Box<dyn FrameTask>), Exclusive(Box<dyn ExclusiveTask>), Milestone }
pub struct AccessSet { /* reads, writes: BitSet of AccessKey (the world's keys, ecs.md §3.4) */ }
pub struct NodeRank(pub u32);                                               // stable while the spec is unchanged
pub struct TaskContext<'t> { /* participant, band, version base, node rank, graph version, scratch, cancel flag, step budget */ }
impl<'t> TaskContext<'t> {
    pub fn scratch(&self) -> &TaskScratch<'t>;                              // core.md §6.1, level (a)
    pub fn participant(&self) -> ParticipantIndex;
    pub fn node_rank(&self) -> NodeRank;
    pub fn version(&self) -> u64;                                           // version base of the step + node rank
    pub fn spawn_child(&self, kind: &'static TaskKind, payload: TaskPayload) -> Result<(), TaskError>; // counted in the node
    pub fn is_cancelled(&self) -> bool;
    pub fn should_yield(&self) -> bool;
    pub fn publish_progress(&self, ratio: f32, step: &'static str);
}
pub struct TaskKind { pub name: &'static str, pub run: fn(&TaskContext<'_>, TaskPayload) }
pub struct TaskPayload(pub [u64; 4]);
pub struct WorkerLocal<T> { /* one CacheAligned cell per POSSIBLE participant: task.max_participants
                                + task.attached_participants_max, made at creation; workers added
                                at run time (§3.15) stay under it, so it never grows; exact integer
                                reductions only (§3.18) */ }
impl<T: Send> WorkerLocal<T> {
    pub fn new(scheduler: &Scheduler, make: impl FnMut() -> T) -> Self;
    pub fn with_mut<R>(&self, ctx: &TaskContext<'_>, f: impl FnOnce(&mut T) -> R) -> R; // own cell: never contended
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T>;              // reduction, exclusive
}
pub struct BlockOutput<T> { /* one cell per block of the plan, read back in block order (§3.18) */ }
impl<T: Send> BlockOutput<T> {
    pub fn with_capacity(cases: u32, make: impl FnMut() -> T) -> Self;     // anyone, off-frame (a node, or the world in its shared storage)
    pub fn begin(&self, cases: u32) -> Result<(), OutputError>;            // at a barrier; NeedsGrowth, or task.output_busy
    pub fn grow(&mut self, cases: u32, make: impl FnMut() -> T);           // allocation, counted out of steady state
    pub fn room(&self) -> usize;   // the bytes its cases hold, each alone on its line: what its owner counts its memory by (frame.md amendment 21 point 12 (c))
    pub fn write<R>(&self, block: u32, f: impl FnOnce(&mut T) -> R) -> Result<R, OutputError>;
    pub fn read_in_order(&self) -> impl Iterator<Item = BlockCase<'_, T>>;
}
pub struct RunTicket { /* slot + generation */ }
pub enum AttachedRole { Conductor, Main, Participant(&'static str) }
pub trait RunInput: Send + 'static { fn as_any_mut(&mut self) -> &mut dyn core::any::Any; }
pub trait CompletionPort: Send + Sync { fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome); }
pub struct RunReport { /* fixed size, reused: nodes run and skipped, steps, batches, overruns, version_base_end, per-node times if enabled */ }
pub enum RunOutcome { Done, Ended { node: &'static str, steps_completed: u32 }, Failed { node: &'static str, origin: NodeOrigin, code: ErrorCode } } // origin: amendment 34 point 25
// third pass (DEC-204, §3.24): a system lot that panics returns Panicked; its node is suspended from the next step
pub enum LotOutcome { Done, Panicked }
// third pass (DEC-211, DEC-215, §3.24 point 6): threads come from a provider chosen once by the facade
pub trait ThreadProvider: Send + Sync {
    fn spawn(&self, name: &str, body: Box<dyn FnOnce() + Send>) -> Result<(), TaskError>;   // NativeThreads: std::thread; NoThreads: refused
    fn max_threads(&self) -> u32;  fn caller_may_block(&self) -> bool;  // false on the browser main thread: no blocking wait ever
}
pub struct NativeThreads;  pub struct NoThreads;
pub enum PanicPolicy { Suspend, Stop }                                 // task.panic.on_system
pub struct SuspendedSystem { pub node: NodeId, pub module: ModuleName, pub step: TickIndex }   // listed by task.status; task.system.resume
pub struct TaskTraits { pub blocking: bool, pub family: Option<Family> }  // family: Some(Frame) = taken only by frame workers, between runs (§3.13)
pub struct DedicatedSpec { pub name: &'static str, pub class: ThreadClass, pub stack_bytes: usize, pub occupancy: CoreOccupancy }
// second pass (§3.23)
pub enum DedicatedRole { Service, Peripheral { clock: bool } }               // DedicatedSpec gains `role`
pub struct CacheDomain { pub units: UnitSet, pub last_level_bytes: Option<u64>, pub memory_node: u16 }  // CpuTopology gains `domains`, `memory_nodes`
pub enum CapacitySource { Capacity, MaxFrequency, CoreType, NamesOnly }   // which link of the Linux fallback chain served
pub trait PerfHintSink: Send {                                              // empty by default (NoPerfHint); Android in P2/P7
    fn open(&mut self, threads: &[OsThreadId], target_ns: u64) -> PerfHintState;
    fn report_actual(&mut self, work_ns: u64);  fn set_target(&mut self, target_ns: u64);  fn close(&mut self);
}
pub enum Determinism { Required, Free }                                    // NodeSpec and JobSpec gain `determinism`, `gpu_variant: Option<GpuVariantId>`
pub struct GpuVariantId(pub u32);                                          // declared, never chosen in P1 (DEC-173)
// TimerSpec gains `tolerance_ns: Option<u64>` (default: task.timer.tolerance_fraction of its period)
// third pass (§3.25 point 3): the speed probe, run by a frame worker about to sleep, never by the conductor
pub fn run_probe_loop(iterations: u32, clock: &MonotonicClock) -> Nanos;  // L1: fixed integer loop, no memory
pub struct SpeedProbe { pub ratio_to_reference: f32, pub throttled: bool, pub age: Nanos }   // fact cpu.throttled; task.throttled / task.unthrottled; age in task.topology.get
// L2: the worker runs it before sleeping, outside any lot, only when nothing is in flight (or past task.throttle.max_probe_age_ms)
// AttachedThread gains `set_timer_slack(&self, ns: Option<NonZeroU64>) -> Result<(), TaskError>`: Linux by rustix, elsewhere `task.unsupported_on_platform` (frame.md §3.16)
pub enum JobStep { Done, Continue }
pub trait JobTask: Send + 'static { fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep; } // resumable; owns its buffers (§3.13)
pub struct JobHandle; impl JobHandle { pub fn cancel(&self); }             // flag read between two steps
```

Codes d'erreur (domaine `task`, liste fermée, `commandes.md` §3.5.3) : `task.pool_full`,
`task.inbox_full`, `task.lane_full`, `task.graph_busy`, `task.graph_cycle`,
`task.graph_band_inversion`, `task.graph_exclusive_unordered`, `task.unknown_graph`,
`task.too_many_graphs`, `task.wait_inside_task`, `task.wait_on_worker`,
`task.access_conflict`, `task.input_busy`, `task.blocking_in_frame_band`,
`task.blocking_on_frame_worker`, `task.repeat_not_final`, `task.unknown_port`,
`task.output_busy`, `task.queue_full`, `task.inbox_too_small`, `task.port_table_full`,
`task.bind_failed`, `task.node_unbound`,
`task.class_refused`, `task.thread_spawn_failed`, `task.too_many_threads`,
`task.timer_table_full`, `task.topology_invalid`, `task.stopping` ; complétée le 2026-11-19 des
codes que les passes suivantes ont introduits sans les y inscrire : `task.blocking_without_worker`
(§3.24 point 6), `task.unsupported_on_platform` (§4, `set_timer_slack`),
`task.gpu_variant_on_deterministic_node` (§3.23) et `task.system_not_suspended` (§9,
`task.system.resume`) ; et, par l'amendement 34, `task.task_panicked` (la tâche de la réserve
attendue a paniqué) et `task.outcome_lost` (elle a fini, mais son issue n'est plus gardée : une
tâche plus récente de la même place a paniqué avant la lecture) ; et `task.job_panicked` (le pas
d'un travail par étapes a paniqué : l'état du travail le porte ; accordé par l'amendement 34
point 27).

## 5. Modèle d'exécution

**Les threads du moteur**, par la règle de §3.3 (P1, exemple sans fenêtre). Entre
parenthèses : ce que la règle donne sur la machine de mesure, puis sur un PC de 16 cœurs
d'un seul niveau, à titre d'exemple.

| Thread | Combien | Classe | Ce qu'il fait | Au repos |
|--------|:---:|--------|---------------|----------|
| conducteur de frame (attaché, rôle `Conductor`, `CoreOccupancy::Sleeping` ; en P1 le thread principal de l'exemple, `frame.md` §3.5) | 1 | `Critical` | décide ; soumet les lots de pas et de service (une tâche de départ chacun), donne la période d'image visée, reçoit l'entrée par son port ; n'évalue aucun plan, n'exécute aucune tâche | dort dans son propre réveil (`frame.md`) |
| workers de frame | `f` de la règle (8 ; 15) | `Critical` | bandes `Urgent` et `Frame` ; pas de fond entre deux étapes (§3.13) | `park` sans échéance |
| workers de service | `s` de la règle (4 ; 1) | `Economy` sur une machine à plusieurs niveaux, `Standard` sur un seul (§3.4) | bandes `Service` et `Deferred`, minuteurs ; aident la frame quand leurs cœurs sont rapides (§3.6) | `park` ; avec échéance pour le gardien du temps seulement si un minuteur est armé |
| point d'entrée `link` (dédiés, `Sleeping`) | selon la forme retenue par `commandes.md` | `Economy` | sockets | attente du système |
| client du profileur | ses threads | — | build instrumenté seulement (DEC-093) | — |

En P2, le thread principal (boucle d'événements) s'attache en rôle `Main` ; le thread de
soumission au GPU se déclare `DuringFrame` et la règle retire un worker de frame (§3.19) ;
si le conducteur passe sur un thread à lui, ce thread est créé par `spawn_dedicated` puis
s'attache en rôle `Conductor` (P2 décide ; `frame.md` §3.5 recommande le thread dédié,
déclaré `Sleeping`).

**Place dans le pipelining (D3).** La simulation N+1 et la préparation du rendu N sont
deux graphes qui peuvent tourner **en même temps** sur les mêmes workers, chacun dans sa
bande et avec sa propre entrée ; un lot de n pas réarme son graphe sans repasser par le
conducteur (§3.7) ; `run_graph_after` enchaîne deux étapes sans attente. Le GPU N−1 n'est
pas du travail CPU. Les barrières d'un pas sont les nœuds exclusifs que `frame.md` déclare ;
l'ordonnanceur n'en ajoute aucune.

**Ce que coûte chaque opération.** Les budgets valent **sur la machine de mesure** ; ils
sont confirmés par le banc annoncé `bench/ordonnanceur` après l'implémentation. Sur une
autre machine, le seuil n'est pas un nombre de nanosecondes : c'est la **barre relative** de
`prep-ordonnanceur` D, mesurée sur la même machine (notre ordonnanceur au moins aussi rapide
que la meilleure bibliothèque de tâches, au p50 et au p99, avec zéro allocation), et le zéro
réveil au repos, qui ne dépend d'aucune machine (DEC-105, point 4).

| Opération | Ce qu'elle fait | Budget proposé (machine de mesure) |
|-----------|-----------------|----------------|
| lot pris dans l'emplacement de suite | aucune file ; une lecture atomique (numéro d'étape) ; à la fin, une décrémentation | ≤ 10 ns hors travail |
| poser puis reprendre dans sa file locale | poser : deux lectures, une écriture d'emplacement, une barrière de publication, une écriture ; reprendre : une écriture, une barrière, une lecture (une comparaison-échange seulement pour le dernier élément) | ≤ 15 ns la paire |
| couper une plage | un calcul et une pose de la moitié haute | ≤ 15 ns |
| fin d'un nœud | deux écritures (compteurs remis) ; une décrémentation pour le graphe ; une par suivant | ≤ 10 ns + 3 ns par suivant |
| nœud sans travail (plan = 0) | l'appel du plan par le worker qui le rend prêt, la fin du nœud sur place ; ni file, ni réveil | ≤ 20 ns ; au-delà de `task.inline_plans_max` nœuds prêts d'un coup, les plans se partagent entre participants (§3.7) |
| pas où rien ne change (graphe de `frame.md`, au moins six nœuds exclusifs) | départ, nœuds exclusifs enchaînés sur un même worker par son emplacement de suite, nœuds vides finis sur place, réarmement sur le même worker | un réveil par lot, aucun par pas ; ≤ 25 µs de CPU par pas, tous threads (seuil de `frame.md`) `[à mesurer : bench/ordonnanceur, « pas vide »]` ; à 120 pas par seconde (DEC-116), une piste éveillée qui ne change rien coûte donc jusqu'à 120 réveils et 3 ms de processeur par seconde, le double de 60 : c'est ce que son sommeil (`frame.md` §3.10) évite |
| fin anticipée (`EndRun`) | le nœud remet son compteur ; dépôt dans le port | un dépôt, un `unpark` |
| nœud exclusif | prise et rendu de l'emprunt de l'entrée (deux opérations atomiques) ; la barrière : les participants sans travail s'endorment, puis sont réveillés par les nœuds suivants | surcoût d'une barrière ≤ 5 µs au p50, ≤ 30 µs au p99 `[à mesurer : bench/ordonnanceur, « barrière »]` |
| réarmer le pas suivant | remettre un compteur, avancer la base de versions, traiter la racine sur le même worker | ≤ 1 µs, sans allocation, sans file |
| vol réussi | lectures du masque, barrière, lecture d'emplacement, une comparaison-échange | ≤ 100 ns |
| recherche dans une bande sans travail | une lecture par mot de masque (un mot jusqu'à 64 participants, un de plus par tranche de 64) + une lecture de longueur | ≤ 10 ns par bande jusqu'à 64 participants, plus une lecture par tranche de 64 au-delà |
| réveil d'un worker (côté réveilleur) | barrière, lecture du compteur de chercheurs, lecture et comparaison-échange du masque, `unpark` (un appel au système si le thread dort) | ≤ 5 µs au p99 ; **manqué** : de 6,96 à 83,8 µs au p99 (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, §3.25 point 4). Raccord avec `frame.md` §3.5 (≤ 1 µs, moyenne des 99 % les plus bas, pour le réveil du conducteur) : même appel, `unpark`, deux budgets qui ne lisent pas la même chose — ici la **queue** (p99) du réveil d'un worker, qui retarde le départ d'un lot ; là le **coût ordinaire** (moyenne sans le pour cent le plus lent) du réveil du conducteur par une commande, payé à chaque commande. Les deux se tiennent ensemble ; les deux sont manqués sur la machine de mesure |
| réveil jusqu'à ce que le worker tourne | sémaphore du système | ≤ 50 µs au p99 ; **manqué** : 660 µs au p99 après 50 µs de sommeil (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) |
| attente d'un thread `Participant` | coopérative ; au plus une rotation et un `park` par exécution | aucune si du travail reste |
| fin d'un lot pour le conducteur | l'entrée revient aussitôt par son port (un dépôt dans une file sans verrou), puis son réveil | un `unpark` par lot |
| emprunt d'un bloc (`ecs.md`, forme B) | deux opérations atomiques sur la ligne du bloc ; l'emprunt du magasin, une fois par nœud (défaut de `ecs.md` §3.9) | aucun coût lisible au-delà du bruit (DEC-130 ; le seuil de 1 % est retiré) ; `prep-ecs` Q-ECS10 l'a lu dans le bruit ; `[à mesurer : bench/ordonnanceur, « emprunts »]` |
| participant au repos | rotation bornée, puis `park` | 0 CPU ; réveils = ceux des minuteurs armés (0,1 par seconde dans la composition par défaut, §3.9) |

## 6. Mémoire

| Donnée | Taille | Allocation | Durée |
|--------|--------|------------|-------|
| files locales | 256 × 8 octets par bande, 4 bandes : **8 Kio par participant**, plus deux lignes de 128 octets (sommet, base) par file | démarrage, pour `task.max_participants` | processus |
| files globales | 4 bandes × `task.global_queue_slots` (`auto` : 16 par participant possible, au moins 1 024) × 16 octets : 64 Kio sur une machine de 12 cœurs, 256 Kio à 256 participants | démarrage | processus |
| boîtes de réception | 256 × 16 octets par bande servie et par thread attaché | à l'attache | jusqu'au détachement |
| masques (bandes, dormeurs, chercheurs) | un mot par tranche de 64 participants, chacun sur sa ligne | démarrage | processus |
| compteurs par participant | 2 lignes de 128 octets | démarrage | processus |
| réserve de tâches à charge fixe | `task.fixed_task_slots` (`auto` : 64 par participant possible, au moins 4 096) × 64 octets : 256 Kio sur une machine de 12 cœurs, 1 Mio à 256 participants | démarrage | processus |
| table des graphes | `task.graphs.initial` emplacements, puis des segments de taille double, ajoutés à la compilation | compilation, hors frame | processus |
| `BlockOutput<T>` | une cellule par bloc du plan, capacité gardée | construction du nœud ; croissance à la barrière qui le précède, hors régime établi | vie du nœud |
| graphe compilé | par nœud ~48 octets + 4 octets par arête + compteurs alignés par groupe | compilation, hors frame | jusqu'au remplacement |
| arène par participant | `memory.arena.initial_bytes` de `core.md` (1 Mio proposé) | démarrage | processus |
| pile d'un thread | réglage par rôle (§9) | création du thread, hors frame | vie du thread |

**Budget par frame en régime établi : 0 allocation** dans tout l'ordonnanceur (graphe,
files, réveils, voies, minuteurs, tâches à charge fixe). Les seules allocations sont à la
compilation d'un graphe, à la création d'un thread, à l'ouverture d'une voie, et dans une
tâche en boîte (hors de la frame). **Quand rien ne change** : un graphe dont aucun nœud n'a
de travail ne pose aucune tâche et ne réveille personne ; sans minuteur armé, aucun thread
ne se réveille.

Faux partage : chaque sommet, base, masque, compteur et état de participant est un
`CacheAligned` de `core.md` (128 octets sur la machine de mesure) ; les emplacements des
files sont lus par les voleurs, écrits par le propriétaire : leur partage est celui de
l'algorithme, borné à la ligne de l'emplacement volé.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucune donnée de jeu dans l'ordonnanceur ; une tâche est un indice, jamais un pointeur compté ; les tâches atteignent l'ECS par emprunts vérifiés. Possessions partagées (`Arc`) : une par monde (le stockage, tenu par la valeur `World` et, par une `StorageShare` opaque, par les nœuds de systèmes), une par graphe compilé et une pour l'état de l'ordonnanceur ; ce sont de l'infrastructure, pas des données de jeu (lecture écrite en §3.8, la même que `ecs.md` §3.9) ; leurs comptes ne bougent qu'à la création d'un monde, à la compilation, à l'installation et au retrait d'un graphe, jamais en régime établi. | revue : aucun `Rc`/`Arc` dans une `TaskPayload` ni dans `TaskContext` ; test `graph_count_steady` |
| D2 | oui | Tout le design : workers à vol de travail, graphe par frame dont le parallélisme vient des accès déclarés, priorité commune, aucun thread nommé avec ses files. | C-4 (`bench/ecs-scaling`) ; `bench/ordonnanceur` ; test « urgence d'abord » |
| D3 | oui | Deux graphes (simulation N+1, préparation N) tournent ensemble ; `run_graph_after` enchaîne sans attente ; aucune synchronisation ajoutée. | test : deux exécutions concurrentes, aucune n'attend l'autre hors de ses arêtes ; revue de `frame.md` |
| D4 | oui | Tâches sans allocation, files fixes à toute échelle (plages coupées à la demande), réserve fixe ; entrée déplacée sans allocation ; pas réarmés sans allocation ; arènes de tâche. | **C-2, test bloquant** ; sonde par tâche (§3.17) |
| D5 | non | Sans objet : aucune réflexion ; les noms des nœuds sont des chaînes statiques. | — |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : aucune logique interprétée ; une `TaskKind` est une fonction compilée. | — |
| D10 | non | Sans objet pour l'itération ; le poids des deux dépendances nouvelles sur le build se mesure (D14). | — |
| D11 | non | Sans objet : pas d'éditeur en P1. | — |
| D12 | oui (DEC-136) | Ni position ni transport ici ; les systèmes de réplication seront des nœuds ordinaires ; une rafale de resimulation est une exécution ordinaire, une piste qui prédit a un troisième graphe, les canaux d'un serveur sont des pistes, et les travaux du réseau ont leurs formes (§3.22) : rien n'est greffé après coup | `burst_rearms_and_never_overlaps` ; `bench/ordonnanceur`, partie « canaux » |
| D13 | oui | Aucune I/O sur un worker de frame : une tâche déclarée bloquante est refusée dans les bandes `Urgent` et `Frame` (`task.blocking_in_frame_band`) et ne tourne que sur la famille de service, plafonnée. | test : poser une tâche bloquante en bande `Frame` rend l'erreur ; revue |
| D14 | oui | Deux petites crates, la topologie en couche 0 sans dépendance du moteur hors `t3dd_base` ; aucune API générique entre crates hors `WorkerLocal<T>` ; frontière par objet-trait (`FrameTask`). Le poids de `gdt-cpus` et `objc2-foundation` se mesure. | `prep-ordonnanceur` F ; mesure « socle » de `core.md` |
| D15 | oui | Aucune attente bloquante dans une frame ; inversion de priorité bornée par le budget de lot, chaque dépassement nommé (§3.20) ; pas de fond bornés de même (§3.13) ; réveil d'avance ; rotation étalonnée sur le coût d'un réveil de la machine ; aucune création de thread ni compilation de graphe dans une frame. | `bench/ordonnanceur` : retard d'une tâche urgente, temps de démarrage d'une étape après repos ; C-6 en P2 |
| D16 | oui | Un worker sans travail dort sans échéance ; un nœud sans travail ne pose rien ; aucun minuteur sans tâche ; un module éteint n'a aucun nœud. | test « repos » (composition par défaut : réveils = somme des cadences des minuteurs armés) ; C-5 ; test « module éteint » |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TSK-F1` une allocation par tâche | trois formes de tâches, dont deux sans allocation (§3.5) | C-2, sonde par tâche |
| `TSK-F2` dépendances par pointeurs, listes sous verrou, références comptées | tableaux plats compilés, compteurs atomiques, aucun verrou (§3.7) | revue ; `bench/ordonnanceur` |
| `TSK-F3` threads nommés hors ordonnanceur | threads attachés dans le même ordre de prise (§3.11) | test « urgence d'abord » avec un nœud lié à un thread attaché |
| `TSK-F4` attente sans pompage depuis un thread nommé | l'attente d'un thread attaché vide sa boîte de réception (§3.10) | test : une tâche liée au thread qui attend s'exécute pendant l'attente |
| `TSK-F5` compensation par threads supplémentaires | aucune ; attente coopérative ; attente dans une tâche interdite (§3.10) | test : nombre de threads constant sous charge ; `task.status` |
| `TSK-F6` aucune topologie hétérogène | niveaux lus, deux familles, classes posées et relues (§3.3, §3.4) | `task.topology.get`, test « classe relue » |
| `TSK-F7` plafond de 4 workers sous macOS | aucun plafond ; une règle sur les unités permises, sur toute forme de machine (exemple : 8 et 4 sur la machine de mesure), rejouée en marche (§3.3, §3.15) | test de la règle sur topologies injectées ; `task.topology.get` ; C-4 |
| `TSK-F8` vol linéaire et biaisé, localité avant priorité | masques par bande, départ au hasard, priorité d'abord (§3.6) | `bench/ordonnanceur`, « recherche vide » et « inversion » |
| `TSK-F9` pool à section critique unique | aucune section critique ; files sans verrou | revue |
| `TSK-F10` priorité de thread changée par tâche | jamais ; un travail de fond cède sa place par `should_yield` (§3.13) | revue : aucun appel de classe hors démarrage et repos |
| `TSK-F11` rotation fixe en cycles | rotation bornée en temps, étalonnée au démarrage sur la machine, 0 pour le service sur cœurs lents (§3.9) | `prep-ordonnanceur` B ; test d'étalonnage |
| `TSK-F12` contexte capturé et traçage dès la création | rien capturé ; zones seulement dans le build instrumenté ; durée par nœud coupable (§3.17) | test : sans feature ni réglage, aucune lecture d'horloge par tâche |
| `TSK-F13` aucun héritage de priorité | inversion évitée par construction (Q-6) | `bench/ordonnanceur`, « inversion » |
| `TSK-F14` deux interfaces de lancement aux sémantiques voisines | une interface : trois formes de tâches aux règles écrites (§3.5) | revue |
| `TSK-F15` événement sur condition et mutex | `park`/`unpark` sur sémaphore, sans verrou (§3.9) | `prep-ordonnanceur` B |
| `TSK-F16` sondage déclaré ≠ effectif | aucun sondage ; tout réglage appliqué au démarrage et à chaque changement (§9) | test de couverture de `reglages.md` : valeur déclarée = valeur effective |
| `TSK-F17` files de 1,25 Mo par worker | 8 Kio (§6) | `task.worker.list` |
| `TSK-F18` redémarrage complet pour changer la configuration | workers ajoutés et retirés en marche, y compris quand le matériel disponible change ; classe reposée au repos (§3.4, §3.15) | test : changer `task.frame_workers` pendant 100 frames, aucune frame perdue |
| `TSK-F19` pool de liens jamais rendu, plafonné, fatal | aucune structure à nœuds ; épuisement défini (§3.6) | tests d'épuisement de chaque file |
| `TSK-F20` séquenceur à planification complète par maillon | voie : une tâche de vidage exécute les éléments à la suite (§3.14) | `bench/ordonnanceur`, « voie » |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui (pour l'ordonnanceur) | tout état écrit par un thread et lu par d'autres sur sa ligne de 128 octets (§6) ; le SoA des données : `ecs.md` | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes | MUST | non ici | aucune boucle de calcul dans l'ordonnanceur ; les lots qu'il découpe sont faits pour les boucles SIMD de `t3dd_math` | sans objet |
| `T-CPU-3` mimalloc, arènas, pools | MUST | oui (usage) | arène par participant prêtée à chaque tâche (§3.16) ; réserve fixe de tâches | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | **oui** | niveaux lus, deux familles, classes par rôle posées et relues ; affinité stricte impossible sous macOS : remplacée par la classe (§3.3, §3.4) | mesurable pour la topologie et la relecture ; **adaptée** pour le placement ; mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère, §3.25) |
| `T-CPU-5` files sans verrou, aucun mutex sur le chemin d'une frame | MUST | **oui** | files fixes en Rust sûr, file globale bornée, réveil sans verrou (§3.6, §3.9) | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | non ici | `frame.md` ; l'ordonnanceur exécute les étapes qu'on lui soumet | — |
| `T-CPU-7` grandes pages | SHOULD | non | sans objet ici (`core.md` §6.3) | spécifiée seulement |
| `T-CPU-8` changements d'état différés | SHOULD | non ici | `ecs.md` ; l'ordonnanceur garantit qu'aucun nœud ne tourne pendant leur application (frontière de `frame.md`) | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6 ; tâches bloquantes hors des bandes de frame (D13) ; compilation de graphe hors frame | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9 | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | aucun besoin de fenêtre ; l'exemple `p1-simulation` est sans fenêtre | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | ses commandes entrent dans le test de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; mécanisme : `reglages.md` | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | ses réglages entrent dans le test de `reglages.md` | mesurable |
| `T-NET-1` réseau : rafales de resimulation, plusieurs canaux par processus | SHOULD (P9) | préparé (DEC-136) | §3.22 : rafales comme exécutions ordinaires d'un troisième graphe, une piste par canal | mesurable (partie « canaux » de `bench/ordonnanceur`) |
| `T-CPU-18` cale de conseil de performance (seconde passe) | SHOULD | oui, vide | `PerfHintSink`, appelée avec la période visée et la durée réelle des lots ; Android en P2/P7 (§3.23, point 3) | conçu : B10 sur Android |
| `T-CPU-19` domaines de cache et de mémoire, vol « domaine d'abord » | SHOULD | oui (règle) | domaines et nœuds dans `CpuTopology`, affectation pure, `task.steal.domain_first` (§3.23, point 1) | règle testée sur topologies injectées ; B5 conçu |
| `T-CPU-20` CPU Sets sous Windows, chaîne de capacité sous Linux | SHOULD | en partie | classe d'efficacité lue ; drapeaux d'allocation absents en P1, dits ; chaîne de repli écrite (§3.23, point 2) | test de lecture sur textes d'exemple |
| `T-CPU-22` bancs d'allure élargis (part de l'ordonnanceur) | SHOULD | oui | `bench/ordonnanceur` aux profils 2, 4 et beaucoup de cœurs ; la cadence de 120 reste partout jusqu'au banc d'énergie par image (`frame.md`) | à mesurer |
| `T-CPU-23` fin de nœud pour cœurs inégaux | NICE | oui, à confirmer | `task.tail_fast_only`, retirée si B4 ne la justifie pas (§3.23, point 4) | à mesurer : B4 |
| `T-CPU-17` attente précise propre à chaque plateforme | MUST | oui (pour sa part) | la marge de minuterie du thread du conducteur se pose par `AttachedThread::set_timer_slack` (§3.23, point 5) ; les threads d'aide de `HelperSleepWaiter` se créent par `spawn_dedicated` ; l'attente elle-même : `frame.md` §3.16, point 7 | Linux et Windows conçus |
| `T-PHY-5` parallélisme de la physique par les seules tâches de l'ordonnanceur, groupé par domaine | MUST | oui (le moyen) | lots et vol « domaine d'abord » (§3.23, point 1) ; aucun nombre de cœurs supposé (§3.15) ; la physique s'en sert en P5 | `prep-physique-scaling` (P5) |
| `T-ANI-15` tâche « lot de personnages » avec version GPU déclarée | MUST | oui (la déclaration) | `gpu_variant` et `Determinism` d'un nœud (DEC-173, §3.23, point 10) ; le budget de l'animation : `frame.md` §3.16, point 9 | test de forme ; `prep-anim-budget` (P6b) |
| `T-FILM-1` source d'horloge extérieure | MUST | oui (son thread) | `DedicatedRole::Peripheral { clock }` (§3.23, point 6) ; la source et la boucle : `frame.md` §3.16, point 3 | test |
| `T-CPU-24` minuteurs regroupés, fond qui cède à l'énergie | SHOULD | oui | tolérance par minuteur, marge de minuterie sous Linux, pause de `Deferred` (§3.23, point 5) | test ; banc « repos » |
| `T-WEB-3` fils fournis, zéro fil de travail ; `T-WEB-7` rien ne bloque le fil principal du navigateur (troisième passe, chemins 1 et 2, DEC-211, DEC-215) | MUST | oui | `ThreadProvider` (`NativeThreads`, `NoThreads`, Workers en P8b) ; réglages à 0 (§3.24, point 6) | `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits` |
| `T-NON-63` une attente bloquante sur le fil principal du navigateur (troisième passe) | à ne pas faire | tenu | `caller_may_block` faux : aucune attente bloquante, l'attente coopérative rend « pas encore » (§3.24, point 6) | `caller_that_may_not_block_never_waits` |
| `T-JEU-8` panique attrapée par système, jeu qui continue (troisième passe, DEC-204) | MUST | oui | `catch_unwind` à la frontière de chaque lot de système, nœud suspendu, sujet et commande (§3.24, point 1) ; profil `game-release` : `workspace.md` §15.18 | `panicking_system_is_suspended_others_run` ; `prep-panne-systeme` |
| `T-AUD-3` classe temps réel déclarée par le son, son cœur gardé (troisième passe) | MUST | oui (la place) | `RealtimeAudio` refusée visiblement en P1 (§3.23, point 7) ; aucun worker de frame sur son cœur (§3.24, point 2) ; le dossier d'`unsafe` : P6b | `audio_core_kept_free_of_frame_workers` |
| `T-JEU-17` écriture de sauvegarde en fond, hors du chemin de l'image (troisième passe) | MUST | oui (la règle) | tâche déclarée bloquante, famille de service seulement (§3.24, point 3) ; la photo et le format : `scene.md` | `blocking_write_never_runs_on_a_frame_worker` ; `prep-sauvegarde-fond` |
| `T-EFX-1`, `T-EFX-29` deux versions d'une tâche d'effets, budget à elles (troisième passe) | MUST, SHOULD | oui (la déclaration) | `gpu_variant` avec `Determinism::Free` ; budget de famille de `frame.md` (§3.24, point 5) ; le répartiteur : P2 | `gpu_variant_declared_never_chosen_in_p1` |
| étude de l'éditeur (DEC-207) : interface de l'éditeur sans prendre la frame du jeu ; aucune ligne T-EDI ne vise l'ordonnanceur (troisième passe) | décision (DEC-207) | oui | processus à part, bandes de son propre graphe, `task.editor.class_while_playing` (§3.24, point 4) | `editor_lowers_its_class_while_child_plays` |
| `T-NON-11` ne pas changer Chase–Lev, la plage coupée ; ni fibres, ni files à blocs, ni battement par thread ; aucune fonction absente parce qu'une machine ne la porte pas | à ne pas faire | tenu | les bancs `prep-ordonnanceur` C et D élargis (BWoS, `forte`, `bevy_tasks`) le confirment ou non (§12) | à mesurer |
| DEC-173 : une tâche peut déclarer une version GPU | — | oui, déclarée | `gpu_variant` et `determinism`, refus sur un nœud au déterminisme exigé (§3.23, point 8) | test |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-2, T-CPU-6
et T-CPU-8 sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| File de vol fixe, emplacement « tâche suivante » non volable, au plus la moitié des workers qui cherchent, réveil seulement si personne ne cherche | Tokio, « Making the Tokio scheduler 10x faster », 2019-10-13, https://tokio.rs/blog/2019-10-scheduler | moins de réveils et de disputes ; localité des chaînes | **oui** (§3.6, §3.9) | `bench/ordonnanceur` |
| File de Chase et Lev prouvée pour les modèles mémoire faibles (ARM), forme C11 à opérations atomiques | Lê, Pop, Cohen, Zappa Nardelli, « Correct and Efficient Work-Stealing for Weak Memory Models », PPoPP 2013, https://fzn.fr/readings/ppopp13.pdf | une file de vol sans verrou **en Rust sûr** (emplacements `AtomicU64`), sans allocation | **oui** (§3.6) | essai compilé (§3.8) ; `prep-ordonnanceur` C donne la barre ; tests sous vérificateur de modèle (§12) |
| Ordonnancement par battement : créer du parallélisme seulement à intervalle, découpage à la demande | Acar, Charguéraud, Guatto, Rainey, Sieczkowski, « Heartbeat Scheduling », PLDI 2018, https://www.chargueraud.org/research/2018/heartbeat/heartbeat.pdf ; mis en œuvre par `chili` 0.2 (2024) et `forte` 1.0 bêta (2025, lus dans leur source) | moins de tâches pour le même équilibrage | **en partie** : la plage d'un nœud se coupe en deux à la demande (§3.7), ce qui borne aussi l'occupation des files à toute échelle ; le battement lui-même (créer du parallélisme à intervalle de temps) s'ajoute plus tard si `bench/ordonnanceur` montre moins de 80 % d'efficacité à 8 workers. `chili` lui-même est écarté (§10) | `bench/ordonnanceur`, partie « équilibrage » |
| Guide d'Apple : classes de qualité de service plutôt que priorités POSIX ; vol de travail avec au moins trois fois plus de tâches que de cœurs ; pas d'attente active, pas de cession du cœur | « Tuning your code's performance for Apple silicon », https://developer.apple.com/documentation/apple-silicon/tuning-your-code-s-performance-for-apple-silicon (lu le 2026-11-17) | placement orienté, cœurs efficacité utilisés, moins d'énergie gâchée | **oui** : classes par rôle (§3.4), `task.batches_per_participant` = 4 (§9), rotation courte et réglable, jamais de cession (§3.9) | `prep-ordonnanceur` A et B |
| Exposé technique d'Apple pour les jeux : un pool à la taille du nombre de cœurs lu par `hw.perflevel*`, vol de travail, réveiller juste ce qu'il faut, éviter attente active et cession, la politique à tourniquet pour des workers de frame si besoin (elle sort le thread des classes pour de bon), lignes de cache de 128 octets | « Tune CPU job scheduling for Apple silicon games », Apple Tech Talks 110147 (2021), https://developer.apple.com/videos/play/tech-talks/110147 | même chose ; la politique à tourniquet est une option | **oui**, sauf le tourniquet : mesuré par `prep-ordonnanceur` A et publié, jamais pris par défaut (question 2, DEC-108) | `prep-ordonnanceur` A |
| Ne pas faire dépendre un travail de haute classe d'un travail de basse classe (l'outil de vérification des threads d'Xcode le signale) | « Scheduling CPU work efficiently », https://developer.apple.com/documentation/xcode/scheduling-cpu-work-efficiently (lu le 2026-11-17) | pas d'inversion de priorité | **oui** : refusé à la compilation du graphe (§3.7) | test `task.graph_band_inversion` |
| Placement observé : arrière-plan seulement sur les cœurs efficacité, classes hautes de préférence sur les cœurs performance, débordement sur les cœurs efficacité quand tout est pris | Eclectic Light, « Tune for Performance: Core types », 2024-12-17, https://eclecticlight.co/2024/12/17/tune-for-performance-core-types/ ; commentaire de `gdt-cpus` 0.2606.1 (« utilitaire et en dessous vers les cœurs efficacité, mesuré ») | hypothèse de départ du choix des classes | **hypothèse**, pas un fait, déjà mise en doute par l'essai à blanc du banc (indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`) ; machine chargée, pas une mesure, ne fonde aucune règle) : un thread seul en arrière-plan n'y allait pas sur un cœur lent ; la séparation n'apparaissait que tous cœurs occupés ; confirmé par la partie A (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : un thread seul tourne aussi vite qu'un interactif tant que la machine n'est pas occupée | `prep-ordonnanceur` A |
| Mode jeu de macOS (clé de l'application) | WWDC25, session 209, https://developer.apple.com/videos/play/wwdc2025/209/ | plus de ressources au jeu | **plus tard (P7)** : c'est une clé du paquet de l'application ; son effet sur les cœurs n'est établi que par des observations tierces | rapport de P7 |
| Linux : bornes d'utilisation par tâche (`uclamp`) pour orienter vers les gros ou les petits cœurs | https://docs.kernel.org/scheduler/sched-util-clamp.html (lu le 2026-11-17) | **non appliquée** : aucune interface sûre (§10, « Frontières non Rust ») ; sous Linux, l'affinité au niveau rapide (`task.pin_workers = level`, §3.4) oriente le placement à sa place | non appliquée ; à rouvrir avec une machine Linux à deux niveaux | — |
| Windows : niveaux de qualité de service, « Eco » par `SetThreadInformation` (`ThreadPowerThrottling`) | https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service (mise à jour 2025) | **non appliquée** : `gdt-cpus` ne l'offre pas ; candidate écrite en §10 (`win32-ecoqos`), à peser quand une machine Windows le permettra ; sous Windows, `Economy` et `Idle` sont des priorités de thread | non appliquée | — |
| Fibres (piles commutées à la main) pour attendre dans une tâche | pratique connue des moteurs | attendre sans bloquer | **non** : commuter une pile demande `unsafe` ou de l'assembleur, et casse l'arène et le journal liés au thread ; l'interdiction d'attendre dans une tâche rend les fibres inutiles (§11) | — |
| Une correction de prédiction rejouée en rafale, dans la boucle du jeu, au moment où la session la demande (GGRS : la session rend une liste de demandes — charger un état, puis avancer d'un pas plusieurs fois — que le jeu exécute aussitôt) ; DEC-136 | https://docs.rs/ggrs/0.13.0/ggrs/enum.GgrsRequest.html (lu le 2026-11-18) ; étude `docs/references/etude-multijoueur.md`, « Coût d'une mauvaise prédiction » | une correction qui tient dans une image | **oui, et au-delà** : une rafale est une exécution ordinaire d'un troisième graphe, dans la bande `Urgent`, sous un budget en fraction du pas, étalée sur plusieurs lots si elle le dépasse ; elle n'arrête jamais l'image ni les autres pistes (§3.22) | test `burst_rearms_and_never_overlaps` ; `bench/resimulation` (`frame.md`) |
| Seconde passe : vol par domaine de cache et de mémoire (l'ordonnanceur `scx_lavd` de Linux range par cache partagé, type de cœur et nœud mémoire) | étude `etude-p1-ordonnanceur-frame.md` §2.4 (docs.rs `scx_lavd` 1.1.0) | moins de trafic entre complexes et entre sockets | **oui**, la règle (§3.23) | B5, conçu |
| Session de conseil de performance d'Android (durée visée, durée réelle) | https://developer.android.com/ndk/reference/group/a-performance-hint (lu par l'étude et le 2026-11-18) | la fréquence monte à temps sur téléphone, sans affinité | **oui**, la cale (§3.23) ; le chemin en P2/P7 | B10, conçu |
| Marge de minuterie par thread sous Linux (`PR_SET_TIMERSLACK`, 50 µs pour le premier processus, héritée) | https://man7.org/linux/man-pages/man2/pr_set_timerslack.2const.html ; rustix 1.1.6, `set_current_timer_slack` | réveils regroupés pour le service | **oui**, service seulement (§3.23) | banc « repos » |
| Fil temps réel du son : groupe de travail de l'appareil (Apple), MMCSS « Pro Audio » (Windows), rtkit (Linux), rappel de l'audio du NDK (Android) | étude `etude-audio.md` §2.1 (Microsoft Learn « Low Latency Audio », 2025-03-26 ; guide de l'audio à faible latence du NDK) | aucun bloc de son en retard | **oui**, la classe et son refus visible (§3.23) ; la pose en P6b | P6b |

### Notions tirées de Trillion3D

Sans objet : `docs/regles/11-trillion3d.md` n'attache aucune étude à ce design, et
l'ordonnanceur natif n'a pas d'équivalent dans le moteur web à l'export (ci-dessous).

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (DEC-215, principal) | Chemin 2 : notre moteur avec WebGPU (DEC-215, P8b) | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| Graphe de frame | réduite | gardée | chemin 1 : les systèmes de la logique de jeu compilée en WebAssembly (DEC-041) s'exécutent dans l'ordre du graphe compilé, sans fil à eux (`NoThreads`, T-WEB-3) ; chemin 2 : le même ordonnanceur, sur le fournisseur de fils de la page (§3.24 point 6) |
| Fils de travail | aucun | zéro, ou une réserve de Workers | `ThreadProvider` : `NoThreads` au chemin 1 et dans la variante à un seul fil ; la réserve de Workers quand la page est isolée (DEC-211) ; le fil principal n'attend jamais (T-WEB-7) |
| Topologie, classes de threads | perdue | réduite | chemin 1 : rien de `t3dd_topology` ; chemin 2 : le nombre de fils que donne la page (`navigator.hardwareConcurrency`, P8b), sans classes ni placement |
| Travaux de fond, minuteurs | réduite | gardée, réduite | chemin 1 : portés par ce que l'export choisit côté page ; chemin 2 : la bande `Deferred` sur les Workers, ou entre deux images à zéro fil ; signalé dans le rapport d'export |
| Rafales, plusieurs pistes pour des canaux (DEC-136) | perdue | réduite | chemin 1 : la page n'a qu'une piste et pas de resimulation ; chemin 2 : décidé par `export-web-webgpu.md` |

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3 (domaine du socle `task`). **Qui déclare** :
`t3dd_tasks`, par le mécanisme de `commandes.md` (dépendance `t3dd_tasks` → `t3dd_command`,
proposée en §13). Toutes rendent l'enveloppe `t3dd.result.v1`.

| Commande ou requête | Classe | Arguments | Résultat | Effet | Événements émis |
|---------------------|:---:|-----------|----------|-------|-----------------|
| `task.status` | `observe` | — | troisième passe : les systèmes suspendus après une panique (§3.24) ; amendement 34 point 21 : `worker_panics` sommé (`application`, `engine`), et le sujet `task.worker_panicked` (place, famille, origine, tête du message), émis une fois par panique que la frontière d'un worker attrape, par la pompe des sujets de la façade ; familles, participants actifs et endormis, tâches par bande, débordements, dépassements de budget, attentes bloquantes, réserve de tâches occupée ; si `task.node_timing` est coupé, le dit ; seconde passe : état de la session de conseil (absente, active, refusée), travail de fond en pause pour l'énergie et pourquoi | aucun ; lecture sans verrou | — |
| `task.topology.get` | `observe` | — | niveaux, capacités quand connues, unités permises et maximum par niveau, quota, masque, caches, ligne, page, état d'énergie, **source** (`read`, `given`) ; seconde passe : domaines de cache et nœuds mémoire, maillon de la chaîne de capacité qui a servi, faits absents et leur raison (unités allouées ailleurs, énergie) ; **la règle des nombres de workers, ses paramètres et les nombres qu'elle donne** (EX-12) | aucun : rend la topologie lue à la dernière relecture | — |
| `task.topology.reread` | `control` | `dry_run` | ce qui a changé, et les nombres de workers que la règle en tirerait | relit le système tout de suite (tâche de service), pousse les faits changés au registre ; les nombres de workers peuvent changer | `task.topology.changed`, `task.workers.changed` |
| `task.topology.plan` | `observe` | une description de topologie (`TopologyDescription`), `occupying` | ce que la règle donnerait sur cette machine (frame, service, bloquantes) : pour qu'un auteur ou un agent voie à l'avance le comportement sur une autre machine | aucun (fonction pure) | — |
| `task.worker.list` | `observe` | `family` (option) | par participant : rôle, famille, classe demandée et relue, compteurs (§3.17), mémoire de ses files, état (actif, endormi, sur le départ) ; seconde passe : domaine ; amendement 34 point 21 : `worker_panics` (`application`, `engine`), toujours compté | aucun | — |
| `task.thread.list` | `observe` | — | tous les threads créés ou attachés par l'ordonnanceur : nom, rôle, classe demandée, classe relue, état (`ok`, `refused`), pile, occupation déclarée (§3.19) ; seconde passe : rôle (`Service`, `Peripheral`, horloge ou non), repli pris pour une classe refusée et sa raison (`RealtimeAudio`) | aucun | — |
| `task.graph.list` | `observe` | — | emplacements de graphes : nom, version, nombre de nœuds, exécution en cours | aucun | — |
| `task.graph.get` | `observe` | `slot` | nœuds (nom, module, sorte, bande, rang, accès, plan de la dernière exécution, durée et dépassements de budget si `task.node_timing`), arêtes, racines, barrières ; seconde passe : version GPU déclarée et déterminisme exigé de chaque nœud | aucun | — |
| `task.system.resume` (troisième passe, DEC-204) | `control` | `system`, `dry_run` | le système relancé, ou `task.system_not_suspended` | relance un système suspendu après une panique au pas suivant ; portée `admin` dans un jeu livré | `task.system_resumed` |
| `task.lane.list` | `observe` | — | voies : nom, places, éléments en attente, tête bloquée par un prérequis | aucun | — |
| `task.timer.list` | `observe` | — | minuteurs armés : module, tâche, prochaine échéance | aucun | — |
| `task.counter.clear` | `control` | `dry_run` | la base d'avant (amendement 33 point 1) | pose une base : les compteurs se lisent depuis elle, leurs totaux restent (`task.worker.list {since_start: true}`) ; rien n'est remis à zéro, la commande n'est pas destructrice | — |
| `task.probe.status` | `observe` | — | sonde d'allocation compilée ou non ; tâches fautives et nombre d'allocations (build de test) | aucun | — |
| — sujets | — | `event.subscribe` | — | — | troisième passe : `task.system_suspended` (système, module, pas, message), `task.system_resumed`, `task.throttled` et `task.unthrottled` (rapport de la sonde de vitesse, §3.25 point 3) ; `task.thread.class_refused`, `task.topology.changed`, `task.workers.changed` (nombres appliqués, avec leur cause), `task.overflowed`, `task.batch_overran` et `task.step_overran` (nom du nœud ou du travail, durée, budget ; au plus un par nom et par `task.overflow_report_interval_ms`), `task.access_conflict` (deux noms), `task.run.failed` (nœud, code), `task.graph.installed` |

Les réglages `task.*` se lisent et s'écrivent par `setting.get` et `setting.set`
(`reglages.md`). Les travaux de fond se pilotent par `job.*` (`commandes.md`), les systèmes
par les commandes de `ecs.md`, les modules par `module.*` (`core.md`).

**Ce qui ne peut pas être exposé** : soumettre une tâche quelconque, l'attendre ou
l'annuler — une tâche est du code compilé, pas une donnée ; ce qui en tient lieu est
exposé ailleurs (`job.*`, `system.*`, `module.*`).

### Réglages

**Qui les déclare** : `t3dd_tasks` lui-même, par le mécanisme de `reglages.md` §3.3 (un
ensemble `TaskSettings`, domaine `task`, au singulier comme tous les domaines, `commandes.md` §9.3) ; `t3dd_tasks` dépend de `t3dd_settings`, qui ne
dépend pas de lui. `t3dd_topology` (couche 0) n'a aucun réglage : elle **fournit des faits**.
La façade construit `SchedulerConfig` des valeurs résolues et passe chaque changement à
`Scheduler::apply` (§3.15).

**Forme de chaque défaut (DEC-105, `reglages.md` §3.3)** : soit `machine = none` — un défaut
fixe dont la bonne valeur ne dépend pas de la machine, avec sa raison —, soit un défaut
`derived(fonction, reads = [faits])` — une fonction pure des faits qu'elle déclare, qui
accepte `auto` dans toute source et se recalcule quand l'un de ces faits change. Aucun nombre
tiré de la machine de mesure n'est un défaut. Un budget qui dépend d'une cadence est une
**fraction de la période** que le conducteur donne (`set_target_frame_period`), jamais une
durée fixe. Les fonctions `derived` sont les règles de §3.3, écrites une fois dans
`t3dd_topology` (`plan_workers`, pure) et appelées par ces défauts. Le fait
`cpu.occupied_units` (threads du moteur déclarés `DuringFrame`, §3.19) est fourni par
`t3dd_tasks` ; aucun thread de P1 ne le déclare, il vaut 0 jusqu'à P2.

**Les marques `[à mesurer : …]` et `to_measure:` de cette table se lisent « à trancher par la
mesure »** (préparation de la validation, DEC-223) : la valeur de la colonne « Défaut » est le
défaut que le code prend en attendant ; le banc nommé tranche après la validation (le plus souvent
`bench/ordonnanceur`, lot `ordonnanceur-L6`, qui demande le code du moteur) ; la règle est DEC-103 et
DEC-130 (l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; dans le bruit, le
défaut reste), sauf là où la ligne nomme un budget absolu ; changer d'option est un changement de
valeur, par amendement. Les points qui pèsent plus qu'une valeur sont repris un par un au §13
(« Points à trancher par la mesure »).

Sources (`reglages.md` : la portée « moteur » est le défaut, pas une source) et écrivain :
« P » projet, « Pl » plateforme, « U » utilisateur, « S » session ; écrivain `author` sauf
mention.

| Réglage | Type | Défaut | `machine = none` (raison) ou `derived(…)` | Bornes | Unité | Sources | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------|-------------------------------------------|--------|-------|---------|:---:|----------------------------|
| `task.frame_workers` | entier ou `auto` | `auto` | `derived(frame_workers_rule, reads = [cpu.levels, cpu.allowed_units, cpu.quota, cpu.occupied_units])` : `f` de §3.3, avec ses constantes de règle | 0 à `task.max_participants` − 1 (0 : le seul appelant, §3.24 point 6) | workers | P, Pl, U, S | immédiat (§3.15) | — |
| `task.service_workers` | entier ou `auto` | `auto` | `derived(service_workers_rule, reads = [cpu.levels, cpu.allowed_units, cpu.quota, cpu.occupied_units])` : `s` de §3.3 | 0 à `task.max_participants` − 1 (0 : le service passe sur l'appelant entre deux images) | workers | P, Pl, S | immédiat | — |
| `task.service.max_blocking` | entier ou `auto` | `auto` | `derived(blocking_rule, reads = [cpu.levels, cpu.allowed_units, cpu.quota, cpu.occupied_units])` : max(1, ⌊s × `BLOCKING_SHARE`⌋) (§3.3) | 1 à 4 096 | tâches | P, Pl | immédiat | — |
| `task.max_participants` | entier ou `auto` | `auto` | `derived(participants_max_rule, reads = [cpu.levels])` : la somme des `max` des niveaux, en fils matériels (la borne haute des deux façons de compter), unités à vie du processus (§3.15) ; les places des threads attachés s'y ajoutent. Les tests à 64 et 256 participants donnent une machine de cette taille par `setting.facts_override` (§3.21) : ce défaut, et les nombres de workers, suivent | 2 à 4 096 | participants | P, Pl, S | démarrage | — |
| `task.global_queue_slots` | entier ou `auto` | `auto` | `derived(global_queue_rule, reads = [cpu.levels])` : `GLOBAL_SLOTS_PER_PARTICIPANT` (16) par participant possible, au moins `GLOBAL_SLOTS_MIN` (1 024) ; constantes de règle (tableau « Constantes ») | 64 à 2²⁰ | emplacements | P | démarrage | — |
| `task.fixed_task_slots` | entier ou `auto` | `auto` | `derived(fixed_slots_rule, reads = [cpu.levels])` : `FIXED_TASKS_PER_PARTICIPANT` (64) par participant possible, au moins `FIXED_TASKS_MIN` (4 096) | 64 à 2²² | tâches | P | démarrage | — |
| `task.service_class` | choix : `auto`, `prompt`, `standard`, `economy`, `idle` | `auto` | `derived(service_class_rule, reads = [os, cpu.levels, host.kind])` (amendement 27 point 1 : un hôte sans image, `tool` ou `server`, prend `economy` dès qu'il y a des niveaux plus lents) : s'il y a des niveaux plus lents, `idle` sur un système où la mesure l'a montré gagnant au-delà du bruit (aujourd'hui macOS, par la partie A ; **défaut pris en attendant la remesure, à trancher par la mesure, TM-1**), `economy` ailleurs, « conçu, non mesuré » ; `standard` sur un seul niveau ; la combinaison (`idle` pendant qu'une image calcule) est une candidate hors du choix fermé de P1 (§13) ; `measure:` `prep-ordonnanceur` A (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère) : frame seule 502 516 127 it/s (écart interquartile 2 510), avec 4 utilitaires 502 098 565 (écart interquartile 0) ; écart 417 562 it/s, bruit 5 020 : hors du bruit par la règle commune, qui donne `idle` sous macOS ; `to_measure:` la remesure au calme (commande 6 : tranches de 2 000 µs pour A, 1 000 µs pour Aservice), lue par DEC-103 et DEC-130, `economy` dans le bruit (§3.25 point 1 ; TM-1 du §13) | — | — | P, Pl | immédiat | — |
| `task.service_helps_frame` | choix : `auto`, `never`, `steal` | `auto` | `derived(service_helps_rule, reads = [cpu.levels])` : `steal` quand les cœurs du service sont rapides au sens de §3.3, `never` sinon ; `[à mesurer : bench/ordonnanceur, « aide »]`, décision valable pour les seules machines à niveaux de capacité inconnue (§3.6) | — | — | P, Pl | immédiat | — |
| `task.pin_workers` | choix : `off`, `level`, `level_soft`, `core` | `auto` | `derived(pin_rule, reads = [os, cpu.levels])` : `off` sous macOS et sur un seul niveau ; `level` sous Linux à plusieurs niveaux de capacité connue ; `level_soft` sous Windows à plusieurs niveaux (§3.4) ; conçu, non mesuré | — | — | P, Pl | au repos de chaque worker | — |
| `task.spin_before_sleep_ratio.service` | réel ou `auto` | `auto` | `derived(service_spin_rule, reads = [cpu.levels])` : 0 s'il y a des niveaux plus lents (on s'y endort tout de suite), 1 sinon ; `measure:` `prep-ordonnanceur` B (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : latence p50 du service au pire 13,1 µs, sous 1 ms, donc **0** (§3.25, point 4) | 0 à 16 | réveils | Pl | immédiat | — |
| `task.attached_participants_max` | entier | 4 | `machine = none` : le nombre de threads attachés qui participent vient du moteur, pas du matériel — la façade au démarrage, un outil, deux tests en parallèle | 0 à 64 | threads | P | démarrage | — |
| `task.frame_class` | choix : `critical`, `prompt`, `fixed_realtime` | `critical` | `machine = none` : une demande au système par rôle (documentation d'Apple, §8) ; la classe du système est gardée par défaut (question 2, DEC-108) ; `fixed_realtime` seulement si l'auteur la choisit ; `measure:` `prep-ordonnanceur` A (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : `fixed_realtime` donne un p10 de 499 M contre 342 M à 8 threads, mais sous charge étrangère, à égalité à N = 4, et non lisible à N = 1 (une seule série) ; le manuel dit ce gain avec sa réserve et ce que l'auteur perd (§3.25, point 2) | — | — | P, Pl | immédiat (au repos de chaque thread) | — |
| `task.conductor_class` | choix | `critical` | `machine = none` : idem | — | — | P | immédiat | — |
| `task.dedicated_class.<rôle>` | choix | `economy` pour `link` | `machine = none` : idem (`commandes.md` §5) | — | — | P | création du thread | — |
| `task.spin_before_sleep_ratio.frame` | réel | 1 | `machine = none` : un multiple du coût d'un réveil **étalonné sur la machine où l'on tourne** (§3.9) ; 1 = la règle classique (ne pas tourner plus longtemps que ce que coûterait de dormir) ; `measure:` partie B (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : la rotation reste bornée par 1/256 de la période | 0 à 16 | réveils | Pl | immédiat | — |
| `task.spin_before_sleep_max_fraction` | réel | 1/256 | `machine = none` : une fraction de la période d'image visée ; à 120 images par seconde (et pour un hôte sans écran à 120 pas par seconde, DEC-116), 33 µs ; à 60, 65 µs. À 120, le plafond est sous le budget de 50 µs proposé pour le p99 d'un réveil (§5) ; `measure:` `prep-ordonnanceur` B (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : 32,55 µs contre un p99 de 29,38 µs pour le réveil d'une frame à la suivante (après 1 ms de sommeil), marge de 3,2 µs, **1/256 gardé** (§3.25, point 4) | 0 à 1/16 | — | Pl | immédiat | — |
| `task.spin_calibration.round_trips` | entier | 200 | `machine = none` : un nombre d'échantillons pour une médiane stable ; `measure:` B4 (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : 400 allers-retours donnent 1,13 µs, toujours loin des 7,5 µs de B1 ; la méthode se rejoue à `ordonnanceur-L6` (§3.25 point 5) | 20 à 10 000 | allers-retours | Pl | démarrage | — |
| `task.spin_calibration.max_dispersion` | réel | 4 | `machine = none` : rapport p90 ÷ médiane au-delà duquel la médiane ne dit plus le coût d'un réveil ; `measure:` B4 (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : 0 % des démarrages à ± 30 % de B1 ; la méthode se rejoue à `ordonnanceur-L6` (§3.25 point 5) | 1 à 100 | — | Pl | démarrage | — |
| `task.spin_calibration.fallback_percentile` | entier | 10 | `machine = none` : le centile retenu quand l'étalonnage est trop dispersé (le réveil quand rien ne le gêne) ; `measure:` B4 (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) ; la méthode se rejoue à `ordonnanceur-L6` (§3.25 point 5) | 1 à 50 | centile | Pl | démarrage | — |
| `task.wake_policy` | choix : `chain`, `burst` | `chain` | `machine = none` : réveiller ce que le travail justifie (§8) ; (règle, lue selon DEC-130 : `chain` si 7 workers ne tournent pas plus tard qu'en `burst` au-delà du bruit) ; `measure:` `prep-ordonnanceur` B (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : 20,5 contre 16,3 µs, dans le bruit (15,9 µs) : **en chaîne**, le repli (§3.25, point 4) | — | — | Pl | immédiat | — |
| `task.wake_burst_ratio` | réel | 0,5 | `machine = none` : une part des workers de la famille, celle du plafond des chercheurs (Tokio, §8) ; sert seulement en `burst` ; `measure:` partie B (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : `burst` ne gagne pas au-delà du bruit, le défaut reste en chaîne (§3.25 point 4) | 0,05 à 1 | — | Pl | immédiat | — |
| `task.max_searching_ratio` | réel | 0,5 | `machine = none` : une part des participants (Tokio, §8) ; `[à mesurer : bench/ordonnanceur, « équilibrage »]` | 0,1 à 1 | — | Pl | immédiat | — |
| `task.steal_retries` | entier | 1 | `machine = none` : une prise ratée par conflit veut dire qu'un autre voleur a pris la même tâche ; réessayer plus d'une fois dispute la même ligne ; `[à mesurer : bench/ordonnanceur, « équilibrage »]` | 0 à 16 | essais | Pl | immédiat | — |
| `task.batches_per_participant` | entier | 4 | `machine = none` : au moins trois tâches par cœur (Apple, §8), un rapport et non un nombre de cœurs ; `[à mesurer : bench/ordonnanceur, « équilibrage »]` | 1 à 64 | lots | P | immédiat | — |
| `task.min_blocks_per_batch` | entier | 1 | `machine = none` : un bloc est déjà taillé pour le cache par `ecs.md` ; un nœud peut demander plus dans son plan | 1 à 65 535 | blocs | P | immédiat | — |
| `task.inline_plans_max` | entier | 64 | `machine = none` : rapport entre le coût d'un plan et celui d'un vol, qui varient ensemble d'une machine à l'autre ; `[à mesurer : bench/ordonnanceur, « pas vide »]` | 1 à 65 535 | nœuds | P | immédiat | — |
| `task.wake_worth_ratio` | réel | 2 | `machine = none` : un multiple du coût d'un réveil **étalonné sur la machine où l'on tourne** (§3.20) ; 2 = le réveil, aller et retour ; `[à mesurer : bench/ordonnanceur, « équilibrage »]` | 0 à 64 | réveils | P, Pl | immédiat | — |
| `task.cost_learning_weight` | réel | 1/8 | `machine = none` : le poids d'un nouveau relevé dans la moyenne glissante du coût par ligne ; 1/8 oublie un changement de charge en une quinzaine de relevés | 1/256 à 1 | — | P | immédiat | — |
| `task.cost_sample_period` | entier | 64 | `machine = none` : un lot relevé sur 64 quand `task.node_timing` est coupé, deux lectures d'horloge pour 64 lots ; `[à mesurer : bench/ordonnanceur, coût des compteurs]` | 1 à 65 536 | lots | P | immédiat | — |
| `task.chain_exclusive` | booléen | vrai | `machine = none` : l'enchaînement par l'emplacement de suite (§3.7) ; coupé seulement par le banc, pour chiffrer ce qu'il gagne | — | — | S | immédiat | — |
| `task.batch_budget_fraction` | réel | 1/16 | `machine = none` : une fraction de la période d'image visée (§3.20) ; un seizième laisse au moins quinze lots de place dans une image (0,52 ms à 120 images par seconde) ; `[à mesurer : bench/ordonnanceur, « inversion »]` (règle : le retard d'une tâche urgente tient sous ce budget + 20 µs au p99) | 1/1 024 à 1/2 | — | P, Pl | immédiat | — |
| `task.background_step_budget_fraction` | réel | 1/16 | `machine = none` : même raison (§3.13) ; `[à mesurer : bench/ordonnanceur, « fond »]` (règle de §3.13) | 1/1 024 à 1/2 | — | P, Pl | immédiat | — |
| `task.step_overruns_before_demotion` | entier | 3 | `machine = none` : un dépassement isolé peut venir d'une préemption du système ; trois de suite disent que le travail ne sait pas se couper ; `[à mesurer : bench/ordonnanceur, « fond »]` | 1 à 1 000 | dépassements | P | immédiat | — |
| `task.frame_helps_background` | choix : `never`, `loading_only`, `between_runs` | `between_runs` | `machine = none` : une politique ; `[à mesurer : bench/ordonnanceur, « fond »]` (règle de §3.13) | — | — | P, Pl | immédiat | — |
| `task.range_affinity` | choix : `off`, `seeded` | `off` | `machine = none` : sans épinglage par cœur, un worker n'est lié à aucun cache (§3.7) ; `seeded` n'a de sens qu'avec `task.pin_workers = core`, à mesurer sur Linux et Windows | — | — | Pl | immédiat | — |
| `task.local_queue_slots` | entier, puissance de deux | 256 | `machine = none` : une plage de 65 535 blocs (le plus grand plan) n'occupe que 16 emplacements ; 256 laissent la place de seize nœuds coupés en même temps, quel que soit le nombre de participants (§3.7) ; `measure:` partie C (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : les files à nous confirmées (§3.25 point 6) | 64 à 65 536 | emplacements | P | démarrage | — |
| `task.attached_inbox_slots` | entier | 256 | `machine = none` : la place réservée aux nœuds liés à un thread (§3.6), plus les tâches à charge fixe qu'on lui envoie ; suit le nombre de nœuds liés, pas les cœurs ; l'installation refuse si elle manque | 16 à 65 536 | emplacements | P | à l'attache | — |
| `task.graphs.initial` | entier | 32 | `machine = none` : deux graphes par piste, quelques pistes au départ ; la table grandit ensuite par segments doublés (§3.7) | 2 à 16 384 | graphes | P | démarrage | — |
| `task.graphs.limit` | entier | 16 384 | `machine = none` : une garde contre une boucle qui créerait des mondes sans fin ; le plafond de structure est celui de la `TaskRef` | 2 à 16 384 | graphes | P, S | immédiat | — |
| `task.graph_cache_entries` | entier | 8 | `machine = none` : les graphes qu'un participant exécute en alternance (pas et service de quelques pistes, image) ; un défaut de cache ne coûte qu'un clone (§3.7) | 1 à 256 | entrées | P | démarrage | — |
| `task.ports.max` | entier | 16 | `machine = none` : les ports de fin sont inscrits par les composants du moteur (conducteur, étage d'image, outils), pas par le matériel | 1 à 1 024 | ports | P | démarrage | — |
| `task.max_timers` | entier | 32 | `machine = none` : les modules du socle en déclarent quelques-uns (un en P1 au repos) ; suit le nombre de modules, pas le matériel | 1 à 1 024 | minuteurs | P | démarrage | — |
| `task.max_dedicated_threads` | entier | 16 | `machine = none` : les threads dédiés viennent des modules (point d'entrée, en P2 la soumission au GPU, en P6b l'audio) | 0 à 256 | threads | P | immédiat | — |
| `task.stack_bytes.frame` | entier | 2 Mio | `machine = none` : suit la profondeur du code, pas le matériel ; `[à mesurer : plus profonde pile observée sur p1-simulation, × 4, au banc bench/ordonnanceur]` | 64 Kio à 64 Mio | octets | P | création du thread | — |
| `task.stack_bytes.service` | entier | 1 Mio | `machine = none` : même raison ; le service n'exécute ni systèmes ni récursion de scène ; `[à mesurer : même relevé, sur les tâches de service et de fond]` | 64 Kio à 64 Mio | octets | P | création du thread | — |
| `task.stack_bytes.dedicated.<rôle>` | entier | 256 Kio pour `link` | `machine = none` : même raison (`commandes.md` : pile réglée petite) | 64 Kio à 64 Mio | octets | P | création du thread | — |
| `task.counters` | booléen | vrai | `machine = none` ; `[à mesurer : bench/ordonnanceur]` (règle : coupés par défaut s'ils coûtent plus de 1 ns par tâche) | — | — | P | immédiat | — |
| `task.node_timing` | booléen | `by_host(development = true, shipped = false)` | `machine = none` : dépend du profil de lancement, pas du matériel | — | — | P, S | immédiat | — |
| `task.overflow_report_interval_ms` | entier | 1 000 | `machine = none` : un délai de lecture pour une personne | 0 à 60 000 | ms | S | immédiat | — |
| `task.topology.reread_interval_ms` | entier | 2 000 | `machine = none` : un délai de réaction à un changement d'énergie, sans réveil de plus (§3.15) ; `measure:` `prep-ordonnanceur` E (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : relecture complète 2,96 µs au p99, sous 50 µs, donc **2 000** (§3.25, point 8) | 0 ; 500 à 600 000 | ms | Pl | immédiat | — |
| `task.steal.domain_first` (seconde passe) | choix : `auto`, `on`, `off` | `auto` | `derived(domain_first_rule, reads = [cpu.domains, os])` : `on` quand la topologie a deux domaines ou plus et que `task.pin_workers` n'est pas `off` ; `off` sinon (sous macOS, donc toujours) ; `[à mesurer : bench/ordonnanceur, « domaines »]`, conçu | — | — | P, Pl | immédiat | — |
| `task.perf_hint` (seconde passe) | choix : `auto`, `off` | `auto` | `machine = none` : la session s'ouvre là où une cale autre que vide est branchée (Android, P2/P7) ; `off` la coupe | — | — | P, Pl | immédiat | — |
| `task.tail_fast_only` (seconde passe) | choix : `auto`, `off` | `auto` | `derived(tail_rule, reads = [cpu.levels])` : actif quand les deux familles volent dans la frame et que leurs niveaux diffèrent ; `[à mesurer : bench/ordonnanceur, « queue »]`, retiré s'il ne gagne pas | — | — | P, Pl | immédiat | — |
| `task.timer.tolerance_fraction` (seconde passe) | réel | 1/8 | `machine = none` : une part de la période de chaque minuteur ; 1/8 d'une lecture de pression d'une seconde laisse 125 ms pour la regrouper avec une autre, invisible pour un service ; `[à mesurer : banc « repos »]` | 0 à 1/2 | — | P | immédiat | — |
| `task.service.timer_slack_us` (seconde passe, Linux) | entier | 0 = garder la marge du système | `machine = none` ; `reasoning:` la marge héritée (50 µs pour le premier processus, page du manuel) suffit tant que le banc « repos » ne montre pas mieux | 0 à 100 000 | µs | Pl | création du thread | — |
| `task.background.respect_energy` (seconde passe) | booléen | vrai | `machine = none` : le travail de fond n'est jamais pressé au point de chauffer une machine qui le dit | — | — | P, Pl, U | immédiat | — |
| `task.background.pause_at_thermal` (seconde passe) | choix : `warm`, `hot`, `overheat` | `hot` | `machine = none` : notre échelle, où chaque plateforme range ses niveaux (§3.23, point 5 : table de correspondance) ; au niveau `hot`, le système bride déjà, et le fond cède avant que l'image n'en souffre | — | — | P, Pl | immédiat | — |
| `task.dedicated_class.peripheral` (seconde passe) | choix | `prompt` | `machine = none` : un appareil qui attend une réponse (`core.md` §3.13) | — | — | P | création du thread | — |
| `task.dedicated_class.peripheral_clock` (seconde passe) | choix | `critical` | `machine = none` : une horloge extérieure qui dirige la boucle ; son retard retarde chaque image (`frame.md` §3.16) | — | — | P | création du thread | — |
| `task.editor.class_while_playing` (troisième passe, étude de l'éditeur) | choix : `prompt`, `standard`, `economy` | `standard` | `machine = none` : sous la classe `critical` du conducteur du jeu enfant, au-dessus du fond ; l'éditeur reste vif sans prendre de cœur au jeu ; lu dans l'hôte `editor` seulement ; `only_in = development` (absent d'un jeu préparé) | — | — | P, U | au début et à la fin d'un jeu enfant | — |
| `task.throttle.probe` (troisième passe, Q-S10) | choix : `auto`, `off` | `auto` | `machine = none` : la sonde de vitesse tourne sur un worker de frame qui va dormir ; `off`, ou `task.topology.reread_interval_ms` = 0, n'exécute rien (DEC-101) ; bloquée et dite là où l'horloge est trop grossière | — | — | P, Pl, S | immédiat | — |
| `task.throttle.probe_iterations` (troisième passe) | entier ou `auto` | `auto` | `derived(probe_length_rule, reads = [clock.resolution_ns])` : la boucle est étalonnée au démarrage jusqu'à durer au moins `task.throttle.min_resolution_multiple` fois la résolution de l'horloge ; la borne haute est le **plafond déclaré** ; si le plafond ne suffit pas, la sonde est bloquée et le dit | 256 à 1 048 576 | itérations | Pl | démarrage | — |
| `task.throttle.min_resolution_multiple` (troisième passe) | entier | 100 | `machine = none` : une durée mesurée vaut au moins cent pas d'horloge, pour qu'un pas de plus ou de moins n'y pèse que 1 % ; une horloge à 100 ns donne une boucle d'au moins 10 µs | 10 à 10 000 | fois la résolution | Pl | démarrage | — |
| `task.throttle.slowdown_factor` (troisième passe, Q-S10) | `Option<f64>` (forme facultative de `reglages.md` §3.3 : vide, ou un réel) ; `auto` admis | `auto` (la règle ; **vide** quand `task.throttle.level_ratio` est vide : pas de facteur, la sonde est bloquée) | `derived(throttle_factor_rule, reads = [task.throttle.level_ratio, task.throttle.factor_margin])` : le rapport entre le niveau de cœurs le plus rapide et le plus lent, multiplié par 1 plus la marge, donc **strictement au-dessus** : capacité donnée (Linux, Windows), le rapport de capacité ; un seul niveau, 1 (facteur 1,25) ; niveaux sans capacité donnée (macOS, iOS, iPadOS), le rapport mesuré au démarrage, `task.throttle.level_ratio` (s'il n'est pas mesuré ni posé par le projet, la sonde est bloquée ; les bridages légers par le second indice) ; la même règle sur une très grosse machine ; `to_measure:` remesure de A5 au calme, la sonde elle-même, taux de fausses alertes en six cas (§3.25 point 3) ; un facteur dérivé au-dessus de 100 (rapport très élevé, marge haute) est ramené à 100, la borne, et le relevé le dit (REG-6) | 1,1 à 100 | fois | Pl | à la sonde suivante | — |
| `task.throttle.factor_margin` (troisième passe) | réel | 0,25 | `machine = none` : ce qui ralentit un cœur sain sans le brider (une fréquence baissée par l'énergie ou la chaleur) reste de l'ordre de 20 % ; 1 ÷ 0,8 = 1,25 ; la borne basse de 0,1 garde le facteur dérivé dans les bornes de `slowdown_factor` (1,1 au moins sur un seul niveau) ; elle absorbe aussi la sous-estimation du rapport par la mesure saturée (environ 5 % sur la machine de mesure, estimation, §3.25 point 3) ; à trancher par la mesure, TM-3 | 0,1 à 4 | — | Pl | à la sonde suivante | — |
| `task.throttle.level_ratio` (amendement du 2026-11-19, remplace `task.throttle.assumed_level_ratio`) | `Option<f64>` (forme facultative de `reglages.md` §3.3 : une règle dérivée qui ne rend rien rend la valeur vide) ; `auto` admis | `auto` (la règle ; **vide** quand le fait `cpu.level_ratio` manque là où il est lu) | `derived(level_ratio_rule, reads = [cpu.levels, cpu.level_ratio])` : capacité donnée (Linux, Windows), le rapport de capacité du niveau le plus rapide au plus lent ; un seul niveau, 1 ; niveaux sans capacité donnée (macOS, iOS, iPadOS), le fait `cpu.level_ratio`, mesuré au démarrage par la méthode saturée avec la boucle de la sonde (§3.25 point 3) ; fait absent : **aucune valeur**, la sonde est bloquée (`cpu.throttled` absent, raison `level_ratio_unmeasured` dans `task.topology.get`) ; l'auteur qui connaît la puce le pose par le fichier de réglages de la plateforme ; `to_measure:` `prep-ordonnanceur` amendé (rapport mesuré, sa dispersion sur plusieurs démarrages) | 1 à 50 | fois | Pl | à la sonde suivante | — |
| `task.throttle.level_calibration_ms` (amendement du 2026-11-19) | entier | 20 | `machine = none` : la durée de l'étalonnage saturé, bornée comme celle de l'étalonnage de la rotation (20 ms, §3.9), qu'il suit sans jamais l'accompagner ; remesure seulement quand rien n'est en vol, coupée par un lot posé, donc en pratique au chargement suivant (§3.25 point 3) ; `to_measure:` `prep-ordonnanceur` amendé, la dispersion du rapport à cette durée face à un étalonnage de 10 s, lue par la règle commune ; à trancher par la mesure, TM-2 | 5 à 1 000 | ms | Pl | prochaine mesure | — |
| `task.throttle.level_interrupt_factor` (préparation de la validation, 2026-11-19) | réel | 2 | `machine = none` : avant la coupure, une durée au-delà de ce multiple de la plus grande des médianes des participants qui ont gardé au moins `level_least_durations` durées est une boucle interrompue, retirée (§3.25 point 3) ; 2 garde tout niveau lent visité par un fil déplacé, et retire une interruption, des millisecondes contre quelques microsecondes ; la règle et la valeur de la partie A du banc (`A_INTERRUPT_FACTOR`) ; `to_measure:` `prep-ordonnanceur`, Aprobe (`probes_interrupted`, séparation des groupes) | strictement plus de 1, jusqu'à 10⁶ (à 1, une boucle de la durée attendue serait une interruption) | fois | P, Pl | prochaine mesure | — |
| `task.throttle.level_least_durations` (même passe) | entier | 64 | `machine = none` : le moins de durées qu'un participant doit garder pour que sa médiane fixe la limite des boucles interrompues ; un participant qui perd son cœur juste après le départ ne la fixe pas ; aucun participant au minimum : le fait `cpu.level_ratio` est absent (raison `no_participant_at_least_durations`) ; la valeur du banc (`PROBE_LEVEL_LEAST_DURATIONS`) ; **la place réservée par participant est une règle dérivée** (règle n°4) : `max(level_least_durations, ⌈level_calibration_ms ÷ d⌉ + 1)` durées, où `d` est la meilleure durée de la boucle témoin vue à son étalonnage (la référence de la sonde) : elle tient toujours ce minimum, et toutes les boucles que la fenêtre laisse jouer au plus rapide, si bien qu'aucune durée n'est perdue faute de place et que le minimum ne peut plus dépasser la place (aucun refus ; toute la borne de 1 048 576 est atteignable) ; elle est réservée avant le départ, hors de toute frame, et `task.topology.get` en dit la taille (participants × place × 8 octets) ; `to_measure:` `prep-ordonnanceur`, Aprobe | 1 à 1 048 576 | durées | P, Pl | prochaine mesure | — |
| `task.throttle.confined_probes` (même passe) | entier | 0 (coupé) | `machine = none` : le troisième indice de la sonde (§3.25 point 3) : posé à N > 0, `cpu.throttled` passe à vrai quand les N dernières sondes sont toutes plus lentes que `release_factor` fois la référence (aucune revenue à la vitesse du niveau rapide : un processus confiné aux cœurs lents) ; une sonde rapide le remet à faux ; 0 n'exécute rien de plus ; `to_measure:` commandes 6 et 7 de `prep-ordonnanceur`, à trancher par la mesure, TM-4 | 0 à 1 000 | sondes | Pl | à la sonde suivante | — |
| `task.throttle.release_factor` (troisième passe) | `Option<f64>` (forme facultative, comme `slowdown_factor`) ; `auto` admis | `auto` (la règle ; **vide** quand `slowdown_factor` est vide) | `derived(throttle_release_rule, reads = [task.throttle.slowdown_factor])` : la moitié du chemin entre 1 et le facteur de bridage, un seuil de retour distinct, plus bas ; vide si le facteur l'est (le contrôle de combinaison ne s'applique qu'à deux valeurs présentes) ; **combinaison invalide** (REG-6) : `release_factor` ≥ `slowdown_factor`, refusée par la fonction `check` de l'ensemble (`setting.invalid_combination`) | 1 à 100 | fois | Pl | à la sonde suivante | — |
| `task.throttle.confirmations` (troisième passe) | entier | 3 | `machine = none` : un thread non bridé tombe parfois sur un cœur lent (une sonde seule y tomberait) ; trois de suite le font rarement, et un bridage dure : il se voit en trois intervalles de relecture | 1 à 64 | sondes | Pl | immédiat | — |
| `task.throttle.max_probe_age_ms` (troisième passe) | entier ou `auto` | `auto` | `derived(probe_age_rule, reads = [task.topology.reread_interval_ms])` : dix intervalles de relecture ; au-delà, la sonde ne tourne toujours pas dans une exécution ouverte : le fait `cpu.throttled` devient absent, et c'est dit (§3.25 point 3) ; **0 est refusé** (hors des bornes) : un fait qui ne vieillirait jamais cacherait une sonde arrêtée | 1 000 à 3 600 000 | ms | Pl | immédiat | — |
| `task.panic.capture_backtrace` (troisième passe, DEC-204) | booléen | vrai | `machine = none` : un jeu qui continue après une panique doit pouvoir dire où elle a eu lieu ; la pile se capture sans être résolue (les symboles se résolvent hors du jeu), un coût du seul chemin de la panique ; `to_measure:` `prep-panne-systeme`, partie R | — | — | P, S | à la prochaine panique | — |
| `task.panic.on_system` (troisième passe, DEC-204) | choix : `suspend`, `stop` | `suspend` | `machine = none` : DEC-204, le système fautif est suspendu et le jeu continue ; vaut aussi pour la frontière d'un worker (amendement 34 point 21 (d)) : `suspend`, le worker reprend une panique de l'application ; `stop`, aucune n'est reprise et la façade arrête le moteur dans l'ordre sur `task.worker_panicked` ; `stop` pour un banc ou une intégration qui veut échouer net ; sans effet dans un binaire compilé avec `panic = "abort"` (§3.24) | — | — | P, S | au pas suivant | — |
| `task.realtime_audio_fallback_class` (seconde passe) | choix : `critical`, `fixed_realtime` | `critical` | `machine = none` : la classe la plus haute qui reste dans les classes du système (DEC-108) ; `fixed_realtime` seulement si l'auteur le choisit | — | — | P, Pl | création du thread | — |
| `task.test.shuffle_seed` | entier ou vide | vide | `machine = none` : développement et tests seulement ; ordre des nœuds prêts et des lots mélangé à cette graine (§3.7) | 64 bits | — | S | immédiat | — |

Ce design n'a **pas** de réglage pour forcer la topologie : c'est `setting.facts_override`,
`--fact` ou `setting.fact.simulate` de `reglages.md` (§3.21). `task.topology.plan` reste,
en lecture seule.

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| format d'une `TaskRef` | 64 bits : 2 de forme, 14 d'emplacement, 16 de nœud, 32 de plage (16 bits de début, 16 de fin, en blocs) | invariant de structure : une tâche doit tenir dans un `AtomicU64` pour des files sans verrou en Rust sûr ; d'où au plus 65 535 blocs par nœud et par exécution, 65 535 nœuds par graphe et 16 384 graphes vivants (la table grandit jusque-là sans plafond fixé au démarrage, §3.7) |
| nombre de bandes | 4 | invariant de structure de l'ordre de prise et des masques |
| charge d'une tâche à charge fixe | 4 × `u64` | invariant de structure de la réserve |
| alignement des états partagés | celui de `CacheAligned` (`core.md`) | constante de compilation par cible ; la ligne réelle est lue et vérifiée au démarrage par `core.md` |
| croissance de la table des graphes | segment de taille double du précédent | invariant d'implémentation : les segments ne bougent jamais ; la capacité de départ et la garde sont réglables |
| nombre de segments de la table des graphes | 32 | invariant de structure : 32 segments doublés à partir de 2 emplacements dépassent déjà la limite de la `TaskRef` |

### Dans l'éditeur

Sans objet : P1 précède le premier éditeur (P3b, DEC-063). Le panneau des tâches viendra au
plus tôt avec P3c ; il n'appellera que les commandes ci-dessus, et la vue chronologique
reste celle du profileur.

## 10. Stack et dépendances

### Le choix qui commande le reste : notre boucle de workers, ou une bibliothèque de tâches

Lu dans les sources le 2026-11-17 : `rayon-core` 1.13.0 (`sleep/`, `latch.rs`,
`registry.rs`, `scope/`, `job.rs`), `chili` 0.2.1, `forte` 1.0.0-beta.2, `bevy_tasks`
0.20.1, `crossbeam-deque` 0.8.8, `crossbeam-queue` 0.3.14, `crossbeam-utils` 0.8.23 ; et
l'essai compilé de §3.8. Critères de DEC-102, dans l'ordre : **capable**, **rapide**,
**réversible**.

| Besoin du moteur (et le chantier où il arrive) | notre boucle (bibliothèque standard + files à nous + `crossbeam-queue`) | `rayon-core` 1.13 | `chili` 0.2 | `forte` 1.0 bêta | `bevy_tasks` 0.20 | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------|------|------|------|------|------|
| la boucle possède l'arène et la prête à chaque tâche, contrat (a) de `core.md` (P1) | offert (essai) | absent : arène locale au thread en remplacement (forme C de `core.md`) | absent | absent | absent | — |
| aucun verrou sur le chemin d'une frame, réveil compris (P1) | offert : `park`/`unpark` | **absent** : endormir et réveiller un worker prend un verrou et une variable de condition ; un thread extérieur qui entre dans le pool attend sur un verrou | **absent** : verrou global pour partager le travail, thread de battement | non établi (bêta) | absent | impossible sans réécrire leur cœur |
| aucune allocation par tâche (P1, C-2) | offert (essai : 0) | partiel : `join` n'alloue pas (mesuré : 0) ; `scope.spawn` alloue une boîte par tâche (mesuré : 200 par frame) | **alloue** : de 4,3 à 75,7 fois par frame (partie D, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) | non établi | **absent** : une tâche asynchrone allouée par lancement | — |
| bandes de priorité comparables entre toutes les files (P1, EX-1) | offert | absent (deux ordres seulement) | absent | absent | absent | des pools séparés : contraire à EX-1 |
| deux familles avec classes par rôle, relues (P1, EX-5, EX-13) | offert | partiel : `spawn_handler` crée les threads, un seul pool | absent | absent | partiel | un pool par famille, sans vol entre eux |
| graphe compilé dont les tâches sont des indices (P1, Q-8) | offert | absent (s'écrit dessus avec `join`) | absent | absent | absent | s'écrit chez nous dans les deux cas |
| rotation bornée en temps, aucune cession du cœur (P1, Apple) | offert | **absent** : 32 cessions du processeur avant de dormir | battement périodique | rotation en temps | — | — |
| threads attachés avec boîte de réception (P2 : thread principal, soumission GPU) | offert | absent | absent | absent | partiel | — |
| tâches bloquantes plafonnées, travaux de fond annulables (P1, P4) | offert | absent | absent | absent | partiel | — |
| emprunter `&mut` le monde pour une étape (portée) | **absent** : remplacé par les emprunts vérifiés à l'exécution (§3.8) | offert | offert | offert | offert | une portée à nous demanderait `unsafe` : refusé (DEC-083) |
| maturité | à écrire (noyau de quelques centaines de lignes, essai fait) | 662 millions de téléchargements | 1,4 million | 3 300, bêta | partie de Bevy | — |

**Capable** : seule notre boucle couvre tous les besoins hors la portée ; la portée a un
remplaçant sûr, mesurable. Une candidate qui n'en couvre pas un ne gagne pas sur sa
seule vitesse (DEC-102). **Rapide** : `prep-ordonnanceur` D mesure `rayon-core` et `chili`
sur quatre charges ; leurs chiffres deviennent la **barre** que le banc annoncé
`bench/ordonnanceur` impose à notre boucle. **Mesurée** (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`,
sous charge étrangère, §3.25 point 7) : `rayon-core` avec `join`, **0 allocation**, **79,8 % (D1) et
82,4 % (D2) d'efficacité à 8 threads** ; ses allocations viennent de `scope` (200 par frame), pas de
`join` ; `chili` alloue de 4,3 à 75,7 fois par frame. La barre est donc chiffrée, dans le même harnais (au moins aussi bien que
la meilleure, au p50 et au p99, avec zéro allocation). Si la barre n'est pas tenue après
l'implémentation, un amendement rouvre le choix. **Réversible** : aucune autre crate ne
voit les files, les workers ni le sommeil ; les autres designs ne voient que `Scheduler`,
`AttachedThread`, `FrameTask`, `TaskContext`, `TaskKind`, `WorkerLocal` et les tickets.
Passer à une bibliothèque ne toucherait que l'intérieur de `t3dd_tasks`, avec deux
limites écrites : l'arène deviendrait locale au thread (forme C de `core.md`), et les
bandes se feraient par plusieurs pools.

### Les autres choix

| Choix | Candidates (lues le 2026-11-17) | Retenue, et pourquoi | Ce que changer toucherait |
|-------|----------------------------------|----------------------|---------------------------|
| poser la classe d'un thread | `gdt-cpus` 0.2606.1 (cinq classes et le tourniquet, interface sûre, topologie sur trois systèmes) ; `qos-threads` 0.1.3 (deux classes seulement : initiée et utilitaire) ; `thread-priority` 3.1.1 (priorités POSIX seulement : sortirait le thread des classes) ; `dispatch2` 0.3.1 (sa fonction de classe est `unsafe`) ; `objc2-foundation` `NSThread::setQualityOfService` (sans effet sur un thread lancé : essai) | **`gdt-cpus`** : la seule qui pose les cinq classes derrière une interface sûre, et lit aussi la topologie sous Linux et Windows (sinon : lire `/sys` à la main, et sous Windows des appels `unsafe`). **Ce qu'elle n'offre pas** (source 0.2606.1 lu) : sous Linux, rien d'autre que la gentillesse (ni `uclamp`) ; sous Windows, rien d'autre que la priorité de thread (ni mode « Eco ») ; `current_affinity` lit le masque du **thread**, et sous Windows un seul groupe de 64 processeurs ; l'affinité dure ne traverse pas les groupes (l'affinité souple, si). Ce design s'en tient à ce qu'elle offre (§3.3, §3.4) ; le reste est pesé en « Frontières non Rust » | l'intérieur de `apply_class_to_current_thread` et de `read_topology` (`t3dd_topology`) |
| relire la classe (EX-13) | `objc2-foundation` 0.3.2 `NSThread::currentThread().qualityOfService()` (fonction sûre ; essai : relecture exacte) ; `gdt-cpus` (rend ce qui a été demandé, ne relit pas) ; priorité POSIX par `thread-priority` (toujours 31 : ne relit rien) ; aucune autre trouvée | **`objc2-foundation`** ; P2 tirera `objc2` de toute façon pour Metal et la fenêtre | l'intérieur de `current_thread_class` |
| lire les clés de topologie propres aux systèmes d'Apple (cœurs disponibles, caches par niveau ; macOS, iOS, iPadOS, §3.23 point 10) | `sysctl` 0.7.1 (déjà retenue par `core.md`) ; `gdt-cpus` | **les deux** : `gdt-cpus` pour la structure, `sysctl` pour `logicalcpu` (disponibles) et les caches par niveau | l'intérieur de `read_topology` |
| état d'énergie | `objc2-foundation` `NSProcessInfo` (`isLowPowerModeEnabled`, `thermalState` : fonctions sûres, essai) | **retenue** | l'intérieur de `read_energy_state` |
| file globale | `crossbeam-queue` `ArrayQueue` (fixe, sans allocation après création ; sous forte dispute, son attente finit par céder le processeur, lu dans `crossbeam-utils` 0.8.23) ; `crossbeam-deque` `Injector` (un bloc alloué tous les 63 éléments) | **`ArrayQueue`**, par le `BoundedQueue` de `core.md` ; la cession sous dispute est mesurée (`prep-ordonnanceur` C3) ; repli si elle coûte trop : une file bornée à nous sur `AtomicU64`, en Rust sûr | l'intérieur de `BoundedQueue` |
| file locale de vol | `crossbeam-deque` `Worker` (grandit et rétrécit en allouant) ; la nôtre, fixe, sur `AtomicU64` | **la nôtre** : zéro allocation garantie, rien de `unsafe` (essai) ; `prep-ordonnanceur` C donne le temps de `crossbeam-deque` comme barre | un module de `t3dd_tasks` |
| sommeil et réveil | `std::thread::park`/`unpark` ; `crossbeam-utils` `Parker` (verrou et condition) ; `parking_lot_core` (verrou de la plateforme sous macOS) | **la bibliothèque standard** : sans verrou (§3.9) | un module de `t3dd_tasks` |
| emprunts vérifiés à l'exécution dans l'ECS | `atomic_refcell` 0.1.14 (essai : refus sans attente) ; `RwLock::try_read`/`try_write` de la bibliothèque standard (sans attente aussi, mais c'est un verrou par son nom et son type) | **`atomic_refcell`**, acceptée par `ecs.md` (déclarée au `Cargo.toml` racine par la passe `core-L0b` ; reprise par `ordonnanceur-L0` dans les manifestes des deux crates) | l'intérieur du stockage de l'ECS |
| vérification des files sans verrou | `loom` (vérificateur de modèle des entrelacements), en dépendance de test seulement | **retenue**, 0.7.3, en dépendance de développement seulement (tests de la file fixe, du protocole de sommeil, du cache de graphes, de la libération des anciens graphes ; §12). Ce vérificateur rend une barrière `SeqCst` plus forte que la règle du langage : pour un protocole qui tient par ses barrières, la preuve à la main, écrite avec les seules règles de C++20, fait foi, et le modèle garde ce qu'il prouve sans cette force, et la recherche des fautes, qui sont toujours réelles (amendement 31 point 37) ; chaîne contrôlée (tableau suivant) ; déclarée une fois, par la section « Foundation » de `core.md`, et reprise ici par `workspace = true` | tests seulement |

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). Résolu le
2026-11-17 dans un projet d'essai hors du dépôt, toolchain 1.99.1 ; `cargo deny` 0.21.0
avec le `deny.toml` du dépôt : **bans ok, licenses ok, sources ok**, 38 paquets toutes
cibles (avec `bumpalo`, `crossbeam-queue` et `sysctl` déjà retenues par `core.md`).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `gdt-cpus` | 0.2606.1 | `default-features = false` | MIT OR Apache-2.0 | `bitflags` ; `libc` (Linux, macOS) ; `windows` 0.62.2 et sa famille (Windows) ; `raw-cpuid` (x86-64) : toutes dans la liste blanche | admise |
| `objc2-foundation` (systèmes d'Apple, `cfg(target_vendor = "apple")`, amendement 1) | 0.3.2 | `default-features = false`, `std`, `NSThread`, `NSObjCRuntime`, `NSProcessInfo` | MIT | `objc2` 0.6.5, `objc2-encode` 4.1.0 (MIT) | admise |
| `objc2` (systèmes d'Apple, `cfg(target_vendor = "apple")`, amendement 1) | 0.6.5 | `std` | MIT | `objc2-encode` | admise |
| `sysctl` (systèmes d'Apple que la crate porte : `cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos", target_os = "visionos"))`, comme `core.md` §10, amendement 1) | 0.7.1 | défaut | MIT | contrôlée par `core.md` | admise |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | `crossbeam-utils` | admise (par `core.md`) |
| `atomic_refcell` (pour `ecs.md`) | 0.1.14 | défaut | Apache-2.0 OR MIT | aucune | admise |
| `rustix` (seconde passe ; Linux seulement, `[target.'cfg(target_os = "linux")'.dependencies]`) | 1.1.6 | `default-features = false`, `thread`, `std` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (docs.rs, lu le 2026-11-18) | `bitflags`, `linux-raw-sys` (même licence), `libc`, `errno` : liste blanche d'après leurs pages ; **résolution et `cargo deny` à refaire par `core-L0b`** (aucun `cargo` lancé par cette passe) | admise sous réserve de ce contrôle ; la marge de minuterie des threads de service (§3.23, point 5) ; peut-être déjà tirée par une autre dépendance, `core-L0b` le dira |
| `allocation-counter` (feature `allocation-probe`, tests seulement) | 0.8.1 | aucune | MIT/Apache-2.0 | aucune | admise (par `core.md`) |
| `loom` (dépendance de développement) | 0.7.3 | défaut | MIT | `generator` 0.8.12 (MIT/Apache-2.0), `scoped-tls` (MIT/Apache-2.0), `tracing` et `tracing-subscriber` 0.3.23 (MIT), `matchers`, `sharded-slab`, `nu-ansi-term` (MIT), `regex-automata`, `regex-syntax`, `thread_local`, `smallvec` (MIT OR Apache-2.0), famille `windows` (MIT OR Apache-2.0) : `cargo deny` 0.21.0 du 2026-11-17, même `deny.toml`, 70 paquets avec elle : **bans ok, licenses ok, sources ok** | admise, tests seulement |

Aucun écart à la stack imposée : elle n'impose rien pour l'ordonnanceur.

### Frontières non Rust

**Aucune crate-frontière demandée par ce design.**

Recherche faite le 2026-11-17 (DEC-083), pour chaque appel au système dont l'ordonnanceur
a ou aurait besoin :

| Appel | Pistes cherchées (sources lues, date) | Résultat |
|-------|----------------------------------------|----------|
| poser la classe du thread courant | registre de Cargo : `gdt-cpus` (https://crates.io/crates/gdt-cpus, source 0.2606.1), `qos-threads` (https://crates.io/crates/qos-threads, 0.1.3), `thread-priority` (3.1.1), `dispatch2` (0.3.1), `objc2-foundation` (0.3.2) ; documentation d'Apple (§8) | **`gdt-cpus`, interface sûre** : aucune frontière |
| relire la classe | mêmes pistes, essai compilé | **`objc2-foundation`, fonction sûre** : aucune frontière |
| lire la topologie et l'état d'énergie | `sysctl` 0.7.1, `gdt-cpus`, `objc2-foundation` `NSProcessInfo` | interfaces sûres : aucune frontière |
| poser l'étiquette d'affinité | aucune bibliothèque à interface sûre trouvée (`gdt-cpus` dit, dans son source, que l'épinglage n'est pas pris en charge sous Apple Silicon et ne pose pas l'étiquette) | **non utilisée** : l'en-tête du système la dit expérimentale ; son effet n'est pas établi (spec 6.9) ; aucun besoin en P1 |
| numéro du cœur courant | aucune interface sûre trouvée | **non utilisé** : sans épinglage, un numéro ne dit rien d'utile (§3.3) ; `prep-ordonnanceur` A reconnaît le type de cœur à la vitesse, sans lui |
| décalage relatif libre dans une classe | `gdt-cpus` n'offre que 0 et −4 (interactive) | **non utilisé** en P1 ; à demander si une mesure le justifie |
| politique de contrainte de temps, groupe de travail du système | aucune interface sûre trouvée | **hors de P1** : l'audio (P6b) en aura besoin ; `audio.md` fera le dossier |
| s'abonner aux notifications de mode d'énergie et d'état thermique (macOS) | `objc2-foundation` 0.3.2 (source lue : les deux noms de notification existent, mais `addObserverForName_object_queue_usingBlock` et `addObserver_selector_name_object` sont `unsafe`) ; registre de Cargo et recherche sur le web du 2026-11-17 (liaisons de bas niveau seulement) | **non utilisé** : la relecture au point de service suffit et ne coûte aucun réveil (§3.15) ; une crate-frontière se demanderait seulement si une mesure montrait qu'un changement d'énergie doit être suivi plus vite qu'à la frontière suivante |
| borne d'utilisation d'un thread sous Linux (`uclamp`, champs de `sched_setattr`) | `gdt-cpus` 0.2606.1 (source lue : ne pose que la gentillesse, aucune occurrence de `uclamp`) ; recherche sur le web du 2026-11-17 : aucune bibliothèque à interface sûre dédiée ; `uapi` 0.2.13 expose l'appel brut (https://rust-digger.code-maven.com/src/uapi-0.2.13/tests/sched4.rs) ; `zerodds-rt-linux` 1.0.0-rc.3 enferme ses appels dans un module `unsafe` sans que la prise en charge de `uclamp` soit établie (https://docs.rs/crate/zerodds-rt-linux/1.0.0-rc.3/source/src/syscalls.rs) ; `preempt-rt` renvoie à `libc::sched_setattr` (https://docs.rs/crate/preempt-rt/0.4.3/source/src/lib.rs) ; référence du noyau : https://man.he.net/man2/sched_setattr | **non utilisé** : il faudrait une crate-frontière (`sched_setattr` par `libc`), pour un effet que l'on ne peut pas mesurer ici (Linux n'est pas exécutable) ; DEC-083 ne l'admet qu'en dernier recours, mesure à l'appui ; l'affinité au niveau rapide (§3.4) oriente le placement sans elle. À rouvrir avec une machine Linux à deux niveaux, si le banc « affinité » montre qu'elle ne suffit pas |
| mode « Eco » d'un thread sous Windows (`SetThreadInformation`, `ThreadPowerThrottling`) | `gdt-cpus` (source lue : seulement `SetThreadPriority`) ; recherche sur le web du 2026-11-17 : `win32-ecoqos` 0.6.0 enveloppe l'appel, mais par numéro de thread du système, avec un appel `unsafe` à l'intérieur et sans audit connu (https://docs.rs/win32-ecoqos/0.6.0/src/win32_ecoqos/thread.rs.html) ; documentation de l'appel : https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-setthreadinformation | **non utilisé en P1** : Windows n'est pas exécutable ici ; `win32-ecoqos` est la première candidate à peser (DEC-102 : capable, rapide, réversible) quand une machine Windows permettra d'en mesurer l'effet ; aucune crate-frontière demandée |
| unités permises au processus (masque, quota) | `std::thread::available_parallelism` (bibliothèque standard : masque et quotas cgroup v1 et v2 sous Linux, documentation au commit `58cf8f9c35`) ; `gdt-cpus` `current_affinity` (Linux, Windows) | interfaces sûres : aucune frontière |
| **seconde passe** : drapeaux « alloué à un autre processus » des ensembles de processeurs (Windows) | recherche du 2026-11-18 : `windows`/`windows-sys` (`GetSystemCpuSetInformation`, `unsafe`) ; `windows-topology-sys` 0.2.0 (MIT, interface sûre, ne rend pas ces drapeaux, Windows 11 au moins, https://docs.rs/windows-topology-sys) ; le code de Firefox (C++, lu par résumé de recherche) | **absent en P1**, dit ; à la crate-frontière de Windows de P2 (§3.23) |
| **seconde passe** : nœuds mémoire sous Windows | `windows-topology-sys` 0.2.0 (même page) | **écartée comme défaut** (plancher Windows 11 et Windows Server 2025, échec au chargement ailleurs) ; un seul nœud supposé et dit en P1 |
| **seconde passe** : session de conseil de performance (Android) | `ndk` 0.9.0 (aucun module de conseil, https://docs.rs/ndk/latest/ndk/) ; en-tête C du NDK | **hors de P1** : la cale est vide ; P2/P7 feront le dossier DEC-083 |
| **seconde passe** : marge de minuterie d'un thread (Linux) | `rustix` 1.1.6, `thread::set_current_timer_slack`, fonction sûre (https://docs.rs/rustix/latest/rustix/thread/fn.set_current_timer_slack.html) ; `nix` (`sys::prctl::set_timerslack`) | **`rustix`, interface sûre** : aucune frontière |
| **seconde passe** : classe temps réel du son (groupe de travail d'Apple, MMCSS, rtkit, FIFO) | étude `etude-audio.md` §2.1 : `audio_thread_priority` (MPL-2.0, refusée par DEC-061) ; `thread-priority` 3.1.1 (MIT, couverture non établie) | **hors de P1** : la classe et son refus visible seulement ; `audio.md` (P6b) fait le dossier |
| **seconde passe** : état d'énergie et de chaleur sous Windows et Android | aucune bibliothèque à interface sûre relevée par l'étude ni par cette passe | **absent en P1**, dit par `task.topology.get` ; P2 (Windows) et P7 (Android) |

Bibliothèques retenues qui contiennent du `unsafe` :

| Bibliothèque | Ce qui la rend digne de confiance |
|--------------|-----------------------------------|
| `gdt-cpus` | **jeune** (créée le 22 mai 2025, soit environ dix-huit mois, et 102 373 téléchargements selon le registre de Cargo le 2026-11-17) : c'est un risque (§13). Son `unsafe` est petit et lisible : 16 occurrences dans son module macOS (13 pour les classes et priorités, 3 pour la lecture des clés), chacune commentée ; nous n'en appelons que deux fonctions, enfermées dans `t3dd_topology` |
| `objc2`, `objc2-foundation` | projet de référence des liaisons Apple en Rust, base de `winit` et de l'écosystème Metal ; P2 en dépendra de toute façon |
| `crossbeam-queue`, `crossbeam-utils` | projet crossbeam, base de la concurrence de l'écosystème |
| `atomic_refcell` | 16,7 millions de téléchargements, dépôt de Mozilla (https://github.com/mozilla/atomic_refcell) |
| `sysctl` | retenue par `core.md` ; son `unsafe` enveloppe l'appel `sysctlbyname` du système et la conversion des valeurs ; nous n'en lisons que des clés entières par nom, dans `t3dd_topology` et `t3dd_alloc` |
| `loom` | projet Tokio, outil de référence pour vérifier les structures sans verrou en Rust ; tests seulement, jamais dans un binaire livré |
| la bibliothèque standard (`park`, `unpark`) | — |

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **`rayon-core` comme ordonnanceur** | la plus éprouvée ; offre la portée qui laisse emprunter le monde | verrou et condition à chaque sommeil et réveil d'un worker ; un thread extérieur (le conducteur) attend sur un verrou ; `scope.spawn` alloue ; aucune bande de priorité ; 32 cessions du processeur avant de dormir ; la boucle n'est pas à nous, donc l'arène (a) devient locale au thread (§10). Gardée comme barre de vitesse (`prep-ordonnanceur` D) |
| **`chili`, `forte`** | ordonnancement par battement, coût par tâche très bas | `chili` : verrou global pour partager le travail, un thread de battement hors de l'ordonnanceur ; `forte` : en bêta, 3 300 téléchargements. Leur idée (découpage à la demande) est gardée pour plus tard (§8) |
| **Un exécuteur asynchrone** (`bevy_tasks`, `async-executor`, `tokio`) | un modèle connu de l'écosystème | une tâche allouée par lancement ; aucun ordre de priorité ; `commandes.md` refuse déjà un exécuteur dans l'hôte |
| **GCD (`dispatch_apply`) par `dispatch2`** | conseillé par Apple, connaît les cœurs | ses threads sont hors de l'ordonnanceur (règle des threads), propre à Apple (rien pour Linux et Windows), aucune bande commune, la boucle n'est pas à nous |
| **Une portée à nous dans une crate-frontière** (effacer la durée de vie d'un emprunt et garantir la jointure, comme le font les bibliothèques de portée) | emprunter le monde sans vérification à l'exécution | `unsafe` pour un gain de quelques opérations atomiques par bloc ; DEC-083 et DEC-086 ne l'admettent qu'en dernier recours, mesure à l'appui : la voie sûre existe et se mesure (§3.8) |
| **`std::thread::scope` à chaque étape** | une portée sans `unsafe` | crée et détruit des threads à chaque étape (un appel au système et une pile par thread et par étape), aucune arène gardée, aucune classe |
| **Les données du monde passées par propriété** (déplacer les colonnes dans les tâches puis les rendre) | sûr, sans emprunt | plusieurs lecteurs d'une même colonne en parallèle exigent un partage, donc un compteur de références ; plus lourd et moins lisible que l'emprunt vérifié |
| **Fibres** | attendre dans une tâche sans bloquer | `unsafe` ou assembleur pour commuter les piles ; l'arène et l'anneau du journal sont liés au thread ; inutile puisque l'attente dans une tâche est interdite (§3.10) |
| **Sur-souscription** (un thread de réserve quand un worker bloque) | tolère le code qui bloque | c'est le défaut `TSK-F5` : plus de threads, commutations, migrations ; ici on n'attend pas dans une tâche |
| **Un thread nommé par rôle avec ses files** | une donnée liée à un thread | deux mondes de files (`TSK-F3`) ; remplacé par le thread attaché dans le même ordre de prise |
| **Priorités POSIX ou tourniquet par défaut** | priorité fixe, sans décroissance | sort le thread des classes pour de bon, et la classe est le seul levier documenté vers les cœurs ; gardé comme réglage, mesuré (`prep-ordonnanceur` A) ; le mainteneur a gardé la classe du système par défaut (question 2, DEC-108) |
| **Épingler les threads** | placement garanti | rien de documenté ne l'offre sous macOS (spec 6.9) ; conçu pour Linux et Windows seulement |
| **Une file globale unique, sans files locales** | la plus simple | dispute de tous les workers sur la même ligne à chaque tâche |
| **Des files qui grandissent** (`crossbeam-deque`) | jamais pleines | allouent en régime établi ; une file fixe avec débordement vers la file globale, puis la règle par poseur de §3.6, ne perd rien |
| **Recompiler le graphe à chaque frame** | aucune gestion de version | allocations et tri à chaque frame : le défaut `TSK-F2` en pire |
| **Remettre à zéro tous les compteurs du graphe à chaque frame** | simple | un passage sur tous les nœuds par frame ; chaque nœud remet les siens en finissant, sans coût de plus |
| **Liste des dormeurs sous verrou** | simple | un verrou sur le chemin du réveil ; remplacé par un masque atomique |
| **Une rotation en nombre d'itérations** | sans lecture d'horloge | sa durée dépend du cœur et de sa fréquence (`TSK-F11`, CL-16) ; bornée en temps ici |
| **Le vol par groupe de cache sous macOS** | localité des données | rien ne relie un worker à un groupe sans épinglage ; inutile sous macOS, conçu ailleurs |
| **Un thread minuteur dédié** | simple | un thread de plus, qui se réveille ; remplacé par le gardien du temps (§3.9) |
| **Prêter l'entrée possédée aux participants** (première passe : un emprunt partagé par participant et par exécution, le dernier qui rend dépose) | une seule entrée pour tout le graphe | essai `lend-essai` : en gardant l'emprunt jusqu'au repos, le retour d'une étape attend la fin d'un lot d'une autre exécution ; en le rendant à chaque changement d'exécution, il n'attend plus (essai, pas une mesure), mais deux opérations atomiques partagées par changement restent, et il n'offre toujours pas `&mut` ; remplacé par la forme commune de §3.8 |
| **La possession partagée du monde tenue par la boucle des workers** (`ecs.md` §3.9, texte actuel) | une seule copie par worker | la boucle devrait connaître chaque monde et le renouveler à chaque installation ; tenue par le nœud de système depuis la liaison de son graphe, elle ne coûte rien de plus et la boucle reste ignorante du monde (§13) |
| **Une part fixe des cœurs par niveau** (« niveau 0 → frame, niveaux suivants → service », première passe) | simple sur la machine de mesure | sur une machine à 2 cœurs rapides et 8 lents, deux workers pour l'image et six cœurs sans emploi ; sur trois niveaux, les gros cœurs du niveau 1 au fond ; remplacée par la règle sur les unités permises et la capacité (§3.3) |
| **Compter tous les cœurs de la machine** (ou `available_parallelism` seul, partout) | une seule lecture | un conteneur, un masque, une machine virtuelle ou un quota donnent moins de cœurs au processus que la machine n'en a ; et sous Windows au-delà de 64 processeurs, ce nombre peut être faux dans les deux sens (§3.3) |
| **Un plafond de workers de service tiré des puces Apple** (4, première passe) | correspond à la machine de mesure | une valeur supposée du matériel (DEC-105) ; remplacé par la règle |
| **Un nombre de rotation par plateforme** | aucune mesure au démarrage | ne suit ni la fréquence, ni la machine virtuelle, ni le mode d'énergie ; remplacé par l'étalonnage au démarrage, avec repli (§3.9) |
| **Poser tous les lots d'un nœud d'un coup** (première passe) | le plus simple | à 64 participants, un nœud remplit une file ; à 256, il déborde à chaque nœud ; remplacé par la plage coupée à la demande (§3.7) |
| **Évaluer les plans des racines chez le conducteur** (seconde passe) | un pas vide finissait sans réveiller personne | le conducteur paierait un temps qui croît avec le nombre de systèmes, et sa borne de cycle ne tiendrait plus ; inutile : la racine d'un pas est un nœud exclusif, une piste immobile s'endort, et l'enchaînement ramène un pas vide à un seul réveil par lot (`frame.md` §3.7, §3.7 ici) |
| **Fusionner à la compilation les nœuds exclusifs voisins** (repli de `frame.md`) | une barrière de moins quand aucun nœud parallèle ne les sépare | ne couvre pas le cas fréquent — des nœuds parallèles existent mais leurs plans valent zéro ce pas-ci — ; fait perdre le nom de chaque section dans les bilans et les durées ; l'enchaînement par l'emplacement de suite couvre les deux cas sans rien fusionner |
| **« Pas annulé » posé dans l'entrée** (repli de `frame.md` pour la pause) | aucun ajout à l'ordonnanceur | les nœuds suivants tournent encore (plans, barrières) une fois par pause ; `EndRun` ne coûte qu'un dépôt et ne demande rien aux autres nœuds |
| **`arc-swap` pour remplacer un graphe installé** | un échange de pointeur partagé sans verrou, éprouvé | une dépendance de plus, à `unsafe` interne, pour un échange qui n'a lieu qu'à l'installation ; la dernière référence pourrait tomber sur un worker et libérer le graphe dans une frame ; remplacée par la cellule d'emplacement, le cache par participant et la libération par une tâche de service (§3.7) |
| **Exécuter sur place toute tâche qui ne trouve pas de place** (passe précédente) | jamais d'attente, jamais de perte | le conducteur aurait exécuté une relecture de topologie, un worker de frame une tâche bloquante ; une boîte pleine perdait le lot d'un nœud lié ; remplacé par une règle par poseur et par bande, et une place réservée à l'installation pour les nœuds liés (§3.6) |
| **Traduire les classes par `uclamp` (Linux) et le mode « Eco » (Windows)** (passe précédente) | orienter vers les gros ou les petits cœurs comme la classe le fait sous macOS | `gdt-cpus` ne les offre pas ; il faudrait une crate-frontière pour un effet non mesurable ici (DEC-083) ; remplacé par l'affinité au niveau rapide (§3.4) |
| **Un port de fin en `&'static`** (seconde passe) | aucun compteur | une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite ; remplacé par l'inscription une fois en possession partagée (§3.8) |
| **Un réglage `task.topology.override`** (seconde passe) | décrire une autre machine sans passer par les réglages | deux façons de mentir au moteur sur la machine, dont l'une échapperait aux défauts dérivés ; remplacé par les faits donnés de `reglages.md` (§3.21) |
| **S'abonner aux notifications d'énergie par une crate-frontière** | apprendre le changement à l'instant | `unsafe` pour gagner au plus une frontière de frame ; la relecture au point de service ne coûte aucun réveil (§3.15) |
| **Une cinquième bande pour le fond des PNJ** (tuiles, chemins ; étude `etude-pnj-navigation.md` §8) (seconde passe) | un chemin urgent passerait devant un chargement | chaque bande coûte une lecture de masque à chaque recherche de chaque participant (§3.6) ; une voie de la bande `Deferred` ordonne et borne ces travaux, l'annulation les retire (§3.23, point 9) |
| **Épingler les workers sous Android** (seconde passe) | le placement de Linux | Google le déconseille : le système déplace les threads selon la charge ; le conseil de performance est la voie (§3.23, points 2 et 3) |
| **Lire les nœuds mémoire de Windows par `windows-topology-sys`** (seconde passe) | interface sûre, MIT | plancher Windows 11 et Windows Server 2025, échec au chargement ailleurs (sa documentation) : un moteur qui ne démarre plus sur un Windows plus ancien ; gardée pour P2 derrière une détection |
| **Une version GPU pour tout nœud** (seconde passe, DEC-173) | plus de travail que le répartiteur peut déplacer | la simulation qui doit être identique d'une machine à l'autre reste sur le processeur (DEC-173, DEC-174) : refusée sur un nœud au déterminisme exigé |
| **`audio_thread_priority` pour la classe du son** (seconde passe) | la bibliothèque que `cpal` emploie | MPL-2.0, refusée (DEC-061) ; la classe est écrite ici, sa pose par `audio.md` en P6b, après sa recherche (DEC-083) |
| **La tolérance des minuteurs par le système sous macOS et Windows** (seconde passe) | le système regroupe lui-même les réveils | appels `unsafe` seulement (`dispatch2`, `SetWaitableTimerEx`) ; notre gardien du temps regroupe les minuteurs à tolérance, sur toutes les plateformes (§3.23, point 5) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` | graphe de `p1-simulation` en régime établi ; fenêtre de comptage de `core.md` ; la sonde par tâche nomme la tâche fautive | `bench/alloc-frame` (`core.md`), feature `allocation-probe` | 0 |
| `C-4` | efficacité à 8 workers de frame sur la charge de l'ECS, sur la machine de mesure (C-4 est défini sur ses 8 cœurs performance), classes vérifiées par `task.thread.list` | `bench/ecs-scaling` (`ecs.md`) | ≥ 80 % |
| `C-8` | chaque commande `task.*` de §9 existe par le terminal, MCP et UTCP, avec la même réponse | test de parité de `commandes.md` | 100 % |
| `C-9` | chaque réglage `task.*` de §9 a un défaut (`machine = none` ou `derived`), des bornes, une description, se lit et s'écrit par les trois surfaces ; défaut déclaré = valeur effective sur chaque machine synthétique de `reglages.md` | test `settings_coverage` de `reglages.md` ; `declared_default_is_running_value` | 100 % |
| `C-10` (contribution, à partir de P3) | temps de frame CPU de l'ordonnanceur dans les scènes de comparaison : part du temps passée hors des systèmes (files, réveils, barrières) | bancs `cmp-*` à partir de P3 (`cmp-1`), lus avec le relevé par nœud de `task.graph.get` | aucun seuil propre : la part de l'ordonnanceur est publiée scène par scène, pour que C-10 (plus d'images par seconde qu'Unreal, lu avec C-11) sache ce qu'il lui doit |
| règle des nombres de workers (DEC-105) | `plan_workers` jouée sur la table de §3.3 et sur des topologies tirées au hasard (1 à 512 unités, 1 à 4 niveaux, quotas, masques, threads occupants) : nombres attendus, et toujours au moins un worker par famille, aucune unité permise sans emploi, frame ≥ la moitié des unités au-delà d'une | test (`rule-essai` en est le premier jet) | exact |
| suivre le matériel | topologie donnée qui change en marche (12 → 4 → 12 unités) pendant 1 000 frames : aucune frame perdue, aucune tâche perdue, les nombres suivent à la frontière suivante | test, avec des faits donnés (`setting.fact.simulate`, `reglages.md` §3.6) | exact |
| exactitude à toute échelle | toute la suite de tests de l'ordonnanceur jouée à 1, 2, 3, 64 et 256 participants forcés | test (exactitude, pas vitesse) | tous les tests passent |
| mêmes résultats | test « mêmes résultats » de §3.18 : 1, 2, 3, 8, 64, 256 participants et dix graines de mélange | test | empreinte identique au bit près |
| nœuds exclusifs et réarmement | `&mut` obtenu à chaque barrière ; n pas joués par réarmement ; deux nœuds exclusifs non ordonnés refusés à la compilation ; entrée prise par erreur : faute nommée et entrée rendue ; la règle « décompter avant de libérer » (course trouvée par `r1-essai`) tenue sous 10⁵ lots | tests (`r1-essai` en est le premier jet) | exact ; 0 allocation |
| fin anticipée | `EndRun` à la frontière au pas k d'un lot de n : k − 1 pas joués, horloge avancée de k − 1, aucun nœud suivant joué, entrée rendue avec `Ended`, lot suivant normal ; à 1, 2, 8, 64 participants | test (`chain-essai` en est le premier jet) | exact |
| enchaînement | lot de n pas où rien ne change : un dépôt en file et au plus un réveil par lot, aucun par pas ; tous les nœuds exclusifs d'un pas exécutés par le même participant ; des systèmes qui travaillent : la plage est répartie (au moins deux participants l'exécutent à 8) | test (`chain-essai`), compteurs de §3.17 | exact |
| rafales et troisième graphe (DEC-136, §3.22) | une piste à trois graphes : 1 000 rafales de 1 à 24 pas, entre des pas ordinaires et des services ; une rafale coupée par `Finish` puis reprise | test `burst_rearms_and_never_overlaps` (lot `ordonnanceur-L3`) | jamais deux des trois graphes en vol ; pas joués exacts ; base de versions strictement croissante à travers les rafales ; 0 allocation |
| pistes des canaux | 1, 16, 64 pistes d'un petit monde à 120 pas par seconde ; charge de 50 % et 80 % | `bench/ordonnanceur`, partie « canaux » (lot `ordonnanceur-L6`) | retard p99 de chaque piste ≤ un pas nominal sous 80 % de charge `[à mesurer]` ; écart entre pistes publié |
| base de versions | versions croissantes sur 1 000 pas, à travers les réarmements, les lots, et un graphe recompilé avec un autre nombre de nœuds | test | strictement croissantes |
| table des graphes et port | 20 000 pistes créées et retirées (deux graphes chacune) : la table grandit par segments hors exécution, reprend les emplacements, refuse au-delà de `task.graphs.limit` ; le compte de l'`Arc` du port inchangé pendant 1 000 frames | test | exact ; 0 allocation pendant les frames |
| débordements | files globales réduites à 4 emplacements par un réglage de test : une tâche de frame posée par un participant s'exécute sur place ; une tâche de fond posée par un worker de frame est refusée à l'appelant, jamais exécutée sur place ; le conducteur reçoit `RunRefused` avec son entrée ; un nœud lié ne perd aucun lot sur 10⁵ exécutions, boîte à la taille juste ; l'installation refuse une boîte trop petite | tests `frame_overflow_runs_inline`, `background_never_runs_on_frame_worker`, `overflow_never_runs_on_conductor`, `bound_batch_never_lost` | exact |
| installation d'un graphe | 10⁴ installations pendant que d'autres pistes tournent : chaque tâche voit un graphe complet ; l'ancien est libéré par une tâche de service, jamais par un worker, même quand un participant se repose pendant cette tâche (`a_rest_during_a_retirement_still_frees_the_graph`, `a_retirement_refused_by_a_full_shelf_still_frees_the_graph` et `a_retirement_on_a_full_reserve_still_frees_the_graph` ; modèle `retire_after_rest_frees_the_graph`, qui compte aussi les jetons en attente ; trouvés en faute : `retire_without_a_second_look_is_found`, `retire_without_fences_is_found`, `retire_with_a_plain_write_of_the_flag_is_found` et `retire_lowered_at_every_turn_is_found` ; amendement 31 points 30, points 32 et 33 ; `a_place_taken_again_never_holds_the_last_reference` et le modèle `retire_never_frees_what_a_place_taken_holds`, trouvé en faute sans l'annonce de la prise, amendement 31 point 36) ; compte inchangé sur 1 000 frames sans installation ; le graphe de service d'une piste remplacé par le conducteur entre deux lots, jamais `task.graph_busy` ; une piste qui naît a ses deux graphes liés et installés avant son premier lot ; un graphe non lié ne s'installe pas (refus du compilateur) ; une liaison refusée rend le graphe | tests `graph_reinstall_under_load`, `graph_count_steady`, `service_graph_replaced_between_lots`, `unbound_graph_cannot_be_installed`, `bind_refused_returns_graph` (sous `loom` pour le cache et la liste de retraits) | exact |
| module absent (ce design, avec des faux) | nœuds marqués par un `ModulePresence` à « absent » : plan jamais appelé, aucune tâche, aucun emprunt, nœud exclusif sauté ; après une liaison refusée, l'ancien graphe ne joue aucun nœud marqué absent | tests `absent_node_plans_nothing`, `refused_bind_keeps_absent_nodes_idle` (lot `ordonnanceur-L3`) | exact |
| changer le jeu de modules (avec S3, S6, le conducteur, l'hôte des modules) | rien ne bouge avant que les graphes soient compilés ; S3, S6 et le conducteur agissent au même point de service ; aucun pas ne joue un nœud d'un module arrêté, liaison refusée comprise ; le nœud exclusif de S5 saute le module arrêté par le S3 du même lot (S5 n'a pas de nœud par module) | tests `module_change_waits_for_graphs`, `stopped_module_node_plans_nothing` : **dans `t3dd_module`, au lot `core-L6`**, fusionné après les lots de ce design et après `frame-L3` | exact |
| réveiller ou garder | cent nœuds de magasin d'une ligne : aucun réveil ; huit nœuds de 10⁵ déplacements : au moins deux participants | tests `light_nodes_stay_on_one_worker`, `heavy_nodes_spread` | exact |
| barrière | surcoût d'une barrière **précédée de travail parallèle** sur la machine de mesure | `bench/ordonnanceur`, « barrière » | ≤ 5 µs p50, ≤ 30 µs p99 |
| pas vide | graphe du pas de `frame.md` (six nœuds exclusifs : 1, 4, 6, 8a, 8b, 10 ; nœuds parallèles à plan nul ; puis une série avec deux systèmes `exclusive` de plus), lots de 1 à 64 pas, à 1, 2, 4, 8, 12 participants, au rythme de 120 pas par seconde (`frame.md`, DEC-116 : 25 µs par pas font 3 ms de processeur par seconde) : CPU de tous les threads par pas (temps processeur du processus, lu par le côté machine commun des bancs, `bench/shared`), réveils par lot, dépôts en file par pas ; avec l'enchaînement, puis en le coupant (`task.chain_exclusive = off`, réglage de banc) pour chiffrer ce qu'il gagne | `bench/ordonnanceur`, « pas vide » | ≤ 25 µs de CPU par pas (seuil de `frame.md`) ; un réveil par lot |
| fond | §3.13 : chargement découpé en pas, avec et sans aide des workers de frame, pendant 120 pas et 120 images par seconde puis 60 ; retard du début d'étape | `bench/ordonnanceur`, « fond » | chargement plus court au-delà du bruit (DEC-130 ; l'ancien « au moins 2 fois » est retiré) ; retard ≤ budget du pas + 20 µs au p99 |
| fils matériels | §3.3 : une charge de calcul par blocs, cœurs comptés puis fils comptés | `bench/ordonnanceur`, « fils matériels » ; conçu, mesurable seulement sur une machine qui en a | le défaut `count_hardware_threads` suit le plus rapide au p99 |
| `C-5` (contribution) | `p1-simulation` immobile : piste endormie, aucun lot posé ni réveil (`frame.md` §3.10) ; sommeil coupé : CPU par pas où rien ne change, réveils par lot | `bench/scene-immobile-cpu` (`frame.md`) ; `bench/ordonnanceur`, « pas vide » | endormie : 0 lot, 0 réveil ; éveillée : un réveil par lot, ≤ 25 µs de CPU par pas, ≤ 20 ns par nœud sans travail |
| coûts par opération | budgets de §5 : suite, file locale, fin de nœud, nœud vide, vol, recherche vide, réveil, emprunt | **banc annoncé `bench/ordonnanceur`** (code du moteur ; après implémentation) | budgets de §5 ; et au moins aussi bien que la meilleure bibliothèque de `prep-ordonnanceur` D sur ses quatre charges |
| équilibrage | efficacité à 1, 2, 4, 8 participants sur la charge D1 et sur des lots de durées inégales | `bench/ordonnanceur` | ≥ 80 % à 8 ; sinon découpage à la demande (§8) |
| inversion | retard d'une tâche `Urgent` posée pendant que 8 participants exécutent des lots `Frame` ; budget de lot de 200 µs, puis le défaut à 120 images par seconde (520 µs) ; un lot fautif qui dure 2 ms | `bench/ordonnanceur` | ≤ budget de lot + 20 µs au p99 ; le lot fautif est nommé par `task.batch_overran` |
| aide des cœurs lents | `bench/ordonnanceur` D2 sur la machine de mesure avec `task.service_helps_frame` = `never` puis `steal` : p50, p99 et écart-type du temps de frame | `bench/ordonnanceur` | la règle `auto` passe à `steal` sur les machines à plusieurs niveaux **de capacité inconnue** (comme la machine de mesure) si p50 est meilleur au-delà du bruit, sans que p99 ni l'écart-type soient pires au-delà du bruit (règle commune de `bench/shared/src/noise.rs`, DEC-130 : aucun seuil relatif ; le seuil de 5 % est retiré le 2026-11-19) ; là où la capacité est donnée, la règle de §3.3 décide (DEC-105, point 4) |
| repos | 60 s sans frame, **avec les modules par défaut** (minuteur de la pression de `core.md` armé), puis sans aucun minuteur | `bench/ordonnanceur` | composition par défaut : réveils = somme des cadences déclarées (0,1 par seconde attendu), ≤ 1 par seconde (C-5 de `frame.md`) ; sans minuteur : 0 |
| emprunts | coût des emprunts vérifiés sur la charge de l'ECS, selon la taille des blocs | `bench/ordonnanceur`, après `prep-ecs` Q-ECS10 | avec l'emprunt du magasin pris une fois par nœud, le défaut de `ecs.md` §3.9 : **aucun coût lisible au-delà du bruit** face au témoin sans emprunts (DEC-130 ; le seuil de 1 % est retiré le 2026-11-19) |
| placement, réveil, files, bibliothèques, topologie, poids | bancs préparatoires (bibliothèques et appels de la plateforme seulement) | **`bench/prep-ordonnanceur`**, parties A à F (demande remise à l'agent qui conduit) | règles de la demande |

**Bancs préparatoires demandés** (`bench/prep-ordonnanceur/`, écrit par un agent de mesures,
sans logique du moteur ni `unsafe`). La demande complète, qui se lit seule, est
`docs/plan/P1-bancs-preparatoires/ordonnanceur.md` : charges, mesures, règles et replis.
Chaque choix qu'elle décide, et sa règle en une phrase (si la mesure tombe dans le bruit,
DEC-103, le repli écrit dans la demande s'applique). **Lecture selon DEC-130** : entre deux options
mesurées, aucun seuil relatif ; celle qui gagne au-delà du bruit (DEC-103) l'emporte, quelle que soit la
taille du gain, et dans le bruit le repli s'applique. Le banc publie cette lecture à côté de chaque règle
(champ `dec_130` de son résultat) : **c'est elle qui décide**. Les budgets absolus (5 µs, 50 µs, 20 µs,
90 %, 1 ms…) ne changent pas :

| Partie | Choix du design | Règle de décision |
|--------|-----------------|-------------------|
| A | classe des workers de frame (`task.frame_class`) | la classe interactive reste dans tous les cas (question 2 tranchée d'avance, DEC-108) ; si le tourniquet 47 donne à la fois au moins autant de tranches sur cœur performance à 8 threads et une vitesse p10 meilleure au-delà du bruit, quel que soit le gain (DEC-130), le chiffre est publié dans le rapport de P1 et le manuel dit ce que l'auteur gagne et perd à choisir `fixed_realtime` |
| A | classe des workers de service (`task.service_class`, sa règle dérivée) | `economy` (utilitaire) si, dans le mélange « moteur », la vitesse des 8 threads de frame ne baisse pas au-delà du bruit à côté des 4 de service (DEC-130) ; sinon arrière-plan, à condition que ses threads avancent |
| A | ce que la classe dit au système sur cette machine (risque de §13) | si moins de 90 % des tranches de 4 threads utilitaires tombent sur les cœurs efficacité, le design écrit que la classe n'oriente pas le service sur cette machine ; la règle des nombres (§3.3) ne change pas (DEC-105) |
| A | processus bridé (§3.3, risque) | si, lancé sous un plafond de classe du système, les workers relisent toujours « interactive » alors que leur vitesse tombe à celle des cœurs efficacité, le design ajoute la détection du bridage aux faits lus ; sinon la relecture de classe suffit |
| B | primitive de sommeil (§3.9) | `park`/`unpark` si le réveil coûte au plus 5 µs au p99 côté réveilleur, sans allocation ; p99 = le pire des trois paires aux durées 50 µs, 1 ms et 16 ms ; 200 ms indicatif ; sinon le design le dit, et la question devient un dossier DEC-083 |
| B | politique de réveil (`task.wake_policy`) | `chain` si 7 workers ne tournent pas plus tard qu'en `burst` au-delà du bruit (DEC-130) ; sinon `burst` |
| B | rotation du service (`task.spin_before_sleep_ratio.service`) | 0 sur une machine à cœurs lents, sauf si le réveil d'un worker de service y dépasse 1 ms au p50 |
| B4 | étalonnage de la rotation (§3.9) | **règle de §3.25 point 5, la seule** (DEC-130) : l'étalonnage actuel face à un étalonnage qui mesure un réveil après un court sommeil (50 µs ; la référence est la médiane de B1 à cette durée) ; la méthode la plus proche de B1 au-delà du bruit l'emporte, quelle que soit l'avance ; dans le bruit, l'étalonnage actuel reste ; seule la borne de 20 ms de durée reste un budget absolu. L'ancienne condition (± 30 % de B1 dans 90 % des démarrages, sinon 400 allers-retours) est **manquée** (0 % des démarrages, partie B4, commit mesuré `51bdf39`) et **remplacée** par cette règle (amendement du 2026-11-19) |
| C | files (§3.6, §10) | la file fixe et la file globale bornée restent si la file qui grandit alloue en régime établi, règle lue à n = 200 ou 1 000 (au moins une allocation sur les frames gardées) ; n = 32 et 64 publiés sans verdict ; au banc annoncé, notre file ne doit pas être plus lente que `crossbeam-deque` au-delà du bruit, par élément et par vol (DEC-130) ; si la file globale dépasse 20 µs au p99,9 à 12 producteurs, moins de producteurs la partagent |
| D | notre boucle face aux bibliothèques (§10, critère « rapide ») | les chiffres de `rayon-core` et `chili` deviennent la barre du banc annoncé : notre ordonnanceur doit faire au moins aussi bien que la meilleure, au p50 et au p99, sans allocation, ou un amendement rouvre le choix |
| E | cadence de relecture de la topologie (`task.topology.reread_interval_ms`) | 2 000 ms si la relecture complète coûte au plus 50 µs au p99 ; sinon seule la clé des cœurs disponibles est relue à cette cadence ; si même elle dépasse, 10 000 ms |
| E | effet du mode basse consommation (§3.3) ; le mainteneur bascule le mode lui-même pendant la mesure (accord du 2026-11-17), aucun agent ne le fait | si le mode ne change pas les cœurs disponibles, le design l'écrit et garde l'état thermique pour le journal ; sinon la règle suit le fait comme prévu |
| F | poids des dépendances | publié ; si `objc2-foundation` ajoute plus de 3 s au build à froid, le rapport de P1 le signale |

**Verdicts mesurés** (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère ; détail au §3.25) : A, classe de frame : `critical` reste, `fixed_realtime` publié (499 M contre 342 M) ; A, classe
de service : la règle commune donne `idle` (frame seule 502 516 127 it/s, écart interquartile 2 510 ; avec 4 utilitaires 502 098 565, écart interquartile 0 ; écart 417 562, bruit 5 020 : hors du bruit), **défaut pris en attendant la remesure au calme** (TM-1 du §13 ; l'ancienne question 7) ; le
complément de banc compare `economy`, `idle` et la combinaison ; A, orientation : l'utilitaire n'envoie que
7,3 % du service sur les cœurs efficacité (risque, §13) ; A, bridage : la classe relue ne suffit pas,
sonde de vitesse sur un worker au repos, second indice par la classe du thread principal ; B, primitive : budget de 5 µs manqué (6,96 à 83,8 µs), budget de 50 µs
manqué (660 µs) ; aucun dossier d'`unsafe` avant la remesure au calme (TM-5) ; B, plafond : 1/256 gardé ; B, politique : en chaîne
(repli) ; B, rotation du service : 0 ; B4 : gardé par le repli, étalonnage après un court sommeil à
comparer dans `ordonnanceur-L6` selon DEC-130 ; C : files à nous confirmées, C3 manque le budget de 20 µs (278,5 µs), règle
« moins de producteurs par file » déclenchée mais candidate (écart écrit) ; D : barre chiffrée, choix au banc annoncé ; E : 2 000 ms ;
E2 : nombre de cœurs inchangé, −16,5 % de vitesse, à remesurer sur secteur ; F : +0,18 s, rien à
signaler ; seconde passe (C4, C5, D2nd avec `forte` et `bevy_tasks`) : écrite, non mesurée ; file à blocs :
au banc annoncé. **Après la validation (DEC-223 ; ce n'est plus une condition de la porte)** : remesure au
calme de A (trois séries de service), Aprobe, A5, B, B4, C (série actuelle et série à producteurs et
consommateurs au plus égaux aux processeurs) et D ; E2 sur secteur ; seconde passe ; chaque résultat
tranche son point du §13 (« Points à trancher par la mesure »), avec le défaut qui y est écrit en
attendant.

**Tests unitaires et d'intégration prévus** : file fixe (pose, reprise, vol concurrent à 8
voleurs : chaque tâche exécutée exactement une fois, INV-1 ; épuisement ; essais sous
vérificateur de modèle des entrelacements) ; protocole de sommeil (aucun réveil perdu :
10⁶ cycles « poser au moment où l'autre s'endort ») ; graphe (même graphe pour le même
`GraphSpec` ; cycle refusé ; inversion de bande refusée ; nœud vide fini sur place ;
compteurs remis par chaque nœud sur 10⁴ frames ; imbrication : le nœud finit après ses
enfants ; jalon ; `run_graph_after`) ; « urgence d'abord » ; attente dans une tâche
refusée (`task.wait_inside_task`) ; tâche bloquante en bande `Frame` refusée ; voie à une
place : jamais deux à la fois, ordre de dépôt gardé avec prérequis ; minuteurs : aucun
réveil sans minuteur ; « un cœur » : un worker de frame et un de service sur une topologie
d'une unité, un lot de quatre pas et un travail de fond finissent ; étalonnage de la
rotation (valeur dans les bornes, repli quand la dispersion est forte) ; budget de lot et de
pas : dépassement compté et nommé ; « classe relue » sur chaque thread créé ; classe changée en marche ;
workers ajoutés et retirés en marche sans frame perdue ; **module éteint** : aucun nœud du
module dans `task.graph.get`, aucun minuteur à lui, aucun lot de lui posé ; conflit
d'emprunt rendu comme erreur nommée ; nombre de threads du processus égal à celui que
`task.thread.list` annonce (aucun thread hors de l'ordonnanceur, hors build instrumenté).

**Tests de compilation qui doivent échouer** : remettre à l'ordonnanceur un nœud qui
emprunte une donnée locale (E0597) ; le conducteur qui touche le monde après l'avoir
déplacé dans un lot (E0382, essai `r1-essai`).

Exemple : `examples/p1-simulation` (partagé par les designs de P1) ; ce design y apporte
le démarrage de l'ordonnanceur, l'attache du conducteur, l'exécution des graphes d'étape et
`task.*`.


**Tests et mesures de la seconde passe** (2026-11-18, §3.23) :

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| domaines (T-CPU-19) | les 30 topologies injectées, dont deux domaines de cache inégaux, deux et quatre nœuds mémoire, un téléphone à trois niveaux ; puis un tirage au hasard | `plan_workers_assigns_domains` (`ordonnanceur-L1`) | chaque worker dans un domaine ; aucun domaine sans worker s'il a des unités permises ; même résultat à chaque appel |
| vol par domaine | deux domaines injectés, workers placés ; files pleines d'un côté | `domain_first_steals_local_then_remote` (`ordonnanceur-L2`) | le voleur prend dans son domaine tant qu'il y a du travail, puis ailleurs après `task.steal_retries` échecs |
| lecture des domaines et de la capacité | textes d'exemple de `sysfs` (cache partagé, nœuds, `cpu_capacity`, fréquence maximale, listes `cpu_core`/`cpu_atom`) | `domains_read_from_sample_sysfs`, `capacity_fallback_chain_on_sample_sysfs` (`ordonnanceur-L1`, CI des trois systèmes) | domaines et capacités attendus ; maillon de la chaîne rendu |
| faits absents dits | une topologie Windows sans drapeaux d'allocation, une machine sans état d'énergie | `absent_facts_are_recorded` (`ordonnanceur-L1`, sur la valeur de topologie), puis `absent_facts_are_reported` (`ordonnanceur-L5`, qui porte `task.topology.get`) | la topologie garde chaque fait absent et sa raison ; `task.topology.get` les nomme |
| conseil de performance (T-CPU-18) | une cale d'essai qui enregistre ; 10⁴ lots ; une rafale annoncée | `perf_hint_receives_targets_and_actuals`, `perf_hint_empty_costs_nothing` (`ordonnanceur-L2`) | une durée par lot, la période visée suivie ; cale vide : même nombre d'opérations qu'avant, zéro allocation |
| fin de nœud (T-CPU-23) | 8 + 4 cœurs, famille lente qui aide | `bench/ordonnanceur`, partie « queue » (B4, `ordonnanceur-L6`) | gardée si la fin de nœud raccourcit au-delà du bruit, sinon retirée |
| minuteurs regroupés (T-CPU-24) | six minuteurs de périodes voisines, tolérance 1/8 | `timers_coalesce_within_tolerance` (`ordonnanceur-L4`) | réveils comptés plus bas qu'avec une tolérance nulle ; aucun minuteur hors de sa fenêtre ; ordre gardé |
| fond qui cède | état thermique posé à `hot`, puis `cool`, par un **double des faits** (le test pose l'état d'énergie que lit le fond, sans `setting.fact.simulate`, qui n'arrive qu'avec `reglages-L4`) | `background_yields_when_hot` (`ordonnanceur-L4`, avec le double) ; l'état posé est celui que remplit `setting.fact.simulate`, dont l'écriture est prouvée par les tests de `reglages-L4` : les deux couvrent le chemin, sans dépendance nouvelle | aucun nouveau pas de `Deferred` pris ; reprise au retour ; aucun pas perdu |
| fil « périphérique » (DEC-181) | un fil d'horloge et un fil d'appareil créés par `spawn_dedicated` | `peripheral_thread_declared_and_listed` (`ordonnanceur-L2`) | listés avec rôle, classe et occupation ; aucune tâche prise |
| classe temps réel du son | demande de `RealtimeAudio` sur un thread attaché | `realtime_audio_class_refused_with_reason` (`ordonnanceur-L1`, sur `apply_class_to_current_thread`), puis `realtime_audio_refusal_is_visible` (`ordonnanceur-L5` : le thread attaché vient de L2, le sujet et `task.thread.list` de L5) | refus rendu avec sa raison, repli posé et relu, `task.thread.class_refused` émis |
| version GPU (DEC-173) | un graphe avec un nœud libre qui en déclare une, puis un nœud au déterminisme exigé | `gpu_variant_declared_never_chosen_in_p1`, `gpu_variant_refused_on_deterministic_node` (`ordonnanceur-L3`) | la version est lue par `task.graph.get` et jamais choisie ; le second graphe est refusé à la compilation |
| profils de cœurs (T-CPU-22) | `bench/ordonnanceur` réglé à 2, 4 et tous les cœurs | `ordonnanceur-L6` | publiés |
| barre de D et files élargies (T-NON-11) | `forte` et `bevy_tasks` ajoutés à `rayon` et `chili` ; file à blocs contre Chase–Lev contre `crossbeam-deque`, sur peu de tâches et sur des millions | **B2 et B3, compléments de `prep-ordonnanceur` D et C** (fiche `docs/plan/P1-bancs-preparatoires/ordonnanceur.md`) ; **sans file à blocs publiée et admissible, C4 et C5 attendent `bench/ordonnanceur`** et le complément publie les autres formes (recommandation de la fiche, retenue) ; **`forte` épinglé à `=1.0.0-beta.2`**, la dernière publiée (2026-11-02, API de crates.io lue le 2026-11-18), la même que celle que ce design a lue ; l'auteur du banc signale une version plus récente | dans le bruit sur la charge réelle : Chase–Lev reste (DEC-130) |
| domaines, mesurés | vol par domaine contre vol au hasard, deux complexes ou deux sockets | `bench/ordonnanceur`, partie « domaines » (B5) | conçue, non mesurée : aucune machine |
| panique d'un système (troisième passe, DEC-204) | trois systèmes, l'un panique au pas 5 ; puis une panique dans un nœud du gabarit | `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order` (`ordonnanceur-L3`) ; `suspended_system_listed_and_resumed` (`ordonnanceur-L5`) ; banc `prep-panne-systeme` (taille, vitesse d'un graphe, durée de la récupération) | les autres tournent 100 pas ; sujet émis une fois ; emprunts rendus ; arrêt dans l'ordre pour le gabarit ; surcoût dans le bruit, sinon au mainteneur |
| cœur du son gardé (troisième passe) | topologies injectées avec et sans placement, un fil `RealtimeAudio` attaché | `audio_core_kept_free_of_frame_workers` (`ordonnanceur-L1`) | aucun worker de frame sur son cœur là où l'on place ; un worker de moins ailleurs |
| écriture de fond (troisième passe) | une tâche bloquante soumise pendant 1 000 pas | `blocking_write_never_runs_on_a_frame_worker` (`ordonnanceur-L4`) | jamais prise par un worker de frame |
| sonde de vitesse contre le bridage (mesures de `prep-ordonnanceur`) | horloge et classes d'essai ; résolutions de 1 ns, 100 ns et 100 µs ; ralentissement injecté ; lancement déjà bridé ; bridage léger posé après le lancement, avec et sans point de service sur le thread principal ; exécution ouverte sans fin ; sonde éteinte ; facteurs posés à l'envers | `throttle_probe_detects_injected_slowdown`, `throttled_from_start_seen_by_main_thread_class`, `probe_length_follows_clock_resolution`, `probe_loop_stops_at_threshold` (L1) ; `throttle_probe_never_runs_in_flight`, `stale_probe_makes_fact_absent`, `main_thread_class_reread_at_probe_rhythm`, `throttle_probe_off_costs_nothing`, `throttle_hysteresis_needs_consecutive_probes` (L2) ; `topology_get_reports_probe_age`, `release_not_below_slowdown_refused`, `no_main_thread_service_point_reported` (L5) ; `conductor_never_runs_the_probe` (`frame-L2`) | bridage vu après `confirmations` sondes ; la boucle dure au moins cent pas d'horloge et s'arrête au seuil ; bloquée à 100 µs ; jamais en vol, le fait absent au-delà de l'âge ; zéro instruction éteinte ; combinaison refusée ; classe du thread principal relue à son point de service, ou limite dite ; jamais chez le conducteur |
| zéro fil de travail (troisième passe, DEC-211, DEC-215) | `NoThreads`, `task.frame_workers = 0`, `task.service_workers = 0` ; un graphe de frame et un lot de service ; puis un appelant qui ne peut pas attendre | `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits` (`ordonnanceur-L2`) | tout tourne sur l'appelant ; zéro attente bloquante ; une tâche bloquante refusée |
| classe de l'éditeur pendant un jeu enfant (troisième passe) | hôte `editor` témoin, début puis fin d'un jeu enfant | `editor_lowers_its_class_while_child_plays` (`ordonnanceur-L5`) | classe posée puis reprise, relue ; aucun effet hors de l'hôte `editor` |
| fin d'une tâche et arrêt depuis un de ses fils (amendement 34) | le dernier `Arc<Scheduler>` lâché sur un worker, `stop` dans une tâche ; des tâches de la réserve qui paniquent sur un worker et hors de `pump`, une tâche bloquante qui panique, une attente traversée par une panique | les essais de l'amendement 34 point 13 (`tasks-fin-sans-blocage`) | l'arrêt revient, chaque fil finit ; l'attendeur reçoit `task.task_panicked` ; la réserve et les places bloquantes gardent leur compte ; le worker survit ; zéro allocation ; mêmes instructions sur le retour d'une tâche |

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures préparatoires (DEC-223, qui remplace l'ordre
de DEC-107). Chaque point qui attendait une mesure porte donc ici **le défaut que le code prend en
attendant** (l'option la plus probable d'après les mesures et essais déjà faits, sur la seule machine
de mesure, DEC-148), **le banc qui tranchera** et **la règle qui choisira**. Sauf mention, la règle est
DEC-103 et DEC-130 : l'option plus rapide au-delà du bruit de la règle commune (`bench_runner`)
l'emporte, sans seuil relatif ; dans le bruit, le défaut reste. Chaque défaut est un réglage déclaré, ou
une forme cachée derrière une interface de ce design (DEC-105) : changer d'option plus tard est un
changement de valeur ou d'un module interne, par amendement, jamais une réécriture. Aucun nouveau banc
n'est lancé avant la validation ; la série de nuit déjà prête (`prep-ordonnanceur`, commandes 6, 7 et 8,
et sa seconde passe) se lance quand le mainteneur le veut.

**Points à trancher par la mesure**

| # | Point | Défaut pris en attendant | Banc qui tranche | Règle |
|---|-------|--------------------------|------------------|-------|
| TM-1 | classe des workers de service (Q-S2 ; l'ancienne question 7 ; la lecture de « quatre pas d'horloge » contre le cas « sous la résolution », moins de 1,5 pas, de la règle commune) | `task.service_class = auto` : **`idle` sous macOS** sur une machine à niveaux plus lents (ce que la règle commune lit dans la mesure faite) ; `economy` sur les autres systèmes à niveaux plus lents ; `standard` sur un seul niveau (§3.4, §3.25 point 1, §9) | `prep-ordonnanceur`, commande 6 (`calm`) : A à tranches de 2 000 µs, Aservice (`economy`, `idle`, la combinaison) | DEC-103, DEC-130 ; dans le bruit, `economy`, **exception écrite** à « le défaut reste » : l'option en place au sens de DEC-103 est `economy` (le défaut d'avant la mesure et le repli de la règle A), et l'avertissement d'Apple sur l'arrière-plan fait revenir à elle sans écart lisible (§3.25 point 1) ; Aservice ne compte que si sa part calculée au calme perd au plus une tranche par image (§3.25 point 1), sinon A seule décide ; la combinaison n'entre dans le choix fermé que si elle gagne, par amendement |
| TM-2 | durée de l'étalonnage du rapport entre niveaux | `task.throttle.level_calibration_ms` = 20 | commande 6, Aprobe : cinq mesures de 20 ms contre une de 10 s | seul un écart « apart » au-delà du bruit change le défaut |
| TM-3 | marge du facteur de la sonde, qui absorbe aussi la sous-estimation du rapport par la mesure saturée (environ 5 % ici, estimation) | `task.throttle.factor_margin` = 0,25 | commande 6 (Aprobe, sans et avec charge) ; commande 8 (E2 sur secteur) | **ne peut que monter** : 0,25 reste si les phases sans bridage ne donnent aucune fausse alerte (une suite de `confirmations` sondes au-dessus du facteur) ; sinon la plus petite marge au-dessus qui n'en donne aucune |
| TM-4 | `-b` posé après le départ, non détecté de façon sûre | `task.throttle.confined_probes` = 0 : troisième indice écrit et coupé, limite écrite et dite par `task.topology.get` (§3.25 point 3) | commandes 6 et 7 (Aprobe, A5 sous `-c utility` et `-b`), avec la plus longue suite de sondes au-dessus du seuil de retour publiée par phase (complément de la fiche du banc) | le plus petit N sans fausse alerte dans les phases sans bridage qui voit `-b` ; aucun : 0 reste |
| TM-5 | primitive de sommeil et de réveil (l'ancienne question 6) | `park`/`unpark` de la bibliothèque standard, derrière `src/sleep.rs` (L2) | partie B au calme (commande 6) ; puis `atomic-wait` contre `park` dans `bench/ordonnanceur` (L6) | budgets absolus de 5 µs (réveilleur) et 50 µs (latence) au p99 ; entre primitives sûres, DEC-130 ; un dossier d'`unsafe` seulement si aucune ne tient le budget (DEC-083, DEC-086), qui revient alors au mainteneur |
| TM-6 | étalonnage de la rotation (B4) | l'étalonnage actuel (allers et retours à chaud) | B4 au calme (commande 6) ; partie « étalonnage » de `bench/ordonnanceur` (L6) | la méthode la plus proche de B1 au-delà du bruit ; dans le bruit, l'actuelle ; borne absolue de 20 ms |
| TM-7 | file globale partagée par tous les producteurs (C3) | une file globale par bande (§3.6) | C au calme, série actuelle et série à threads au plus égaux aux processeurs (commande 6) | budget absolu de 20 µs au p99,9 ; manqué par la seconde série aussi : moins de producteurs par file |
| TM-8 | une bibliothèque de tâches ou notre boucle (l'ancienne question 5) | **notre boucle** (lots L2 à L4) ; l'API de §4 ne nomme aucun type d'une bibliothèque (DEC-102) | `bench/ordonnanceur` (L6) face à la barre de D (`rayon-core` `join`, `chili`, puis `forte` et `bevy_tasks`) | DEC-130 au p50 et au p99, sans allocation dans la frame ; dans le bruit, notre boucle ; seul l'intérieur de L2 changerait (§3.25 point 7) |
| TM-9 | mode basse consommation | les nombres de workers suivent les cœurs disponibles, inchangés par le mode ; la sonde ne le prend pas pour un bridage | E2 sur secteur (commande 8) | la règle de §3.3 suit déjà les faits ; une fausse alerte renvoie à TM-3 |
| TM-10 | files de la seconde passe (T-NON-11) | Chase–Lev à plage coupée, file fixe, file globale bornée à nous | seconde passe de `prep-ordonnanceur` (C4, C5, D2nd), série de nuit ; file à blocs au banc annoncé | DEC-130 ; dans le bruit, Chase–Lev reste |
| TM-11 | aide des workers de frame au travail de fond | `task.frame_helps_background = between_runs` (§3.13) | `bench/ordonnanceur`, « fond » (L6) | retard du début d'étape ≤ budget du pas + 20 µs au p99 (absolu), sinon `loading_only` ; chargement pas plus court au-delà du bruit, `never` (l'ancien seuil « 2 fois » est retiré, DEC-130) |
| TM-12 | panique attrapée par système (DEC-204) | `task.panic.on_system = suspend`, profil `game-release` en `panic = "unwind"` (§3.24) | `prep-panne-systeme` (fiche écrite, banc pas écrit) | DEC-204 lue avec DEC-130 : surcoût dans le bruit, gardé ; hors du bruit, le choix revient au mainteneur avec la mesure |
| TM-13 | les réglages marqués `[à mesurer : bench/ordonnanceur, …]` de §9 (équilibrage, pas vide, inversion, fond, compteurs, piles, queue, domaines, affinité, minuteurs) et les budgets de §5 et §12 (barrière, pas vide, canaux, repos, aide des cœurs lents) | la valeur de la colonne « Défaut » de §9 ; les budgets écrits | `bench/ordonnanceur` (L6), et les bancs nommés à chaque ligne | DEC-130 entre deux valeurs ; les budgets absolus restent des budgets ; la lecture de la table de §9 est dite en tête de cette table |

**Défauts corrigés le même jour** (sans attendre de mesure) :

| Défaut | Où | Correction |
|--------|----|------------|
| la mesure du rapport entre niveaux ne retirait pas les boucles interrompues avant la coupure, comme le fait le banc | §3.25 point 3, §9 | retrait par `task.throttle.level_interrupt_factor` (2) au-dessus de la plus grande médiane des participants qui ont gardé au moins `task.throttle.level_least_durations` (64) durées ; aucun participant au minimum : fait absent, raison `no_participant_at_least_durations` ; tests L1 |
| trois cas de matériel que la coupure en deux groupes ne couvrait pas (fiche du banc, DEC-148) | §3.25 point 3 | trois niveaux ou plus : autant de groupes que de niveaux lus ; fils matériels : un participant par cœur physique ; mesure saturée : sous-estimation absorbée par la marge, TM-3 |
| `-b` posé après le départ laissé « ouvert » | §3.25 point 3 | conduite du moteur écrite ; troisième indice écrit et coupé (`task.throttle.confined_probes`), TM-4 |
| textes périmés : rapport de la boucle « environ 1,4 » (essais : 1,31 à 1,36) ; « le banc lit aujourd'hui `PROBE_ASSUMED_LEVEL_RATIO` = 4 » (retiré par le lot `29bf5cf`) ; seuil de 5,14 (4,11 × 1,25) sous `-b` (aujourd'hui 1,63 à 1,71) ; seconde passe « pas dans le banc » (écrite depuis `74d5c95`) ; « avant la porte » (DEC-223) | §3.25 points 3, 9, 10 ; §12 | chiffres et états mis à jour |
| un seuil relatif entre deux options (« chargement divisé au moins par 2 ») | §3.13, §12 | règle DEC-130 |
| une ligne de §3.4 qui disait `Idle` jamais employé par défaut, contre le défaut lu par la règle commune | §3.4 | la classe du travail de fond suit `task.service_class` (TM-1) ; le risque d'Apple est borné par §3.13 |

**Ce que les lots en attendent** : `ordonnanceur-L1` code la coupure en k groupes, le retrait des boucles
interrompues et un participant par cœur ; `ordonnanceur-L2` le troisième indice, coupé ;
`ordonnanceur-L5` déclare les trois réglages neufs et les raisons `no_participant_at_least_durations`,
`level_ratio_hardware_threads_not_told` et `confined_to_slow_cores_not_told_apart` dans
`task.topology.get`. Les noms des deux réglages de la mesure sont ceux que `reglages.md` déclare à côté
de `cpu.level_ratio` (même passe, autre architecte).

### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où

Source : la relecture de cohérence des designs soumis de P1, vérifiée point par point dans le texte
et, pour les chiffres, dans `bench/resultats/P1/prep-ordonnanceur.json` et
`bench/resultats/P1/prep-frame-attente.json`. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| le lot de service écrit en bande `Service`, contre `frame.md` (bande `Frame`, il tient le monde et arrête les pas) | §2, §3.6, §3.12 | bande `Frame` ; le vidage des caches n'est plus une tâche de la bande `Service`, c'est le nœud S5 du lot |
| Q-S2 lue « dans le bruit » avec un écart interquartile pris au seul mélange | §3.25 point 1, §9, §12, §13 (question 7) | vrais chiffres (502 516 127 it/s, écart interquartile 2 510, contre 502 098 565, 0 ; écart 417 562, bruit 5 020) : hors du bruit, la règle commune donne `idle` ; question 7 : (b) appliquer la règle, recommandé ; (a) garder `economy`, un écart à DEC-130 ; tranchée sur la remesure au calme de cette nuit |
| cinq nœuds exclusifs par pas | §3.7, §3.8, §5, §12, §13 | au moins six (1, 4, 6, 8a, 8b, 10), plus les systèmes `exclusive` ; banc « pas vide » sur six, puis avec deux systèmes `exclusive` ; le seuil de 25 µs est un budget absolu de C-5, inchangé |
| un pas jamais refermé sur `Ended` ou `Failed` | §3.7, §3.8 | le propriétaire de l'entrée referme dans son port de fin, sur le worker ; pour un pas : pause décidée avant d'ouvrir le pas, `World::abandon_step` sur `Failed` (`frame.md` §3.7, `ecs.md` §3.9) |
| « steal si p50 gagne ≥ 5 % » ; « < 1 % du temps des systèmes » | §5, §12, §13 | règle du bruit sans seuil relatif (DEC-130) ; emprunt du magasin une fois par nœud par défaut |
| rapport entre niveaux fixé à 4 sous macOS et iOS (DEC-105, DEC-148) | §3.25 point 3, §9 | `task.throttle.level_ratio` dérivé, mesuré par la méthode saturée avec la boucle de la sonde, après l'étalonnage de la rotation et jamais avec lui, remesuré seulement quand rien n'est en vol ; **aucun repli** (décision de l'agent qui conduit, DEC-142, DEC-105, DEC-148) : non mesuré, la sonde est bloquée (`level_ratio_unmeasured`), ou l'auteur pose le rapport par plateforme ; ce que le banc change ; `-b` posé après le départ : ouvert jusqu'à la mesure de cette nuit |
| forme du nœud S5 (un nœud par module, point ouvert) | §3.7, §13 | un nœud parallèle par magasin, puis un nœud exclusif pour les modules ; point fermé |
| troisième graphe sans lieur ni installeur | §3.22 | lié et installé par S6, lié par S2 pour une piste qui naît `predicting` ; `frame.resim.enable` attend le point de service suivant |
| règle de B4 écrite deux fois | §3.9, §12, §13 | une seule règle, celle de §3.25 point 5 ; la condition de ± 30 % est manquée et remplacée |
| noms et renvois | §3.6, §3.7, §3.12, §4 | `frame.service.budget_fraction` ; 8 192 pistes à deux graphes, 5 461 à trois ; trois temps au lieu de « installé à la frontière » ; l'emplacement tient l'`Arc<GraphBody>` né à la compilation, que `bind` atteint par `Arc::get_mut` et que `install_graph` déplace sans allouer ; `scene.load.max_concurrent` n'est pas `auto` ; liste fermée des codes complétée |
| chiffres et marques | §3.6, §3.9, §3.15, §3.25 point 2, §5, §9 | « à égalité à N = 1 » devient « non lisible » ; raccord des deux budgets de `unpark` ; marques `[à confirmer]` et `[à mesurer]` déjà tranchées retirées |
| contre-relecture : le repli de 4 du rapport entre niveaux | §3.25 point 3, §9, §14 | `task.throttle.fallback_level_ratio` retiré (décision de l'agent qui conduit) : non mesuré, la sonde est bloquée (`level_ratio_unmeasured`), l'auteur peut poser le rapport par plateforme ; test `probe_blocked_when_level_ratio_unmeasured` ; 4,11 nommé (noyau `chain`, note d'essai non publiée) |
| contre-relecture : un `Arc` créé à l'installation, donc une allocation chez le conducteur | §3.7, §4 | l'`Arc<GraphBody>` naît à la compilation ; `bind` par `Arc::get_mut` ; l'installation déplace l'`Arc` |
| contre-relecture : remesure du rapport sur tous les cœurs à chaque relecture | §3.25 point 3, §9, §14 | après l'étalonnage de la rotation, jamais avec lui ; remesure seulement quand rien n'est en vol, coupée par un lot posé, donc au chargement suivant ; tests en L1 et L2 |
| contre-relecture : `economy` écrit comme défaut à §3.4 et à L5 | §3.4, §14 | valeur ouverte, question 7 |
| contre-relecture : « le nœud S5 d'un module arrêté a un plan nul » | §12 | le nœud exclusif de S5 saute le module |

**Hors de ce design** : `core.md` (vidage du journal et relecture de la topologie hors du lot ;
budget de `install` comme part du lot ; fournisseur du fait `cpu.level_ratio`), `reglages.md`
(`task.throttle.level_ratio` sans repli, fait `cpu.level_ratio`) et `scene.md`
(`scene.load.max_concurrent` en une seule forme) ont été alignés par leurs auteurs le même jour.

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : les études verrouillées de l'audio, des effets visuels et du code de jeu (DEC-185, DEC-202,
DEC-204), et l'étude de l'éditeur (DEC-207) ; T-AUD-3, T-EFX-1, T-EFX-29, T-JEU-8, T-JEU-17, T-BUILD-1 amendé ;
pour les mesures, la fiche `docs/plan/P1-bancs-preparatoires/ordonnanceur.md` (« Dépouillement de la
mesure ») et les fichiers `bench/resultats/P1/prep-ordonnanceur.json` et
`bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`). Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| `prep-panne-systeme` : les cinq questions de sa fiche tranchées avant la mesure (taille : lecture stricte, tout écart au mainteneur, sans seuil, toujours présenté de la même façon ; masse de code de `prep-ecs`, puis l'écart réel de `p1-simulation` publié par LT6 et porté au mainteneur ; récupération sans seuil ; frontière par nœud à deux conditions ; pile capturée sans résolution) ; aucun lot n'attend le banc | §3.24 point 1, §9 | `task.panic.capture_backtrace` | `prep-panne-systeme` |
| DEC-204, T-JEU-8 : panique attrapée par système | §3.24 point 1, §4, §9 ; L3, L5 | `catch_unwind` par lot de système ; nœud suspendu au pas suivant ; `task.system_suspended`, `task.system.resume`, `task.panic.on_system` ; panique d'un nœud du gabarit : arrêt dans l'ordre | `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order`, `suspended_system_listed_and_resumed` ; `prep-panne-systeme` |
| T-BUILD-1 amendé : `unwind` pour le jeu livré, `abort` pour les outils et les bancs | §3.24 point 1 ; `workspace.md` §15.18 | profil `game-release` | `prep-panne-systeme` |
| T-AUD-3 : cœur du fil du son gardé | §3.23 point 7, §3.24 point 2 ; L1 | le cœur retiré du masque des workers de frame là où l'on place | `audio_core_kept_free_of_frame_workers` |
| T-JEU-17 : écriture de sauvegarde en fond ; la bande de fond `Deferred` sert `JobPriority::Background` (demande de `commandes.md`) | §3.24 point 3 ; L2, L4 | rien de neuf : la règle des tâches bloquantes, nommée ; le lot de la bande de fond et du « zéro fil » est `ordonnanceur-L2` | `blocking_write_never_runs_on_a_frame_worker` |
| T-EFX-1, T-EFX-29 : deux versions d'une tâche d'effets, budget à elles | §3.24 point 5 | rien de neuf : `gpu_variant` et le budget de famille de `frame.md` | `gpu_variant_declared_never_chosen_in_p1` |
| étude de l'éditeur (DEC-207) : une classe « éditeur / interface » | §3.24 point 4, §9 ; L5 | pas de bande de plus, ce n'est pas la bande de fond : processus à part ; `task.editor.class_while_playing` | `editor_lowers_its_class_while_child_plays` |
| mesures de `prep-ordonnanceur` (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère, DEC-148) | §3.25, §3.3, §3.4, §5, §9, §10, §12 | `task.service_class` : la règle commune donne `idle` sous macOS, valeur ouverte jusqu'à la question 7, tranchée sur la remesure au calme de cette nuit (combinaison candidate ; amendement du 2026-11-19) ; `frame_class` inchangé, gain du tourniquet publié avec sa réserve ; sonde de vitesse sur un worker au repos, avec hystérésis, extinction et table par plateforme ; budgets de réveil manqués et écrits ; 1/256, en chaîne, rotation du service à 0, relecture à 2 000 ms ; files confirmées ; barre de `rayon-core` chiffrée | tests de §3.25 point 3 ; remesures au calme |
| **classe du service et DEC-103, au mainteneur (question 7)** (corrigé le 2026-11-19 ; depuis : TM-1) : frame seule 502 516 127 it/s, écart interquartile 2 510 ; avec 4 utilitaires 502 098 565, écart interquartile 0 ; l'écart (417 562 it/s, 0,083 %) dépasse le bruit (5 020) : la règle commune (`bench/shared/src/noise.rs`) et celle du design (§12, ligne A) donnent **`idle`** ; garder `economy` serait un écart à DEC-130 et à la règle commune, que seul le mainteneur peut accorder ; l'ancienne lecture « dans le bruit » est retirée ; **la question se tranche sur la remesure au calme de cette nuit** (tranches de 2 000 µs pour A, 1 000 µs pour Aservice) | §3.25 point 1, §9, §12 | valeur de la règle sous macOS ouverte ; recommandé : `idle` | remesure de A et Aservice au calme |
| **candidate** : la classe du service par image (`idle` pendant qu'une image calcule, `economy` sinon ; drapeau « image en cours » publié par le conducteur, classe changée à la prise de tâche seulement si elle doit changer) | §3.25 point 1 | hors du choix fermé de P1 ; ne s'écrit pas à L5 ; entre au choix par amendement si le complément du banc la montre gagnante au-delà du bruit, avec le coût d'un changement de classe | complément de banc |
| **risque** : l'utilitaire n'oriente pas le service (7,3 % sur les cœurs efficacité à 4 threads, pour 90 % attendus ; l'arrière-plan les y envoie entièrement dans le mélange ; machine de mesure seulement) | §3.25 point 1 | la question 7 décide ; la combinaison est candidate | remesure de A au calme, trois séries |
| **question ouverte** (question 5 ci-dessous ; depuis : TM-8) : une bibliothèque de tâches ou notre boucle | §3.25 point 7, §10 | rien avant `bench/ordonnanceur` | `bench/ordonnanceur` |
| **question ouverte** (question 6 ci-dessous ; depuis : TM-5) : un dossier d'`unsafe` (DEC-083) pour une primitive de réveil, `park`/`unpark` manquant le budget de 5 µs au p99 (6,96 à 83,8 µs) | §3.25 point 4 | aucun dossier avant la remesure de B au calme ; pistes sans `unsafe` d'abord | remesure de B |
| **écart à la règle de ce design** : C3 manque le budget de 20 µs (278,5 µs au p99,9 à 12 producteurs, 20 threads pour 12 processeurs) ; la règle « moins de producteurs par file » est déclenchée et pas appliquée | §3.25 point 6 | candidate jusqu'à la remesure au calme, qui garde la série actuelle et en ajoute une à producteurs et consommateurs au plus égaux aux processeurs | remesure de C |
| B4 : un étalonnage qui mesure un réveil après un court sommeil | §3.25 point 5 ; L6 | amendement du banc, dans `ordonnanceur-L6` ; selon DEC-130, la méthode la plus proche de B1 au-delà du bruit l'emporte, repli sur l'étalonnage actuel ; seule la borne de 20 ms reste absolue | `bench/ordonnanceur`, partie « étalonnage » |
| T-NON-11 : seconde passe non mesurée (`forte`, `bevy_tasks`, file à blocs, C4, C5) (depuis : TM-10, écrite et à mesurer après la validation) | §3.25 point 10 | ni confirmé ni infirmé ; écrite, à mesurer après la validation (DEC-223) | complément de `prep-ordonnanceur` |
| DEC-211, DEC-215 : fournisseur de fils, zéro fil de travail, fil principal du navigateur sans attente | §3.24 point 6, §4, §9 ; L2 | `ThreadProvider` ; `task.frame_workers` et `task.service_workers` à partir de 0 ; `task.blocking_without_worker` ; coût natif nul | `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits` |
| remarque de la contre-relecture : `ordonnanceur-L6` attend les réponses de `prep-ordonnanceur` D | §14 | colonne « Dépend de » | — |

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : l'étude verrouillée `docs/references/etude-p1-ordonnanceur-frame.md` (§4, lots de
l'ordonnanceur ; §8 ; §9, questions tranchées par DEC-154), les lignes T-CPU-17 à T-CPU-24 et
T-NON-11 de `docs/regles/03-techniques-de-pointe.md`, DEC-142, DEC-148, DEC-173, DEC-181, et les
études du son, des PNJ, de la physique, de l'animation et des usages hors jeu. Le design reste
`SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-CPU-19, DEC-154 : domaines de cache et de mémoire, la règle en P1 | §3.23 point 1, §4, §9 ; `ordonnanceur-L1`, `L2` | domaines et nœuds dans la topologie, affectation pure, vol « domaine d'abord », 30 topologies injectées | `plan_workers_assigns_domains`, `domain_first_steals_local_then_remote`, `domains_read_from_sample_sysfs` ; B5 conçu |
| T-CPU-20 : CPU Sets sous Windows, chaîne de capacité sous Linux | §3.23 point 2, §10 ; L1, L5 | classe d'efficacité lue, drapeaux d'allocation absents et dits ; chaîne écrite | `capacity_fallback_chain_on_sample_sysfs`, `absent_facts_are_recorded` (L1), `absent_facts_are_reported` (L5) |
| T-CPU-18, DEC-154 : cale de conseil de performance | §3.23 point 3, §4, §9 ; L2 | `PerfHintSink`, vide par défaut ; Android en P2/P7 | `perf_hint_receives_targets_and_actuals`, `perf_hint_empty_costs_nothing` ; B10 conçu |
| T-CPU-23 : fin de nœud sur cœurs inégaux | §3.23 point 4, §9 ; L2, L6 | `task.tail_fast_only`, retirée si le banc ne la justifie pas | B4 |
| T-CPU-24 : minuteurs regroupés ; fond qui cède à l'énergie | §3.23 point 5, §4, §9, §10 ; L4 | tolérance par minuteur, marge de minuterie sous Linux (`rustix`), pause de `Deferred` | `timers_coalesce_within_tolerance`, `background_yields_when_hot` ; banc « repos » |
| relecture de conformité de la seconde passe | §3.23 point 5, §8, §9, §12, §14 | échelle thermique à nous et sa table par plateforme ; source de `park_timeout` dans Rust 1.100.0 ; tests par les commandes à L5 ; double des faits ; C4 et C5 attendent `bench/ordonnanceur` ; `forte` épinglé à `=1.0.0-beta.2` | `absent_facts_are_recorded`, `realtime_audio_class_refused_with_reason` |
| T-CPU-22 : profils de cœurs | §12 ; L6 | `bench/ordonnanceur` à 2, 4 et beaucoup de cœurs | L6 |
| T-NON-11 : ne pas changer ce qui est au meilleur niveau | §3.23, §8, §12 | rien ne change ; les bancs préparatoires C et D élargis le confirment | B2, B3 |
| DEC-181 : fil « périphérique », priorité haute pour l'horloge extérieure ; voies et travaux reprenables | §3.23 points 6 et 9, §4, §9 ; L2 | `DedicatedRole::Peripheral`, deux réglages de classe ; l'existant couvre l'écriture ordonnée des images et l'accumulation | `peripheral_thread_declared_and_listed` |
| étude du son : classe temps réel, par plateforme, refus visible ; dossier en P6b | §3.4, §3.23 point 7, §4, §9, §10 ; L1, L5 | `ThreadClass::RealtimeAudio`, table par plateforme, repli réglable | `realtime_audio_class_refused_with_reason` (L1), `realtime_audio_refusal_is_visible` (L5) |
| DEC-173 : une tâche peut déclarer une version GPU | §3.23 point 8, §4 ; L3 | `gpu_variant`, `determinism`, refus sur un nœud au déterminisme exigé | `gpu_variant_declared_never_chosen_in_p1`, `gpu_variant_refused_on_deterministic_node` |
| DEC-142, DEC-148 : tous les chemins écrits, rien supposé de la machine | §3.23 point 10 ; §3.4 (Android sans affinité) | table capacité, chemin par plateforme, repli, état ; faits absents dits | tests sur topologies et textes injectés, CI des trois systèmes |
| études des PNJ, de la physique, de l'animation | §3.23 point 9 | déjà couvert : voies et annulation, enfants d'un nœud, plans par groupe ; pas de cinquième bande | — |

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md`, l'étude
`docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| rafales | une rafale est une exécution ordinaire, `Urgent`, réarmée n fois ; base de versions croissante à travers elle | §3.22 (nouvelle) |
| troisième graphe | une piste qui prédit a trois graphes, jamais deux en vol | §3.22 |
| canaux | beaucoup de pistes, au plus un lot en vol chacune, durées lues par piste ; cible à mesurer | §3.22, §12 |
| réseau | threads dédiés, files bornées, nœuds par destinataire : les formes existantes | §3.22 |
| preuves | un test (`burst_rearms_and_never_overlaps`) et une partie « canaux » de `bench/ordonnanceur` | §12 |
| file entre deux pistes | la copie appariée passe par des voies `SpscRing` à un producteur et un consommateur, ordonnées par la marche liée ; la marche liée se règle dans le conducteur, dans les deux sens, sans `run_graph_after` (quatrième relecture) | §3.22 |
| état de l'art, techniques, export | une ligne d'état de l'art (rafales de correction) ; `T-NET-1` ; l'export | §8 |
| lots | aucun lot nouveau : un test de plus à `ordonnanceur-L3`, une partie de plus à `ordonnanceur-L6` | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Le design reste `SOUMIS` : il sera représenté avec les résultats de ses bancs préparatoires
(DEC-107). Les `[à mesurer : …]` sont inchangés ; aucune mesure n'est faite ici.

| Réponse | Sections touchées |
|---------|-------------------|
| Q1, DEC-108 : cœurs lents au fond, rapides à l'image ; un cœur au fond sur une machine de cœurs égaux ; tous chargent quand aucune image n'est en calcul | aucune : c'est déjà le design (§3.3, §3.13) |
| Q2, DEC-108 : garder la classe « interactive » du système pour les workers de l'image | §3.4 (rôles, « Poser ») ; §8 (état de l'art) ; §9 (`task.frame_class`) ; §11 ; §12 (règle de la partie A : le tourniquet n'est plus jamais pris par défaut, son chiffre est publié) |
| Q3, DEC-108 : prendre `gdt-cpus`, enfermée dans `t3dd_topology` | aucune : c'est déjà le design (§10, §14 `ordonnanceur-L0`) |
| Q4, DEC-108 : tous les cœurs rapides libres pour l'image, au moins la moitié de la machine | aucune : c'est déjà la règle de §3.3 |
| Le mainteneur basculera lui-même le mode basse consommation pendant la partie E de `prep-ordonnanceur` | §3.3 (table des sources) ; §12 (partie E) ; « Ce qui n'a pas pu être vérifié » |
| `docs/plan/P1-lots.md` point 26 : `ordonnanceur-L0` attend `core-L4` et `core-L5`, son manifeste nommant `t3dd_collections` et `t3dd_journal` | §14 |
| Lecture de conformité courte de `prep-ordonnanceur` : le placement selon la charge est une hypothèse tirée de l'essai à blanc, à confirmer par la partie A ; les chiffres de l'essai à blanc sont indicatifs (commit `79544ad`) et ne fondent aucune règle ; règles B et C recopiées telles que la demande les écrit | §3.4 (worker de service) ; §8 (état de l'art) ; §12 (B, B4, C) |
| DEC-116 (`frame.md` Q1) : 120 pas par seconde par défaut | en-tête ; §3.9 (plafond de rotation à 120) ; §3.13 (budget d'un pas de fond, travail de fond entre deux pas, banc « fond » à 120) ; §3.20 (budget de lot à 120) ; §5 (coût d'une piste éveillée) ; §9 (`task.spin_before_sleep_max_fraction`, `task.batch_budget_fraction`) ; §12 (« pas vide », « fond », « inversion » à 120) ; risques ci-dessous |
| Découpage en lots revu avec `docs/plan/P1-lots.md` (décisions de l'agent qui conduit le chantier, points 5, 11 et 13 de son §4) : identifiants de lots de sa table ; `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` dans `t3dd_module`, au lot `core-L6` ; dépendances nommées par lot (`commandes-L1`, `L2`, `reglages-L1`, `L2`) ; `ordonnanceur-L0` n'écrit plus `[workspace.dependencies]` : la section « Scheduler » tombe, ses quatre clés sont écrites par la passe `core-L0b`, qu'il attend | §3.7 (tests) ; §10 (`atomic_refcell`) ; §12 (deux lignes) ; §13 (attendu de `ecs.md`, point 8 ; dernière lecture de conformité) ; §14 |

**Écarts au brief et aux designs reçus.**

- **Pas de portée** : le brief prévoit qu'« une tâche qui emprunte des données de l'ECS
  repose sur une bibliothèque qui garantit cette portée ». Ce design n'en prend pas (la
  seule qui conviendrait, `rayon-core`, prend des verrous et alloue) ; les nœuds
  parallèles atteignent le stockage par la part reçue à la liaison de leur graphe et
  des emprunts contrôlés sans attente, les sections exclusives par des nœuds exclusifs
  (§3.8). Coût : deux opérations atomiques par bloc et par lot, et une barrière par section
  exclusive, mesurés ; gain : aucune règle du projet enfreinte, les accès non déclarés
  attrapés dans tous les builds.
- **Niveau (b) du contrat des arènes de `core.md` non offert** (conséquence directe) : le
  partage passe par `FrameBuffer`, `BlockOutput` ou `WorkerLocal`.
- **« Un worker par cœur physique » (T-CPU-4)** devient une règle sur les unités permises
  (§3.3) : la famille de frame a tous les cœurs rapides libres et au moins la moitié des
  unités, la famille de service le reste, au moins un. **« Affinité des threads
  critiques »** : **conçue sous Linux et Windows** (`task.pin_workers`, masque des niveaux
  rapides, §3.4), non mesurée faute de machine ; **écart sous macOS**, où aucun épinglage
  n'existe (spec 6.9) : remplacée par la classe, vérifiée par relecture, son effet mesuré
  (`prep-ordonnanceur` A).
- **Classes sous Linux et Windows** : seulement ce que `gdt-cpus` offre (gentillesse,
  priorité de thread) ; ni borne d'utilisation (`uclamp`) ni mode « Eco » de Windows, faute
  d'interface sûre (§10, « Frontières non Rust »). Sur ces systèmes, c'est l'affinité au
  niveau rapide qui oriente le placement, pas la classe.
- **Paramètres de la règle des workers en constantes** (§3.3) : une règle dérivée ne lit que
  des faits ; l'auteur règle les nombres, pas les parts.
- Le placement réel d'un thread critique n'est **pas garanti** (EX-6) : il est demandé,
  vérifié, mesuré, jamais imposé.

**Risques, et comment ils se lèvent.**

- `gdt-cpus` est jeune : si elle déçoit, le remplaçant est une crate-frontière de quelques
  appels, dossier DEC-083 à faire alors ; rien d'autre ne bouge (tout est dans
  `t3dd_topology`).
- **Ce qui ne se mesure qu'ailleurs** (DEC-105, point 4) : la lecture des quotas et masques
  sous Linux, la capacité des niveaux sous Linux, les groupes de processeurs et les objets
  de travail sous Windows, les fils matériels, les machines à trois niveaux. Tout est
  conçu, joué par le test de la règle sur des topologies injectées, et **non mesuré** ; la
  CI compile les chemins Linux et Windows. **Windows au-delà de 64 processeurs** : la
  bibliothèque standard peut sous-compter ou sur-compter (documentation de
  `available_parallelism`), un objet de travail peut limiter le processeur sans que le
  moteur le lise : risque écrit, à reprendre avec une machine de ce type.
- Le coût des emprunts dépend de la taille des blocs de `ecs.md` (64 Kio retenus) ; l'emprunt du
  magasin se prend une fois par nœud par défaut (`ecs.md` §3.9) ; si le banc « emprunts » lit encore
  un coût au-delà du bruit (DEC-130, sans seuil relatif), les emprunts de blocs se prennent par
  groupe de blocs contigus.
- Le surcoût des barrières : au moins six nœuds exclusifs par pas dans la forme de `frame.md`
  (1, 4, 6, 8a, 8b, 10, plus les systèmes `exclusive`). Quand
  rien de parallèle ne les sépare (ou que les plans sont nuls), ils s'enchaînent sur un même
  worker (§3.7) ; quand du travail les sépare, chacun coûte une barrière (≤ 5 µs au p50
  proposé). Le coût d'un pas vide n'est pas connu : `bench/ordonnanceur`, « pas vide », le
  mesure. S'il dépasse 25 µs de CPU, le repli de `frame.md` (fusion à la compilation) reste
  possible sans rien changer ici.
- L'enchaînement garde un worker sur une suite de nœuds exclusifs : si une section exclusive
  est longue, les autres participants dorment pendant ce temps. C'est le prix de toute
  barrière ; il est visible par nœud (`task.node_timing`) et c'est à `frame.md` et `ecs.md` de
  garder les sections courtes.
- Placement sous charge : les classes ne sont qu'une intention ; `prep-ordonnanceur` A le
  chiffre ; le découpage en lots (au moins quatre par participant) limite l'effet d'un
  worker lent.
- La file globale `ArrayQueue` cède le processeur sous forte dispute : mesuré (C3), repli
  écrit (§10).
- Une file sans verrou écrite chez nous peut cacher une erreur d'ordre mémoire : elle suit la
  forme prouvée de Lê et al., et ses tests passent sous un vérificateur de modèle. L'essai
  `r1-essai` a déjà trouvé une course d'ordre (décompter un nœud après avoir libéré ses
  suivants, alors que le nœud final réarme le graphe) : la règle « décompter, puis libérer »
  est écrite en §3.7 et a son test (§12).
- Un pas de fond qui ne rend pas la main dans son budget retarde le début d'une étape : il
  est nommé (`task.step_overran`), et le banc « fond » tranche le défaut (§3.13).
- **120 pas par seconde** (DEC-116) : les budgets qui suivent la période sont deux fois plus
  courts qu'à 60 (lot et pas de fond : 0,52 ms ; plafond de rotation : 33 µs). Un travail de
  fond qui ne sait pas rendre la main en 0,52 ms dépasse plus souvent, et passe plus tôt à la
  famille de service (`task.step_overruns_before_demotion`) ; un plafond de rotation sous le
  p99 d'un réveil ferait s'endormir des workers juste avant le travail. Les deux se lisent
  dans les bancs (« fond », partie B), qui mesurent à 120 ; la règle de chaque réglage dit le
  repli.
- Un thread qui occupe un cœur sans le déclarer (§3.19) fait déloger un worker de frame :
  la déclaration est un champ obligatoire de `DedicatedSpec` et de l'attache, sans défaut.
- **Un processus bridé par le système** (macOS : plafond de classe d'un processus lancé en
  arrière-plan ou par une commande comme `taskpolicy`, spec 6.9) garde ses cœurs
  disponibles, donc ses nombres de workers, mais ses threads tournent plus bas que demandé.
  La relecture de classe ne suffit pas (mesuré, A5, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : sous les deux plafonds, les workers
  relisent « interactive » alors que leur vitesse tombe ; seul le thread principal relit « utility », et
  seulement sous `-c utility`) : la **sonde de vitesse** le voit (`cpu.throttled`, `task.throttled`), sauf
  un lancement déjà bridé sous `-b`, limite écrite (§3.25 point 3) ; le moteur le dit et ne réduit pas ses
  workers pour autant en P1.
- **Quota arrondi au-dessus** (§3.3) : quand les deux familles travaillent ensemble, un
  conteneur limité à 2,5 processeurs dépasse son quota et le système le freine jusqu'à la
  période suivante ; conçu sous Linux, non mesuré.
- **Masque d'affinité sous Linux** : lu sur le thread de démarrage, avant toute pose par le
  moteur ; si un autre code du processus a changé le masque de ce thread avant, la lecture
  est fausse ; conçu, non mesuré.

**Attendu de `core.md`, et ce que ce design lui répond** :

1. `WorkerArena`, `TaskScratch<'t>`, `end_stage`, `trim_requested_epoch` (§6.1, §6.4) : tels
   quels ; niveau (a) honoré, niveau (b) non offert (§3.16).
2. `CacheAligned<T>`, `BoundedQueue<T>` sur `u64` : tels quels.
3. `register_current_thread` du journal : appelée par chaque thread créé ou attaché.
4. La ligne de cache et la page lues une fois par `t3dd_alloc` et passées à
   `read_topology`.
5. `core.md` §3.8, « Lecture d'une clé du système » : aucune crate-frontière demandée ici.
6. `PrepareContext` donne l'accès à l'ordonnanceur pour les tâches propres du module ;
   `StopContext` ferme ses voies et retire ses minuteurs ; `StartOutput` porte ses nœuds
   (`ecs.md` les assemble en `GraphSpec`).
7. **`start` en deux temps** (`core.md` `428e254`) : `prepare` des modules d'un même rang en
   parallèle, en tâches en boîte de bande `Deferred`, avec l'attente coopérative de la façade
   au démarrage (rôle `Participant`) ; `install`, `stop`, `trim`, `settings_changed` en nœuds
   exclusifs du lot de service de la piste (§3.12) : **accepté** (§2).
8. La façade crée le `Scheduler` à partir de `SchedulerConfig` et de `CpuTopology`, avant
   tout module, l'arrête en dernier, et lui transmet à la frontière les changements de
   réglages et de topologie (`Scheduler::apply`, §3.15).
9. DEC-105 touche aussi `core.md` : ce design lui fournit `CpuTopology` (unités permises,
   maximum) pour qu'il tire la taille des arènes par worker d'une règle et pas d'un nombre.

**Attendu de `commandes.md`, et ce que ce design lui répond** :

1. `BackgroundRunner` : **accepté** ; `JobRunner` l'implémente, avec `should_yield` et
   `JobStep::Continue` ; un travail écrit en pas peut aussi tourner sur les workers de frame
   entre deux étapes (§3.13).
2. Threads `t3dd-link-*` : **accepté** ; `spawn_dedicated` avec `class: Economy`, une pile
   réglée, `occupancy: Sleeping`.
3. Réveil de la boucle en pause : c'est la poignée de `frame.md` ; le conducteur ne dort
   jamais dans l'ordonnanceur.
4. `CommandSender` : **remplacé** par le tour d'accord — les commandes qu'un système envoie
   voyagent dans les tampons différés du système (`DeferredWriter` de `ecs.md`), avec la clé
   d'ordre de ses changements ; plus de `FrameBuffer` par participant ni de `WorkerLocal` pour
   cela. Ce design n'y est pour rien d'autre que le rang de nœud et de bloc qu'il donne.
5. **`task.*` déclarées par `t3dd_tasks`** : proposé — `t3dd_tasks` dépend de
   `t3dd_command` et de ses macros, pour déclarer `task.*` et implémenter
   `BackgroundRunner` ; aucun cycle tant que `t3dd_command` ne dépend pas de `t3dd_tasks`,
   ce que son §14 confirme : **accordé** (`commandes.md` §9.2, et sa réponse 5).
6. Les codes d'erreur du domaine `task` (§4) entrent dans la liste fermée.

**Attendu de `ecs.md` (§13, `dca7ceb` puis `5734fe3`), et ce que ce design lui répond** :

1. Systèmes en nœuds `'static`, rang de plage donné par le graphe, stockage prêté par
   le contexte : **accepté sous une forme précisée** — chaque nœud de système tient sa
   part de stockage (`StorageShare`, `ecs.md` `15dd586`) depuis la liaison de son graphe (c'est la forme B de
   `ecs.md` §3.9, prise au nœud plutôt qu'à la boucle des workers : aucune tâche n'a à la
   copier, et la boucle n'a pas à connaître le monde) ; le contexte donne le rang du nœud
   et la plage de blocs (§3.7, §3.8) ; **aligné** par `ecs.md` (`dca7ceb`, §3.9).
2. Graphe d'une phase construit depuis `SystemDecl`, `conflicts` du monde, ordre de
   déclaration à défaut, rangs comme versions : **accepté** (§3.7, `NodeRank`) ; le rang
   change avec la version du graphe, quand le graphe est recompilé.
3. `task.access_conflict` avec les deux noms ; aucun nœud ne tourne pendant l'application
   des changements différés : **accepté** ; l'application est encadrée par les barrières
   « plan d'application » et « entités et journal » (§3.8).
4. Plages stables, même worker pour la même plage, groupes de quatre cœurs :
   **refusé pour macOS** (sans épinglage, un worker n'est lié à aucun cache) ; les blocs,
   eux, sont stables ; `task.range_affinity = seeded` proposé et mesuré sous Linux et
   Windows (§3.7).
5. Portée sûre sans allocation : **non offerte en P1** ; la forme A de `ecs.md` reste
   fermée tant qu'aucune bibliothèque mesurée ne l'apporte.
6. Arène de tâche, systèmes `exclusive` hors des étapes parallèles : **accepté** ; un système
   `exclusive` devient un **nœud exclusif** du graphe (§3.7), qui reçoit `&mut World` par
   l'entrée.
7. Mode de test qui mélange l'ordre : **accepté**, `task.test.shuffle_seed` (§3.7).
8. `atomic_refcell` : **déclarée par la passe `core-L0b`** de `core.md` (une seule fois),
   et reprise par `ordonnanceur-L0` (les deux crates en dépendent :
   `t3dd_tasks` pour `WorkerLocal`, `BlockOutput` et l'emprunt de l'entrée).
9. Le contrat de §3.18 (ce que `WorkerLocal` a le droit de porter) entre dans la
   documentation de `ecs.md` pour les systèmes qui réduisent : **fait** par `ecs.md` §3.9.
10. **Champ facultatif du plan : le nombre de lignes occupées** (`ecs.md` §3.9, §13) :
    **accepté** (rien chez `ecs.md` n'en dépend, rien ici ne l'exige). `WorkPlan { blocks, rows: Option<u32> }`. L'ordonnanceur s'en sert pour
    l'estimation de §3.20 : le coût d'un bloc vaut le coût par ligne appris aux exécutions
    précédentes (quand `task.node_timing` est allumé) fois `rows ÷ blocks`, ce qui réduit le
    nombre de blocs par lot d'un nœud lourd et évite de couper un nœud presque vide (quelques
    lignes dans des blocs partiels) en lots qu'il ne vaut pas la peine de voler. Sans le
    champ, rien ne change. Que ce poids inégal pèse : `prep-ecs` partie E le dit.
11. **La ligne du compteur d'emprunt d'un magasin** (`ecs.md` §13, risque) : chaque lot prend
    l'emprunt partagé du magasin, une opération atomique sur une ligne que tous les lots du
    même type touchent ; à `p` participants et 4 lots par participant, 4p opérations par nœud,
    qui font passer la ligne d'un cœur à l'autre. **Réponse : sur mesure, avec le mécanisme
    offert dès maintenant.** Ce design donne à tout nœud parallèle une **ouverture** et une
    **fermeture** par exécution, sans coût de plus : le **plan** est déjà appelé une fois par
    exécution, par un seul worker, avant tout lot (§3.7) ; `FrameTask::finish(&self)`
    (défaut : rien) est appelé une fois, par le worker qui finit le dernier lot, avant que les
    suivants soient libérés. `ecs.md` peut donc prendre l'emprunt du magasin au plan et le
    rendre à `finish` (un compteur, pas un garde : un garde ne traverse pas deux workers en
    Rust sûr) le jour où `prep-ecs` Q-ECS10 ou le banc « emprunts » le trouve au-delà de 1 %
    du temps d'un système, par un amendement de `ecs.md` seul. Pourquoi pas tout de suite :
    à 8 participants, 32 opérations réparties sur la durée d'un nœud ne se voient pas
    (≈ 100 ns chacune au pire, en parallèle) ; le compteur au nœud enlève le filet de sécurité
    par lot, et ce filet attrape les accès non déclarés. Sur une machine de 64 cœurs et plus,
    la mesure décidera. **Complété par le tour d'accord de `ecs.md` (`5734fe3`)** : la même
    ligne porte la version du type, écrite seulement si une ligne a vraiment changé. Le
    rappel « fin de nœud » **existe déjà** : c'est `FrameTask::finish`, appelé une fois par
    exécution sur le thread qui finit le dernier lot, avant la libération des suivants.
    Son coût : un appel indirect par exécution de nœud (quelques nanosecondes), rien par lot ;
    un nœud qui ne s'en sert pas a la méthode vide par défaut. Un lot qui a changé une ligne
    le note dans un `WorkerLocal<bool>` (ou-logique, réduction exacte, §3.18), et `finish`
    écrit la version une seule fois. **Attend la mesure** : `prep-ecs` Q-ECS10, puis le banc
    « emprunts » de `bench/ordonnanceur` (part du temps d'un système passée sur cette ligne, à
    1, 8 et, par participants forcés, 64 lots par nœud) ; au-delà de 1 %, `ecs.md` passe à la
    prise au nœud par son propre amendement. **Dépassé** : `ecs.md` §3.9 a fait de la prise au
    nœud le défaut (seconde passe, T-ECS-1), et DEC-130 retire le seuil de 1 % : le banc ne lit
    plus qu'un coût au-delà du bruit (amendement du 2026-11-19).
12. **`BlockOutput<T>` construit par le monde et rangé dans son stockage partagé** : **accepté tel
    quel** — le type ne dépend pas du `Scheduler`, n'importe qui le construit hors d'une
    frame ; celui qui le tient le possède ; la remise à zéro est le `begin` fait à une barrière
    (un nœud exclusif, ou le plan de l'écrivain) ; la croissance au-delà de la capacité
    demande `&mut`, donc une cellule du monde prise en exclusif à une barrière (§3.18).
13. **L'arène de tâche pour la table de travail de la propagation** (phase `react`) :
    **accepté** — `TaskContext::scratch()` prête le `TaskScratch<'t>` du participant (niveau (a)
    de `core.md` §6.1, §3.16) ; la table vit le temps de la tâche, ce que `ecs.md` demande
    (« fin de la tâche ») ; ce qui doit survivre à la tâche va dans le `BlockOutput` de la
    propagation.
14. **`ecs.md` `15dd586` : la part de stockage.** Un nœud parallèle ne tient plus la
    possession partagée elle-même mais une `StorageShare` opaque, sans `Clone` : **accepté**,
    avec la suite en trois temps de §3.7 (compilé, lié, installé). Les parts se prennent au
    temps 2, à la liaison du graphe, dans le lot de service, hors d'un pas : le nœud la reçoit
    par `FrameTask::bind(&mut self, binding: &mut dyn Any)`, en retrouvant la
    `StorageBinding` que S6 ou S2 a obtenue par `World::storage_binding()`, et en y prenant sa
    part par `StorageBinding::share()`. Ce design ne voit jamais le stockage : il ne connaît que
    `dyn Any` (§3.7, §4).
15. **`ecs.md` `15dd586` : le nombre de déplacements d'un nœud de magasin dans son plan**
    (`WorkPlan { blocks: 1, rows: Some(déplacements) }`, `ecs.apply.parallel_min_moves`
    retiré) : **accepté**, avec la règle de §3.20 — un nœud d'un seul bloc n'est jamais
    coupé ; les nœuds de magasin prêts ensemble sont gardés par le worker qui les libère,
    sans réveil, tant que leur coût estimé (déplacements × coût par ligne appris sur cette
    machine) reste sous `task.wake_worth_ratio` fois le réveil étalonné ; au-delà, ils sont
    répartis. Aucun seuil n'est supposé d'une machine.
16. **`ecs.md` `15dd586` : l'étalonnage au démarrage des deux formes de propagation** : il
    se fait **à côté** du mien, pas par lui (le mien mesure le coût d'un réveil, le sien un
    coût de calcul par nœud), mais il passe par l'ordonnanceur pour tourner **là où la
    propagation tourne** : une tâche de fond en pas avec `TaskTraits { family:
    Some(Family::Frame) }`, que seuls les workers de frame prennent, entre deux exécutions
    (§3.13) — au démarrage, avant le premier lot, et à chaque `task.topology.changed`. Sur
    une machine à deux niveaux, un worker de service la mesurerait sur un cœur lent et le
    choix serait faux. **Accepté**, avec ce champ ajouté à `TaskTraits` (§4).

**Attendu de `frame.md` (§13 et §3.5 à §3.7), et ce que ce design lui répond** :

1. **Lot possédé** : **accepté** dans la forme commune de §3.8 — le monde (et la file de
   commandes datées, l'emplacement de frame) part par `run_graph_owned`, revient aussitôt
   par le `CompletionPort` avec le `RunReport`, **même en cas de faute** ; les sections
   exclusives sont des nœuds exclusifs ; n pas se jouent par réarmement, sans repasser par
   le conducteur. La suite des barrières d'un pas est **tranchée** (`frame.md` §3.7, dix
   nœuds, au moins six exclusifs depuis le compte corrigé du 2026-11-19 ; §3.8 ici). Le port : **inscrit une fois, en possession partagée**
   (`register_port(Arc<dyn CompletionPort>) -> PortId`), pas en `&'static` (§3.8).
2. **Le conducteur n'est pas un worker** : accepté ; rôle `Conductor`, non compté par la règle.
3. **Sa classe** : `Critical`, posée et relue.
4. **Bilan d'une exécution** : `RunReport` ; « quelque chose a changé ? » et la plus proche
   échéance remontent par le nœud de bilan, qui a `&mut` sur l'entrée : plus besoin de
   `WorkerLocal` pour cela.
5. **Panique** : en développement, `RunOutcome::Failed { node, code }`, entrée rendue ; dans
   un build livré, abandon du processus.
6. **Qui possède quoi** : accepté (§3.7).
7. **Point de service** : accepté sous la forme du tour d'accord — le conducteur ne fait que
   décider ; tout le travail de service passe dans le **lot de service** de la piste
   (`run_graph_owned`, entrée : les mondes rentrés, les modules prêtés, le registre ; graphe
   de six nœuds de `frame.md` `425f3ad` §3.8 : S1 registre des réglages ▪, S2 commandes
   globales ▪, S3 modules ▪, S4 projection de scène ▪, S5 vidage des caches, un nœud parallèle par
   magasin puis un nœud exclusif pour les modules, S6 installation ▪) ; tout graphe est compilé, lié, puis installé (§3.7) : le
   graphe de pas est lié et installé par S6, le graphe de service lié par S6 (S2 à la
   naissance d'une piste) et installé par le conducteur entre deux lots de la piste, par le
   mécanisme sans verrou de §3.7 ; la capacité du port de fin de `frame.md` vaut
   `frame.tracks.limit` + 1 (une piste n'a qu'un lot en vol), ce que ce design n'a pas à
   connaître : un port est une file à son propriétaire ; la relecture de la topologie est une tâche de service posée
   au plus toutes les `task.topology.reread_interval_ms`, à un cycle qui a lieu de toute
   façon (§3.12, §3.15).
8. **Bande de chaque étape** : `Urgent` pour la préparation de l'image, `Frame` pour la
   simulation, et un lot de pas en `Urgent` quand la phase est verrouillée sur les images :
   **accepté par `frame.md`** (§3.5).
9. **`prewake`** : offert ; délai égal à la rotation étalonnée : **accepté par `frame.md`**.
10. **Plans des racines évalués chez le conducteur** : **retiré** (refus de `frame.md`, que ce
    design suit) : la racine d'un pas est un nœud exclusif qui a toujours du travail ; le
    conducteur pose une tâche de départ et n'évalue aucun plan (§3.7) ; un lot vide coûte un
    réveil, et une piste immobile s'endort.
11. **La période d'image visée** : définie et transmise par le conducteur,
    `Scheduler::set_target_frame_period` (§4) : **accepté**. Les budgets de lot, de pas de
    fond et le plafond de rotation en sont des fractions (§9).
12. **L'emplacement de frame** : reste dans l'entrée possédée ; les tâches de publication
    écrivent dans une `BlockOutput` tenue depuis la construction, que le nœud de bilan
    échange : **accepté** (§3.8).

**Demandé par `frame.md` (`55080b6` puis `104e545`, §3.7 et §13, « Transmis »), et la
réponse** :

- (a) **Terminer l'exécution avant les nœuds restants** (une pause appliquée au pas k) :
  **accepté**. Tout nœud exclusif peut rendre `ExclusiveOutcome::EndRun` ; c'est une barrière,
  donc rien n'est en vol et rien n'est à défaire ; l'entrée revient avec
  `RunOutcome::Ended { node, steps_completed }` (§3.7). Un essai compilé montre que la forme
  s'écrit en Rust sûr et tourne (essai, pas une mesure) ; le test « fin anticipée » (§12) la
  vérifie. Le repli de `frame.md` (« pas annulé » et barrières à vide) n'est donc pas
  nécessaire.
- (b) **Nœuds exclusifs enchaînés sur le même worker, sans sommeil** : **accepté, et plus
  large que la demande**. Garanti : quand tous les nœuds parallèles entre deux nœuds
  exclusifs ont un plan nul — qu'ils existent ou non —, le worker qui finit le premier
  exécute le suivant par son emplacement de suite, sans file, sans réveil, sans vol possible ;
  le réarmement fait de même avec la racine du pas suivant ; un lot de n pas vides coûte un
  seul réveil (§3.7) ; un essai compilé montre que la forme s'écrit en Rust sûr et tourne
  (essai, pas une mesure). Ce que
  `bench/ordonnanceur` mesure pour trancher, partie « pas vide » (§12) : le CPU de tous les
  threads par pas où rien ne change sur le graphe du pas de `frame.md`, contre le seuil de
  25 µs, avec l'enchaînement puis sans (`task.chain_exclusive`), à 1, 2, 4, 8 et 12
  participants ; et, partie « barrière », le surcoût d'une barrière précédée de travail
  parallèle (≤ 5 µs au p50). La fusion à la compilation (repli de `frame.md`) n'est pas
  retenue : elle ne couvre pas les plans nuls d'un pas, et elle efface le nom de chaque
  section dans les bilans (§11).
- (c) **Table de graphes qui grandit hors exécution, deux graphes par piste** : **accepté**.
  Plus de `task.max_graphs` ; `task.graphs.initial` et des segments doublés, alloués par la
  tâche de compilation, qui ne bougent jamais ; garde `task.graphs.limit`, changeable à
  chaud ; limite de structure 16 384 graphes vivants (format de la `TaskRef`, §3.5, §3.7).
- (d) **`frame: FrameIndex` remplacé par la base de versions de la piste** : **accepté**.
  `run_graph_owned(slot, band, version_base, input, port)` ; la base avance du nombre de
  nœuds à chaque réarmement, `RunReport::version_base_end` la rend (§3.7).
- (e) **`set_target_frame_period`** : **accepté** (§4, §3.13, §3.20).

**Attendu de `reglages.md` (§13), et ce que ce design lui répond** :

1. Tâches de fond pour lire, analyser, écrire les fichiers : **accepté** (`JobRunner`, en
   pas).
2. **Faits** : `CpuTopology` par niveaux, quel qu'en soit le nombre, avec unités disponibles
   et maximum, caches par niveau, quota, mode d'énergie et état thermique : **fournis** par
   `t3dd_topology` ; **ils changent en marche** : la relecture (tâche de service, §3.15) pousse
   au registre chaque fait changé, le registre recalcule les seuls défauts `derived(…)` qui le
   lisent : **accordé** (`reglages.md` §3.6). **Un fait de plus, demandé ici** :
   `cpu.occupied_units` (threads du moteur déclarés `DuringFrame`, §3.19), fourni par
   `t3dd_tasks`, change en marche quand un tel thread naît ou s'arrête ; il vaut 0 en P1, et
   la règle des workers le lit (§9) : **accordé** (`reglages.md` `0ccf7b2`, §3.6). Il ajoute
   `memory.allowed_bytes` et `memory.pressure` (ce design ne les lit pas) et la règle « une
   baisse de moyens s'applique tout de suite, seule une hausse attend
   `setting.fact_settle_ms` », que §3.15 suit.
3. Ses réglages déclarés par `t3dd_tasks` lui-même : **accepté** ; chaque réglage porte
   `machine = none` avec sa raison, ou un défaut `derived(fonction, reads = [faits])` ; les
   budgets qui dépendent d'une cadence sont des fractions de la période d'image visée ; la
   portée « moteur » n'est plus listée comme une source (§9).
4. **Dépendance** `t3dd_tasks` → `t3dd_settings` : **accordée** (`reglages.md` §13).
5. **`task.topology.override` retiré** au profit des faits donnés de `reglages.md`
   (`setting.facts_override`, `--fact`, `setting.fact.simulate`, `writer = author`) ; la
   façade construit `CpuTopology::from_description` à partir d'eux ; `task.topology.plan`
   reste, en lecture seule (§3.21) : **accepté**.

**Attendu de `scene.md` (`26b08a8`, §13), et ce que ce design lui répond** :

1. **Tâches de service `'static` qui possèdent leurs tampons**, rendent leurs résultats par une
   file de fin, et **tâches déclarées bloquantes** (lecture et écriture de fichiers) :
   **accepté** (§3.12) ; les bloquantes ne tournent que sur la famille de service, au plus
   `task.service.max_blocking` à la fois, les autres attendent leur tour dans la file sans
   occuper de worker.
2. **Annulation d'un travail de fond** : **accepté** — `JobHandle::cancel()` et `job.cancel`
   posent un drapeau, lu par `is_cancelled()` entre deux pas ; délai au plus un pas ; un
   travail qui n'a pas commencé est retiré sans tourner (§3.12).
3. **Nombre de workers de service lisible, et l'événement qui dit qu'il change** :
   **accepté** — `Scheduler::worker_counts()`, `task.worker.list`, `task.workers.changed`
   (anciens nombres, nouveaux, cause) (§3.12).
4. **Ce qu'un décodage de scène doit respecter pour que les workers de frame le prennent
   quand aucun pas ne tourne** (question du tour d'accord) : écrit en pas reprenables, chaque
   pas s'arrête quand `should_yield()` le dit (consulté à chaque objet ou à chaque millier
   d'octets), aucune attente bloquante (les octets sont lus avant, par une tâche bloquante de
   la famille de service), entrées et sorties possédées, aucun monde touché (la projection
   passe au lot de service), annulation lue entre deux pas. Le budget d'un pas est une
   fraction de la période d'image visée (défaut un seizième). Un travail qui dépasse trois
   fois de suite est rangé à la famille de service jusqu'à sa fin (§3.13).

**Questions pour le mainteneur** (recommandation en premier ; pour chacune, ce que le choix
change pour l'auteur d'un jeu ; les quatre premières sont tranchées le 2026-11-17, la réponse suit
chaque question, telle qu'elle a été posée ; les questions 5 à 7, nées des mesures de
`prep-ordonnanceur`, **ne sont plus des questions depuis le 2026-11-19** : chacune se tranche par la
mesure, selon une règle déjà décidée (DEC-130, DEC-083, DEC-086), et devient un point « à trancher par
la mesure » avec son défaut — TM-8, TM-5 et TM-1 en tête de ce §13. Leur texte est gardé pour
l'histoire. **Aucune question ne reste ouverte au mainteneur dans ce design** ; deux points lui
reviendraient seulement si leur mesure le déclenche : un dossier d'`unsafe` pour le réveil (TM-5) et un
surcoût de la panique attrapée hors du bruit (TM-12, DEC-204)) :

1. **Les cœurs que le moteur garde pour le travail de fond** (chargement, sauvegardes,
   travaux longs). (a) **recommandé** : sur une machine à cœurs rapides et lents, les cœurs
   lents font le travail de fond et les rapides font l'image ; sur une machine où tous les
   cœurs sont pareils, un seul est réservé au fond (un sur seize au-delà) ; et **quand aucune
   image n'est en calcul — un écran de chargement, par exemple — tous les cœurs chargent** ;
   (b) les cœurs lents aident aussi l'image dès le départ ; (c) toujours une part fixe de
   cœurs réservée au fond. *Pour l'auteur d'un jeu* : avec (a), l'image reste régulière et
   un chargement utilise toute la machine ; (b) peut donner quelques images par seconde de
   plus dans les scènes très chargées, au risque d'images moins régulières ; (c) charge plus
   vite pendant le jeu mais calcule l'image avec moins de cœurs.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Les cœurs lents font le
   fond et les rapides l'image ; quand aucune image n'est en calcul, tous les cœurs chargent.
2. **(À poser seulement si `prep-ordonnanceur` A le trouve meilleur) Une priorité fixe pour
   les workers de l'image.** (a) **recommandé** : garder la classe « interactive » du système,
   qu'il sait placer et économiser ; (b) passer à la priorité fixe, que le banc aurait
   trouvée plus rapide, en sachant qu'elle retire ces threads du système de classes pour
   toujours. *Pour l'auteur d'un jeu* : (b) peut donner des images un peu plus régulières
   sous forte charge, mais le système ne peut plus ménager la batterie ni la chaleur pour
   ces threads.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi, sans attendre le banc.
   Les workers de l'image gardent la classe du système ; la priorité fixe reste un réglage que
   l'auteur peut choisir, jamais le défaut.
3. **Une bibliothèque jeune pour lire la machine et dire au système quels threads sont
   importants** (`gdt-cpus`, un an et demi d'existence). (a) **recommandé** : la prendre, enfermée
   dans une seule crate, remplaçable par quelques lignes à nous si elle déçoit ; elle nous
   donne aussi la lecture des machines Linux et Windows ; (b) écrire tout de suite ces
   lignes nous-mêmes, dans une crate-frontière (du code que le compilateur ne vérifie pas,
   alors qu'une solution vérifiée existe : DEC-083 le déconseille). *Pour l'auteur d'un
   jeu* : rien ne change dans ce qu'il écrit ni dans ce que son jeu fait.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. `gdt-cpus` est prise,
   enfermée dans `t3dd_topology`, remplaçable si elle déçoit.
4. **La part de la machine que le jeu prend pour calculer l'image.** (a) **recommandé** : par
   défaut, tous les cœurs rapides qui ne sont pas déjà pris, et au moins la moitié de la
   machine, sur quelque machine que ce soit (sur un ordinateur comme celui du mainteneur :
   8 cœurs pour l'image et 4 pour le fond ; sur un PC de 16 cœurs égaux : 15 et 1) ;
   (b) laisser systématiquement un cœur rapide libre pour le reste de l'ordinateur (l'éditeur
   à côté, un navigateur). *Pour l'auteur d'un jeu* : (a) donne toute la puissance au jeu ;
   (b) garde la machine plus réactive pour ce qui tourne à côté, au prix d'environ un
   huitième de calcul en moins sur un ordinateur comme celui du mainteneur. C'est un réglage
   dans les deux cas, et le joueur peut le changer : la question porte sur le défaut.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Par défaut, l'image
   prend tous les cœurs rapides libres, et au moins la moitié de la machine ; le joueur peut
   changer ce réglage.

**Seconde lecture de conformité (`0cd5196`).** Les neuf écarts majeurs de la première
lecture sont confirmés corrigés ; la correction en avait ouvert deux, corrigés ici. (A) Le
lot L0 ne déclare plus que les clés qu'il ajoute (`gdt-cpus`, `objc2`, `objc2-foundation`,
`atomic_refcell`) ; `loom`, `crossbeam-queue`, `sysctl` et `allocation-counter` viennent de
la section « Foundation » de `core.md`, aux mêmes versions, reprises par `workspace = true`
(§14, §10). (B) Le nœud S6 ne remplace que le graphe de pas ; le graphe de service est
installé par le conducteur au cycle où le lot de service rentre, avant le lot suivant de la
piste (§3.7, §3.12, §4, §12, accordé avec `frame.md` §3.8).

5. **Une bibliothèque de tâches ou notre boucle** (**retirée des questions le 2026-11-19 : à trancher par la mesure, TM-8** ; ancien texte : DEC-102, critère « rapide »). Mesuré
   (partie D, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère) : `rayon-core` avec `join` n'alloue rien et tient 79,8 %
   (D1) et 82,4 % (D2) d'efficacité à 8 threads ; ses allocations viennent de `scope` ; `chili` alloue de
   4,3 à 75,7 fois par frame. (a) **recommandé** : **attendre `bench/ordonnanceur`**, qui met notre boucle
   face à cette barre dans le même harnais, puis choisir la plus rapide au-delà du bruit (DEC-130) ;
   (b) prendre `rayon-core` (`join` seulement) dès maintenant, et écrire chez nous les bandes, les deux
   familles, l'arène prêtée et le sommeil sans verrou qui lui manquent (§10) ; (c) garder notre boucle
   sans attendre le banc. *Pour l'auteur d'un jeu* : rien ne change à ce qu'il écrit ; (a) donne la
   boucle la plus rapide mesurée, au prix d'une décision après les lots ; (b) prend une bibliothèque très
   employée, mais qui prend un verrou au réveil ; (c) décide sans chiffre.
6. **Un dossier d'`unsafe` pour la primitive de réveil** (**retirée des questions le 2026-11-19 : à trancher par la mesure, TM-5** ; ancien texte : DEC-083, DEC-086). Mesuré (partie B,
   machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : `park`/`unpark` coûte au réveilleur de 6,96 à 83,8 µs au p99, pour 5 µs. **Pistes sans
   `unsafe` à essayer d'abord** (DEC-083) : la remesure au calme (la charge étrangère peut expliquer la
   queue) ; un réveil plus rare (la politique en chaîne et la rotation bornée réduisent déjà les
   réveils) ; une attente sur adresse par une crate à interface sûre (`atomic-wait` 1.1.0, BSD-2-Clause,
   dans la liste blanche de `deny.toml`), mesurée contre `park` ; la variable de condition de la
   bibliothèque standard, pour mémoire (elle prend un verrou). (a) **recommandé** : **rien avant la
   remesure de la partie B au calme** ; puis, si le budget reste manqué, les pistes sans `unsafe` dans cet
   ordre ; un dossier seulement si aucune ne tient le budget ; (b) ouvrir tout de suite le dossier d'une
   attente du système appelée directement (crate-frontière). *Pour l'auteur d'un jeu* : un réveil plus
   lent retarde le départ d'un lot de quelques dizaines de microsecondes au pire, jamais ce qu'il
   calcule ; (b) le corrigerait peut-être plus tôt, au prix de code que le compilateur ne vérifie pas.
7. **La lecture de Q-S2, la classe du service** (**retirée des questions le 2026-11-19 : à trancher par la mesure, TM-1** ; ancien texte : DEC-103, DEC-130 ; corrigée le 2026-11-19).
   Mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous
   charge étrangère) : médiane des médianes des 8 threads de frame, **seuls 502 516 127 it/s (écart
   interquartile 2 510)**, **avec 4 threads utilitaires 502 098 565 (écart interquartile 0)** ; écart
   417 562 it/s (0,083 %, environ quatre pas d'horloge d'une tranche de 200 µs), bruit 2 × 2 510 =
   5 020. La règle commune (`bench/shared/src/noise.rs`) lit l'écart **hors du bruit** ; son cas
   d'horloge ne s'applique pas, l'un des deux écarts interquartiles n'étant pas nul. La règle de ce
   design (§12, ligne A) donne donc **`idle`** (les threads d'arrière-plan avancent : au moins 2 564
   tranches par seconde). La lecture écrite ici auparavant (« l'écart interquartile vaut 0, le bruit
   n'est pas lisible, l'écart est dans le bruit ») ne prenait que l'écart interquartile du mélange ; elle
   est retirée. **La question se tranche sur la remesure au calme de cette nuit** (tranches de 2 000 µs
   pour A, 1 000 µs pour Aservice), dont la résolution est dix fois plus fine. (b) **recommandé** :
   **appliquer la règle commune**, donc **`idle`** sous macOS (le seul système mesuré ; `economy`
   ailleurs, conçu, non mesuré), à confirmer ou infirmer par la remesure, lue par la même règle ;
   (a) **garder le repli `economy`** malgré la règle : c'est un **écart à DEC-130 et à la règle de bruit
   commune**, que seul le mainteneur peut accorder, et qu'il faudrait écrire comme tel (un écart de
   0,083 % compté hors du bruit, mais jugé trop petit : DEC-130 n'admet pas de seuil relatif). *Pour
   l'auteur d'un jeu* : avec (b), la frame ne partage plus ses cœurs performance avec le service, mais
   le travail de fond (chargement, commandes, `prepare`) peut attendre longtemps quand la machine est
   occupée (Apple prévient qu'un thread en arrière-plan peut ne pas tourner du tout pendant
   longtemps) ; avec (a), le travail de fond garde sa vitesse, et la frame perd un peu de temps de cœur
   performance au service, au-delà du bruit.

**Troisième lecture de conformité (`798eae8`).** (A) confirmé. Trois trous sur le chemin du
graphe de service, fermés en §3.7, §3.8, §4 et §12. (B3) Une seule suite, en trois temps :
**compilé** hors de la frame sans le monde (`compile_graph` → `CompiledGraph`, chaque nœud
avec une place vide), **lié** dans le lot de service hors d'un pas (`CompiledGraph::bind`,
qui appelle `FrameTask::bind` et `ExclusiveTask::bind` avec un `&mut dyn Any` contenant la
`StorageBinding` d'`ecs.md` ; S6 pour une piste qui tourne, S2 pour une piste qui naît ;
seul endroit où les parts se prennent), **installé** (`install_graph` ne prend qu'un
`BoundGraph`). La place vide ne coûte rien à l'exécution, qui ne voit jamais un graphe non
lié. (B1) Une commande qui crée une piste n'arrive à S2 qu'avec ses deux premiers graphes
compilés ; S2 les lie, le conducteur les installe avant le premier lot ; une piste n'existe
jamais sans ses graphes. (B2) Un changement du jeu de modules se fait en deux temps (graphes
compilés d'abord, puis S3, S6 et le conducteur au même point de service) ; un nœud dont la
cible a disparu a un plan nul et ne prend aucun accès — en P1, seulement pour les modules,
puisqu'un magasin ne disparaît pas d'un monde en marche (`ecs.md` `0da3e15`, §3.2). Tests :
`unbound_graph_cannot_be_installed`, `bind_refused_returns_graph`,
`service_graph_replaced_between_lots` (avec la naissance d'une piste),
`module_change_waits_for_graphs`, `stopped_module_node_plans_nothing`.

**Dernière lecture de conformité (`1773564`).** (1) La règle du plan nul vaut pour **tout**
nœud d'un module absent, nœuds de pas compris : une liaison ou une installation refusée à S6
après un arrêt par S3 laisse l'ancien graphe, dont les nœuds du module arrêté ne font rien
(§3.7). (2) Une seule forme pour l'indicateur : `ModulePresence`, créé par l'hôte des modules
à `declare`, posé par S3 seul, porté par `NodeSpec::presence`, lu par l'ordonnanceur avant le
plan, une lecture (§3.7, §4). (3) Les tests qui demandent S3, S6, le conducteur et l'hôte des
modules sont rattachés au lot L3 de `frame.md` (déplacés depuis au lot `core-L6`, dans
`t3dd_module` : table « ce qui a changé » ci-dessus) ; ce design garde, avec des faux,
`absent_node_plans_nothing` et `refused_bind_keeps_absent_nodes_idle` (§12, §14).

**Point fermé (ouvert jusqu’au 2026-11-19) : le vidage d’un module au nœud S5.** Un nœud parallèle ne touche jamais
l'entrée d'une exécution (§3.8) ; or la valeur `RunningModule` dont `trim(&mut self)` a
besoin est dans l'entrée du lot de service (`ServiceBundle::served`, `frame.md`). Ce design
ne permet donc pas, tel quel, qu'un nœud **parallèle** de S5 vide un module. Repli : le
vidage des modules se fait dans un **nœud exclusif**, qui a l'entrée en `&mut` et appelle
`trim` module après module ; le vidage des magasins reste parallèle, un nœud par magasin. **Fermé le
2026-11-19** : le repli est la forme retenue par les quatre designs (`frame.md` §3.8, `core.md`
§3.7, `ecs.md` §5 et ce design, §3.7) ; aucun nœud par module.

**Ce qui n'a pas pu être vérifié.**

- L'effet réel des classes sur le placement, sous charge et à vide ; le coût d'un réveil ;
  la cession du processeur par `ArrayQueue` sous dispute : `prep-ordonnanceur` A, B, C.
- Les essais compilés hors du dépôt ne mesurent rien : ils établissent que chaque forme
  s'écrit en Rust sûr, que les refus du compilateur sont ceux attendus, que les fautes sont
  nommées et que l'entrée revient. Aucun chiffre de ce design n'en vient ; chaque critère
  renvoie au banc qui le mesurera.
- La règle de §3.3 n'est jouée que sur des topologies injectées : aucune machine à un cœur,
  à trois niveaux, à fils matériels, ni de 64 ou 128 cœurs n'a été essayée ; la lecture des
  quotas et masques (Linux), des capacités (Linux) et des groupes (Windows) est lue dans le
  source de `gdt-cpus` et la documentation de la bibliothèque standard, pas exécutée.
- La relecture de classe après passage à la priorité fixe n'a pas été essayée.
- S'abonner aux notifications de mode d'énergie et d'état thermique de macOS : aucune
  interface sûre trouvée ; la relecture au point de service la remplace (§3.15).
- Le guide d'optimisation CPU d'Apple pour Apple Silicon : accès réservé, non lu.
- L'effet du mode jeu de macOS : seulement des observations tierces (P7).
- L'enchaînement et la fin anticipée sont essayés (`chain-essai`) avec une file globale et un
  emplacement de suite, pas avec les files locales de §3.6 ni la plage coupée en deux ; la
  plage de nœuds à planifier (`task.inline_plans_max`) et l'ouverture et la fermeture d'un
  nœud (`FrameTask::finish`) ne sont pas essayées.
- Le mode basse consommation (E2, basculé par le mainteneur ; machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) ne change pas le nombre de
  cœurs ; il ralentit les cœurs performance d'environ 16,5 %, mais E2 tournait sur batterie : l'effet du mode n'est
  pas séparé de celui de la batterie, **E2 se remesure sur secteur** (commande 8, après la validation depuis DEC-223 ; TM-9, §3.25 point 9).

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `ordonnanceur-L0` manifestes | les manifestes des deux crates, avec toutes les dépendances de tous les lots, prises par `workspace = true` : `gdt-cpus` 0.2606.1, `objc2` 0.6.5, `objc2-foundation` 0.3.2, `atomic_refcell` 0.1.14 (qu'`ecs.md` reprend), avec les options de §10, et `loom`, `crossbeam-queue`, `sysctl`, `allocation-counter`. **Aucune écriture dans `[workspace.dependencies]`** : la section « Scheduler » tombe ; les quatre clés de ce design (aux versions et options de §10) sont écrites par la passe `core-L0b` de `core.md`, une seule fois chacune, après les sept validations ; `loom`, `crossbeam-queue`, `sysctl`, `allocation-counter` par `core-L0` (`docs/plan/P1-lots.md`, point 13) ; seconde passe : `rustix` (Linux, option `thread`), clé écrite par `core-L0b` | `crates/t3dd_topology/Cargo.toml` ; `crates/t3dd_tasks/Cargo.toml` | `ordonnanceur.md` validé ; `core-L0` ; `core-L0b` (clés déclarées) ; `core-L4`, `core-L5` (le manifeste de `t3dd_tasks` nomme `t3dd_collections` et `t3dd_journal`, et une crate naît entière dans son lot, manifeste compris, `docs/plan/P1-lots.md` point 26) ; fait par l'agent qui conduit le chantier ou un implémenteur | `tools/check.sh` passe ; `cargo deny` passe |
| `ordonnanceur-L1` topologie | `read_topology` (unités permises, quota, masque, capacités, maximum), `from_description`, `plan_workers`, `read_energy_state`, `ThreadClass`, `apply_class_to_current_thread`, `current_thread_class` ; macOS mesuré, Linux et Windows compilés ; **seconde passe (§3.23)** : domaines de cache et nœuds mémoire, affectation des workers aux domaines, chaîne de capacité sous Linux, faits absents gardés dans la topologie (`absent_facts_are_recorded`), classe `RealtimeAudio` et son refus (`realtime_audio_class_refused_with_reason`) , Android sans affinité, 30 topologies injectées ; leurs tests par les commandes (`absent_facts_are_reported`, `realtime_audio_refusal_is_visible`) vont à L5 | `crates/t3dd_topology/src/**`, `crates/t3dd_topology/tests/**` | `ordonnanceur-L0` ; `core-L1` (`t3dd_base`) ; les réponses de `prep-ordonnanceur` A et E sont versées (`6312072`) ; leurs remesures ne bloquent pas ce lot (DEC-223 : défauts écrits au §13, TM-1 à TM-4, TM-9) | test de la règle sur la table de §3.3 et sur topologies tirées au hasard ; « classe relue » ; relevé de la machine identique à §3.3 ; seconde passe : `plan_workers_assigns_domains`, `domains_read_from_sample_sysfs`, `capacity_fallback_chain_on_sample_sysfs`, `absent_facts_are_recorded`, `realtime_audio_class_refused_with_reason` ; troisième passe : `audio_core_kept_free_of_frame_workers` ; mesures de `prep-ordonnanceur` : la boucle témoin (`run_probe_loop`, longueur déclarée), son rapport à la meilleure durée vue, le facteur dérivé de `cpu.levels`, le second indice par la classe relue du thread principal, la lecture du fait `clock.resolution_ns` pour se bloquer là où l'horloge est trop grossière (§3.25 point 3) ; la longueur dérivée de `clock.resolution_ns`, l'arrêt de la boucle au seuil ; `throttle_probe_detects_injected_slowdown`, `throttled_from_start_seen_by_main_thread_class`, `probe_length_follows_clock_resolution`, `probe_loop_stops_at_threshold` ; **amendement du 2026-11-19** : la coupure en deux groupes et le rapport des médianes, le fait `cpu.level_ratio` absent faute de séparation au-delà du bruit, la sonde bloquée sans lui (raison `level_ratio_unmeasured`), un rapport posé par le projet qui la débloque ; `level_ratio_measured_with_probe_loop`, `probe_blocked_when_level_ratio_unmeasured` ; **préparation de la validation (DEC-223)** : boucles interrompues retirées avant la coupure, coupure en autant de groupes que de niveaux lus, un participant par cœur physique ; `level_ratio_drops_interrupted_loops`, `level_ratio_absent_without_participant_at_least_durations`, `level_ratio_cut_in_as_many_groups_as_levels`, `level_ratio_one_participant_per_core` |
| `ordonnanceur-L2` noyau d'exécution | file fixe, files globales, masques, participants, ordre de prise, vol, sommeil et réveil, étalonnage de la rotation, gardien du temps, tâches à charge fixe et en boîte, threads attachés et dédiés (occupation déclarée), arène de tâche, `WorkerLocal`, compteurs, familles qui suivent la topologie (§3.15), budgets de lot et de pas ; `lib.rs` déclare tous les modules de la crate, et crée vides les fichiers des lots `ordonnanceur-L3` à `L5`, qui leur appartiennent ensuite ; **seconde passe (§3.23)** : domaine par participant et vol « domaine d'abord », `PerfHintSink` (vide), règle de fin de nœud, `DedicatedRole::Peripheral`, `AttachedThread::set_timer_slack` (demandé par `frame.md` §3.16) | `crates/t3dd_tasks/src/lib.rs`, `src/queue/**`, `src/participant/**`, `src/sleep.rs`, `src/threads.rs`, `src/fixed.rs`, `src/local.rs`, `src/counters.rs`, `crates/t3dd_tasks/tests/l2_*.rs` | `ordonnanceur-L1` ; `core-L3`, `core-L4`, `core-L5` (`t3dd_alloc`, `t3dd_collections`, `t3dd_journal`) ; les réponses de `prep-ordonnanceur` B et C sont versées (`6312072`) ; leurs remesures ne bloquent pas ce lot (DEC-223 : TM-5 à TM-7, TM-10) | file fixe : chaque tâche exécutée une fois sous 8 voleurs, essais sous vérificateur de modèle ; aucun réveil perdu ; 0 allocation en régime établi ; seconde passe : `domain_first_steals_local_then_remote`, `perf_hint_receives_targets_and_actuals`, `perf_hint_empty_costs_nothing`, `peripheral_thread_declared_and_listed` ; **troisième passe** : `ThreadProvider` (`NativeThreads`, `NoThreads`), zéro fil de travail, appelant qui ne peut pas attendre ; `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits` ; mesures de `prep-ordonnanceur` : la sonde sur un worker de frame qui va dormir, hors de tout lot, la porte « en vol », le fait absent quand la sonde est trop vieille, l'hystérésis, l'extinction, la valeur atomique que la façade porte au registre (§3.25 point 3) ; `throttle_probe_never_runs_in_flight`, `stale_probe_makes_fact_absent`, `main_thread_class_reread_at_probe_rhythm`, `throttle_probe_off_costs_nothing`, `throttle_hysteresis_needs_consecutive_probes` ; **amendement du 2026-11-19** : la mesure saturée du rapport entre niveaux sur les workers, après l'étalonnage de la rotation et jamais avec lui, remesurée seulement quand rien n'est en vol, coupée par un lot posé et retentée à l'intervalle suivant ; `level_calibration_after_spin_calibration_never_together`, `level_remeasure_waits_for_nothing_in_flight` ; **préparation de la validation (DEC-223)** : le troisième indice de la sonde, coupé par défaut ; `confined_probes_off_by_default`, `confined_probes_flag_when_no_probe_comes_back_fast` |
| `ordonnanceur-L3` graphe | compilation (barrières, rangs), liaison (`CompiledGraph::bind`, `BoundGraph`, `BindRefused`), `ModulePresence` et le saut des nœuds d'un module absent, arêtes depuis les accès, réduction, tableaux plats, plages coupées à la demande, nœuds exclusifs, entrée possédée, ports inscrits une fois, tâche de départ, plans par le worker qui libère et plage de nœuds à planifier, enchaînement par l'emplacement de suite, réarmement des pas, fin anticipée (`EndRun`), base de versions, `finish` des nœuds parallèles, imbrication, jalons, `run_graph_after`, table qui grandit par segments, installation au point de service, attente coopérative, `BlockOutput`, ordre mélangé ; **seconde passe** : `gpu_variant` et `determinism` des nœuds, refus à la compilation (DEC-173) | `crates/t3dd_tasks/src/graph/**`, `src/wait.rs`, `src/output.rs`, `crates/t3dd_tasks/tests/l3_*.rs` | `ordonnanceur-L2` | tests du graphe, des nœuds exclusifs, du réarmement, de la fin anticipée, de l'enchaînement, de la base de versions, de la table et du port, de la liaison, `absent_node_plans_nothing` et `refused_bind_keeps_absent_nodes_idle` (avec des faux), et « mêmes résultats » de §12 ; `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` ne sont **pas** ici : ils demandent S3, S6, le conducteur et l'hôte des modules, et vivent dans `t3dd_module`, au lot `core-L6` (point 5 de `docs/plan/P1-lots.md`) ; tests de compilation qui doivent échouer (E0597, E0382) ; suite jouée à 1, 2, 3, 64 et 256 participants ; `burst_rearms_and_never_overlaps` (DEC-136, §3.22) ; seconde passe : `gpu_variant_declared_never_chosen_in_p1`, `gpu_variant_refused_on_deterministic_node` ; troisième passe (DEC-204) : `catch_unwind` par lot de système, suspension du nœud, arrêt dans l'ordre pour le gabarit ; `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order` |
| `ordonnanceur-L4` voies, minuteurs, travaux de fond | voies (séquenceur, limiteur, prérequis), minuteurs, tâches de service, `JobRunner` (pas reprenables, `should_yield`, annulation, rangement à la famille de service après dépassements), tâches bloquantes plafonnées, `worker_counts` ; **seconde passe** : tolérance des minuteurs et leur regroupement, marge de minuterie des threads de service sous Linux, pause du fond quand l'énergie ou la chaleur le demandent | `crates/t3dd_tasks/src/lane.rs`, `src/timer.rs`, `src/job.rs`, `crates/t3dd_tasks/tests/l4_*.rs` | `ordonnanceur-L2` ; `commandes-L1` (`BackgroundRunner`) | tests de voies, de minuteurs (0 réveil sans minuteur), de travaux annulés ; seconde passe : `timers_coalesce_within_tolerance`, `background_yields_when_hot` ; troisième passe : `blocking_write_never_runs_on_a_frame_worker` |
| `ordonnanceur-L5` commandes, diagnostics, sonde | commandes `task.*`, sujets, codes d'erreur, durée par nœud, zones de profilage, feature `allocation-probe` ; **seconde passe** : champs nouveaux de `task.status`, `task.topology.get`, `task.worker.list`, `task.thread.list`, `task.graph.get` et réglages de §9 ; tests `absent_facts_are_reported` et `realtime_audio_refusal_is_visible` (venus de L1 : ils demandent les threads attachés de L2 et les commandes de L5) | `crates/t3dd_tasks/src/commands.rs`, `src/diagnostics.rs`, `src/probe.rs`, `crates/t3dd_tasks/tests/l5_*.rs` | `ordonnanceur-L3`, `ordonnanceur-L4` ; `commandes-L1`, `commandes-L2` ; `reglages-L1`, `reglages-L2` (déclaration des réglages `task.*`) | commandes présentes dans la parité ; sonde : une allocation volontaire dans une tâche est nommée ; troisième passe : `task.system.resume`, sujets `task.system_suspended` et `task.system_resumed`, réglages `task.panic.on_system` et `task.panic.capture_backtrace` ; `suspended_system_listed_and_resumed` ; `task.editor.class_while_playing`, `editor_lowers_its_class_while_child_plays` ; mesures de `prep-ordonnanceur` : le rapport de la sonde et l'âge de la dernière sonde dans `task.topology.get`, les sujets `task.throttled` et `task.unthrottled`, les réglages `task.throttle.*` (dont la combinaison invalide `release_factor` ≥ `slowdown_factor`) et `task.service_class` (règle : `idle` sous macOS, défaut pris en attendant la remesure, TM-1 ; `economy` ailleurs ; la classe par image reste une candidate, pas écrite ici) ; préparation de la validation : `task.throttle.level_interrupt_factor`, `task.throttle.level_least_durations`, `task.throttle.confined_probes`, et les raisons `no_participant_at_least_durations`, `level_ratio_hardware_threads_not_told`, `confined_to_slow_cores_not_told_apart` dans `task.topology.get` ; `topology_get_reports_probe_age`, `release_not_below_slowdown_refused`, `no_main_thread_service_point_reported` |
| `ordonnanceur-L6` banc annoncé | `bench/ordonnanceur` : fiche, commande, résultats, dans le harnais de `prep-ordonnanceur` D ; avec, depuis DEC-136, la partie « canaux » (§3.22) ; **seconde passe** : parties « queue » (B4), « domaines » (B5, conçue sans être mesurée), « repos », profils à 2, 4 et beaucoup de cœurs ; la barre de D prend `forte` et `bevy_tasks` quand le complément de `prep-ordonnanceur` les a mesurés | `bench/ordonnanceur/**` | `ordonnanceur-L5` ; un agent de mesures ; la barre de D prend `forte` et `bevy_tasks` quand D2nd est mesuré, sans attendre pour le reste (DEC-223, TM-8, TM-10) | budgets de §5 mesurés et publiés ; barre de D comparée ; partie « canaux » publiée ; seconde passe : parties « queue », « repos » et profils publiés ; « domaines » écrite, non mesurée ; mesures de `prep-ordonnanceur` : partie « étalonnage » (un réveil après un court sommeil, §3.25 point 5) |

Identifiants des lots : ceux de la table du §1 de `docs/plan/P1-lots.md`. `ordonnanceur-L1`
part dès `ordonnanceur-L0` ; `ordonnanceur-L2` attend `ordonnanceur-L1` et les crates de
mémoire de `core.md` (`core-L3` à `core-L5`) ; `ordonnanceur-L3` et `ordonnanceur-L4`
partent en parallèle après `ordonnanceur-L2` (aucun fichier commun) ; `ordonnanceur-L5`
attend `ordonnanceur-L3` et `L4` ; `ordonnanceur-L6` attend `ordonnanceur-L5`. **Aucun lot
de ce design n'écrit le `Cargo.toml` racine** : ses quatre clés sont déclarées par
la passe `core-L0b`, que `ordonnanceur-L0`, et donc tous les lots suivants, attendent ; `Cargo.lock` est raccordé à
chaque fusion par l'agent qui conduit le chantier (DEC-082). L'intégration dans la façade
(création du `Scheduler`, attache du conducteur) appartient à `core-L7` ; l'exécution des
étapes appartient aux lots de `frame.md` ; les deux tests qui demandent l'hôte des modules,
à `core-L6`.

## 15. Amendements

Aucun depuis la validation du 2026-11-19 (DEC-225). Les reprises du design soumis sont listées au §13, la dernière
datée du 2026-11-19 (« Préparation de la validation sans les mesures »).

**Amendement 1 (2026-11-19, validé par DEC-227)** (DEC-148). Le §3.1 et le §10
réservaient `objc2`, `objc2-foundation` et `sysctl` à macOS, alors que le §3 lit `NSProcessInfo`
(mode d'économie d'énergie, état thermique) sous macOS, iOS et iPadOS dès P1 (§3.23 point 5, tableau des
niveaux thermiques ; point 10, lignes « énergie et chaleur » et « niveaux de cœurs ») et les
clés `hw.perflevel*` sous iOS et iPadOS. Ce qui change :

- `objc2` et `objc2-foundation` passent sous `cfg(target_vendor = "apple")` : les deux crates
  sont construites pour toutes les cibles d'Apple (cibles de documentation d'`objc2-foundation`
  0.3.2 : macOS, iOS, tvOS, watchOS, Mac Catalyst, visionOS), et `NSProcessInfo.thermalState`,
  `isLowPowerModeEnabled` et `NSThread.qualityOfService` n'y portent aucune condition de
  plateforme (source de `objc2-foundation` 0.3.2, `src/generated/NSProcessInfo.rs`, lue le
  2026-11-19) ;
- `sysctl` passe sous `cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos",
  target_os = "visionos"))`, les systèmes d'Apple que la crate porte (README et `src/lib.rs` de
  `sysctl` 0.7.1) ; pas sous `target_vendor = "apple"`, qui prendrait watchOS, où la crate ne
  construit pas son interface ; même forme que `core.md` §10 (amendement 2) ;
- le §3.1 et la ligne « topologie » du §10 disent « systèmes d'Apple ».

Lecture sous iOS et iPadOS : conçue, non mesurée ; la CI la compile (étape `mobile-targets` de
`workspace.md`). Lots touchés : `ordonnanceur-L0` (les `[target.'cfg(…)'.dependencies]` des deux
manifestes) et `ordonnanceur-L1` (les `cfg` du code de lecture). La clé du `Cargo.toml` racine ne
change pas : elle n'a pas de cible, chaque crate choisit la sienne ; seul son commentaire
(« Apple only ») suit.

**Amendement 2 (2026-11-20, validé par DEC-233 et DEC-234)** : ce que le lot L0 a trouvé.

- **Les manifestes grandissent avec le code** (DEC-234) : L0 écrit les métadonnées des deux crates (`kind = "socle"`), sans dépendance qu'aucun code n'emploie encore ; L1 à L6 ajoutent chacun les lignes des dépendances qu'ils commencent à employer, avec leurs `public-deps` ; l'option `allocation-probe` du §3.17 vient avec L5, qui écrit `allocation-counter` en dépendance facultative qu'elle active (et non en dépendance de test).
- **`atomic_refcell` n'est que dans `t3dd_tasks`** (`WorkerLocal`, `BlockOutput`, l'entrée) ; la phrase du §10 « dans les manifestes des deux crates » se lit « par `t3dd_tasks` ».
- **`crossbeam-queue`** : `t3dd_tasks` ne la prend en direct que si L2 en emploie un type ; la file globale passe par `BoundedQueue` de `t3dd_collections` (§10).
- **Les macros des commandes** : `t3dd_tasks` les prend par `t3dd_command`, qui les réexporte (`commandes.md`, amendement 3) ; `t3dd_command_macros` n'est pas au §3.1.

**Amendement 3 (2026-11-20, validé par DEC-233)** : ce que le lot L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `run_probe_loop(iterations, &MonotonicClock) -> Nanos` ne peut ni s'arrêter au seuil (§3.25) ni tourner sur une horloge d'essai (§12), et le §4 la rangeait dans `t3dd_tasks` | `run_probe_loop(iterations, &dyn ProbeClock, cut: Option<NanoDuration>) -> ProbeRun`, dans `t3dd_topology` (le §14) ; `MonotonicClock` implémente `ProbeClock`. « `t3dd_tasks` le mesure (L1) » du §3.25 se lit « `t3dd_topology` » | §3.25, §4 |
| 2 | le §10 ne donnait pas de condition de cible à `gdt-cpus`, qui n'agit que sous macOS, Linux et Windows (0.2606.1) | `gdt-cpus` sous ces trois systèmes seulement. Sous macOS, la structure vient des clés `sysctl` ; `gdt-cpus` n'y pose que les classes | §3.23, §10 |
| 3 | sous Android, aucune classe n'était posée (`gdt-cpus` n'y agit pas), alors que la table du §3.23 dit « gentillesse » | sous Android, la classe se pose par la gentillesse du thread, par les fonctions sûres de `rustix` (`thread::gettid`, `process::setpriority_process`, option `process`), et se relit de même. Sous iOS, la classe reste refusée avec la raison `unavailable_on_platform`, visible ; sa pose (« comme macOS ») demande un appel au système sans interface sûre : dossier DEC-083 en P7 | §3.23, §10 |
| 4 | le masque d'affinité n'était pas lu sous Android | `rustix` (option `thread`) sous Linux et Android lit le masque du processus ; sous Android, le fait n'est absent que si cette lecture échoue | §3.3, §3.23, §10 |
| 5 | `available_parallelism` ne rend qu'un entier, jamais la fraction du quota que la règle arrondit au-dessus (2,5 donne 3) | la crate lit elle-même le groupe de contrôle (version 2 `cpu.max`, version 1 `cpu.cfs_quota_us` et `cpu.cfs_period_us`) et prend le plus strict de toute la hiérarchie ; `available_parallelism` reste la borne quand rien n'est lisible | §3.3 |
| 6 | le mode basse consommation sous Linux : « non lu en P1 » (§3.3) contre `/sys/class/power_supply` (§3.23) ; être sur batterie n'est pas ce mode | sous Linux, `/sys/firmware/acpi/platform_profile` à `low-power` donne le mode ; un fichier absent ou illisible note le fait absent, avec sa raison. Sous Android, le fait est absent. L'état thermique se lit dans les zones thermiques | §3.3, §3.23 |
| 7 | un seul nœud mémoire sous Windows, alors que `gdt-cpus` 0.2606.1 les lit | les nœuds mémoire sous Windows viennent de `gdt-cpus` | §3.23 |
| 8 | la capacité des niveaux sous Windows : donnée au §3.25, un rang seulement au §3.3 | le §3.3 a raison : un rang (`EfficiencyClass`) ; sous Windows, le rapport entre niveaux est mesuré, comme sous macOS | §3.25 |
| 9 | la règle du bruit (DEC-103) est dans `bench/shared`, dont le moteur ne peut pas dépendre | la règle vit dans le socle, `t3dd_base::noise` (`NOISE_IQRS`, `noise_threshold`), écrite par ce lot ; `t3dd_topology` l'appelle. `bench-runner` la prendra de `t3dd_base` au lot LT suivant (`workspace.md`), qui retire sa copie | §3.25 |
| 10 | cinq constantes du code manquaient au §9 | constantes nommées, lues avant que les réglages existent : `SAME_LEVEL_RATIO` (0,9 : sous ce rapport de capacité ou de fréquence, deux cœurs sont de deux niveaux), `CALIBRATION_RUNS` (5, la médiane de l'étalonnage de la longueur), `PROBE_PIECES` (16), `MOST_CACHE_INDICES` (16) et `MOST_TRIP_POINTS` (32), bornes de lecture | §9 |
| 11 | l'API de L1 dépassait l'esquisse du §4 | entrent au §4 : les types de description des topologies, les ensembles d'unités, la règle de placement, les fonctions des règles dérivées, les champs de `WorkerPlan` (domaines, masque des workers d'image, cœurs gardés libres), et deux codes du domaine `task`, déclarés par L1, que L5 reprend dans sa liste | §4 |
| 12 | la page du manuel n'avait pas de lot | la page `docs/manual/` de l'ordonnanceur s'écrit avec ses commandes, à L5 | §14 |
| 13 | sous Linux, aucun masque ne vaut pour tout le processus : `sched_getaffinity` ne lit que celui d'un thread | les unités permises sont le masque du thread principal croisé avec `cpuset.cpus.effective` du groupe de contrôle, qui borne vraiment le processus ; un `taskset` posé sur un seul thread n'est vu que pour ce thread, et la doc le dit | §3.3 |
| 14 | le point 6 ne comptait que `low-power`, alors qu'un portable dont `platform_profile` n'offre que `quiet` ou `cool` y met l'économiseur | sous Linux, `low-power` donne le mode basse consommation ; `quiet` et `cool` le donnent seulement si `platform_profile_choices` n'offre pas `low-power` (sinon ce sont des profils de bruit ou de chaleur choisis par l'utilisateur) | §3.3, §3.23 |
| 15 | la relecture toutes les 2 s gardait la structure selon le seul texte de `online` | la structure est gardée avec `online`, `intel_pstate/no_turbo`, `cpufreq/boost` et le `cpuinfo_max_freq` d'un processeur par politique de fréquence (un turbo coupé par politique, sous `amd-pstate`, change aussi les niveaux) ; un domaine de dernier cache qui couvre deux nœuds mémoire (Xeon en SNC) est coupé par nœud sous Linux comme sous Windows, chaque part prenant la taille du cache au prorata de ses unités ; si `online`, le masque et le quota n'ont pas changé non plus, la topologie gardée est rendue telle quelle, sans rien reconstruire | §3.3, §9 |
| 16 | le second indice du ralentissement (la classe relue du thread principal) se lisait sous Android, où la gentillesse 0 du thread principal se lit en dessous de `Critical` | ce second indice ne vaut que sur les systèmes d'Apple, comme le dit le tableau du §3.25 ; ailleurs, il n'est pas lu | §3.25 |

**Amendement 4 (2026-11-20, validé par DEC-233)** : ce que la conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4, dans `t3dd_topology` : `TopologyReader` (`new`, `read` qui rend `Reread { topology, changed }`, `topology`) ; `CpuTopology::levels_in_use` ; `CoreLevel::units_permitted` ; `UnitDescription::memory_node` (le nœud mémoire d'une unité, 0 si le système ne le donne pas) ; `EnergyState::absent` ; les champs `WorkerPlan::units` et `fast_units` ; la lecture du rapport entre niveaux (`read_level_ratio`, `LevelRatioReading`, `LevelRatioAbsence` et ses raisons `participants_not_covering`, `groups_not_parted`, `measure_cut`, `probe_off`, `LevelRatioRule`, `LevelRatioParticipants`, `level_ratio_participants`, `HARDWARE_THREADS_NOT_TOLD`) ; la référence de la sonde (`ProbeReference`, `ProbeVerdict`, `ProbeLength`, `ProbeLengthRule`, `ProbeBlocked`, `probe_threshold`) ; `ClassRefusal`, `main_thread_says_throttled`, `Share`. Les raisons sont celles que `task.topology.get` montrera (L5) | §4 |
| 2 | entrent au §4, dans `t3dd_base::noise` : `NOISE_IQRS`, `ONE_STEP_FACTOR`, `noise_threshold`, `Gap`, `noise_gap`, `noise_gap_of_means` (écrite pour `bench-runner`, qui la prend au lot LT suivant), `real` (un entier en réel, la seule conversion de ce genre), et la médiane et l'écart entre quartiles par interpolation (`median_and_range`), à un seul endroit pour le moteur et les bancs | §3.25, §4 |
| 3 | la règle 2 du §3.3 et le point 3 du §3.25 se lisent sur les **niveaux en usage** (au moins un cœur permis), non sur le niveau 0 : les capacités sont rapportées au plus rapide en usage, les niveaux rapides et le rapport entre niveaux aussi, et la coupure se fait en autant de groupes que de niveaux en usage. Un processus tenu hors du niveau 0 par un masque n'a ainsi ni F = 0 ni rapport faux | §3.3, §3.25 |
| 4 | `t3dd_topology` dépend aussi de `t3dd_math` (couche 0), seul chemin des fonctions transcendantes (`core.md` §3.12) : le logarithme du rapport entre niveaux | §3.1, §10 |
| 5 | une relecture qui échoue garde la dernière topologie lue (`topology()` la rend toujours, et la lecture réussie suivante ne dit « changé » que si elle diffère) | §3.3 |
| 6 | sous Linux, sans cache partagé annoncé mais avec plusieurs nœuds mémoire, un domaine par nœud, comme sous Windows | §3.23 |

**Amendement 5 (2026-11-23, validé par DEC-233)** : ce que l'écriture de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le graphe se branche sur le noyau par un appel direct, le plus rapide : `ordonnanceur-L3` ajoute son bras dans `participant/worker.rs` (`run_found`) et sa forme dans `queue/task_ref.rs`, qui laisse libres les deux bits de forme ; ces deux fichiers de L2 lui sont permis pour cela seulement | §3, §14 |
| 2 | sept files globales au lieu de quatre : s'ajoutent le fond réservé aux workers de frame et deux files de tâches bloquantes (service, fond), pour tenir le plafond des bloquantes sans jamais reposer une tâche ; une tâche `Service` ou `Deferred` posée par un participant va droit à la file globale de sa bande | §3 |
| 3 | une tâche en boîte (une fermeture `Send` mais pas `Sync`) vit dans une place de la réserve des tâches en boîte ; leur nombre est le réglage `task.boxed_task_slots`, dont le défaut suit la règle de `task.global_queue_slots` ; L2 le porte dans `SchedulerConfig`, L5 le déclare | §3, §9 |
| 4 | formes du §4 : `ThreadProvider::spawn` prend une taille de pile ; `DedicatedSpec` a `role`, `class: Option<ThreadClass>`, `stack_bytes: Option<u64>` (le défaut vient du réglage du rôle) ; `WorkerLocal::with_mut` rend `Option<R>` | §4 |
| 5 | entrent au §4 : `Scheduler::start_with(config, topology, provider)`, `spawn_fixed_to(AttachedId, …)`, `is_finished`, `cancel`, `set_perf_hint(sink)`, `report_lot_duration`, `wake_service_at` et `clear_service_deadline` (le gardien du temps), `open_frame_run` et `close_frame_run`, `advance_stage`, `throttle_reading`, `status`, `thread_list` ; `AttachedThread::wait_task(TaskHandle)`, l'attente coopérative d'une tâche en boîte (celle d'un `RunTicket` reste à L3) | §4 |
| 6 | `SchedulerConfig` ne porte que les valeurs posées par l'auteur ; les règles dérivées de la sonde (rapport entre niveaux, facteur, seuil de retour) sont calculées par l'ordonnanceur depuis sa propre mesure ; L5 aligne la déclaration des réglages sur cette config | §9 |
| 7 | `loading_only` agit comme `between_runs` tant que la frame ne dit pas quelles pistes simulent ; le lot de `frame.md` qui le dit le raccorde | §3.15 |
| 8 | en L2, la règle de fin de nœud est approchée : un worker lent qui aide ne vole qu'une file d'au moins deux tâches ; la règle sur « les derniers lots d'un nœud » est écrite par L3, qui connaît les nœuds | §3.23 |
| 9 | un changement de famille ajoute ou retire des workers par famille, il ne change pas un worker de famille ; une classe changée est reposée au repos suivant du thread | §3.15 |
| 10 | `task.pin_workers` n'était porté par aucun lot : `ordonnanceur-L2` l'applique, à sa reprise, au démarrage de chaque worker, par une fonction `pin_current_thread(unit)` qu'il écrit dans `t3dd_topology` (fichier nouveau `src/pin.rs`, permis à L2) : `gdt-cpus` sous macOS, Linux et Windows là où il le sait, `rustix` sous Android et Linux ; macOS, qui ne fixe pas un thread à une unité, rend `unsupported_on_platform`, que `task.worker.list` montre (L5) | §3.3, §9, §14 |
| 11 | `OsThreadId` est l'identifiant du système sous Linux et Android, le numéro du moteur ailleurs | §4 |
| 12 | `zero_worker_threads_run_everything_on_caller` couvre en L2 les tâches fixes et en boîte des quatre bandes ; L3 y ajoute la variante avec un graphe | §12 |
| 13 | la sonde et la remesure ne tournent qu'au repos d'un worker de frame après du travail ; au repos complet, rien ne sonde et le fait devient absent passé l'âge maximal ; une remesure n'a pour participants que les workers | §3.25 |
| 14 | L2 déclare ses codes dans `participant/error.rs` : `task.pool_full`, `task.inbox_full`, `task.queue_full`, `task.blocking_in_frame_band`, `task.blocking_without_worker`, `task.thread_spawn_failed`, `task.too_many_threads`, `task.stopping`, `task.unsupported_on_platform`, `task.wait_inside_task` (accordé par l'amendement 32), `task.wait_on_worker` ; L5 reprend la liste fermée | §9 |

**Amendement 6 (2026-11-23, validé par DEC-233)** : ce que la relecture de L2 (tour 1) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le registre des threads (inscriptions, mises à jour de classe et de placement, `thread_list`, `status`) est tenu par un verrou ordinaire : il ne sert jamais sur le chemin d'une frame (démarrage, sortie d'un thread, commandes) ; la génération d'une place avance sous ce verrou | §3.15, §4 |
| 2 | la taille de départ d'une arène est `memory.arena.initial_bytes` de `core.md` (§9 : 4 × la page lue) ; le « 1 Mio proposé » du §6 tombe | §6 |
| 3 | les compteurs d'un participant tiennent sur une seule ligne de cache (§3.17) | §3.17 |
| 4 | la session du conseil de performance a un seul propriétaire, le gardien du temps ; les rapports lui arrivent par une file bornée, et un nouveau récepteur ferme l'ancien | §3.23 |
| 5 | la marge de minuterie des threads de service vaut sous Android comme sous Linux (DEC-142) | §3.23 |
| 6 | `apply` suit pour chaque réglage le moment que dit le §9 : `conductor_class` tout de suite, tailles de pile et classes dédiées à la création du thread, `pin_workers` au repos de chaque worker (et quand la topologie change), `max_dedicated` tout de suite, le registre étant taillé au plus haut de sa plage ; un nombre n'est écrit qu'après une croissance réussie | §9 |
| 7 | une mesure du rapport entre niveaux est toujours close : celui qui voit l'échéance passée la ferme (lecture vide ou coupée) ; un worker ne refuse de dormir que s'il a une place dans la mesure et ne l'a pas encore rejointe | §3.25 |
| 8 | avec `task.frame_helps_background = never`, une tâche de fond posée par la famille de frame va à la file de fond de service | §3.13 |
| 9 | précisions des corrections : un rapport de durée ne réveille le propriétaire du conseil de performance qu'à mi-file (jamais un réveil par frame), un changement de période ou de récepteur tout de suite ; un second qui attend la même tâche reçoit `task.wait_taken` ; `SchedulerConfig::arena_initial_bytes: Option<usize>` (`None` : la règle de `core.md`) ; un échec d'ouverture de compte mémoire rend `memory.accounts_full` | §3.23, §4, §9 |

**Amendement 7 (2026-11-23, validé par DEC-233)** : ce que la relecture de L2 (tour 2) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | la file des rapports du conseil de performance a son propre réglage, `task.perf_hint.queue_slots` (défaut 64, 8 à 4 096, `machine = none`, appliqué au démarrage) ; elle réveille son propriétaire à mi-file, soit en quelques lots au lieu de plusieurs secondes ; L5 le déclare | §3.23, §9 |
| 2 | sans worker de service, le participant attaché qui attend (`wait_task`) fait aussi le travail du gardien du temps (`take_due`, conseil de performance), comme `pump` | §3.15, §3.23 |
| 3 | `task.perf_hint = off` ferme la session tout de suite ; `auto` la rouvre (§9, immédiat) | §9 |
| 4 | quand `pin_workers` passe à `off` ou que la règle ne donne plus d'unité, le worker est replacé sur toutes les unités du processus au repos suivant | §9 |
| 5 | quand `frame_helps_background` passe à `never`, l'étagère réservée aux workers de frame est versée dans la file de fond de service | §3.13, §9 |

**Amendement 8 (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 2 de L2 ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un worker a un état de départ à trois valeurs (reste, prié de partir, part) ; il ne part que par un compare-and-swap à son repos ; une croissance garde un worker prié de partir qui n'a pas encore décidé : réduire puis aussitôt regrandir une famille ne ferme ni ne recrée aucun thread | §3.15, §9 |
| 2 | `wake_one` compte le chercheur avant de prendre le bit et le retire si aucun bit n'est pris ; s'il était le dernier et qu'un dormeur est arrivé entre-temps, il réessaie (aucun réveil perdu) | §3.14 |
| 3 | `PinState::ReleaseRefused(refus)` : le système refuse de replacer un worker déjà placé, sur toutes les unités ou sur celles d'une nouvelle règle ; il garde ses anciennes unités et l'enregistrement le dit | §4, §9 |
| 4 | ce que l'étagère des workers de frame garde au passage à `never` (file de fond pleine) est servi par le service après son propre fond, ou par l'attaché sans worker de service | §3.13 |
| 5 | entrent au §4 : `SchedulerConfig::perf_hint_queue_slots`, `PERF_HINT_QUEUE_SLOTS_MIN`, `PERF_HINT_QUEUE_SLOTS_MAX` ; un nouveau récepteur du conseil de performance attend dans une place à lui, un plus récent remplace celui que le propriétaire n'a pas encore pris | §3.23, §4 |
| 6 | le rôle de gardien du temps se passe : un participant qui le rend alors qu'une échéance reste posée réveille un worker de service ; `wake_one` rend la main tout de suite quand personne ne dort (aucune écriture partagée par dépôt quand tous les workers travaillent) ; l'échéance du gardien est une file d'une place, sans verrou (un dépôt plus récent l'emporte) | §3.9, §3.14 |

**Amendement 9 (2026-11-23, validé par DEC-233)** : le protocole de recherche et de sommeil, écrit une fois (quatre passages de conformité de L2 ont trouvé des réveils perdus à chaque correction locale). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une seule règle, `stop_searching(family, place, Found | Sleeping | Leaving)`, est le seul moyen de cesser de compter comme chercheur, pour un worker comme pour un attaché ; un participant qui renonce à dormir parce qu'il voit du travail recompte comme chercheur ; seul le dernier chercheur d'une famille réveille, et seulement pour du travail qu'un dormeur de cette famille prend | §3.14 |
| 2 | « le travail que prend un dormeur de cette famille » est **un seul prédicat**, lu à la fois par `has_work` et par `stop_searching` (étagère de fond de l'image sans worker d'image, étagère orpheline à `never`, bandes) : jamais deux copies de la règle | §3.13, §3.14 |
| 3 | barrière `SeqCst` après `end_search` pour tout arrêt sauf `Found`, et avant toute lecture du masque des dormeurs qui décide d'un réveil (`wake_worker` comme `wake_one`) | §3.14 |
| 4 | le rôle de gardien du temps passe au moment où le gardien prend du travail alors qu'une échéance reste posée, et seulement s'il n'était pas compté comme chercheur (sinon la chaîne de réveils y pourvoit déjà) ; précise l'amendement 8 point 6 | §3.9 |
| 5 | le protocole a un modèle loom (§10, §12) qui garde les ordres mémoire réels et couvre : un poseur indépendant en course avec un départ, deux tâches (chaîne), deux poseurs (reprise de `wake_one`), l'étagère réservée aux workers avec un attaché qui s'endort (`wake_worker`), une famille sans worker avec deux attachés | §10, §12 |

**Amendement 10 (2026-11-23, validé par DEC-233)** : ce que le cinquième passage de conformité de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `wake_worker` qui rend le dernier compte pose la barrière, relit le prédicat, et réveille par `wake_one` si du travail que prend n'importe quel dormeur attend et que personne d'autre ne cherche | §3.14 |
| 2 | le prédicat « travail d'un dormeur » applique la règle de fin de file pour un lent (une file d'au moins deux tâches, une étagère de plus d'une tâche) ; les étagères de tâches bloquantes sont du travail réservé aux workers de service (un attaché ne les compte pas) | §3.13, §3.14 |
| 3 | le passage de rôle du gardien se décide au moment où il trouve du travail, et seulement s'il n'était pas compté comme chercheur à ce moment ; quand le dernier chercheur part sans travail alors qu'une échéance est posée, un worker de service est réveillé pour la garder | §3.9 |
| 4 | après `set_wanted`, un `notify` sur chaque famille dont le prédicat change (famille passée à 0 : l'étagère devient prenable par les attachés) | §9 |
| 5 | `close_frame_run` et la pose sur l'étagère réservée ont chacun une barrière `SeqCst` entre leur écriture et leur lecture | §3.13 |
| 6 | précise l'amendement 9 point 3 : une lecture `SeqCst` du masque qui suit une opération `SeqCst` du compteur suffit, sans barrière séparée ; le modèle loom a un scénario ciblé par mécanisme (fonctions seules, 3 ou 4 fils), et la chaîne `Found` a un test pas à pas | §3.14, §12 |

**Amendement 11 (2026-11-23, validé par DEC-233)** : ce que le septième passage de conformité de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un gardien du temps qui part (réduction de sa famille), compté ou non comme chercheur, rend le rôle ; s'il reste une échéance et aucun autre gardien, un worker de service est réveillé pour la garder | §3.9 |
| 2 | le prédicat du sommeil du service (`sleeper_work(Service)`) compte les tâches d'image que le service aide à prendre, sous la règle de fin de file, comme `find` et `has_work` : une seule fonction décide de ce qu'un worker de service peut prendre | §3.9, §3.14 |
| 3 | à une pose d'image sous la règle de fin de file, le réveil du service lit d'abord la file du poseur, puis l'étagère, et ne lit une file que si la tâche y est entrée (pas de lecture de la file d'un autre participant) | §3.13 |
| 4 | le scénario loom du départ avec échéance est à part (3 fils : un worker qui s'endort et peut devenir gardien, un chercheur qui part sans travail, une échéance ; variantes : un gardien déjà en place, le gardien qui part) ; il vérifie à la fin qu'une échéance restante a un gardien ou un worker éveillé ; les autres scénarios ne posent pas d'échéance | §12 |
| 5 | l'armement d'une échéance (`set_deadline`) a une barrière `SeqCst` entre l'écriture de l'échéance et la lecture du gardien, en face de celle du gardien qui part (rendre le rôle, barrière, lire l'échéance) ; le scénario de l'échéance a les variantes « le gardien part, compté ou non, pendant que l'échéance est posée » | §3.9, §12 |

**Amendement 12 (2026-11-23, validé par DEC-233)** : ce que le début de L3 (graphe) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | complète l'amendement 5 point 1 : pour se brancher sur le noyau de L2, et pour cela seulement, chacun par un point d'accroche court, L3 touche aussi `participant/mod.rs` (un champ de `Shared` dont le type vit dans `graph/` : table des graphes et des ports de fin ; les ré-exports utiles), `participant/config.rs` (un champ `graph: GraphConfig` de `SchedulerConfig`, le type dans `graph/`, qui porte les réglages `task.graphs.*`, `task.ports.max`, `task.graph_cache_entries`, `task.inline_plans_max`, `task.batches_per_participant`, `task.min_blocks_per_batch`, `task.chain_exclusive`, `task.wake_worth_ratio`, `task.cost_learning_weight`, `task.cost_sample_period`, `task.node_timing`, `task.panic.on_system`, `task.test.shuffle_seed`), `participant/scheduler.rs` (la création de ces tables dans `start_with`), `participant/worker.rs` (le cas « tâche de graphe » de `run_found`, et le vidage du cache de graphes au repos), `participant/attached.rs` (une seule attente commune aux poignées de la réserve et aux exécutions, les méthodes `run_graph*`, `wait(RunTicket)`, `is_done`, et un `Drop` qui rend les nœuds liés à ce thread à leur exécution), `participant/context.rs` (le nœud du lot en cours, pour `spawn_child` et `is_cancelled`) et `participant/post.rs` (une pose de tâche de graphe qui suit les règles de réveil communes, sans les recopier). Le protocole de sommeil et de réveil de L2 ne change pas ; le modèle loom gagne un scénario pour la fin d'un nœud | §14 |
| 2 | `NodeSpec` porte `origin: NodeOrigin { System, Template }` : un nœud de système (déclaré par un module, `SystemDecl` d'`ecs.md`) ou un nœud du gabarit de l'étape (posé par le moteur). Une panique dans un nœud de système suit `task.panic.on_system` ; dans un nœud du gabarit, elle arrête toujours dans l'ordre | §3.24, §4 |
| 3 | « arrêter le moteur dans l'ordre », pour `t3dd_tasks` : l'exécution finit en `RunOutcome::Failed { node, code: task.node_panicked }` (code ajouté à la liste fermée du §4 et au §9), l'entrée rendue ; le propriétaire de l'entrée (la façade, `core-L7`) arrête le moteur et publie `engine.stopped_on_panic`, qui n'appartient pas à cette crate | §3.24, §4, §9 |
| 4 | `NodeId` est le rang d'un nœud dans son graphe compilé (`NodeRank`, un `u32`) ; `SuspendedSystem.step` est un `u64` opaque donné par le propriétaire de l'entrée à chaque exécution (`t3dd_frame` y met son numéro de pas) : `t3dd_tasks` ne connaît pas `TickIndex` | §4 |
| 5 | `AccessSet` porte des `AccessKey(u32)` opaques définies dans `t3dd_tasks` ; l'ECS donne à chaque clé du monde (`ecs.md` §3.4) son numéro : la couche du dessous ne voit pas celle du dessus | §3.7, §4 |

**Amendement 13 (2026-11-24, validé par DEC-233)** : ce que l'écriture de L3 a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les erreurs de compilation, de liaison et d'installation d'un graphe ont leur type, `GraphError` (pas `TaskError`) ; codes ajoutés à la liste fermée et au §9 : `task.graph_unknown_node`, `task.graph_too_large` (au-delà de 65 534 nœuds ou 65 535 blocs), `task.output_out_of_range`, `task.bound_thread_gone` (un nœud lié à un thread parti avant de l'exécuter : le lot échoue proprement) | §4, §9 |
| 2 | `install_graph` rend `InstallRefused` avec le graphe (pour le réessayer) ; `signal_milestone` rend un résultat ; `RunInput::step_mark()` (0 par défaut) est le pas opaque de l'amendement 12 point 4 ; une contrainte d'ordre désigne un nœud par sa place dans la liste ; `SuspendedSystem` porte aussi le nom du système et l'emplacement de son graphe | §4 |
| 3 | l'entrée d'une exécution vit, pendant un lot, dans une file d'une seule place : un nœud exclusif la retire puis la remet (une prise et un rendu atomiques, sans demander que l'entrée soit `Sync`) | §3.8 |
| 4 | après l'installation d'un graphe, chaque worker endormi est réveillé une fois pour vider son cache, afin que l'ancien graphe soit libéré ; jamais en régime établi | §3.7 |
| 5 | `Scheduler::suspended_systems()` et `resume_system()` sont à L3 ; la commande `task.system.resume` et ses sujets restent à L5 | §3.24, §14 |

**Amendement 14 (2026-11-24, validé par DEC-233)** : ce que le tour 1 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | « son poseur la prend » (§3.20) ne vaut que pour un poseur worker : une tâche de graphe posée par un thread attaché prévient toujours, car il peut quitter `pump` ou `wait` en laissant sa file | §3.20 |
| 2 | la panique est attrapée aussi autour d'une tâche enfant (à toute profondeur) et autour du `plan()` d'un nœud de système, et traitée comme celle d'un lot : l'unité du nœud est comptée, l'entrée revient toujours | §3.24 |
| 3 | une tâche enfant porte le nœud de son parent, à toute profondeur : un petit-enfant est compté dans le nœud, qui ne finit qu'après lui | §3.7 |
| 4 | chaque participant, attachés compris, dit son cache propre (« au repos ») aussi au départ d'une exécution qu'il lance, pas seulement dans `pump`, `wait` et à son départ | §3.7 |
| 5 | code ajouté à la liste fermée et au §9 : `task.output_needs_growth` (un manque de place de `BlockOutput`, distinct de `task.output_busy`) ; la pose dans une boîte de réception distingue « pleine » de « thread parti » (`task.inbox_full`, `task.bound_thread_gone`) | §3.18, §4, §9 |
| 6 | l'issue d'un nœud exclusif (`RepeatStep`, `EndRun`, comme `Continue` et `Finish`) s'applique à sa dernière unité, quand ses enfants ont fini | §3.7 |
| 7 | `signal_milestone` est refusé hors d'une exécution en vol, et un jalon ne compte qu'un signal par pas | §3.7, §4 |
| 8 | la pile des nœuds finis d'un participant grandit au repos (`at_rest`), jamais pendant une image : la table tient le plus grand nombre de nœuds installé ; le cache des graphes est réservé à la création du participant, suit le nombre de graphes vivants (agrandi au repos) et remonte en tête l'entrée qui sert ; le défaut de `task.graph_cache_entries` est « le nombre de graphes vivants » | §3.7, §9 |
| 9 | une exécution lancée sans port (`run_graph`) qui échoue le dit à son attente : `wait` et `is_done` rendent l'issue (`Done`, `Ended`, `Failed`) | §4 |
| 10 | quand toutes les files sont pleines, un départ ou une suite se fait par une boucle, jamais par un appel récursif ; le retrait d'un graphe qu'un lecteur tient rend `Busy` | §3.7 |

**Amendement 15 (2026-11-24, validé par DEC-233)** : ce que les corrections du tour 1 de L3 ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | remplace la première moitié de l'amendement 14 point 8 : la pile des nœuds finis est chaînée à travers les nœuds eux-mêmes (un lien par nœud) ; elle n'alloue jamais, et la table n'a plus à tenir le plus grand nombre de nœuds | §3.7 |
| 2 | code ajouté à la liste fermée et au §9 : `task.milestone_refused` (un jalon signalé hors d'une exécution en vol, ou deux fois dans un pas) | §4, §9 |
| 3 | précise l'amendement 14 point 9 : `wait(ticket)` rend `RunWait { Finished(RunOutcome), NotYet }` et `is_done` rend `Option<RunOutcome>` ; l'issue est gardée jusqu'à la fin de l'exécution suivante du même graphe (au-delà, l'attente voit `Done`) ; une attente ne rend la main qu'après la libération de l'emplacement de l'exécution, si bien qu'une exécution lancée aussitôt n'est jamais refusée `task.graph_busy` | §4 |
| 4 | précise l'amendement 14 point 2 : l'entrée remise à un port de fin (`CompletionPort::finish`) qui panique part avec lui ; le worker survit et le défaut est écrit au journal | §3.24 |
| 5 | précise l'amendement 5 point 8 : un worker de la famille lente qui prendrait le dernier lot d'un nœud de frame le rend à l'étagère globale pour la famille rapide, seulement s'il existe un worker de frame ; un nœud compte ses blocs pas encore pris | §3.7 |

**Amendement 16 (2026-11-24, validé par DEC-233)** : ce que le tour 2 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | précise l'amendement 15 point 3 : le compteur des exécutions closes n'avance que par `fetch_max` ; `wait` et `is_done` savent qu'une exécution est finie par ce seul compteur ; l'issue se lit sans que le worker qui l'écrit attende jamais un lecteur (deux places alternées selon la génération, ou un compteur de séquence) : aucun verrou qui tourne sur le chemin d'une image | §4 |
| 2 | précise l'amendement 14 point 7 : un signal de jalon porte le pas de son exécution, et un signal périmé est jeté ; un signal dont la pose est refusée ne compte pas ; `EndRun` remet à zéro les nœuds qui n'ont pas fini | §3.7, §4 |
| 3 | la liste d'attente des départs et suites quand toutes les files sont pleines est réservée à la création du participant et agrandie au repos ; pleine, la tâche reste en main et se repose après la suivante : jamais d'allocation pendant une image | §3.7 |
| 4 | précise l'amendement 15 point 5 : un worker lent ne rend le dernier lot d'un nœud que si un worker de frame dort ou cherche ; sinon il l'exécute (pas de va-et-vient) | §3.7 |
| 5 | remplace la seconde moitié de l'amendement 14 point 8 : le cache des graphes d'un participant est indexé par numéro d'emplacement (version et corps par case), agrandi au repos avec la table : une lecture par tâche, sans parcours ; le réglage `task.graph_cache_entries` est retiré du §9 et de `GraphConfig` | §3.7, §9 |
| 6 | un départ armé (`run_graph_after`) dont la pose échoue reprend aussi la suite armée après lui, par une boucle : aucune exécution armée n'est laissée occupée | §3.7 |
| 7 | une tâche fixée par la réserve (`spawn_fixed_to`) vers un thread parti rend `task.bound_thread_gone`, comme un nœud lié | §4 |
| 8 | `GraphError::ExclusiveUnordered` et son code, que plus rien ne produit (amendement 14), sortent de l'interface et de la liste fermée ; `AccessSet::conflicts` sort s'il n'a pas d'appelant | §4, §9 |
| 9 | une panique pendant la liaison (`bind`) est écrite au journal avec son message, puis rendue `task.bind_failed` ; la recherche d'un nœud du cycle se fait en temps linéaire (un prédécesseur retenu par nœud) | §3.8 |

**Amendement 17 (2026-11-24, validé par DEC-233)** : ce que les corrections du tour 2 de L3 ont trouvé et précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (défaut de L2 trouvé sous forte charge) le démarrage de l'ordonnanceur n'attend que les workers de frame, jamais ceux de service, qu'une machine chargée peut laisser sans cœur ; l'étalonnage de l'attente active se fait entre deux workers de frame (avec moins de deux, il n'a pas lieu et le défaut du réglage s'applique) ; le thread de démarrage lit lui-même la mesure des niveaux de cœurs et la clôt à l'échéance, au plus tard une fenêtre de mesure plus tard : aucun worker ne la clôt pendant cette lecture | §3.4, §3.5 |
| 2 | précise l'amendement 16 point 3 : la liste d'attente des files pleines, réservée à la création du participant et agrandie au repos, grandit encore si elle est pleine pendant une image (aucun worker ne viderait les files sinon) ; cette allocation est comptée et se voit dans les compteurs | §3.7 |
| 3 | complète l'amendement 12 : pour les points 10 et 14, L3 touche aussi `participant/error.rs` (`TaskError::BoundThreadGone`, `task.bound_thread_gone` pour `spawn_fixed_to`), `throttle.rs`, `scheduler.rs`, `worker.rs`, `participant/mod.rs` et `tests/l2_probe.rs` ; les modèles loom du compteur des exécutions closes et de l'issue vivent dans `src/graph/model_close.rs` | §14 |

**Amendement 18 (2026-11-24, validé par DEC-233)** : ce que le tour 3 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | remplace le mécanisme de l'amendement 16 point 2 : « signalé » est un bit du mot du jalon, à côté de la marque de pas ; un signal le pose par un échange atomique qui vérifie la marque dans le même mot, un refus de pose l'enlève de la même façon ; `start` arme les jalons avant de publier la marque ; aucune fenêtre où un signal jeté compte pour un autre pas | §3.7, §4 |
| 2 | un emplacement compte ses signaux de jalon en vol ; `install` et `release` rendent `Busy` tant qu'il n'est pas à zéro : un signal en retard n'est jamais lu avec un autre corps | §3.7 |
| 3 | précise l'amendement 16 point 1 : l'issue d'une exécution est gardée en mots atomiques, relue avec la génération avant et après (compteur de séquence) : elle ne se perd plus quand un lecteur ancien tient une place | §4 |
| 4 | un départ armé refusé ne rend son emplacement occupé qu'après avoir écrit l'échec, la génération et la clôture | §3.7 |
| 5 | précise l'amendement 16 point 4 : un dernier lot rendu par un worker lent porte une marque ; celui qui le reprend l'exécute | §3.7 |
| 6 | précise l'amendement 17 point 2 : les compteurs de croissance de la liste d'attente et des derniers lots rendus sont visibles dans `task.status` | §4, §9 |
| 7 | le cache d'un participant ne dépasse jamais `MOST_GRAPHS` cases ; le repos ne parcourt le cache que si une installation a eu lieu depuis | §3.7 |
| 8 | (ce que les corrections ont précisé) le mot d'un jalon tient la marque du pas, le bit « signal pris » et les unités restantes ; l'armement d'un jalon se fait par un échange atomique (jamais une simple écriture), pour qu'il s'ordonne avec les échanges concurrents ; l'issue d'une exécution garde les noms des nœuds et les codes par leur numéro dans la table des noms ; un code d'utilisateur hors des listes fermées est numéroté sur le chemin d'une exécution en échec, sous le verrou de cette table (jamais en régime établi) ; L3 touche aussi `participant/scheduler.rs` (`graph_spill_growths`, `graph_tail_handoffs` de `SchedulerStatus`) et `participant/throttle.rs` ; les modèles loom du jalon vivent dans `src/graph/model_milestone.rs` | §3.7, §4, §14 |

**Amendement 19 (2026-11-24, validé par DEC-233)** : ce que la relecture des tests de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les modèles loom appellent le code réel du moteur : le code concerné est générique sur ses atomiques (`src/atomics.rs` : `Hardware` pour le moteur, sans coût, `Explored` pour loom), comme la file de vol de L2 ; jamais `cfg(loom)`, qui casserait les autres tests et `check.sh` ; `close_run`, `fail_refused`, `epoch_to_close`, `KeptOutcome`, `MilestoneWord`, `open_step` et les mouvements d'un signal (`accept_signal`, `withdraw_signal`, `play_signal`) sont ce code commun | §3.7, §12 |
| 2 | `SchedulerStatus::inbox_waiting` : le nombre de tâches qui attendent dans les boîtes des threads attachés | §4, §9 |
| 3 | remplacé (la relecture a montré que `SeqCst` ne suffisait pas : `release` pose « occupé » pour prendre l'emplacement, et un signal qui voit ce « occupé » se croit dans une exécution) : un signal de jalon tient la cellule du corps de l'emplacement (emprunt partagé) depuis avant son compte « en vol » jusqu'après la pose de sa tâche ; `install` et `release` lisent le compte des signaux en vol **cellule tenue** (emprunt exclusif) ; les accès restent acquire/release, sans `SeqCst` ; un modèle loom vérifie un signal en concurrence avec `release` et avec `install` ; une tâche de jalon qui ne trouve pas l'état de son nœud rend quand même son compte | §3.7 |
| 4 | complète l'amendement 12 : pour ces points, L3 touche aussi `src/atomics.rs` (neuf), `src/queue/steal.rs`, `src/queue/mod.rs`, `src/participant/mod.rs` et `src/lib.rs` | §14 |
| 5 | une seule famille de traits d'atomiques : la file de vol de L2 (`queue/steal.rs`) passe sur `Atomics` de `src/atomics.rs` (`I64`, `compare_exchange` ajoutés), et ses anciens traits disparaissent ; une issue ne s'écrit que par un seul chemin | §3.7 |
| 6 | complète le point 3 : `install` et `release` lisent le compte des signaux en vol une première fois **avant** de prendre la cellule (refus `Busy` sans la toucher), puis encore cellule tenue ; un worker distingue « cellule tenue un instant » de « pas de corps » : sur une cellule tenue, la tâche (et une tâche orpheline) se repose ou se rejoue un instant plus tard, jamais jetée, et le compte « en vol » d'un signal revient toujours à zéro (un emplacement n'est jamais perdu) ; le modèle loom joue la tâche du signal par un worker qui emprunte en partagé et vérifie le retour à zéro | §3.7 |
| 7 | une exécution finie tôt (`EndRun`) arme tous ses jalons au-delà de sa marque (`step_mark + 1`), comme la fin d'un nœud, et `install` arme de même les jalons du corps qu'il installe (un graphe jamais lancé refuse un signal), comme un départ refusé après l'ouverture de son pas (entrée refusée, tâche de départ refusée) avant de rendre l'emplacement libre ; la fin d'un nœud passe par la même fonction : un signal arrivé après ne joue plus rien de cette exécution (aucun système hors d'une exécution, aucune exécution fermée deux fois) ; le modèle loom vérifie qu'aucun signal n'est posé hors d'une exécution | §3.7 |

**Amendement 20 (2026-11-24, validé par DEC-233)** : ce que la conformité de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un port de fin reçoit toujours l'entrée de son exécution : l'enregistrement d'un port cherche une place libre en lecture partagée et ne prend en exclusif qu'une place vue libre ; la fin d'une exécution qui trouve la cellule de son port tenue relit un instant plus tard, jamais ne jette l'entrée ; un départ ne refuse pas un port bien enregistré (`UnknownPort`) pendant cet instant | §3.8 |
| 2 | le type interne d'un travail de graphe s'appelle `GraphWork` | §3.7 |
| 3 | `install` relit l'indicateur « exécution en vol » une fois la cellule tenue : un corps n'est jamais remplacé au milieu d'une exécution ; les noms des nœuds s'enregistrent avant la prise de la cellule (section exclusive courte, DEC-080) | §3.7 |
| 4 | les modèles loom appellent `arm_past` et la règle « compté avant de libérer » de la fin d'un nœud (fonction générique sur `Atomics`) au lieu de la recopier | §3.7, §12 |
| 5 | un départ armé refusé publie le code de l'erreur reçue (`task.busy`, `task.graph_unknown`…), pas toujours `task.queue_full` ; le message de `Busy` dit ses trois causes (exécution en vol, cellule tenue par un lecteur, signal encore à jouer) | §3.7, §9 |
| 6 | quand la liste des corps retirés est pleine, l'installation (et de même la libération d'un emplacement, qui retire aussi un corps) est refusée ; une place y est réservée avant de remplacer un corps (`InstallRefused`, code `task.graph_retired_full`) au lieu de lâcher le corps : la dernière référence d'un corps n'est jamais celle d'un participant | §3.7, §9 |
| 7 | l'indicateur « rendu » d'un nœud ne s'écrit que s'il est levé (une lecture avant) ; l'inscription d'une attente d'exécution porte la génération attendue (une inscription laissée par l'exécution précédente ne fait pas refuser l'attente suivante) | §3.7 |
| 8 | le code `NODE_UNBOUND`, que le type `BoundGraph` rend impossible, disparaît du §4 et du §9 | §4, §9 |
| 9 | L3 touche aussi `tests/l2_common/mod.rs` (`within` relance la panique du fil du test avec son message) ; les constantes de structure des mots (demi-mot, masques) sont nommées une fois et réutilisées (`START_SHIFT`, `HALF_MASK`) ; une conversion qui tronque est masquée ou dite voulue ; les commentaires renvoient aux amendements, jamais aux comptes rendus de relecture | §14 |

**Amendement 21 (2026-11-24, validé par DEC-233)** : comment L4 (voies, minuteurs, travaux de fond) se branche sur L2 et L3, ce que l'arrêt de son implémenteur avant le code a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les fichiers de L2 et de L3 que L4 touche** (exception écrite, comme l'amendement 12 pour L3 ; pour se brancher, et pour cela seulement, par des points d'accroche courts) : `participant/mod.rs` (trois champs de `Shared`, `lanes`, `timers`, `jobs`, dont les types vivent dans `lane.rs`, `timer.rs`, `job.rs` ; la marge de minuterie du service dans `CreationRules` ; les réexports) ; `participant/config.rs` (trois champs de `SchedulerConfig`, `lanes: LaneConfig`, `timers: TimerConfig`, `jobs: JobConfig`, tous `Copy`, types dans les fichiers de L4) ; `participant/scheduler.rs` (leur création dans `start_with`, leur application dans `apply` au moment que dit le §9, les méthodes publiques des esquisses ci-dessous, qui délèguent aux fichiers de L4, les champs de `SchedulerStatus`, le point 13, le retrait de l'appel à `pour_frame_shelf`) ; `participant/worker.rs` (le bras des deux jetons du point 4 dans `run_found` ; la marge de minuterie du point 14) ; `participant/context.rs` (la place du travail dans `TaskContext`, pour `is_cancelled` et `publish_progress`) ; `participant/take.rs` et `participant/post.rs` (points 7 et 8) ; `participant/error.rs` (point 16) ; `queue/task_ref.rs` (point 4) ; `fixed.rs` (le texte de `TaskTraits::family`, point 7) ; `graph/run.rs` (un appel après chaque fermeture d'exécution, point 11) ; `wake_model.rs` (le scénario du point 7) ; `tests/l2_threads.rs` (seulement les commentaires et les attentes que le point 7 change) ; `lib.rs` (exports) ; `Cargo.toml` (`t3dd_command`, DEC-234, nommée dans `public-deps` : `JobRunner` implémente son trait, `job_runner` prend son registre, `JobTraits` porte sa `JobPriority`). Les comptes de L4 vivent dans ses propres tables, pas dans les compteurs par participant, qui tiennent sur une ligne de cache (amendement 6 point 3). Le protocole de sommeil et de réveil ne change que par le prédicat du point 7, toujours une seule fonction (amendement 9 point 2) | §14 |
| 2 | **`JobRunner` atteint le registre sans cycle** : `Scheduler::job_runner(&self, registry: Weak<t3dd_command::Registry>) -> JobRunner`, que la façade donne à `Registry::set_runner`. `JobRunner` tient l'état commun de l'ordonnanceur (`Arc`) et un `Weak` vers le registre ; chaque travail reçu garde une copie de ce `Weak` dans sa place (un compteur de références faibles, aucune allocation), et chaque pas le promeut le temps d'appeler `Registry::step_job`. Le registre possède le runner, le runner ne possède pas le registre. Le registre des commandes est de l'infrastructure, pas une donnée de jeu : la règle qui refuse `Arc` aux données de jeu ne le vise pas (§3.8). Coût : deux opérations atomiques sur le compteur du registre par pas de commande, rien par pas d'un travail du moteur ni par tâche de frame. Registre parti (promotion refusée) : le travail est lâché, sa place rendue, compté. **Écartés** : (a) un `Arc` fort du registre dans `Shared`, lu sans opération atomique : la dernière référence de `Shared` part avec le dernier fil qui la tient (un worker qui sort après l'arrêt, un thread attaché), et le registre finirait là, avec ses entrées-sorties (son dossier de reprise), sur un fil qui n'est pas celui de la façade ; (b) une fermeture `Arc<dyn Fn(JobTask) -> JobPoll>` donnée par la façade : elle tiendrait le même `Weak` ou le même `Arc`, plus une allocation et un appel indirect ; (c) un runner qui ne fait que planifier et un appelant qui avance les travaux : il faudrait un fil qui tienne `&Registry`, le conducteur (C-2 le refuse) ou des fils à nous (un second ordonnanceur) ; (d) un registre `'static` laissé fuir : sa fin ne tournerait jamais. Le `Weak` évite le cycle et garde la fin du registre sur le fil de la façade, à la condition du point 20 | §3.13, §4 |
| 3 | **Les places des travaux** : deux réserves fixes dans `Shared`, faites au démarrage. Les places des travaux de commande : `JobConfig::command_places`, que la façade remplit de `job.max_running` de `commandes.md` (la taille de la table des travaux du registre) ; le registre ne fait jamais tourner plus de travaux à la fois, et un travail mis de côté (`JobPoll::Parked`) ne tient pas de place : une place ne manque jamais. Les places des travaux en pas du moteur : `task.job_slots` (point 15). Une place : un mot d'état (libre, prête, en cours, en pause d'énergie, en attente de place), sa génération, l'annulation, la progression, les dépassements de suite et la rétrogradation ; le travail dans une file d'une place (`BoundedQueue`, comme les tâches en boîte : déplacé entre fils, jamais partagé, sans verrou), soit le `JobTask` de `t3dd_command` par valeur avec son `Weak`, soit la boîte d'un travail du moteur. `spawn`, que `wake_job` appelle aussi depuis une frontière, prend une place libre, y range le travail et pose son jeton (`Poster::Outside`) : ni allocation ni verrou. `JobPoll::Continue` : la même place sert, son jeton est reposé au bout de l'étagère (chaque travail a son tour) ; `Parked` : la place est rendue, le registre rappelle `spawn` à la reprise ; `Done` : la place est rendue. Réserve pleine : refus `task.job_table_full`, le travail revient dans `SpawnRefused` | §3.13, §4, §6 |
| 4 | **Le jeton d'un pas, d'un vidage ou de la libération des graphes retirés n'est pas une tâche de la réserve** : trois sous-formes de la forme « réserve » de `TaskRef`, dans les bits libres au-dessus du numéro de place (une place de travail et sa génération ; une voie et sa génération ; la libération des graphes retirés, sans champ, amendement 31 point 32). `pool_slot` ne les prend pas ; `run_found` a leur bras ; celui d'un pas ou d'un vidage fait le `TaskContext` comme pour une tâche de la réserve, celui de la libération des graphes retirés n'en fait pas (amendement 31 point 32 (d)) (`started` posé hors des bandes de frame). Par rapport à une tâche à charge fixe (la proposition), chaque pas évite la prise et le rendu d'une place de la réserve, six opérations atomiques environ, et ne peut plus être refusé `task.pool_full`. Un jeton ne va jamais dans une boîte de réception | §3.5, §3.13 |
| 5 | **Un travail de commande ne tourne jamais sur un worker de frame**, quelle que soit sa priorité : son pas ne voit pas `should_yield` (`JobCtx` n'a ni budget ni `TaskContext`), et un pas qui touche un fichier le lit ou l'écrit sur son fil (le stockage natif répond tout de suite, `StorageStart::Ready`). Bandes : `Interactive` en `Service` (une personne attend : pris par le service avant le fond, après les tâches courtes de service), `Normal` et `Background` en `Deferred`. Il est **déclaré bloquant** (étagères des tâches bloquantes, au plus `task.service.max_blocking` à la fois, §3.10) quand le stockage du registre répond tout de suite (`StorageBackend::answers_at_once`, lu à `spawn`) et que la famille de service a des workers ; sinon il va à l'étagère non bloquante de sa bande, qu'un participant attaché prend. Sa durée est mesurée : un pas plus long que son budget est compté et nommé (`task.step_overran`, nom de la commande). Corrige la proposition (des pas de commande sur les workers de frame entre deux exécutions, rangés au service après des dépassements) : les premiers dépassements retarderaient chacun le début d'une étape d'une durée sans borne, et un pas qui lit un fichier endormirait un worker de frame. Corrige aussi le §13, « Attendu de `commandes.md` », point 1 : `should_yield` et les workers de frame sont pour les travaux en pas du moteur (point 6) | §3.13 |
| 6 | **Les travaux en pas du moteur** (le décodage d'une scène, `scene.md` §3.12) : le trait `SteppedJob` (`step(&mut self, &TaskContext) -> JobStep`, le `JobStep` de `t3dd_command`, une seule définition, DEC-072) remplace le trait `JobTask` du §4, dont le nom heurtait celui de `t3dd_command`. `Scheduler::job_spawner()` rend un `JobSpawner` clonable : `spawn_job(Box<dyn SteppedJob>, JobTraits) -> Result<JobHandle, TaskError>`, `cancel_job`, `job_state`. La boîte est allouée une fois par l'appelant, hors de la frame. `JobTraits { priority: JobPriority, blocking: bool }`, `JobPriority` de `t3dd_command`. Le pas reçoit le `TaskContext` de son jeton : `should_yield`, `is_cancelled` (le drapeau de sa place), `publish_progress`. `JobHandle` est un numéro (place, génération), `Copy`, comme `TaskHandle` ; l'annulation passe par `JobSpawner::cancel_job` (le `JobHandle::cancel(&self)` du §4 tombe) | §3.13, §4 |
| 7 | **Quelle famille prend un pas** : un pas de travail du moteur, non bloquant et non rétrogradé, va sur **l'étagère des pas** (`Shelf::DeferredForFrame`), que prennent les workers de frame entre deux exécutions **et la famille de service à tout moment** (après ses étagères `Service` et `Deferred`), ainsi qu'un participant attaché quand il n'y a pas de worker de service. À la pose, un worker de service est réveillé s'il en dort un (il ne retarde aucune étape) ; sinon, entre deux exécutions, un worker de frame. Un pas bloquant va à l'étagère des tâches bloquantes de fond ; rétrogradé (`task.step_overruns_before_demotion` dépassements de suite), à l'étagère `Deferred`, service seul, jusqu'à la fin du travail, écrit au journal et compté. Corrige la proposition (choisir l'étagère à chaque pose selon qu'un worker de service dort) : un pas posé pour la frame juste avant une longue exécution attendrait sa fermeture pendant que le service, libéré entre-temps, ne le verrait pas ; avec beaucoup de pistes (un serveur, DEC-136), les exécutions se chevauchent et il attendrait longtemps ; et le choix à chaque pose fait osciller les réveils. Une étagère, deux familles : rien à choisir, aucun pas qui attend pendant qu'un worker dort. Ce qui en découle : `TaskTraits::family = Some(Family::Frame)` se lit « les workers de frame le prennent aussi, entre deux exécutions ; le service toujours » ; `pour_frame_shelf` et `frame_shelf_orphaned` disparaissent (DEC-131), et avec eux l'amendement 7 point 5 et l'amendement 8 point 4 ; à `task.frame_helps_background = never`, la frame ne prend plus l'étagère et rien n'est versé ailleurs ; le prédicat du sommeil du service (`sleeper_work(Service)`) compte l'étagère, toujours une seule fonction ; `wake_model.rs` gagne le scénario « un pas posé, tous endormis, exécution ouverte ou non : il est pris ». Les bandes de frame n'y gagnent aucune lecture | §3.6, §3.13 |
| 8 | **Un jeton refusé par une étagère pleine n'est jamais perdu** : il va dans la **liste des reprises** de cette étagère (une `BoundedQueue<u64>` par étagère de fond, de capacité places de commande + places en pas + `task.max_lanes` + 1, pour le seul jeton de libération des graphes retirés qui peut attendre (amendement 31 point 32) : une place, une voie ou le jeton de libération y est au plus une fois, la liste n'est jamais pleine), compté (`task.overflowed`) ; chaque prise sur cette étagère y reprend d'abord un jeton (une lecture relâchée d'un compte quand la liste est vide). Une étagère pleine a du travail, donc sera vidée : la reprise suit l'événement qui fait la place, sans interrogation (D16), et aucun jeton n'est exécuté sur place par un fil qui ne sert pas sa bande. Vaut pour `spawn`, la repose après `Continue`, le vidage d'une voie, la reprise après l'énergie, celle d'une voie arrêtée et la libération des graphes retirés (amendement 31 point 32) | §3.6 |
| 9 | **L'état d'énergie** : `Scheduler::set_energy_state(&EnergyState)`, que la façade appelle au démarrage et à chaque changement de `power.low_power_mode` ou de `power.thermal_state` qu'elle écrit au registre des réglages, simulé compris (`setting.fact.simulate`) ; le test y pose son double. L'ordonnanceur garde les deux faits en atomiques et en tire un drapeau « fond en pause » : `task.background.respect_energy` et (mode d'économie actif, ou état thermique au moins `task.background.pause_at_thermal`) ; un fait absent ne met rien en pause ; `apply` recalcule le drapeau. **Seuls les travaux de priorité `Background`, de commande ou du moteur, cèdent** : un pas trouvé en pause n'est pas joué, sa place passe à la liste des pauses (capacité : les places, jamais pleine) sans être reposée ; quand le drapeau tombe, toutes sont reposées ; un pas en cours finit. La place est inscrite, puis une barrière, puis le drapeau relu ; en face, le drapeau baissé, une barrière, puis la liste vidée : aucun travail n'y reste oublié (modèle loom, point 17). Précise le §3.23 point 5 (« les pas de la bande `Deferred` ») : un enregistrement (`persist`, priorité `Normal`) ou un chargement qu'une personne attend ne s'arrête pas des heures parce qu'un portable est en mode d'économie ; les systèmes qui publient ces faits le demandent ainsi (par exemple, sous macOS et iOS : reporter ce dont personne n'a besoin tout de suite, réduire l'activité en mode d'économie, https://developer.apple.com/documentation/xcode/responding-to-power-notifications, lue le 2026-11-24), et la règle vaut sur toutes les plateformes où le fait se lit. `task.status` dit le nombre de travaux en pause et pourquoi | §3.23 point 5, §4 |
| 10 | **Les voies** : `Scheduler::open_lane(LaneSpec) -> Result<Lane, TaskError>`, hors de la frame, prend une case de la table des voies (`task.max_lanes` cases, faites au démarrage) et y alloue la file de la voie (`BoundedQueue` d'éléments : `TaskKind`, charge, prérequis) ; table pleine : `task.lane_table_full`. `Lane`, possédé par son module (`Send + Sync`) : `push(&self, kind, payload, after: Option<RunTicket>)`, sans allocation ; file pleine : `task.lane_full`. Un dépôt qui trouve une place libre (compteur atomique, au plus `max_concurrent`) pose un jeton de vidage (point 4) dans la bande de la voie. Le vidage exécute les éléments sur place, l'un après l'autre ; entre deux éléments, il rend la main quand `should_yield` le dit et se repose, sa place gardée ; en partant, il rend sa place et relit la file (aucun élément oublié). **Un seul vidage à la fois tire la tête** : un drapeau de tirage pris par échange atomique, tenu le temps de prendre l'élément et de lire son prérequis, jamais pendant son exécution ; un vidage qui le trouve tenu ne l'attend pas, il rend sa place, et celui qui rend le drapeau relit la file et les places et repose un vidage s'il le faut. Avec `max_concurrent > 1`, les éléments partent ainsi dans l'ordre de dépôt, et aucun ne double une tête arrêtée. Fermer (`Lane::close`, ou sa chute, à l'étape `stop` du module) : plus aucun dépôt ; les éléments en attente sont lâchés et comptés ; les vidages en cours finissent ; la case revient libre avec le dernier qui part, et sa file n'est libérée qu'à la réouverture suivante de la case, hors de la frame : la fermeture, souvent au nœud S3, ne libère ni n'attend rien. `Scheduler::lane_list()` pour `task.lane.list` (L5) | §3.14, §4 |
| 11 | **Une voie arrêtée sur un prérequis repart à la fermeture de l'exécution, sans interrogation** (D16) : le vidage range la tête dans la case de tête de la voie (une file d'une place), y note le `RunTicket`, compte la voie parmi les voies en attente (opération `SeqCst`), pose une barrière et relit en `SeqCst` la fin de l'exécution (`run_closed`) ; déjà close, il reprend. En face, `graph/run.rs` appelle la reprise des voies de `lane.rs` après chaque fermeture (`end_run`, et le départ armé refusé de `start_armed`) : le compte des exécutions closes avance par `fetch_max` `SeqCst` (amendement 16 point 1), puis une lecture `SeqCst` du nombre de voies en attente ; rien de plus quand il vaut 0 ; sinon le parcours de la table et, pour chaque voie dont le prérequis est clos, un échange atomique « arrêtée → reprise » (un seul gagnant) et la pose d'un vidage. Coût sur le chemin d'une exécution quand aucune voie n'attend : une lecture | §3.14 |
| 12 | **Les minuteurs** : une table fixe sans verrou (`task.max_timers` cases, plus une pour le point 13), faite au démarrage. `Scheduler::arm_timer(TimerSpec) -> Result<TimerHandle, TaskError>` (pleine : `task.timer_table_full`) ; `disarm_timer(TimerHandle) -> bool` (après le retour, aucun départ nouveau ; un départ en cours finit : la tâche n'atteint ses données que par des numéros) ; `retime_timer(TimerHandle, NanoDuration) -> bool` (la nouvelle période vaut dès l'échéance suivante : une lecture qui s'espace au repos, comme celle de la pression, `core.md` §6.4) ; `timer_list()` pour `task.timer.list`. La tolérance d'un minuteur : `TimerSpec::tolerance_ns`, sinon `task.timer.tolerance_fraction` de sa période ou, pour un minuteur à une seule échéance, du délai entre l'armement et l'échéance. **Regroupement** : le gardien du temps de L2 n'a qu'une échéance ; elle vaut le plus petit (échéance + tolérance) des minuteurs armés ; à son passage, la tâche de départ fait partir sur le gardien, en bande `Service`, tous les minuteurs dont l'échéance est passée, dans l'ordre de leurs échéances (à égalité, l'ordre d'armement) : jamais un minuteur avant son échéance, jamais après sa fenêtre ; le tri se fait dans l'arène de la tâche, sans allocation. Un minuteur périodique garde sa phase (échéance suivante = précédente + période ; les périodes manquées sont sautées et comptées). Sans minuteur armé, l'échéance est effacée : aucun réveil. **Deux poses concurrentes ne perdent rien** : chaque changement de la table (armer, désarmer, changer une période, un départ) avance un compteur de versions après avoir publié sa case ; qui pose l'échéance lit la version, parcourt la table, pose le plus petit, puis, après une barrière, relit la version et recommence si elle a bougé : la dernière pose vient toujours d'un parcours qui a vu tous les changements (modèle loom, point 17) | §3.12, §3.23 point 5, §4 |
| 13 | `Scheduler::wake_service_at` et `clear_service_deadline` (L2) passent par la table : un minuteur à une seule échéance, de tolérance nulle, dans la case réservée ; une pose plus récente le remplace, `clear_service_deadline` le désarme. L'échéance du gardien n'a plus qu'un propriétaire, la table ; les tests de L2 qui s'en servent ne changent pas | §4 |
| 14 | **La marge de minuterie des workers de service** (Linux, Android) : un worker de service pose sur lui-même, à son démarrage, `task.service.timer_slack_us` quand il est non nul, par la fonction de L2 (`set_current_timer_slack`, `rustix`) ; le réglage vaut à la création du thread (§9) et passe par `CreationRules`. Un refus est écrit au journal et dans la fiche du thread ; ailleurs, rien n'est appelé | §3.23 point 5 |
| 15 | **Réglages** (L5 les déclare, L4 les porte dans `SchedulerConfig`) : `task.job_slots` (entier ou `auto` ; `derived(job_slots_rule, reads = [cpu.levels])` : `JOB_SLOTS_PER_PARTICIPANT` (16) par participant possible, au moins `JOB_SLOTS_MIN` (256) ; un travail en pas est un morceau de travail parallèle : seize par participant gardent chaque cœur occupé avec de la marge, les morceaux de plus attendent chez leur propriétaire ; 16 à 65 536 ; travaux ; P ; démarrage) ; `task.max_lanes` (entier ; 64 ; `machine = none` : les voies viennent des modules, pas du matériel ; 1 à 4 096 ; voies ; P ; démarrage). `JobConfig::command_places` n'est pas un réglage : c'est `job.max_running`, que la façade passe. `task.step_overruns_before_demotion`, `task.background.respect_energy` et `task.background.pause_at_thermal` entrent dans `JobConfig`, `task.max_timers`, `task.timer.tolerance_fraction` et `task.service.timer_slack_us` dans `TimerConfig`, aux défauts, bornes et prises d'effet du §9 ; une tolérance changée vaut pour les armements et les départs qui suivent | §9 |
| 16 | **Codes** de la liste fermée, déclarés par L4 dans `participant/error.rs` (variantes de `TaskError`), repris par L5 : `task.lane_full` et `task.timer_table_full`, déjà au §4, et deux neufs, `task.lane_table_full` et `task.job_table_full`. `JobRunner` rend un refus en `CommandError::new(code, message)` dans `SpawnRefused` | §4, §9 |
| 17 | **Modèles loom sur le code du moteur** (générique sur `Atomics`, amendement 19 point 1 ; jamais `cfg(loom)`), dans les fichiers de L4 : la pose de l'échéance des minuteurs (deux armements concurrents, un armement contre un départ, un désarmement contre un départ : l'échéance finale est le plus petit des minuteurs armés, un minuteur désarmé ne part plus) ; une voie arrêtée contre la fermeture de son exécution (aucune voie oubliée, une seule reprise) ; le drapeau de tirage d'une voie à `max_concurrent = 2` ; la pause d'énergie contre sa levée ; la liste des reprises contre une prise ; et, dans `wake_model.rs`, le scénario du point 7 | §10, §12 |
| 18 | **Tests de L4** (`tests/l4_*.rs`), en plus de ceux du §14 : `command_job_never_on_frame_worker`, `stepped_job_taken_by_service_while_a_run_is_open`, `lane_resumes_when_its_run_closes` (aucun réveil tant qu'elle attend), `lane_never_overtakes_a_stopped_head` (`max_concurrent` 1 et 4), `overflowed_token_comes_back`, `job_steps_allocate_nothing` (`spawn` depuis une frontière, pas, reprise), `registry_gone_drops_its_jobs`, `normal_job_keeps_running_when_hot` (à côté de `background_yields_when_hot`, joué sur des travaux `Background`), `timer_never_fires_before_due_nor_after_window`, `wake_service_at_goes_through_the_table` | §12, §14 |
| 19 | `worker_counts` et le plafond des tâches bloquantes, au contenu de L4 au §14, sont déjà écrits par L2 (`Scheduler::worker_counts`, `running_blocking`) : L4 n'y ajoute que le test `blocking_write_never_runs_on_a_frame_worker` | §14 |
| 20 | **Demandé à `core-L7`** (la façade), que sa ligne ne porte pas encore : tenir le registre des commandes dans un `Arc` ; au gel, `registry.set_runner(Box::new(scheduler.job_runner(Arc::downgrade(&registry))))` ; remplir `JobConfig::command_places` de `job.max_running` avant de démarrer l'ordonnanceur ; appeler `set_energy_state` au démarrage et à chaque changement des faits `power.*` qu'elle écrit, simulés compris ; à l'arrêt, arrêter le conducteur, puis `Scheduler::stop` (plus aucun pas en cours), puis lâcher son `Arc` du registre sur son propre fil, où le registre finit (test `registry_ends_on_facade_thread`) ; publier un `JobSpawner` par `RegistryBuilder::publish` (`commandes.md` amendement 25), pour les commandes qui lancent des travaux en pas | §14 |
| 21 | **Pour les autres lots** : `commandes-*`, rien ; `BackgroundRunner::spawn` et `Registry::step_job` ne changent pas, `commandes-L11` (amendement 25) non plus pour eux, et L4 ne l'attend pas (`JobTask` reste `Send` : l'état remis est un `Box<dyn Any + Send>`). `scene-L4`, qui attend déjà `ordonnanceur-L4` : ses décodages en pas passent par le `JobSpawner` publié, priorité `Normal` (ils ne cèdent pas à l'énergie). `frame-*` : rien de neuf. L4 attend aussi `ordonnanceur-L3`, fusionné (point 11) | §14 |

Esquisses (elles remplacent au §4 `JobTask`, `JobStep` et `JobHandle::cancel` de `t3dd_tasks`) :

```rust
// job.rs
pub struct JobRunner { /* Arc<Shared> (infrastructure), Weak<t3dd_command::Registry> */ } // impl t3dd_command::BackgroundRunner
pub trait SteppedJob: Send + 'static { fn step(&mut self, ctx: &TaskContext<'_>) -> t3dd_command::JobStep; }
#[derive(Clone, Copy)] pub struct JobTraits { pub priority: t3dd_command::JobPriority, pub blocking: bool }
#[derive(Clone)] pub struct JobSpawner { /* Arc<Shared> */ }
impl JobSpawner {
    pub fn spawn_job(&self, job: Box<dyn SteppedJob>, traits: JobTraits) -> Result<JobHandle, TaskError>; // the box made off the frame
    pub fn cancel_job(&self, job: JobHandle) -> bool;                       // read between two steps
    pub fn job_state(&self, job: JobHandle) -> SteppedJobState;              // Running { permille }, Finished, Cancelled, Failed { code } (amendment 34 point 27)
}
#[derive(Clone, Copy)] pub struct JobHandle { /* place, generation */ }
#[derive(Clone, Copy)] pub struct JobConfig { pub job_slots: Count, pub command_places: u32, pub step_overruns_before_demotion: u32,
                                              pub respect_energy: bool, pub pause_at_thermal: ThermalLevel }
pub const JOB_SLOTS_PER_PARTICIPANT: u32 = 16;  pub const JOB_SLOTS_MIN: u32 = 256;
// lane.rs
pub struct LaneSpec { pub name: &'static str, pub max_concurrent: NonZeroU32, pub capacity: NonZeroU32, pub band: Band }
pub struct Lane { /* Arc<Shared>, case, generation */ }                     // owned by its module; closed on drop
impl Lane {
    pub fn push(&self, kind: &'static TaskKind, payload: TaskPayload, after: Option<RunTicket>) -> Result<(), TaskError>;
    pub fn close(self) -> LaneClosed;                                         // LaneClosed { dropped: u32 }
}
#[derive(Clone, Copy)] pub struct LaneConfig { pub max_lanes: u32 }
// timer.rs
pub struct TimerSpec { pub name: &'static str, pub module: ModuleName, pub kind: &'static TaskKind, pub payload: TaskPayload,
                       pub first_due: Nanos, pub period: Option<NanoDuration>, pub tolerance_ns: Option<u64> }
#[derive(Clone, Copy)] pub struct TimerHandle { /* case, generation */ }
#[derive(Clone, Copy)] pub struct TimerConfig { pub max_timers: u32, pub tolerance_fraction: f64, pub service_timer_slack_us: u32 }
// participant/scheduler.rs
impl Scheduler {
    pub fn job_runner(&self, registry: Weak<t3dd_command::Registry>) -> JobRunner;   // given to Registry::set_runner
    pub fn job_spawner(&self) -> JobSpawner;
    pub fn set_energy_state(&self, state: &EnergyState);                             // at start and at each change of power.*
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError>;              // off the frame: allocates the lane's queue
    pub fn lane_list(&self) -> Vec<LaneReading>;
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError>;
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool;
    pub fn retime_timer(&self, timer: TimerHandle, period: NanoDuration) -> bool;
    pub fn timer_list(&self) -> Vec<TimerReading>;
}
```

**Amendement 22 (2026-11-24, validé par DEC-233)** : ce que l'écriture de L4 a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (DEC-080) un minuteur périodique coûte un réveil par période, quel que soit le nombre de workers de service : le gardien du temps qui va se rendormir pose la nouvelle échéance sans réveiller personne (il la verra en se rendormant) ; s'il prend du travail ensuite, il passe son rôle comme avant ; `sleep.rs`, `worker.rs` et le modèle loom du gardien changent avec cette règle, écrits par L4 (exception à la propriété des lots, L2 déjà fusionné) ; un test compte les réveils d'un minuteur de 20 ms sur 1, 2 et 4 workers de service | §3.12, §14 |
| 2 | L4 touche aussi `queue/mod.rs` (un réexport), les tests unitaires de `sleep.rs` (réécrits sur la règle du point 7 de l'amendement 21), `tests/l2_core.rs` (le test de `pour_frame_shelf` remplacé) et `graph/run.rs` (`job: None`) | §14 |
| 3 | un jeton de vidage refusé d'une voie de bande de frame attend dans la liste de reprise de la bande `Service`, et le vidage tourne alors en bande `Service` : les étagères de frame restent sans liste, aucune lecture de plus sur leur chemin | §3.7 |
| 4 | ce que les modèles loom ont demandé : les listes de reprise tiennent, en plus du compte des jetons en attente, un compte des prises (écrit seulement quand un jeton attend) et un nouvel essai du remplissage ; la pose de l'échéance des minuteurs commence par une barrière ; la prise de la tête d'une voie est une comparaison-échange | §3.7, §3.12 |
| 5 | interface en plus de l'esquisse : `SteppedJob::name()` (le nom du type par défaut), `Running { permille, stage }`, `TaskContext::publish_progress`, les lectures `JobStatus`, `TimerStatus`, `LaneReading`, `TimerReading`, l'erreur `LaneClosed` et `JOB_SLOTS_MAX` | §4 |

**Amendement 23 (2026-11-24, validé par DEC-233)** : ce que la relecture de L4 a trouvé (zone A : travaux de fond et branchement). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une place de travail de commande ne manque jamais : la réserve `command_places` vaut `job.max_running` plus le nombre de participants qui peuvent jouer un pas en même temps (un travail fini ou mis de côté rend sa place au registre avant de la rendre à l'ordonnanceur) ; test avec `job.max_running = 1` et un appelant qui relance à l'événement de fin | §3.7 (amendement 21 point 3) |
| 2 | l'annulation vise une génération : `cancel_job` range la génération annulée avec le drapeau, et seul ce travail-là la voit (jamais le travail neuf qui a repris la place) | §3.7 |
| 3 | l'annulation atteint un travail en pause d'énergie : comparaison-échange de l'état en pause vers « en file », puis le jeton est posé ; un travail de commande joue alors son dernier pas avec l'annulation (`step_job` la voit) et rend sa place | §3.7 (amendement 21 point 9) |
| 4 | (DEC-080) un pas qui rend `Continue` sur un worker de service ne réveille personne : le worker reprend lui-même le jeton ; une prise sur une liste de reprise vide ne coûte qu'une lecture relâchée, la barrière et la lecture ordonnée ne se paient que sur une prise réussie (le point 8 de l'amendement 21 se lit ainsi) | §3.7 |
| 5 | un pas bloquant d'un travail du moteur ne part jamais sur un worker de frame : quand la famille de service n'a plus de worker (`task.service_workers` à 0), il va sur l'étagère de la bande `Deferred` | §3.7 |
| 6 | la fiche du thread garde un refus de la marge de minuterie à part (`slack_refused`), distinct du refus de classe, et un `take_class` ne l'efface pas ; `JobStatus` dit pourquoi le fond est en pause (économie d'énergie, thermique, batterie) ; l'étape d'un travail s'écrit sans perte (pas de `try_borrow_mut` qui peut échouer) et se remet à vide quand une place est reprise | §3.7, §4 |
| 7 | (DEC-080) les places de travaux sont alignées sur la ligne de cache ; la file d'une place que seul un fil touche peut être autre chose qu'une `BoundedQueue` (une file simple sans atomiques), sans allocation après la création | §3.7 |

**Amendement 24 (2026-11-24, validé par DEC-233)** : ce que la relecture de L4 a trouvé (zone B : voies, minuteurs, gardien du temps). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | l'arène d'un participant se remet à zéro après chaque `run_due` (dans `worker.rs` et `attached.rs`, écrits par L4, exception) : le départ des minuteurs n'y laisse rien, même sans frame ni changement d'étape ; test : un minuteur de 1 ms pendant 1 s sans `advance_stage`, mémoire et allocations constantes | §3.12 (amendement 21 point 12) |
| 2 | la pose « sans réveil » du gardien qui revient (amendement 22 point 1) ne saute que le réveil d'un dormeur : après une barrière, un gardien déjà en place qui n'est pas celui qui pose est réveillé si l'échéance posée est plus proche que la sienne ; le modèle loom tient l'échéance comme une valeur et a un acteur qui arme pendant le retour du gardien | §3.12 |
| 3 | le gardien qui revient passe son rôle avant de rejoindre une mesure des niveaux ; `hand_over_time` ne réveille personne quand un worker de service cherche déjà ; une tâche de minuteur qui réarme ne réveille personne (la place de l'appelant est connue par le contexte de la tâche, pas par une variable propre au fil) ; désarmer le dernier minuteur ne réveille que le gardien | §3.12 |
| 4 | la génération d'une case de voie et son compte de places tiennent dans un seul mot : une reprise ou une prise de place d'une génération périmée ne touche jamais la voie réouverte ; une voie fermée pendant un vidage rend sa tête (comptée parmi les lâchés) et ne reste jamais « arrêtée » ; `open_lane` reprend l'état par la même voie | §3.7 (amendement 21 point 10) |
| 5 | (DEC-080) les voies arrêtées sont tenues dans un masque de bits : la fermeture d'une exécution ne lit que les voies qui attendent, jamais toute la table (le point 11 de l'amendement 21 se lit ainsi) | §3.7 |
| 6 | `end_fire` et `retime_timer` changent l'état d'une case par comparaison-échange (états `REARMED`, `CANCELLING`, `SETTING`), avec un modèle loom de ces états ; une période de 0 est refusée (`task.timer_period_invalid`) ; `task.max_lanes`, `task.max_timers` et `tolerance_fraction` sont bornés par les valeurs du §9 (2²⁰ cases au plus) | §3.12, §9 |
| 7 | `LaneReading.dropped` compte les éléments lâchés ; un minuteur en cours de départ reste dans `timer_list` et dans le compte des armés, la case réservée de `wake_service_at` n'y est pas | §4 |
| 8 | (zone C) l'arène d'un participant se remet aussi à zéro quand il va dormir (au repos), dans `worker.rs` et `attached.rs` : les pas de travaux et les éléments de voie qui écrivent dans `scratch()` ne la font pas grossir sans frame ; le test de zéro allocation a une phase sans `advance_stage` ni autre travail (arène initiale de 4 Kio, minuteur périodique de 1 ms, tolérance 0, environ 1 s, au moins 500 départs, 0 octet) et une phase avec pas, voies, travaux de commande (`JobRunner::spawn`, `wake_job`) et reprise après pause d'énergie | §3.12, §14 |
| 9 | (aligné sur `frame.md` amendement 7 point 11) la relecture de la pression mémoire est un minuteur de l'ordonnanceur (`arm_timer`), armé par la façade (`core-L7`), jamais posé par le conducteur ; il espace ses lectures au repos par les crochets de service que le conducteur appelle déjà (`arm_idle_wake`, `disarm_idle_wake`) ; le §3.12 se lit ainsi | §3.12 |
| 10 | ce que les corrections du tour 1 de L4 ont précisé : l'annulation d'un travail de commande en pause passe par `Scheduler::command_job_cancelled(JobId)`, appelé par la façade (`core-L7`) juste après `Registry::cancel_job` ; la place d'un travail garde sa file d'une place (une cellule exigerait un contenu partageable entre fils, ce qu'un travail en pas n'est pas), faite au démarrage, sans allocation ensuite ; état neuf des cases de minuteurs `RETIMING` ; une valeur de réglage ramenée dans ses bornes du §9 est dite au journal ; les aides atomiques communes vivent dans `atomics.rs` ; L4 regroupe aussi `checker()` de `graph/model.rs` (L3, exception) ; la phase « travaux de commande » du test de zéro allocation revient au lot des commandes qui prouve le registre sans allocation (`commandes-L8`) **Corrigé le 2026-11-27** (`commandes.md` amendement 35 point 2) : `command_job_cancelled` est appelé par l'implémentation de `BackgroundRunner::cancelled` de `t3dd_tasks`, que le registre appelle une fois l'annulation faite, et non par la façade. | §3.7, §3.12, §14 |
| 11 | ce que le tour 2 de la relecture de L4 a réglé : le mot `stopped` d'une voie porte sa génération (une reprise d'une génération périmée ne consomme jamais l'arrêt d'une voie rouverte) ; après l'effacement de son bit dans le masque des voies arrêtées, une reprise relit `stopped` et remet le bit si la voie s'est arrêtée de nouveau ; une place de travail n'est inscrite qu'une fois dans la liste des pauses (un drapeau par place), et l'annulation pendant une pause l'en retire ; la génération annulée se range par un maximum (`fetch_max`), jamais une annulation plus récente écrasée ; les tables se taillent sur les valeurs bornées du §9 ; la tolérance d'une case de minuteur s'écrit sous la protection `RETIMING`, et un minuteur en `SETTING` compte comme armé ; une attente active tourne un nombre borné de fois (constante nommée et justifiée), puis cède la main ; `JobStatus` dit les raisons de pause que le moteur connaît (économie d'énergie, thermique) ; la raison « batterie » viendra avec le fait batterie du cœur | §3.7, §3.12, §4 |
| 12 | ce que le tour 3 de la relecture de L4 a réglé : une case libre qu'`arm_timer` réserve passe par un état `CLAIMING` (la valeur libre des trois bits de phase), qui ne compte pas comme armé et n'apparaît pas dans `timer_list` ; `SETTING` reste le changement d'un minuteur armé, compté comme armé ; si `retime_timer` change la période pendant un départ, la tolérance reste celle de l'ancienne période jusqu'au départ suivant (une période au plus, effet bénin) ; l'annulation pendant une pause laisse l'entrée de la place dans la liste des pauses, marquée libre, et elle resservira si la place se remet en pause (le point 11 se lit ainsi) ; la fermeture d'une exécution efface le bit d'une voie qui n'est plus arrêtée (effacer, barrière, relire, remettre si besoin) ; une attente active tourne d'abord `SPINS_BEFORE_YIELD` fois avant de rendre la main ; `JobStatus.paused` est un compteur tenu à chaque entrée et sortie de pause, jamais un parcours des places ; une reprise tardive ne touche jamais une voie rouverte : l'arrêt et le mot des places portent la génération de la voie (points 4 et 11), et le bit du masque se relit pour la case (point 13) ; une visite de `runs_closed` n'emprunte pas la file, qu'aucune de ses opérations ne lit ; `open_lane` n'attend que les emprunts partagés d'un vidage, d'un dépôt, d'une fermeture ou d'un relevé | §3.7, §3.12, §4 |
| 13 | ce que la conformité de L4 a demandé : le nettoyage d'un bit périmé dans `runs_closed` relit l'arrêt de la case quelle que soit sa génération (le bit appartient à la case, comme dans `resume_stopped`), dans une fonction générique sur `Atomics` qu'un modèle loom explore ; `SchedulerStatus::counter` (lecture d'un compteur par son index) entre au §4 ; entrent dans les fichiers de L4 (exceptions) : `src/counters.rs` (`index` visible dans la crate), `src/graph/table.rs` (L3, l'attente par `Backoff` du point 12), `src/threads.rs` (`slack_refused`, amendement 23 point 6), `tests/l2_probe.rs` et `tests/l2_threads.rs` (aides de test mises en commun) ; les réglages lus par L4 sont ramenés dans leurs bornes du §9 et l'écart dit au journal (`task.job_slots` 16 à 65 536, `task.step_overruns_before_demotion` 1 à 1 000, `task.service.timer_slack_us` 0 à 100 000, `pause_at_thermal` parmi `warm`, `hot`, `overheat`) ; le refus de `JobRunner::spawn` dit sa cause (réserve pleine, ou ordonnanceur qui s'arrête), un message par cause | §3.7, §4, §9, §14 |
| 14 | ce que la seconde conformité de L4 a demandé : quand une visite du masque (`runs_closed`) remet un bit qu'elle avait effacé, ou remet le bit après une reprise, elle traite l'arrêt qu'elle a revu comme une voie trouvée dans le masque : elle relit la génération de la case, regarde si l'exécution qu'attend sa tête est fermée et, si oui, reprend la voie et lance son vidage ; sinon le bit reste posé ; une voie dont la condition préalable est fermée ne reste donc jamais arrêtée, même au repos ; entrent au §4 les bornes publiques `JOB_SLOTS_LEAST`, `STEP_OVERRUNS_LEAST`, `STEP_OVERRUNS_MOST`, `PAUSE_AT_THERMAL_LEAST`, `TIMER_SLACK_US_MOST` (lues par L5 pour déclarer les réglages) ; `apply` ne borne et ne dit au journal que les réglages qui changent à chaud | §3.7, §4, §9 |

**Amendement 25 (2026-11-25, validé par DEC-233)** : ce que l'écriture de L5 a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les commandes lisent l'ordonnanceur par un `SchedulerHandle` que la façade publie (l'ordonnanceur tenu par un `Weak`) ; la façade (`core-L7`) garde l'ordonnanceur dans un `Arc`, publie le handle, inscrit `TASK_SET` au registre (`declare_sets`) et appelle à son point de service `ThrottleEvents::observe` et la pompe des sujets (point 5) ; les réglages `task.*` forment 18 ensembles, un par domaine de noms (`task.dedicated_class.*` et `task.stack_bytes.dedicated.*` nommés par rôle) ; `task.throttle.probe_iterations` est facultatif (vide : étalonné au démarrage) ; les choix qui admettent `auto` (`tail_fast_only`, `steal.domain_first`, `perf_hint`, `throttle.probe`) ont `auto` pour défaut fixe et l'ordonnanceur applique sa règle | §4, §9 |
| 2 | `task.topology.plan` s'appelle **`task.topology.simulate`** (`plan` n'est pas un verbe de la grammaire) ; `task.topology.reread` pose une demande que la façade sert (elle tient le lecteur de topologie et pousse les faits au registre des réglages) ; son essai à blanc relit sur le fil de l'appelant | §9 |
| 3 | **la sonde d'allocation** (`allocation-probe`) n'installe pas d'allocateur global : elle lit un compteur par thread de l'option `counting` de `t3dd_alloc` (un seul allocateur global dans tout programme, l'étape `test-all-features` compile) ; L5 l'écrit dans `t3dd_alloc` (exception) et pose ses points d'accroche, avec les zones de profilage par tâche, dans `participant/worker.rs` (L2) et `graph/run.rs` (L3) (exceptions) ; critère : la sonde nomme une allocation | §3, §14 |
| 4 | le refus d'une classe temps réel pour l'audio applique le repli `task.realtime_audio_fallback_class`, et la fiche du thread (`ThreadRecord`, L2) garde la raison du refus et la classe de repli, montrées par `task.thread.list` ; test `realtime_audio_refusal_is_visible` ; écrit par L5 dans les fichiers de L2 (exception) | §3, §9 |
| 5 | les sujets d'état (`task.system_suspended`, `task.class_refused`, `task.workers.changed`, `task.overflowed`…) sont émis par une pompe : un compteur de générations par sujet dans l'état partagé, que la pompe compare à chaque point de service de la façade (sans allocation, sans verrou) ; écrite par L5 | §9 |
| 6 | aucun réglage déclaré sans lecteur : `range_affinity`, `realtime_audio_fallback_class` (point 4), `panic.capture_backtrace` et `overflow_report_interval_ms` sont lus là où le §9 les place, par L5 dans les fichiers de L2 à L4 (exceptions) ; la règle de la classe de service (`service_class_rule`) existe à un seul endroit, celle de L5, que `scheduler.rs` (L2) appelle | §9 |
| 7 | lectures complètes : `GraphSpec` porte un `name` (L3, exception) montré par `task.graph.list` ; la taille de la place de mesure et la source du rapport entre niveaux (mesuré, posé par le projet, déduit) sont lues de L2 (lecture rendue publique dans la crate, exception), jamais déduites par L5 | §4, §9 |
| 8 | le fait `cpu.levels` porte la capacité de chaque niveau (écrit par le fournisseur des faits, `core-L7`), pour que `setting.get` montre ce que l'ordonnanceur applique ; `cpu.quota` est une fraction des unités disponibles | §9 |
| 9 | `editor_lowers_its_class_while_child_plays` se joue par la fonction de l'éditeur et `apply` sur de vrais workers : aucune commande ne reçoit le début ou la fin d'un jeu enfant | §14 |
| 10 | fichiers de L5 en plus de sa liste : `src/commands/{declared,settings,topics}.rs` (sous-modules de `src/commands.rs`), les lignes d'export de `src/lib.rs`, `Cargo.toml` (DEC-234) et `Cargo.lock`, `docs/manual/scheduler.md` et sa ligne de `docs/manual/README.md`, et les exceptions des points 3, 4, 6 et 7 | §14 |
| 11 | (remplace le point 3 pour la sonde) **la sonde d'allocation n'écrit aucun `unsafe`** (DEC-083 : une autre voie existe) : sous l'option `allocation-probe`, le graphe sondé se joue avec un seul participant, et la sonde lit le compte d'allocations du processus (`t3dd_alloc`, option `counting`, l'allocateur compteur existant) avant et après chaque tâche ; une tâche dont le compte bouge est nommée ; la sonde est un outil de diagnostic, jamais le chemin d'une frame ; limite écrite : une allocation d'un autre thread pendant la tâche lui serait imputée (la sonde le dit dans `task.probe.status`) ; un compteur par thread, s'il devient nécessaire, demandera une crate-frontière et son dossier | §3, §14 |
| 12 | `task.range_affinity` n'est pas déclaré tant que `pin_workers = core` n'est pas mesuré (sa valeur `seeded` le suppose, et rendre une plage à un worker choisi demande un mécanisme de dépôt qui n'existe pas) : point à trancher par la mesure (DEC-223), aucun réglage sans lecteur | §9 |
| 13 | ce que la première relecture complète de L5 a tranché : la pile d'une panique (`task.panic.capture_backtrace`) est **capturée** sur le worker, sans résolution des symboles (la capture paresseuse de la bibliothèque standard), et **résolue hors de la frame**, au point de service, quand elle s'écrit au journal (§9 : « les symboles se résolvent hors du jeu ») ; la pile écrite est celle de la panique du système nommé, jamais une pile plus ancienne ; les sujets d'état sont espacés par sujet (`task.overflow_report_interval_ms`), pas par nom (une table par nom allouerait) ; `task.access_conflict` est déclaré par le lot qui le fait naître (les contrôles d'accès de `ecs-L6`), pas par L5 ; `task.system.resume` est une commande `admin` ; un test qui attend une classe de thread accepte un refus dit (classe refusée, raison et repli dans la fiche) là où la plateforme le refuse sans privilège | §9 |
| 14 | fichiers hors de la liste de L5, permis par les corrections de sa première relecture : `t3dd_topology` (`probe.rs`, `lib.rs` : `level_ratio_by_rule` et `LevelRatioOrigin`, la règle du rapport entre niveaux dit sa source ; puis, à la deuxième relecture, `class.rs`, `topology.rs` : `CpuTopology::same_machine`, la seule comparaison de l'essai à blanc et de la vraie relecture), `src/job.rs` (deux lecteurs de compteurs, pour que la pompe ne relise pas tout `jobs.status()`), `src/threads.rs` (`list_with_places`), les fichiers de L2 et L3 dans `participant/` et `graph/`, et les tests de L3 et L4 pour le constructeur `GraphSpec::new` ; l'interrupteur de capture de pile est porté par chaque fil d'un ordonnanceur (pas un drapeau du processus) ; l'instrumentation du profileur est hors de toute fenêtre de la sonde d'allocation (`probe::outside`) | §14 |
| 15 | ce que la deuxième relecture de L5 a tranché : la résolution des symboles d'une pile (qui prend, dans la bibliothèque standard, le même verrou du processus que la capture) ne se fait qu'à un point de service où aucune image ni aucun lot de pas n'est en vol, pour qu'un worker qui panique n'attende jamais derrière elle ; une pile capturée survit à la réinstallation du graphe jusqu'à son écriture ; une classe de thread accordée plus basse que demandée est un refus dit, avec sa raison ; un seuil de retour vide bloque la sonde du bridage comme un seuil invalide (le manuel le dit) ; l'essai à blanc et la vraie relecture de la topologie partagent une seule comparaison | §9 |
| 16 | ce que la sixième relecture de L5 a tranché (§3.6, DEC-080) : **une tâche de bande de frame (`Urgent`, `Frame`) postée par un fil attaché hors d'une tâche** (le départ d'une exécution, ou un fil qui lance chaque image puis lit `is_done` sans pomper ni attendre, amendement 14) va sur la file globale de sa bande, comptée exactement, jamais dans la file propre du fil : aucun bit de masque ne peut rester périmé sur une file que personne ne vide ; une tâche postée depuis une tâche garde sa file propre (localité). `frame_queued` lit d'abord les files globales et rend vrai dès que l'une a du travail, puis seulement les masques | §3.6 |
| 17 | exceptions de fichiers à L5 pour le point 16 : les tests de L2 et L3 qui remplissaient la file propre du fil attaché par `spawn_fixed` (`src/participant/context.rs` test `a_task_run_on_the_spot_is_in_flight`, `tests/l2_core.rs`, `tests/l3_common`) la remplissent depuis une tâche ; dans `t3dd_frame`, `tests/l2_common/mod.rs` et `tests/l2_cases/hooks.rs` passent à `GraphSpec::new(nom, nœuds)` (le nom du point 6), et de même `crates/t3dd_ecs/tests/l5_world/graph.rs` (tests d'ecs-L5 arrivés par develop) | §14 |
| 18 | ce que la septième relecture de L5 a tranché (DEC-080) : **l'ordre de lecture de `frame_queued` du point 16 est remplacé** : d'abord les masques (vrai tout de suite pendant une exécution ouverte), puis seulement si les files globales sont vides, par un `GlobalQueues::is_empty` (exception à L5 dans `src/queue/global.rs`, fichier de L2) : deux ou trois lectures pendant l'image au lieu de neuf ; quand la file globale est pleine et que le lanceur joue la tâche sur place (`run_here`), le fil retire ses bits vides à la fin de `run_here` et à chaque lancement : un bit périmé dure au plus jusqu'au lancement suivant du fil | §3.6 |
| 19 | ce que la huitième relecture de L5 a tranché (DEC-080) : le retrait des bits vides du fil attaché ne se fait que si un drapeau propre au fil (`bits_left`, posé quand un bit reste après `run_here`, `wait_for` ou `pump`) le demande, en un seul endroit : dans le cas courant, ni `spawn_fixed` ni un lancement ne lisent les masques ; partout où l'on demande seulement si une file globale a du travail, `is_empty` remplace `len() > 0` ou `len() == 0` (exceptions à L5 : `src/graph/run.rs`, `src/participant/take.rs`, `src/participant/scheduler.rs`) ; entre deux exécutions, `frame_queued` ne relit pas les masques qu'il vient de lire | §3.6 |
| 20 | ce que la neuvième relecture de L5 a tranché (DEC-080) : `pump` qui s'arrête faute de travail, et `wait_for` qui sort après une recherche vide sans avoir joué de tâche depuis (quelle que soit la sortie : « pas encore », `Finished`, `Taken`, ou la tâche attendue vue finie en haut de boucle ; un drapeau vrai après chaque recherche vide, remis à faux dès qu'une tâche est jouée), baissent `bits_left` sans relire les files (la recherche de travail vient de retirer les bits) ; `each_from` (`src/queue/mask.rs`, fichier de L2, exception à L5) teste la sortie avant de relire le mot du masque | §3.6 |
| 21 | ce que les relectures 15 et 16 de L5 ont tranché : le plan d'un nœud (blocs, lot, lignes) tient dans **un seul mot de 64 bits** (blocs 16 bits, lot 16 bits, lignes 32 bits), écrit une fois par planification et lu d'une seule lecture ; un plan de plus de `MOST_BLOCKS` blocs ou de plus de `MOST_ROWS` lignes (`u32::MAX − 1`, constante publique) est refusé à la planification par `task.graph_too_large` ; « dernière exécution mesurée » (`last_run_timed` de `task.graph.get`) se tire des temps des nœuds lus au même moment, jamais d'un drapeau gardé par l'emplacement ; un graphe sans nœud n'est jamais dit mesuré ; une lecture faite pendant une exécution peut mêler des nœuds de deux exécutions, et la doc le dit | §4, §9 |
| 22 | ce que la conformité finale de L5 a réglé : exception de fichier à L5 dans `src/job.rs` pour la lecture de l'état d'énergie (`energy_reading`) et son test, en plus des deux lecteurs de compteurs du point 14 ; les fonctions qui portent les commandes `task.graph.list` et `task.graph.get` ont des noms à nous (le nom de la commande ne change pas) ; le message de `task.graph_too_large` lit `MOST_NODES` ; dans la réponse de `task.topology.get`, deux champs qui ne disent pas la même chose (liste des unités permises, nombre par niveau) ne portent pas le même nom | §4, §9 |
| 23 | une exécution en échec n'alloue que la première fois qu'un code de faute hors des listes fermées est nommé (amendement 18 point 8 : une fois par code neuf pour la vie du processus, borné) ; les fautes suivantes, du même code ou d'un code des listes, n'allouent rien, et un test le garde sur plusieurs fautes de suite, nœuds exclusifs et parallèles. Déclarer les codes de faute de chaque nœud à la compilation du graphe est écarté : un gain d'une allocation par code et par processus, sous le bruit, pour une API de plus (DEC-233) | §3, §4 |

**Amendement 26 (2026-11-26, validé par DEC-233 et DEC-236)** : ce que l'audit « tout est réglable » du code fusionné (`t3dd_tasks`, `t3dd_topology`, 2026-11-26) et `reglages.md` amendement 19 demandent à ce design. Le mainteneur : « je veux pas de valeurs en dur » ; tout est levé avant la fusion de `core-LT5` (DEC-236). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **un défaut une fois** (`reglages.md` amendement 19 point 2) : `SchedulerConfig::default()` se construit depuis `TaskSettingSets::default()` (les attributs de L5, par `apply_to` sur « rien d'écrit par l'auteur ») ; les `Default` écrits à la main de `participant/config.rs`, `graph/config.rs`, `timer.rs`, `lane.rs` et `job.rs` disparaissent, et le test `defaults_are_those_the_scheduler_runs_with` devient sans objet (retiré). `node_timing` suit `by_host` par la déclaration, sans troisième valeur. Raison : REG-2 ; la double écriture que L5 gardait égale par un test. Lot : `levee-tasks` | §9 |
| 2 | **les bornes vivent dans la déclaration** : les quinze bornes écrites en constantes par L4 et relues par L5 (amendement 24 point 14 : `job.rs`, `lane.rs`, `timer.rs`, `participant/config.rs`, `threads.rs`, `graph/config.rs`, `graph/table.rs`) passent dans les attributs de L5 ; seule une borne qui est exactement une limite de structure lit sa constante `Fixed (structure)` (`MOST_GRAPHS` pour `task.graphs.limit`, borne haute et défaut ; `reglages.md` amendement 19 point 9). Le code qui en a besoin hors du registre lit les constantes associées de l'ensemble (amendement 19 point 15). Lot : `levee-tasks` | §9 |
| 3 | (audit §3) **plus de valeur ramenée en silence** (amendement 24 point 10, `reglages.md` amendement 19 point 14) : `graph/config.rs`, `graph/table.rs` et `participant/scheduler.rs` cessent de ramener ; une valeur passe par le contrôle de la déclaration ; `Scheduler::start_with` (par où passe aussi `Scheduler::start` ; `Scheduler::new` n'existe pas, amendement 34 point 21 (a), m-l de sa quatrième lecture) et `Scheduler::apply` sur une configuration écrite à la main la contrôlent par la déclaration et refusent avec la plage. Les bornes appliquées sont celles du §9 (`cost_learning_weight` de 1/256 à 1, `wake_worth_ratio` de 0 à 64, `inline_plans_max` jusqu'à 65 535). Lot : `levee-tasks` | §9 |
| 4 | (écart 1) **les constantes des règles deviennent des réglages** (`reglages.md` amendement 19 point 3 : une règle dérivée lit des faits et d'autres réglages, §3.3) : `FRAME_MIN_SHARE`, `SERVICE_MIN_SHARE`, `FAST_LEVEL_MIN_CAPACITY`, `BLOCKING_SHARE`, `COUNT_HARDWARE_THREADS`, les parts et planchers des réserves (`job.rs`, `GLOBAL_SLOTS_*`, `FIXED_TASKS_*`) et l'âge maximal d'une sonde (table ci-dessous) ; `WorkerRules` et les règles de réserve se remplissent des valeurs résolues, passées par `t3dd_tasks` à `t3dd_topology` en paramètres (la topologie ne garde aucun défaut) ; les lignes correspondantes sortent du tableau « Constantes gardées en dur ». Lot : `levee-tasks` | §3.3, §9 |
| 5 | (écart 2) cinq valeurs que des amendements gardaient en constantes deviennent des réglages (table ci-dessous) : tours avant de rendre la main (amendement 24 point 11), durée maximale de l'étalonnage de l'attente (§3.25 point 5), remplissage qui réveille le conseil de performance (amendement 7 point 1), nombre de mesures de la sonde et seuil « même niveau » (amendement 3 point 10). Les deux derniers se lisent **avant** le gel des réglages (la topologie donne les faits) : la première lecture prend le défaut déclaré, et la façade relit la topologie juste après le gel si la valeur résolue en diffère (`task.topology.reread`, une relecture de plus, seulement quand l'auteur les a changés). Lot : `levee-tasks` ; `core-L7` (la relecture après le gel) | §3.1, §3.25, §9 |
| 6 | (`reglages.md` amendement 19 point 11) la période de lecture de l'horloge pendant la rotation (64 itérations, `SPINS_PER_CLOCK_READ`) ne change que le coût : réglage de build `task.spin.clock_read_every` (table ci-dessous), sa ligne sort du tableau des constantes. Lot : `levee-tasks` | §9 |
| 7 | (`core.md` amendement 24 point 8) les facteurs de la règle du bruit, lus en marche par la sonde et le rapport entre niveaux, sont les réglages `task.noise.iqrs` et `task.noise.clock_steps`, déclarés par `t3dd_tasks` et passés à `t3dd_base::noise` (`NoiseRule`) et à `t3dd_topology`. Lot : `levee-tasks` (exception : `crates/t3dd_base/src/noise.rs`) | §3.25, §9 |
| 8 | (écart 3) `refresh_factor` ramène le facteur dérivé de `task.throttle.slowdown_factor` à 100 et le rapport de `task.throttle.level_ratio` à 50, par les bornes lues de la déclaration (constantes associées), et `ThrottleReading` le dit (REG-6). Lot : `levee-tasks` | §3.25, §9 |
| 9 | (écart 4) `DEFAULT_FRAME_PERIOD` disparaît : `initial_frame_period` devient facultatif ; la façade le remplit de la cadence résolue de la piste principale (`frame.sim.rate_hz`) ; sans valeur, la période vaut « inconnue » (zéro dans `frame_period_ns`) et les budgets proportionnels à la période ne s'appliquent pas (aucune attente active, aucun lot de fond coupé) jusqu'au premier `set_target_frame_period`, que le conducteur donne avant sa première image ; un test sans période vérifie que rien n'attend. Raison : une copie du défaut d'une autre crate. Lots : `levee-tasks` ; `core-L7` | §3.6, §9 |
| 10 | (écart 6) `task.dedicated_class.<rôle>` et `task.stack_bytes.dedicated.<rôle>` sont des tables par rôle dans `CreationRules`, remplies rôle par rôle ; un rôle sans valeur prend le défaut déclaré de son rôle, jamais celui de `link`. Lot : `levee-tasks` | §9 |
| 11 | (`core.md` amendement 24 point 11) `Scheduler::apply` transmet `memory.arena.retention` et `memory.arena.high_water_window_s` à chaque arène de worker (`WorkerArena::set_policy`), au repos du worker. Raison : un réglage « immédiat » qui ne touchait que les arènes créées ensuite. Lot : `levee-tasks` | §3.6 |
| 12 | (écarts 7 et 8) une constante une fois : le demi-mot par `HALF_WORD`, `u64::BITS` au lieu de 64, `char::MAX_LEN_UTF8` au lieu de 4, la règle « jamais la dernière tâche » d'une file par une seule constante nommée (`take.rs`, trois endroits), les constantes de SplitMix64 et de xorshift nommées (`Fixed (math)`) ; la table de gentillesse de `system/niceness.rs` porte `Fixed (standard):` avec sa source (la correspondance de `gdt-cpus` 0.2606.1, bornes de `setpriority`) ; les autres constantes reçoivent leur phrase avec la sorte de l'audit. Lot : `levee-tasks` | §3.4, §9 |
| 13 | les constantes nouvelles de L5 (`DEFAULT_FACTOR_MARGIN`, `PROBE_AGE_LEAST_MS` et les autres) suivent les points 1 et 2 : défaut ou borne d'un réglage → attribut ; reste → phrase `Fixed (<sorte>):` ou réglage. Lot : `levee-tasks` | §9 |
| 14 | exceptions de fichiers : `crates/t3dd_tasks/**`, `crates/t3dd_topology/**` et `crates/t3dd_base/src/noise.rs` à `levee-tasks`, qui part après la fusion de L5 et après `levee-base` et `levee-alloc` (qui change la signature de `arena_initial_rule` et sa ligne d'appel dans `participant/config.rs`) ; il lance `dev.hardcoded.check` sur ses fichiers avant de rendre la main | §14 |
| 15 | (conformité courte de `levee-tasks`, 2026-11-27 : à reprendre sur le point 3 et les piles) **le point 3 se fait dans ce lot, en entier**. (a) `Scheduler::start` et `Scheduler::apply` contrôlent une configuration écrite à la main par les constantes associées des déclarations et la refusent par `task.setting_out_of_range`, qui dit la clé, la valeur et la plage (sur le modèle de `memory.setting_out_of_range`, `core.md` amendement 25 point 13) ; les contrôles d'ensemble (`task_valid`, `throttle_valid`, `perf_hint_valid`, `topology_valid`) valent aussi pour cette configuration, écrits une fois : la même règle sert le registre et le constructeur ; plus aucun `clamp`, `min` ni `max` ne ramène une valeur de réglage, dit ou non au journal (les 22 endroits relevés, dont `task.cost_learning_weight`, ramené à une borne basse fausse) ; les planchers d'une règle (le `max(1)` de la règle des workers et de la sonde) restent : ils sont la règle, pas la copie d'une borne. (b) `job.max_running`, que `t3dd_command` déclare et contrôle, est pris tel quel, jamais ramené par la borne d'un autre réglage. (c) `task.frame_workers` ≤ `task.max_participants` − 1 est une combinaison que `task_valid` refuse (REG-6). (d) **Les tests posent des valeurs admises** : une sonde à sa période la plus courte, lue de la constante, des files à leur plus petite taille admise ; un comportement qu'aucune valeur admise n'atteint (une mesure de durée nulle) se teste sur la fonction interne, pas par l'ordonnanceur ; les tests de « ramenage » deviennent des tests de refus. (e) **Exceptions de fichiers** : `crates/t3dd_frame/tests/l2_cases/lots.rs` (les files de `short_queues`, la sonde de `conductor_never_runs_the_probe`), `crates/t3dd_ecs/tests/l5_world/graph.rs` et le banc d'essai du pas de `t3dd_ecs` (`tests/l6a_world/runner.rs`, qu'`ecs-L6b` déplace dans `tests/common/` : la ligne suit le fichier à la refusion), pour la seule ligne de `max_participants` (`workers + 2`). Lot : `levee-tasks` | §4, §9 |
| 16 | (même conformité) (a) **Les piles des rôles périphériques** : `task.stack_bytes.dedicated.peripheral` et `task.stack_bytes.dedicated.peripheral_clock` se déclarent (table ci-dessous), et chaque rôle de `DedicatedRole` lit la sienne (le §9 ne déclarait une pile que pour `link`, contre le point 10) ; le rôle `DedicatedRole::Service` a pour clé `link`. (b) Les six réglages neufs qui ne déclaraient que la source `platform` (`task.spins_before_yield`, `task.spin_calibration.max_ms`, `task.perf_hint.wake_fill_fraction`, `task.throttle.max_probe_age_intervals`, `task.throttle.calibration_runs`, `task.topology.same_level_ratio`) déclarent `project, platform`, comme la table le dit. (c) `task.throttle.calibration_runs` prend effet au démarrage de l'ordonnanceur et quand la sonde est rallumée : la longueur de la sonde ne se réétalonne pas à une relecture (elle dépend de la résolution de l'horloge, qui ne change pas) ; `core-L7a` ne relit pas la topologie pour lui. (d) `task.spins_before_yield` : un thread attaché le relit comme un worker, quand l'époque des réglages a bougé (une lecture atomique à l'entrée de son attente), pour que la prise d'effet déclarée soit vraie. (e) **Valeurs de comportement encore étiquetées `Fixed`** : `PROBE_PIECES` devient le réglage de build `task.throttle.probe_pieces` (« un nombre de tours entre deux lectures d'horloge », `reglages.md` amendement 19 point 11) ; `THREADS_PER_PLACE`, la capacité de la liste des fils, devient le réglage `task.threads.per_place`, et le refus d'une liste pleine dit le réglage à relever ; `LENGTH_GROWTH` reste `Fixed (structure)` : chercher la longueur en la doublant est l'algorithme, comme une recherche par moitiés. (f) **Une constante une fois** : `whole_of` et la constante des deux moitiés d'une médiane vivent dans `t3dd_base::noise`, lues de là par `t3dd_topology` et `t3dd_tasks` ; `DECIMAL_BASE` vient du socle ; la documentation de `whole_of` dit son arrondi tel qu'il est. (g) **La politique des arènes se lit sans verrou** au repos d'un worker (des atomiques relus quand l'époque a bougé, la lecture validée par l'époque) : ce repos peut tomber pendant une image, et aucun verrou n'est pris sur le chemin d'une frame. (h) Tant que la période d'une image est inconnue (point 9), la session du conseil de performance ne s'ouvre pas ; elle s'ouvre, avec sa cible, au premier `set_target_frame_period`. (i) La règle des nombres de workers rend ses paramètres comme les valeurs des réglages `task.rule.*` (des réels et un booléen), plus des textes « 1/2 » ; exception de fichier : la phrase de `docs/manual/scheduler.md` qui parlait de constantes. (j) **Chaque réglage a un test où une valeur autre que son défaut change ce qu'il règle** (`noise.iqrs`, `task.spin_calibration.max_ms`, les trois parts de `task.rule.*`, `task.step_overruns_before_demotion`) ; `no_frame_period_waits_nothing` pose un coût de réveil et montre l'attente nulle sans période, non nulle avec ; l'unité de `task.wake_worth_ratio` est « réveils ». Lot : `levee-tasks` | §3.3, §9 |
| 17 | (même conformité ; **un défaut du moteur, hors de `levee-tasks`**) **l'arrêt n'attend pas les workers de service endormis** : `Scheduler::stop` attend la fin des pas en cours (aucun `Arc` du registre tenu par un worker, amendement 21 points 2 et 20) et la sortie des workers de frame ; il n'attend pas la sortie des workers de service endormis, qu'une classe basse (`idle`, sur deux niveaux de cœurs) peut laisser longtemps sans cœur sur une machine chargée : quitter le jeu pouvait attendre des dizaines de secondes, la fenêtre fermée (rien ne se perdait : les fichiers du joueur sont écrits avant). Ces workers sortent d'eux-mêmes au premier cœur reçu, et `StopReport::workers_left` les compte. Remonter leur classe depuis un autre fil demanderait une frontière `unsafe` neuve : écarté. Test : `stop_never_waits_for_workers_of_service_kept_off_the_cores` (le fournisseur de fils `KeptOff`), et les tests de la sonde reprennent la classe par défaut du service. **Précisé à l'arrêt de l'auteur (2026-11-27)** : l'arrêt n'attend, chez les workers de service, que ceux qui ont une tâche en cours ; un worker de service **au repos** n'est pas attendu, qu'il soit endormi, pas encore entré dans sa boucle, ou réveillé et pas encore au travail (sur une machine chargée, celle qui motive ce point, un worker réveillé peut rester longtemps sans cœur avant de se rendormir). Une marque « au repos » par place de worker de service, posée à sa naissance et chaque fois qu'il va se reposer, retirée quand il repasse au travail, puis une relecture de l'arrêt : celui qui voit l'arrêt sort sans rien exécuter ; l'arrêt écrit d'abord l'arrêt, puis lit les marques. Coût : une écriture et une lecture par passage du repos au travail, rien par tâche, rien pour un worker de frame. Une seule marque : elle remplace celle de l'entrée dans la boucle et la lecture des dormeurs par l'arrêt si elle les couvre. Test : `stop_never_waits_for_a_worker_of_service_woken_and_kept_off_the_cores`. **Conformité courte (2026-11-27)** : (a) la relecture de l'arrêt au retour du repos est nécessaire à la preuve (le contrôle en tête de boucle ne la remplace pas, et au réveil elle est le seul contrôle avant l'échéance de minuterie gardée) : des deux côtés la même forme, que le modèle sait vérifier : une écriture, une barrière (`fence(SeqCst)`), une lecture (l'arrêt : il écrit l'arrêt, barrière, il lit les marques ; le worker : il retire sa marque, barrière, il relit l'arrêt) ; un modèle `loom` la garde (`a_worker_back_from_rest_never_runs_past_a_stop_that_left_it`), qui échoue quand la barrière ou la relecture du worker est retirée ; le coût par passage du repos au travail ne change pas d'ordre (une barrière à la place d'une écriture ordonnée) ; (b) un worker de service qui travaillait à l'arrêt n'est attendu que jusqu'à la fin de sa tâche : sa tâche finie, il pose sa marque avant toute autre écriture et réveille le fil qui arrête, qui relit les marques à chaque réveil. Lot : `tasks-arret` (`P1-lots.md`), après `levee-tasks` **Après les corrections (2026-11-27)** : (c) le protocole « écriture, barrière, lecture » vit une fois (`participant/rest.rs`) et le modèle `loom` exerce ce code-là ; un worker de service qui se repose ou qui sort pose sa marque puis réveille le fil qui arrête ; test `the_stop_leaves_a_worker_of_service_back_at_rest`. **Limite admise** : un worker privé de cœur dans les quelques instructions entre la fin de sa tâche et la pose de sa marque fait encore attendre l'arrêt ; fermer cet intervalle coûterait une écriture par tâche, sur chaque tâche de service, pour un cas de quelques instructions : écarté (DEC-130). **Premier tour de relecture complète (2026-11-27)** : la preuve est refaite par le relecteur et tient. (d) **servir la sonde de performance ou prendre part à une mesure est un travail** : un worker de service au repos repasse par le retour au travail (la marque retirée, la barrière, l'arrêt relu) avant d'appeler la sonde de l'utilisateur ou d'entrer dans une mesure ; un worker que l'arrêt a laissé n'appelle donc plus rien, sonde comprise (avant, il pouvait l'ouvrir après le retour de `stop`, avec les identifiants de fils déjà partis) ; le coût : un passage par sonde servie ou par mesure, jamais par tâche. (e) le réveil du fil qui arrête ne se paie que quand l'arrêt est écrit (jamais pendant le démarrage) ; un worker de frame n'écrit jamais la marque (l'écriture sans effet est retirée) ; le premier regard de l'arrêt sur les places ne se fait que si le fil appelant peut attendre. (f) le modèle `loom` garde aussi le réveil du fil qui arrête et deux allers-retours du worker. **Écarté** : ne poser la marque qu'au moment où le worker se gare (le passage du repos au travail sans s'être garé ne coûterait plus rien) : un worker privé de cœur pendant son attente active ferait de nouveau attendre l'arrêt, et c'est le cas que ce point ferme ; le coût gardé, deux barrières par passage du repos au travail d'un worker de service, est hors du chemin d'une frame. | §3.24, §4 |
| 18 | (corrections de la conformité courte de `levee-tasks`, 2026-11-27 ; précise les points 15 et 16) (a) L'exception du point 15 (e) couvre le test `conductor_never_runs_the_probe` en entier : avec une sonde à sa période la plus courte admise, l'attente de sa piste suit. (b) **La règle dérivée de `task.max_participants`** rend au moins les fils de l'image plus la place du conducteur sur une machine qui ne dit rien de ses cœurs : elle rendait 0, que la combinaison du point 15 (c) refuse, si bien que la configuration par défaut d'une machine muette ne démarrait plus. (c) Le plafond de la règle de `task.job_slots` reste : il est la règle (ce que le jeton d'un travail sait coder), comme les planchers des autres règles ; la valeur dérivée du registre passe par la même fonction. (d) `task.threads.per_place` vit dans un ensemble à lui, `task.threads` (dix-neuf ensembles `task.*`). (e) `ThrottleConfig::SHORTEST_INTERVAL`, publique, se lit de la borne de la période de la sonde, pour que le code sans registre et les tests posent la sonde la plus courte admise sans recopier le nombre. (f) Une constante `Setting bound` partagée (`reglages.md` amendement 19 point 46) est `pub` dans un module privé, sans être exportée de la crate : le contrôle des valeurs en dur veut une constante publique, et la crate seule la voit | §3.3, §9 |
| 19 | (premier tour de relecture complète de `levee-tasks`, en quatre zones, 2026-11-27) (a) **L'arène d'un fil attaché suit la politique des arènes** : elle est créée avec la politique de l'ordonnanceur, et le fil relit la séquence à l'entrée de `pump` et de `wait_for`, là où il relit déjà ses tours d'attente : une lecture atomique, jamais sur une pose ; seuls les workers suivaient un changement de `memory.arena.retention`. (b) **Le nombre de places des travaux de commande est jugé** : il est refusé hors des bornes de `job.max_running` que `t3dd_command` déclare, et une assertion à la compilation lie la plus grande table possible au format du jeton d'un travail ; sans cela une très grande valeur arrêtait le démarrage, ou un travail ne finissait jamais, sans message. (c) **Une règle dérivée ne sort jamais de la plage de son réglage** : les réserves (file globale, tâches en boîte, tâches fixes, travaux) et les comptes (`task.max_participants`, `task.frame_workers`) s'arrêtent aux bornes de la plage déclarée, des deux côtés, par la même fonction pour le registre et pour le moteur : ce que `setting.get` montre est ce que le moteur réserve ; la plage de `task.global_queue_slots.least` commence au plancher de `task.global_queue_slots` (64, la même constante ; la table du §9 disait 16), comme `task.job_slots.least`. (d) **La règle de `task.max_participants` lit `task.frame_workers`** (`reads` : `cpu.levels`, `task.frame_workers`) et rend le plus grand des participants possibles et du nombre résolu de workers de frame plus un, dans la limite de (c) : un auteur qui écrit plus de workers de frame que la machine n'a d'unités les obtient, comme avant le lot ; le refus ne vient plus que de deux valeurs écrites en désaccord ; sans registre, la même combinaison est jugée une fois les règles résolues, au démarrage et à `apply`, par les mêmes fonctions. (e) **Une part s'arrondit d'une seule façon** : la part d'une durée s'arrondit vers le bas (les budgets d'un lot et d'un pas, le plafond de l'attente active, la coupe de la sonde : au plus 1 ns d'écart aux valeurs par défaut, voulu) ; une part arrondie vers le haut (les workers d'une part, le seuil de réveil du conseil de performance) l'est après la même tolérance, par une fonction écrite une fois dans `t3dd_base::noise` : 50 places à 0,14 donnent 7, pas 8. (f) **Une configuration écrite à la main est jugée comme le registre la juge** : l'intervalle de relecture se compare sans arrondi ; le plancher de `task.background.pause_at_thermal` et son nom se lisent de la déclaration ; les champs de classe et de choix sont jugés contre les choix de leur déclaration ; le contrôle défait la configuration en entier : un champ ajouté et oublié arrête la compilation. (g) **Le code d'une variante est une correspondance exhaustive**, vérifiée par le compilateur (la priorité d'un travail, le niveau thermique, le rôle d'un fil dédié, le rang d'une classe de fil) : plus aucune recherche à chaque pose d'un travail de commande. (h) **Une limite de structure est liée à son format** : les plus grands nombres de graphes et de nœuds sont tirés du format de la référence d'une tâche ; le plus grand nombre de pièces de la sonde est comparé à la compilation à la borne basse de `task.throttle.probe_iterations`. (i) **`task.topology.simulate` sans ordonnanceur publié** lit les valeurs résolues de `task.rule.*` dans le registre du contexte, pas les défauts déclarés. (j) **La table des priorités de fil sous Linux** est une constante de format (celle que la bibliothèque pose, que la relecture doit relire telle quelle), figée par un test. (k) **Un réveil peut-être perdu** : le test `no_wake_is_lost_when_a_task_is_posted_as_the_worker_sleeps` est resté bloqué 60 s, une fois, sous forte charge, sur le code fusionné : l'auteur en cherche la cause par la lecture du protocole de sommeil et de réveil puis par l'essai ; une cause trouvée se corrige à la cause, avec le coût dit d'une pose et d'un endormissement ; sinon le risque reste ouvert, consigné dans `docs/plan/ETAT.md`. Lot : `levee-tasks` | §3.4, §3.8, §3.11, §9 |
| 20 | (corrections du premier tour de `levee-tasks`, 2026-11-27 ; précise les points 18 et 19) (a) **Le réveil peut-être perdu n'en était pas un** (point 19 (k)) : la limite de 60 s du test portait sur la somme de ses cycles, pas sur un cycle ; chaque couple d'écriture et de relecture du protocole a sa barrière complète des deux côtés, et 496 passages sous forte charge, avec une limite par cycle, n'ont rien perdu. Aucun code ne change ; la fin d'une recherche vérifie en construction de mise au point qu'elle ne ramène pas à zéro un compte déjà nul (une `debug_assert!`, rien en construction optimisée). (b) **Les réserves n'ont qu'un compte de participants** : celui du moteur (`task.max_participants` plus `task.attached_participants_max`), que les règles dérivées du registre lisent à leur tour au lieu de la somme des niveaux de la machine ; `setting.get` montre ainsi ce que le moteur réserve, sur une grande machine comme sur une petite. (c) **La classe des workers de frame dans une configuration** reçoit la valeur de `task.frame_class` ou, dans un éditeur, de `task.editor.class_while_playing` : le champ admet l'union de leurs choix, chacun jugé par sa déclaration avant d'y arriver ; la configuration ne porte pas le nom de son hôte. (d) **Le compte des ensembles `task.*` est 25**, pas dix-neuf : les dix-huit d'avant la levée et `task.rule`, `task.job_slots`, `task.global_queue_slots`, `task.fixed_task_slots`, `task.noise`, `task.spin`, `task.threads`. (e) Un test qui dépend d'un coût appris au chronomètre (`light_nodes_stay_on_one_worker`) vérifie une majorité nette de ses tours au lieu d'exiger chacun : aucune aide de test n'entre dans le code livré pour poser ce coût à la main. (f) Le manuel dit en une phrase qu'une valeur qu'une combinaison refuse laisse la règle décider. Lot : `levee-tasks` | §3.3, §9 |
| 21 | (2026-11-27 ; précise le point 20 (a)) **Le test `no_wake_is_lost_when_a_task_is_posted_as_the_worker_sleeps` borne chaque cycle, dès maintenant** : sa limite de 60 s sur la somme de ses cycles fait échouer le contrôle complet de `develop` et de chaque lot dès que la machine est chargée (huit agents), alors que rien n'est perdu. La correction que `levee-tasks` a écrite pour ce test (une limite par cycle ; la durée du test entier n'est plus bornée par la même limite) entre dans `develop` par un lot à elle, `tasks-test-reveil`, sans attendre la fin de `levee-tasks`, qui la retrouvera à l'identique à sa refusion. Aucun code livré ne change. Lot : `tasks-test-reveil` | §12 |
| 22 | (conformité finale de `levee-tasks`, 2026-11-27 ; précise les points 15, 16, 18 et 19, le §3.6 et le §9) (a) **Les valeurs dérivées de `task.service_workers` et de `task.service.max_blocking` restent dans leur plage** : une fonction par compte, lue par le registre et par le moteur, comme pour les workers de frame ; ce que montre `setting.get` est ce que fait le moteur, sur toute machine. (b) **Le refus d'un intervalle de relecture dit la plage admise** (REG-6), le nombre écrit une seule fois. (c) Une borne commune à deux réglages est une constante `Setting bound` nommée dans les deux (`task.fixed_task_slots` et son plancher ; `task.boxed_task_slots` lit les bornes de `task.global_queue_slots`, dont il suit la règle). (d) Les valeurs de règle que les tests de la crate de la topologie emploient vivent dans une seule table, qu'un test de l'ordonnanceur tient égale aux défauts déclarés ; à défaut d'un accès sans surface publique neuve, elles se disent valeurs de test. (e) **Un réglage de build** a son test d'effet par une fonction interne qui reçoit sa valeur, quand son chemin n'est pas chaud (`task.throttle.probe_pieces`) ; sur un chemin chaud (`task.spin.clock_read_every`, la boucle d'attente), rien ne s'ajoute : sa lecture à la compilation et son plafond sont son test. (f) **Le plafond des chercheurs d'une famille est un compte de workers** : la part `task.max_searching_ratio` du nombre de workers, **arrondie vers le haut**, au moins 1 (le §3.6 se lit ainsi : la moitié, arrondie vers le haut pour une famille impaire) ; c'est le compte que les bancs ont mesuré (5 workers : 3 chercheurs ; 13 : 7 ; les familles de la machine de mesure, 8 et 4, sont paires et ne changent pas) ; **corrigé le 2026-11-27 (cinquième tour de relecture)** : ce n'est pas partout « le compte d'avant le lot » : l'ancien calcul passait par l'arrondi des durées, qui descendait pour une partie des tailles impaires (3 workers : 1 chercheur, 7 : 3, 9 : 4), sans règle ; l'arrondi vers le haut est la règle, et il change donc le plafond par défaut d'une famille de 3 workers (2) ou de 7 (4), voulu ; il ne passe plus par l'arrondi des durées (point 19 (e), qui ne vaut que pour les durées) ; `task.wake_burst_ratio` suit la même règle. (g) **Un `task.max_participants` écrit n'est plus relevé en silence** : `task.frame_workers` + `task.service_workers` ≤ `task.max_participants` est une combinaison jugée, par une seule fonction, dans le registre et pour une configuration écrite à la main, les trois clés nommées (corrigé le 2026-11-27 sur l'arrêt de l'auteur : sans « − 1 », car le conducteur ne prend aucune place de participant, et les fils attachés ont leurs places à part, `task.attached_participants_max` ; la combinaison du point 15 (c) sur les seuls workers de frame reste telle qu'elle est ; **la place de plus qu'elle demande, comme la plage « 0 à `task.max_participants` − 1 » du §9, n'est prêtée à personne** : le point 18 (b) se lit « un de plus que les workers de frame », et aucun texte du code ne la dit due au conducteur) ; la règle de `task.max_participants` compte aussi les workers de service résolus (le plus grand des unités, de ce que le point 15 (c) demande et de `frame + service`), de sorte qu'une valeur dérivée n'est jamais refusée et qu'aucun défaut ne change ; le moteur prend les participants jugés. **Au-delà de la borne haute de `task.max_participants`** (conformité des retouches, 2026-11-27 : une machine de plus d'unités que cette borne, que rien n'interdit, DEC-148) : la somme des deux comptes dérivés dépasserait la borne et la configuration par défaut serait refusée au démarrage ; **la règle des workers de frame s'arrête à cette borne moins les workers de service retenus**, écrits par l'auteur ou donnés par leur règle (corrigé le 2026-11-27, cinquième tour de relecture : c'étaient ceux de la règle seule, et un `task.service_workers` écrit plus grand faisait refuser le démarrage pour une seule valeur écrite, contre le point 19 (d)) ; la règle de `task.frame_workers` lit donc `task.service_workers` (aucun cycle : la règle du service ne lit que la machine) ; le service garde son compte, la famille de frame cède ; **l'inverse ne tient pas** (sixième tour de relecture, 2026-11-27) : la règle du service ne cède pas à un `task.frame_workers` écrit (chaque règle lirait l'autre, un cycle que le registre refuse) ; sur une telle machine, un `task.frame_workers` écrit au-delà de la borne moins les workers de service retenus est donc refusé, les trois clés nommées, et l'auteur écrit aussi `task.service_workers` ; un test tient ce refus ; aucun texte du code ne dit qu'une seule valeur écrite n'est jamais refusée : les comptes dérivés tiennent toujours dans les places, sur toute machine, et rien ne change jusqu'à cette borne. Test : une machine de fait de 8 192 unités démarre aux défauts, `frame + service` = la borne. (b, suite) La description du réglage de l'intervalle de relecture ne porte pas le nombre (les descriptions ne lisent que des littéraux) : le refus le dit, c'est lui que REG-6 demande. (h) Plus aucun `max` ne recopie une borne basse sur un chemin répété (`task.cost_sample_period` à chaque lot de blocs, le compte des réveils d'une pose) ni en garde morte (`task.graphs.initial`). (i) **Les tours d'attente d'un fil attaché** : le fil retrouve au détachement la valeur qu'il avait à l'attache ; une attache refusée ne change rien ; deux attaches sur un même fil ne se défont pas l'une l'autre. (j) Deux tests ne dépendent plus de la charge de la machine (la durée de l'étalonnage : la plus courte de plusieurs mesures ; la lecture des mots d'une arène : le fait attendu est qu'une lecture tombe entre deux écritures). (k) `least_iterations` au-dessus de `most_iterations` est refusé par une combinaison écrite une fois, si les plages le permettent. Laissé : les réglages `memory.arena.*` d'une configuration écrite à la main sont d'un autre domaine. Lot : `levee-tasks` | §3.3, §3.6, §9 |

Réglages ajoutés au §9 (tous `machine = none`, déclarés par `t3dd_tasks`, portée moteur, projet, plateforme sauf mention) :

| Réglage | Type | Défaut et origine | Bornes | Unité | Prise d'effet |
|---------|------|-------------------|--------|-------|---------------|
| `task.rule.frame_min_share` | réel | 1/2 (`FRAME_MIN_SHARE`, §3.3) | 0 à 1 | part des cœurs | au démarrage (`reload(host)`) |
| `task.rule.service_min_share` | réel | 1/16 (`SERVICE_MIN_SHARE`) | 0 à 1/2 | part des cœurs | au démarrage |
| `task.rule.fast_level_min_capacity` | réel | 0,6 (`FAST_LEVEL_MIN_CAPACITY`) | 0 à 1 | part de la capacité du niveau le plus rapide | au démarrage |
| `task.rule.blocking_share` | réel | 1/2 (`BLOCKING_SHARE`) | 0 à 1 | part des cœurs | au démarrage |
| `task.rule.count_hardware_threads` | booléen | faux (`COUNT_HARDWARE_THREADS`) | — | — | au démarrage |
| `task.job_slots.per_participant` | entier | 16 | 1 à 4 096 | places | au démarrage |
| `task.job_slots.least` | entier | 256 | les bornes de `task.job_slots` (16 à 65 536) | places | au démarrage |
| `task.global_queue_slots.per_participant` | entier | 16 (`GLOBAL_SLOTS_PER_PARTICIPANT`) | 1 à 4 096 | places | au démarrage |
| `task.global_queue_slots.least` | entier | 1 024 (`GLOBAL_SLOTS_MIN`) | 16 à 1 048 576 | places | au démarrage |
| `task.fixed_task_slots.per_participant` | entier | 64 (`FIXED_TASKS_PER_PARTICIPANT`) | 1 à 65 536 | places | au démarrage |
| `task.fixed_task_slots.least` | entier | 4 096 (`FIXED_TASKS_MIN`) | 64 à 1 048 576 | places | au démarrage |
| `task.throttle.max_probe_age_intervals` | entier | 10 | 1 à 1 000 | intervalles de relecture | immédiat |
| `task.spins_before_yield` | entier | 64 (amendement 24 point 11) | 1 à 65 536 | tours | immédiat (au repos de chaque worker) |
| `task.spin_calibration.max_ms` | entier | 20 (§3.25 point 5) | 1 à 1 000 | ms | au démarrage |
| `task.perf_hint.wake_fill_fraction` | réel | 1/2 (amendement 7 point 1) | 1/`task.perf_hint.queue_slots` à 1 (REG-6) | part de la file | au démarrage |
| `task.throttle.calibration_runs` | entier | 5 (amendement 3 point 10) | 1 à 63, impair (REG-6 : la médiane) | mesures | au démarrage de l'ordonnanceur, et quand la sonde est rallumée (`reload(host)`, point 16 (c)) |
| `task.topology.same_level_ratio` | réel | 0,9 (amendement 3 point 10) | 0,5 à 0,99 | rapport de capacités | au démarrage (point 5), puis à chaque relecture |
| `task.noise.iqrs` | réel | 2 (DEC-103) | 0,5 à 10 | écarts interquartiles | immédiat |
| `task.noise.clock_steps` | réel | 1,5 (DEC-103) | 0 à 16 | pas d'horloge | immédiat |
| `task.spin.clock_read_every` | entier, build | 64 (`SPINS_PER_CLOCK_READ`, constante `Setting default`) | 1 à 65 536 | tours | build (`T3DD_TASK_SPIN_CLOCK_READ_EVERY`) |
| `task.stack_bytes.dedicated.peripheral` (point 16 (a)) | entier | 256 Kio ; `reasoning:` un fil de périphérique attend un appareil et ne fait ni systèmes ni récursion de scène, comme `link` | 64 Kio à 64 Mio | octets | création du thread |
| `task.stack_bytes.dedicated.peripheral_clock` (point 16 (a)) | entier | 256 Kio ; même raison | 64 Kio à 64 Mio | octets | création du thread |
| `task.throttle.probe_pieces` (point 16 (e)) | entier, build | 16 (`PROBE_PIECES`, constante `Setting default` : la valeur du banc, pour que les durées du moteur et du banc se comparent) | 1 à 256 | morceaux | build (`T3DD_TASK_THROTTLE_PROBE_PIECES`) |
| `task.threads.per_place` (point 16 (e)) | entier | 2 ; `reasoning:` le fil qui tient la place et un fil attaché qui n'en tient pas (un conducteur) | 1 à 16 | fils par place | création de l'ordonnanceur (`reload(host)`) |

**Amendement 27 (2026-11-27, validé par DEC-233)** : ce que l'écriture de la façade (`core-L7a`, premier temps de sa conformité courte) a montré à ce design. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (retour de l'auteur de `core-L7a`, 2026-11-27 ; **précise** §3.4, §3.13, §9 et TM-1) **un hôte qui ne joue aucune image ne met pas ses workers de service à la classe `idle`.** Observé sur la machine de mesure, sous la charge des autres compilations (un constat, pas une mesure publiée) : avec deux niveaux de cœurs sous macOS, une tâche de service a attendu de 4 à 9 s avant de tourner ; le vidage du journal, la relecture de la topologie et l'arrêt de l'hôte sans fenêtre en dépendent (un arrêt de 6 s). La règle A du §12 ne donne l'arrière-plan qu'« à condition que ses threads avancent », et le §3.13 borne ce risque par les workers de frame, qui prennent les pas de fond entre deux étapes : dans un hôte sans image (`host.kind` = `tool` ou `server`), rien ne joue d'étape, donc rien ne borne l'attente, et il n'y a aucune vitesse d'image à protéger, qui est la seule raison d'`idle`. **La règle** `service_class_rule` lit donc aussi le fait `host.kind` (`reads = [os, cpu.levels, host.kind]`) : sur un seul niveau, `standard` ; avec des niveaux plus lents, `economy` pour un hôte sans image, sur tout système ; pour un hôte qui joue des images (`game`, `editor`), inchangé (`idle` sous macOS en attendant TM-1, `economy` ailleurs). Un fait `host.kind` absent se lit comme un hôte qui joue des images (la règle d'avant). `setting.describe` montre la règle et ses trois lectures. **TM-1** : la remesure au calme lit aussi **l'attente d'une tâche de service avant de tourner** (médiane, p99, pire) dans le mélange « moteur », image chargée ; « ses threads avancent » se juge sur ce chiffre, écrit au rapport ; tant qu'il manque, la valeur d'`idle` reste ouverte. Tests : `service_class_follows_system_and_levels` gagne l'hôte (les quatre sortes, un et deux niveaux, chaque système) ; `a_host_without_frames_never_takes_idle`. Lot : `core-L7a`, exception `crates/t3dd_tasks/src/commands/settings.rs` | §3.4, §3.13, §9, §12 |
| 2 | (`core.md` amendement 25 points 12 et 16 (g) ; retour de l'auteur de `core-L7a`) **chaque ensemble de piles refuse à l'écriture une pile trop petite pour la place d'un motif.** Le registre de réglages ne contrôle une combinaison qu'à l'intérieur d'un ensemble ; or la place d'un motif (`reflect.pattern.stack_room_bytes`) est un réglage de build : sa valeur est une constante du programme (`t3dd_reflect::PATTERN_STACK_ROOM_BYTES`), la même pour tout le processus. Les ensembles `task.stack_bytes` et `task.stack_bytes.dedicated` portent donc chacun un contrôle d'ensemble (`SetCheck`) : chaque pile vaut au moins la borne basse de son propre réglage plus cette place ; le refus nomme les deux réglages. Le contrôle passe au gel comme à chaque écriture (une écriture en marche, un fichier relu, une commande) : une seule fonction, dans `t3dd_tasks`, que les deux ensembles appellent ; le contrôle que la façade faisait au démarrage disparaît s'il fait double emploi (sinon il appelle cette fonction). La borne basse se lit de la plage déclarée, jamais d'un nombre récrit. Coût : une comparaison par pile à l'écriture de l'ensemble, rien ailleurs. `link.thread_stack_bytes` suivra la même règle au lot qui le déclare. Tests : `a_stack_under_its_bound_plus_the_pattern_room_is_refused_at_the_write` (par `setting.set`, les deux réglages nommés), `the_default_stacks_hold_the_pattern_room`. Lot : `core-L7a`, même exception | §9 |
| 3 | (retour de l'auteur de `core-L7a`, entre ses deux temps, 2026-11-27 ; **précise** les points 1 et 2) **(a) La classe résolue arrive toujours à l'ordonnanceur** : sans valeur écrite par un auteur, la configuration reprenait la règle propre de l'ordonnanceur, qui ne connaît pas la sorte d'hôte (quatre workers restaient `idle` alors que le réglage disait `economy`) ; la configuration reçoit la valeur résolue du réglage, écrite ou non. (b) La règle qui lit l'hôte s'appelle `service_class_of_host` ; `service_class_rule(system, levels)` garde sa signature et l'appelle pour un hôte qui joue des images. (c) Le contrôle des piles passe au gel et à chaque écriture par le registre : la façade n'en garde aucun. (d) **Constaté après le changement, pas mesuré** (machine de mesure, charge moyenne d'environ 11) : vidage du journal en 20 ms environ, arrêt quasi immédiat, et **le même résultat avec la classe forcée à `idle`** ; les attentes de 4 à 9 s du point 1 avaient été vues sous une charge d'environ 40, non recréée. À cette charge la classe ne fait pas de différence visible : le choix du point 1 tient par sa raison (aucune vitesse d'image à protéger dans un hôte sans image), et la remesure TM-1 dira ce que vaut `idle` pour un jeu, attente d'une tâche de service comprise | §3.4, §9 |
| 4 | (contrôle complet de `tasks-arret`, 2026-11-28) **Les réveils envoyés se comptent là où ils sont envoyés.** Le compteur `wakes_received` n'est monté que par un worker qui s'était garé et trouve au retour son bit de dormeur déjà retiré ; un worker réveillé après avoir posé son bit mais avant de se garer refuse de dormir et ne compte rien, et l'état `asleep` compte les bits posés, pas les workers garés. Un test qui compare des réveils reçus dépend donc de l'instant où le worker réveillé était garé : `a_keeper_costs_no_wake_for_a_task` est tombé une fois (2 contre 1) sous une charge d'environ 40, sans que l'ordonnanceur ait rien fait de plus (lecture de l'auteur de `tasks-arret` : avec une échéance posée, une tâche de service coûte les mêmes réveils que sans). Un compteur `wakes_sent`, monté par celui qui réveille (une addition, seulement quand les compteurs sont en marche, comme les autres), dit ce que ce test veut comparer ; il paraît dans `task.status` avec les autres compteurs. Rien ne change au choix du worker réveillé ni à la chaîne des réveils. Lot : `essais-communs` (exception : `crates/t3dd_tasks/src/sleep.rs` et `src/counters.rs`, ce compteur seul) | §3 (le sommeil), §9 (`task.status`) |
| 5 | (arrêt de l'auteur de `frame-L3b`, 2026-11-28 ; ce que `frame.md` amendement 12 point 71 prévoyait) **Le coût d'un réveil étalonné se lit du dehors** : `Scheduler::wake_cost(&self) -> Option<NanoDuration>`, une lecture atomique, `None` tant que l'étalonnage du démarrage n'a pas rendu sa valeur ; c'est la valeur que l'attente avant sommeil emploie déjà (§3.9), rien n'est mesuré de plus. La boucle la remet à chaque monde avec les coûts mesurés de la propagation (`ecs.md` amendement 27 point 4 : sans elle, la propagation reste en série). Elle paraît aussi dans `task.status`. Test : `the_wake_cost_is_read_once_calibrated`. Lot : `frame-L3b` (exception : dans `crates/t3dd_tasks/src/`, cette seule méthode, sa ligne de `task.status` et son test) | §3.9, §4, §9 |
| 6 | (conformité finale de `commandes-reveil`, 2026-11-28 ; **corrige** l'amendement 24 point 10) `Scheduler::command_job_cancelled`, que l'amendement 24 point 10 nomme, n'existe plus : l'annulation d'un travail de fond passe par `BackgroundRunner::cancelled` (`commandes.md` amendement 37 point 7), que l'ordonnanceur réalise dans `crates/t3dd_tasks/src/job.rs` ; une seule voie. Lot : `commandes-reveil` | §3.8 |
| 7 | (conformité courte de `frame-L3b`, 2026-11-28 ; `frame.md` amendement 13 point 98 (a)) **un emplacement de graphe se vide sans se rendre** : `Scheduler::clear_graph(&self, slot: GraphSlot) -> Result<Option<BoundGraph>, TaskError>` vide l'emplacement, qui garde sa réservation et sa génération, et rend le graphe qu'il tenait (`None` s'il était vide) ; refusé si une exécution de ce graphe est en vol ; un `run_graph` sur un emplacement vide est refusé comme sur un emplacement sans graphe ; hors de la frame, sans allocation, un échange de pointeur comme `install_graph`. La boucle s'en sert pour changer le graphe d'une piste sans lui faire perdre sa place : un emplacement rendu peut être repris par une autre piste avant le retour, et la piste ne jouerait plus jamais. Test `a_cleared_slot_keeps_its_place`. Lot : `frame-L3b`, par exception sur cette méthode, sa ligne de statut et son test, dans `crates/t3dd_tasks/src/participant/scheduler.rs` | §4 |
| 8 | (arrêt du troisième auteur de `frame-L3b`, 2026-11-28 ; **précise** le point 7) **`Scheduler::clear_graph` ne s'écrit pas dans `src/participant/scheduler.rs`** : vider un emplacement demande de rendre les places de boîtes d'arrivée du corps retiré et de garder ses piles de panique, par des fonctions privées à la table des graphes. Le lot écrit donc une méthode `clear` de la table (`src/graph/table.rs`), sœur d'`install` et de `release` (aucune exécution en vol, la cellule prise sans signal, le corps sorti, la version avancée, les places rendues, les piles gardées), et `Scheduler::clear_graph` à côté d'`install_graph` (`src/graph/api.rs`) ; la signature du point 7 ne change pas. Rien de plus pour un emplacement qui n'est jamais vidé ; aucune allocation. L'exception du point 7 sur `src/participant/scheduler.rs` tombe ; celle-ci la remplace : ces deux fichiers, ces seules lignes, et le test `a_cleared_slot_keeps_its_place`. Lot : `frame-L3b` | §3.4, §4 |
| 9 | (premier tour de la relecture complète de `core-L7a`, zone de la boucle, 2026-11-28 ; **précise** les points 2 et 3 (a)) **(a) Le défaut d'une pile suit la place d'un motif.** La place d'un motif est un réglage de build admis de `PATTERN_STACK_ROOM_BYTES_MIN` à `PATTERN_STACK_ROOM_BYTES_MAX` ; au-delà d'un seuil, la règle du point 2 refusait les défauts des piles dédiées, et le programme ne démarrait plus sur des réglages que personne n'avait écrits. Le défaut de chaque pile (`task.stack_bytes.*`, `task.stack_bytes.dedicated.*`) vaut donc le plus grand de son défaut déclaré et de « borne basse de son réglage + place d'un motif », calculé à la compilation par une seule fonction constante, qui reçoit la place : **aucune valeur permise du build ne fait refuser un défaut**. Une valeur écrite en dessous reste refusée (point 2). La description de chaque réglage de pile dit que la place d'un motif s'ajoute à sa borne basse (la plage publiée seule ne le dit pas). Rien de plus à l'exécution. Test : `the_default_stacks_hold_the_pattern_room_at_every_build_value` (la fonction des défauts éprouvée à la borne basse, au défaut et à la borne haute de la place, pour chaque pile). **(b) La sorte d'hôte entre dans la configuration de l'ordonnanceur.** Depuis le point 3 (a), `SchedulerConfig::default()` portait toujours la classe `standard`, et la règle propre de l'ordonnanceur n'était plus atteinte : un test ou un banc parti de cette valeur ne prenait plus la règle mesurée (TM-1). La configuration porte la sorte d'hôte ; `service_class` vaut `None` par défaut ; sans valeur résolue (aucun registre : un test, un banc), l'ordonnanceur applique `service_class_of_host` avec la sorte d'hôte de sa configuration : **une règle, écrite une fois**, la même que celle du réglage. La façade passe toujours la valeur résolue (point 3 (a), inchangé). Le repli devenu mort part ; les textes de `defaults_config` et d'`apply_to` disent vrai. Test : `the_default_config_takes_the_rule_of_its_host`. Lot : `core-L7a`, même exception | §3.4, §9 |
| 10 | (écriture de `Scheduler::clear_graph` par `frame-L3b`, 2026-11-28 ; **précise** les points 7 et 8) **(a) Le refus est un `GraphError`**, comme ceux d'`install_graph` et de `release_graph_slot` : `Scheduler::clear_graph(&self, slot: GraphSlot) -> Result<Option<BoundGraph>, GraphError>` ; refus `task.graph_busy` (une exécution en vol), `task.unknown_graph`, `task.graph_retired_full` ; `TaskError` ne sait dire ni « occupé » ni « emplacement inconnu ». **(b) Le corps sorti est aussi rangé parmi les corps retirés** : les caches des participants gardent une référence du corps installé, et la dernière référence ne doit jamais être lâchée par un participant ; `clear` réserve donc une place parmi les corps retirés puis y range le corps, comme `install` et `release` : les caches s'en nettoient, et la tâche de service le libère. Sans place, le refus `task.graph_retired_full`, rien n'est changé. **Conséquence** : ce que l'ancien graphe tient (les parts du stockage d'un monde) n'est rendu qu'à cette libération, pas à l'appel ; qui en dépend réessaie (`frame.md` amendement 13 point 103). Coût : un échange de pointeur et une place parmi les corps retirés par vidage ; rien pour un emplacement jamais vidé. Lot : `frame-L3b` | §3.4, §4 |
| 11 | (`ecs.md` amendement 31 point 36 ; **retire** le point 2 et le point 9 (a)) **les piles ne portent plus la place d'un motif** : la vérification d'un texte ne réserve plus rien sur la pile d'un fil. Les ensembles `task.stack_bytes` et `task.stack_bytes.dedicated` perdent leur contrôle d'ensemble (la fonction qui comparait chaque pile à « borne basse plus place », ses deux appelants, la constante de la place et les noms qu'un refus citait) ; le défaut de chaque pile redevient sa constante `Setting default` déclarée (2 Mio, 1 Mio, 256 Kio), qu'elle valait déjà au défaut de la place (64 Kio de borne basse plus 64 Kio de place font 128 Kio, sous chacun) ; la fonction `stack_default` part ; la description de chaque pile ne dit plus que la place s'ajoute à sa borne basse ; `link.thread_stack_bytes` n'a pas à suivre cette règle. Tests qui tombent : `the_default_stacks_hold_the_pattern_room`, `the_default_stacks_hold_the_pattern_room_at_every_build_value`. Lot : `reflect-motifs-a-la-compilation`, exception sur `crates/t3dd_tasks/src/commands/settings.rs`, après la fusion de `core-L7a` | §9 |

**Amendement 28 (2026-11-29, validé par DEC-233)** : ce que les arrêts de l'auteur de `core-L6` (la crate des modules) demandent à ce design (`core.md` amendement 25 point 38) : une poignée qui ouvre hors de la frame ce qu'un travail de fond garde. Le statut et le bloc « Validation » ne changent pas. **Conformité du 2026-11-29 : non conforme** (avec `core.md` amendement 25 points 37 à 53 : quatre bloquants, treize majeurs) ; un architecte reprend ces lignes : seul ce que la reprise confirme se code. **Repris le 2026-11-29 : `core.md` amendement 25 points 56 à 84.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (A3 de `core-L6`, 2026-11-29) **`TaskOpener`** : une poignée clonable sur l'état partagé de l'ordonnanceur, comme `JobSpawner` (amendement 21 point 6), donnée par `Scheduler::task_opener(&self) -> TaskOpener`, qui ouvre **hors de la frame** ce qu'un travail de fond garde : `open_lane`, `spawn_dedicated`, `spawn_fixed`, `arm_timer`, `disarm_timer`, chacune déléguant à la fonction que `Scheduler` appelle déjà (mêmes erreurs). Pourquoi pas `TaskContext` : tout nœud d'un pas en reçoit un, et une voie ouverte dans un pas allouerait ; la poignée n'est donnée qu'à qui la reçoit de la façade. Coût : un clone d'`Arc` par préparation, rien d'autre. Essai : `task_opener_opens_like_the_scheduler`. Lot : `core-L6`, exception sur un fichier neuf `crates/t3dd_tasks/src/opener.rs`, sa ligne dans `lib.rs` et la méthode de `participant/scheduler.rs` | §4 |

**Amendement 29 (2026-11-29, validé par DEC-233)** : la tâche d'amorçage par worker que demande `gpu.md` §13.6 (amendement 1, ligne 28) : une préparation jouée une fois sur chaque fil qui exécute des tâches, hors image. Lot : `tasks-amorcage`. Le statut et le bloc « Validation » ne changent pas. **Conformité du 2026-11-29 : conforme après retouches** (deux bloquants : le coût par tâche d'image du point 7 quand une demande arrive pendant une exécution ; le réglage du point 8 pas déclaré ici) : **le lot `tasks-amorcage` ne part pas avant les retouches**, chez un architecte. **Retouches versées le 2026-11-29 : amendement 31.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (`gpu.md` §13.6, amendement 1 ligne 28 ; **ajoute** au §3.11) **Une tâche d'amorçage : jouée une fois sur chaque fil qui exécute des tâches, hors image.** Un module y fait ce qu'un fil doit avoir fait une fois avant d'entrer en régime, et qui allouerait sinon dans une image : pour la carte graphique, le premier `load()` d'`arc-swap` du fil (son nœud) et, sous Apple, la page de la réserve de libération du fil (`gpu.md` §3.11, §10 invariant 5 (a), P181). **La forme** : `PrimingKind { name: &'static str, run: fn(TaskPayload) -> Result<(), ErrorCode> }`, une valeur statique comme `TaskKind` (§3.5), avec une charge de 4 × `u64` ; aucune fermeture, aucune boîte, aucun générique. `Scheduler::enlist_priming(&self, spec: PrimingSpec) -> Result<Priming, TaskError>`, où `PrimingSpec { kind: &'static PrimingKind, payload: TaskPayload, module: ModuleName }`, inscrit la tâche et rend tout de suite une **inscription** `Priming` (ni `Clone` ni `Copy` ; elle tient l'état partagé par un `Weak`, comme `SchedulerHandle`, amendement 25 point 1). `Priming::state(&self) -> PrimingState` dit où elle en est : `Pending { played: u32, awaited: u32 }`, `Played`, `Failed { code: ErrorCode, participant: ParticipantIndex, panicked: bool }`. **Refus** de l'inscription : `task.priming_table_full` (toutes les cases de `task.priming.max_entries` sont prises, ou ce réglage vaut 0) ; `task.stopping` (l'ordonnanceur s'arrête). L'appel est **hors image** (une préparation de module, la façade, un outil), comme `spawn_boxed` ; il n'attend jamais | §3.11, §4 |
| 2 | (**ajoute** au §3.11 ; **précise** §3.15) **Qui la joue, et quand.** Chaque fil qui exécute des tâches la joue **une fois et une seule**, dans l'ordre des inscriptions, à un moment où il n'exécute rien : (a) **un worker qui naît** (au démarrage ou **ajouté en marche** par `grow`) joue toutes les inscriptions vivantes **avant d'entrer dans sa boucle**, donc avant sa première tâche ; (b) **un worker déjà là** reçoit une demande dans son propre mot (le bit d'amorçage, point 9) et la joue au premier de ces moments : à son **repos** (il n'a rien trouvé ; c'est là que le §3.4 repose déjà sa classe, un appel au système plus cher), ou en haut de sa boucle si c'est un **worker de service**, ou un **worker de frame quand aucune exécution de bande `Urgent` ou `Frame` n'est ouverte** (`between_runs`, §3.13) ; un worker de frame **ne la joue jamais entre deux tâches d'une exécution ouverte** ; au repos (rien à prendre), il peut la jouer pendant qu'une exécution reste ouverte : il ne travaille pas à cet instant, et une tâche qui arrive pendant ce jeu attend au plus sa durée, une fois par inscription ; (c) l'appel **réveille une fois chaque worker endormi** (comme `shrink` réveille un worker prié de partir), qui la joue à son repos suivant puis se rendort ; le gardien du temps réveillé recalcule son échéance, comme quand un minuteur plus proche est armé (§3.9). Les **workers de fond** ne sont pas une famille : le travail de fond tourne sur les workers de service et sur les workers de frame entre deux exécutions (§3.13) ; ils sont donc couverts. Un worker **gardé** par `grow` (même fil) n'a rien à rejouer ; un worker **prié de partir** la joue s'il passe par son repos avant de sortir, sans effet | §3.11, §3.15 |
| 3 | (**ajoute** au §3.11) **La garantie, et comment l'appelant la connaît, sans jamais bloquer.** (a) **Strict pour tout worker né après l'inscription** : il l'a jouée avant sa première tâche, quelle qu'elle soit. (b) **Pour les workers vivants à l'inscription** : `Priming::state()` rend `Played` quand **chaque worker vivant** (de frame ou de service, hors ceux qui ont décidé de partir) l'a jouée ; dès lors, tout travail posté après cette lecture est pris par un worker qui l'a jouée (les vivants l'ont jouée ; les suivants naissent amorcés). L'appel **n'attend pas** : une préparation est un travail de fond, et une tâche n'attend pas (`task.wait_inside_task`, EX-9). La lecture parcourt les places des workers (une lecture atomique par place, `task.max_participants` au plus), **hors image**. (c) **Délai** : au démarrage, le temps d'un réveil de chaque worker ; en marche, le prochain repos de chaque worker ou la prochaine fin de toutes les exécutions ; sur une machine chargée, un worker de service de classe basse peut le retarder de plusieurs secondes (amendement 27 point 1), sans rien coûter à l'image. (d) **Ce que l'ordonnanceur ne promet pas** : qu'un worker occupé dans une exécution ouverte au moment de l'inscription l'ait jouée avant la fin de cette exécution ; la jouer là coûterait à l'image, et un module n'en a pas besoin, puisqu'il lit `Played` avant de compter dessus (les essais « zéro allocation » de C-2 tournent après `Played`, et le disent : `gpu.md` §12) | §3.11, §12 |
| 4 | (**ajoute** au §3.11 et au §3.24 point 6) **Les autres fils.** (a) **Un fil attaché qui exécute des tâches** (rôles `Main` et `Participant`) la joue à son **attache** (toutes les inscriptions vivantes, avant de rendre la poignée), puis à **l'entrée de chaque `wait` et de chaque `pump`** si son mot porte la demande : une lecture de son propre mot par appel, jamais par tâche, comme les `refresh_*` d'amendement 26 point 16. Il n'entre pas dans le compte de `Played` tant qu'il existe au moins un worker : un fil attaché inactif (un outil) ne tient pas l'inscription en attente. Le **conducteur** n'exécute aucune tâche : il n'est pas amorcé. (b) **Un fil dédié** (`spawn_dedicated`) n'exécute aucune tâche des files : l'ordonnanceur **ne l'amorce pas**. Le module qui le crée possède son corps : s'il en a besoin, ce corps appelle lui-même la fonction d'amorçage en premier (c'est son code, il l'a en main). Raison : amorcer d'office tout fil dédié pour toutes les inscriptions coûterait à chacun la mémoire de chaque amorçage (sous Apple, une page de réserve de libération par fil) pour rien. (c) **L'hôte sans fil** (`NoThreads`, ou `task.frame_workers = 0` et `task.service_workers = 0`, la cible web, §3.24 point 6) : aucun worker ; **la tâche joue sur le fil appelant**, le participant attaché qui conduit, à l'entrée de son `wait` ou de son `pump` suivant, sans jamais bloquer (`caller_may_block` faux n'y change rien : jouer n'est pas attendre). Quand aucun worker n'existe, `Played` compte les fils attachés qui exécutent des tâches. Une tâche d'amorçage n'attend rien et ne bloque pas (documentation de `PrimingKind`) | §3.11, §3.24 |
| 5 | (**ajoute** au §3.11) **La fin : rien ne reste.** Laisser tomber l'inscription la retire (`Drop` de `Priming`, une comparaison-échange sur l'état de sa case) ; `Priming::withdraw(self)` le dit en toutes lettres. Une inscription retirée n'est plus jouée par personne, ni par un worker qui naît ensuite. Un module garde son `Priming` dans son état de marche : **quand le module s'arrête, son état tombe, et l'inscription avec**, sans rien à inscrire au registre de l'arrêt, comme une `Lane` (`core.md` amendement 25 point 47). Un fil qui joue la tâche au moment du retrait la finit (le contenu est copié avant de jouer ; une tâche d'amorçage ne tient que des handles qu'elle relit, §3.5). Après `Scheduler::stop`, la table est vidée ; une inscription qui tombe ensuite ne fait rien (son `Weak` ne mène plus nulle part). Ce que la tâche a fait sur un fil (un nœud, une page) appartient au module et à la bibliothèque qu'il emploie, pas à l'ordonnanceur : `arc-swap` rend le nœud d'un fil qui finit au fil suivant (`gpu.md` §10 invariant 5 (a)) | §3.11 |
| 6 | (**ajoute** au §3.11 et au §3.24) **Une tâche d'amorçage qui échoue ou panique.** Elle rend `Err(code)`, ou elle panique (attrapée par `catch_unwind` autour de chaque jeu, un chemin froid) : l'inscription passe à `Failed { code, participant, panicked }` (la première faute gardée ; le code `task.priming_failed` porte le code rendu, `task.priming_panicked` la panique), elle est **retirée aussitôt** (plus aucun fil ne la joue, pas même un worker qui naît), le journal l'écrit, et le sujet `task.priming.failed` est émis au point de service suivant. Le worker continue son travail. **Le module, lui, s'installe ou reste installé** : l'ordonnanceur ne l'arrête pas, parce qu'un amorçage protège la promesse « zéro allocation » et non l'exactitude (un worker non amorcé alloue une fois, dans une image, et tout reste juste). Le module lit `state()` et décide : celui dont l'exactitude en dépendrait refuse son installation avec `task.priming_failed`. Pour la carte graphique, l'essai de C-2 échoue en lisant `Failed`. Dans un binaire compilé avec `panic = "abort"`, la panique arrête le processus, comme celle d'un système (§3.24) | §3.11, §3.24 |
| 7 | (**ajoute** au §3.11 et au §5) **Ce que paie chaque chemin.** **Une tâche ordinaire : rien**, ni instruction, ni lecture, ni verrou, ni allocation : la demande vit dans le mot de départ que la boucle lit déjà à chaque tour (point 9), et le test du chemin rapide reste « ce mot vaut zéro ». **Une image : rien sur le chemin de ses tâches** (un worker de frame ne joue jamais entre deux tâches d'une exécution) ; au plus, une fois par inscription, la durée de l'amorçage chez un worker de frame qui s'est mis au repos pendant une exécution (point 2 (b)). **Un repos : rien de plus** : le worker garde ce que la lecture du haut de sa boucle a vu. **Aucune inscription : rien**, sauf à la naissance d'un worker et à l'attache d'un fil une lecture du numéro publié (zéro : rien à jouer). **Une naissance avec des inscriptions** : une barrière, la copie des cases vivantes (`task.priming.max_entries` au plus), et le jeu de chacune. **L'appel** : un verrou entre inscripteurs seulement (jamais pris par un worker), l'écriture d'une case, une barrière, une opération atomique par place occupée, un réveil par worker endormi ; **aucune allocation** (la table est réservée au démarrage). **`state()`** : une lecture par place de worker. **Le retrait** : une comparaison-échange. **Mémoire** : la table (`task.priming.max_entries` cases d'environ 120 octets sur une cible 64 bits (amendement 31 point 24)) et, par place, le numéro de la dernière inscription jouée, dans la ligne de cache que l'état de la place occupe déjà (`SlotState` est aligné sur une ligne) : aucune ligne de plus | §3.11, §5 |
| 8 | (**ajoute** au §9) **Tout pilotable, tout réglable.** Requête `task.priming.list` (`observe`) : par inscription, le module, le nom de la tâche, l'état (`pending`, `played`, `failed`), workers qui l'ont jouée et workers attendus, la faute et le participant, le numéro d'ordre. `task.worker.list` gagne, par participant, le numéro de la dernière inscription jouée. `task.status` gagne le nombre d'inscriptions vivantes et en attente. Sujets : `task.priming.played` (module, tâche, workers) et `task.priming.failed` (module, tâche, code, participant, panique), émis par la pompe des sujets que la façade appelle à son point de service (amendement 25 point 1) : une lecture d'un compteur d'inscriptions en attente quand il n'y en a pas, jamais dans une image. **Ce qui ne peut pas être exposé** : inscrire ou retirer une tâche d'amorçage (du code compilé, comme une tâche) ; ce qui en tient lieu est l'allumage et l'extinction du module (`module.*`). Réglage neuf, déclaré dans un ensemble `task.priming` (amendement 25 point 1 : un ensemble par domaine de noms), défaut dans les attributs (amendement 26 points 1 et 2) : `task.priming.max_entries` (sa ligne de la table des réglages du §9 est écrite à la fusion du lot, point 15) | §9 |
| 9 | (**précise** §3.9, §3.15 ; le protocole) **La demande, la table, l'ordre.** (a) **Le bit d'amorçage vit dans le mot de départ de la place** (`SlotState::departure`, un octet que la boucle lit à chaque tour) : ses deux bits bas gardent les trois états de départ, un troisième bit porte la demande. Toute opération de départ (`ask_to_leave`, `keep`, `decide_to_leave`, et les lectures de `grow` et du compte des familles) ne lit et n'écrit que les bits de départ, par une comparaison-échange qui garde le bit d'amorçage ; le haut de la boucle garde son seul test « non nul », puis départage. (b) **La table** est faite de cases comme celle des minuteurs (§3.12 ; `timer.rs`) : un état atomique par case (libre, en écriture, vivante, retirée, en faute) et le contenu dans un `AtomicRefCell` ; un lecteur emprunte sans attendre, et une case en écriture le laisse au regard suivant (son bit reste posé). Les inscripteurs se suivent sous un verrou à eux, hors image, pour que les numéros d'ordre se publient dans l'ordre ; un worker ne prend jamais ce verrou. (c) **L'ordre, sans réveil perdu ni amorçage manqué** : l'appel écrit la case, publie son numéro, pose une barrière séquentiellement cohérente, puis pose le bit de chaque place occupée qui exécute des tâches et réveille les workers endormis ; une naissance (et une attache) occupe sa place, pose la même barrière, puis lit le numéro publié. C'est la forme « écriture, barrière, lecture » du §3.9 et d'amendement 26 point 17 : l'un des deux voit forcément l'autre. Un worker qui joue **efface d'abord son bit**, puis lit le numéro publié, joue les cases vivantes dont le numéro dépasse le sien, et range le plus grand : une demande arrivée pendant le jeu reste posée pour le regard suivant. (d) La place que reprend un worker qui naît remet son numéro joué à zéro. Deux modèles `loom` le gardent (point 11) | §3.9, §3.11, §3.15 |
| 10 | (**précise** `gpu.md` §13.6 et §10 invariant 5 (a), qui disent « à l'installation du module » ; **demande** une ligne à `core.md`) **Où l'appelant inscrit.** Un module n'a pas `&Scheduler`, et `install` (nœud S3) n'ouvre rien (`core.md` amendement 25 point 38) : il inscrit **à sa préparation**, par `PrepareContext::enlist_priming(&mut self, kind: &'static PrimingKind, payload: TaskPayload) -> Result<Priming, TaskError>` (le nom du module rempli par le contexte), qui délègue à `TaskOpener::enlist_priming` (amendement 28 point 1), qui délègue à `Scheduler::enlist_priming`. Le module garde le `Priming` dans son module préparé, puis dans son état de marche. **Rien au registre de l'arrêt** (point 5 : l'inscription tombe avec le module, comme une `Lane`). Ces deux méthodes sont du `core.md` (`t3dd_module`, et `opener.rs` que `core-L6` crée) : lot `modules-amorcage`, après `core-L6` et `tasks-amorcage` | §3.11 ; `core.md` §4 |
| 11 | (**ajoute** au §12) **Les essais.** `each_worker_plays_a_priming_once_and_only_once` (deux inscriptions ; workers de frame et de service, certains endormis : chaque fil compte un jeu par inscription, ni zéro ni deux, `state()` rend `Played`) ; `a_worker_added_at_run_time_is_primed_before_its_first_task` (une inscription, puis des workers ajoutés par `apply` sur des faits donnés, et des tâches postées en rafale : chaque tâche tourne sur un fil qui a joué l'amorçage) ; `an_ordinary_task_allocates_nothing_after_priming` (la tâche d'amorçage d'essai alloue une valeur par fil, comme le nœud d'`arc-swap` ; après `Played`, mille tâches à charge fixe sur tous les workers n'allouent rien, sous l'allocateur qui compte ; le témoin sans amorçage alloue une fois par fil) ; `the_threadless_host_primes_on_the_caller` (`NoThreads`, zéro worker, `caller_may_block` faux : la tâche joue sur le fil attaché, à l'entrée de son `pump` ; `Played` ; aucune attente bloquante) ; `no_priming_reads_nothing` (sans inscription : un compteur d'essai des regards dans la table reste à zéro sur dix mille tâches, cent repos et des workers ajoutés) ; `a_frame_worker_never_plays_a_priming_inside_a_run` (une exécution ouverte qui occupe les workers de frame : aucun jeu tant qu'elle est ouverte, sauf au repos) ; `a_failed_priming_is_reported_and_retired` et `a_panicking_priming_is_caught` (état `Failed`, code, sujet, plus aucun jeu ensuite, le worker continue) ; `a_dropped_priming_is_never_played_again` (retrait, puis un worker ajouté : il ne la joue pas) ; `priming_table_full_is_refused` ; `task_priming_list_reports_each_entry` ; `a_dedicated_thread_is_not_primed`. Modèles `loom` : `a_priming_request_survives_a_departure` (demande d'amorçage et demande de départ, garde par `grow`, décision de partir, dans tous les ordres : aucune perdue, le départ inchangé) et `a_worker_born_during_an_enlistment_plays_it_before_its_first_task` | §12 |
| 12 | (**ajoute** au §8, table « État de l'art » ; recherche du 2026-11-29) Les ordonnanceurs publiés offrent un rappel à la naissance d'un fil, fixé à la construction : Rayon (`ThreadPoolBuilder::start_handler`), Tokio (`runtime::Builder::on_thread_start`) ; aucun n'atteint un fil déjà né. oneTBB (`task_scheduler_observer`) atteint aussi les fils déjà présents, mais en appelant le rappel **avant la première tâche volée** après l'activation : un contrôle sur le chemin de chaque vol. Ce design fait mieux sur les deux plans : inscription en marche qui atteint les fils déjà nés et ceux qui naîtront, **sans aucun coût par tâche** (la demande voyage dans un mot déjà lu), jamais entre deux tâches d'une image, avec un état lisible et un retrait par la chute de l'inscription. Sources : https://docs.rs/rayon/1.5.3/rayon/struct.ThreadPoolBuilder.html ; https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html ; https://spec.oneapi.io/versions/latest/elements/oneTBB/source/task_scheduler/task_arena/task_scheduler_observer_cls.html ; https://www.intel.com/content/www/us/en/docs/onetbb/developer-guide-api-reference/2023-2/task-scheduler-observer.html | §8 |
| 13 | (**ajoute** au §11) **Écarté.** (a) **Que chaque module amorce ses fils par un graphe à lui** (un nœud par worker) : une tâche se vole, rien ne l'attache à un worker donné ; un worker né ensuite n'est pas atteint ; le graphe tournerait dans une exécution, donc dans une image. (b) **Laisser le premier emploi faire l'allocation** (amorçage paresseux) : c'est le défaut même, une allocation dans une image. (c) **Un appel qui attend que chaque worker ait joué** : une préparation est une tâche, qui n'attend pas (EX-9) ; et un worker de service de classe basse peut rester des secondes sans cœur (amendement 27 point 1). (d) **Jouer au premier tour de boucle, même dans une exécution** (la demande glissée dans le mot d'étape, lu par `run_found` à chaque tâche) : garantie stricte dès l'appel et aucune lecture de plus, mais le jeu tomberait dans une image pour chaque worker occupé, et le mot d'étape de chaque tâche changerait de forme ; un module n'en a pas besoin, il lit `Played`. (e) **Une lecture d'un numéro global avant chaque tâche** : une lecture par tâche (DEC-080, DEC-130). (f) **Une boîte de réception par worker pour y poster l'amorçage** : chaque recherche lirait une file de plus. (g) **Que le nœud S3 attende `Played` avant d'installer le module** : l'amorçage protège le « zéro allocation », pas l'exactitude ; un worker de service tenu loin des cœurs retarderait de secondes l'installation et la première image. (h) **Une fermeture en boîte** (`Box<dyn Fn() + Send + Sync>`) : une allocation par inscription, un partage entre fils par `Arc`, un générique de fait dans l'API ; la forme statique de `TaskKind` suffit. (i) **Amorcer d'office les fils dédiés** : point 4 (b) | §11 |
| 14 | (**ajoute** au §14) **Lot `tasks-amorcage`** (sa ligne de `docs/plan/P1-lots.md`) : la table, l'inscription, le jeu à la naissance, au repos et en haut de boucle, le bit dans le mot de départ, les fils attachés, l'hôte sans fil, l'échec, `task.priming.list`, les sujets, le réglage, les essais du point 11. Puis `modules-amorcage` (`core.md` amendement 25 point 54). `gpu-L3` attend les deux | §14 |
| 15 | **Les sections à accorder.** À la fusion du lot `tasks-amorcage`, l'agent qui conduit accorde à ces points le texte des §3.11, §3.15, §3.24, §4, §5, §8, §9, §11, §12 et §14 (la forme, les signatures, la commande `task.priming.list`, le réglage `task.priming.max_entries`, les codes, les essais, la ligne du lot) ; jusque-là, cet amendement fait foi | §3.11, §4, §9, §12, §14 |

**Amendement 30 (2026-11-29, validé par DEC-233)** : ce que la reprise du contrat des modules demande à ce design (`core.md` amendement 25 points 56 à 67) : l'ordonnanceur note au nom d'un module chaque fil et chaque minuterie qu'il ouvre, les referme à son arrêt, refuse d'ouvrir dans un pas ; une demande d'arrêt vise une génération. Conformité de ces lignes à faire. Le statut et le bloc « Validation » ne changent pas. **Conformité du 2026-11-29 : non conforme, mais proche** (`core.md` amendement 25 point 86) : retouches chez un architecte. **Retouches versées le 2026-11-29 : points 5 à 11.** **Point 12 : la forme qui garantit sans coût qu'aucune inscription d'amorçage n'a lieu au nœud des modules.** **Dernières retouches versées le 2026-11-29 : points 13 à 18** (le point 15 remplace le point 12 et, à l'amendement 31, les points 12 et 17 : l'amorçage s'inscrit depuis une préparation ou un fil du module, sans refus à l'exécution). **Point 19 versé le 2026-11-29** (un seul jeton d'arrêt, demandé par `presentation.md` amendement 8 point 3). **Point 20 versé le 2026-11-29.** **Point 21 versé le 2026-11-29.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (B3, M5 de la conformité des arrêts de `core-L6` ; **précise** l'amendement 28 point 1) **`TaskOpener` marque ce qu'il ouvre au nom d'un module, et le referme à sa demande.** **Ajouts** : `spawn_dedicated_for(&self, module: ModuleName, spec: DedicatedSpec, body) -> Result<DedicatedThread, TaskError>`, qui range le module dans la fiche du fil ; `DedicatedSpec` ne change pas, donc aucune des constructions de `t3dd_engine`, `t3dd_frame` et des essais ne casse. `retime_timer(&self, TimerHandle, NanoDuration) -> bool`. `DedicatedThread::watch(&self) -> ThreadWatch` : une garde clonable du même fil (l'état partagé et la place avec sa génération), qui offre `is_finished(&self) -> bool`, `stop_requested(&self) -> bool` et `request_stop(&self)`. `close_owned(&self, module: ModuleName, report: &mut OwnedReport)` : désarme chaque minuterie armée dont `module` est celui-ci (la table la porte déjà, `TimerSpec::module`) ; prie de s'arrêter chaque fil vivant de ce module qui ne l'a pas été ; range dans `report.still_running` une garde de chaque fil vivant déjà prié. **Le refus dans un pas** : toute ouverture de `TaskOpener` (voie, fil, minuterie, tâche fixe, amorçage) rend `task.open_in_step` quand elle est appelée depuis une tâche d'un graphe de pas ; le fil le sait par l'état de son participant, une lecture, sans rien de plus sur un pas. **Coût** : `close_owned` parcourt les cases des minuteries (`task.max_timers`, des lectures atomiques) et la liste des fils (sous le verrou de la table des fils, déjà pris hors de la frame), hors de la frame seulement ; aucune ouverture ne coûte plus que l'écriture d'un nom. Essais : `owned_timers_and_threads_are_closed_by_module`, `close_owned_leaves_other_modules`, `open_in_step_is_refused`, `thread_watch_reads_the_same_thread`. Lot : `core-L6`, exceptions sur `crates/t3dd_tasks/src/opener.rs` (déjà la sienne), `src/threads.rs`, `src/timer.rs`, la lecture du participant (fichier nommé par l'auteur), `src/lib.rs` (les exports) et le fichier d'essai neuf `crates/t3dd_tasks/tests/l9_opener.rs` | §3.11, §3.12, §4 |
| 2 | (B3 ; **corrige** une course de `DedicatedThread::request_stop`) **La demande d'arrêt vise une génération.** Aujourd'hui `request_stop` lit « fini », puis pose le drapeau d'arrêt de la **place**. Si le fil finit entre les deux et qu'un nouveau fil prend la place, c'est le nouveau qui est prié. Le mot d'arrêt d'une place porte désormais la génération visée : `should_stop` compare ce mot à sa propre génération, et une demande faite pour une génération finie ne touche pas la suivante. `DedicatedThread` et `ThreadWatch` passent par là. Coût : la même lecture atomique dans `should_stop`. Essai : `a_stop_asked_for_an_ended_thread_spares_its_successor`. Lot : `core-L6`, même exception que point 1 | §3.11 |
| 3 | (**précise** l'amendement 29 et `core.md` point 54) l'inscription d'amorçage d'un module passe par `ModuleOpener::enlist_priming`, qui remplit `PrimingSpec::module` ; `TaskOpener::enlist_priming` reste ce que la poignée appelle. Lot : `modules-amorcage`, inchangé | §3.11 |
| 4 | (M6 de la conformité des arrêts de `core-L6`) **`GraphCompiler`** : `Scheduler::graph_compiler(&self) -> GraphCompiler`, une poignée `Copy` (`Send + Sync`) qui tient une copie des deux valeurs de `Scheduler` fixées à son démarrage, le nombre de places des participants et l'horloge, et rien de l'état partagé : gardée après l'arrêt, elle ne garde rien de l'ordonnanceur en vie (amendement 31 point 29), qui offre `compile_graph(&self, GraphSpec) -> Result<CompiledGraph, GraphError>`, `participant_slots(&self) -> usize` et `clock(&self) -> MonotonicClock`, les mêmes que `Scheduler`. Un travail de fond compile un graphe sans emprunter l'ordonnanceur. Lier et installer restent à `Scheduler` et au lot de service. Coût : la copie d'un nombre et d'une horloge, sans compte de références. Essai : `graph_compiler_compiles_like_the_scheduler` (dans `tests/l9_opener.rs`). Lot : `core-L6`, exception sur `src/graph/api.rs` et `src/lib.rs` | §3.7, §4 |
| 5 | (B1 ; **remplace** dans l'amendement 30 point 1 « Le refus dans un pas » et son essai `open_in_step_is_refused` ; **précise** l'amendement 31 points 2 et 6) **Pas de refus « dans un pas ».** Le code `task.open_in_step` est retiré de la liste fermée du §4 et de l'amendement 31 point 2. Aucun fil ne porte de marque de pas, et aucune exécution de graphe n'écrit rien de plus. Ce qui garantit qu'un pas n'ouvre rien : un pas n'atteint pas `TaskOpener`. La façade et l'hôte le tiennent hors du monde, et un module n'a que `ModuleOpener`, qui n'est pas `Sync` (`core.md` amendement 25 point 88). `Scheduler::enlist_priming` est appelé par la façade, `ModuleOpener::enlist_priming` par un module ; dans l'amendement 31 point 6, « jamais dans un pas (`task.open_in_step`, amendement 30 point 1) » devient « jamais dans un pas : rien d'un pas n'atteint l'inscription (`core.md` amendement 25 point 88) ». Coût sur un pas : rien. **Pour `tasks-amorcage`** : ne pas écrire `task.open_in_step` ni aucune vérification de pas ; le reste de son lot ne change pas | §3.11, §4 |
| 6 | (M1 ; **remplace** l'amendement 30 point 2 sur le mécanisme) **Le mot d'arrêt d'une place ne fait que monter.** `request_stop` d'un fil de génération g fait `fetch_max(g)` sur le mot de sa place ; `enlist` ne le remet jamais à zéro ; `DedicatedContext` porte la génération du fil ; `should_stop` vaut « mot ≥ ma génération ». Une demande tardive pour un fil fini (g) ne touche pas le suivant (g + 1), et ne peut pas effacer la sienne. Coût : la même lecture atomique dans `should_stop`. Essai : `stop_requests_in_every_order_reach_only_their_thread` (dans `src/threads.rs`, où la place de chaque fil se lit et se vérifie) (les ordres de la course, chacun écrit) | §3.11 |
| 7 | (M2) **`TaskOpener` tient l'état partagé par un `Weak`.** Chaque appel le relève (`upgrade`) ; s'il est parti, l'appel rend `task.stopping`. `ThreadWatch` fait de même (`is_finished` vrai, `request_stop` sans effet, l'état parti). Coût : une incrémentation atomique par ouverture, rare et hors d'un pas. Essai : `a_queued_preparation_falls_at_scheduler_stop` (`Scheduler::stop` revient, le garde rend son issue) | §4 |
| 8 | (M5, M3, m9 ; **remplace** dans l'amendement 30 point 1 « qui range le module dans la fiche du fil ») `spawn_dedicated_for(&self, owner: TaskOwner, spec, body)` et `spawn_dedicated_indexed_for(&self, owner, spec, index: u32, body)` rangent le propriétaire `TaskOwner { module, instance }` et l'index dans un tableau parallèle à celui des fiches, sous le même verrou, sans toucher `ThreadRecord`. `close_owned(module, …)` et `threads_alive(&self, module: ModuleName, before_instance: u32) -> u32` le lisent. `task.thread.list` montre le module, la vie et l'index ; un module vide veut dire un fil ouvert par aucun module (accordé par `core.md` amendement 25 point 283, qui fait refuser un nom de module vide). Coût : hors de la frame seulement | §4, §9 |
| 9 | (M8) **Un fil dédié qui panique rend sa place** : dans la fermeture que `spawn_dedicated` donne au fournisseur, la libération de la place est faite par un garde, que le déroulement de pile détruit aussi. La panique n'est pas attrapée : le fil meurt, sa place et son compte dans `task.max_dedicated_threads` reviennent. Essai : `a_panicking_dedicated_thread_frees_its_place` | §3.11 |
| 10 | (B2, relevé en jugeant B2) **Une étape de travail qui panique tue aujourd'hui son worker** (`run_step` n'attrape rien). `core.md` amendement 25 point 89 le règle pour la préparation des modules. Pour tout autre travail par étapes, un lot de l'ordonnanceur protège l'étape comme le sont les nœuds de graphe : le travail est rendu en faute (`task.job_panicked`) et le worker survit (accordé par l'amendement 34 point 27 : un travail par étapes se lit `Failed { code: task.job_panicked }` ; un travail de commande est fermé en échec par le registre, qui répond `command.internal`, `commandes.md` amendement 44 point 8). Lot : `tasks-travaux-panique`, neuf, avant la porte de P1 ; aucun lot de la fenêtre n'en dépend. Essai : `a_panicking_job_step_keeps_its_worker` | §3.13 |
| 11 | (suite du point 5, décidé par l'agent qui conduit, DEC-233 ; **remplace**, à l'amendement 31 points 17 et 20 de son plan, le refus à l'exécution) Le moyen de `task.open_in_step` étant retiré, **`task.priming_in_lot` n'est pas écrit** et l'essai `an_enlistment_in_a_lot_is_refused` non plus : aucun fil ne sait, sans coût par tâche, qu'il exécute une tâche d'image. La règle de l'amendement 31 point 17 reste (aucune inscription dans un lot, donc aucune attente du verrou des inscripteurs sur le chemin d'une frame) ; elle est tenue par ce que le contrat des modules laisse atteindre : la forme de `ModuleOpener::enlist_priming` qui la garantit sans coût se décide avant le lot `modules-amorcage` (`core.md` amendement 25 points 87 et 97) | §3.11, §4 |
| 12 | (**précise** l'amendement 30 point 11 et `core.md` point 87) **Aucune inscription d'amorçage au nœud des modules, sans coût.** `ModuleOpener::enlist_priming` n'existe pas. L'inscription passe par une poignée à part, `PrimingEnlister`, que seule la préparation reçoit (`PrepareContext::enlister(&self) -> PrimingEnlister`, ajouté par `modules-amorcage`). Elle est `Send`, pas `Sync`, et **ne se clone pas** : la préparation l'emploie, ou la déplace dans un de ses fils, mais ne peut pas la ranger dans sa valeur préparée **et** la garder ailleurs. Pour qu'elle n'atteigne pas l'installation, le type des valeurs préparées n'est pas contraint ; c'est la règle de relecture de `modules-amorcage`, qui l'éprouve par un essai : une poignée gardée dans l'état de marche refuse (`task.priming_outside_preparation`). Pour cela, chaque `PrimingEnlister` porte le numéro de vie du module (point 92), et l'hôte, à l'installation, marque cette vie « installée » dans le tableau ; un appel d'une vie installée est refusé par une lecture atomique, **dans l'appel**, jamais sur un pas ni au nœud S3. Le verrou des inscripteurs n'est donc jamais pris par S3. Coût : une lecture atomique par inscription. Le refus `task.priming_in_lot` n'est pas écrit. Lot : `modules-amorcage`. Essai : `priming_is_refused_once_installed` | §3.11 |
| 13 | (M1 de la seconde relecture du contrat ; **remplace** le mécanisme du point 6) Le mot d'arrêt d'une place part de 0 et ne fait que monter. `request_stop` d'un fil de génération g fait `fetch_max(g + 1)` ; `should_stop` vaut « mot = g + 1 ». Une place n'a qu'un fil à la fois, et sa génération monte quand elle se libère. Le premier fil (génération 0) n'est donc jamais prié à sa naissance. Une demande tardive pour g ne touche pas g + 1, et ne peut pas effacer la sienne. C'est le code de `b0ff245b` (`threads.rs:341-351`) | §3.11 |
| 14 | (M2 ; **précise** le point 7 et `core.md` amendement 25 point 135) **`Scheduler::stop` détruit les travaux à étapes restés dans sa table**, une fois les workers sortis. Chaque garde rend son issue, et le cycle registre → lanceur → état partagé → table → travail tombe. Lot : `core-L6`, exceptions `crates/t3dd_tasks/src/job.rs` (la vidange de la table) et `crates/t3dd_tasks/src/participant/scheduler.rs` (son appel dans `stop`) ; `tasks-travaux-panique` touche `job.rs` après lui | §3.13 |
| 15 | (M10 ; majeur 8 et mineur 6 de la seconde relecture de l'hôte ; **remplace** le point 12 de cet amendement, le point 11 pour sa phrase sur la forme, l'amendement 31 point 12 pour « par `ModuleOpener::enlist_priming` … partout hors d'un pas (préparation, `install`, `stop`, un fil du module) », et l'amendement 31 point 17 pour « refusée par le code neuf `task.priming_in_lot` » et le code ajouté à la liste du point 2) **Un module inscrit sa tâche d'amorçage par `PrepareContext::enlist_priming` ou `DedicatedContext::enlist_priming`** (`core.md` amendement 25 point 142). Les deux délèguent à l'inscription de la crate (`pub(crate)`, amendement 31 point 12). La règle du point 17 (aucune inscription dans un lot) est tenue par le compilateur. Ni `task.priming_in_lot` ni `task.priming_outside_preparation` ne sont écrits ni déclarés. Le point 17 garde le reste : depuis une préparation, un fil du module ou la façade. Lot : `modules-amorcage` | §3.11, §4, §9 |
| 16 | (m5 du contrat ; **remplace** au point 8 `close_owned(module, …)`) `close_owned(&self, owner: TaskOwner, report: &mut OwnedReport)` prie les fils de cette vie seulement, et désarme les minuteries du module. Les fils d'une vie d'avant, déjà dans la liste d'attente de l'hôte, ne sont ni repris ni comptés deux fois | §4 |
| 17 | (majeur 4 de la seconde relecture de l'hôte ; `core.md` amendement 25 point 149) **`Scheduler::control(&self) -> SchedulerControl`** : une poignée clonable `Send + Sync` sur l'état partagé, une poignée clonable sur l'état partagé (`GraphCompiler`, lui, ne tient plus rien de cet état : amendement 31 point 29). Elle offre `apply(&self, config: &SchedulerConfig, topology: &CpuTopology) -> Result<ApplyReport, TaskError>`, la même que `Scheduler::apply`. Elle sert à un travail de fond, jamais au cycle du conducteur. Coût : un clone d'`Arc`. Lot : `core-L7b`, exceptions `crates/t3dd_tasks/src/participant/scheduler.rs` et `src/lib.rs`. Essai : `control_applies_like_the_scheduler` | §3.15, §4 |
| 18 | (m8, m9 du contrat) l'essai `a_queued_preparation_falls_at_scheduler_stop` est dans `crates/t3dd_module/tests/cases/host.rs`, une fois ; le point 7 le cite seulement. `a_panicking_job_step_keeps_its_worker` est dans `crates/t3dd_tasks/tests/l4_jobs.rs` | §12 |
| 19 | (`ordonnanceur.md`, précision) **`DedicatedContext` est le seul jeton d'arrêt du moteur.** La fonction d'un fil dédié reçoit `&DedicatedContext`. Un trait objet qu'elle fait tourner (un producteur d'entrées, une source d'horloge extérieure) reçoit ce même `&DedicatedContext`, jamais une enveloppe sous un autre nom. Un essai fait tourner un tel trait objet sur un fil dédié d'un ordonnanceur qu'il démarre, jamais sur un drapeau à lui. Aucun code ne change dans `t3dd_tasks`. Renvois : `presentation.md` amendement 8 point 3, `frame.md` amendement 20 point 191. | `ordonnanceur.md` §4 |
| 20 | (majeur 3 ; **précise** le point 17) `SchedulerControl::apply` rend `task.stopping` quand `shared.stopping` est levé (`core.md` amendement 25 point 162) ; le point 14 vide aussi les tâches en file et les charges des minuteries (`core.md` amendement 25 point 166) | §3.13, §3.15 |
| 21 | (arrêts 1 et 2 ; `core.md` amendement 25 points 170 et 171) la variante `TaskError::OwnerRevoked`, code `task.owner_revoked`, entre à la liste fermée du §4 ; `fixed.rs` gagne `drop_left` (les corps en boîte), appelé dans `stop_workers` | §4, §3.13 |

**Amendement 31 (2026-11-29, validé par DEC-233)** : les retouches de la conformité de l'amendement 29 (conforme après retouches : deux bloquants, six majeurs, douze mineurs) : une tâche d'image ne paie rien, demande d'amorçage en cours ou non ; le réglage, la requête, les sujets et les codes déclarés en entier ; le mot d'une case porte le numéro de l'inscription ; les accès au mot de départ, le sommeil et la naissance ; les fils attachés et les fils dédiés ; les essais et les fichiers du lot. Dans ces lignes, « le point n » sans autre précision désigne un point de l'amendement 29, qu'elles remplacent ou précisent ; ses autres points restent, dont le point 15 (l'agent qui conduit accorde les sections à la fusion du lot ; d'ici là le point 2 d'ici fait foi pour le §9). Avec `gpu.md` amendement 8 ligne 42, `presentation.md` amendement 6 et `core.md` amendement 25 point 85. Lot : `tasks-amorcage`. Le statut et le bloc « Validation » ne changent pas. **Relecture du 2026-11-29 : conforme après retouches** (un bloquant : aux points 3, 4 (e) et 11, une case sautée par un fil pouvait être comptée comme jouée ; un majeur : le verrou des inscripteurs du point 6 pris sur le chemin d'une frame ; cinq mineurs) : retouches chez un architecte ; l'auteur du lot tient déjà la règle attendue. **Retouches de cette relecture versées le même jour : points 16 à 20** (le refus du point 17 attend `core.md` amendement 25 point 86 (a)). **Points 21 à 23 versés le 2026-11-29** (la conformité courte du code de `tasks-amorcage`). **Point 28 versé le 2026-11-30** (`BlockOutput::room`, pour `frame-L4`). **Point 29 versé le 2026-11-30** (les corrections du second tour de relecture de `core-L6`). **Point 30 versé le 2026-11-30** (un graphe retiré est toujours libéré : un défaut du moteur trouvé par un essai qui a échoué une fois sous charge). **Point 31 versé le 2026-11-30** (ce que la conformité du point 30 accorde en place). **Points 32 à 34 versés le 2026-11-30** : la libération des graphes retirés ne peut plus être refusée (étude relue par celui qui conduit). **Point 35 versé le 2026-11-30** : ce que la conformité des points 32 à 34 accorde en place. **Points 36 à 38 versés le 2026-11-30** : ce que le premier tour de relecture de `tasks-liberation-graphes` fait trancher (une place reprise, la limite du vérificateur, deux tâches à la fois ; étude relue par celui qui conduit). **Point 39 versé le 2026-11-30** : ce que la conformité des points 36 à 38 accorde en place. **Point 40 versé le 2026-11-30** : une précision, ce que fait le code depuis `ea73c1f7` (l'installation qui range un graphe lève le drapeau sans relire la liste), juste et moins cher ; étude de l'architecte. **Point 41 versé le 2026-11-30** : ce que la conformité finale de `tasks-liberation-graphes` fait accorder au code (une seule écriture de la zone d'une tâche, `in_task_zone` ; l'arène prêtée aux seuls jetons qui la lisent ; le nom `announce_taken`).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (B1 ; **remplace** le point 2 (b) et la phrase « Une image » du point 7) **Quand un worker déjà là joue : un départage qui ne lit rien de plus.** En haut de sa boucle, le worker lit son mot de départ une fois, comme aujourd'hui, et le seul test du chemin rapide reste « mot non nul ». Mot non nul : il départage **sur la valeur déjà lue** (en registre) : bits de départ non nuls, et alors seulement, la décision de partir (`decide_to_leave`, la seule comparaison-échange) ; bit d'amorçage posé, et alors il joue **seulement si la dernière tâche qu'il a prise n'était pas d'une bande `Urgent` ou `Frame`** (une valeur qu'il tient déjà : la bande de son dernier `Found`, remise à « aucune » quand il sort d'un repos). Il ne lit ni `runs_open`, ni `frame_helps_background`, ni rien d'autre. Pour un worker de frame, la seule tâche hors image est un pas de fond, qu'il ne prend que quand aucune exécution n'est ouverte : ce qu'il a trouvé le lui a dit. Pour un worker de service, c'est une tâche de service ou de fond : un worker de service qui aide la frame ne joue jamais entre deux tâches d'image. Sinon, il joue à son **repos** : juste avant de se garer, après avoir cessé d'être compté comme chercheur, au même endroit que la sonde de vitesse (§3.25 point 3). Une tâche postée pendant ce jeu réveille donc un autre worker au lieu d'attendre celui-ci. **Ce que coûte un tour pendant qu'une demande attend** : un masque et deux comparaisons sur des valeurs en registre ; aucune lecture, aucune écriture, aucune comparaison-échange de plus. **Une image ne paie rien**, demande en cours ou non. **Limite écrite** : un worker de frame qui enchaîne des exécutions sans jamais se reposer ni prendre de pas de fond ne joue pas ; l'inscription reste `Pending`, et rien n'est payé ; elle passe à `Played` à son premier repos. Avec `task.frame_helps_background` à `never`, un worker de frame ne joue qu'à son repos (m1) | §3.11, §5 |
| 2 | (B2 ; **remplace** le point 8 et la phrase du point 15 qui renvoyait la ligne du réglage à la fusion) **La surface, déclarée ici en entier.** Requête `task.priming.list`, classe `observe`, sans argument ; résultat, par inscription : module (vide pour l'inscription d'un fil ouvert par aucun module, dans la liste, les sujets et le journal ; accordé par `core.md` amendement 25 point 283), nom de la tâche, numéro d'ordre, état (`pending`, `played`, `failed`), workers qui l'ont jouée et workers attendus, faute (code, participant, panique ou non), plus longue durée d'un jeu et son participant ; effet : aucun. `task.worker.list` gagne, par participant, le numéro de la dernière inscription jouée et la demande en cours (oui ou non). `task.status` gagne le nombre d'inscriptions vivantes et celui des inscriptions en attente. **Sujets** : `task.priming.played` (module, tâche, numéro, workers) et `task.priming.failed` (module, tâche, numéro, code, participant, panique). **Codes** (domaine `task`, liste fermée du §4) : `task.priming_table_full` (aucune case libre, ou `task.priming.max_entries` = 0), `task.priming_failed` (la tâche a rendu une faute ; le code rendu est porté), `task.priming_panicked` (la tâche a paniqué) ; et, déjà au §4 ou à l'amendement 30, `task.stopping` et `task.open_in_step`. **Réglage** `task.priming.max_entries`, déclaré dans un ensemble `task.priming`, défaut dans ses attributs : type entier ; **défaut 8** ; `machine = none` ; `reasoning:` en P2, un seul module inscrit (la carte graphique, une frontière active à la fois, `gpu.md` §13.6) ; 8 laisse place aux modules qui tiendraient aussi un état par fil, aucun n'étant écrit aujourd'hui ; une case coûte environ 120 octets sur une cible 64 bits (point 24) ; **bornes 0 à 256** (256 cases, environ 30 Kio) ; **0** : aucune table, toute inscription refusée par `task.priming_table_full`, et rien ne coûte au-delà de la lecture d'un numéro nul à la naissance ; unité : inscriptions ; portée : moteur (le défaut) ; sources : P (projet) ; prise d'effet : **au démarrage**, parce que la table est réservée une fois et que rien n'alloue ensuite (REG-7) ; aucune valeur par niveau de rendu. **Ce qui ne peut pas être exposé** : inscrire ou retirer une tâche d'amorçage (du code compilé) ; l'allumage et l'extinction du module en tiennent lieu (`module.*`). Les sujets sont émis par la pompe des sujets que la façade appelle à son point de service (amendement 25 point 1) : sans inscription en attente, la lecture d'un compteur ; avec *k* inscriptions en attente, *k* parcours des places (amendement 31 point 7) à chaque point de service, jamais dans une image (m5) | §9 |
| 3 | (M1 ; **remplace** le point 9 (b) et précise les points 5 et 6) **Le mot d'une case porte le numéro de l'inscription**, comme celui d'une minuterie (`timer.rs`, `TimerWords`) : un seul mot de 64 bits, numéro d'ordre et phase (`free`, `writing`, `live`, `failing`, `failed`), chaque changement de phase par une comparaison-échange sur le mot entier. Le contenu (tâche, charge, module, faute, plus longue durée) est dans un `AtomicRefCell`. **Un lecteur** lit le mot, emprunte sans attendre, copie le contenu, rend l'emprunt, **relit le mot**, et ne joue que si le numéro et la phase `live` n'ont pas bougé ; une case en écriture, ou qui a bougé, est laissée au regard suivant (la demande reste posée). **Un échec** passe de `live` au numéro *k* à `failing` au numéro *k* (l'échange échoue si la case porte une autre inscription : une autre n'est jamais dite en faute), écrit la faute, puis `failed`. **Un retrait** (`Priming` qui tombe) passe de `live` ou `failed` au numéro *k* à `free` ; `Priming` garde la case et le numéro, et `state()` les compare. Une case `failed` n'est reprise qu'après le retrait de son inscription | §3.11 |
| 4 | (M2 ; **remplace** le point 9 (a), (c) et (d)) **Le mot de départ, ses accès, le sommeil, la naissance.** (a) Le mot passe de 8 à 32 bits, dans la même ligne de l'état de la place (aucune ligne de plus) : deux bits de départ, un bit de demande d'amorçage. Ses opérations vivent une fois, génériques sur `Atomics` (comme `rest.rs`), pour que le modèle `loom` exerce ce code-là. (b) **Les accès, tous** : 1, la naissance (`spawn_worker`) écrit « reste » sans condition, ce qui efface une demande ; c'est juste parce que la naissance relit la table ensuite, et cette écriture reste **avant** celle de l'occupant ; 2, `ask_to_leave`, 3, `keep`, 4, `decide_to_leave` et sa relecture « parti » : comparaisons-échanges sur les bits de départ seuls, le bit de demande gardé ; 5, le haut de la boucle : la lecture brute (amendement 31 point 1) ; 6, le contrôle avant de se garer (`sleep`) : la lecture brute, si bien qu'un worker qui voit une demande refuse de dormir, comme pour un départ, et joue au tour suivant ; 7, le compte d'une famille (`mod.rs`) et le rang de `grow` : les bits de départ seuls ; 8, l'état que montre `task.worker.list` : les bits de départ, plus « demande en cours ». (c) **Aucun réveil perdu** : l'appel pose le bit de chaque place occupée qui exécute des tâches (une opération séquentiellement cohérente), puis **réveille chaque place de worker occupée, sans condition**, comme `shrink` : un worker garé se réveille ; un worker qui ne l'est pas garde un jeton, et son `park` suivant rend tout de suite. Sur une machine au repos, chaque worker se réveille, joue à son repos, et l'inscription arrive à `Played`. (d) **La naissance, dans l'ordre, sur le fil qui agrandit** : `spawn_worker` remet à zéro le numéro joué de la place, écrit « reste », écrit l'occupant, pose une barrière séquentiellement cohérente, **lit le numéro publié** et le passe au fil dans `WorkerStart`. L'appel, lui : écrit la case, publie son numéro, barrière, lit les occupants, pose les bits. Les deux paires « écriture, barrière, lecture » sont sur un même fil : l'un des deux voit l'autre. Le numéro remis à zéro avant l'occupant : `state()`, qui lit l'occupant puis le numéro, ne compte jamais un worker neuf avec le numéro de l'ancien. Une attache fait de même sur le fil qui s'attache. (e) **Jouer** : effacer son bit, lire le numéro publié, jouer dans l'ordre les cases `live` dont le numéro dépasse le sien (amendement 31 point 3), ranger le numéro publié lu. Une demande arrivée pendant le jeu reste posée | §3.9, §3.11, §3.15 |
| 5 | (m12 ; **précise** le point 2 (a)) **La naissance joue après la porte du démarrage, après l'étalonnage, et, pour un worker de service, après son retour au travail** (`leaves_rest_into_stop` : jouer est un travail, comme servir la sonde, amendement 26 point 17 (d)) ; avant sa première recherche. Elle joue les cases dont le numéro va jusqu'à celui que `WorkerStart` porte. Au repos, un worker de service repasse de même par le retour au travail avant de jouer, puis par le repos | §3.11 |
| 6 | (M3 ; **remplace** « il n'attend jamais » au point 1 et « jamais pris par un worker » au point 7) **Ce que l'appel peut attendre.** Il n'attend **jamais qu'un fil joue**. Il prend un verrou des inscripteurs, le temps de prendre une case, d'écrire une case et de publier un numéro (quelques écritures, sans appel au système ni allocation), pour que les numéros se publient dans l'ordre ; la barrière, les bits et les réveils se font après l'avoir rendu. **Qui le prend** : le fil qui inscrit, et lui seul : une préparation (une tâche bloquante sur un worker de service, ou le fil attaché sans service), `install`, `settings_changed` ou `stop` au nœud S3 du lot de service, un fil du module, la façade, comme `spawn_dedicated` prend déjà le verrou de la table des fils ; jamais la boucle d'un worker, jamais dans un pas (`task.open_in_step`, amendement 30 point 1). **Ce qu'une attente y coûte au plus** : une autre inscription en cours, donc quelques écritures, sauf si son fil perd son cœur pendant ce temps ; les inscriptions sont rares (un allumage de module) | §3.11, §5 |
| 7 | (m5 ; **précise** les points 3 (b) et 7) **`state()`** lit, par place de worker, l'occupant, le mot de départ et le numéro joué : trois lectures atomiques par place, `task.max_participants` places au plus, hors image | §3.11, §5 |
| 8 | (M5 (a) ; **précise** le point 3 (a)) **« Né après » se définit** : un worker dont la lecture de naissance (amendement 31 point 4 (d)) voit le numéro de l'inscription. Celui-là l'a jouée avant sa première tâche. Un worker dont la lecture de naissance précède la publication reçoit le bit (l'appel a vu son occupant) : c'est un worker déjà là, compté `Pending` tant qu'il n'a pas joué | §3.11 |
| 9 | (m2, m3 ; **remplace** le point 4 (a)) **Les fils attachés.** Un fil attaché en rôle `Main` ou `Participant` joue à son attache, puis à l'entrée de `wait_for` (le point commun de `wait` et de `wait_task`) et de `pump`, si son mot porte la demande : une lecture de son mot par appel. Il n'est pas compté dans `Played` tant qu'au moins un worker existe. **Limites écrites** : il peut exécuter une tâche avant son entrée suivante, par la course `RunNow` de `spawn_fixed` (une file pleine), ou pendant un `wait` commencé avant l'inscription (un `Participant` qui vole une tâche d'image) ; aucun fil attaché ne vole de tâche d'image pendant le jeu en natif (le conducteur n'exécute rien, le fil principal ne prend que ses tâches liées). Un fil attaché en rôle `Conductor` n'exécute aucune tâche et n'est pas amorcé ; sous `NoThreads`, le conducteur est attaché en `Participant` et joue | §3.11, §3.24 |
| 10 | (m6 ; **remplace** la phrase « celui dont l'exactitude en dépendrait refuse son installation » du point 6) L'ordonnanceur ne fait rien au module d'une inscription en faute. **Aucun module de P1 ni de P2 n'a d'amorçage dont l'exactitude dépende** ; un tel module, s'il vient, dit dans son design ce qu'il fait d'un refus et d'un `Failed`, qui peut arriver après son installation | §3.11 |
| 11 | (m11 ; **précise** l'amendement 31 point 2) Un jeu plus long que le budget d'un lot (`task.batch_budget_fraction` de la période d'image, §3.20) est dit au journal avec le module, la tâche, le participant et la durée, au plus une fois par inscription ; la plus longue durée paraît dans `task.priming.list`. Aucune valeur neuve | §3.11, §9 |
| 12 | (m4 ; **remplace** le point 10, avec l'amendement 30 point 3) **Où l'appelant inscrit** : par `ModuleOpener::enlist_priming(&self, kind: &'static PrimingKind, payload: TaskPayload) -> Result<Priming, TaskError>` (`core.md` amendement 25 point 57), qui remplit le module et délègue à `TaskOpener::enlist_priming(&self, spec: PrimingSpec)` ; partout hors d'un pas (préparation, `install`, `stop`, un fil du module). `TaskOpener` ne tient pas de `Scheduler` : `tasks-amorcage` écrit l'inscription comme une fonction de la crate sur l'état partagé (`pub(crate)`), que `Scheduler::enlist_priming` et `TaskOpener::enlist_priming` appellent | §3.11 |
| 13 | (M4 ; **précise** le point 4 (b) ; avec `gpu.md` amendement 8 ligne 42 et `presentation.md` amendement 6) **Un fil dédié qui appelle la frontière se prépare lui-même, en premier, dans son corps**, en appelant la fonction d'amorçage que le module de la carte graphique offre (celle de son `PrimingKind`) : c'est strict par construction (rien ne précède le début du corps) et il n'est compté nulle part | §3.11 |
| 14 | (m7 ; **remplace** les sources et la phrase sur oneTBB du point 12) Rayon cité à la version courante, 1.12.0 (`ThreadPoolBuilder::start_handler`, https://docs.rs/rayon/latest/rayon/struct.ThreadPoolBuilder.html, lu le 2026-11-29). oneTBB : le rappel d'entrée atteint un fil déjà présent « avant sa première tâche volée après l'activation » (guide du développeur, page citée) ; que ce soit un contrôle sur le chemin de chaque vol est **une inférence**, `[à vérifier dans le code de oneTBB]` | §8 |
| 15 | (M5 (b), (c) ; M6 ; **précise** les points 11 et 14) **Les essais, complétés.** Le modèle `a_worker_born_during_an_enlistment_plays_it_before_its_first_task` devient `a_worker_born_during_an_enlistment_plays_first_or_is_counted_pending` (il joue avant sa première tâche, **ou** `state()` le compte en attente jusqu'à ce qu'il ait joué). Le témoin de `an_ordinary_task_allocates_nothing_after_priming` alloue **au moins une fois et au plus une fois par fil**. `no_priming_reads_nothing` compte aussi toute lecture faite pour l'amorçage hors du mot de départ. Neufs : `played_comes_when_a_pending_worker_leaves`, `two_enlistments_at_once_are_both_played_in_order`, `an_enlistment_from_a_service_task_is_played`, `a_withdrawal_during_a_play_lets_it_end_and_plays_it_no_more`, `attached_threads_play_at_attach_and_at_wait_and_pump`, `a_reused_case_is_never_played_nor_failed_for_the_old_enlistment`, `a_frame_worker_with_a_request_reads_nothing_more_per_task` (un compteur d'essai des lectures de `runs_open` faites pour l'amorçage : zéro), `a_service_worker_helping_the_frame_never_plays_between_image_tasks`, `an_idle_machine_reaches_played`. Modèle `loom` neuf : `the_case_word_never_fails_another_enlistment`. **Les modèles vivent dans `src/priming_model.rs`** (comme `wake_model.rs`) ; le mot de départ passe à 32 bits (amendement 31 point 4) : `atomics.rs` n'a rien à gagner | §12, §14 |
| 16 | (B1 de la seconde relecture ; **précise** les points 3, 4 (e) et 11 de l'amendement 31) **Aucune case n'est sautée en silence.** (a) **Rien n'écrit le contenu d'une case pendant qu'elle est `live`.** La plus longue durée et son participant vivent dans un mot atomique à côté du mot de la case : la durée en haut, le participant en bas, un maximum posé par comparaison-échange. La faute s'écrit seulement en phase `failing` : le fil qui échoue attend la fin des emprunts en lecture (des copies courtes) avec le même recul que `disarm` (`timer.rs`), puis écrit et passe à `failed`. (b) **Un fil joue les cases dans l'ordre des numéros et s'arrête à la première case `live` qu'il ne peut pas lire**, quand son numéro est inférieur ou égal au numéro publié qu'il a lu. Il ne joue alors aucune case de numéro plus grand pendant ce passage. Il **repose son propre bit**, et range le numéro qui précède cette case. Une case qui a bougé (retirée, reprise, en faute) se passe sans arrêt : elle n'est plus à jouer. Le parcours par numéro se fait sans allocation, au plus `task.priming.max_entries` cases, sur un chemin froid. (c) Essai `simultaneous_plays_of_one_case_count_once_each_and_reach_played` : tous les workers réveillés jouent la même case, avec une tâche qui dure et un participant qui fait la faute. Chaque fil compte un jeu, `Played` arrive, et rien n'est compté joué sans l'avoir été. Le modèle `the_case_word_never_fails_another_enlistment` gagne deux lecteurs et un fil qui échoue sur la même case | §3.11, §12 |
| 17 | (M1 de la seconde relecture ; **remplace** le paragraphe « Qui le prend » du point 6 de l'amendement 31 ; **précise** le point 12) **L'inscription n'a lieu dans aucun lot**, ni de pas, ni de service. Elle est permise depuis une préparation (une tâche de fond, sur un worker de service ou sur le fil attaché sans service), depuis un fil du module et depuis la façade. Elle est **refusée** par le code neuf `task.priming_in_lot` quand elle est appelée depuis une tâche d'une bande `Urgent` ou `Frame` : un nœud de pas, ou le nœud S3 du lot de service (`install`, `settings_changed`, `stop`). Le fil le sait par le même moyen que `task.open_in_step` (amendement 30 point 1), étendu aux deux bandes d'image : une lecture, à l'inscription seulement. Le verrou des inscripteurs n'est donc jamais pris sur le chemin d'une image ni d'un lot de service. Un inscripteur qui l'attend est une tâche de fond (une préparation est une tâche bloquante), ou un fil du module, ou la façade. **Pour les appelants** : la carte graphique inscrit déjà à sa préparation, et rien ne change pour elle. Un module qui voudrait inscrire plus tard le fait depuis un de ses fils, ou au prochain allumage. Codes du point 2 : plus `task.priming_in_lot`. **Le refus à l'exécution emploie le moyen de `task.open_in_step`, que la conformité du contrat des modules a trouvé impossible sans coût par pas (`core.md` amendement 25 point 86 (a)) : `task.priming_in_lot` ne se code pas avant cette retouche** ; d'ici là la règle est tenue par les appelants (le seul qui existe inscrit à sa préparation) | §3.11, §4, §9 |
| 18 | (m1 ; **remplace**, au point 1 de l'amendement 31, « seulement si la dernière tâche qu'il a prise n'était pas d'une bande `Urgent` ou `Frame` (une valeur qu'il tient déjà […]) » ; **corrige** « ni instruction » au point 7 de l'amendement 29) **Le test se place juste après la tâche, là où sa bande est en main.** Le haut de boucle lit le mot, comme aujourd'hui. Juste après `run_found`, si le mot lu en haut de ce tour porte la demande et si la tâche n'était pas d'une bande d'image, le worker joue. Aucune bande n'est gardée d'un tour à l'autre, et rien n'est remis à « aucune » au réveil. Un worker réveillé **pour** une tâche la fait d'abord, et ne joue qu'ensuite ou à son repos. **Coût par tâche** : un test d'une valeur en registre, prédit faux quand aucune demande n'attend ; aucune lecture, aucune écriture | §3.11, §5 |
| 19 | (m2 ; **précise** le point 3 de l'amendement 29) **Limite de la garantie** : sous une charge d'image pleine, un worker de frame qui ne se repose jamais et ne prend aucun pas de fond ne joue pas. L'inscription reste `Pending`, et chacun de ces workers peut faire une fois, dans une image, l'allocation que l'amorçage aurait évitée | §3.11 |
| 20 | (m3 ; **précise** le point 3 de l'amendement 31) Un retrait qui trouve sa case en `failing` attend `failed` avec le même recul (la faute s'écrit en quelques écritures), puis la libère. La case n'est jamais laissée prise | §3.11 |
| 21 | (conformité courte du lot `tasks-amorcage`, arrêt de l'auteur ; **précise** le point 18) Le test d'amorçage après une tâche se fait **au regard qui suit la tâche** : sur le mot lu à ce moment, avec la bande de la tâche qui vient de finir. Rien n'est gardé en registre d'avant la tâche ; le nombre de lectures par tour ne change pas. Un worker réveillé pour une tâche la fait d'abord, et joue ensuite, ou à son repos | §3.11, §5 |
| 22 | (même relecture ; **précise** le point 3) Après l'arrêt de l'ordonnanceur, `state()` rend `Pending { played: 0, awaited: 0 }` : plus aucun fil ne jouera | §3.11 |
| 23 | (même relecture ; **précise** le point 3) Quand aucun fil n'est compté (un hôte sans fil, avant toute attache), `state()` rend `Played` : un fil qui s'attache plus tard joue avant de rendre sa poignée, la promesse tient | §3.11 |
| 24 | (corrections du premier tour de relecture de `tasks-amorcage` ; **corrige** le point 2 et le point 7 de l'amendement 29, **précise** ce même point 7) (a) **Une case de la table pèse environ 120 octets sur une cible 64 bits**, mesuré par `size_of` (32 octets d'en-tête, 88 de contenu), soit environ 30 Kio pour les 256 cases de la borne haute ; les deux points sont corrigés en place. (b) **La première inscription n'alloue rien, elle non plus** : le verrou qui range les inscriptions est pris une fois au démarrage de l'ordonnanceur, parce qu'un système peut ne créer son verrou qu'à sa première prise ; l'essai d'allocation compte la première inscription, ses jeux et son retrait, avant celle qui alloue. (c) **Une tâche d'image, tant qu'une demande attend** : deux comparaisons sur des valeurs déjà en main, sans appel ni écriture ; un essai compte zéro appel sur mille tâches. Lot : `tasks-amorcage` | §3.11, §6, §12 |
| 25 | (`commandes.md` amendement 43 point 6 ; **précise** les deux lignes du §9) `task.dedicated_class.<rôle>` et `task.stack_bytes.dedicated.<rôle>` sont les seuls réglages de la classe et de la pile du fil du lien : `commandes.md` retire `link.thread_class` et `link.thread_stack_bytes`. Pour le rôle `link`, les défauts restent `economy` et 256 Kio ; leur provenance reste celle du code (`reasoning`, `crates/t3dd_tasks/src/commands/settings.rs`) ; les mesures M4 (`prep-commandes-reveil`, cœurs saturés avec le réveillé en `standard`) et M8 (`bench/commandes-latence`, le plus haut niveau de pile relevé, doublé) de `commandes.md` les remesureront, et le lot de chaque mesure changera la valeur et sa provenance ; la mention « (`commandes.md` : pile réglée petite) » se lit avec cela. Aucun code ne change dans `t3dd_tasks` | §9 |
| 26 | (A-M4 ; **corrige** le point 25) La provenance codée reste : aucun code ne change. Remplacer « leur provenance devient, pour la classe, `to_measure: prep-commandes-reveil`, série cœurs saturés avec le réveillé en `standard` (`commandes.md` point M4), et pour la pile, `to_measure: bench/commandes-latence`, le plus haut niveau de pile relevé, doublé (`commandes.md` point M8) » par « leur provenance reste celle du code (`reasoning`, `crates/t3dd_tasks/src/commands/settings.rs`) ; les mesures M4 (`prep-commandes-reveil`, cœurs saturés avec le réveillé en `standard`) et M8 (`bench/commandes-latence`, le plus haut niveau de pile relevé, doublé) de `commandes.md` les remesureront, et le lot de chaque mesure changera la valeur et sa provenance » | amendement 31 point 25 |
| 27 | (conformité finale de `tasks-amorcage`, lot fusionné ; **précise** l'amendement 29 point 7 et l'amendement 31 points 2, 4 (b), 11 et 15) **Le design accordé au code fusionné.** (a) **Un repos** : une lecture relâchée de son propre mot de départ, jamais par tâche ; le « rien de plus » de l'amendement 29 point 7 valait avant le second tour de relecture, qui a retiré un tour de repos entier contre cette lecture. (b) **Le jeu trop long** est dit au journal au plus une fois par inscription, et une fois par fil qui finit un jeu après le retrait de son inscription. (c) **Les codes** : `Failed.code` porte le code rendu par la tâche, ou `task.priming_panicked` pour une panique ; `TaskError::PrimingFailed { code }` et `TaskError::PrimingPanicked` existent pour le journal et pour un module qui refuserait, l'ordonnanceur ne les rend jamais ; la liste fermée du §4 : `task.priming_table_full`, `task.priming_failed`, `task.priming_panicked`, `task.stopping`, sans `task.open_in_step` (point 2). (d) **Les sujets** : `task.priming.failed` peut suivre `task.priming.played` pour la même inscription (une faute après « jouée » : un fil ajouté ou attaché plus tard, le fil principal). (e) **Les accès au mot de départ** (point 4 (b)) : s'ajoutent le détachement d'un fil attaché, qui ôte la demande et remet le numéro à zéro avant de libérer la place, et la lecture du repos de (a). (f) **Le réglage** `task.priming.max_entries` : défaut 8, de 0 à 256, `reload(host)`, environ 120 octets par case sur une cible à 64 bits. (g) **Les essais tels qu'ils sont** : `no_priming_reads_nothing`, `a_frame_worker_with_a_request_reads_nothing_more_per_task` et `the_stop_clears_the_table_of_priming` sont des essais unitaires de `src/participant/worker.rs` ; `an_ordinary_task_allocates_nothing_after_priming` est dans `tests/priming_no_allocation.rs` et compte d'abord la première inscription ; les autres sont dans `tests/priming.rs`, avec `a_fault_on_the_main_thread_after_played_is_told`, `a_fault_on_a_worker_added_after_played_is_told`, `a_fault_on_the_first_thread_attached_to_a_threadless_host_is_told` et `after_the_stop_an_enlistment_is_awaited_nowhere` ; cinq modèles `loom` dans `src/priming_model.rs` : les trois nommés, plus `a_request_posed_while_one_is_taken_off_is_never_lost` et `a_fault_after_played_is_told_too`. (h) **Suite hors lot** : `ask_priming_in` pose la demande par une boucle de comparaison-échange, faute de `fetch_or` au trait des atomiques (`src/atomics.rs`, hors du lot) ; chemin froid (une inscription, une case illisible), aucun coût en jeu : à reprendre par le premier lot qui touche `src/atomics.rs` | §3.11, §4, §5, §9, §12, §14 |
| 28 | (`frame.md` amendement 21 points 12 (c) et 41 (g) ; **précise** le §4) `BlockOutput::room(&self) -> usize` entre au §4 : les octets que tiennent ses cases, chacune seule sur sa ligne de cache ; son propriétaire s'en sert pour compter sa mémoire, au lieu de recopier la forme d'un type privé. **Coût** : aucun par pas (lu quand les cases changent). Lot : `frame-L4`, par exception sur `crates/t3dd_tasks/src/output.rs`. Essai : `its_room_follows_its_cases` | §4 |
| 29 | (corrections du second tour de relecture de `core-L6`, hors de la crate des modules ; **précise** l'amendement 30 points 4, 6 et 17 et le §3.7) (a) **`GraphCompiler` ne garde plus rien de l'ordonnanceur en vie** : c'est une poignée `Copy` qui tient le nombre de places des participants et l'horloge, deux valeurs fixées au démarrage ; le point 4 de l'amendement 30 le dit, et le point 17 ne renvoie plus à lui pour `SchedulerControl`, qui tient bien l'état partagé. (b) **Les fils dédiés** : le compte des fils et la prise de leur place se font sous le même verrou de la liste des fils, si bien que deux ouvertures simultanées ne dépassent jamais `task.max_dedicated_threads` ; après l'arrêt, l'ouverture d'un fil est refusée par `task.stopping`, comme celle d'une voie ou d'une minuterie. Essais : `a_dedicated_place_is_refused_past_its_bound_where_it_is_taken`, `task_opener_opens_like_the_scheduler`. (c) **La vidange de l'arrêt** : une tâche en boîte jetée par l'arrêt finit comme une tâche refusée : sa place est terminée, sa poignée la lit finie, et le participant qui l'attend est réveillé. Essai : `a_boxed_task_dropped_at_the_stop_ends_and_wakes_its_waiter`. **Coût** : aucun sur le chemin d'une image (le verrou de la liste des fils n'est pris qu'à l'ouverture d'un fil, hors image). Lot : `core-L6` | §3.7, §4, amendement 30 points 4, 6 et 17 |
| 30 | (défaut du moteur, trouvé le 2026-11-30 par l'échec d'un essai sous charge : `authority_switch_never_loses_the_track` de `t3dd_frame`, 1 passage sur 399 avec toutes les options ; enquête du lot `frame-piste-reprise`) **Un graphe retiré est toujours libéré.** **Le défaut** : la tâche de service qui libère les anciens graphes (`task.graph.retire`, ici « la tâche de libération ») sort un graphe retiré de la liste de retraits pour vérifier que chaque participant a nettoyé sa copie ; un participant qui se repose juste à ce moment annonce sa copie nettoyée, lit la liste vide et ne redemande pas de tâche ; la tâche remet le graphe dans la liste, ne voit plus personne en retard et finit sans rien relancer. Tout le monde est prêt et plus aucune tâche de libération ne vient : le graphe n'est jamais libéré, et ce qu'il tient reste lié. Ce que l'on voit : le monde d'une piste reste lié à son ancien graphe, son changement de mode d'autorité est refusé à chaque essai, et la piste ne joue plus un seul pas, jusqu'à ce qu'un autre graphe soit installé ailleurs. **La règle** : (a) la tâche de libération qui remet un graphe dans la liste relit les annonces des participants ; si plus aucun participant occupé n'est en retard sur la dernière installation, lue après la barrière de (b), elle refait un tour au lieu de finir : ce tour libère le graphe remis, ou trouve un participant en retard, le réveille et finit ; il n'attend jamais, et ne revient qu'autant de fois que des installations arrivent pendant la tâche. (b) Le repos d'un participant dont l'annonce bouge et la tâche de libération se voient l'un l'autre : le repos écrit son annonce, la tâche remet le graphe dans la liste, puis chacun lit ce que l'autre a écrit (le repos : la liste, puis le drapeau « postée » ; la tâche : les annonces), avec une barrière forte entre son écriture et sa lecture (`A::fence(Ordering::SeqCst)` des deux côtés, sur `crate::atomics`) ; la tâche efface aussi son drapeau « postée » par un échange (`swap(false, AcqRel)`), jamais par une simple écriture : elle voit ainsi tout ce qu'ont écrit, avant leur propre échange, ceux qui l'ont postée ou l'ont trouvée déjà postée (l'installation qui vient de ranger un graphe, un repos qui annonce) ; avec une simple écriture, elle pouvait ne pas voir le graphe qu'une installation venait de ranger et finir ; au moins l'un des deux voit donc l'autre, sur toute machine (DEC-148), ce que des ordres plus faibles ne garantissent pas. (c) Rien de cela n'entre dans une tâche, ni d'un pas ni d'une image : la barrière se paie au plus une fois par participant et par installation, à son premier repos après l'installation (ce repos peut tomber pendant une image, entre deux tâches), et dans la tâche de libération ; un participant qui se repose alors que son annonce ne bouge pas ne paie rien de plus qu'avant : la barrière est dans la branche où l'annonce bouge, la seule qui lit déjà la liste (l'auteur le compte, avant et après ; si la barrière ne peut pas s'éviter dans ce cas, la question revient par amendement avec ce compte). **Coût, avant** : rien, et un graphe perdu. **Après** : une barrière `SeqCst` par repos dont l'annonce bouge et par tour de la tâche de libération qui a remis un graphe, et un échange au lieu d'une écriture au début de chaque tâche ; un tour de plus de la tâche quand elle a remis un graphe et qu'à la relecture plus aucun participant n'est en retard. **Essais** : `a_rest_during_a_retirement_still_frees_the_graph` (par construction, avec le moyen d'arrêt d'essai que l'ordonnanceur a déjà, `hold_at_point` (`participant/worker.rs`), et un point neuf, réservé aux essais, posé dans la tâche entre la sortie et la remise du graphe ; un essai en ligne de `graph/table.rs`, puisqu'un essai du dossier `tests/` ne voit rien de ce qui n'existe qu'aux essais de la crate : la tâche arrêtée entre la sortie et la remise du graphe, un participant mis au repos, la tâche relâchée ; le graphe est libéré ; échoue sans (a)) ; critère de fin du lot, pas une valeur du moteur : l'essai `authority_switch_never_loses_the_track` passe 2 000 fois de suite avec toutes les options, sur une machine chargée comme lors de l'échec (charge relevée et écrite au compte rendu du lot). L'ordre mémoire se vérifie par le vérificateur de modèle déjà retenu, la preuve à la main faisant foi (point 37) (`loom` 0.7.3, dépendance d'essai seulement, §10), comme le sommeil (`wake_model`) et la fin d'un nœud (`graph/model.rs`) : le protocole de la libération s'écrit une seule fois sur `crate::atomics`, ses barrières par `A::fence(Ordering::SeqCst)` (le vérificateur explore les barrières `SeqCst`, et traite une lecture ou une écriture `SeqCst` comme une simple acquisition ou publication) ; le modèle `graph/model_retire.rs` joue la tâche, deux participants qui se reposent et une installation, la liste y étant un mot du modèle : `retire_after_rest_frees_the_graph` passe, et le même modèle est trouvé en faute sans la relecture de (a), sans la barrière de (b), puis avec une simple écriture du drapeau. Aucune dépendance neuve. Lot : `tasks-liberation-graphes` (`crates/t3dd_tasks/src/graph/table.rs` et ses essais en ligne ; le modèle neuf `crates/t3dd_tasks/src/graph/model_retire.rs` et sa déclaration dans `crates/t3dd_tasks/src/graph/mod.rs` ; exception sur `crates/t3dd_tasks/src/participant/worker.rs` et `crates/t3dd_tasks/src/participant/mod.rs`, pour la seule visibilité de `hold_at_point` dans la crate, sous `cfg(test)`), sur le chemin de la première fenêtre : l'hôte des modules remplace des graphes à chaque module allumé ou éteint | §3.7, §10, §12 (le lot est dans `docs/plan/P1-lots.md`, comme les autres lots d'amendement) |
| 31 | (conformité du point 30 : conforme après retouches, aucun bloquant) Ce qu'elle accorde, en place, au point 30 et au corps du design : (a) **la tâche de libération efface son drapeau « postée » par un échange**, jamais par une simple écriture : sinon elle pouvait ne pas voir le graphe qu'une installation venait de ranger, un cas que le point 30 ne couvrait pas ; (b) **l'ordre mémoire se vérifie par le vérificateur de modèle que le §10 retient déjà, la preuve à la main faisant foi (point 37)** : le point 30 disait à tort qu'il aurait fallu une dépendance neuve (une erreur de l'agent qui conduit le chantier, qui avait écrit le point) ; le protocole s'écrit sur `crate::atomics` et un modèle neuf, `graph/model_retire.rs`, le joue ; (c) l'essai par construction est un essai en ligne de `graph/table.rs`, avec un point d'arrêt réservé aux essais posé dans la tâche ; les fichiers du lot s'élargissent d'autant ; (d) le tour de plus est défini et borné : il n'attend jamais ; (e) le coût est dit juste : au plus une barrière par participant et par installation, qui peut tomber pendant une image entre deux tâches, jamais dans une tâche ; (f) les mots du design (« participant », `task.graph.retire`) ; (g) les §3.7, §10 et §12 disent la règle. Lot : `tasks-liberation-graphes` | point 30, §3.7, §10, §12 |
| 32 | (défaut trouvé le 2026-11-30 par l'auteur du lot `tasks-liberation-graphes` ; **précise** le point 30 et l'amendement 21 points 4 et 8) **Un graphe retiré est libéré même quand une file ou la réserve des tâches est pleine.** **Le défaut** : `task.graph.retire` était une tâche de la réserve postée sur l'étagère `Service`. Quand la réserve était pleine (`task.pool_full`), l'étagère pleine (`task.queue_full`) ou l'arrêt en cours, le post était refusé, le drapeau rebaissé, et rien ne réessayait. Si le refus tombait sur le repos du dernier participant en retard, tous étaient à jour et plus aucun repos ne bougeait : le graphe restait retiré jusqu'à une installation ailleurs, et la piste qui l'attendait restait figée. **La règle** : (a) la libération est un **jeton**, une troisième sous-forme de la forme réserve de `TaskRef` (`Token::Retire`, la sorte 3 des deux bits de sorte, sans champ), comme le pas d'un travail et le vidage d'une voie ; elle ne prend aucune place de la réserve, et `task.pool_full` ne la touche jamais. (b) Le jeton se pose par `post_background` sur l'étagère `Service`, puis le réveil de son étagère, comme avant : le départ du réveil est la place du participant qui se repose, ou le numéro de l'installation pour une installation. Refusé par l'étagère pleine, il va dans la liste des reprises de cette étagère (amendement 21 point 8), et la prise qui fait de la place l'y reprend. Une étagère pleine a du travail, donc sera vidée, et le protocole des reprises (modèle `job_resume_list_races_a_take`) ne laisse jamais un jeton dans la liste au-dessus d'une étagère vide. Le jeton refusé compte dans `task.overflowed`, son sujet et `jobs_overflowed` de l'état, comme ceux des travaux et des voies ; la description du sujet le dit (exception du point 34). (c) Chaque liste des reprises a une place de plus, prise au démarrage : `RETIREMENT_TOKENS` = 1, une constante de structure, car au plus un jeton de libération attend (point 33). (d) `run_found` a son bras, essayé après la réserve et les tâches de graphe. Il ouvre la même zone `task.run`, avec le texte `task.graph.retire`, et la même fenêtre de sonde que la tâche d'avant, puis joue la tâche de libération. (e) Pendant l'arrêt, un jeton posé reste sur l'étagère et disparaît avec elle ; le graphe disparaît avec la table, comme quand le post était refusé. Sans aucun participant occupé, le jeton attend le premier qui prend l'étagère, et ce tour libère tout. **Voies écartées** : (i) La dette portée par le participant refusé, qui réessaie à son repos suivant : elle ne garantit rien. Un worker s'endort juste après son repos et rien ne le réveille pour cela ; une installation refusée n'a pas de débiteur ; chaque repos lirait un mot de plus. (ii) Une dette commune, un mot atomique lu à chaque repos : elle laisse un trou même dans un ordre séquentiel, quand le dernier participant qui vide l'étagère s'est reposé avant que la dette soit écrite. La fermer coûte une lecture à chaque repos, plus une barrière et un réveil à chaque refus, et les réveils s'enchaînent tant que la réserve reste pleine. (iii) Une place réservée dans la réserve et sur l'étagère, prise une fois à la création : la tâche garde sa place de réserve pendant tout son tour alors qu'elle a déjà baissé le drapeau, plusieurs tâches peuvent tourner à la fois, et réserver une place sur une étagère demande un compte à chaque post de la bande. **Coût, avant** : un graphe perdu quand une file est pleine ; chaque post de libération prend une place de la réserve, que sa tâche rend ensuite (environ six opérations atomiques, dont deux `SeqCst`). **Après** : (1) le repos dont l'annonce ne bouge pas ne paie aucune instruction de plus (`at_rest` est inchangé) ; (2) un post de libération ne paie que l'étagère et le réveil ; refusé, il paie une écriture dans la liste, un ajout et une barrière ; (3) la prise sur l'étagère `Service` paie déjà la reprise (`take_resumed`), et rien de plus ; (4) une tâche de la réserve ou d'un graphe ne paie rien, car le bras du jeton est essayé en dernier ; un jeton d'un pas ou d'un vidage paie au plus une comparaison de plus à son décodage ; (5) au démarrage, une place de plus dans chacune des cinq listes. Aucun verrou, aucune allocation, rien dans une tâche d'un pas ni d'une image. **Essais** : `a_retirement_refused_by_a_full_shelf_still_frees_the_graph` et `a_retirement_on_a_full_reserve_still_frees_the_graph` (en ligne, `graph/table.rs`, le premier : l'étagère `Service` remplie jusqu'au refus `task.queue_full`, un participant qui se repose voit son jeton refusé, gardé dans la liste des reprises puis repris quand l'étagère se vide ; le graphe est libéré et `task.overflowed` compte un refus ; faute posée : le post d'avant, refusé et le drapeau rebaissé, qui ne libère jamais le graphe ; le second : la réserve des tâches remplie jusqu'au refus `task.pool_full`, le jeton va droit sur l'étagère, rien n'est compté, et le graphe est libéré ; faute posée : la libération postée comme une tâche de la réserve, refusée, qui ne libère jamais le graphe) ; `a_token_is_never_a_slot_of_the_reserve` (`queue/task_ref.rs`, existant) reçoit `Token::Retire`. **Lot** : `tasks-liberation-graphes`, fichiers au point 34. Remplacer « Le jeton d'un pas ou d'un vidage n'est pas une tâche de la réserve » par « Le jeton d'un pas, d'un vidage ou de la libération des graphes retirés n'est pas une tâche de la réserve ». Remplacer « deux sous-formes de la forme » par « trois sous-formes de la forme ». Remplacer « une voie et sa génération) » par « une voie et sa génération ; la libération des graphes retirés, sans champ, amendement 31 point 32) ». Remplacer « places de commande + places en pas + `task.max_lanes` » par « places de commande + places en pas + `task.max_lanes` + 1, pour le seul jeton de libération des graphes retirés qui peut attendre (amendement 31 point 32) ». Remplacer « le vidage d'une voie, la reprise après l'énergie et celle d'une voie arrêtée » par « le vidage d'une voie, la reprise après l'énergie, celle d'une voie arrêtée et la libération des graphes retirés (amendement 31 point 32) » | point 30, amendement 21 points 4 et 8, §3.5, §3.6, §3.7 |
| 33 | (**précise** le point 30 (b) et le point 31 (a) ; nécessaire au point 32) **La tâche de libération baisse son drapeau une seule fois, à son début, et rien d'autre ne le baisse.** **Le défaut** : (i) le code du lot baisse le drapeau à chaque tour de la tâche, alors que le point 30 compte un échange au début de chaque tâche. Pendant un tour de plus d'une tâche qui tourne, un second jeton peut être posté alors que le premier attend encore, puis un troisième : rien ne borne les jetons en attente, et la liste des reprises, dont les places sont comptées, déborderait. (ii) Au refus, `post_retirement` rebaissait le drapeau par une simple écriture (`store(false, Release)`), ce que le point 31 (a) interdit. Un repos ou une installation dont l'échange a lu le drapeau levé, entre le lever et le refus, ne poste rien et compte sur une tâche qui ne viendra pas. L'écriture simple casse aussi la chaîne des échanges : aucune tâche plus tardive n'acquiert ce qu'il avait écrit, ni le graphe rangé, ni l'annonce. C'est un second entrelacement, distinct du trou : il perd un graphe même quand des participants sont encore en retard. **La règle** : `lower_posted` est appelé une fois par tâche, avant son premier tour, donc avant sa première lecture des annonces et de la liste ; chaque tour garde l'ordre remise, `A::fence(Ordering::SeqCst)`, relecture (`round_again`), qui couvre seul le repos qui trouve la liste vide ; le modèle joue une seconde tâche pendant un tour de plus de la première (amendement 31 point 38). Les tours suivants ne touchent pas au drapeau, et `post_retirement` n'a plus de branche de refus (point 32). **Preuve de la borne** : (1) un jeton n'est posté que par l'échange qui fait passer le drapeau de baissé à levé ; (2) le drapeau ne repasse à baissé que par l'échange du début d'une tâche, et une tâche ne commence qu'une fois son jeton pris ; (3) entre deux postes, l'ordre des écritures du drapeau contient donc un passage à baissé, c'est-à-dire un jeton pris ; (4) après n postes, au moins n − 1 jetons sont pris, et au plus un attend : sur l'étagère, dans la liste, ou entre les mains d'une reprise. **Rien d'autre ne change** : un tour suivant n'a rien à acquérir. Un échange qui lève le drapeau après le début de la tâche poste son propre jeton, et la tâche de ce jeton acquiert ce qu'il a écrit ; un échange qui trouve le drapeau levé compte sur ce jeton-là. Les règles (a) et (b) du point 30 tiennent telles quelles : un repos qui trouve la liste vide pendant un tour est vu par la relecture d'après la barrière de ce tour ; un repos qui trouve le drapeau levé compte sur le jeton qui attend, dont la tâche acquiert, en baissant le drapeau, ce qu'il a écrit. **Voie écartée** : garder un échange par tour et donner à la liste autant de places que de participants, plus une. Cette borne n'existe pas, car un même tour revient autant de fois que des installations arrivent, et chaque tour paierait un échange pour rien. **Coût, avant** : un échange par tour de la tâche. **Après** : un échange par tâche. **Essais** : le jeu de `graph/model_retire.rs` compte les jetons en attente et vérifie, à chaque post, qu'aucun autre n'attend (message `two tasks of retirement wait at once`) ; `retire_after_rest_frees_the_graph` passe ; `retire_lowered_at_every_turn_is_found` (le drapeau baissé à chaque tour) est trouvé en faute avec ce message. Aucun jeu neuf qui passe : il rejouerait la même exploration. **Lot** : `tasks-liberation-graphes`. Remplacer « et la tâche efface son drapeau par un échange (amendement 31 point 30) » par « et la tâche efface son drapeau par un échange, une seule fois, à son début ; elle est postée comme un jeton, jamais refusé, qu'une étagère pleine garde dans sa liste des reprises (amendement 31 points 30, points 32 et 33) » | point 30, point 31, §3.7 |
| 34 | (**précise** le point 31 (c) et (f) et le §12) **Les noms et les fichiers du lot.** **Noms accordés**, internes à la crate, donc hors du §4, qui ne dit que l'interface publique : (a) les fonctions du protocole sur `crate::atomics` : `announce`, `rest_posts`, `raise_posted`, `lower_posted` et `round_again` ; (b) le point d'arrêt réservé aux essais `hold_put_back` / `held_put_back`, champs de la table sous `cfg(test)` ; (c) les jeux trouvés en faute `retire_without_a_second_look_is_found`, `retire_without_fences_is_found`, `retire_with_a_plain_write_of_the_flag_is_found` et le neuf `retire_lowered_at_every_turn_is_found` ; (d) les noms neufs `Token::Retire`, `TOKEN_RETIRE`, `RETIREMENT_TOKENS` et `run_retirement`. Rien n'est à renommer. **Retirés** (code mort, DEC-131) : le `TaskKind` statique de la libération et sa fonction `retire`. **Écart accordé** : `until` devient visible aux essais de la crate avec `hold_at_point`, sur la même ligne et sous `cfg(test)`, par la même exception que le point 30. **Fichiers** : le lot garde `graph/table.rs`, `graph/model_retire.rs` et `graph/mod.rs`, plus, sous `cfg(test)`, `participant/worker.rs` et `participant/mod.rs`. Hors `cfg(test)`, une exception écrite ici, pour se brancher et pour cela seulement : (1) `queue/task_ref.rs`, pour la constante, la variante, son codage, son décodage, et son entrée dans l'essai existant ; (2) `participant/worker.rs`, pour le bras `Token::Retire` de `run_found`, trois lignes ; (3) `job.rs`, pour la constante et la taille passée à `Resumes::new` ; (4) `commands/declared.rs`, pour la seule phrase qui décrit le sujet `task.overflowed`, qui cite aussi la libération des graphes retirés. Rien dans `participant/post.rs`, `rest.rs`, `sleep.rs` ni `fixed.rs`. **Lot** : `tasks-liberation-graphes`. Remplacer « (`a_rest_during_a_retirement_still_frees_the_graph`, modèle `retire_after_rest_frees_the_graph`, amendement 31 point 30) » par « (`a_rest_during_a_retirement_still_frees_the_graph`, `a_retirement_refused_by_a_full_shelf_still_frees_the_graph` et `a_retirement_on_a_full_reserve_still_frees_the_graph` ; modèle `retire_after_rest_frees_the_graph`, qui compte aussi les jetons en attente ; trouvés en faute : `retire_without_a_second_look_is_found`, `retire_without_fences_is_found`, `retire_with_a_plain_write_of_the_flag_is_found` et `retire_lowered_at_every_turn_is_found` ; amendement 31 points 30, points 32 et 33) » | point 31, §12 |
| 35 | (conformité des points 32 à 34 : un écart majeur, six mineurs, aucun bloquant ; le mécanisme est prouvé de nouveau sur le code : un jeton refusé est toujours repris, baisser le drapeau une seule fois ne rouvre pas le défaut du point 30, au plus un jeton attend, la sorte du jeton est libre, les coûts annoncés tiennent) Ce qu'elle accorde, en place : (a) les deux essais neufs du point 32 sont dits au design, avec ce qu'ils prouvent et leur faute posée ; (b) le bras de la libération ne construit pas de contexte de tâche (amendement 21 point 4) ; (c) **le jeton refusé compte dans `task.overflowed`**, et la description de ce sujet le dit : `crates/t3dd_tasks/src/commands/declared.rs` s'ajoute aux fichiers du lot pour cette seule phrase ; (d) un jeton d'un pas ou d'un vidage paie au plus une comparaison de plus à son décodage ; (e) le point 33 dit sa preuve sans renvoyer à des cas qui ne sont pas au design. Lot : `tasks-liberation-graphes` | points 30 à 34, amendement 21 points 4 et 8 |
| 36 | (relecture du lot `tasks-liberation-graphes`, constat N1, un défaut d'avant le lot ; **précise** le §3.7 et le point 30) **Une place reprise ne tient jamais la dernière référence d'un graphe.** **Le défaut** : à son départ, un participant annonce `u64::MAX` (`at_rest` avec `all`), et rien ne remet cette annonce quand un autre participant prend la place. Le nouveau venu travaille avant son premier repos : un worker cherche du travail d'abord, et un fil attaché fait de même dans `pump`. Il peut garder dans sa copie un graphe X. Si X est ensuite remplacé, la tâche de libération lit `u64::MAX` pour cette place et libère X. Le nouveau venu tient alors la dernière référence, et la lâche à son repos, peut-être pendant une image entre deux tâches. Le §3.7 dit que cela n'arrive jamais. **La règle** : (a) celui qui prend une place écrit dans son annonce la dernière installation, `install_epoch` lu en Acquire, par une écriture Release (`GraphRuntime::place_taken`). (b) Cette écriture vient après avoir vu la place libre, et avant la première lecture d'un graphe par le nouveau venu. Pour un worker, c'est dans la fermeture de `take_place`, avant l'écriture de l'occupant, sur le fil qui le lance : le lancement du fil ordonne tout ce qui suit. Pour un fil attaché, c'est juste après l'échange qui lui donne la place. (c) Aucune barrière n'est nécessaire. **Preuve que la tâche ne libère jamais ce que tient le nouveau venu W** : (1) W ne garde X qu'après l'avoir lu sous un emprunt partagé de la cellule, rendu par une écriture Release ; (2) l'installation qui remplace X prend la cellule par un échange Acquire, qui lit ce rendu ou une écriture plus tardive, donc elle vient après la lecture de W ; (3) cette installation fait ensuite `retire`, dont l'ajout à `install_epoch` donne à X son numéro e, et range X ; une tâche postée par elle, ou dont la baisse du drapeau suit son échange, vient après elle, par l'étagère ou par la suite d'échanges du drapeau ; une tâche qui tournait déjà peut lire les annonces au début d'un tour sans avoir vu l'installation, mais le participant qui la joue est occupé et compté, et son annonce, écrite à un repos ou à une prise d'avant la tâche, vaut moins que e, sauf si ce repos ou cette prise a lu l'ajout de l'installation, et alors la tâche voit aussi l'occupant et l'annonce de W : X reste donc dans la liste à chacun de ses tours ; pour une tâche qui vient après l'installation : (4) la tâche voit donc l'occupant et l'annonce écrits par W avant sa lecture : elle lit e0, ou une annonce plus tardive de W, faite après que son repos a vidé X ; (5) e0 est plus petit que e, car la lecture d'`install_epoch` par W vient avant l'ajout de l'installation ; (6) donc X n'est pas libéré tant que W ne s'est pas reposé. Dans l'autre sens, un graphe de numéro au plus e0 a quitté sa cellule avant l'ajout que W a lu : W ne peut pas le lire, et la tâche peut le libérer sans attendre W. **Preuve que la libération ne bloque pas** : W, en retard pour un graphe plus récent que e0, est compté une fois en retard. La tâche le réveille et finit, sans tour de plus et sans attente. Un worker passe par `at_rest` avant de se rendormir ; son annonce bouge et il poste. Un fil attaché se repose à son prochain lancement, `pump` ou attente, comme tout participant attaché en retard, ce qui est inchangé. Son annonce ne fait que monter tant qu'il occupe la place, donc un seul repos suffit. Une place jamais servie annonçait 0 et faisait attendre tous les graphes ; elle n'en fait plus attendre aucun d'avant sa prise. **Le défaut du point 30 ne revient pas** : la prise n'est pas un repos. Elle ne poste rien et ne touche pas au drapeau. Le premier repos de W est un repos dont l'annonce bouge, sous les barrières des points 30 et 31. Si la tâche lit e0 à sa relecture et y voit W à jour, le tour suivant ne libère que des graphes de numéro au plus e0, que W ne peut pas tenir. **Voie écartée** : remettre l'annonce à 0. C'est juste, mais W serait vu en retard pour tous les graphes déjà retirés : un réveil et une attente pour rien. **Coût, avant** : rien, et une libération possible sur un participant. **Après** : une lecture Acquire et une écriture Release par prise de place. Rien au repos, rien dans une tâche, aucun verrou, aucune allocation. **Essais** : (1) `a_place_taken_again_never_holds_the_last_reference`, en ligne de `graph/table.rs`, sur `threadless`, deux fils attachés C et W qui se passent la main par une barrière de `std`, sans délai ; ce qu'il vérifie : après la tâche, le graphe X n'est pas libéré ; une fois W reposé, il l'est ; faute posée : sans `place_taken`, la liste est vide alors que W tient encore X. (2) Le jeu du modèle `retire_never_frees_what_a_place_taken_holds`, dans `graph/model_retire.rs`, et sa faute `retire_with_a_place_taken_without_its_announcement_is_found`. Le jeu, sans barrière : W prend la place (`place_taken`, puis l'occupant), emprunte la cellule avec les ordres de `atomic_refcell` et garde le numéro du graphe qu'il y lit ; le fil principal tente une fois de prendre la cellule, remplace le graphe 1 par le graphe 2, fait l'ajout de `retire`, puis joue le premier tour de la tâche ; il vérifie qu'aucun graphe que W garde n'est libéré (message `a participant holds the last reference of a body freed`) ; la faute retire `place_taken` et est trouvée dès que W emprunte avant l'installation. **Lot** : `tasks-liberation-graphes`. Exception hors `cfg(test)` : `participant/worker.rs`, une ligne dans la fermeture de `take_place` ; `participant/attached.rs`, une ligne après l'échange qui prend la place. Remplacer « qu'il a vidé de son cache les entrées dont la version est dépassée. » par « qu'il a vidé de son cache les entrées dont la version est dépassée ; celui qui prend une place y écrit d'abord la dernière installation, avant de lire un graphe, et ne tient donc jamais un graphe que la tâche croit libre (amendement 31 point 36). » | point 30, §3.7, §12 |
| 37 | (relecture du lot `tasks-liberation-graphes`, constat N3 ; **précise** le §10 et le point 31 (b)) **Ce qui fait foi pour un protocole qui tient par des barrières.** Le source de `loom` 0.7.3 (`rt/thread.rs`, `seq_cst_fence`) joint à chaque barrière `SeqCst` toute la causalité des barrières qui la précèdent. C'est plus fort que la règle de C++20, que Rust suit. Un modèle qui passe ne prouve donc pas, à lui seul, un protocole qui repose sur ses barrières. **La règle** : pour un tel protocole, ce qui fait foi est la preuve écrite à la main avec les seules règles du langage : l'ordre total des barrières, la lecture-modification-écriture qui lit l'écriture précédente, et la suite de publication. Elle est écrite au design ou au compte rendu du lot. Le modèle garde deux usages. D'abord, ce qu'il prouve sans s'appuyer sur la force de ses barrières : les échanges, les comptes, la borne des jetons, le tour de plus. Ensuite, la recherche des fautes : il ne permet que des entrelacements que le langage permet aussi, donc une faute qu'il trouve est une faute réelle, et chaque règle retirée doit y être trouvée en faute. **Coût** : aucun. **Lot** : aucun code ; le compte rendu de `tasks-liberation-graphes` reprend la preuve du relecteur. Remplacer « de la libération des anciens graphes ; §12) » par « de la libération des anciens graphes ; §12). Ce vérificateur rend une barrière `SeqCst` plus forte que la règle du langage : pour un protocole qui tient par ses barrières, la preuve à la main, écrite avec les seules règles de C++20, fait foi, et le modèle garde ce qu'il prouve sans cette force, et la recherche des fautes, qui sont toujours réelles (amendement 31 point 37) » | §10, point 31 |
| 38 | (relecture du lot `tasks-liberation-graphes`, constat N2 et dernière section ; **précise** les points 33 et 34) **Le modèle joue deux tâches à la fois, et le point 33 dit ses deux conditions.** **Le jeu qui passe**, `retire_after_rest_frees_the_graph`, garde ses quatre fils. Le fil du repos 1, après son repos, tente une fois de prendre un jeton en attente : un `compare_exchange` du compte de 1 à 0. S'il en prend un, il joue sa tâche. La seconde tâche peut ainsi tourner pendant un tour de plus de la première, avec le drapeau encore levé par le repos 0 : c'est le cas B du relecteur. Il n'y a pas de fil de plus, et une seule tentative, donc l'exploration reste bornée par le vérificateur déjà réglé. Le reste ne change pas : la fin du jeu fait reposer les participants en retard et joue les jetons restants. Le jeu vérifie la libération et la borne d'un jeton en attente. **Les jeux en faute** partagent ce même jeu, avec leur seule règle changée. `retire_lowered_at_every_turn_is_found` reste trouvé à son post en trop, et les trois autres gardent leur message : la borne ne dépend que des échanges, et la prise du fil 1 ne la touche pas. **Les deux conditions**, déjà vraies dans le code et à garder : (1) l'unique baisse du drapeau vient avant la première lecture des annonces et de la liste. Un repos qui l'a trouvé levé par le jeton de la tâche elle-même compte sur cette baisse, qui doit venir après lui dans l'ordre du drapeau. (2) Chaque tour garde l'ordre remise, barrière forte, relecture (`round_again`). C'est elle seule, pas le drapeau, qui couvre le repos qui trouve la liste vide. **Coût** : aucun dans le moteur ; un peu plus de temps d'exploration, sans fil de plus. **Lot** : `tasks-liberation-graphes`. Remplacer « `lower_posted` est appelé une fois par tâche, avant son premier tour. » par « `lower_posted` est appelé une fois par tâche, avant son premier tour, donc avant sa première lecture des annonces et de la liste ; chaque tour garde l'ordre remise, `A::fence(Ordering::SeqCst)`, relecture (`round_again`), qui couvre seul le repos qui trouve la liste vide ; le modèle joue une seconde tâche pendant un tour de plus de la première (amendement 31 point 38). » Remplacer « points 32 et 33) ; compte inchangé sur 1 000 frames sans installation » par « points 32 et 33 ; `a_place_taken_again_never_holds_the_last_reference` et le modèle `retire_never_frees_what_a_place_taken_holds`, trouvé en faute sans l'annonce de la prise, amendement 31 point 36) ; compte inchangé sur 1 000 frames sans installation » | point 33, point 34, §12 |
| 39 | (conformité des points 36 à 38 : un écart majeur, trois mineurs, aucun bloquant ; la règle du point 36 est refaite sur le code et tient sans barrière, sur les deux chemins, pour un worker comme pour un fil attaché ; écrire la dernière installation et non zéro est juste, aucun blocage, le défaut du point 30 ne revient pas) Ce qu'elle accorde, en place : (a) **la preuve du point 36 dit le cas d'une tâche de libération déjà en cours**, qui lit les annonces au début d'un tour sans avoir vu l'installation : le participant qui joue cette tâche est lui-même compté, et son annonce date d'avant la tâche ; (b) les points 30 et 31 ne disent plus que l'ordre mémoire se prouve par le vérificateur (point 37) ; (c) le jeu du modèle du point 36 est dit au design : il joue la tâche après l'installation, sur le fil principal, ou donne sa propre place, avec son annonce, au fil qui la joue. Rien ne change dans le code du moteur. Lot : `tasks-liberation-graphes` | points 30, 31, 36, 37 |
| 40 | (relecture du lot `tasks-liberation-graphes` : le commit `ea73c1f7` fait ce que le design ne disait pas ; **précise** le point 30 et le point 33) **L'installation qui range un graphe lève le drapeau sans relire la liste.** **Ce que fait le code** : `retire` ajoute à `install_epoch`, range son corps dans la liste, puis appelle `raise_posted` avec une condition toujours vraie ; avant, il relisait la liste (`!retired.is_empty()`) et ne levait le drapeau que si elle n'était pas vide. **Pourquoi c'est juste**, en petits nombres : soit I l'installation qui range le corps du graphe e. (1) Si l'échange de I trouve le drapeau baissé, I poste un jeton ; la tâche de ce jeton commence après le poste (l'étagère ordonne le poste et la prise), donc après le rangement, que I a fait avant dans son fil : elle trouve le corps e dans la liste, ou une tâche d'avant l'en a sorti pour le libérer ou le remettre, et cette tâche-là refait sa relecture (point 30 (a)). (2) Si l'échange trouve le drapeau levé, un jeton attend ou sa tâche n'a pas encore baissé le drapeau ; l'unique baisse de cette tâche est un échange qui vient après celui de I dans l'ordre du drapeau (le point 33 : rien d'autre ne le baisse), et elle acquiert donc ce que I a écrit avant son échange, le corps rangé : sa première lecture de la liste le voit. (3) La seule différence avec l'ancien code est le cas où la liste paraissait vide à la relecture : une tâche avait déjà sorti le corps e. L'ancien code ne levait rien et comptait sur cette tâche ; le nouveau lève le drapeau, et, s'il le trouve baissé, poste un jeton de plus, dont la tâche trouve au pire la liste vide et finit. Lever plus souvent ne perd rien : un jeton n'est posté que par l'échange qui fait passer le drapeau de baissé à levé, si bien que la borne du point 33 (au plus un jeton en attente) ne dépend pas de la condition. Aucun contre-exemple : chaque poste de l'ancien code est aussi un poste du nouveau (l'ancien posait la même condition plus une). **Coût, avant** : deux lectures atomiques de la liste (sa tête et sa queue) à chaque installation qui remplace un graphe, pour une réponse presque toujours vraie. **Après** : aucune ; dans le seul cas de la course, une tâche de libération de plus, hors de toute image. Aucun verrou, aucune allocation. **Essais** : aucun neuf ; les jeux de `graph/model_retire.rs` et les essais en ligne de `graph/table.rs` couvrent ce chemin tels quels. Remplacer « et la tâche efface son drapeau par un échange, une seule fois, à son début ; » par « l'installation qui range un graphe lève le drapeau sans relire la liste (amendement 31 point 40), et la tâche efface son drapeau par un échange, une seule fois, à son début ; ». Lot : `tasks-liberation-graphes` | points 30, 33, §3.7 |
| 41 | (conformité finale du lot `tasks-liberation-graphes`, lue sur `c3f46b3f` et vérifiée sur `7bb7425d` : le code juste fait trois choses que ni le design ni la ligne du plan ne nomment ; **accorde** le design au code, aucune règle neuve ; **précise** les points 32 (d), 34 et 36) (a) **Une seule écriture de la zone d'une tâche et de sa fenêtre de sonde.** La fonction `in_task_zone(name, run)` de `participant/worker.rs`, générique et mise en ligne (`#[inline]`, ni appel par pointeur ni allocation ; `run` reste sur la pile), ouvre la zone `task.run` avec le nom pour texte (rien sans instrumentation), ouvre la fenêtre de la sonde d'allocation nommée d'après lui, joue `run`, puis referme l'une et l'autre ; `run_pooled` (tâches de la réserve) et `run_retirement` (`graph/table.rs`, la tâche du jeton de libération) passent tous deux par elle. C'est l'écriture unique de « la même zone `task.run` et la même fenêtre de sonde que la tâche d'avant » que le point 32 (d) exige. Elle est exportée par `participant/mod.rs` (`pub(crate) use worker::{in_task_zone, run_pooled}`), qui retire l'export de `post` (la tâche fixe de libération n'existe plus, point 34 : code mort, DEC-131) et, sous `cfg(test)` seulement, exporte `hold_at_point` et `until` (l'écart déjà accordé au point 34). **Admis** : le point 34 (2) limitait `participant/worker.rs`, hors `cfg(test)`, au bras `Token::Retire` de `run_found`, « pour se brancher et pour cela seulement » ; cette mise en commun en fait partie, puisque le bras ne tient la promesse du point 32 (d) que par elle, et `run_pooled` ne change pas de comportement. (b) **L'arène n'est prêtée qu'aux tâches qui la lisent.** Dans `run_found`, `arena.lend()` ne se fait plus une fois avant le choix du jeton : il se fait dans les seuls bras `Token::Job` et `Token::Lane` ; le bras `Token::Retire` n'en prend pas, la tâche de libération ne lit aucune arène. Les branches de la réserve et des tâches de graphe prêtent comme avant. Rien ne coûte de plus ; un prêt inutile en moins par jeton de libération. (c) **Un nom de plus au point 34 (a)**, à côté de `GraphRuntime::place_taken` du point 36 : `announce_taken`, fonction du protocole sur `crate::atomics` (`graph/table.rs`), par laquelle un nouveau venu annonce la dernière installation avant d'emprunter une case ; employée aussi par le modèle `graph/model_retire.rs`. Interne à la crate, hors du §4. **Essais** : aucun neuf ; ceux du lot couvrent ces chemins tels quels. Lot : `tasks-liberation-graphes` | points 32 (d), 34, 36 |

**Amendement 32 (2026-11-30, validé par DEC-233 après sa conformité)** : ce que la conformité du lot `P1-tasks-ecarts-controle` (constat M2, sur la tête `a6730edc` ; code relu par l'architecte sur la tête `df9256ad` de la branche du lot : `participant/caller.rs`, `attached.rs`, `worker.rs`, `scheduler.rs`, `error.rs`) a trouvé : deux comportements justes du code que le design ne disait pas. Ils durcissent un refus, ils ne retirent aucune promesse. Accordé en place au §3.10 (les deux lignes « une tâche » et « un worker hors d'une tâche »), au §4 (le commentaire d'`attach_current_thread`) et à l'amendement 6 point 14. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (M2 (a) ; **précise** le §3.10) **`attach_current_thread` est refusé tout de suite, avant toute prise et quel que soit le rôle** (`Conductor`, `Main`, `Participant`), depuis une tâche (`task.wait_inside_task`) ou depuis un worker hors d'une tâche (`task.wait_on_worker`). **Pourquoi c'est juste** : une attache ne sert qu'à attendre ou à pomper ; faite depuis une tâche, elle ouvrirait l'attente que l'EX-9 refuse, ou, pour le conducteur, immobiliserait un worker pour toute une boucle d'images (`TSK-F5`). C'est aussi par elle que passe tout le refus sur un worker : une attache n'est pas `Send` et ne quitte pas son fil, si bien qu'un worker n'en tient jamais une. Un fil dédié (`spawn_dedicated`) ne porte aucune marque et garde le droit de s'attacher, comme avant. Coût : la lecture de la marque du fil, à l'attache seulement (froid). | §3.10, §4 |
| 2 | (M2 (b) ; **remplace** « sans objet : un worker n'appelle jamais `wait` ») **`task.wait_on_worker` a un cas réel, et un seul** : le récepteur du conseil de performance (`set_perf_hint`), du code de l'application que le worker de service au repos appelle hors d'une tâche, seulement quand un conseil l'attend ; une attente ou une attache qu'il demande est refusée par ce code. Partout ailleurs, le code de l'application qu'un worker joue est une tâche, et le refus est `task.wait_inside_task`. | §3.10 |
| 3 | (M1 de la même conformité ; **précise** le §3.10 et l'amendement 31 point 3 (b), **sans rien retirer** de l'EX-9) **Toute tâche est refusée, quel que soit le fil qui la joue** : sur un fil attaché, un rappel de minuteur que le gardien du temps y joue et une tâche d'amorçage qu'il joue à son attache ou à l'entrée de `wait_for` et de `pump` sont des tâches ; une attente ou une attache qu'elles demandent à une autre attache du même fil rend `task.wait_inside_task`, comme sur un worker. Le code de la branche le tient (un compte local au fil autour de ces deux seules sortes, aucune écriture sur le chemin d'une tâche qu'une place marque, rien sur un worker) ; essais à garder au lot : un rappel de minuteur sur le gardien attaché, une tâche d'amorçage jouée à l'attache, chacun demandant une attente à une seconde attache. **Et la marque d'une tâche qui tourne est retirée même quand la tâche panique** (un garde qui la retire en se lâchant) : une attente demandée ensuite hors de toute tâche est servie, jamais refusée à tort (EX-9 : une erreur identifiable, pas une erreur fausse). | §3.10, §12 |
| 4 | (M2 ; **précise** l'amendement 6 point 14, accordé en place) Les codes que `participant/error.rs` déclare comptent `task.wait_inside_task`, déjà dans la liste fermée du §4 ; le manuel (`docs/manual/scheduler.md`) dit les deux refus de l'attache. | amendement 6, §4 |

**Amendement 33 (2026-11-30, validé par DEC-233 et DEC-270 après sa conformité)** : ce que la réponse du mainteneur à la question 11 de `commandes.md` (DEC-270 : **là où garder de quoi revenir coûte peu, le moteur le garde**) et la règle de `commandes.md` amendement 43 (points 60, 62, 67, 69, 73 : toute commande qui retire ou remplace est marquée et déclare son retour) demandent aux commandes `task.*` ; avec la troisième conformité de ces amendements (M2). La table du §9 n'a pas de colonne « Destructrice ? » : ce point la tient, commande par commande. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**remplace** dans la ligne `task.counter.clear` du §9 « compteurs remis à zéro » et « remet les compteurs de base à zéro ») **`task.counter.clear` pose une base au lieu de remettre à zéro : plus rien n'est perdu.** Chaque participant garde, à côté de ses compteurs (§3.17), une **base** de la même forme, réservée à sa naissance ; `task.counter.clear` copie les compteurs courants dans la base (une copie par participant, dans une tâche de service, hors de la frame) et rend ces valeurs ; `task.worker.list` et `task.status` montrent les compteurs **depuis la base** (une soustraction par compteur, à la lecture, hors de la frame) ; `task.worker.list {since_start: true}` montre les totaux depuis le démarrage. Les compteurs eux-mêmes ne sont jamais remis à zéro : **le chemin chaud qui les avance ne change pas** (aucune lecture, aucune écriture de plus par tâche) ; aucune allocation (la base est réservée avec le participant). La commande n'est plus destructrice : rien n'est retiré ; une seconde base efface la première, qui n'était qu'un point de lecture (le résultat de chaque appel rend la base qu'il remplace). Le défaut de lecture d'une commande qui suit change : « depuis la base », c'est-à-dire ce que rendait la remise à zéro ; aucune promesse n'est retirée. **Essais** : `counter_clear_keeps_totals_since_start`, `counter_clear_reads_since_the_base`, `counter_increment_path_unchanged` (le nombre d'opérations atomiques par tâche, compté par la sonde de l'essai, est le même avec et sans base), `counter_clear_allocates_nothing` | §3.17, §9 |
| 2 | **Les autres commandes `control` de ce design** : `task.topology.reread` relit la machine et pousse les faits qui ont changé : elle remplace une lecture ancienne par la lecture vraie, rien de ce qu'une personne a fait ; elle n'est pas destructrice (un fait relu n'est pas un état qu'on garde ; `task.topology.plan` montre d'avance ce qu'une topologie donnerait) ; `task.system.resume` relance un système suspendu après une panique : elle ajoute (la suspension n'est pas un état choisi), pas destructrice. Les `observe` ne le sont jamais | §9 |
| 3 | **Le lot** : **`ordonnanceur-L5`** (`task.*` ; pas fusionné au commit `89f5f747`) : la base des compteurs, `since_start`, et la déclaration des trois commandes `control` (non destructrices) ; **dépendance en plus** : aucune (aucune n'a de `way_back` à déclarer) ; **critère de fin complété** : les essais du point 1 | §14 |

**Amendement 34 (2026-11-30, validé par DEC-233 et DEC-278 après sa conformité)** : deux blocages du code fusionné que la relecture complète de `tasks-ecarts-controle` a confirmés hors de son lot (rapport `.claude/worktrees/comptes-rendus/relectures/tasks-ecarts-t1-rapport-2026-11-30.md`, constats CR1 et CR2, items 6 et 7) et que ce design ne tranchait pas : **l'arrêt demandé depuis un des fils de l'ordonnanceur s'attend lui-même** (CR1) ; **une tâche de la réserve qui panique hors d'un nœud ne finit jamais** (CR2). Code relu sur `develop` à `78e8b129`, et sur la branche de `core-L6` (`lot/P1-core-L6-hote-5`, `3c28cd80`) pour ce qu'elle change à l'arrêt. Ces lignes **ajoutent** des promesses ; elles n'en retirent aucune (DEC-264) ; pour le seul arrêt qui n'attend pas (demandé depuis une tâche ou un worker), deux promesses changent, toutes deux dites à la question 2 (amendement 26 point 17, amendement 30 point 14), **acceptées par le mainteneur (DEC-278)** : question 2 répondue le 2026-11-30, option 1, « Oui, comme Unreal » ; la logique commune retenue : une demande de sortie ne fait que demander, et c'est l'arrêt du programme principal (l'hôte, `Scheduler::stop_here`) qui attend. **Conformité du 2026-11-30 : à reprendre** (2 bloquants, 7 majeurs, 16 mineurs ; `.claude/worktrees/comptes-rendus/conformite/ordonnanceur-amendement-34-conformite-2026-11-30.md`) ; **reprise le même jour, en brouillon** : points 18 à 23, et retouches en place aux points 1, 3, 5, 7 à 10, 12 à 14, 16 et 17. **Seconde conformité du 2026-11-30 : 0 bloquant, 4 majeurs, 7 mineurs, versés en place** (`.claude/worktrees/comptes-rendus/conformite/ordonnanceur-amendement-34-conformite-2-2026-11-30.md` ; ses cinq réserves levées aux points 18 à 21, ou dites non établies). **Troisième conformité du 2026-11-30 : 0 bloquant, 1 majeur, 3 mineurs, versés en place** (`.claude/worktrees/comptes-rendus/conformite/ordonnanceur-amendement-34-conformite-3-2026-11-30.md` : R2′ au point 21 (a) et au point 14 ; m-h au point 14 ; m-i à l'agent qui conduit, `core.md` amendement 25 point 278 (n) ; m-j au point 20). **Quatrième lecture du 2026-11-30 : 0 bloquant, 0 majeur, 3 mineurs, versés en place** (m-k, m-l, m-m au point 21 (a), m-l aussi au point 14) ; **la question 3 tranchée sans le mainteneur** (un refus durci, aucune promesse retirée ; tranchée par EX-9, la règle écrite « une tâche n'attend jamais », qui passe avant la logique du moteur étudié, et par la règle n°2, qui fait éviter son défaut CL-6 ; DEC-233, consigné par DEC-278) : point 24. **Depuis la quatrième lecture** (2026-11-30, à relire d'un seul bloc) : ses trois mineurs versés (m-k, m-l, m-m, point 21 (a) et point 14) ; le point 24 (`pump` refusé depuis une tâche) ; la question 2 répondue par le mainteneur (DEC-278, option 1), versée dans cet en-tête et aux points 3, 18, 20 et 23 ; deux accords avec `core.md` amendement 25 point 278 (n) : l'exception neuve de `core-L7b` sur `service_only/mod.rs` (point 21 (d)), et l'origine du nœud dans `RunOutcome::Failed` (point 25 neuf, au lot `tasks-fin-sans-blocage`). **Point 27 versé le 2026-12-01, écrit par l'architecte et validé par DEC-233 après sa conformité** (l'arrêt de l'implémenteur de `tasks-travaux-panique` : ce que « rendu en faute » veut dire pour chaque sorte de travail ; avec `commandes.md` amendement 44 point 8). **Point 28, ajouté le 2026-12-01, écrit par l'architecte et validé par DEC-233 après sa conformité** (second tour de la relecture complète de `tasks-travaux-panique`) : la pile d'une panique que le registre attrape est lâchée par le lanceur, sur le fil de la panique, sans rien sur le chemin d'un pas qui ne panique pas ; la liaison d'un nœud et la marque de pas d'une entrée lâchent aussi la leur ; le texte d'une panique se lit dans le socle (`core.md` amendement 25 point 286) ; retouché après la conformité des accords : la règle dit où elle ne tient pas encore, l'hôte des modules (écart ouvert). Dans ces lignes, « le point n » désigne un point de cet amendement. Le statut et le bloc « Validation » ne changent pas. **Accords du 2026-12-01, écrits par l'architecte, validés par DEC-233 après leur conformité** (les arrêts de l'implémenteur de `tasks-fin-sans-blocage`, `.claude/worktrees/comptes-rendus/tasks-fin-sans-blocage-auteur-compte-rendu-2026-12-01.md`, « Arrêts et écarts ») : la forme des gardes (point 7) ; la restructuration d'abord, puis la mesure, sa référence et son seuil (point 10) ; la plus petite réserve et l'essai d'allocation tenu par `l2_no_allocation` (point 13) ; la forme de l'essai de l'hôte et la documentation de `StopReport::workers_left` (point 20) ; le point 29 neuf (un démarrage qui échoue baisse sa propre attente) ; aucune promesse retirée. **Retouches du 2026-12-01 après la conformité de ces accords** (`.claude/worktrees/comptes-rendus/conformite/accords-tasks-fin-sans-blocage-conformite-2026-12-01.md` : 0 bloquant, 5 majeurs, 8 mineurs), écrites par l'architecte, validées par DEC-233 après leur conformité : M1 au point 13 (C reprend la place déjà servie) ; M2, m1 et m8 au point 20 (la seconde faute de l'essai de l'hôte portée par un essai neuf sans course, `stop_here_waits_for_a_task_under_way`) ; M3, M4, M5, m2 et m3 au point 10 (le grain de la mesure, sa référence, la lecture x86-64 par compilation croisée, dont l'installation de la cible attend l'accord du mainteneur, et les deux cas qui arrêtent le lot et vont au mainteneur) ; m4 au point 7 ; m5 au point 29 ; m6 et m7 au point 14, par insertion ; les phrases pour `core.md` §3.7 et pour la ligne du plan sont à l'agent qui conduit ; aucune promesse retirée (DEC-264). **Seconde lecture du 2026-12-01** (même rapport, « Seconde lecture » : les treize écarts fermés, 0 bloquant, 2 majeurs neufs, 4 mineurs neufs), ses retouches écrites par l'architecte, validées par DEC-233 après leur conformité : M5′, n3 au point 10 (3) (la lecture x86-64 vers `x86_64-apple-darwin`, dont seule la bibliothèque standard s'installe, avec l'accord du mainteneur ; ses deux niveaux de CPU) ; M4′, n1 et n2 au point 10 (2) (un trait du banc au lieu d'une option ; le grain au facteur de l'horloge ; les dépendances du banc) ; la remarque sur `PumpReport::ran` au point 10 (2) ; **troisième lecture du 2026-12-01** (même rapport, « Troisième lecture » : propres à être validés ; 6 mineurs, versés par l'architecte, validés par DEC-233 après leur conformité) : p1 à p4 au point 10, p5 ici, p6 et n4 au `core.md` §3.7 ; n4 (`core.md` §3.7) reste à l'agent qui conduit ; aucune promesse retirée. **Les accords du 2026-12-01 (points 7, 10, 13, 14, 20 et 29) validés par DEC-233 le 2026-12-01**, après trois lectures de leur conformité, les phrases de la troisième versées. **Accords du 2026-12-01, arrêts du relais de `tasks-fin-sans-blocage`** (`.claude/worktrees/comptes-rendus/tasks-fin-sans-blocage-relais-compte-rendu-2026-12-01.md`, « Arrêts du relais » 1, 2 et 4, et le site (5) de son point 22), écrits par l'architecte, validés par DEC-233 après leur conformité : le retour d'un tir remis en ligne par `#[inline(always)]` sur `TimerWords::end_fire`, prouvé par la lecture du code machine de `fire` (point 19, et son exception de fichier au point 14) ; les paniques relevées lues une à une : aucune n'est possible au sens de la règle de code, aucune ne change (point 14) ; la forme de `worker_panics`, sans type public neuf (point 21) ; le site (5) au lot `tasks-destructeurs-panique`, et les deux lots neufs à écrire au plan (point 22) ; aucune promesse retirée. **Retouches du 2026-12-01 après leur conformité** (`.claude/worktrees/comptes-rendus/conformite/accords-tasks-fin-sans-blocage-arrets-relais-conformite-2026-12-01.md` : 0 bloquant, 5 majeurs, 7 mineurs), écrites par l'architecte, validées par DEC-233 après leur conformité : M1, m3 et m4 au point 19 (un retour qui diffère encore va au mainteneur, la mesure du point 10 ne jouant aucun tir) ; M2, M3, m1 et m5 au point 14 (deux lignes de commentaire par exception, les sites (g) et (h), la liste ouverte) ; m2 au point 21 ; M4 et M5 au point 22 (les deux lots avant la porte de P1, leur ordre sur le manuel) ; m6 et m7 à l'agent qui conduit (le plan, `docs/plan/ETAT.md`) ; aucune promesse retirée. **Ces accords et leurs retouches sont validés par DEC-233 le 2026-12-01**, après deux lectures de leur conformité (`.claude/worktrees/comptes-rendus/conformite/accords-tasks-fin-sans-blocage-arrets-relais-conformite-2026-12-01.md`), le dernier mot de sa seconde lecture versé (« décider », à la fin du point 19). **Accords du 2026-12-01, arrêts du second relais de `tasks-fin-sans-blocage`** (`.claude/worktrees/comptes-rendus/tasks-fin-sans-blocage-relais-2-compte-rendu-2026-12-01.md`, arrêts 1 à 3, et la place du garde `TaskEnd`), écrits par l'architecte, validés par DEC-233 après leur conformité : `graphs.at_rest` ne joue aucun destructeur de l'application (point 5) ; la place de `TaskEnd` juste avant l'appel, sa limite dite, et deux formes à essayer avant la réponse du mainteneur au point 10 (4) (a) (point 7) ; `a_panicking_destructor_at_rest_gives_the_search_back` pas dû, `a_child_run_now_that_panics_gives_its_slot_back` récrit sur le point 7 (d), avec une faute qui le fait tomber (point 13) ; le site (4) se confond avec le (3) (point 22) ; aucune promesse retirée. **Ces accords des arrêts du second relais sont validés par DEC-233 le 2026-12-01**, après leur conformité (`.claude/worktrees/comptes-rendus/conformite/accords-tasks-fin-sans-blocage-arrets-relais-conformite-2026-12-01.md`), ses cinq dernières phrases versées. **Accord du 2026-12-01, arrêt du troisième relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité** (`.claude/worktrees/comptes-rendus/tasks-fin-sans-blocage-relais-3-compte-rendu-2026-12-01.md`, arrêt 2 ; code lu à `92905194`, inchangé à `19e19417`) : les sites (m), (n) et (o) du point 14, trois paniques possibles, changés dans ce lot par exception de fichier : un réglage neuf `task.max_lane_capacity` et un code neuf `task.lane_too_large`, la file d'une voie faite avant que son cas soit pris ; `BlockOutput` dit une place refusée par `NeedsGrowth` au lieu de paniquer, et garde ses cases quand `make` panique ; le compte des dépassements d'un travail sature ; aucune promesse retirée (DEC-264).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (CR1, **le constat, vérifié**) `participant/scheduler.rs` : `impl Drop for Scheduler` (ligne 1535) appelle `stop_workers` (ligne 1463), qui ne demande qu'au fournisseur de fils si l'appelant peut attendre (`shared.provider.caller_may_block()`, ligne 1468 : vrai pour tout fil natif). Il écrit l'arrêt, réveille tout le monde, puis se gare (`park_until`, ligne 1490) jusqu'à ce que `look_at_workers` (ligne 1508) voie chaque worker parti, ou, pour un worker de service, au repos. **Quand ce `drop` est joué par un worker de ce même ordonnanceur**, ce worker est dans une tâche (`run_found` → `run_pooled`, un pas de travail, un rappel de minuteur), ou, worker de service, dans le récepteur du conseil de performance (hors tâche, mais sorti du repos par `back_from_rest`) : il n'est ni parti ni au repos, et c'est lui qui devrait partir. **Il se gare à vie**, sa place tenue, et le fil qui croyait lâcher un ordonnanceur ne revient jamais. Même chose pour `Scheduler::stop(self)` appelé depuis une tâche qui possède l'ordonnanceur (déplacé dans une tâche en boîte). **Les chemins** : les gestionnaires des commandes `task.*` relèvent un `Weak<Scheduler>` (`SchedulerHandle`, `diagnostics.rs` ; 16 appels de `scheduler_of`) et se jouent en travail de fond (`JobRunner`, `t3dd_command` `runner.spawn`), donc sur un worker : si l'hôte lâche son `Arc` pendant une telle commande, le dernier tombe sur le worker ; une tâche qui capture un `Arc<Scheduler>`, un récepteur du conseil qui garde un `Weak` (l'essai `AttachingSink::open`, item 6 du rapport) font de même. **Le premier chemin est atteignable dans le moteur** (établi par la conformité de cet amendement) : `crates/t3dd_engine/src/stop.rs` arrête l'ordonnanceur par `Arc::try_unwrap(scheduler).ok().map(|s| s.stop())` ; si une autre poignée vit (un gestionnaire `task.*` qui a relevé le `Weak`), l'hôte ne l'arrête pas, lâche la sienne, et le dernier `Arc` tombe là où l'autre poignée le lâche : le point 20 le ferme ; le code de l'application l'atteint aussi. **Sur un fil attaché qui joue une tâche** (`pump`, `wait_for`), l'arrêt ne l'attend pas (seuls les workers comptent), mais il attend dans une tâche, ce que l'EX-9 refuse | §4, §3.10 |
| 2 | (CR1, **ce que le design dit, et ce qui lui manque**) Le §4 donne `stop(self) -> StopReport` ; l'amendement 26 point 17 (`tasks-arret`) dit ce que l'arrêt attend : la fin des tâches en cours et la sortie des workers de frame, pas les workers de service au repos, que `StopReport::workers_left` compte ; la troisième passe (`ThreadProvider::caller_may_block`, §4, essai `caller_that_may_not_block_never_waits`) dit qu'un appelant qui ne peut pas attendre n'attend personne ; le §3.10 et l'amendement 32 disent qu'une tâche n'attend jamais et qu'un worker non plus (`task.wait_inside_task`, `task.wait_on_worker`). **Ce qui manque** : l'arrêt ne lit que le fournisseur, jamais ce qu'est le fil qui l'appelle ; rien ne dit ce que fait un arrêt demandé depuis un des fils de l'ordonnanceur, ni depuis une tâche | §3.10, §4 |
| 3 | (CR1, **la règle**) **L'arrêt ne s'attend jamais lui-même : il n'attend que si le fil qui l'appelle peut attendre**, c'est-à-dire si le fournisseur le permet **et** si ce fil n'est ni dans une tâche ni un worker : `may_wait = caller_may_block() && caller::refuse_wait(None).is_ok()`, la même règle que toute attente (§3.10, amendement 32), lue une fois au début de `stop_workers`. Elle couvre le dernier `Arc<Scheduler>` lâché sur un worker (de cet ordonnanceur ou d'un autre), `stop` appelé depuis une tâche, depuis un rappel de minuteur ou une tâche d'amorçage d'un fil attaché, et depuis le récepteur du conseil sur un worker de service (`task.wait_on_worker`). **Ce qui est promis alors** : (a) l'arrêt fait tout ce qu'il fait aujourd'hui, sauf attendre : il écrit l'arrêt et sa barrière, retire les tâches d'amorçage, ouvre la porte, réveille chaque worker ; **il n'attend aucun worker** (exception à l'amendement 26 point 17, acceptée par le mainteneur, DEC-278), pas même les autres (attendre un autre worker depuis une tâche serait l'attente que l'EX-9 refuse, et une borne n'y changerait rien) ; il revient aussitôt, et `StopReport::workers_left` compte chaque worker encore en place, **le fil appelant compris** s'il est un worker de cet ordonnanceur. (b) **Le fil appelant finit ce qu'il fait** : la tâche (ou le récepteur) reprend après le retour de `drop` ou de `stop` et rend la main comme d'habitude ; un worker voit ensuite l'arrêt à son tour suivant (`ends_turn`) et part par son chemin ordinaire (`leave` : ses files rendues aux files globales, sa place libre, sa fiche de fil rendue, `live_workers` décrémenté), sans rien attendre et sans être attendu. (c) **Qui rend ce que le fil tenait** : le `Scheduler` lâche son `Arc<Shared>` à la fin de son `drop` ; l'état partagé vit tant qu'un worker tient le sien, et le dernier worker qui part le lâche, avec les tâches à charge fixe encore en file (comme aujourd'hui, §4 « dropped with the last holder ») ; ce que l'arrêt détruit « une fois les workers sortis » (amendement 30 points 14 et 21 : `job::drop_left`, `TaskPool::drop_left`, écrits par `core-L6`) est détruit par l'arrêt lui-même, sur le fil appelant, avant son retour, comme pour un appelant qui ne peut pas attendre ; un pas qui tourne encore pendant ce parcours ne remet pas son travail : il le lâche lui-même (point 18), si bien que chaque garde rend son issue même quand l'arrêt n'a pas attendu ; une tâche en boîte retirée finit sa place et réveille son attendeur. Les destructeurs de l'application qui tombent là tournent dans la tâche du fil appelant : une attente qu'ils demanderaient est refusée (EX-9), jamais servie par une attente. (d) **Le journal** : une ligne, une fois par arrêt, niveau `info`, domaine `task` : l'ordonnanceur s'arrête depuis un de ses fils ou depuis une tâche, il n'attend aucun worker, n encore en place. (e) **Ce qu'un essai observe** : l'arrêt revient ; `workers_left ≥ 1` quand il est joué par un worker ; puis chaque fil créé par le fournisseur finit (un fournisseur d'essai compte les fins de ses corps) : aucun fil garé. **Sans verrou ni attente** : l'arrêt depuis un de ses fils n'attend rien, il n'y a pas de borne à régler. **Coût** : deux lectures locales au fil (la marque d'un worker, le compte des tâches sans place) et une lecture atomique par autre attache du fil, à l'arrêt seulement ; rien dans une image | §3.10, §4 |
| 4 | (CR1, **la même famille, relue** : un fil qui attend une chose que lui seul peut rendre) (a) **Le vidage du journal** : `t3dd_journal` n'a ni `park`, ni `join`, ni attente d'un autre fil (`service.rs`, `writer.rs` lus) : rien à couvrir. (b) **La fin d'une exécution de graphe** : seul un fil attaché l'attend (`AttachedThread::wait`), refusé depuis une tâche ou sur un worker (amendement 32) : couvert. (c) **Un fil attaché** : `AttachedThread::drop` n'attend rien (il finit ses tâches liées, renvoie ses nœuds liés à leur exécution, rend sa place) ; une attache est refusée sur un worker et depuis une tâche : couvert. (d) **Une voie** : `Lane::close` ne libère ni n'attend rien : rien. (e) **Un worker qu'une panique a tué** : sa place n'est jamais rendue (`leave` sauté), et l'arrêt l'attend sans fin (`look_at_workers` : un worker de frame, ou de service pas au repos, qui ne part jamais) : **un second blocage de cette famille, trouvé ici**, couvert par le point 8 (le worker survit). (f) **Un port** : `unregister_port` (`graph/table.rs`) lâche le port (son `Arc`, dont le destructeur est du code de l'application) en tenant sa case (`place.take().map(drop)` sous `try_borrow_mut`) ; un destructeur qui finirait une exécution sur ce même port ferait tourner `port()` sur la tenue de son propre fil (`spin_loop` sans fin). Aucun chemin trouvé ; **règle** : le port sort de sa case, la case est rendue, puis le port est lâché (même travail, dans un autre ordre ; aucun coût). (g) **La case d'un graphe** (`graph::orphaned`, `run_task`) et **les lectures en séquence** des issues (`graph/table.rs`) tournent tant qu'un autre fil tient la case ou écrit : ce fil-là n'y joue aucun code de l'application ; aucun chemin où le même fil la tiendrait : rien. (h) **Le démarrage** (`calibrate_at_start`) attend ses workers neufs (prêts, étalonnage, mesure du rapport des niveaux) : des fils qu'il vient de créer et qui n'attendent rien de lui, donc **pas un blocage sans fin** ; demandé depuis une tâche, c'est pourtant une attente dans une tâche, que l'EX-9 refuse : **il suit la même règle que l'arrêt, point 17** | §3.10, §3.11 |
| 5 | (CR2, **le constat, vérifié**) `participant/worker.rs`, `run_pooled` (lignes 44 à 87) : la tâche, sortie de la réserve (`pool.take`), tourne dans `in_task_zone` ; **sa panique n'est attrapée que pour l'enfant d'un nœud** (`node.is_some()`, ligne 76). Sinon elle traverse `run_pooled` avant `shared.pool.finish(slot)` (ligne 83) et le réveil de l'attendeur ; dans `run_found` (lignes 204 à 260), le rendu de la place bloquante (`running_blocking`, lignes 255 à 257) et le compte de la tâche, placés après, sont sautés aussi ; seule la marque `running` est remise (`RunningMark`, amendement 32 point 3). Le même chemin part de `run_inline` (une tâche jouée sur place, files pleines) et de `graph/run.rs` ligne 481 (l'enfant d'un graphe sans corps). **Ce qui s'ensuit** : la place de la réserve ne revient jamais dans sa liste libre (après autant de paniques que de places, `task.pool_full` à vie) ; sa génération ne bouge jamais, si bien que **qui attend la tâche** (`wait_task`) **attend sans fin** et que `is_finished` reste faux ; une tâche bloquante garde sa place de `task.service.max_blocking`, et la suivante attend sans fin au-delà du plafond. **Puis, selon le fil** : (a) **sur un worker**, rien n'attrape la panique (`worker_main`, ligne 353, n'a pas de frontière) : elle finit le fil du worker sans `leave` (ligne 819) ; sa place reste tenue, `live_workers` n'est pas décrémenté, ses files ne sont pas rendues, son rôle de gardien du temps n'est pas passé, et l'arrêt l'attend sans fin (point 4 (e)) ; (b) **sur un fil attaché**, elle sort de `pump`, de `wait_task` ou de `wait` (la boucle `wait_for` joue des tâches en attendant), de `run_here` ou d'un `spawn_fixed` joué sur place, vers l'appelant, qui peut l'attraper (`a_caught_panic_leaves_no_task_running`) ; **et `wait_for` ne rend pas ses comptes de recherche** (`searching.stop`, ligne 742, sauté) **quand la panique vient de ce qu'il joue après un réveil compté, hors de `run_found`** (corrigé par la conformité : une tâche que `wait_for` trouve n'est jouée qu'après `searching.stop(…, Found)`, lignes 662 à 664, et ne laisse aucun compte) : `keep_time` sur un fil attaché gardien du temps (sans worker de service : un rappel par `run_due`, ou le récepteur du conseil), et `graphs.at_rest` (les destructeurs des corps remplacés), tous deux après un réveil qui l'a compté chercheur (`searching.woken`, lignes 719 et 724) : une famille où un poseur l'avait compté chercheur garde un chercheur fantôme, et `sleep::notify` ne réveille plus personne tant qu'il en voit un (`sleep.rs` ligne 378) : **une tâche postée pour cette famille peut ne jamais être prise**, ses workers endormis (trouvé ici, au-delà du rapport). **Accord du constat, relu** (accord du 2026-12-01, arrêt du second relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : « `graphs.at_rest` (les destructeurs des corps remplacés) » ne tient pas, relu sur le code du lot (`76b81e19`) : `GraphRuntime::at_rest` ne lâche que les copies que garde le cache du participant (et sa place de réserve), jamais la dernière référence d'un corps ; tout corps qui quitte sa case (remplacé par `install`, vidé ou rendu par `take_body`) va d'abord dans la liste des retirés (`retire`), qui en garde une référence jusqu'à ce que chaque participant occupé ait dit son cache propre ; la dernière référence est lâchée par la tâche de retrait (`retire_now`, le jeton `Token::Retire`, `graph::run_retirement` : le site (3) du point 22) ; un corps que `take_body` rend à son appelant est lâché par l'application, hors de la crate. Sur un fil attaché, la tâche de retrait est trouvée par `seeker.find`, donc jouée après `searching.stop(Found)`. **Le seul code de l'application que `wait_for` joue après un réveil compté, hors de `run_found`, est donc celui du gardien du temps : `keep_time` (un rappel de minuteur, le récepteur du conseil), et le tir dû joué juste après le parc (`run_due`, quand `park` a gardé le temps), tous deux sous le garde `Searching`** ; cela vaut aussi pour la phrase du point 8 (e) qui nomme `graphs.at_rest`, dont la règle ne change pas : le garde `Searching` rend ses comptes à sa chute, quelle que soit la panique | §3.5, §3.10, §3.24 |
| 6 | (CR2, **ce que le design dit, et ce qui lui manque**) Le §3.24 point 1 attrape la panique à la frontière d'un lot de système, et l'amendement 14 points 2 et 3 autour d'un enfant de nœud ; l'amendement 14 point 4 garde le worker quand un port de fin panique ; l'amendement 30 point 9 rend sa place à un fil dédié qui panique (un garde, la panique pas attrapée) ; l'amendement 30 point 10 promet que **le worker survit** à un pas de travail qui panique (`task.job_panicked`, lot `tasks-travaux-panique`) ; l'amendement 32 point 3 remet la marque d'une tâche qui panique. **Ce qui manque** : la fin d'une tâche de la réserve hors d'un nœud, quelle que soit sa sortie ; ce que reçoit qui l'attend ; ce que devient un worker que le code de l'application qu'il joue fait paniquer hors d'un nœud ou d'un pas (une tâche de la réserve, un rappel de minuteur, le récepteur du conseil) ; les comptes de recherche d'une attente qu'une panique traverse | §3.24, §3.10 |
| 7 | (CR2, **la règle : la fin d'une tâche est un garde**) **Une tâche de la réserve finit une fois, et une seule, quelle que soit sa sortie** — retour, panique attrapée, panique qui traverse : sa place revient dans sa liste libre, qui l'attend est réveillé, sa place bloquante est rendue, sa marque `running` est remise. Quatre gardes sur la pile, rendus à leur chute, sans allocation, sans verrou, sans journal (un destructeur joué pendant un déroulement ne doit pas paniquer : rien dans ceux-ci ne le peut). (a) **`TaskEnd`**, dans `run_pooled`, posé après `pool.take` et avant l'appel : il tient l'état partagé, la place et `returned` (faux) ; `returned` passe à vrai quand l'appel revient ; à sa chute, si `returned` est faux, il écrit dans la place la génération qui a paniqué (une écriture, avant que la génération bouge), puis, dans tous les cas, `finish(slot)` (la génération bouge, l'attendeur est pris, la place revient dans sa liste libre) et le réveil de l'attendeur. (b) **`BlockingPlace`**, dans `run_found`, quand la tâche prise est bloquante : à sa chute, `running_blocking` est décrémenté. (c) **`RunningMark`**, inchangé (amendement 32 point 3). **L'ordre des chutes est celui d'aujourd'hui** : `TaskEnd` (la place et l'attendeur, dans `run_pooled`), puis `RunningMark`, puis `BlockingPlace` ; dans `run_found`, `BlockingPlace` est donc déclaré avant `RunningMark` (Rust lâche à rebours) ; un attendeur réveillé lit un mot exact, la place étant déjà rendue. Une panique dans un garde termine le processus (une panique pendant un déroulement) et ne se teste pas : c'est pourquoi les gardes ne font que des opérations atomiques et un réveil. (d) **L'enfant d'un nœud** (`node` donné) : sa panique reste attrapée et rendue au nœud (§3.24, amendement 14) ; sa place finit par le même `TaskEnd`, sans mot de panique (aucune poignée ne la lit : la panique est celle du nœud). Le compte de la tâche (`tasks_of(band)`) n'est pas avancé pour une tâche qui a paniqué : elle n'a pas fini son travail. **Accord de la forme des gardes** (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, arrêt de l'implémenteur de `tasks-fin-sans-blocage`) : la règle ne change pas — la place, l'attendeur, la place bloquante et la marque sont rendus quelle que soit la sortie, une fois et une seule — ; « rendus à leur chute » se lit ainsi : **sur le retour, le code qui suit l'appel fait la fin, comme aujourd'hui** (`finish(slot)` et le réveil de l'attendeur pour `TaskEnd` ; la décrémentation de `running_blocking` pour `BlockingPlace`), après avoir marqué le garde « revenu » (`returned`) ; **le garde n'agit qu'au déroulement** : à sa chute, s'il n'est pas « revenu », il appelle une fonction froide, jamais mise en ligne (`#[cold]`, `#[inline(never)]`), à qui il passe des valeurs (l'état partagé et la place ; le drapeau bloquant), jamais lui-même : pour `TaskEnd`, elle écrit le mot de panique, puis finit la tâche et réveille l'attendeur, puis pose la marque du point 21 (a) ; pour `BlockingPlace`, elle rend la place bloquante. **Pourquoi** : écrit à la lettre (la chute qui fait aussi la fin du retour), le compilateur ne mettait pas la chute en ligne et ajoutait trois écritures et un appel par tâche (lecture du code machine de l'auteur, aarch64) : c'est ce que le point 10 refuse. **La fin n'est jamais faite deux fois** : sur le retour, `returned` est posé avant la fin, si bien qu'une panique dans le code de fin (une panique du moteur, point 21 (c)) ne la rejoue pas ; ce code ne panique pas (`finish` et le réveil ne lisent que par `get` et `try_borrow`) : s'il paniquait, la place et son attendeur resteraient à moitié rendus, comme dans la forme d'avant, et la place bloquante et la marque seraient rendues (retouche du 2026-12-01, mineur m4 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité). Rien n'est retiré : chaque sortie (retour, panique attrapée pour un nœud, panique qui traverse, sur un worker comme sur un fil attaché) rend toujours tout, et l'ordre des chutes ci-dessus tient sur le retour comme au déroulement (la fin de `run_pooled`, puis la marque, puis la place bloquante). La portée de `TaskEnd` : point 10, accord du même jour. **Accord de la place du garde, et d'une forme à essayer** (accord du 2026-12-01, arrêt du second relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : (1) **la place** (tête `76b81e19`) : `TaskEnd` est posé une fois le contexte de la tâche bâti, juste avant l'appel, dans un bloc qui joue l'appel, marque le garde « revenu » et se ferme ; `end_task` suit ce bloc. C'est la lettre du (a) (« après `pool.take` et avant l'appel ») et du point 10 accordé (la portée fermée avant le code de fin) ; c'est aussi plus juste au regard du point 21 : la lecture de l'horloge (`MonotonicClock::now`, pour une bande hors image) n'est plus sous le garde, si bien qu'une panique du moteur n'y est plus marquée comme de l'application. Restent sous le garde, avant et après l'appel, la zone du profileur et la fenêtre de la sonde d'allocation (`in_task_zone`), du code de la crate qui n'existe qu'avec l'instrumentation ou l'option `allocation-probe` : une panique là serait marquée comme de l'application, et tout serait rendu par le garde. (2) **Entre `pool.take` et le garde** ne tourne que du code du moteur : le contexte (la lecture de l'horloge) et le nom du genre de la tâche. Une panique là est une panique du moteur, jamais reprise (point 21 (c)) : la tâche, sortie de sa place, est lâchée au déroulement sans avoir tourné, et **sa place reste tenue** (ni `finish`, ni réveil de l'attendeur), comme avant ce lot ; nul ne la rend. **Limite dite**, comme celle du point 29 : la lecture de l'horloge ne panique pas en pratique (l'horloge monotone du système, sa durée saturée) ; la couvrir demanderait un garde de plus, dont le drapeau vivrait sur le chemin de chaque tâche (le constat du second relais : un drapeau dans un registre et un cadre plus grand de 16 octets quand le garde était posé avant l'horloge) : non retenu. (3) **Une forme à essayer pour le point 10 (4) (a)** (l'écart restant : un `b` de plus après l'appel d'une tâche de charge fixe sans nœud, là où la base recopiait quatre instructions du code de fin ; `.claude/worktrees/comptes-rendus/mesures/tasks-fin-sans-blocage-asm-portee/run_pooled-base-contre-lot.diff`) : l'écart vient de la place des blocs, pas d'une instruction du garde : dans la base, seul l'appel d'un enfant de nœud (sous `catch_unwind`) avait un pavé de nettoyage et rejoignait le bloc de fin par un saut, et l'appel sans nœud gardait la fin sur place ; aujourd'hui les deux en ont un, et les deux sautent. Avant la réponse du mainteneur (s'il répond d'abord, sa réponse passe devant), l'auteur essaie, dans `run_pooled` seul (au lot), en relisant le code machine après chacune : (i) `core::hint::cold_path()` en tête de la branche d'un enfant de nœud (celle de `catch_unwind`), un indice stable depuis Rust 1.95 (« Hints to the compiler that given path is cold, i.e., unlikely to be taken », https://doc.rust-lang.org/std/hint/fn.cold_path.html, lue le 2026-12-01 ; la chaîne du projet est 1.100.0), sous la condition que le point 19 pose à un indice (la preuve est la lecture, jamais l'indice), pour que le bloc de fin suive l'appel sans nœud ; (ii) sinon, un bras à part pour une tâche de charge fixe sans nœud, qui pose le garde, joue l'appel, marque le garde « revenu », ferme le bloc et joue `end_task` aussitôt, les autres cas gardant la forme d'aujourd'hui : la fin suit cet appel dans le code source même (une copie de plus du code de fin, sur aucun autre chemin). **Ce qui tranche** : le chemin d'une tâche de charge fixe sans nœud est celui de la base, instruction pour instruction (aux registres, aux étiquettes et aux décalages près), et aucun autre chemin de `run_pooled` ni de `run_found`, ni de ses autres appelants (`run_inline`, `spawn_child`), n'est plus long que dans la base, sur aarch64 puis sur x86-64 (point 10 (3)) ; la première forme qui y parvient est gardée, l'autre n'est pas écrite ; si aucune n'y parvient, le code revient à la forme de `76b81e19` et le cas (4) (a) reste au mainteneur, tel que l'agent qui conduit le lui pose | §3.5, §3.10, §3.24 |
| 8 | (CR2, **où va la panique après les gardes**) (a) **Sur un fil attaché, comme aujourd'hui** : vers l'appelant de `pump`, `wait_task`, `wait`, `run_here`, ou de l'appel qui a joué la tâche sur place ; c'est lui qui a demandé de jouer des tâches, à lui de l'attraper ou non (l'essai de l'amendement 32 point 3 en dépend). Le fil reste attaché et sain : les gardes du point 7, plus (e) **les comptes de recherche** : `Searching` (la structure de `wait_for`) rend ses comptes à sa chute, par la même règle que sa sortie ordinaire (`stop_searching`, `StopSearch::Leaving`) — les chemins qui en ont besoin sont `keep_time` et `graphs.at_rest` (point 5 (b)) ; et `bits_left` passe à vrai avant que `pump`, `wait_for` ou `run_here` jouent quoi que ce soit, leur sortie ordinaire le réglant comme aujourd'hui : une panique le laisse vrai, et le poste suivant relit ses files au lieu de laisser un bit posé sur une file vide (une écriture par appel, jamais par tâche) ; (f) **la fenêtre de la sonde d'allocation** (feature `allocation-probe` seulement) est refermée à la chute de `in_task_zone`. (b) **Sur un worker, le worker survit**, comme à un pas de travail (amendement 30 point 10) et à un port (amendement 14 point 4) : **une frontière par worker**, et non par tâche : `worker_main` joue sa boucle de tours dans `std::panic::catch_unwind` (code sûr, `AssertUnwindSafe` autour d'une fermeture qui emprunte l'état de la boucle, gardé hors d'elle : l'arène, l'étape et le cache des graphes, le chercheur, le compte de recherche, le rôle de gardien rendu, les époques relues) ; une panique attrapée est écrite au journal, niveau `error`, domaine `task`, avec la place, la famille, le message (`graph::run::panic_message`) et la pile que le crochet du worker a capturée (`task.panic.capture_backtrace`, comme pour un nœud), au plus une ligne par worker et par intervalle `task.overflow_report_interval_ms` (les autres comptées dans `worker_panics`, point 21) ; la charge de la panique est gardée et lâchée au tour suivant, dans la frontière, ce lâcher posant la marque « panique de l'application » sur sa branche de déroulement (point 21 (a)) (son destructeur, du code de l'application, peut paniquer à son tour : il est alors repris comme une autre panique), et la boucle reprend **au début d'un tour**, son état gardé : c'est le point où chaque site rend la main de toute façon. **Payé à la naissance du worker et après chaque panique seulement** : rien par tâche, rien par tour. Les gardes qui rendent la reprise juste, chacun à son site : ceux du point 7 et (f) ; (g) **un rappel de minuteur joué par le worker** (`run_due`) : la marque `mark_returning_keeper(Some(place))` est remise à `None` à la chute d'un garde ; et le temps est tenu par les deux gardes du point 19 (le tir d'un cas, la ronde) ; (h) **le récepteur du conseil** : la marque `OutsideTask` d'`outside_task` est remise à sa valeur d'avant à la chute d'un garde (le constat CR9 du rapport) ; (i) **la session du conseil**, sortie de sa place par `serve_perf_hint` (`shared.perf_hint.pop()`), y revient à la chute d'un garde : un récepteur qui a paniqué est appelé de nouveau au repos suivant. **Les sites où le worker survit mais où une structure de la crate peut rester tenue** — un pas de travail (lot `tasks-travaux-panique`), le vidage d'une voie (`lane::run_drain`), la libération des corps retirés (`run_retirement`), les destructeurs des corps remplacés lâchés au repos (`graphs.at_rest`) — ne sont pas couverts par ce lot ; « jamais pire » n'est pas démontré (une voie dont le vidage panique ne se vide plus, que le worker meure ou survive) : la règle et la liste sont au point 22. Ce que la frontière reprend, et ce qu'elle ne reprend pas, est au point 21 | §3.9, §3.10, §3.24 |
| 9 | (CR2, **ce que reçoit celui qui attendait**) Deux codes neufs, à la liste fermée du §4 et dans `participant/error.rs`, dans la convention de ce design (`task.node_panicked`, `task.priming_panicked`, `task.job_panicked`) : **`task.task_panicked`** (`TaskError::TaskPanicked`) : la tâche attendue a paniqué ; **`task.outcome_lost`** (`TaskError::OutcomeLost`) : la tâche a fini, mais qu'elle ait paniqué ou non n'est plus gardé. **Comment** : chaque place de la réserve garde, à côté de sa génération, **la génération de sa dernière tâche qui a paniqué** (un mot, écrit par `TaskEnd` sur le chemin de la panique seulement, avant l'ajout `SeqCst` à la génération, et lu après la lecture de la génération qui dit la tâche finie ; il porte g + 1 pour la génération g, et 0 pour « aucune » : une marque `u64::MAX` se lirait « plus grande » et donnerait `task.outcome_lost` à tort). `AttachedThread::wait_task(handle)`, une fois la tâche finie (qu'il l'ait attendue garé, en tournant, ou qu'il la trouve finie en arrivant), lit ce mot : **égal** à la génération de la poignée plus un → `Err(task.task_panicked)` ; **nul ou plus petit** → `Ok(WaitReport::Done)` ; **plus grand** (une tâche plus récente de la même place a paniqué avant cette lecture) → `Err(task.outcome_lost)`. Les trois réponses sont exactes : le mot ne vaut la génération g que si g a paniqué, et il ne fait que monter. Le troisième cas demande qu'entre la fin et la lecture la place ait fait le tour de toute sa liste libre (premier entré, premier sorti : `BoundedQueue`) et qu'une seconde tâche y ait paniqué ; qui doit garder l'issue plus longtemps la garde dans son propre corps (une tâche en boîte est une fermeture). `Scheduler::is_finished(handle)` ne change pas : vrai, la tâche a fini. Un appelant qui ne peut pas attendre reçoit `NotYet` jusqu'à la fin, puis la même lecture. **Mémoire** : un mot par place de la réserve, dans la marge de sa ligne (`CacheAligned`) : la taille d'une place ne change pas (essai `reserve_slot_size_unchanged`). Lu une fois à la fin d'une attente, jamais sur le chemin d'une tâche. Le manuel (`docs/manual/scheduler.md`) dit les deux codes, l'arrêt et le démarrage depuis une tâche, le worker qui survit à une panique de l'application (et `worker_panics`), et que `Done` couvre aussi une tâche lâchée sans avoir tourné, à l'arrêt ou avec son fil lié | §4, §3.10 |
| 10 | (CR2, **le coût, en instructions**) **Une tâche qui ne panique pas exécute les mêmes instructions qu'aujourd'hui.** `TaskEnd` : sur le retour, sa chute fait ce que fait aujourd'hui le code après l'appel, ni plus ni moins : l'ajout atomique à la génération, l'échange du mot de l'attendeur, la remise dans la liste libre, le réveil si un attendeur était là. `returned` est une variable locale que le compilateur connaît sur chaque arête (écrite juste avant la chute sur le retour, jamais vue ailleurs) : une fois la chute mise en ligne (`#[inline]`), il n'en reste ni lecture, ni écriture, ni branchement ; l'état partagé et la place vivent déjà à travers l'appel aujourd'hui (ils servent après lui). `BlockingPlace` : le même test de `found.blocking` et la même décrémentation qu'aujourd'hui. Le déroulement passe par des tables : une arête de déroulement n'ajoute aucune instruction au retour. `run_found` en a déjà une (`RunningMark`) : son pavé de nettoyage grandit, hors du chemin ; dans `run_pooled`, l'appel de la tâche devient un appel avec un pavé de nettoyage (sans instrumentation, il n'en avait peut-être pas), hors du chemin lui aussi ; ce que le pavé empêche d'optimiser est ce que mesure la lecture ci-dessous. Les gardes (g) à (i) du point 8 sont sur des chemins de repos ou de minuteur, jamais sur celui d'une tâche ; `Searching` est sur le chemin d'une attente. La frontière du worker : rien par tâche. **Vérification** (reprise par la conformité, M6) : **l'auteur du lot** lit le code machine de `run_pooled`, `run_found`, `fire_case` et de la fin de `run_step` (point 18) avant et après, sur aarch64 et x86-64, et le joint à son compte rendu ; la conformité le relit. **Si le retour diffère**, l'auteur restructure jusqu'à ce qu'il ne diffère plus ; s'il ne le peut pas, le lot ne fusionne qu'après la mesure de la partie « poser puis reprendre » de `bench/ordonnanceur` (lot `ordonnanceur-L6`, pas encore écrit ; `bench/prep-ordonnanceur` ne joue pas `t3dd_tasks` et ne la remplace pas), avant et après, et une perte au-delà du bruit (DEC-103) se corrige avant de rendre (DEC-080). Essai d'allocation (zéro, C-2) sur le chemin d'une tâche qui revient ; sur le chemin d'une panique, ce qu'elle alloue (sa charge, sa pile) est admis par le §3.24, et les gardes, qui ne font que des opérations atomiques, n'allouent rien par construction (relu). **Accord de la vérification et de la mesure** (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, arrêt de l'implémenteur de `tasks-fin-sans-blocage`) : « sur le retour, sa chute fait ce que fait aujourd'hui le code après l'appel » se lit selon le point 7 accordé : sur le retour, c'est le code qui suit l'appel qui fait la fin, et la chute n'y fait rien ; la promesse en tête de ce point ne change pas. (1) **Ce que l'auteur a lu** (aarch64, profil `game-release` ; extraits `.claude/worktrees/comptes-rendus/mesures/tasks-fin-sans-blocage-asm-avant/` et `…-asm-apres/`) : `fire` et le retour de `run_found` identiques ; `run_pooled` diffère : deux `mov` qui tiennent `returned` dans un registre, un cadre de pile plus grand de 16 octets, une vérification de bornes déplacée. Le drapeau reste vivant parce qu'une arête de déroulement part encore d'un point où le garde est « revenu » : le code de fin, qui peut paniquer, est dans la portée de `TaskEnd`. **D'abord, restructurer** (la règle ci-dessus) : la portée de `TaskEnd` se ferme juste après l'appel, avant le code de fin (un bloc qui pose le garde, joue l'appel, marque le garde « revenu » et rend l'issue de l'appel ; la fin vient juste après ce bloc, hors du garde) : sur chaque arête, le compilateur connaît alors `returned`, et le drapeau doit disparaître ; le code machine se relit, avant et après. (2) **Si le retour diffère encore**, la mesure tranche ; ses trois termes : **ce qui est mesuré** : la partie « poser puis reprendre » de `bench/ordonnanceur`, jouée **avec l'exécution** d'une tâche à charge fixe vide (`spawn_fixed`), posée dans la file locale d'un participant seul, reprise et jouée par lui jusqu'à sa fin (la réserve : `put`, `take`, `run_pooled`, `finish`), en série, sans réveil ; le temps par tâche, au p50 et au p99 (la ligne du §5 ne mesure que la file : sans l'exécution, la partie ne passerait pas par `run_pooled`) ; **le grain** (retouche du 2026-12-01, majeur M3 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité) : **le temps par tâche se lit sur des lots de tâches jouées d'affilée, jamais tâche par tâche** : une tâche vide dure moins d'un pas de l'horloge de la machine de mesure (41,67 ns, `bench/shared/src/noise.rs`), et chronométrée seule, sa lecture tomberait sous la résolution de l'horloge, où la règle du bruit ne tranche rien ; **un lot** est une chaîne de N tâches, chacune posant la suivante dans la file locale du participant avant de revenir, jouée par un seul appel de `pump` (son budget, un réglage du banc, assez grand pour la chaîne ; le banc compte les tâches jouées, par les tâches elles-mêmes, jamais par `PumpReport::ran`, qui compte aussi les tours du gardien du temps (remarque de la seconde lecture du 2026-12-01, écrite par l'architecte, validée par DEC-233 après sa conformité), et refuse un lot qui ne les a pas toutes jouées), chronométré d'un bloc (une lecture de l'horloge avant, une après, rien entre elles) ; **sa valeur** est le temps du lot divisé par N ; ce que coûte un appel de `pump` (et le refus que le point 24 y ajoute, par appel, jamais par tâche) se divise ainsi par N, et la fiche le dit ; **N** est un réglage du banc (son défaut et sa provenance dans sa fiche), assez grand pour que 1,5 fois (`ONE_STEP_FACTOR`, `noise.rs`) le pas de l'horloge, lu au lancement (`bench/shared/src/clock.rs`), divisé par N, reste sous l'écart que la lecture du code machine annonce (quelques instructions par tâche), la fiche donnant ce rapport (retouche de la seconde lecture du 2026-12-01, mineur n1, écrite par l'architecte, validée par DEC-233 après sa conformité) ; le nombre de lots d'une exécution, les lots d'échauffement écartés et le nombre d'exécutions de chaque bâti sont aussi des réglages du banc ; **ce qui se compare** : pour chaque bâti, les valeurs de tous ses lots, sur toutes ses exécutions (règle de mesure 5 : plusieurs exécutions, la dispersion publiée), leur p50 et leur p99, chacun avec l'écart interquartile des valeurs ; entre les deux bâtis, la règle commune du bruit (`noise_gap`, avec pour pas de l'horloge le pas lu divisé par N, la forme des bancs qui chronomètrent par échantillons, `bench/shared/README.md`) : la valeur d'un lot est une seule différence de deux lectures en nanosecondes entières, sur une horloge qui avance par pas, divisée par N, et tombe, à l'arrondi près, sur des multiples de ce pas réduit (même retouche, n1), si bien que le cas « sous la résolution de l'horloge » ne s'y lit qu'à cette échelle et ne tait plus l'écart d'une instruction ; **contre quelle référence** (retouche du 2026-12-01, majeur M4 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité) : **la même source du banc, écrite une fois, bâtie deux fois, où seule la crate `t3dd_tasks` change** : le bâti du lot prend la crate du lot ; le bâti de référence prend la crate telle qu'au commit de `develop` d'où le lot part en dernier (pour ce lot, `3031c632`, tant qu'il ne reprend pas `develop`), remise dans une copie de travail temporaire du lot (la seule `crates/t3dd_tasks` reprise à ce commit), si bien que toutes les autres crates sont celles du lot dans les deux bâtis ; le banc ne dépend que de `t3dd_tasks`, des crates que `t3dd_tasks` tire elle-même (comme `t3dd_base`, pour la durée du budget de `pump`) et de `bench/shared`, jamais d'une crate du lot qui emploie l'interface neuve (`t3dd_engine`, qui appelle `stop_here`) (retouche de la seconde lecture du 2026-12-01, mineur n2, écrite par l'architecte, validée par DEC-233 après sa conformité) ; même profil, mêmes options du compilateur, même commande ; la copie et ses dossiers de build s'effacent après la mesure (DEC-131) ; **ce qui s'adapte entre les deux** : un écart d'interface de la crate que le banc emploie (aujourd'hui le seul retour de `pump`, `PumpReport` avant le lot, `Result<PumpReport, TaskError>` après, point 24) se comble dans le banc par une seule adaptation, sans option (retouche de la seconde lecture du 2026-12-01, majeur M4′, écrite par l'architecte, validée par DEC-233 après sa conformité : une option Cargo qui choisirait le corps de référence ne compilerait pas, allumée, contre la crate du lot, alors que toute option doit compiler (DEC-117), et aucune étape ne l'allumerait (le banc est hors de l'espace de travail, et l'étape `bench` de `tools/check.sh` ne joue que ses options par défaut) : la faute resterait cachée ; raison corrigée par la troisième lecture du 2026-12-01, mineur p1, écrite par l'architecte, validée par DEC-233 après sa conformité) : un petit trait privé du banc, qui rend `Result<PumpReport, TaskError>`, implémenté pour `PumpReport` (il rend `Ok`) et pour `Result<PumpReport, TaskError>` (il le rend tel quel), deux types qui existent dans les deux bâtis (`PumpReport` et `TaskError` sont exportés par la crate à `3031c632` comme après le lot), si bien que la même source compile telle quelle contre l'une et l'autre crate, chaque bâti n'employant que l'implémentation qui le concerne ; la forme vérifiée le 2026-12-01 par l'architecte sur un fichier d'essai jetable, compilé par le compilateur du projet sous les deux formes du retour de `pump`, sans avertissement de `clippy` ; une erreur y est refusée, jamais avalée, et la fiche nomme ce trait ; rien d'autre ne diffère entre les deux sources ; sur la même machine, dans la même séance, les deux bâtis joués en alternance, sans instrumentation (règle de mesure 8), les conditions de la règle 4 tenues (machine au calme, aucun agent qui compile) et relevées, le profil et le niveau de CPU de la règle 3 (retouche du 2026-12-01, mineur m3 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité) ; le profil est `game-release`, celui qui déroule (DEC-204) : c'est là que vivent les pavés de nettoyage dont ce point parle, et un profil qui arrête le processus à la panique n'en a pas, si bien qu'il ne verrait rien ; **l'écart qui refuse la fusion** : un p50 ou un p99 du lot plus lent que celui de la référence au-delà du bruit, c'est-à-dire de plus de deux fois le plus grand des deux écarts interquartiles (règle de mesure 9, DEC-103, la règle commune de `bench/shared/src/noise.rs`) ; aucun seuil relatif en plus (DEC-130) ; une perte hors du bruit se corrige et se remesure avant de rendre (DEC-080) ; dans le bruit, la fusion n'est pas refusée (la règle 9 garde l'option en place quand on choisit entre deux options pour la vitesse ; ici, le code du lot corrige un défaut, et seule une perte qui sort du bruit le retient ; retouche du 2026-12-01, mineur m2 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité), et le rapport donne les deux médianes, leurs dispersions et la lecture « dans le bruit ». **Le banc n'existe pas encore** : `bench/ordonnanceur` est au lot `ordonnanceur-L6`, après la porte de P1 (DEC-235) ; tant qu'il n'existe pas, un lot dont le retour diffère ne fusionne pas, et le cas (4) (a) ci-dessous va au mainteneur ; avancer l'écriture de cette seule partie est un choix du plan, pas de ce design. Le budget du §5 (≤ 15 ns la paire, sur la file) ne change pas. (3) **La lecture x86-64** (retouche du 2026-12-01, majeur M5 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité) : ce point la demande avant la fusion, et rien ne l'en dispense. **Elle se fait par compilation croisée, sans rien lancer, vers la cible `x86_64-apple-darwin`** (retouche de la seconde lecture du 2026-12-01, majeur M5′, écrite par l'architecte, validée par DEC-233 après sa conformité ; elle remplace la cible Linux d'abord nommée, qui demandait des outils absents) : la crate compilée en bibliothèque, donc sans édition de liens, au même profil (`game-release`), le code machine sorti par le compilateur (`cargo rustc -p t3dd_tasks --lib --profile game-release --target x86_64-apple-darwin -- --emit asm`), avant et après, comme sur aarch64 ; elle suit la même règle : identique au retour, ou restructurer. **Les niveaux de CPU** (mineur n3 de la seconde lecture, même retouche) : au niveau de base de la cible (aucun `target-cpu` pour elle dans `.cargo/config.toml` : celui de sa définition, `penryn`, lu le 2026-12-01 par `rustc --print target-spec-json`), puis au niveau x86-64-v3 de T-BUILD-2, lu par la même commande avec `-C target-cpu=x86-64-v3` après `--emit asm` ; la commande de la lecture aarch64 (au niveau `apple-m1` que `.cargo/config.toml` règle) est écrite au compte rendu, et ses extraits sont refaits par elle si elle diffère de celle qui les a donnés. **Pourquoi cette cible répond à la lecture « par architecture »** : elle a le même système que la lecture aarch64, et le même modèle de déroulement d'une panique, par des tables, hors du chemin du retour (le modèle « à coût nul » d'Itanium, des pavés de nettoyage atteints par les tables ; documentation de LLVM, « Exception Handling », lue le 2026-12-01, https://llvm.org/docs/ExceptionHandling.html) : entre les deux lectures, seule l'architecture change, ce que ce point compare. **Ce qu'il faut sur la machine, exactement** : la seule bibliothèque standard de la cible, pour la chaîne d'outils du projet (`rust-toolchain.toml` : 1.100.0), que `rustup target add x86_64-apple-darwin` télécharge : le fichier `rust-std-1.100.0-x86_64-apple-darwin.tar.xz`, de `https://static.rust-lang.org/dist/2026-11-12/` (adresse et empreinte lues dans le manifeste de la chaîne déjà installée, `multirust-channel-manifest.toml`, sans rien télécharger ; documentation de rustup, « Cross-compilation », lue le 2026-12-01, https://rust-lang.github.io/rustup/cross-compilation.html : la commande n'installe que la bibliothèque standard de la cible ; `--emit asm` : https://doc.rust-lang.org/rustc/command-line-arguments.html). **Rien d'autre** : ni compilateur C, ni en-têtes, ni éditeur de liens. Les deux dépendances de la crate qui compilent du C ou de l'assembleur pour la cible, `libmimalloc-sys` (par `t3dd_alloc`, qui la tire sur x86-64) et `blake3` (par `t3dd_collections`, ses fichiers `*_x86-64_unix.S`), passent par `cc` (1.11.2, `Cargo.lock`), qui prend sur une cible d'Apple le compilateur d'Apple avec `--target=x86_64-apple-macosx` et le kit de macOS que donne `xcrun` ; ce compilateur et ce kit sont déjà sur la machine et visent x86-64 : vérifié le 2026-12-01 sans rien installer, dans le dossier temporaire effacé ensuite, par la compilation vers `x86_64-apple-macosx`, avec le kit de `xcrun --show-sdk-path`, de `static.c` de `mimalloc` et des quatre fichiers d'assembleur x86-64 de `blake3` (des objets Mach-O x86-64), et des options AVX-512 que sonde `blake3`. **Ce qui reste non vérifié tant que la cible n'est pas installée** : la construction de toutes les dépendances par Cargo pour cette cible (leurs scripts de construction joués pour elle, les dépendances que leurs conditions de cible choisissent), et le code machine lui-même ; un échec y est écrit au compte rendu, et rien d'autre ne s'installe sans un nouvel accord. Cette cible n'est pas installée sur la machine de mesure (seules `aarch64-apple-darwin`, `aarch64-apple-ios`, `aarch64-apple-tvos`, `aarch64-apple-visionos` et `wasm32-unknown-unknown` le sont) : **l'installer demande l'accord du mainteneur** (un téléchargement, de la place sur le disque, DEC-131) ; aucun agent ne l'installe sans cet accord ; d'ici là, la lecture reste due et le lot ne fusionne pas. **Limite dite** : ce point demande la lecture par architecture, non par système. Linux sur x86-64 déroule par des tables, comme cette cible ; Windows sur x86-64 (`x86_64-pc-windows-msvc`) trouve aussi ses pavés par des tables, mais les sort en fonctions à part (les « funclets » de la même documentation), un autre modèle (mineur p3 de la troisième lecture du 2026-12-01). Les lire demanderait, en plus de leur bibliothèque standard, un compilateur qui vise leur système, avec ses en-têtes pour `libmimalloc-sys`, et pour `blake3` l'assembleur de leurs fichiers (sous Windows, des fichiers `.asm`) (mineur p2 de la même lecture) ; rien de cela n'est demandé ici. Après la lecture, son dossier de build (`target/x86_64-apple-darwin/`) s'efface (DEC-131), et la cible reste ou se retire selon la réponse du mainteneur (mineur p4 de la même lecture ; p2 à p4 écrits par l'architecte, validés par DEC-233 après leur conformité). (4) **Deux cas vont au mainteneur, s'ils se présentent** (retouche du même jour, écrite par l'architecte, validée par DEC-233 après sa conformité) : **dans l'un comme dans l'autre, le lot s'arrête** (il ne fusionne pas, et aucune promesse n'est retirée, DEC-264) **et la question va au mainteneur**, par questionnaire (DEC-088). (a) **Le code machine du retour diffère encore sur aarch64 après la restructuration** : la mesure du (2) est due, mais `bench/ordonnanceur` n'est écrit qu'après la porte de P1 (`ordonnanceur-L6`, DEC-235), alors que ce lot de P1 doit fusionner avant elle (DEC-239) ; les options, telles que la conformité les donne : (1, recommandée par elle) écrire et mesurer avant la porte la seule partie « poser puis reprendre, avec l'exécution » de `bench/ordonnanceur`, dans la série de nuit au calme que DEC-235 prévoit déjà pour `ecs-L9` et `frame-L8` ; (2) laisser le lot passer après la porte ; (3) fusionner sans la mesure, puis rouvrir le code si une perte apparaît, ce qui retire la promesse « ne fusionne qu'après la mesure » et que DEC-264 réserve au mainteneur. (b) **Le code machine du retour ne diffère que sur x86-64** : aucune machine de mesure ne le mesure (DEC-148), si bien que la condition de ce point ne peut pas être remplie ; seul le mainteneur peut accepter un retour qui diffère sans mesure (la conformité ne donne pas d'autre option que sa décision : l'accepter, ou non, le lot attendant alors une restructuration de plus ou une machine qui mesure x86-64) | §5, §6 |
| 11 | **Défauts D1 à D16** : **D2 oui** (un worker ne se gare plus jamais à vie ni ne meurt d'une panique de l'application : la famille garde le nombre de workers de la règle, §3.3 ; vérifié par `last_scheduler_dropped_on_a_worker_returns`, `a_worker_survives_a_panicking_task_and_keeps_its_place`) ; **D4 oui** (gardes sur la pile, mot de panique dans la marge de la place : zéro allocation, `reserve_task_end_allocates_nothing`) ; **D15 oui** (aucune tâche postée jamais prise faute de réveil, aucune attente sans fin : `a_panic_out_of_a_wait_gives_its_search_back`, `a_blocking_task_that_panics_gives_its_blocking_place_back`) ; **D16 oui** (rien au repos : aucun travail de plus sans panique ni arrêt ; lecture du code machine, point 10) ; **D1** sans objet (l'`Arc<Scheduler>` est de l'infrastructure, unique par monde, DEC-115 ; aucune donnée de jeu) ; **D3, D5 à D10, D12 à D14** sans objet (ni pipelining, ni réflexion, ni shaders, ni GPU, ni script, ni itération, ni monde, ni chargement, ni build ne changent) ; **D11** sans objet (le processus enfant du mode Play est P8 ; ici, le fil survit dans le processus) | §7 |
| 12 | **Réglages** : **aucun neuf** ; un réglage existant étend sa portée (point 21) : `task.panic.on_system` vaut aussi pour les paniques que la frontière du worker attrape ; `task.overflow_report_interval_ms` espace les lignes de ces paniques (point 8 (b)). L'arrêt depuis un de ses fils n'attend rien : il n'y a pas de borne d'attente à déclarer ; les niveaux du journal sont ceux du §3.24 (`error` pour une panique) et `info` pour l'arrêt sans attente, filtrés par les réglages du journal ; la capture de la pile suit `task.panic.capture_backtrace`. Aucune valeur en dur | §9 |
| 13 | **Les essais**, chacun avec la faute posée qui le fait tomber ; tous attendent un fait (`until`, `within`, bornés par `LIMIT`), jamais un délai. **CR1** : `last_scheduler_dropped_on_a_worker_returns` (une tâche en boîte reçoit le dernier `Arc<Scheduler>`, le fil de l'essai lâche le sien, puis libère la tâche, qui le lâche : la tâche note qu'elle a passé le `drop` (une chute ne rend pas de `StopReport` : on lit la note), puis chaque corps du fournisseur d'essai finit ; faute posée : `stop_workers` sans `refuse_wait` → le `drop` ne revient pas, aucun fil ne finit) ; `stop_called_inside_a_task_returns` (une tâche possède l'ordonnanceur et appelle `stop` ; même faute) ; `last_scheduler_dropped_in_the_sink_of_the_hint_returns` (le récepteur relève un `Weak` et lâche le dernier `Arc` sur le worker de service ; même faute) ; `stop_inside_a_task_of_an_attached_thread_waits_for_no_worker` (un worker de frame tenu par une tâche que l'essai ne libère qu'après le retour de l'arrêt ; une tâche jouée par `pump` lâche le dernier `Arc` ; faute : l'arrêt attend le worker tenu → ne revient pas) ; `stop_from_a_thread_outside_tasks_still_waits` (le chemin ordinaire : un worker tenu, le fil de l'essai reprend l'ordonnanceur par `Arc::try_unwrap` et appelle `stop()` hors de toute tâche ; l'arrêt revient après la libération, `workers_left = 0` ; faute : le prédicat qui refuse aussi ce fil → `workers_left ≥ 1`) ; `unregister_port_drops_the_port_outside_its_cell` (un port dont le destructeur lit sa case ; faute : le lâcher sous la tenue → ne revient pas). **CR2** : `a_task_that_panics_on_a_worker_ends_and_its_waiter_reads_task_panicked` (faute : sans `TaskEnd` → l'attente ne finit pas) ; `a_task_that_panics_out_of_pump_gives_its_slot_back` (zéro worker ; une tâche en boîte qui panique, `pump` attrapé par l'essai, puis `wait_task` rend `task.task_panicked` et `pool_in_use` revient à zéro ; faute : sans `TaskEnd`) ; `the_reserve_keeps_its_count_after_panics` (une réserve en boîte de k places, `task.boxed_task_slots` réglé petit : 3k tâches qui paniquent, chacune attendue, puis k tâches postées d'un coup, toutes acceptées ; faute : sans `TaskEnd` → `task.pool_full`) ; `a_blocking_task_that_panics_gives_its_blocking_place_back` (`task.service.max_blocking = 1` : une tâche bloquante panique, la suivante finit ; faute : sans `BlockingPlace`) ; `a_worker_survives_a_panicking_task_and_keeps_its_place` (un seul worker de frame ; l'attendeur s'attache en rôle `Main`, qui ne prend que sa boîte, si bien que les tâches restent hors de sa portée — chaque essai qui veut une panique sur un worker le fait ainsi : après la panique, une tâche postée ensuite tourne, et le participant de son `TaskContext` est celui du worker, et aucun corps du fournisseur d'essai n'a fini ; faute : sans frontière → la tâche n'est jamais prise, un corps a fini) ; `stop_after_a_caught_panic_returns` (après une panique sur un worker, `stop` revient avec `workers_left = 0` ; faute : sans frontière) ; `a_timer_that_panics_leaves_time_kept` (réécrit, point 19 : deux minuteurs périodiques armés **avant** la panique ; l'un panique à son premier tir ; tous deux sonnent encore après, sans aucun armement neuf ; fautes : sans le garde du tir → le cas reste « en train de tirer » ; sans le garde de la ronde → aucune échéance n'est reposée, aucun ne sonne ; sans le garde (g) → la marque du gardien reste posée) ; `a_panicking_sink_of_the_hint_is_served_again` (le récepteur panique une fois, puis reçoit le message suivant ; faute : sans le garde (i)) ; `a_panic_out_of_a_wait_gives_its_search_back` (réécrit, M2 : aucun worker de service ; le fil attaché est le gardien du temps ; il attend, est réveillé par un poseur qui le compte chercheur, et un rappel de minuteur qu'il joue alors par `keep_time` panique ; `status().searching` revient à zéro, puis une tâche postée à la famille est prise ; faute : sans le garde (e) → le compte reste à un, la tâche n'est pas prise) et `a_panicking_destructor_at_rest_gives_the_search_back` (le même, par le destructeur d'un corps de graphe remplacé, lâché par `graphs.at_rest`) ; `outcome_of_a_panic_overwritten_reads_outcome_lost` (une réserve d'une place en boîte : A panique, B panique dans la même place, puis `wait_task(A)` rend `task.outcome_lost` et `wait_task(B)` rend `task.task_panicked` ; une tâche C qui revient après la panique de B rend `Done` ; faute : un mot qui ne monte pas, ou lu avant la génération) ; `reserve_task_end_allocates_nothing` (sonde d'allocation, sur le chemin d'une tâche qui revient ; la panique alloue sa charge et sa pile, ce que le §3.24 admet) ; `reserve_slot_size_unchanged` (`size_of` de la place égal avant et après). L'essai `a_caught_panic_leaves_no_task_running` de l'amendement 32 reste et gagne une ligne : la place de la réserve revient. **Ajoutés par la reprise** (m4) : `a_panicking_sink_restores_its_mark` (garde (h) : après une panique du récepteur sur le worker de service, une attente que le récepteur demande au tour suivant rend `task.wait_on_worker`, jamais `task.wait_inside_task` ; faute : sans le garde, la marque reste `OutsideTask` puis la frontière la laisse) ; `a_stop_without_wait_says_it_once` et `a_start_without_wait_says_it_once` (la ligne `info` des points 3 (d) et 17, lue au journal, une fois) ; `a_task_run_inline_that_panics_gives_its_slot_back` (files pleines : `run_inline`) et `a_child_run_now_that_panics_gives_its_slot_back` (`graph/api.rs`, `RunNow`) ; les essais des points 18 à 23. Une panique dans un garde ne se teste pas (point 7). **Accords des essais** (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, arrêt de l'implémenteur de `tasks-fin-sans-blocage`) : (1) **la plus petite réserve** : « `task.boxed_task_slots` réglé petit » et « une réserve d'une place » se lisent « la plus petite réserve que le réglage admet » : `task.boxed_task_slots` réglé au minimum de sa plage, lu dans sa déclaration (`TaskSettings::BOXED_TASK_SLOTS_RANGE`, 64 aujourd'hui ; jamais un nombre écrit dans l'essai), et k est ce minimum. `the_reserve_keeps_its_count_after_panics` joue 3k tâches qui paniquent, chacune attendue, puis k tâches postées d'un coup, toutes acceptées. `outcome_of_a_panic_overwritten_reads_outcome_lost` : A panique ; les k − 1 places qui la suivent dans la liste libre (premier entré, premier sorti) prennent chacune une tâche qui revient, attendue (`Done`) ; puis B prend la place de A et panique ; **puis C reprend à son tour cette même place, après k − 1 tâches qui reviennent, attendues (`Done`), comme avant B** (retouche du 2026-12-01, majeur M1 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité) : la liste libre étant une file, premier entré, premier sorti, la place de B revient en tête après ces k − 1 tâches, dans l'ordre même qui fait prendre à B la place de A, ce que la lecture de A prouve ; C revient et rend `Done` : un mot de panique resté dans une place ne fausse pas l'issue d'une tâche suivante de la même place (le mot de B est plus petit que la génération de C plus un), ce que C prouvait avec une seule place, et qu'une place jamais servie ne prouverait pas ; les lectures de A et de B ne changent pas ; **fautes posées** : celles d'avant (un mot qui ne monte pas, ou lu avant la génération), et une lecture qui dit « perdue » toute place dont le mot n'est pas nul → C ne rend pas `Done`, vue rouge une fois par l'auteur puis retirée. (2) **`reserve_task_end_allocates_nothing` est tenu par l'essai existant `l2_no_allocation::a_warm_scheduler_allocates_nothing`** (`crates/t3dd_tasks/tests/l2_no_allocation.rs`), qui porte ce rôle sous le nom que lui donnent ce point et le point 11 ; aucun fichier d'essai neuf. Vérifié sur le code du lot (tête `e30b3453`) : ses tâches sont à charge fixe (`spawn_fixed`) et passent par la réserve (`TaskPool::put`, puis `run_found` → `run_pooled`), donc par `TaskEnd` sur le retour, et par `BlockingPlace` et `RunningMark`, sur les workers de frame et de service comme sur le fil attaché qui joue par `pump` ; 80 000 tâches comptées après échauffement, par le compteur d'allocations de tout le processus, dans un programme d'essai à lui seul ; il rend zéro. Une tâche en boîte ne s'y prête pas (sa boîte est allouée par son poseur, hors de la frame, §3.5), et une place bloquante ne change que d'une décrémentation atomique. **Faute posée**, vue rouge une fois par l'auteur puis retirée : une allocation dans le code de fin du retour (`end_task`) → des octets comptés. **Accord de deux essais** (accord du 2026-12-01, arrêt du second relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : (1) **`a_panicking_destructor_at_rest_gives_the_search_back` n'est pas dû** : son chemin n'existe pas (point 5, accord du même jour : `graphs.at_rest` ne joue aucun destructeur de l'application, et la tâche de retrait n'est jouée qu'après `searching.stop(Found)`), si bien qu'aucune faute ne le ferait tomber : sans le garde `Searching`, le compte serait rendu de même par `stop(Found)`, rien ne paniquant avant. La règle qu'il visait, le garde (e) du point 8, est tenue par `a_panic_out_of_a_wait_gives_its_search_back`, par le gardien du temps (`keep_time`, ou le tir dû joué juste après le parc, `run_due`), la seule voie du code de l'application dans une attente comptée, et cet essai tombe sans le garde ; rien de ce que la personne obtient ne se perd : un fil attaché qui attend ne joue aucun destructeur de corps entre son réveil et sa recherche. (2) **`a_child_run_now_that_panics_gives_its_slot_back` se garde, sur la règle que ce chemin tient vraiment** : pour un enfant de nœud, `TaskEnd` n'agit pas au déroulement (la panique est attrapée dans `run_pooled` et rendue au nœud, point 7 (d)) : le retirer ne fait rien tomber, et la place revenait déjà à la base. Ce que le chemin `RunNow` doit tenir est le point 7 (d) : la panique de l'enfant joué sur place reste celle de son nœud, sa place revient, et le nœud finit. **L'essai**, dans `tests/l2_task_ends.rs` (au lot ; s'il faut un accès de la crate pour remplir les files, dans le module d'essai de `participant/worker.rs`, au lot) : les files remplies comme pour `a_task_run_inline_that_panics_gives_its_slot_back`, leurs tailles lues dans la déclaration des réglages, jamais un nombre écrit dans l'essai ; un nœud dont l'enfant, posté par `spawn_child`, est joué sur place (`Route::RunNow`) et panique ; l'exécution finit dans `LIMIT` (la fin guettée par une lecture bornée, `until`, jamais par une attente bloquante, et l'arrêt de l'essai sans attendre l'exécution laissée en vol par la faute), la panique comptée à son nœud (son issue selon la règle du §3.24 pour l'origine du nœud), et `pool_in_use` revient à zéro. **Faute posée** : la protection d'un enfant de nœud retirée dans `run_pooled` (un enfant joué comme une tâche sans nœud) → la panique sort de `spawn_child` avant que l'enfant rende son unité au nœud, et ni le nœud ni l'exécution ne finissent dans `LIMIT`. Vue rouge une fois par l'auteur, puis retirée ; si elle ne tombe pas, l'auteur s'arrête et le dit | §12 |
| 14 | **Le lot `tasks-fin-sans-blocage`** (un seul : les fichiers le permettent). **Fichiers possédés** : `crates/t3dd_tasks/src/participant/scheduler.rs` (`stop_workers` et son commentaire, `StopReport`), `participant/worker.rs` (`run_pooled`, `run_found`, `in_task_zone`, `worker_main`, `run_due` sur le worker), `participant/attached.rs` (`wait_for`, `Searching`, `wait_task`), `participant/caller.rs` (`outside_task`), `participant/perf_hint.rs` (`serve_perf_hint`), `participant/throttle.rs` (la seule lecture des rôles de l'étalonnage dans `maybe_launch`, et l'essai du point 17), `participant/error.rs` (deux codes), `src/fixed.rs` (le mot de panique de la place, sa lecture), `src/graph/table.rs` (la seule fonction `unregister_port`), le fichier d'essai neuf `crates/t3dd_tasks/tests/l2_task_ends.rs` (et une ligne dans `tests/l2_threads.rs`, l'essai de l'amendement 32 point 3), la page `docs/manual/scheduler.md`. **Fichiers ajoutés par la reprise** (M7, points 18 à 21 ; seconde conformité : réserve 1 ; troisième conformité : R2′, qui retire `src/graph/run.rs` et `src/priming.rs`, gagnés pour le seul effacement de la marque, devenu inutile ; `src/graph/run.rs` revient au lot pour la seule issue d'une exécution qui échoue, avec `src/graph/table.rs` (`OutcomeWords`) et `src/graph/spec.rs` (l'export de `NodeOrigin`), point 25 ; le numéro de la panique vit dans `src/diagnostics.rs`, le crochet installé toujours dans `participant/scheduler.rs`, `Scheduler::start_with`, par où passe aussi `Scheduler::start` ; m-l de la quatrième lecture) : `src/participant/rest.rs` (son modèle `loom`, et les fonctions génériques de la sortie du worker et de la pose de l'attendeur, point 20), le fichier d'essai neuf `crates/t3dd_tasks/tests/l2_panic_hook_replaced.rs` (point 21 (a)), `src/job.rs` (la seule fin de `run_step`, point 18), `src/timer.rs` (`fire` et `fire_case`, point 19), `src/counters.rs`, `src/diagnostics.rs`, `src/commands/topics.rs` et `src/commands/declared.rs` (le compte `worker_panics` et le sujet `task.worker_panicked`, point 21), et, par exception, `crates/t3dd_engine/src/stop.rs` (le seul appel de l'arrêt de l'hôte, la documentation de `StopReport::workers_left` et les commentaires qui nomment l'arrêt de l'hôte ; amendement 34 point 20, accord du 2026-12-01, inséré le même jour, mineur m6 de la conformité de ces accords, validation par DEC-233 après sa conformité ; point 20 ; demande à `core.md`, point 20). **Dépend de** : la fusion de `core-L6` (sa branche touche `scheduler.rs` — `stop_workers` —, `fixed.rs`, `worker.rs`, `error.rs`, `job.rs`, `timer.rs`, `participant/mod.rs`) : le lot part de `develop` après elle, et garde ce que `core-L6` met dans `stop_workers` et dans `job::drop_left` ; avec `tasks-travaux-panique` (`job.rs`, `tests/l4_jobs.rs`), le second des deux à partir reprend `develop` après la fusion du premier (sa promesse et la frontière du point 8 se complètent, dans un ordre ou l'autre) ; `core-L7b`, pas fusionné, a une exception sur `scheduler.rs` (`Scheduler::control`), et `arret-garde-travail` touche l'arrêt de l'hôte : avec chacun, le second à partir attend la fusion du premier. `ordonnanceur-L5` est fusionné. **Critère de fin** : `tools/check.sh` ; chaque essai des points 13 et 17 à 23 (et des points 24, 25 et 29, avec l'essai `stop_here_waits_for_a_task_under_way` du point 20 ; inséré le 2026-12-01, mineur m7 et majeur M2 de la conformité des accords de ce jour, validation par DEC-233 après sa conformité) vu rouge sur sa faute posée ; la lecture du code machine du point 10 ; les sites du point 8 (b) non couverts, lus et rapportés ; la liste des fonctions de la crate qu'une tâche appelle, lues, jointe au compte rendu, et chaque panique possible au milieu d'un protocole changée en valeur d'erreur (point 21 (a) ; m-h de la troisième conformité). **Accord des paniques relevées** (accord du 2026-12-01, arrêt du relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : « chaque panique possible au milieu d'un protocole » se lit avec la règle de code que le point 21 (a) applique (`docs/regles/07-conventions-rust.md`, PIL-6 : aucune panique sur un chemin du moteur, « sauf invariant démontré et commenté ») : **est possible** une panique qu'une entrée, un réglage, un moment ou le code de l'application peut provoquer : elle devient une valeur d'erreur avant la fusion ; **ne l'est pas** le contrôle d'un invariant que le protocole de la crate démontre, ni un indice dont la borne est démontrée, quand la démonstration est écrite au site et redite au compte rendu : un tel contrôle ne tombe que sur un défaut de la crate, et une panique y est alors la bonne réponse, en build de débogage seulement : le défaut se voit au journal (`error`) ; atteint depuis une tâche, il est compté comme une panique de l'application, et ce qu'il tient (une place prise, un jeton) n'est pas rendu, ce qu'un défaut de la crate seul peut causer ; dans le jeu livré, le contrôle n'existe pas, et un tel défaut serait une perte silencieuse. **Les sites du relais** (tête `9f6ddff8`), chacun tranché : (a) `src/lane.rs`, `EngineLane::hold_head` (`debug_assert!`, la tête remise) : **hors du champ de ce point** : seul `drain` l'appelle, joué par `run_drain`, un jeton que joue un participant (`run_found`), jamais une fonction qu'une tâche appelle ; une panique y traverse sans garde ni marque, et n'est pas reprise (point 21 (c)) ; il reste, son invariant commenté au site (la tête prise par ce vidage, sous le drapeau), et va avec le site (2) du point 22 au lot `tasks-voies-panique`, dont le garde du vidage rend la voie quelle que soit la panique ; ce garde ne marque « application » que l'appel de l'élément, comme `Departure` au point 19 : le contrôle de `hold_head` reste une panique du moteur, jamais reprise (point 21 (c)). (b) `src/job.rs`, `put_work` (`debug_assert!`) : atteint depuis une tâche par `start` (`JobSpawner::spawn_job`, et `BackgroundRunner::spawn` de `JobRunner`) : **reste** : la place vient de `claim`, qui la prend dans la liste libre, où seul `end` la remet, une fois son travail sorti (`run_step` le sort avant le pas ; à l'arrêt, `drop_left` et `let_go_at_the_stop`, point 18) : elle est vide, ce que disent déjà les documentations de `put_work` et de `start` ; l'auteur le vérifie en lisant chaque appel de `end` ; s'il en trouve un qui rend une place encore pleine, la panique est possible, et la règle ci-dessus s'applique. (c) `src/job.rs`, la liste des pauses (`debug_assert!`, dans `run_step`) : **hors du champ** (un jeton, hors de la protection du pas, donc non repris, point 21 (c)) et **reste** : la liste a une case par place (`paused`, de capacité `total`), et une place n'y entre qu'une fois (`listed.swap`), commenté au site. (d) De la même famille, non relevé par le relais : `src/job.rs`, `EngineShelf::push_list` (`debug_assert!`), atteint depuis une tâche par un poste de fond (`post_background`, par `start` ou par une voie) : **reste** : seuls des jetons y passent (travaux, voies, retrait), au plus un en vol par travail et par voie, plus un pour le retrait, et chaque liste a cette capacité (`Resumes::new`), commenté au site. (e) `src/participant/post.rs`, `shared.slots[place]` dans `route` : **reste** : la garde du même bras (`serves_frame`) vient de lire `shared.slots.get(place)` sur la même tranche, qui ne change pas de taille après le démarrage (`Box<[ParticipantSlot]>`) ; l'écrire en `get` ajouterait une branche au chemin de chaque poste, qui demanderait sa propre lecture du code machine, pour une branche qui ne peut pas être prise ; les indices `[band.index()]` du même bras tiennent de même (des tableaux de `Band::COUNT`) ; sa démonstration s'écrit en une ligne de commentaire au site, au-dessus de `shared.slots[place]`, par une exception de fichier pour cette seule ligne. (f) `src/job.rs`, `resumes.lists[at]` et `resumes.counts[at]` : **restent** : `at` vient de `resume_index`, l'une de cinq constantes, chacune plus petite que `RESUMED_SHELVES`, ce que vérifie un bloc constant à la compilation, et les deux tableaux ont cette taille ; leur démonstration s'écrit en une ligne de commentaire au site, dans `post_background` et dans `take_shelf` (une ligne chacune), par une exception de fichier pour ces seules lignes. (g) `src/sleep.rs`, `Sleep::end_search` (`debug_assert!`), atteint depuis une tâche par `post` (`notify`, puis `wake_one` ou `wake_worker`, qui l'appellent après leur `begin_search`) : **reste** : chaque fin d'une recherche suit son début par le même appelant, si bien que le compte qu'elle baisse n'est pas nul, ce que dit déjà le message du contrôle ; joué aussi par la chute de `Searching` (point 8 (e)) pendant un déroulement, il y arrêterait le processus (une panique pendant une panique), en build de débogage et sur un défaut de la crate seulement : le côté sûr pour un compte faux que rien ne rendrait. (h) `src/job.rs`, `shared.slots[participant]` dans `run_step`, et `src/participant/perf_hint.rs`, `shared.slots[..shared.worker_places]` dans `serve_session` : **hors du champ** (un jeton ; le service du conseil au repos, sous le garde (i)) et **restent** : `participant` est la place du participant qui joue, et les places des workers sont les premières des places de participants (`worker_places` vaut le nombre de workers, et `slots` en a autant, plus les places des fils attachés, `participant/scheduler.rs`) : des bornes de structure. **La liste (a) à (h) n'est pas close** : l'auteur y ajoute chaque site que sa lecture trouve, tranché par la même règle ; il y redit aussi, avec leur démonstration, les refus tus de la même famille (`end`, `free.push` ; `retire`, `retired.push`). **Aucun site ne change donc de forme dans ce lot** ; seules les démonstrations de (e) et (f) s'écrivent au site, par les exceptions ci-dessous ; l'auteur joint au compte rendu la liste des fonctions lues et, pour chaque site, son issue (valeur d'erreur, reste, hors du champ) et sa démonstration en une phrase (pour (b), les sept appels de `end` lus) ; une panique possible qu'il trouverait encore devient une valeur d'erreur dans ce lot, par une exception de fichier demandée avant le code. **Exceptions de fichier ajoutées** : `src/timer.rs`, la seule ligne de l'attribut au-dessus de `TimerWords::end_fire` et une phrase de sa documentation (point 19, accord du même jour) ; `src/participant/post.rs`, une ligne de commentaire au-dessus de `shared.slots[place]` dans `route` ; `src/job.rs`, une ligne de commentaire dans `post_background` et une dans `take_shelf` (retouche du 2026-12-01 après la conformité de ces accords, M2, écrite par l'architecte, validée par DEC-233 après sa conformité) ; **par l'accord des paniques du troisième relais, ci-dessous** (écrit par l'architecte, validé par DEC-233 après sa conformité) : `src/lane.rs`, `LaneConfig` (le champ `max_lane_capacity` et sa documentation), la documentation de `LaneSpec::capacity`, `LaneTable` (un champ, la plus grande capacité, et son calcul dans `new`), `LaneTable::apply`, `open_lane`, la fonction neuve `most_lane_capacity`, la constante `QUEUE_SLOT_OVERHEAD_BYTES` et son bloc constant, et un module d'essai neuf, `capacity_tests` ; `src/output.rs`, `with_capacity` et `grow` et leur documentation, le garde privé neuf `Regrowing`, deux essais de son module d'essai ; `src/job.rs`, `demote_on_overruns`, la fonction neuve `count_overrun` et un module d'essai neuf, `overrun_tests` ; `src/commands/settings.rs`, le champ `max_lane_capacity` de `TaskSettings` et la ligne qui le passe à `LaneConfig` ; `src/participant/scheduler.rs`, la seule ligne de `Scheduler::apply` qui appelle `LaneTable::apply` ; `src/participant/check.rs`, une ligne de `check_tables` et le champ dans la déconstruction de `LaneConfig` ; `src/participant/error.rs`, un troisième code, `task.lane_too_large` (sa variante, son entrée dans `ALL`, son texte) ; `tests/l4_lanes.rs`, un essai ; `tests/l5_settings.rs`, une ligne (le nom du réglage) ; `src/participant/scheduler.rs` et `src/opener.rs`, la ligne `# Errors` de `open_lane`, le code `task.lane_too_large` ajouté ; `crates/t3dd_module/src/opener.rs`, la même ligne de `ModuleOpener::open_lane`, par exception de crate, une ligne de documentation (accord des paniques du troisième relais, M2 de sa conformité ; demande à `core.md`, comme pour `crates/t3dd_engine/src/stop.rs`) ; `src/graph/body.rs`, une ligne de commentaire au site (i), dans `plan_word` (m6) ; une ligne de plus qu'exigerait le compilateur pour ces seuls changements se demande avant le code. **Accord des paniques du troisième relais** (accord du 2026-12-01, arrêt du troisième relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; repris le 2026-12-02 après sa conformité (`.claude/worktrees/comptes-rendus/conformite/accords-tasks-fin-sans-blocage-arrets-relais-conformite-2026-12-01.md`, section « Point 14 (les trois paniques) » : M1, M2 et m1 à m6 versés mot pour mot ; écrit par l'architecte, validé par DEC-233 après la seconde lecture de sa conformité, propre, ses retouches n1 et n2 versées) ; accord de défaut, aucune promesse retirée, DEC-264 ; `.claude/worktrees/comptes-rendus/tasks-fin-sans-blocage-relais-3-compte-rendu-2026-12-01.md`, arrêt 2 ; code lu à `92905194`, ces fichiers inchangés à `19e19417`) : trois sites neufs, chacun **possible** au sens de la règle ci-dessus, changés **dans ce lot**, comme le veut la phrase « une panique possible qu'il trouverait encore » ; les sites (a) à (h) gardent leur issue ; (i) à (l), ajoutés par le relais, ne sont pas relus ici ; depuis la conformité (2026-12-02, m6) : (i) : sa démonstration (`ready` refuse avant, `task.graph_too_large`) s'écrit en une ligne de commentaire au site, par exception de fichier ; (j) à (l) restent tels que le relais les tranche. **(m) `src/lane.rs`, `open_lane`** : **possible** : `LaneSpec::capacity` est une entrée de l'application (jusqu'à 2³² − 1) ; la file (`BoundedQueue`, sur la file à places fixes de `crossbeam-queue` 0.3.14, lue à la version du fichier de verrouillage) réserve toutes ses places par une collecte en tranche, qui panique (« capacity overflow ») dès que les places dépassent `isize::MAX` octets, donc sur une cible 32 bits au-delà de quelques dizaines de millions d'éléments ; sur toute cible, une place que l'allocateur refuse arrête le processus (`handle_alloc_error` : « print a message to standard error and abort the process », et « Future versions of Rust may panic by default instead », documentation de la bibliothèque standard, lue le 2026-12-01, https://doc.rust-lang.org/std/alloc/fn.handle_alloc_error.html) ; et l'allocation suit le passage du cas à `OPENING` : le cas reste perdu. **Issue (1), la forme** : (i) un réglage neuf, **`task.max_lane_capacity`** (entier ; défaut 1 048 576, `machine = none` ; provenance : raisonnement : la file d'une voie est réservée en entier à son ouverture ; un million d'éléments en attente dépasse l'usage d'un module (celles du dépôt en demandent de 1 à 64) ; le réglage refuse, avant toute allocation et sur tout système, une capacité absurde ; bornes 1 à 4 294 967 295 ; unité : éléments ; portée P ; prise d'effet immédiate pour les voies ouvertes ensuite (une voie ouverte garde sa file) : `LaneTable` garde la plus grande capacité dans un `AtomicU32`, calculée par `most_lane_capacity` dans `new` et dans `LaneTable::apply`, qu'appelle `Scheduler::apply` à côté de `shared.timers.apply`, comme `TimerConfig` porte `task.max_timers` au démarrage et sa tolérance à chaud ; lue par une lecture relâchée à chaque ouverture, hors de l'image), porté par `LaneConfig` (le champ `max_lane_capacity`) et vérifié dans ses bornes par `check_tables` ; ce point tient lieu de sa ligne au §9 et du champ au `LaneConfig` du §4 ; (ii) **la plus grande capacité d'une voie**, calculée au démarrage et à chaque application du réglage (i) par une fonction pure, `most_lane_capacity(setting: u32, address_bytes: usize, slot_bytes: usize) -> u32`, et gardée dans `LaneTable` : le réglage, dans ce que l'espace d'adresses de la cible tient (`isize::MAX` octets divisés par l'empreinte majorée d'une place de la file : la taille de l'élément plus 16 octets, le tampon de 64 bits de la place et son alignement, une constante de structure lue dans le code de la bibliothèque à la version du fichier de verrouillage, comme la documentation de `BoundedQueue` le fait pour ses ordres de mémoire) : la même règle sur toutes les cibles (DEC-148), rien n'est bridé sur 64 bits, où le réglage seul borne, et rien ne panique sur 32 bits, quel que soit le réglage ; `slot_bytes` est l'empreinte déjà majorée, comptée par l'appelant : `size_of::<LaneItem>() + QUEUE_SLOT_OVERHEAD_BYTES`. `QUEUE_SLOT_OVERHEAD_BYTES` (16) est une constante nommée de `lane.rs`, commentée : le compteur de 64 bits d'une place de `crossbeam-queue` 0.3.14 et l'alignement d'un élément aligné sur 8 octets au plus. Un bloc constant vérifie `align_of::<LaneItem>() <= 8`. Sa place juste, à côté de `BoundedQueue` dans `t3dd_collections`, est un écart suivi dans `docs/plan/ETAT.md` ; (iii) **l'ordre dans `open_lane`** : le refus de l'arrêt, puis la capacité comparée à cette borne, puis la file faite, **avant** de prendre un cas ; puis le cas pris par l'échange atomique et la file posée ; table pleine, la file faite est lâchée et `task.lane_table_full` rendu : aucun refus ni aucune panique de l'allocation, aujourd'hui ou dans une version future de la bibliothèque standard, ne laisse un cas à `OPENING`. **La valeur d'erreur** : `TaskError::LaneTooLarge { capacity, most }` (deux `u32`, l'erreur reste petite et `Copy`), code neuf **`task.lane_too_large`**, à la liste fermée du §4, dans `participant/error.rs` (un troisième code au lot) ; `TaskError` étant `#[non_exhaustive]`, aucune autre crate ne change. **Ce que voit l'appelant** (`Scheduler::open_lane`, `TaskOpener::open_lane`) : ce refus, dont le texte dit la capacité demandée, la plus grande admise ici et le remède : demander moins ; relever `task.max_lane_capacity` aide seulement quand `most` est ce réglage, et le texte dit que l'espace d'adresses de la cible peut borner plus bas ; rien n'est tenu. **Coût** : une comparaison et une lecture relâchée par ouverture, hors de l'image ; une ouverture refusée pour une table pleine fait puis lâche sa file (hors de l'image, rare) ; rien sur `push`, le vidage, une tâche ni une image. **Essais** : `a_lane_past_its_most_capacity_is_refused_and_keeps_its_case` (`tests/l4_lanes.rs` : une table d'un cas, `task.max_lane_capacity` à 8 ; une voie de 9 est refusée `task.lane_too_large`, avec 9 et 8 ; puis une voie de 8 s'ouvre dans le même cas ; fautes, chacune seule : le refus retiré → la voie de 9 s'ouvre ; le refus placé après l'échange qui prend le cas → la voie de 8 reçoit `task.lane_table_full` ; puis, la voie de 8 fermée et le réglage porté à 9 par `Scheduler::apply`, une voie de 9 s'ouvre ; faute : la ligne de `Scheduler::apply` retirée → `task.lane_too_large`) ; `a_lane_queue_fits_the_address_space` (module d'essai neuf, `capacity_tests`, de `src/lane.rs` : pour l'espace d'une cible 32 bits, `i32::MAX` octets, et une place de 72 octets, `most_lane_capacity` rend la plus grande capacité dont la file tient, la suivante non ; un réglage plus petit l'emporte ; sur une cible de 64 bits, l'espace de la cible et l'empreinte de la place de cette crate rendent le réglage ; faute : la fonction rend le réglage seul → le cas 32 bits tombe). La file faite avant le cas ne se provoque pas sur une machine 64 bits (aucune allocation sous le réglage n'y panique) : l'auteur dit au compte rendu l'avoir lue dans le code. **(n) `src/output.rs`, `BlockOutput::with_capacity` et `grow`** : **possible** : `cases` est une entrée de l'application ; chaque case tient au moins une ligne de 128 octets (`CacheAligned`) ; la collecte de `with_capacity` et `reserve_exact` dans `grow` paniquent quand les cases dépassent `isize::MAX` octets (« Panics if the new capacity exceeds `isize::MAX` bytes », documentation de `Vec::reserve_exact`), donc sur 32 bits dès 2²⁴ cases ; sur toute cible, une place que l'allocateur refuse arrête le processus (même renvoi qu'en (m)) ; dans `grow`, la panique suit `mem::take` : les cases gardées sont perdues ; `with_capacity` ne laisse rien à moitié. **Ce que le design promet déjà quand `make` panique pendant `grow`** : la sortie est à celui qui la tient (§3.18) ; la crate ne tient ni place, ni verrou, ni marque autour de l'appel de `make`, et le point 21 (b) laisse à l'application l'état de ce qu'elle tient : rien n'est dû. Ce point ajoute pourtant, sans coût, que les cases gardées ne sont plus perdues : c'est le `mem::take` de la crate qui les perdait, pas l'application. **Issue (1), la forme** : (i) `grow` : rien si `cases` ne dépasse pas la capacité ; sinon les cases sortent dans un vecteur tenu par un garde privé, `Regrowing`, qui, à sa chute, quelle qu'en soit la cause (retour, refus, panique de `make`), remet dans la sortie les cases qu'il tient ; la place est demandée par `try_reserve_exact` **avant tout appel de `make`** (« If the capacity overflows, or the allocator reports a failure, then an error is returned », documentation de `Vec::try_reserve_exact`, lue le 2026-12-01, https://doc.rust-lang.org/std/vec/struct.Vec.html ; `Vec::try_with_capacity` n'est pas stable, d'où une sortie vide puis `grow`) ; refusée, rien n'est fait : la sortie garde ses cases, leurs valeurs et sa capacité ; accordée, les cases neuves sont faites par `make` ; une panique de `make` laisse les cases gardées et celles déjà faites, la capacité entre l'ancienne et la demandée ; (ii) `with_capacity` : une sortie vide (une tranche vide, sans allocation), puis `grow` ; sa place refusée, la sortie a une capacité nulle ; (iii) **les signatures du §4 ne changent pas** (`grow` rend toujours `()`, `with_capacity` `Self`) et `OutputError` n'a pas de variante neuve : un `Result` rendu par `grow` serait un résultat à lire (`unused_must_use` est refusé dans l'espace de travail) et casserait `t3dd_ecs` et `t3dd_frame`, hors du lot ; une variante neuve casserait la correspondance complète de `t3dd_ecs` (`deferred/reduce.rs`, `output_error`). **La valeur d'erreur** : le refus se lit au tour : `begin` au-delà de la capacité rend `NeedsGrowth { wanted, capacity }` (`task.output_needs_growth`, code existant) ; la documentation de `with_capacity` et de `grow` le dit, et que `make` n'est pas appelé quand la place est refusée. **Ce que voit l'appelant** : tous les appelants du dépôt font grandir puis commencent le tour ; `ReduceInOrder::begin` de `t3dd_ecs` rend `EcsError::Full`, le début des écritures différées `EcsError::Busy`, une lecture fausse d'une place refusée, hors du lot : un écart suivi dans `docs/plan/ETAT.md` jusqu'à un lot de `t3dd_ecs` ; la publication de `t3dd_frame` `NeedsGrowth`, et la mémoire qu'elle compte (`room`) dit ce qui est vraiment tenu ; jamais une panique ni un arrêt du processus. Toutes les cibles suivent la même règle (DEC-148) : ce que l'espace d'adresses ou l'allocateur ne donne pas est refusé, et rien n'est bridé. **Coût** : aucun sur une tâche ni une image (`grow` et `with_capacity` sont hors du régime établi) ; la même allocation qu'avant ; la chute du garde est le déplacement que `grow` faisait déjà. **Essais** (module d'essai de `src/output.rs`) : `an_output_refused_its_room_stays_whole` (un élément de `isize::MAX / u32::MAX + 1` octets, taille tirée de la largeur des adresses pour que l'essai compile et tombe sur le même refus sur toute cible ; `with_capacity(u32::MAX, …)` puis `grow(u32::MAX, …)`, avec un `make` qui panique s'il est appelé : capacité nulle, `room` nul, `begin(1)` rend `NeedsGrowth { wanted: 1, capacity: 0 }` ; fautes, chacune seule : la collecte d'avant dans `with_capacity`, ou `reserve_exact` dans `grow` → l'essai panique, « capacity overflow ») ; `a_panicking_make_keeps_the_cases_of_an_output` (deux cases écrites 7 et 9 ; `grow(4, …)` dont le second `make` panique, sous `catch_unwind` : la capacité vaut 3, puis `begin(2)` et la lecture dans l'ordre rendent 7 et 9 ; faute : le garde retiré → capacité nulle, `NeedsGrowth`). Si le compilateur refuse le type de l'élément du premier essai, ou si l'essai déborde de la pile, l'auteur s'arrête et le dit, sans autre forme. **(o) `src/job.rs`, `demote_on_overruns`** : **possible** : un moment, joint au code de l'application et à un réglage : 2³² dépassements de suite d'un même travail, chacun un pas plus long que le budget d'un pas ; au plus petit budget que `task.background_step_budget_fraction` admet (1/1024 de la période de l'image), à 240 images par seconde, un pas qui dépasse dure environ 4 µs, soit environ cinq heures de pas qui dépassent ; en build de débogage, `+ 1` panique alors dans `run_step`, après le pas, hors de sa protection : un jeton, non repris (point 21 (c)) : le worker finit et la place du travail reste tenue ; dans le jeu livré, le compte revient à zéro sans autre effet (le travail est déjà au service, `demoted` levé). **Issue (1), la forme** : le compte sature (`saturating_add(1)`), dans une fonction neuve `count_overrun(held: &JobPlace) -> u32` (lit le compte, ajoute un en saturant, l'écrit, rend la rangée) qu'appelle `demote_on_overruns` ; la rangée reste à 2³² − 1 tant que les dépassements durent, et le passage au service se fait une fois, comme avant. Il n'y a rien à refuser : le compte borné est la réponse juste, sans valeur d'erreur ; rien ne change pour l'appelant ni pour le journal (sa ligne, une fois, au passage au service). **Coût** : une instruction de plus (le choix de la saturation), sur la seule branche d'un pas qui dépasse ; rien sur un pas qui ne dépasse pas, une tâche ni une image. **Essai** : `a_row_of_overruns_saturates` (module d'essai neuf, `overrun_tests`, de `src/job.rs` : une place neuve, son compte posé à 2³² − 1 ; `count_overrun` rend 2³² − 1 et le compte y reste ; faute : `+ 1` → l'essai panique, les essais tournant avec le contrôle des débordements). **Alternatives écartées** : pour (m), un constructeur de `BoundedQueue` qui échoue sans paniquer (la file de `crossbeam-queue` 0.3.14 n'en a pas : sa construction collecte ses places), une borne haute du réglage à ce que tient une cible 32 bits (elle briderait les autres cibles, DEC-148, alors qu'on ne bride qu'à l'export), le seul refus par l'espace d'adresses, sans réglage (une capacité absurde arrêterait encore le processus sur 64 bits, et le refus ne se verrait par aucun essai sur la machine de mesure) ; pour (n), un `Result` sur `grow` ou `with_capacity`, ou une variante neuve d'`OutputError` (dits en (iii)). **Ce qui revient à l'agent qui conduit** : la ligne de plan de ce lot (ses fichiers, ces cinq essais à son critère de fin) ; une phrase de `docs/manual/scheduler.md`, page du lot, pour le réglage, le refus de `open_lane` et la place refusée de `BlockOutput` ; à dire au rapport de chantier : le réglage neuf, son défaut et le code neuf | §14 |
| 15 | **Ce qui est accordé en place** dans le corps : le §3.10 (une ligne de la table pour l'arrêt, une phrase pour ce que reçoit qui attend une tâche de la réserve) ; le §3.24 (un paragraphe « 1 bis », la fin d'une tâche de la réserve et le worker qui survit) ; le §4 (le commentaire de `stop`, et les codes `task.task_panicked` et `task.outcome_lost` à la liste fermée) ; le §12 (une ligne de la table de la seconde passe) ; le §3.25 point 3 (une phrase : la première mesure d'un démarrage qui n'attend pas, point 17) ; et, par la reprise : le §4 (`stop_here`), le §3.24 « 1 bis » (ce que la frontière reprend), le §9 (`task.status` et `task.worker.list` avec `worker_panics`, le sujet `task.worker_panicked`, la portée de `task.panic.on_system`). Chacun porte « amendement 34 » | §3.10, §3.24, §3.25, §4, §12 |
| 16 | **Alternatives rejetées.** (a) **Attraper chaque tâche de la réserve** (`catch_unwind` dans `run_pooled` pour toute tâche) : la vraie raison est le coût par tâche (la fermeture passe par le cadre de la capture à chaque tâche) ; la panique d'un fil attaché pourrait être relancée vers son appelant (`resume_unwind`), si bien que ce n'est pas une raison ; une frontière par worker fait survivre le worker sans rien payer par tâche. (a′) **Remplacer le worker mort par un neuf**, qui repartirait d'un état propre : il faudrait d'abord rendre sa place, son rôle de gardien et ses comptes depuis un destructeur (les mêmes gardes), puis créer un fil hors de toute application de la topologie (une allocation et un appel au système pendant le jeu) ; et l'état que l'application a laissé ne serait pas plus propre pour autant : il est à elle (point 21) ; écarté. (b) **Une borne à l'attente de l'arrêt** (un réglage) : une attente de soi-même ne finit pas avec le temps ; la borne ne ferait que rendre l'arrêt en retard, le fil toujours en place. (c) **Garder la place de la réserve jusqu'à ce que son attendeur ait lu l'issue** : un état de plus dans le protocole de l'attendeur, avec son modèle, une place perdue si l'attendeur se déroule avant de lire, pour un cas qui demande deux paniques dans une même place ; il ne rendrait pas exact un lecteur qui arrive après la fin. (d) **Laisser mourir le worker en rendant sa place par un garde** (comme un fil dédié, amendement 30 point 9) : la famille perd un worker pour toute la session, et le rôle de gardien, les comptes de recherche et la marque de repos devraient être rendus depuis un destructeur de toute façon ; la survie coûte les mêmes gardes et garde le nombre de la règle | §11 |
| 17 | (**tranché par l'agent qui conduit le 2026-11-30 : option 1** ; la règle « pas d'attente dans une tâche » vaut partout, sans exception écrite) **Le démarrage demandé depuis une tâche ou sur un worker suit la même règle que l'arrêt** (point 4 (h)). (a) **Les trois conditions** : dans `calibrate_at_start` (`participant/scheduler.rs`), les trois lectures de `caller_may_block()` (l'attente des workers de frame prêts, l'attente de la fin de l'étalonnage de la rotation, la mesure du rapport des niveaux jouée et lue par le fil qui démarre) deviennent `may_wait`, la règle du point 3, lue une fois au début. Sans attente, le démarrage fait ce que fait aujourd'hui un appelant qui ne peut pas attendre : il pose les rôles de l'étalonnage, ouvre la porte, réveille ses workers, étalonne la longueur de la boucle de la sonde sur son propre fil (un calcul, pas une attente), relit le facteur et réserve les places de la mesure, puis revient ; l'étalonnage de la rotation se fait entre les deux workers de frame sans lui, et la rotation garde, jusqu'à sa fin, la valeur qu'elle a pour un appelant qui ne peut pas attendre. (b) **La mesure du rapport des niveaux** : aujourd'hui, sans attente, elle n'est ni jouée ni demandée. **Elle est demandée** : quand des workers existent et que la topologie l'exige (`measure_needed` : des niveaux en usage sans capacité donnée, la sonde allumée), le démarrage appelle `ask_measure`, la fonction qu'emploie déjà la remesure après une relecture de la topologie (§3.25 point 3) : la mesure est marquée demandée, sans délai. **Remise à** la première fois qu'un worker de frame, au repos, la trouve demandée, rien n'étant en vol (`maybe_launch`, déjà écrit, que seuls les workers de frame appellent : sans worker de frame, la mesure reste demandée et la sonde bloquée par `level_ratio_unmeasured`, comme aujourd'hui sur ce chemin) **et l'étalonnage de la rotation fini** : `maybe_launch` ne lance pas tant que les rôles de l'étalonnage sont posés (une lecture de plus, au repos, seulement quand une mesure est demandée), si bien que la règle du §3.25 point 3, « d'abord l'étalonnage, puis cette mesure, jamais ensemble », tient sans que le démarrage attende. **Par qui** : la mesure est jouée par les workers, comme une remesure (mêmes participants, sans le fil qui démarre ; même lecture, par le dernier qui finit ; coupée par le premier lot posé et retentée à l'intervalle suivant). **Ce que vaut le rapport d'ici là** : ce que dit déjà le §9 pour `task.throttle.level_ratio` = `auto` quand le fait `cpu.level_ratio` manque : **aucune valeur** (la forme facultative de `reglages.md` §3.3), la sonde bloquée, `cpu.throttled` absent ; un rapport posé par le projet passe devant, comme toujours ; aucun nombre n'est supposé. **Ce que l'on en voit** : `task.topology.get` dit la mesure à faire (`remeasure_pending`) et la sonde bloquée pour la raison `level_ratio_unmeasured`, jusqu'à la lecture ; le journal écrit une ligne, une fois, niveau `info`, domaine `task` : l'ordonnanceur démarre depuis une tâche ou sur un worker, il n'attend aucun de ses workers, la rotation s'étalonne et le rapport des niveaux se mesure plus tard, au repos. **Aucune promesse ne change** : le §3.25 point 3 dit déjà qu'une mesure se fait quand rien n'est en vol et que l'ancien fait (ici, aucun) reste d'ici là ; seul le moment de la première mesure, pour ce seul démarrage, passe du démarrage au premier repos. (c) **Coût** : rien dans une image ; `maybe_launch` lit une fois de plus, au repos d'un worker de frame, et seulement quand une mesure est demandée. **Essais** : `a_scheduler_started_inside_a_task_returns_and_measures_later` (une tâche d'un premier ordonnanceur en démarre un second, sur une topologie injectée à deux niveaux sans capacité, la sonde allumée, avec un fournisseur d'essai qui retient les corps de ses workers jusqu'à ce que l'essai les libère, après le retour du démarrage : le démarrage revient, puis `remeasure_pending` est vrai, puis la mesure est lue, son instant de fin posé ; fautes posées : le prédicat absent → le démarrage attend des workers retenus et ne revient pas ; `ask_measure` absent → aucune mesure n'est jamais lue) ; `a_measure_asked_at_a_start_that_did_not_wait_never_runs_with_the_calibration` (dans `participant/throttle.rs` ; un point de retenue neuf, sous `cfg(test)`, dans `calibrate` (`participant/scheduler.rs`), entre `calibrate_as_pinger` et l'effacement des rôles, son champ d'essai à côté de ceux de la mesure (`hold_launch`, `held_launch`) : le pinger retenu au milieu de l'étalonnage, un worker de frame au repos trouve la mesure demandée et ne la lance pas ; le pinger libéré, la mesure part ; faute posée : `maybe_launch` sans la lecture des rôles → la mesure part pendant l'étalonnage) | §3.10, §3.25, §9 |
| 18 | (**reprise après la conformité du 2026-11-30, B1** ; **précise** le point 3 (c)) **Un pas qui revient « continue » alors que l'arrêt est écrit ne remet pas son travail.** **Le trou, vérifié** sur la branche de `core-L6` (`job.rs`) : `run_step` sort le travail de sa place (`held.work.pop()`) avant de jouer le pas ; `job::drop_left`, joué par l'arrêt, ne vide que les places, une fois ; quand l'arrêt n'attend pas, un pas qui tourne pendant ce parcours revient `JobPoll::Continue` ou `JobStep::Continue`, remet son travail (`put_work`) et se reposte (`requeue`) ; les workers partent sans le jouer : le travail reste dans sa place, son garde ne rend jamais son issue, et le cycle registre → lanceur → état partagé → table → travail ne tombe pas. **La règle** (resserrée par la seconde conformité : le parcours `job::drop_left` ne visite que les places à étapes, `skip(commands)`) : **pour une place de commande** (`Work::Command`), que le parcours ne visite pas, rien ne change : le travail reposté tombe avec l'état partagé, comme aujourd'hui et comme à un arrêt qui attend (il ne tient qu'un `Weak` du registre) ; **pour une place à étapes** : dans le bras « continue » de `Work::Stepped`, après `put_work`, une barrière `SeqCst`, puis la lecture de l'arrêt (`shared.stopping`) ; levé, le pas ne se reposte pas : il reprend son travail de sa place (`held.work.pop()`) et, s'il l'y trouve, le lâche (son garde rend son issue) ; s'il ne l'y trouve pas, le parcours de l'arrêt l'a déjà lâché ; dans les deux cas il laisse la place comme la laisse le parcours de l'arrêt (sans `end`). **Ce que voit qui attend ce travail** (réserve 2 de la seconde conformité) : exactement ce qu'il voit d'un travail que le parcours de l'arrêt lâche, à un arrêt qui attend comme à un arrêt qui n'attend pas : l'issue que son garde rend à sa chute (amendement 30 point 14 ; `core.md`, la préparation d'un module) ; aucun code neuf. Ce que voit l'appelant d'une commande dont le travail tombe avec l'état partagé n'est pas changé par ce point, et n'est pas établi ici (`t3dd_command`). **Pourquoi aucun travail n'échappe** : l'arrêt écrit `stopping` et passe sa barrière `SeqCst` avant son parcours ; le pas pose son travail avant sa barrière `SeqCst` ; des deux barrières, l'une précède l'autre dans l'ordre total : si celle du pas vient d'abord, le parcours, venu après celle de l'arrêt, trouve le travail posé et le lâche ; sinon le pas lit l'arrêt levé ; les deux peuvent arriver ensemble, et la file d'une place, à une seule case, n'a qu'un gagnant à sa reprise : le travail est lâché une fois. Le pas qui lâche lui-même le dernier `Arc<Scheduler>` lit l'arrêt dans son propre fil, après l'avoir écrit. **Coût** : une barrière et une lecture par pas qui revient « continue » ; jamais sur le chemin d'une image (la famille de service prend les pas à tout moment, §3.13, mais un pas n'est pas un lot d'image). **La promesse de l'amendement 30 point 14 tient** : « chaque garde rend son issue, et le cycle registre → lanceur → état partagé → table → travail tombe », que l'arrêt attende ou non ; **mot pour mot**, « une fois les workers sortis » compris, quand l'arrêt attend (l'arrêt de l'hôte attend toujours, là où son fil peut attendre, `caller_may_block` ; point 20) ; **quand l'arrêt n'attend pas** (depuis une tâche ou un worker), un travail est lâché par le parcours de l'arrêt ou par le pas qui le tenait, **avant** que son worker sorte : le moment diffère, accepté par le mainteneur (DEC-278 ; exception à l'amendement 30 point 14). **Essai** : `a_step_running_through_a_stop_that_does_not_wait_gives_its_outcome` (un travail par étapes dont le pas est retenu par l'essai ; une tâche arrête l'ordonnanceur, sans attente, pendant le pas ; l'essai libère le pas, qui revient « continue » ; l'issue que le garde rend à sa chute arrive, la même qu'à un arrêt qui attend, et chaque corps du fournisseur d'essai finit ; faute posée : `put_work` sans la lecture de l'arrêt → l'issue n'arrive jamais). Lot : `tasks-fin-sans-blocage`, `src/job.rs` (la seule fin de `run_step`) | §3.13 |
| 19 | (**reprise, B2** ; **remplace** dans le point 8 (g) « le temps est tenu » par ce qui suit) **Un minuteur qui panique n'arrête pas le temps.** **Le trou, vérifié** (`timer.rs`, `fire` et `fire_case`) : `fire_case` passe le cas à « en train de tirer » (`begin_fire`), puis appelle le code de l'application ; une panique saute `end_fire` (le cas reste « en train de tirer » : un minuteur à un coup ne revient jamais, un périodique ne sonne plus et `task.timer.list` le montre armé ; `disarm` le passe à « en annulation » sans rendre la place), saute les minuteurs dus suivants de la ronde, et saute `table_changed` et `settle` de fin de ronde, alors que `take_due` a déjà retiré l'échéance (`sleep.rs`) : tous les minuteurs déjà armés se taisent jusqu'au prochain armement. **La règle** : deux gardes. (a) **Le tir d'un cas** : posé après `begin_fire`, il joue à sa chute ce que joue aujourd'hui la fin de `fire_case` : la prochaine échéance d'un périodique (`next_due`, ses périodes passées sautées et comptées), `end_fire` (le cas réarmé, ou sa place rendue pour un minuteur à un coup ou annulé) ; `fired` n'est compté qu'au retour. **L'attente de `period_after_fire` pendant un déroulement** (réserve 5 de la seconde conformité ; établi sur `timer.rs`) : elle tourne tant que le cas est « en changement de période », phase que seul `retime` pose, entre sa comparaison-échange et quelques écritures de la crate, sans code de l'application entre elles : bornée par ces écritures d'un autre fil, comme aujourd'hui sur le retour ; et elle ne panique pas (aucune panique pendant un déroulement). (b) **La ronde** : posé au début de `fire`, il joue à sa chute `table_changed` et `settle` : une échéance est toujours reposée ; les minuteurs dus que la ronde n'a pas tirés restent armés, leur échéance passée, et la ronde suivante les tire aussitôt. Sur un fil attaché gardien du temps, la panique continue vers l'appelant (point 8 (a)), le temps tenu. **Coût** : les mêmes instructions au retour (la fin de `fire_case` et celle de `fire` passent dans les chutes ; aucune lecture de plus) ; rien par tâche. **Essais** : `a_timer_that_panics_leaves_time_kept` (réécrit au point 13 : deux minuteurs périodiques armés **avant** la panique) ; `a_one_shot_timer_that_panics_gives_its_place_back` (après la panique, `task.timer.list` ne le montre plus, et `task.max_timers` minuteurs s'arment encore ; faute : sans le garde du tir). Lot : `tasks-fin-sans-blocage`, `src/timer.rs` (`fire`, `fire_case`). **Accord du retour d'un tir** (accord du 2026-12-01, arrêt du relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : « les mêmes instructions au retour » ne change pas, et se tient ainsi. **Le constat** (tête `8d9105b7`, aarch64, profil `game-release` ; extraits `.claude/worktrees/comptes-rendus/mesures/tasks-fin-sans-blocage-asm-final/`) : la fin d'un tir (`end_departure`) est jouée par le retour de `fire_case` et par la branche froide du déroulement (`departure_unwound`) ; la fonction générique qu'elle appelle, `TimerWords::end_fire`, a donc deux appelants, et le compilateur ne la met plus en ligne : le code machine de `fire` (où `fire_case` est mis en ligne) gagne un appel de `TimerWords::end_fire` à chaque tir, absent de la base (`.claude/worktrees/comptes-rendus/mesures/tasks-fin-sans-blocage-asm-avant/5timer4fire.s`, `3031c632`). **La forme** : `#[inline(always)]` sur `TimerWords::end_fire`, et une phrase de sa documentation qui dit pourquoi (mise en ligne là où elle est appelée, pour que le retour d'un tir joue ce qu'il jouait avant son garde ; ce point) ; la branche du déroulement reste à part (`#[cold]`, `#[inline(never)]`, la forme du point 7 accordé) et porte sa propre copie, hors du chemin. **Pourquoi cet attribut est admis** : les conventions (`docs/regles/07-conventions-rust.md`) ne l'interdisent pas ; aucun lint du projet ne le refuse (`[workspace.lints.clippy]` de `Cargo.toml` n'allume que `all`), et le code fusionné l'emploie déjà (`t3dd_math`, `t3dd_profiling`, et `develop` dans `t3dd_tasks`, `participant/worker.rs`, `ends_turn`) ; il ne fait pas taire le compilateur : la référence de Rust le dit un indice que le compilateur peut ignorer (« In every form the attribute is a hint. The compiler may ignore it. », https://doc.rust-lang.org/reference/attributes/codegen.html, lue le 2026-12-01). **Sa condition** : il n'est posé que là où la lecture du code machine montre l'appel qu'il retire ; sa raison est écrite dans la documentation de la fonction ; et la preuve est la lecture, jamais l'attribut ; la même condition vaut pour chaque `#[inline(always)]` que le lot pose (`end_departure`, `runs_then_looks`). **Écarté** : deux fins de tir, l'une pour le retour, l'autre pour le déroulement, chacune avec sa fermeture (deux copies du même protocole d'échange, à tenir égales à chaque changement : une divergence casserait la fin d'un tir sur le seul chemin du déroulement, le moins essayé ; et la mise en ligne laissée à la même estimation du compilateur qui vient de changer). **L'exception de fichier** : dans `src/timer.rs`, hors de `fire` et `fire_case`, la seule ligne de l'attribut au-dessus de `TimerWords::end_fire` et une phrase de sa documentation ; les gardes et les fonctions neuves que `fire` et `fire_case` emploient (`RoundEnd`, `Departure`, `end_departure`, `departure_unwound`) sont à eux, sans exception. **La preuve**, avant la fusion, jointe au compte rendu avec sa commande : le code machine de `fire`, sur aarch64, au profil et à la commande de la base : (1) aucun appel de `TimerWords::end_fire` n'y reste ; (2) les appels atteints hors des pavés de nettoyage sont ceux de la base, ni plus ni moins (`settle` et `noise::whole_of` compris) ; les seuls appels de plus (`departure_unwound`, le second `settle`, `panic_in_cleanup`, `_Unwind_Resume`) ne sont atteints que par les tables du déroulement ; (3) le retour de `fire_case`, de l'appel du minuteur au cas suivant, est celui de la base instruction pour instruction, aux registres, aux étiquettes et aux décalages de champs près, sur des extraits mis à la même forme des deux côtés (étiquettes et empreintes de crate ramenées de même, la commande écrite) ; puis la même lecture sur x86-64, quand la cible y est (point 10 (3)). Lecture identique : aucune mesure n'est due. **Si le retour diffère encore** : restructurer d'abord (point 10) ; la mesure du point 10 (2) (« poser puis reprendre » une tâche de la réserve) ne joue aucun tir de minuteur et ne tranche pas ce cas : si le retour diffère toujours, le lot s'arrête (il ne fusionne pas ; aucune promesse retirée, DEC-264) et la question va au mainteneur, par questionnaire (DEC-088), comme au point 10 (4) ; on lui montre le retour de `fire_case` de la base et celui du lot côte à côte, l'écart compté en instructions par tir, et qu'un tir est sur le chemin du gardien du temps, jamais sur celui d'une tâche ; les options : écrire d'abord une mesure d'un tir de minuteur (un choix du plan), une restructuration de plus, ou accepter l'écart sans mesure, ce que seul le mainteneur peut décider | §3.12 |
| 20 | (**reprise, M1** ; **précise** le point 3 et le §4) **L'hôte arrête son ordonnanceur depuis son propre fil, sans dépendre des autres poignées.** **Ajout** : `Scheduler::stop_here(&self) -> StopReport` : il écrit l'arrêt s'il ne l'est pas, puis, si son fil peut attendre (la règle du point 3), attend comme `stop` (la fin des tâches en cours, la sortie des workers de frame, amendement 26 point 17), même si l'arrêt avait été écrit avant par un fil qui n'attendait pas ; puis le parcours de `core-L6`. `stopped` devient un booléen atomique échangé une fois (l'arrêt est écrit une fois) ; un seul fil attend à la fois (la place de l'attendeur, sous son verrou ordinaire, hors image) : un second `stop_here` pendant une attente rend aussitôt son rapport. **Aucun réveil manqué quand l'arrêt est déjà écrit** (réserve 1 de la seconde conformité ; vérifié sur `rest.rs` et `scheduler.rs`) : aujourd'hui, la pose de l'attendeur (`begin_wait`, une écriture `Release`) ne doit son ordre qu'à la barrière de `write_stop` qui la suit ; un `stop_here` qui trouve l'arrêt écrit ne la repasse pas. **L'ordre exact** : l'attendeur posé (sa place, puis `waiter_waits` levé), **une barrière `SeqCst` à lui**, que l'arrêt soit écrit par lui ou non, puis le regard sur les workers (`look_at_workers`), refait à chaque réveil ; en face, le worker qui sort écrit sa place libre, passe la barrière de `wake_waiter`, puis lit `waiter_waits` et réveille ; le worker qui va au repos écrit sa marque, passe la barrière de `go_to_rest`, puis lit l'arrêt et `waiter_waits`. Des deux barrières, l'une précède l'autre : ou le regard voit le worker parti ou au repos, ou le worker voit l'attendeur et le réveille (un `unpark` d'avant le `park` le rend aussitôt). **Et seul l'arrêt qui a posé l'attendeur baisse `waiter_waits`** à sa fin : aujourd'hui `stop_workers` le baisse sans condition, si bien qu'un premier arrêt sans attente, finissant pendant que `stop_here` attend, effacerait son attente et ferait manquer ses réveils. **Essai** : au modèle `loom` de `rest.rs`, le jeu `a_late_waiter_of_a_stop_written_is_always_woken` (un arrêt écrit sans attente, puis un attendeur posé pendant qu'un worker sort et qu'un autre va au repos ; I : l'attendeur finit) ; fautes : sans la barrière de l'attendeur ; `waiter_waits` baissé par l'arrêt qui n'a pas attendu. **Le jeu ne vérifie que le code qu'il appelle** (m-j de la troisième conformité) : la sortie du worker (l'écriture de sa place libre dans `leave`, puis `wake_waiter` : la barrière, puis la lecture de `waiter_waits` et le réveil) et la pose de l'attendeur (sa place, `waiter_waits` levé, sa barrière, puis le regard) deviennent des fonctions de `rest.rs` écrites sur l'interface d'atomiques (`A: Atomics`), comme `write_stop` et `go_to_rest` ; `participant/worker.rs` (`leave`) et `participant/scheduler.rs` (`wake_waiter`, `begin_waiting`, `stop_here`) les appellent, et le jeu les joue telles quelles, sans copie du protocole (vérifié à la relecture : une copie laisserait passer les deux fautes posées dans le code). La chute du dernier `Arc` après `stop_here` ne trouve plus rien à faire. **Dans l'hôte** (`crates/t3dd_engine/src/stop.rs`) : `report.workers_left = Some(scheduler.stop_here().workers_left)`, puis la poignée lâchée, avant que le fichier du journal soit vidé et fermé ; `Arc::try_unwrap` ne décide plus si l'hôte arrête. **La promesse de l'amendement 26 point 17 tient pour l'arrêt de l'hôte** (l'exception, pour le seul arrêt demandé depuis une tâche ou un worker, est acceptée par le mainteneur, DEC-278), **mot pour mot, là où son fil peut attendre** (`caller_may_block` ; sous le web, comme aujourd'hui, il n'attend pas) : il attend la fin des pas en cours et la sortie des workers de frame, n'attend pas les workers de service au repos, que `workers_left` compte, quelles que soient les poignées encore vivantes. **Essai** : `engine_stop_waits_while_a_task_command_holds_the_scheduler` (`crates/t3dd_engine/tests/l7a_host.rs` : une commande `task.status` retenue en cours pendant `engine.stop`, que libère un fil de l'essai dès qu'il voit l'arrêt écrit (un état qu'il lit, jamais un délai), si bien que l'arrêt attend la commande et que l'essai ne s'attend pas lui-même ; au retour, `workers_left` est `Some(_)`, aucun worker de frame ni aucun pas ne tourne, et le registre se lâche sur le fil de l'hôte ; faute : l'arrêt par `try_unwrap` → `workers_left` vaut `None`). **Demande à `core.md`** (texte à verser par l'agent qui conduit, dans l'arrêt de l'hôte ; versée en brouillon le 2026-11-30 au `core.md` amendement 25 point 278 (m) et au §3.7) : « L'hôte arrête son ordonnanceur depuis son propre fil, avant de lâcher sa poignée et avant de vider et fermer le fichier du journal, par `Scheduler::stop_here` (`ordonnanceur.md` amendement 34 point 20) : un arrêt qui ne dépend pas des autres poignées de l'ordonnanceur et attend, comme `stop`, la fin des pas en cours et la sortie des workers de frame ; `Arc::try_unwrap` ne décide plus si l'hôte arrête ; essai `engine_stop_waits_while_a_task_command_holds_the_scheduler`. Lot : `tasks-fin-sans-blocage`, par exception sur `crates/t3dd_engine/src/stop.rs` (le seul appel de l'arrêt) et sur `crates/t3dd_engine/tests/l7a_host.rs` (cet essai). » **Accords** (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, arrêt de l'implémenteur de `tasks-fin-sans-blocage`) : (1) **la forme de l'essai `engine_stop_waits_while_a_task_command_holds_the_scheduler`** : retenir une commande `task.status` en cours demanderait un point de retenue dans les gestionnaires `task.*` ou dans le registre, hors du lot ; l'essai tient ce que ce point veut prouver par **une tâche de service en boîte qui tient une seconde poignée forte** (`Arc<Scheduler>`), comme un gestionnaire `task.*` qui a relevé le `Weak` (lui aussi joué sur un worker de service), et qui ne la lâche qu'**après avoir lu l'arrêt écrit** (une pose refusée par `task.stopping`) : un état qu'elle lit, jamais un délai ; sa boucle est bornée par la limite commune des essais de la crate (`look_for`, `LOOKS`, `crates/t3dd_engine/tests/common/mod.rs`), jamais par une durée écrite ; elle note qu'elle a vu l'arrêt, puis qu'elle a fini. **Au retour de l'arrêt de l'hôte, l'essai lit** : `workers_left` vaut `Some(n)`, n au plus le nombre de workers de service (lu à l'ordonnanceur avant l'arrêt, `worker_counts().service`, jamais écrit dans l'essai ; retouche du 2026-12-01, mineur m8 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité) (aucun worker de frame en place) ; la tâche a vu l'arrêt et a fini (l'arrêt l'a attendue) ; l'ordonnanceur ne vit plus (son `Weak` ne se relève pas) ; le registre s'est lâché sur le fil de l'hôte. **Faute posée** : l'arrêt par `try_unwrap` → `workers_left` vaut `None`. **La seconde faute n'est pas posée dans cet essai** (retouche du 2026-12-01, majeur M2 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité) : la tâche finit dès qu'elle voit l'arrêt, et lire sa fin au retour serait une course (le motif du point 29), qui laisserait passer la faute. **Que `stop_here` attende une tâche en cours se prouve sans course par un essai neuf, `stop_here_waits_for_a_task_under_way`**, dans le module d'essai de `participant/scheduler.rs` (déjà au lot) : un ordonnanceur à un worker de frame, sans worker de service ; une tâche en boîte, prise par ce worker, note qu'elle a commencé, puis attend un signal de l'essai (un canal, jamais un délai) ; un fil ordinaire de l'essai, hors de toute tâche (il peut attendre), appelle `stop_here`, puis note son retour et lit aussitôt la note de fin de la tâche ; l'essai attend, borné par la limite des essais de la crate, que l'attente de l'arrêt soit posée (`waiter_waits` levé, lisible du module d'essai : `stop_here` le lève avant d'écrire l'arrêt, et le démarrage l'a baissé avant de revenir) ou que l'arrêt soit revenu ; il lit que l'arrêt n'est pas revenu, puis lâche la tâche ; à la fin, l'arrêt rend `workers_left = 0`, et la tâche avait fini avant son retour. **Faute posée** : `stop_here` sans la pose de son attente (`begin_waiting` sauté : il n'attend personne) → l'attente n'est jamais posée, l'arrêt revient la tâche encore tenue, et `workers_left` vaut 1 : l'essai tombe à coup sûr, la tâche ne pouvant finir qu'après le signal, que l'essai ne donne qu'après avoir lu l'arrêt encore en cours. L'essai `stop_from_a_thread_outside_tasks_still_waits` (point 13) tient toujours le chemin ordinaire par `stop` ; sa tâche voit l'arrêt à son regard suivant, après une pause : sa faute y tombe en pratique, non à coup sûr, ce que l'essai neuf ferme. Une poignée tenue par une tâche en cours ou par un pas de travail de commande est le même cas pour l'arrêt (un worker de service qui n'est pas au repos) : rien de ce que l'essai devait prouver ne se perd. (2) **La documentation de `StopReport::workers_left`** (`crates/t3dd_engine/src/stop.rs`) ne dit plus « `None` when a handle still held it », qui n'arrive plus ; elle dit : les workers de l'ordonnanceur encore en place au retour de son arrêt (`Scheduler::stop_here`) : des workers de service au repos, qui partent seuls, ou, quand le fil de l'hôte n'attend pas (il ne le peut pas, `caller_may_block` faux, ou un autre fil attend déjà cet arrêt ; retouche du 2026-12-01, mineur m1 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité), chaque worker encore en place ; `Some` dans tout rapport que rend l'arrêt de l'hôte, `None` seulement dans le rapport par défaut, avant l'arrêt. Les commentaires du même fichier qui nomment encore `Scheduler::stop` comme l'arrêt de l'hôte (la tête du module, la documentation de `stop`) nomment `Scheduler::stop_here`. Le lot `tasks-fin-sans-blocage` les porte, par son exception sur ce fichier, étendue à ces seuls commentaires | §4, §3.11 |
| 21 | (**reprise, M3 et M4** ; **précise** le point 8 (b) et le §3.24) **Ce que la frontière du worker reprend, et ce qu'elle ne reprend pas.** (a) **D'où vient la panique, sans rien payer par tâche** : les gardes qui entourent un appel au code de l'application — `TaskEnd` (une tâche de la réserve), le garde du tir d'un minuteur (point 19), le garde de la session du conseil (point 8 (i)) — posent, **sur leur seule branche de déroulement**, une marque locale au fil « panique de l'application » ; le retour n'écrit rien (la branche de déroulement est hors du chemin) ; la frontière lit la marque et l'efface. **La marque porte le numéro de la panique que le garde a vue** (R2′ de la troisième conformité ; **remplace** l'effacement par chaque `catch_unwind` de la crate, écrit après la seconde : il ne couvrait pas une panique qui a traversé un garde et que l'on attrape hors de la crate — par `t3dd_module`, qui protège la préparation d'un module dans un travail et les appels des modules, ou par le code de l'application lui-même —, après laquelle la marque restait levée et une panique suivante du moteur sur ce worker aurait été reprise). **La règle** : le crochet de panique de la crate compte les paniques du fil (un compteur local au fil, une addition par panique, sur un fil d'un ordonnanceur : un worker ou un fil attaché) ; un garde pose pour marque, sur sa seule branche de déroulement, la valeur du compteur à cet instant, le numéro de la panique qui le traverse ; la frontière ne croit la marque que si ce numéro est la valeur du compteur quand elle attrape, c'est-à-dire si la dernière panique du fil est celle que le garde a vue ; une marque laissée par une panique attrapée ailleurs (un nœud, `t3dd_module`, l'application) porte un numéro plus ancien et ne vaut jamais pour la suivante ; une marque vide (aucun garde traversé) porte une valeur que le compteur ne prend jamais. `resume_unwind` n'appelle pas le crochet : une panique de l'application relancée par l'application sur le fil où elle a été comptée garde le numéro de sa panique d'origine, celui que le garde a lu (crue tant qu'aucune autre panique n'a été comptée sur ce fil entre-temps ; sinon non reprise, le côté sûr) ; la relance de la frontière, en (c), finit le fil. **Vérifié sur le code** (`develop`) : chaque worker pose sa place du commutateur de la pile quel que soit le réglage (`participant/worker.rs`, `capture_for_this_thread`), mais le crochet n'est installé que si `task.panic.capture_backtrace` est vrai (`graph/config.rs`, à l'application de la configuration) : avec la capture éteinte (un choix permis du projet ou de la session ; le défaut déclaré est vrai, §9 ; point 26), rien ne compterait. **Donc** : `Scheduler::start_with` (par où passe aussi `Scheduler::start` ; m-l de la quatrième lecture) installe le crochet toujours (une fois pour le processus, hors image ; il ne capture la pile que si le réglage le dit, comme aujourd'hui), et `capture_here` compte la panique avant de lire le commutateur. **Un crochet remplacé** : une application qui pose le sien sans enchaîner celui d'avant (`std::panic::set_hook` sans `take_hook`) arrête le compte ; la frontière le voit — au rattrapage, le compteur n'a pas bougé depuis son rattrapage précédent sur ce fil, ce qu'aucune panique comptée ne permet — et ne croit alors aucune marque : la panique n'est pas reprise (le (c)), le journal le dit une fois au niveau `error` avec le remède (enchaîner le crochet d'avant), et le manuel le dit ; c'est le côté sûr : reprendre une panique du moteur peut laisser un état faux, ne pas reprendre une panique de l'application coûte un worker. Le compteur reste aussi immobile pour une charge gardée puis relancée plus tard par `resume_unwind` (le crochet ne voit pas une relance ; sur un autre fil, ou sur le même après un rattrapage de la frontière) : la panique n'est pas reprise, le côté sûr encore, et la ligne du journal dit « crochet remplacé, ou panique relancée par `resume_unwind` hors de sa capture » (m-m de la quatrième lecture). **Limite dite** (m-k de la quatrième lecture) : entre la pose d'un crochet qui n'enchaîne pas le nôtre et le premier rattrapage qui le voit, une marque laissée par une panique attrapée ailleurs peut encore être crue ; le manuel exige d'enchaîner le crochet d'avant (`take_hook`), comme le veut l'usage de Rust. Aucune règle sans coût par tâche ne ferme cette fenêtre : seul ce qui tourne entre une panique attrapée ailleurs et la suivante pourrait effacer la marque laissée, c'est-à-dire le chemin de chaque tâche (point 10) ; la frontière ne voit pas le compteur figé, puisqu'il a bougé depuis son rattrapage précédent (la panique attrapée ailleurs a été comptée) ; un garde qui refuserait une marque égale à celle qu'il trouve ne voit pas une panique du moteur, qui ne traverse aucun garde ; et la charge reçue par la frontière n'est pas l'objet que voit le crochet (la bibliothèque standard bâtit la boîte de la charge après lui), si bien qu'aucune identité de la panique ne relie les deux. **L'effacement aux protections de la crate devient inutile** : `src/graph/run.rs` et `src/priming.rs` sortent du lot (point 14). **Coût** : rien par tâche ; par panique, une addition dans le crochet, une lecture dans le garde, deux lectures et une écriture à la frontière (la valeur du compteur à ce rattrapage). **Essais** : `a_panic_caught_outside_the_crate_leaves_no_application_mark` (une tâche de la réserve attrape elle-même, par `catch_unwind`, une panique de son code qui a traversé un garde de la crate joué sur place ; puis une faute posée, sous `cfg(test)`, fait paniquer le code de la crate sur le même worker hors de tout garde : elle n'est pas reprise, `worker_panics.engine` vaut 1 ; faute : la frontière croit la marque sans comparer le numéro → elle est reprise) ; `a_panic_caught_by_a_node_leaves_no_application_mark` garde son déroulé (la panique attrapée par la protection d'un nœud), avec la même faute ; `a_panic_of_the_application_is_taken_up_without_capture` (`task.panic.capture_backtrace` faux : une panique de l'application est reprise ; faute : le crochet installé seulement avec la capture → elle n'est pas reprise) ; `a_replaced_panic_hook_takes_up_no_panic` (dans son propre fichier d'essai, le crochet étant global au processus : `crates/t3dd_tasks/tests/l2_panic_hook_replaced.rs` ; un crochet posé sans enchaîner ; une panique de l'application n'est pas reprise, et le journal le dit une fois ; faute : la frontière sans le regard sur le compteur → elle est reprise). **Le lâcher de la charge d'une panique**, au tour suivant (point 8 (b)), pose la marque sur sa branche de déroulement, comme un garde : un destructeur de charge qui panique est une panique de l'application. Une panique du code de la crate appelé par l'application (une fonction de l'ordonnanceur appelée depuis une tâche) passe par le même garde et compte comme une panique de l'application : l'appel de l'application a échoué. **Ce n'est sûr que si ces fonctions ne laissent rien à moitié écrit quand elles paniquent** (réserve 3 de la seconde conformité) : **pas établi ici** ; les règles de code (aucun `unwrap` ni `expect`, conversions vérifiées, `07-conventions-rust.md`) le visent, mais le code indexe encore des tableaux (`shared.slots[place]`) et un `debug_assert` panique en build de débogage. **La règle** : l'auteur du lot lit chaque fonction de la crate qu'une tâche appelle (`post`, `spawn_fixed`, `spawn_boxed`, `spawn_child`, `signal_milestone`, les voies, les minuteurs, les travaux) et rapporte chaque panique possible au milieu d'un protocole ; chacune devient une valeur d'erreur avant la fusion. (b) **Une panique de l'application** : son état reste à l'application — un `Mutex` empoisonné lui revient par `PoisonError`, une structure à moitié écrite est la sienne ; la crate ne tient aucun verrou autour d'un appel au code de l'application, et ce qu'elle tient (une place de la réserve, une place bloquante, une marque, un cas de minuteur, une session) est rendu par les gardes des points 7, 8 et 19 ; avec `task.panic.on_system = suspend` (le défaut), le worker reprend (point 8 (b)). (c) **Une panique sans la marque** — le code de la crate, ou un site que ces gardes ne couvrent pas (point 22) — **n'est pas reprise** : la frontière l'écrit au journal (`error`), la compte, rend la place du worker par le chemin de sa sortie (son compte de recherche, son rôle de gardien, sa place par `leave`, qui ne lit que la place, les files et la liste des fils), puis la relance (`resume_unwind`) : le fil finit, l'arrêt ne l'attend pas, la famille compte un worker de moins, comme un worker retiré. (d) **`task.panic.on_system = stop`** vaut aussi ici : aucune panique n'est reprise, chacune suit (c), et la façade arrête le moteur dans l'ordre sur le sujet `task.worker_panicked`, comme pour une panique d'un nœud du gabarit (§3.24 ; **demande à `core.md`**, à verser par l'agent qui conduit, versée en brouillon le 2026-11-30 au `core.md` amendement 25 point 278 (n), au §3.7 et au §9, avec `engine.stopped_on_panic` pour trois sources (`template_node`, `system`, `worker`) : « la façade arrête le moteur dans l'ordre (`engine.stopped_on_panic`) sur le sujet `task.worker_panicked` quand `task.panic.on_system` vaut `stop` (`ordonnanceur.md` amendement 34 point 21) ; lot : `core-L7b` (la façade suit le sujet, dans `run/**` et, par une **exception neuve** sur `crates/t3dd_engine/src/service_only/mod.rs` — la lecture du sujet `task.worker_panicked` et de l'issue `task.node_panicked` dans la pompe `TaskEvents`, et l'arrêt —, à écrire dans sa ligne de plan) ; essai `engine_stops_in_order_on_a_worker_panic_when_on_system_is_stop` » ; « par son exception déjà écrite », d'abord écrit ici, était inexact : l'exception déjà écrite de `core-L7b` sur ce fichier ne couvre que la part « ordonnanceur » de `put_changes_in_force` et `SAVES_SOURCE` (accordé le 2026-11-30 au `core.md` point 278 (n) ; la source `system` passe par l'origine du nœud, point 25)). **Ce qui existe dans la façade, lu** (réserve 4 de la seconde conformité) : elle pompe les sujets de l'ordonnanceur à son point de service (`TaskEvents`, `t3dd_engine/src/boot/mod.rs` et `service_only/mod.rs`), mais rien n'y arrête le moteur sur un sujet, et `engine.stopped_on_panic` n'est encore codé nulle part, pas même pour un nœud du gabarit : c'est donc du code neuf de `core-L7b`, et d'ici là, en `stop`, le worker finit mais le moteur continue. Une intégration continue qui veut échouer à la première panique le peut donc. (e) **Visible par commande** : `worker_panics` (les paniques que la frontière a attrapées, de l'application et du moteur à part : `application`, `engine`), par participant dans `task.worker.list` et sommé dans `task.status` ; toujours compté (une panique est rare : hors des compteurs qu'on éteint) ; le sujet `task.worker_panicked` (place, famille, origine, tête du message), émis une fois par panique par la pompe des sujets de la façade (`TaskEvents`), qui lit le compte au point de service. **Coût** : rien par tâche ; une écriture locale au fil par panique. **Essais** : `a_panic_of_the_engine_is_not_taken_up_and_gives_the_place_back` (une faute posée qui fait paniquer le code de la crate hors de tout garde, sous `cfg(test)` : le corps du fournisseur finit, `live_workers` baisse, `stop` revient, `worker_panics.engine` vaut 1) ; `on_system_stop_takes_up_no_panic` (`task.panic.on_system = stop` : une tâche de la réserve qui panique ; le worker n'est pas repris, `task.worker_panicked` est émis) ; `worker_panics_are_listed` (deux paniques de l'application ; `task.worker.list` et `task.status` les comptent). **Accord de la forme du compte** (accord du 2026-12-01, arrêt du relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : le (e) ne fixe que ce que montrent les commandes (`worker_panics`, `application` et `engine`, par participant dans `task.worker.list`, sommé dans `task.status`) ; la forme du code du relais (tête `9f6ddff8`) en est la lettre, sans type public neuf : `SchedulerStatus` (`participant/scheduler.rs`, au lot) gagne deux champs `u64`, `worker_panics_application` et `worker_panics_engine`, comme ses autres comptes nommés (`graph_spill_growths`, `graph_tail_handoffs`) ; les sorties des deux commandes (`src/diagnostics.rs`, au lot) gagnent `worker_panics`, une liste de `CounterValue` (déjà exporté) dans l'ordre `application`, puis `engine`, la forme de leur liste `counters`. Un tableau indexé par la source, comme `counters: [u64; Counter::ALL.len()]`, demanderait d'exporter la source des paniques (aujourd'hui `pub(crate)`), donc une ligne de `src/lib.rs`, sans rien de plus lisible : non retenu ; `src/lib.rs` n'entre pas au lot | §3.24, §9 |
| 22 | (**reprise, M5**) **Les sites non couverts, et la règle qui les tient.** Avec le point 21 (c), un site que les gardes ne couvrent pas n'est pas repris : le worker y finit comme aujourd'hui, à une différence près, sa place rendue (l'arrêt ne l'attend plus) et la panique comptée. C'est ce qui rend « jamais pire » vrai : le worker ne survit **que** là où un garde a rendu ce que l'appel tenait. **La règle** : un site où le worker qui survit attendrait, ou tournerait, sur ce que son déroulement a laissé n'est pas repris tant qu'un garde ne le ferme pas ; le lot qui le ferme demande d'abord un amendement, avant le code. **Les sites non couverts, et le lot qui les fermera** : (1) un pas de travail (`job::run_step`) : `tasks-travaux-panique` (amendement 30 point 10 ; il attrape le pas, le travail rendu en faute `task.job_panicked`) (accordé par le point 27 : un travail de commande est fermé en échec par le registre, qui répond `command.internal`) ; (2) le vidage d'une voie (`lane::run_drain`) : le mot de la voie reste « en vidage », et ses dépôts ne sont plus jamais vidés, que le worker meure ou survive : lot neuf **`tasks-voies-panique`**, après un amendement (l'élément en cours compté perdu, le vidage rendu par un garde) ; (3) la libération des corps de graphe retirés (`graph::run_retirement`) et (4) les destructeurs des corps remplacés lâchés au repos (`graphs.at_rest`), deux destructeurs de corps de l'application : lot neuf **`tasks-destructeurs-panique`**, après un amendement (ce que la liste des retirés, son drapeau et le cache du participant deviennent quand un destructeur panique) ; (5) le récepteur du conseil dans `open` ou `close` (`perf_hint_state` pas réécrit) : l'auteur de `tasks-fin-sans-blocage` lit si le garde (i) le couvre par une écriture ; sinon, site (5), au lot `tasks-destructeurs-panique`. Ces sites sont des écarts ouverts à inscrire dans `docs/plan/ETAT.md`. **Accord du site (5) et des deux lots neufs** (accord du 2026-12-01, arrêt du relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : (5) **lu par le relais : le garde (i) ne le couvre pas par une écriture** (`serve_session`, `participant/perf_hint.rs`) : un `open` qui panique laisse `perf_hint_state` tel quel ; un `close` qui panique pendant un remplacement perd le récepteur neuf (lâché au déroulement, la demande de remplacement déjà baissée) ; le site (5) va donc au lot `tasks-destructeurs-panique`, comme ce point le prévoit. D'ici là, le garde (i) remet la session et marque la panique comme de l'application, et le worker reprend : ce n'est pas un site où il attendrait ou tournerait sur ce que son déroulement a laissé (la règle ci-dessus), et un worker qui partirait laisserait le même état : rien n'est pire. **Les lots `tasks-voies-panique` et `tasks-destructeurs-panique` n'ont pas de ligne dans `docs/plan/P1-lots.md`** (lu le 2026-12-01) : l'agent qui conduit les y écrit ; chacun part après la fusion de `tasks-fin-sans-blocage` (la frontière du worker, ses gardes, sa marque, le point 21 (c)) et après son propre amendement de ce design, validé avant le code ; tous deux partent avant la porte de P1 (aucun lot de P1 n'est reporté, DEC-239, DEC-258) ; leur rang, après ce qui est en cours, est un choix du plan (DEC-266) ; un report après la porte irait au mainteneur (comme au point 10 (4) (a)) ; tous deux possèdent une phrase de `docs/manual/scheduler.md` : le second à partir attend la fusion du premier. **Accord du site (4)** (accord du 2026-12-01, arrêt du second relais de `tasks-fin-sans-blocage`, écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, aucune promesse retirée, DEC-264) : relu sur le code du lot (`76b81e19` ; point 5, accord du même jour) : `graphs.at_rest` ne joue aucun destructeur de l'application ; la dernière référence d'un corps remplacé, vidé ou rendu est lâchée par la tâche de retrait, le site (3). **Le site (4) n'a rien à fermer** : il se confond avec le (3), et son écart de `docs/plan/ETAT.md` se ferme sans code, par ce constat ; le lot `tasks-destructeurs-panique` ne porte que les sites (3) et (5), sans `GraphRuntime::at_rest` dans ses fichiers ; ce qu'un destructeur qui panique laisse dans la liste des retirés, son drapeau et sa place réservée reste au (3). L'agent qui conduit refait sa ligne de plan | §3.24, §14 |
| 23 | (**reprise, les mineurs**) m1, m2 : essais du point 13 réécrits (la note de la tâche au lieu d'un `StopReport` pour une chute ; l'attendeur en rôle `Main` pour garder les tâches hors de sa portée). m3 : essai d'allocation sur le retour seulement (point 10). m4 : essais ajoutés (point 13). m5 : l'ordre des chutes (point 7), l'ordre mémoire et le codage du mot (point 9). m6 : la case du coût du §3.10. m7, m8 : point 17. m9, m10 : point 8 (b) (lignes espacées ; la charge lâchée au tour suivant). m11 : `bits_left` (point 8 (e)). m12 : point 16 (a) et (a′). m14 : le manuel (point 9). **m13, CR4** (règle et essai, dans ce lot) : **le récepteur du conseil est servi comme une tâche sans place sur un fil attaché** (`unmarked_task`, comme un rappel) : une attente ou une attache qu'il demande y est refusée (`task.wait_inside_task`), comme sur un worker (`task.wait_on_worker`) : le même récepteur n'est plus servi sur un fil et refusé sur l'autre ; le cadre n'est posé que quand `perf_hint_pending` est vrai, comme sur le worker (`worker.rs`, au repos) : `keep_time` est appelé à chaque tour de `pump` et de `wait_for`, et sans conseil en attente il n'écrit rien de plus (R3 de la seconde conformité) ; coût : deux écritures locales au fil par service du conseil, jamais par tâche ; cette règle durcit un refus et ne retire aucune promesse (le design n'a jamais promis que le récepteur pouvait attendre), comme l'amendement 32 ; essai `the_sink_of_the_hint_on_an_attached_keeper_may_not_wait` (aucun worker de service ; faute : sans le cadre → l'attente est servie). **m13, CR5** : `pump` d'une autre attache appelé depuis une tâche n'est pas refusé ; le refuser demande de changer la signature de `pump` (§4 : il rend `PumpReport`, sans erreur), ce qui n'est pas une règle et un essai : **tranché au point 24** (le refus, sans le mainteneur : un refus durci) ; il ne bloque ni ne perd rien (il joue des tâches dans une tâche) ; lot : `tasks-fin-sans-blocage`. m15 : rien. m16 : fait par l'agent qui conduit. **Question 2** (points 3 et 18 ; **répondue le 2026-11-30, DEC-278 : option 1**, « Oui, comme Unreal » : même logique qu'Unreal sur ce point, une demande de sortie ne fait que demander, l'arrêt du programme principal attend) : quand l'ordonnanceur est arrêté depuis une de ses tâches ou un de ses workers, l'arrêt ne peut attendre personne sans s'attendre lui-même ; pour ce seul arrêt, il n'attend ni la fin des pas en cours ni la sortie des workers de frame (amendement 26 point 17), et quand l'arrêt n'attend pas (demandé depuis une tâche ou un worker), un travail par étapes est lâché par le parcours de l'arrêt ou par le pas qui le tenait, avant la sortie de son worker, et non « une fois les workers sortis » comme le dit l'amendement 30 point 14 ; l'issue et la chute du cycle sont les mêmes. Options : (1, recommandée) accepter ces deux différences pour le seul arrêt qui n'attend pas ; l'arrêt de l'hôte, lui, attend toujours, là où son fil peut attendre (point 20) ; (2) le refuser, et l'arrêt depuis une tâche n'existerait plus (il devrait attendre, ce que l'EX-9 refuse). **Question 3** (CR5) : **tranchée au point 24**, sans le mainteneur (un refus durci, aucune promesse retirée ; tranchée par EX-9, la règle écrite « une tâche n'attend jamais », qui passe avant la logique du moteur étudié, et par la règle n°2, qui fait éviter son défaut CL-6 ; DEC-233, consigné par DEC-278) : `pump` appelé depuis une tâche rend `task.wait_inside_task` | §3.10, §12 |
| 24 | (2026-11-30 ; **la question 3 tranchée**, CR5 et m13 ; **précise** le §4 et le point 17) **`pump` appelé depuis une tâche est refusé tout de suite.** **Pourquoi sans le mainteneur** : ce n'est pas une promesse retirée mais un refus durci, comme celui du récepteur du conseil (point 23, CR4) et l'amendement 32 ; la règle est déjà « une tâche n'attend jamais » (EX-9 ; point 17, option 1), une règle écrite qui passe avant la logique du moteur étudié (ci-dessous), et `pump` d'une autre attache, depuis une tâche, joue d'autres tâches dans cette tâche, sans borne d'imbrication. **Ce que dit la spec** (`docs/specs/core-taches-threads.md`, lu le 2026-11-30) : dans le moteur étudié, celui qui attend une tâche l'exécute lui-même, avec ses prérequis, récursivement, et une attente sur un fil nommé peut pomper ses tâches (§6.4) ; la récursion n'y est bornée que par des plafonds arbitraires (200 pour les rétractions, 128 pour les fermetures en cascade), ce que la spec range parmi les pièges, **CL-6 « Débordement de pile »** ; la règle n°2 (`docs/regles/02-defauts-a-eviter.md`) nous dit d'éviter ce défaut : le moteur ne joue jamais de tâches dans une tâche, sans plafond à régler. **La règle** : `AttachedThread::pump` appelle en tête le refus des attentes (`refuse_wait(Some(name))`, `participant/caller.rs`), comme `wait` et `wait_task` : depuis une tâche que ce fil joue pour une autre de ses attaches, il rend `Err(TaskError::WaitInsideTask)` (`task.wait_inside_task`) sans rien jouer. **Le §4 change** : `pub fn pump(&mut self, budget: NanoDuration) -> Result<PumpReport, TaskError>;` (accordé en place). **Coût** : par appel de `pump`, jamais par tâche, deux lectures locales au fil et une lecture atomique par autre attache du fil qui joue des tâches ; un fil attaché une seule fois ne paie que les deux lectures ; rien dans une image de plus qu'un appel. **Ses appelants, lus le 2026-11-30** : aucun appel de production hors de la crate (`crates/t3dd_frame/src` et `crates/t3dd_engine/src` n'en ont pas, et ni `frame.md` ni `core.md` ne le nomment) ; les essais : ceux de la crate (les appels de `crates/t3dd_tasks/tests/l2_core.rs`, `l2_no_allocation.rs`, `l2_probe.rs`, `l2_threads.rs`, `l3_graph.rs`, `l4_jobs.rs`, `priming.rs`, `l3_common/mod.rs` prennent le résultat, par `?` ou une attente `Ok`, une valeur rendue non lue étant refusée par le compilateur ; ceux de `participant/scheduler.rs` et `graph/run.rs`, sous `cfg(test)`, écrits `let _ =`, ne changent pas ; ceux de `src/graph/api.rs` (lignes 799, 1101, 1106 et 1115), `src/participant/context.rs` (ligne 324) et `src/graph/table.rs` (lignes 1451 et 1607), sous `cfg(test)`, lisent un champ du rapport et prennent le résultat : point 26), `crates/t3dd_frame/src/step/tests.rs` (`let _ =` : ne change pas) et `crates/t3dd_ecs/tests/common/runner.rs` (une ligne : `me.pump(budget)?`, la fonction rendant déjà une erreur). **Demande à `frame.md`** (texte à verser par l'agent qui conduit) : « `AttachedThread::pump` rend `Result<PumpReport, TaskError>` et refuse `task.wait_inside_task` quand il est appelé depuis une tâche (`ordonnanceur.md` amendement 34 point 24). Le conducteur n'appelle pas `pump` (ni ce design ni `crates/t3dd_frame/src`, lus le 2026-11-30) ; s'il l'appelle un jour, c'est hors de toute tâche, et une erreur rendue remonte, jamais avalée. L'aide d'essai de `crates/t3dd_frame/src/step/tests.rs` garde `let _ =` et ne change pas. » **Demande à `core.md`** (texte à verser par l'agent qui conduit) : « `AttachedThread::pump` rend `Result<PumpReport, TaskError>` et refuse `task.wait_inside_task` quand il est appelé depuis une tâche (`ordonnanceur.md` amendement 34 point 24). La façade n'appelle pas `pump` (ni ce design ni `crates/t3dd_engine/src`, lus le 2026-11-30) ; si un lot l'y appelle, c'est sur le fil de l'hôte, hors de toute tâche, et l'erreur remonte en `EngineError` de même code, jamais avalée. » **Essai** : `pump_inside_a_task_is_refused_at_once` (`crates/t3dd_tasks/tests/l2_task_ends.rs` : un fil attaché deux fois, A et B, deux attaches de rôle `Main` à deux ordonnanceurs distincts, chacune avec sa tâche liée (`spawn_fixed_to` ; point 26) ; la tâche liée à A, jouée par `A.pump`, appelle `B.pump` (B tenu dans une case locale au fil que la tâche emprunte) : `Err` de code `task.wait_inside_task`, et la tâche liée à B n'a pas tourné ; puis, hors de la tâche, `B.pump` la joue ; faute : `pump` sans le refus → `Ok`, la tâche de B jouée dans celle de A). **Lot** : `tasks-fin-sans-blocage` (il possède `participant/attached.rs` et `caller.rs`), qui gagne par exception les seules lignes des appels de `pump` dans les essais nommés ci-dessus (ceux de `src/graph/api.rs` et de `src/participant/context.rs` compris, point 26), et la ligne de `crates/t3dd_ecs/tests/common/runner.rs` ; `tasks-travaux-panique` touchant `tests/l4_jobs.rs`, l'ordre du point 14 vaut (le second à partir attend la fusion du premier). **Le manuel** (`docs/manual/scheduler.md`) : `pump` refusé dans une tâche, comme `wait` | §4, §3.10, §14 |
| 25 | (2026-11-30 ; demandé par `core.md` amendement 25 point 278 (n), M7 de sa conformité ; **précise** le §4 et l'amendement 12 point 2) **L'issue d'une exécution qui échoue dit l'origine du nœud.** **Le constat, sur le code** (`develop`) : un nœud d'origine gabarit, ou tout nœud quand `task.panic.on_system` vaut `stop` (le drapeau `panic_stop`, `graph/config.rs`), qui panique fait échouer l'exécution (`graph/run.rs`, `panicked`, puis `fail(node, task.node_panicked)`) ; elle finit en `RunOutcome::Failed { node, code }`, qui nomme le nœud sans son origine (`NodeOrigin`, `graph/spec.rs`, que `NodeSpec` porte déjà) : la façade ne peut pas dire une panique d'un système, sous `stop`, d'une panique d'un nœud du gabarit, et `engine.stopped_on_panic` les publierait sous la même source. **La règle** : `RunOutcome::Failed` porte l'origine du nœud qui a fait échouer l'exécution, lue dans sa spécification à l'échec, pour toute faute (une panique, une faute rendue par un nœud). **Le §4 change** : `Failed { node: &'static str, origin: NodeOrigin, code: ErrorCode }` (accordé en place), et `NodeOrigin` est exporté. **Comment, sans rien payer hors d'un échec** : l'issue gardée (`OutcomeWords`, `graph/table.rs`, trois mots) porte l'origine dans sa sorte (une quatrième constante de structure, « échouée, nœud du gabarit », à côté de « échouée »), si bien qu'aucun mot ne s'ajoute ; `graph/run.rs` la choisit en bâtissant l'issue de l'échec, et `outcome` la relit. **Essai** : `a_failed_run_says_the_origin_of_its_node` (`crates/t3dd_tasks/tests/l3_graph.rs` : sous `task.panic.on_system = stop`, un nœud de système qui panique : l'exécution rend `Failed` avec `origin = System` ; un nœud du gabarit qui panique : `origin = Template`) ; faute : l'origine posée toujours `Template` → le premier cas tombe. **Ce qui change pour les appelants** : les motifs écrits avec `..` ne changent pas (ceux de `t3dd_frame` et de `t3dd_ecs`, lus le 2026-11-30) ; seuls les essais de la crate qui bâtissent ou filtrent `Failed` sans `..` gagnent le champ (`tests/l3_graph.rs`, `tests/l3_no_allocation.rs`). **Le lot** : `tasks-fin-sans-blocage`, qui gagne `src/graph/run.rs` (la seule fin d'une exécution qui échoue), `src/graph/table.rs` (`OutcomeWords`) et `src/graph/spec.rs` (l'export de `NodeOrigin`, s'il manque), plus ces lignes d'essai ; il peut les prendre sans croiser un lot ouvert : aucune ligne de plan ouverte ne les tient (lu dans `docs/plan/P1-lots.md` le 2026-11-30 : `tasks-liberation-graphes`, qui tenait `graph/table.rs`, est fusionné ; `tasks-amorcage` ne tient que `graph/mod.rs`) ; l'agent qui conduit le confirme en écrivant la ligne. **`core-L7b`** part après la fusion de ce lot et lit l'origine ; s'il part avant, il distingue par le nom du nœud (les nœuds du gabarit que `frame.md` nomme) et le dit, jusqu'à la fusion | §4, §3.24, §14 |
| 26 | (2026-11-30 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; **ce que la dernière lecture laisse ouvert** (`.claude/worktrees/comptes-rendus/conformite/ordonnanceur-amendement-34-conformite-3-2026-11-30.md`, « Mineurs qui restent », m-n et m-o, que DEC-278 dit portés par la ligne de plan de `tasks-fin-sans-blocage` : ce point les verse dans le texte, avec les mots de cette ligne), **et un fait du point 21 (a), relu** ; aucune règle neuve, aucune promesse retirée (DEC-264) ; **précise** les points 21 (a) et 24) (a) **m-n, les appelants de `pump` dans la crate** : trois fichiers de `src` lisent, sous `cfg(test)`, un champ du rapport de `pump` (`let report = me.pump(..)` puis un champ ; `.idle` ; `.ran`) et ne se compileront plus avec la signature du point 24 : `src/graph/api.rs` (lignes 799, 1101, 1106 et 1115), `src/participant/context.rs` (ligne 324) et `src/graph/table.rs` (lignes 1451 et 1607 ; ce fichier est déjà au lot par le point 25) ; lignes relues sur `develop` le 2026-11-30. Le lot gagne, par exception, ces seules lignes d'essai. **Accordé en place** au point 24 (« Ses appelants » et « Lot »). (b) **m-o, l'essai `pump_inside_a_task_is_refused_at_once`** : A et B sont deux attaches de rôle `Main` à deux ordonnanceurs distincts, chacune avec sa tâche liée (`spawn_fixed_to`) ; la tâche liée à A, jouée par `A.pump`, appelle `B.pump`. **Accordé en place** au point 24 (« Essai »). (c) **Le défaut de `task.panic.capture_backtrace`** : le point 21 (a) disait « avec la capture éteinte, le défaut, rien ne compterait » ; le défaut déclaré est vrai (§9 ; `crates/t3dd_tasks/src/commands/settings.rs`, `TaskPanicSettings`, `default = true`, et `SchedulerConfig::default` prend les défauts déclarés, lus le 2026-11-30) ; la valeur fausse que la quatrième lecture lisait (`graph/config.rs`, `GraphTunables::new`) n'est que celle du commutateur avant l'application de la configuration, que `GraphTunables::new` fait aussitôt. La règle du point 21 (a) ne change pas : avec la capture éteinte, un choix permis, le crochet installé seulement avec elle ne compterait rien ; `Scheduler::start_with` l'installe donc toujours, et l'essai `a_panic_of_the_application_is_taken_up_without_capture` garde son sens. **Accordé en place** au point 21 (a). **Accords de pure citation, faits en place sans point** : la question 3 (en-tête et point 23) et la justification du point 24 citent EX-9 et la règle n°2, comme DEC-278, et non plus DEC-277 (m-p) ; l'amendement 26 point 3 nomme `Scheduler::start_with`, `Scheduler::new` n'existant pas (m-l). **Lot** : `tasks-fin-sans-blocage`, sans fichier de plus que ceux que sa ligne de plan tient déjà. Le statut et le bloc « Validation » ne changent pas | points 21 (a) et 24, §14 |
| 27 | (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, arrêt de l'implémenteur de `tasks-travaux-panique` ; **précise** l'amendement 30 point 10 et le point 22 (1) ; avec `commandes.md` amendement 44 point 8 ; aucune promesse retirée (DEC-264)) **Ce que « rendu en faute » veut dire, pour chaque sorte de travail.** **Le constat** (tête `559840ab` de la branche du lot, et sa relecture complète du 2026-12-01) : le worker survit, mais (i) `task.job_panicked` n'est déclaré nulle part ; (ii) `SteppedJobState` n'a pas d'état de faute : un travail par étapes qui a paniqué se lit `Finished`, même annulé ; (iii) un travail de commande, déplacé dans `Registry::step_job`, part avec la panique : le registre ne ferme pas sa case, l'appelant n'a jamais de réponse, et la place comptée dans `job.max_running` n'est jamais rendue (après `max_running` paniques, le registre refuse tout travail). (a) **Le code** : `task.job_panicked` entre à la liste fermée du §4 (accordé en place) et dans `participant/error.rs` (`error_code!` et la liste `ALL`), **sans variante de `TaskError`** : aucun appel ne le rend en erreur, il n'est lu que dans l'état d'un travail. (b) **Un travail par étapes du moteur** : `SteppedJobState` gagne `Failed { code: ErrorCode }`, aujourd'hui toujours `task.job_panicked` (la forme de l'inscription d'amorçage, amendement 29 point 6, et de `RunOutcome::Failed`). Le mot de fin de la place (`ended`) passe de « génération, puis un bit : annulé » à « génération, puis deux bits d'issue » (fini, annulé, en faute) : la génération tient en 61 bits (`PHASE_BITS` vaut 3), le mot en 63 ; toujours une seule écriture à la fin, rien de plus sur le chemin d'un pas qui ne panique pas. **La panique l'emporte sur l'annulation** : un travail annulé dont le pas panique se lit `Failed`. L'issue se lit tant que la place n'a pas fini un autre travail, comme `Cancelled` aujourd'hui (limite inchangée, dite dans la documentation de `job_state`). Accordé en place au §3.13 et à l'esquisse de `job_state` (amendement 21). (c) **Un compte des paniques de travaux dans `task.status` : non retenu.** La promesse est tenue par celui qui a lancé le travail (sa poignée, ou la réponse de sa commande) et par le journal (niveau `error`, lisible par `journal.*`) ; un compte ajouterait un champ à `task.status` et le fichier `src/diagnostics.rs`, tenu par `tasks-fin-sans-blocage`, sans promesse qui le demande. (d) **Un travail de commande : c'est le registre qui attrape**, parce que seul il tient de quoi répondre (l'enveloppe, la case, ce que la préparation a pris) : `commandes.md` amendement 44 point 8 (la panique du gestionnaire devient l'erreur `internal` du pas, et le chemin d'échec déjà écrit ferme le travail, rend sa place et répond). Le code est `command.internal`, et non `task.job_panicked` : c'est le registre qui répond, et `t3dd_command`, sous `t3dd_tasks`, ne rend que les codes qu'il possède (`commandes.md` §3.5.3), dont `internal`, « défaut du moteur ; un rapport est écrit au journal » (retouche de la conformité du 2026-12-01). Le registre écrit ce rapport lui-même, par `t3dd_journal`, que `t3dd_command` gagne en dépendance (couche 0 sous couche 1, sans cycle ; `commandes.md` amendement 44 point 8). **La protection de `job.rs` autour de `Registry::step_job` reste** : elle ne voit plus qu'une panique du code du registre lui-même, hors du gestionnaire ; elle écrit au journal que l'appel de la commande reste sans réponse (un défaut du moteur), rend la place de l'ordonnanceur, et le worker survit (le registre est hors de la crate : son état lui reste, point 21 (b)). Ce dernier cas ne se ferme pas davantage : le travail, déplacé dans l'appel, est perdu avec la panique, et rien hors de lui ne sait répondre ; la règle de code (ni `unwrap` ni `expect`, `07-conventions-rust.md`) le tient. (e) **`task.panic.on_system` ne s'applique pas à un pas de travail** : comme une tâche d'amorçage (amendement 29 point 6), le travail est rendu en faute et le moteur continue ; son lanceur décide. **Coût** : la protection n'alloue rien et ne prend aucun verrou quand rien ne panique ; les essais d'allocation des pas (`tests/l4_no_allocation.rs`) restent verts sans changement. **Essais**, dans `crates/t3dd_tasks/tests/l4_jobs.rs` : `a_panicking_job_step_keeps_its_worker`, complété (la poignée lit `Failed { code: task.job_panicked }`, et celle d'un travail annulé dont le pas panique aussi ; faute : `end` écrit l'issue sans la panique → la poignée lit `Finished`) ; `a_panicking_command_job_answers_its_caller`, neuf (une commande `background` dont le gestionnaire panique, avec `job.max_running` à 1 : l'appelant reçoit l'échec `command.internal`, `job.status` le lit, puis un second travail de la même commande tourne et répond ; faute : la protection du registre retirée → aucune réponse dans `LIMIT`, et le second travail refusé). **Lot** : `tasks-travaux-panique`, avec quatre exceptions à écrire à sa ligne de plan : `crates/t3dd_tasks/src/participant/error.rs` (le seul code `JOB_PANICKED` ; le fichier est à `tasks-fin-sans-blocage`, pas lancé, qui part après ce lot), `crates/t3dd_command/src/jobs.rs` (la seule protection dans `Registry::step_job`, `commandes.md` amendement 44 point 8) et la seule ligne `t3dd_journal` des `[dependencies]` de `crates/t3dd_command/Cargo.toml` (même point ; `commandes-L3`, en cours, et `commandes-L14` tiennent d'autres lignes de ce fichier : le second à fusionner reprend `develop`), et une phrase de `docs/manual/scheduler.md` (un pas qui panique : la poignée lit `Failed`, la commande répond `command.internal`, le worker continue ; le fichier est à `tasks-fin-sans-blocage`). Le statut et le bloc « Validation » ne changent pas | §3.13, §4, §14 |
| 28 | (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, second tour de la relecture complète de `tasks-travaux-panique` (`.claude/worktrees/comptes-rendus/relectures/tasks-travaux-panique-t2-rapport-2026-12-01.md`, constat faible 2 et « Style ») ; retouché le 2026-12-01 après la conformité des accords (`.claude/worktrees/comptes-rendus/conformite/accords-tasks-travaux-panique-t2-conformite-2026-12-01.md` : le quatrième appelant `graph/compile.rs` ; la règle (b) dite là où elle tient et là où elle ne tient pas encore) ; **précise** le point 27 (d) ; garde vraie la règle de l'amendement 25 points 13 et 15 ; avec `commandes.md` amendement 44 point 9 et `core.md` amendement 25 point 286 ; aucune promesse retirée (DEC-264)) **La pile d'une panique que le registre attrape est lâchée par le lanceur, sur le fil de la panique.** (a) **Le constat** (tête `c1edaeb0`) : `task.panic.capture_backtrace` est allumé par défaut (point 26 (c)) ; le crochet des paniques (`capture_here`, `src/diagnostics.rs`) range la pile de toute panique d'un fil de l'ordonnanceur dans la case de ce fil. Avant le lot, la panique du gestionnaire d'une commande remontait jusqu'à `command_step_panicked`, où `step_panic_message` reprenait la pile et la lâchait ; depuis le point 27 (d), le registre arrête la panique avant : la pile (une `Backtrace` aux symboles non résolus) reste dans le fil jusqu'à sa panique suivante ou son départ, contre la règle écrite (amendement 25 points 13 et 15 ; documentation d'`install_panic_hook` : une pile ne survit pas à sa panique). (b) **La règle** : qui attrape, sur un fil de l'ordonnanceur, la panique d'un code qu'il appelle lâche ou rapporte sa pile (hors d'un fil de l'ordonnanceur, le crochet ne garde rien : aucune capture n'y est allumée, `capture_here`). `t3dd_command`, sous `t3dd_tasks`, ne voit pas la case du fil : il **prévient son lanceur**, sur le fil même de la panique, par `BackgroundRunner::handler_panicked(&self)` (`commandes.md` amendement 44 point 9 (a)) ; `JobRunner` l'implémente en lâchant la pile (`drop(take_panic_stack())`, ce que fait `step_panic_message`). **Lâchée, pas écrite** : la règle des pas de travail (« seul un nœud garde la sienne », point 27) ne change pas, et résoudre ses symboles prendrait, sur un worker, le verrou du processus que prend la résolution (amendement 25 point 15) ; la ligne du journal reste celle du registre. **Où la règle tient, et où pas encore** (toutes les prises d'une panique de `crates/`, relues sur la tête `c1edaeb0` le 2026-12-01) : dans `t3dd_tasks`, un nœud prend la sienne (`caught_panic`, pour un lot, un plan, une fin de nœud, un nœud exclusif, une tâche de la réserve d'un nœud), un pas de travail, son lâcher, un amorçage et une fin de port lâchent la leur ; dans `t3dd_command`, le registre, par l'avis de ce point. **Deux prises de `t3dd_tasks` ne la tenaient pas ; ce point les ferme dans ce lot**, par le même moyen, une ligne dans leur seule branche de panique : (1) **la liaison d'un nœud** (`CompiledGraph::bind`, `src/graph/compile.rs` : jouée aux nœuds S2 (la naissance d'une piste) et S6 du lot de service, sur un fil de l'ordonnanceur, `crates/t3dd_frame/src/service/`) lâche la pile (`drop(take_panic_stack())`) avant d'écrire sa ligne du journal, comme une fin de port ; (2) **la marque de pas d'une entrée** (`Exec::panicked`, `src/graph/run.rs`), lue après la panique d'un système : la pile du système est déjà prise par `caught_panic`, et celle d'un `step_mark` qui panique à son tour restait dans la case ; la branche de panique la lâche, au lieu de `unwrap_or(0)` (la marque reste 0). **Non couvert par ce point** : l'hôte des modules (`t3dd_module`) attrape la panique du code d'un module sur un fil de l'ordonnanceur sans lâcher sa pile : la préparation d'un module (`PrepareJob::step`, `src/host/prepare_job.rs`, un travail en pas joué par un worker) et les appels du nœud S3 et de l'élagage (`caught`, `drop_caught`, `src/host/serve.rs`). `t3dd_module` ne voit pas la case du fil (`take_panic_stack` est `pub(crate)`) : le même moyen n'y suffit pas ; le fermer demande une interface publique de `t3dd_tasks`, à concevoir, puis un lot de `t3dd_module` ; écart ouvert dans `docs/plan/ETAT.md`. D'ici là, une telle pile (une `Backtrace` aux symboles non résolus, au plus une par fil) vit jusqu'à la panique suivante de ce fil, qui remplace la case, ou jusqu'à son départ ; aucune autre pile n'est faussée : un nœud prend la sienne d'abord, un pas de travail lâche la sienne. (c) **Coût** : l'appel n'a lieu que dans la branche de panique du registre ; le chemin d'un pas qui ne panique pas ne gagne ni accès au stockage local du fil, ni allocation, ni verrou, ni comparaison. Les deux lignes de (b) (1) et (2) ne sont que dans les branches de panique : une liaison et une marque de pas qui ne paniquent pas ne changent pas. (d) **Écartés** : reprendre la pile dans `job.rs` après chaque `owner.step_job` (un accès au stockage local du fil à chaque pas, sur le chemin qui ne panique pas) ; une variante de `JobPoll` (publique, déjà écartée par `commandes.md` amendement 44 point 8, et qui devrait aussi dire le travail mis en attente de son stockage après la panique) ; garder la pile et le dire (contraire aux points 13 et 15, une `Backtrace` gardée par worker) ; un crochet qui ne capture pas (il ne sait pas, à la panique, qui l'attrapera). (e) **Le texte d'une panique** : `panic_message` quitte `src/graph/run.rs` et la réexportation de `src/graph/mod.rs` ; `graph/run.rs`, `graph/compile.rs`, `priming.rs` et `step_panic_message` (`job.rs`) appellent `t3dd_base::panic_text` (`core.md` amendement 25 point 286). **Essai**, dans les essais de `src/job.rs` : `a_stack_the_registry_caught_is_let_go` : sur le fil de l'essai, le crochet installé (`install_panic_hook`) et la capture allumée pour ce fil (`capture_for_this_thread`), une panique attrapée y laisse une pile ; `JobRunner::handler_panicked` appelé, `take_panic_stack()` rend `None` ; la capture est rendue à la fin (`capture_for_this_thread(None)`) ; faute posée : le corps de `handler_panicked` vide (le défaut du trait), la pile est encore là et l'essai tombe. **Essai** de (b) (1), dans les essais de `src/graph/compile.rs` : `a_panicking_binding_lets_its_stack_go` : sur le fil de l'essai, le crochet installé et la capture allumée comme ci-dessus ; un graphe compilé dont un nœud panique dans `bind` ; `bind` le refuse (`task.bind_failed`, le graphe rendu), puis `take_panic_stack()` rend `None` ; la capture rendue à la fin ; faute posée : la ligne qui lâche la pile retirée, la pile est encore là et l'essai tombe. **Essai** de (b) (2), dans les essais de `src/graph/run.rs` : `a_panicking_step_mark_lets_its_stack_go` : un ordonnanceur sans worker, le fil de l'essai attaché, seul à jouer (`with_config`), la capture allumée (le défaut) ; un système qui panique, suivi d'un nœud exclusif qui finit, et une exécution lancée avec une entrée dont `step_mark` panique (la forme de `a_panicking_step_mark_gives_the_input_back`, `tests/l3_graph.rs`) ; l'exécution finie, le système suspendu à la marque 0, `take_panic_stack()` rend `None` sur le fil de l'essai ; faute posée : `unwrap_or(0)` remis, la pile de `step_mark` est encore là et l'essai tombe. **Lot** : `tasks-travaux-panique` : `crates/t3dd_tasks/src/job.rs` (déjà au lot : `JobRunner::handler_panicked`, `step_panic_message`, l'essai), et les exceptions de `core.md` amendement 25 point 286 (`src/graph/run.rs`, `src/graph/mod.rs`, `src/graph/compile.rs`, `src/priming.rs`), dont `src/graph/compile.rs` (la seule `CompiledGraph::bind` et un module d'essai neuf) et `src/graph/run.rs` (la seule `Exec::panicked` et un essai) portent aussi (b) (1) et (2) ; `src/diagnostics.rs`, tenu par `tasks-fin-sans-blocage`, ne change pas. Ce qui reste ouvert pour `t3dd_module` n'est à aucun lot de ce point. Le statut et le bloc « Validation » ne changent pas | §3.13, §3.24 |
| 29 | (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, arrêt de l'implémenteur de `tasks-fin-sans-blocage` ; **précise** le point 20 ; aucune promesse retirée (DEC-264)) **Un démarrage qui échoue baisse sa propre attente avant de rendre son erreur.** **Le constat** (tête `e30b3453` de la branche du lot) : l'état partagé naît avec l'attente du démarrage posée (`waiter` : le fil qui démarre ; `waiter_waits` vrai), que le démarrage baisse à sa fin ; le point 20 fait qu'un seul fil attend à la fois : un arrêt qui trouve `waiter_waits` levé ne pose pas son attente et n'attend pas. Quand la croissance d'une famille échoue (`grow` rend `task.thread_spawn_failed` ou `task.too_many_threads` ; la place d'un fil refusé est déjà rendue par `spawn_worker`), `Scheduler::start_with` rend l'erreur, et la chute de l'ordonnanceur arrête ce qui est déjà lancé ; sans rien de plus, cet arrêt trouverait levée l'attente d'un démarrage fini : il n'attendrait pas les workers lancés (contre l'amendement 26 point 17, sur un fil qui peut attendre), et laisserait `waiter_waits` levé, si bien qu'un worker qui part plus tard réveillerait pour rien le fil qui a démarré. **La règle** : le démarrage est l'attendeur de sa propre attente ; **sur toute sortie en erreur après la naissance de l'état partagé, il baisse `waiter_waits` avant de rendre l'erreur**, par la même fonction que l'arrêt qui a posé la sienne (`end_wait`, `participant/rest.rs`) : la règle du point 20, « seul celui qui a posé l'attendeur la baisse », appliquée au démarrage. La chute qui suit pose alors son attente et attend les workers lancés, comme tout arrêt sur un fil qui peut attendre. Aujourd'hui, la seule sortie en erreur après cette naissance est la croissance ; une sortie ajoutée plus tard suit la même règle. Un déroulement du démarrage (une panique du fournisseur de fils) n'est pas couvert : sa chute n'attend pas les workers lancés, qui partent seuls à l'arrêt écrit ; limite dite (retouche du 2026-12-01, mineur m5 de la conformité de ces accords, écrite par l'architecte, validée par DEC-233 après sa conformité). **Coût** : rien hors d'un démarrage qui échoue. **Essai** : `a_start_that_fails_to_grow_waits_for_the_workers_it_started`, dans le module d'essai de `participant/scheduler.rs` : un fournisseur de fils d'essai lance le premier des deux workers demandés et refuse le second (`task.thread_spawn_failed`) ; `start_with` rend cette erreur ; un compte local au fil, sous `cfg(test)` seulement, des arrêts qui ont posé leur attente (`stop_here`, quand il attend) dit un arrêt sur le fil de l'essai ; puis chaque corps lancé par le fournisseur finit (attente bornée par la limite des essais de la crate). **Faute posée** : la ligne qui baisse l'attente retirée → le compte dit zéro. Pourquoi un compte, et non le moment où le worker part : l'arrêt attend que la place soit rendue, et le corps finit juste après ; lire au retour la fin du corps, ou une libération faite par un autre fil de l'essai, serait une course, qui ferait tomber l'essai à tort ou passer la faute. **Lot** : `tasks-fin-sans-blocage`, `participant/scheduler.rs` (déjà au lot). Le statut et le bloc « Validation » ne changent pas | §3.11, §4 |

**Amendement 35 (2026-12-02 ; écrit par l'architecte en brouillon, sa validation revient à l'agent qui conduit, DEC-233 ; demandé par `gpu.md` amendement 10 ligne 214, l'arrêt 1 du troisième auteur de `gpu-L3` ; retouché le 2026-12-02 après sa conformité (`.claude/worktrees/comptes-rendus/conformite/accords-gpu-L3-arrets-3-conformite-2026-12-02.md` : M4, m1 à m4, m11), écrit par l'architecte en brouillon, sa validation revient à l'agent qui conduit, DEC-233)** : une lecture publique de ce qu'est le fil appelant pour l'image, sans rien écrire sur le chemin d'une tâche. Aucune promesse retirée (DEC-264), aucun `unsafe`, aucun réglage neuf, aucun code d'erreur neuf. Accords en place à verser par l'agent qui conduit à la validation : le §4 (les esquisses du point 2), le §3.11 (une phrase après la table des rôles : « ce qu'une attache de rôle `Conductor` dit à la lecture du fil : point 2 de l'amendement 35 »). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**le besoin, vérifié** sur `develop` à `cb8c26bf` et sur la branche de `gpu-L3` à `1ae73aef`) `gpu.md` §3.11 refuse `wait_until` « sur un worker de frame et sur le fil du conducteur » (`gpu.wait_in_frame`), et sa ligne 212 (a) refuse de même une soumission hors image (`gpu.background_in_frame`), « par la même lecture du fil ». Rien de public ne la donne : la marque d'un worker (`WORKER`, `participant/caller.rs`) ne dit pas sa famille, la famille d'un occupant (`Occupant::family`, `participant/mod.rs`) est `pub(crate)` et se lit par une place que le fil ne connaît pas, et le rôle d'une attache n'est noté nulle part dans le fil (`Attachment`, `participant/caller.rs`, ne tient que son nom, ses tours et sa place). `t3dd_topology::current_thread_class` relit la classe auprès du système (un appel au système par lecture) et une classe ne dit pas un rôle (le conducteur et une attache `Participant` prennent la même, `task.conductor_class`) | §3.10, §3.11 |
| 2 | (**la règle et sa forme**) **`t3dd_tasks` dit ce qu'est le fil appelant pour l'image, en une seule fonction.** Esquisses (§4) : `#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub enum CallingThread { FrameWorker, Conductor, FrameTask, Other }` ; `impl CallingThread { pub const fn holds_an_image(self) -> bool; pub const fn name(self) -> &'static str; }` ; `pub fn calling_thread() -> CallingThread`. **Ce que chaque réponse veut dire**, lue dans cet ordre, la première qui vaut l'emporte : (a) `FrameWorker` : un worker de la famille de frame, quoi qu'il joue (une tâche d'image, un pas de travail du rayon des pas entre deux exécutions, rien) ; (b) `Conductor` : un fil qui tient une attache de rôle `Conductor` (`AttachedRole::Conductor`), vivante ; (c) `FrameTask` : un fil qui joue maintenant une tâche d'une bande de l'image (`Band::Urgent` ou `Band::Frame`) sans être un worker de frame : un worker de service qui aide la frame (`task.service_helps_frame = steal`, §3.3), une attache `Main` ou `Participant` qui joue une tâche liée ou volée de ces bandes. Une tâche jouée sur place (`Placed::RunNow`) dans une tâche de l'image se lit par sa propre bande : une tâche `Service` ou `Deferred` ainsi jouée se lit `Other` (le mot ne dit que la tâche la plus intérieure) ; limite dite (retouche du 2026-12-02, m2) ; (d) `Other` : tout le reste. `holds_an_image` est vrai pour (a), (b) et (c) ; `name` rend « a frame worker », « the conductor », « a task of the frame bands », « another thread » (le texte qu'un refus cite). **Ce qu'elle répond sur les autres fils** : le fil de veille du GPU et tout fil dédié (`spawn_dedicated`, rôles `Service` et `Peripheral`), qui ne portent aucune marque (amendement 32 point 1) : `Other` ; un worker de service qui joue une tâche des bandes `Service` ou `Deferred` (dont le pas d'un travail de commande, qui ne tourne jamais sur un worker de frame, amendement 21 point 5), ou qui sert le récepteur du conseil hors d'une tâche : `Other` ; le fil principal attaché en `Main` hors d'une tâche liée des bandes de l'image : `Other` ; un fil que l'ordonnanceur ne connaît pas (un fil du jeu, un fil d'un outil, le fil d'un essai) : `Other` ; un fil qui finit et dont les marques locales sont déjà détruites : `Other` (il ne fait plus le travail d'une image). **Ce qu'elle ne décide pas** : chaque appelant choisit ce qu'il refuse ; `gpu.md` refuse les trois premières pour ses attentes et ses soumissions hors image (amendement 10 ligne 214), et une attente que `gpu.md` ne refuse que « sur un worker de frame » (`wait_frame_latency`, le sommeil d'un outil de faible latence, §3.20 de `gpu.md`) choisira, à son lot, les sortes que son texte refuse : c'est pourquoi la lecture rend une sorte, et non un booléen. Le fil de présentation et celui d'un casque sont des fils dédiés (`presentation.md` §3.6) : `Other` | §3.10, §3.11, §4 |
| 3 | (**les marques, écrites hors de toute tâche**) Trois lectures locales au fil, dans `participant/caller.rs`, sans écriture neuve sur le chemin d'une tâche ni d'un repos (la règle de l'en-tête de ce fichier tient). (a) **Un worker** : `WorkerThread::mark` prend sa famille, son ordonnanceur et sa place (`mark(family: Family, shared: &Arc<Shared>, place: usize)`), et écrit, à côté de `WORKER`, une case locale au fil `WORKER_AT: RefCell<Option<WorkerAt>>` (`struct WorkerAt { family: Family, shared: Arc<Shared>, place: usize }`, `const` à l'initialisation) ; sa chute la vide (la même garde, déroulement compris). Une écriture à la naissance du worker, une à son départ ; l'`Arc` cloné y est une incrémentation atomique, hors image ; le worker tient déjà le sien pour sa vie (`worker_main`), si bien que la durée de vie de l'état partagé ne change pas. (b) **Une attache** : `Attachment` gagne `conductor: bool`, écrit par `note_attachment(spins: u32, conductor: bool)`, que `attach` appelle avec `role == AttachedRole::Conductor` ; il part avec l'attache (`forget_attached`, inchangé). Une écriture à l'attache, rien d'autre. (c) **La bande jouée** : rien de neuf ; c'est le mot `running` de la place (la bande de la tâche jouée, plus un), que `run_found` et `run_inline` écrivent déjà autour de chaque tâche (retouche du 2026-12-02 : `run_inline` au lieu de `run_pooled`, qui n'écrit pas le mot, lu dans `participant/worker.rs`) (`participant/worker.rs`) ; un worker de service le lit par `WORKER_AT`, une attache par `runs_at`, comme `refuse_wait` le fait déjà (le mot est écrit par le fil même qui le lit : une lecture `Relaxed` voit sa propre écriture) | §3.10, §3.11 |
| 4 | (**le coût**) Une lecture : au plus une lecture de `WORKER_AT` (un emprunt local au fil, sans verrou) et une lecture atomique du mot `running` de sa place, puis un emprunt de la liste des attaches et, par attache du fil, une comparaison et au plus une lecture atomique ; **aucune écriture, aucun verrou, aucune allocation, aucun appel au système** (une case locale au fil se lit dans l'espace du fil). Le premier accès d'un fil à ses cases locales peut faire réserver par le système la mémoire locale du fil (une fois par fil, par le système ou, selon la plateforme, par la liste des destructeurs de la bibliothèque standard, qui passe par notre allocateur ; un worker les touche à sa naissance, une attache à son attache) : non vérifié sur chaque plateforme, sans effet sur l'image. **Sur le chemin d'une tâche** : rien de plus qu'aujourd'hui (les écritures de (a) et (b) sont à la naissance et à l'attache). Mémoire : un pointeur, un entier et un octet par worker ; un octet par attache | §6, §9 |
| 5 | (**pourquoi ici, et les voies écartées**) La lecture est dans `t3dd_tasks`, qui crée les workers, tient leur famille, attache les fils et pose déjà le mot `running` : une seule source (DEC-072), une seule lecture pour toutes les crates qui ne doivent pas prendre le temps d'une image. **Écartées** : (a) deux lectures, l'une dans `t3dd_tasks` pour les workers, l'autre dans `t3dd_frame` pour le conducteur (une marque posée par `FrameConductor`) : deux sources que chaque appelant devrait lire ensemble, et une marque de plus dans `src/conductor/cycle.rs`, que six lots se partagent dans l'ordre (`docs/plan/P1-lots.md`, ligne de `frame-service-par-piste`) ; le rôle d'une attache dit déjà le conducteur (§3.11 : « `Conductor` : le conducteur de `frame.md` » ; `frame.md` amendement 13 point 114) ; (b) une preuve portée par l'appelant (un jeton « hors image » demandé par `submit_background` ou `wait_until`) : le jeton devrait être fait par quelqu'un qui lit le fil, la même lecture, et il changerait des signatures validées de `gpu.md` (§4, amendement 10 ligne 212) ; (c) la classe du fil relue auprès du système (`current_thread_class`) : un appel au système par lecture, et une classe n'est pas un rôle (point 1) ; (d) une liste des identifiants des fils de frame tenue par l'ordonnanceur et cherchée à chaque lecture : un verrou ou une recherche par lecture, et l'ordonnanceur qu'il faudrait atteindre ; (e) une case locale au fil où chaque tâche écrirait sa bande : une écriture de plus par tâche, contre la règle de l'en-tête de `caller.rs` et le chiffre de `bench/ordonnanceur`, alors que le mot `running` la tient déjà ; (f) la règle de `refuse_wait` (refuser toute tâche) : elle refuserait le pas d'un travail de commande qui attend la carte sur un worker de service (`gpu.resource.read`, `gpu.md` amendement 10 ligne 207), une attente permise parce qu'elle ne prend aucun temps d'image ; (g) ne refuser que les workers de frame et le conducteur, comme le texte d'avant : une tâche de l'image jouée par un worker de service qui aide, ou par le fil principal, pourrait attendre la carte et retenir l'image ; la sorte `FrameTask` refuse plus et ne retire rien | §11 |
| 6 | (**ce qui est fait mieux que le moteur étudié**) Le moteur étudié dit qui est le fil par une étiquette posée sur le fil, lue surtout par des vérifications de développement (absentes d'une version livrée), et il offre au fil du jeu une attente bloquante de tout le rendu. Ici : (1) la lecture vaut dans tout build, et l'appelant en fait un refus nommé, jamais une attente ni un plantage ; (2) elle suit le travail et non seulement le fil : une tâche de l'image jouée par un fil qui n'est pas un worker de frame est vue ; (3) elle ne coûte rien par tâche. Mesure : l'essai d'allocation du point 8 ; le coût par tâche, inchangé, par `bench/ordonnanceur` (« poser puis reprendre »), au lot `ordonnanceur-L6` | §1 |
| 7 | **Défauts D1 à D16** : **D2 oui** (le refus que permet la lecture garde les workers de frame libres pour l'image ; vérifié par `no_gpu_wait_on_frame_threads`, `gpu.md` §3.11) ; **D3 oui** (aucune attente de la carte ne peut retenir l'enregistrement d'une image, ni le conducteur qui lance la suivante ; mêmes essais) ; **D4 oui** (aucune allocation par lecture ; `calling_thread_allocates_nothing`, point 8) ; **D15 oui** (une attente de la carte sur un fil de l'image deviendrait une image irrégulière ; mêmes essais) ; **D14 oui** (aucun générique public : une fonction et une énumération ; revue) ; D1, D5 à D13, D16 : sans objet (une lecture locale au fil, sans donnée de jeu, sans rendu, sans fichier, sans réseau, sans travail par image) | §7 |
| 8 | (**les essais**, chacun avec sa faute posée ; tous attendent un fait, bornés par `LIMIT`, jamais un délai) dans `crates/t3dd_tasks/tests/l2_calling_thread.rs` (neuf) : `a_frame_worker_reads_as_a_frame_worker` (un ordonnanceur à un worker de frame et `task.service_helps_frame = never` : une tâche de la bande `Frame` lit `FrameWorker` ; faute posée : la famille non écrite à la naissance, `mark` rendu à sa forme d'avant → `Other`, l'essai tombe) ; `the_conductor_reads_as_the_conductor` (le fil de l'essai attaché en `Conductor` lit `Conductor`, puis, une seconde attache `Participant` du même fil vivante, toujours `Conductor` ; l'attache `Conductor` lâchée, `Other` ; faute posée : `conductor` écrit vrai pour tout rôle → l'attache `Participant` seule lit `Conductor`, l'essai tombe ; ou jamais écrit → `Other` d'emblée) ; `a_frame_task_elsewhere_reads_as_a_frame_task` (un ordonnanceur sans worker de frame, `task.frame_workers = 0`, un worker de service et `task.service_helps_frame = steal` : une tâche de la bande `Frame` postée de l'extérieur, jouée par le worker de service, lit `FrameTask`, une de la bande `Deferred` lit `Other` ; puis une attache `Participant` qui joue par `pump` une tâche liée de la bande `Frame` lit `FrameTask`, une liée de la bande `Service` `Other` ; faute posée : le mot `running` non lu pour un worker de service → `Other`, l'essai tombe) ; `other_threads_read_as_other` (un fil dédié de rôle `Service`, un fil de la bibliothèque standard, le fil de l'essai non attaché, une attache `Main` hors d'une tâche : `Other` chacun ; faute posée : `holds_an_image` vrai pour `Other`, ou `conductor` écrit pour `Main` → l'essai tombe) ; `calling_thread_allocates_nothing`, seul dans son binaire `crates/t3dd_tasks/tests/l2_calling_thread_no_allocation.rs` (neuf, comme `l2_no_allocation.rs`) (sous l'allocateur qui compte de `t3dd_alloc`, après une première lecture par fil : dix mille lectures dans une tâche d'un worker de frame et dix mille sur une attache `Conductor`, aucune allocation ; faute posée : le nom construit en `String` à chaque lecture → l'essai tombe) | §12 |
| 9 | (**la surface de commande et les réglages**) Aucun réglage. Aucune commande neuve : la lecture n'a pas d'état à elle ; ce qu'elle lit, la famille d'un worker et le rôle d'une attache, est déjà montré par la liste des fils (`task.thread.list` : `worker:frame`, `attached:conductor`) ; le refus qu'en fait un appelant est dit par son code (`gpu.wait_in_frame`, `gpu.background_in_frame`). Le manuel (`docs/manual/scheduler.md`) gagne une phrase : ce que dit `calling_thread`, sur quels fils, et qu'aucune tâche ne paie rien pour elle | §9, §16 |
| 10 | (**le lot `tasks-fil-image`**, P1, sur le chemin de la première fenêtre : `gpu-L3` l'attend à son étape R7, `gpu.md` amendement 10 ligne 216) **Fichiers possédés** : `crates/t3dd_tasks/src/participant/caller.rs` (`CallingThread`, `calling_thread`, `WorkerAt`, `WORKER_AT`, le champ `conductor` d'`Attachment`, les nouvelles signatures de `WorkerThread::mark` et de `note_attachment`) ; par exception, ces seules lignes : `src/participant/worker.rs` (l'appel de `WorkerThread::mark` dans `worker_main`), `src/participant/attached.rs` (l'appel de `note_attachment` dans `attach`), `src/participant/mod.rs` et `src/lib.rs` (les `pub use` de `CallingThread` et `calling_thread`), une phrase de `docs/manual/scheduler.md` ; `tests/l2_calling_thread.rs` (neuf) ; `tests/l2_calling_thread_no_allocation.rs` (neuf). **Dépend de** : la fusion de `tasks-fin-sans-blocage`, qui tient `caller.rs`, `worker.rs`, `attached.rs` et `docs/manual/scheduler.md` ; avec `tasks-voies-panique` et `tasks-destructeurs-panique` (même manuel, et tout fichier de ce lot que leur amendement nommerait), le second à partir attend la fusion du premier, et celui-ci passe devant (le chemin de la fenêtre, DEC-258) ; avec `core-L7b` (exception sur `src/lib.rs`), celui qui fusionne en second reprend `develop` et s'y adapte. **Critère de fin** : `tools/check.sh` ; les cinq essais du point 8 vus rouges sur leur faute posée ; `l2_no_allocation::a_warm_scheduler_allocates_nothing` toujours vert ; le code machine de `run_found`, de `run_inline` et de `run_pooled` inchangé (aucune ligne de ce lot dans ces fonctions : revue du diff) | §14 |
| 11 | (**ce que cela demande à `frame.md`**) Rien à coder : le conducteur est attaché en rôle `Conductor` par la façade (`frame.md` amendement 13 point 114) ; `frame.md` amendement 27 dit que c'est cette attache que la lecture voit, et ce qu'elle ne voit pas (un conducteur d'essai bâti sur une attache `Participant`) | `frame.md` amendement 27 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
