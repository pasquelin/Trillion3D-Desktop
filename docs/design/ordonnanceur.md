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


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md) | 698 | 3. Architecture … 3.7 Le graphe d'une étape |
| [03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md) | 692 | 3.8 Le monde pendant une étape : une seule forme pour les trois designs … 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136) |
| [03-03-3-23-seconde-passe-domaines-curs-inega.md](ordonnanceur/03-03-3-23-seconde-passe-domaines-curs-inega.md) | 370 | 3.23 Seconde passe : domaines, cœurs inégaux, énergie, conseils au système, fils de périphérique et du son, versions GPU … 3.24 Troisième passe : panique attrapée par système, cœur du son, écriture de fond, effets (DEC-185, DEC-202, DEC-204) |
| [03-04-3-25-ce-que-les-mesures-de-prep-ordonn.md](ordonnanceur/03-04-3-25-ce-que-les-mesures-de-prep-ordonn.md) | 424 | 3.25 Ce que les mesures de `prep-ordonnanceur` imposent (commit mesuré `51bdf39`, résultats versés en `6312072`) |
| [04-01-4-api-publique.md](ordonnanceur/04-01-4-api-publique.md) | 199 | 4. API publique |
| [09-01-9-surface-de-commande.md](ordonnanceur/09-01-9-surface-de-commande.md) | 164 | 9. Surface de commande … Dans l'éditeur |
| [12-01-12-plan-de-tests-et-de-mesures.md](ordonnanceur/12-01-12-plan-de-tests-et-de-mesures.md) | 134 | 12. Plan de tests et de mesures |
| [13-01-13-ecarts-risques-questions-ouvertes.md](ordonnanceur/13-01-13-ecarts-risques-questions-ouvertes.md) | 154 | 13. Écarts, risques, questions ouvertes … Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où |
| [13-02-reponses-du-mainteneur-2026-11-17-ce-q.md](ordonnanceur/13-02-reponses-du-mainteneur-2026-11-17-ce-q.md) | 547 | Réponses du mainteneur (2026-11-17) : ce qui a changé, et où |
| [amendements-001-041.md](ordonnanceur/amendements-001-041.md) | 696 | amendements 1-41 |
| [amendements-042-075.md](ordonnanceur/amendements-042-075.md) | 428 | amendements 42-75 |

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
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.1 Deux crates
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.2 Module au choix ou socle (DEC-101)
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.3 La topologie, et la règle des nombres de workers
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.4 Les classes de threads, posées et relues
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.5 Trois formes de tâches
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.6 Bandes de priorité, files, ordre de prise, vol
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.7 Le graphe d'une étape
[03-01-3-architecture.md](ordonnanceur/03-01-3-architecture.md)
### 3.8 Le monde pendant une étape : une seule forme pour les trois designs
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.9 Sommeil, réveil, rotation : un worker qui n'a rien à faire ne coûte rien
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.10 Attendre
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.11 Threads attachés, threads dédiés
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.12 Tâches de service et minuteurs
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.13 Travaux de fond : toute la machine quand aucune étape ne tourne
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.14 Voies : séquenceur et limiteur, un seul mécanisme
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.15 Suivre le matériel en marche (DEC-105, point 3)
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.16 Le contrat de l'arène de tâche (`core.md` §6.1), honoré
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.17 Compteurs, durées, profilage, sonde
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.18 Mêmes résultats à 1, 2 ou 8 workers : le contrat de `WorkerLocal` et des sorties rangées
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.19 Les threads qui occupent un cœur sans exécuter de tâches
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.20 Le budget d'un lot : rendre la borne observable
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.21 Une topologie donnée, pour les tests et les autres machines
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136)
[03-02-3-8-le-monde-pendant-une-etape-une-seu.md](ordonnanceur/03-02-3-8-le-monde-pendant-une-etape-une-seu.md)
### 3.23 Seconde passe : domaines, cœurs inégaux, énergie, conseils au système, fils de périphérique et du son, versions GPU
[03-03-3-23-seconde-passe-domaines-curs-inega.md](ordonnanceur/03-03-3-23-seconde-passe-domaines-curs-inega.md)
### 3.24 Troisième passe : panique attrapée par système, cœur du son, écriture de fond, effets (DEC-185, DEC-202, DEC-204)
[03-03-3-23-seconde-passe-domaines-curs-inega.md](ordonnanceur/03-03-3-23-seconde-passe-domaines-curs-inega.md)
### 3.25 Ce que les mesures de `prep-ordonnanceur` imposent (commit mesuré `51bdf39`, résultats versés en `6312072`)
[03-04-3-25-ce-que-les-mesures-de-prep-ordonn.md](ordonnanceur/03-04-3-25-ce-que-les-mesures-de-prep-ordonn.md)
## 4. API publique
[04-01-4-api-publique.md](ordonnanceur/04-01-4-api-publique.md)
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
[09-01-9-surface-de-commande.md](ordonnanceur/09-01-9-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](ordonnanceur/09-01-9-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](ordonnanceur/09-01-9-surface-de-commande.md)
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
[12-01-12-plan-de-tests-et-de-mesures.md](ordonnanceur/12-01-12-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-13-ecarts-risques-questions-ouvertes.md](ordonnanceur/13-01-13-ecarts-risques-questions-ouvertes.md)
### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)
[13-01-13-ecarts-risques-questions-ouvertes.md](ordonnanceur/13-01-13-ecarts-risques-questions-ouvertes.md)
### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](ordonnanceur/13-01-13-ecarts-risques-questions-ouvertes.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](ordonnanceur/13-01-13-ecarts-risques-questions-ouvertes.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](ordonnanceur/13-01-13-ecarts-risques-questions-ouvertes.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](ordonnanceur/13-01-13-ecarts-risques-questions-ouvertes.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[13-02-reponses-du-mainteneur-2026-11-17-ce-q.md](ordonnanceur/13-02-reponses-du-mainteneur-2026-11-17-ce-q.md)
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

*[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `workspace.md` amendement 46 déplace le module de mesure `built` de `probe.rs`, que possède `ordonnanceur-L5`, dans `probe/built.rs`, sans autre changement.]*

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

Les amendements sont rangés par tranches (texte intact) :

| Fichier | Amendements | Lignes |
|---|---|---|
| [amendements-001-041.md](ordonnanceur/amendements-001-041.md) | 1-41 | 696 |
| [amendements-042-075.md](ordonnanceur/amendements-042-075.md) | 42-75 | 428 |

**Amendement 76, « Ce que le code de `taches-pret-de-preparation` précise de l'amendement 72 »** — **brouillon, à valider par l'agent qui conduit (DEC-233)** (2026-12-15 ; écrit par l'implémenteur de `lot/taches-pret-de-preparation`, partie de `develop` à `705162e00` ; **numéro** : 76, vérifié libre le 2026-12-15 sur `develop`, dans l'historique de toutes les branches (`git log --all -S`) et dans les fichiers des arbres de `.claude/worktrees/` ; **aucune promesse retirée (DEC-264)** — le point 2 est la décision de l'agent qui conduit (DEC-090) au tour 1 de la relecture complète : un pas attendu par une personne garde ses workers attendus tant qu'aucun fil de préparation ne le prend ; repris le 2026-12-15 après le tour 1 de la relecture complète (points 1 à 13) ; aucun réglage de plus que les vingt-deux du point 7 de l'amendement 72, une commande (`task.preparation.status`), aucun code d'erreur, aucun `unsafe` ; une dépendance, `thread-priority` 3.1.1, celle de l'amendement 72). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Une panique sur un fil de préparation.** La chute d'un travail fini ou annulé avant son premier pas se fait sous la prise d'une panique, comme son pas (`ended_dropping`, `job.rs`) : une chute qui panique termine le travail en faute, dite au journal. Le fil de préparation tourne derrière la frontière d'un worker (`Frontier`, §3.24 « 1 bis ») : une panique de l'application est reprise, toute autre rend sa garde de vie, son compte, sa place, sa fiche et sa réservation avant de continuer. Essai `a_panic_in_a_helper_is_taken_up_and_the_stop_ends`. | §3.24 |
| 2 | **Un pas de préparation attendu par une personne** (décision de l'agent qui conduit, DEC-090). `gpu-L6` pose ses créations en `Interactive` tant que le chargement n'est pas fini (`creation_traits`). Un tel pas ne va à l'étagère de préparation que si des fils de préparation peuvent le prendre sous la règle en cours (`H > 0`) ; sinon — aucune fenêtre, le jeu en mode `off`, la pression `critical` —, il va d'abord aux workers attendus, comme avant (amendement 51). Les workers attendus gardent tout le reste du travail attendu. Essai `a_waited_step_keeps_its_waited_workers_while_no_helper_takes_it`. | amendements 51, 71, 72 |
| 3 | **Le nœud S3 n'attend rien.** Le relais de la fenêtre de chargement, qui tourne au nœud S3 du tracé principal, n'écrit qu'un mot atomique (la fenêtre de préparation voulue) et poste une tâche de service ; cette tâche, et la lecture de la pression à chaque tour, ouvrent, ferment et donnent la mémoire à la fenêtre de préparation. La mémoire résidente se lit hors du verrou ; la naissance des fils se fait dans la tâche de service. Essai `node_s3_asks_the_window_of_preparation_without_waiting`. | `core.md` amendement 90 point 2 (f) |
| 4 | **La naissance d'un fil.** Chaque place d'un jeu est réservée par un échange atomique (`claimed`) : une ouverture et une application en même temps ne font jamais deux fils dans une place. Après la barrière de la prise de place, l'arrêt est relu ; écrit, la naissance rend tout. Un fil né dans un arrêt ou dans un jeu renouvelé part avant le journal, l'arène et la priorité. Essai `births_at_once_never_share_a_place`. | point 3 |
| 5 | **`refresh` numéroté.** Chaque calcul de `H` et de `M` se numérote avant ses lectures ; s'il trouve un numéro plus récent après ses écritures, il recommence : les dernières écritures sont toujours celles de valeurs lues après le dernier changement, sans verrou (le rapport du conducteur l'appelle). Un fil relit `H` après avoir pris sa place sous la borne, et la rend si `H` a baissé. | amendement 72 point 3 |
| 6 | **Aucun réveil perdu.** (a) Une baisse de `H` ou de `M` avec un pas en attente réveille un worker de service ; un fil réveillé qui ne peut plus prendre passe son réveil. (b) Une place sous la borne prise pour rien est rendue avec une barrière, puis le preneur d'un pas en attente est réveillé. (c) La fermeture de la dernière exécution regarde aussi l'étagère de préparation (sans worker de service). (d) Aucun réveil quand l'étagère est vide (DEC-080). Scénarios du modèle des réveils : `preparation_wakes_after_a_take_that_fails`, `preparation_wakes_the_service_when_the_helpers_fall`, avec leurs fautes posées. | §3.9 |
| 7 | **Une classe changée pendant une fenêtre.** Le fil d'un jeu renouvelé qui part refait naître le jeu si sa règle s'applique encore (ses places étaient tenues) ; le jeu de l'écran de chargement qui suit la classe des workers de service est renouvelé quand cette classe change. Essai `a_class_changed_in_a_window_makes_the_set_again`. | amendement 72 point 7 |
| 8 | **Le garde.** (a) `H_fail` n'est plus oublié à `guard_memory_ms` : il remonte vers le plafond d'un pas de montée par période de mémoire sans reproche ; la montée par moitiés entre `H_safe` et `H_fail − 1` et le facteur d'un échec répété (au niveau qui a échoué la dernière fois ou au-dessus) s'appliquent. (b) Le garde revient à zéro à la chute de la dernière valeur de la fenêtre et quand le mode de jeu change. Essais `guard_climbs_by_halves_and_lowers_by_the_factor`, `guard_reset_forgets_its_levels`. | amendement 72 point 4 bis |
| 9 | **La borne de mémoire.** (a) En jeu sous Linux et Android, la hausse de `VmHWM` sur la rafale compte, à côté de la hausse la plus forte de `VmRSS`. (b) Une lecture manquée gâche la rafale, au lieu de compter zéro octet. (c) L'échantillonneur n'est armé qu'au début d'une rafale (le passage de 0 à 1 création en vol, hors image) et désarmé à sa fin (D16). (d) Armer et désarmer se décident sous le verrou du minuteur, la fenêtre relue : aucun minuteur perdu ni doublé. (e) `/proc/self/status` se lit une fois, dans un tampon de taille fixe. Essais `the_status_gives_resident_and_peak`, `a_burst_counts_the_rise_of_the_peak_and_drops_a_missing_reading`. | amendement 72 point 6 |
| 10 | **Les classes contre la classe du service résolue.** Les classes de l'écran de chargement et du jeu sont jugées contre la classe des workers de service résolue (écrite, ou la règle de l'hôte), jamais au-dessus ; la classe du jeu contre `helper_class` ou, à défaut, la classe du service. Essai `preparation_classes_are_judged_against_the_service_resolved`. | amendement 72 point 4 (b) |
| 11 | **`tracks_playing` oublié à la dernière fermeture**, avec le garde. Essai `the_last_close_forgets_the_tracks`. | amendement 72 point 2 |
| 12 | **Aucun nom du moteur étudié** dans les origines des réglages. | AGENTS.md |
| 13 | **Les retouches moyennes du tour 1.** Le fil de préparation est marqué comme un worker sans famille : une attente, une attache ou un arrêt demandé depuis un de ses pas est refusé (essai `a_helper_refuses_an_attach_from_its_step`). Il nomme son fil pour le profileur ; son nom tient en 15 octets (`t3dd-prep-l-0`, `t3dd-prep-p-0`). `preparation_width` borne `H` par les fils en vie. Le groupe de `cpu.idle` se décide sur la règle du jeu (`in_play_class` laissé à sa règle), et son dossier s'efface sur un échec et à l'arrêt. Une naissance ratée remet `thread_place` à zéro (comme `spawn_worker`, corrigé aussi). `creation_floor_bytes ≤ creation_bytes`, contrôle qui nomme les deux réglages. La longueur de la tendance du garde est celle en usage ; son état se relit une fois. `MOST_PARTICIPANT_PLACES` compte les places des fils ; la table des travaux ne réserve plus de place de commande pour eux. | §3.11, §9 |
| 14 | **Une étagère à part, `Shelf::Preparation`.** Le point 4 (a) de l'amendement 72 fait prendre aux fils « les pas indivisibles non bloquants déclarés préparation de l'étagère des pas indivisibles » ; or un preneur ne remet jamais un pas sur une étagère (`queue/global.rs`) : un fil qui dépilerait un pas indivisible non marqué ne pourrait ni le jouer ni le reposer. Les pas marqués (`JobTraits::preparation`, avec `indivisible` et sans `blocking` ; sinon le marqueur ne change rien) vont donc sur une étagère à eux, de la bande `Deferred`, de la capacité de l'étagère des pas indivisibles, avec sa liste de reprises (place 8). **Ses preneurs sont ceux de l'étagère des pas indivisibles** (les workers de service à tout moment ; sans eux, le participant attaché hors exécution ouverte ; le fil qui attend le service hors exécution), **plus les fils de préparation**, jamais un worker de frame ; **chacun dans la borne de mémoire** : la place d'une création est comptée avant le dépilement (`in_flight < M`, un compare-and-swap), rendue si le dépilement ne trouve rien, rendue à la fin du pas (par le même garde que la place d'un pas bloquant, panique comprise) ; la fin d'une création réveille qui prend un pas resté sur l'étagère. Fichier de plus : `src/queue/global.rs`. | §3.6, amendements 70, 71, 72 |
| 15 | **Les fils de préparation sont des participants.** Un pas joué a besoin d'une arène, d'un contexte et des tâches d'amorçage jouées sur son fil (§3.11) : chaque fil tient une place de participant à lui, **réservée au démarrage après celles des deux familles et des workers attendus** (`Shared::family_places`), deux jeux de `max(P, task.preparation.max_helpers)` places ; aucune croissance des familles ne les prend. Il s'annonce et joue l'amorçage comme un worker (l'inscription d'un amorçage le réveille, il le joue puis se rendort) ; l'arrêt le réveille et l'attend comme un worker (sa garde de vie). Il n'a pas de famille, il ne vole rien, il n'entre dans aucune session d'indication de performance. **Conséquence dite** : un `task.preparation.max_helpers` relevé au-delà des places réservées prend effet au démarrage suivant (dit dans la description du réglage). Il est listé dans `task.thread.list` (rôle `preparation:loading_screen` ou `preparation:in_play`, occupation `sleeping` ou `yielding`) et dans `task.worker.list` (rôle `preparation`). | §3.11, §3.15 |
| 16 | **`M` avant que la façade ait donné la mémoire** : aucune borne (un outil sans façade, un essai). Ensuite, `M = max(1, ⌊(allowed × memory_share / 1000 − résidente) / estimation⌋)`, 1 à `critical`, les valeurs données par `set_memory` gardées après la fermeture. **La lecture de la mémoire résidente, écrite une fois** : `t3dd_alloc::resident_bytes()` (que `memory.status` prend aussi), lue par la façade et par l'échantillonneur ; sous Linux et Android, l'échantillonneur lit `VmRSS` et `VmHWM` dans `/proc/self/status`. **Sous les systèmes d'Apple, l'échantillonneur n'est jamais armé** (point 9 (c) : il ne l'est ailleurs que pendant une rafale) (la compilation de Metal est hors du processus : l'estimation garde son défaut, point 6 (b) de l'amendement 72). | amendement 72 point 6 |
| 17 | **Ce que le lot laisse, avec sa ligne de suivi.** (a) **L'estimation gardée par plateforme, pilote et carte** dans le dossier de cache de l'utilisateur et relue au lancement suivant (point 6 (b)) : l'ordonnanceur ne connaît ni le pilote ni la carte ; ligne de suivi au lot qui donne l'identité du GPU à la façade (une lecture et une écriture de fichier au chargement, hors image). (b) **La ligne de `creation_traits`** (`crates/t3dd_gpu/src/pipeline/mod.rs`, `preparation: true` ; l'amendement 69 de `gpu.md` le nomme là, pas dans `state.rs`) et **`crates/t3dd_shader/src/gate/width.rs`** : `gpu-L6` et `shader-L1` ne sont pas fusionnés dans `develop` ; celui qui fusionne en second reprend la ligne. (c) **Le conducteur** qui donne `set_tracks_playing` et `report_stage` : la ligne de suivi pour `frame.md` du point 8 de l'amendement 72, prérequis d'aucun lot ; d'ici là, la façade n'appelle que `open_preparation_window`, `set_memory` et `close`, et `guarded_all` reste à `H = 0`. (d) **Le sondage « seulement si la charge a changé »** du point 4 bis (d) : le garde sonde au-dessus de `H_safe` après `guard_memory_ms` de calme, sans lire la charge ; l'essai `guard_converges_without_repeated_misses` borne le coût à un étage manqué par période de mémoire. | amendement 72 points 4 bis, 6, 8, 9 |
| 18 | **Sous Android, la gentillesse 19 de repli** est posée par la classe `idle` de `t3dd_topology` (qui la pose déjà par `rustix`), sans appel de plus : l'option `process` de `rustix` n'est pas ajoutée à `t3dd_tasks`. **Le groupe de contrôle** (`cpu.idle`, Linux) : un sous-groupe `t3dd-preparation` en mode `threaded` du groupe du processus, rejoint par chaque fil de jeu ; tout refus est dit (`not_delegated`, `failed`) et `SCHED_IDLE` gardé. Code écrit sans être compilé ni essayé sur la machine de mesure (macOS) : à vérifier par le contrôle de Linux de la CI. | amendement 72 point 4 ter |
| 19 | **Le garde** : la tendance d'un étage est faite au premier rapport de cet étage (une allocation par étage et par processus, jamais par image) ; son p95 n'est lu que pour un étage en retard. Le dernier rapport de l'étage de sortie se lit dans `task.preparation.status`. | amendement 72 point 4 bis |
| 20 | **Fichiers hors de la liste du point 9, par exception dite** : `src/queue/global.rs` (point 14), `src/participant/take.rs` et `src/participant/worker.rs` et `src/participant/attached.rs` (la place de la création portée par la tâche trouvée), `src/priming.rs` (le réveil des fils à l'inscription d'un amorçage), `src/participant/check.rs` (les bornes des réglages), `src/test_support.rs` (la pile des fils des essais), `src/preparation/*.rs` (le module découpé : fenêtre, fils, mémoire, garde, priorité), `src/commands/preparation.rs` ; `crates/t3dd_alloc/src/status.rs` et `lib.rs` (point 16) ; `crates/t3dd_engine/src/run/start.rs` (la lecture de la pression née avant la première fenêtre) ; les constructions de `JobTraits` de `t3dd_module` (`src/host/serve.rs`, `src/host/background_model.rs`, essais) et de `t3dd_scene` (essai), `preparation: false` ; `crates/t3dd_editor/tests/fixtures/declared-names.txt` (les vingt-deux réglages) ; un programme d'essai neuf, `tests/l4_preparation_no_allocation.rs` (un essai d'allocation par programme). Au tour 1 : `src/job.rs` (la chute sous la prise d'une panique, point 1), `src/participant/caller.rs` (la marque du fil, point 13), `crates/t3dd_engine/src/run/pressure.rs`, `run/loading.rs` et `run/start.rs` (point 3). | amendement 72 point 9 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
