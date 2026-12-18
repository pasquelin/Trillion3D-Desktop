# Spec — Boucle de frame du moteur

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-17 |
| **Modules UE parcourus** | Launch, Engine, Core, RenderCore, PhysicsCore, Chaos (solveur : lecture ponctuelle) |
| **Design associé** | `docs/specs/P1/002-core-boucle-de-frame/spec-technique/frame.md` |

## 1. Périmètre

Cette spec couvre la frame côté thread de jeu : de l'entrée dans la boucle jusqu'à la remise du travail au rendu et à la synchronisation de fin de frame. Elle décrit l'ordre des phases, le système de fonctions de tick (groupes, prérequis, intervalles, parallélisme), le calcul du pas de temps, le limiteur de cadence, la place de la physique, la synchronisation avec les threads de rendu et RHI, le comportement quand rien ne change, l'arrière-plan, la pause et les mondes multiples.

Renvois, sans approfondissement : `core-taches-threads` (intérieur du système de tâches), `presentation-et-latence` (présentation, latence, entrées), `core-modele-objet` (objets, ramasse-miettes), `render-graph` (rendu proprement dit). Les couplages avec ces systèmes sont décrits ici, leur intérieur non. Le réseau, l'audio, l'interface Slate, la cinématique, le chargement asynchrone et le streaming de niveaux apparaissent comme phases de la frame, sans détail. Plateformes de bureau seulement.

## 2. Rôle du système

La boucle de frame :

- fait avancer l'horloge du moteur et calcule le delta de la frame ;
- impose la cadence maximale en attendant ;
- relève les messages du système d'exploitation et les entrées ;
- fait avancer chaque monde actif, dans un ordre fixe de groupes de tick ;
- exécute les minuteries, les actions différées et les objets « tickables » hors monde ;
- envoie au rendu l'état modifié des composants (mises à jour de fin de frame) ;
- déclenche le dessin des fenêtres, donc le travail de rendu de la frame ;
- synchronise le thread de jeu avec les threads de rendu et RHI pour borner l'avance ;
- exécute les travaux de fin de frame : ramasse-miettes incrémental, nettoyages différés, tickers de base.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Game Thread | thread de jeu | porte la boucle, la logique, la mise à jour des mondes |
| Render Thread | thread de rendu | consomme une file de commandes ; construit la frame de rendu |
| RHI Thread | thread RHI | traduit les commandes de rendu vers l'API graphique ; optionnel |
| Tick | fonction appelée une fois par frame | enregistrée dans un gestionnaire, pas simplement appelée |
| Tick Group | groupe de tick | sept groupes ordonnés plus un pseudo-groupe pour les fonctions créées en cours de tick, voir sections 4 et 6 |
| Ordre explicite entre ticks | prérequis de tick | dépendance entre deux fonctions de tick |
| Time Dilation | dilatation du temps | multiplicateur du temps de jeu par monde |
| Timer Manager | gestionnaire de minuteries | tas de minuteries par monde |
| Latent Actions | actions latentes | actions différées de scripts visuels, avancées une fois par frame |
| Garbage Collection | ramasse-miettes | voir `core-modele-objet` |
| Chaos | moteur physique | seul son couplage temporel est décrit ici |
| Substepping | sous-pas | découpage d'un pas physique en pas plus courts |
| World Context | contexte de monde | un moteur peut porter plusieurs mondes actifs |

## 4. Flux de bout en bout

Premier flux : une frame de jeu ordinaire sur un poste de bureau, fenêtre au premier plan, un monde de jeu, rendu multithread.

**A. Ouverture de frame (thread de jeu).**
1. Vérification de la demande de sortie, battement de cœur des watchdogs, diffusion des changements de variables de console aux observateurs.
2. Diffusion de l'événement « début de frame », vidage des journaux produits par d'autres threads.
3. Mise à jour du temps et attente de cadence (voir sections 6 et 9) : l'horloge est fixée, le delta calculé, le thread dort au besoin.
4. Envoi au rendu de la commande « début de frame » et du signal « début de frame » de chaque scène ; démarrage de l'enregistrement du canal de commandes de rendu.
5. Mesures de performance, compteur de frames moyen.

**B. Entrées.**
6. Le jeu enregistre un marqueur de latence d'entrée, puis pompe les messages du système (fenêtres, clavier, souris, manettes). Les événements s'accumulent dans la couche d'interface.
7. Sondage des périphériques de jeu, puis traitement des entrées accumulées par l'interface. Ces entrées sont donc consommées par la frame en cours, avant le tick du monde.

**C. Tick du moteur de jeu.**
8. Travaux hors monde : fermeture des fenêtres de jeu terminées, tick du chargement asynchrone d'objets (budget de temps), tick de configuration.
9. Pour chaque monde actif, dans l'ordre de la liste : tick des voyages et connexions réseau en attente, puis tick du monde (voir D).
10. Après les mondes : tick des objets « tickables » globaux (hors monde).
11. Démarrage asynchrone des mises à jour de fin de frame de chaque monde (voir F).
12. Tick du client de fenêtre de jeu.
13. Dessin (voir G).
14. Fin des mises à jour asynchrones, tick du streaming de ressources, mise à jour audio (après le rendu, car le rendu met à jour la position de l'écouteur), tick des pools de ressources de rendu via une commande de rendu.

**D. Tick d'un monde.**
15. Délégués de début ; tick réseau entrant ; incrément des temps. Le delta réel est multiplié par la dilatation du temps du monde, puis ramené entre un minimum et un maximum propres au monde, eux-mêmes multipliés par la dilatation. Valeurs par défaut lues dans la configuration de base du jeu : minimum 0,5 ms (2 000 images par seconde), maximum 0,4 s (2,5 images par seconde). Un facteur de dilatation propre à chaque acteur s'applique en plus au delta de son tick. Le temps de jeu n'avance pas en pause ; le temps réel avance toujours.
16. Éventuel déplacement d'origine du monde ; tick du système de navigation.
17. Si le monde n'est pas en pause : réinitialisation des traces asynchrones, délégués « avant tick des acteurs », tick des séquences cinématiques en premier.
18. Pour chaque collection de niveaux contenant des niveaux : démarrage du gestionnaire de tick, puis exécution des groupes dans cet ordre : avant physique, démarrage de la physique, pendant la physique, fin de la physique, après la physique. Chaque groupe est une barrière : on attend la fin de ses fonctions avant le suivant, sauf « pendant la physique » où l'on ne fait que vider ce qui est prêt.
19. Après chaque groupe bloquant, les fonctions de tick créées en cours de tick (nouveaux acteurs) sont lancées dans le même passage, jusqu'à 100 itérations ; au-delà, elles sont abandonnées avec une erreur (erreur de journal signalant une création récursive anormale).
20. Sur la première collection seulement : actions latentes restantes, puis minuteries (jamais en pause), puis objets « tickables » du monde. Démarrage anticipé des mises à jour de fin de frame si ce mode est actif. Mise à jour des caméras des joueurs locaux, puis de l'état de streaming de niveaux.
21. Groupes « après mise à jour » et groupe final (le plus tardif, où peut atterrir au plus loin une fonction repoussée), puis fin du gestionnaire de tick.
22. Délégués « après tick des acteurs », traces asynchrones terminées, tick réseau sortant (avec le delta non dilaté), mise à jour du vent, tick du système d'effets (hors pause).
23. Étape du ramasse-miettes conditionnel (voir section 6) ; délégués de fin de tick du monde.

**E. Interface.**
24. Tick « plateforme et entrées » de l'interface, puis, dans une tâche concurrente optionnelle, le travail réseau de relecture de fin de frame, pendant que l'interface fait son tick « temps et widgets » (animation et dessin des widgets). Attente de la tâche concurrente avant de continuer.

**F. Mises à jour de fin de frame.** Voir section 6 : seuls les composants marqués « à mettre à jour » sont traités ; le résultat est un lot de commandes de rendu.

**G. Dessin.**
25. Si le rendu n'est pas suspendu et que ce n'est pas un serveur : pour chaque fenêtre active, commande « début de frame de rendu », construction des vues et du contenu par le client de fenêtre, vidage du canevas, commande « fin de frame de rendu » avec indication de verrou à la synchronisation verticale et de présentation. Si toutes les fenêtres sont masquées, le thread de jeu attend explicitement que le GPU soit inactif, pour empêcher une accumulation illimitée de ressources.

**H. Clôture.**
26. Fin d'enregistrement du canal de commandes ; commande « fin de frame » de chaque scène ; tick de la couche RHI.
27. Les objets destinés au nettoyage différé sont répartis sur deux frames. **Synchronisation de fin de frame** (voir section 6).
28. Suppression des objets mis en nettoyage la frame précédente ; tick du ticker de base (délégués temporisés) et du gestionnaire de threads ; exécution des commandes différées de la console.
29. Événement « fin de frame », incrément du compteur de frames, commande de rendu « fin de frame ».

Second flux, « rien ne change » : un monde sans mouvement, caméra immobile, fenêtre au premier plan. Les étapes 1 à 29 sont toutes exécutées. Seuls échappent au coût : les fonctions de tick désactivées (non enregistrées, ou en refroidissement d'intervalle), les composants non marqués pour la mise à jour de fin de frame, et la physique si le monde ne la simule pas. La frame est dessinée en entier à chaque cycle, sans test d'invariance de la scène ni réutilisation de l'image précédente ; le pas de temps avance, les minuteries et le ramasse-miettes sont évalués, la synchronisation de fin de frame est exécutée. Détail en CL-1 et `FRM-F4`.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | messages OS et entrées | système d'exploitation, interface Slate | une pompe par frame | pompe unique, sur le thread de jeu |
| entrée | enregistrement de fonctions de tick | tout composant, acteur, système | à l'enregistrement | groupe, prérequis, intervalle, indicateurs |
| entrée | demandes de minuterie, actions latentes | gameplay, scripts | à tout moment | exécutées dans le tick du monde |
| entrée | réglages de cadence et de temps | configuration, console, API de jeu | à tout moment | cadence max, pas fixe, lissage, dilatation, pause |
| sortie | delta et horloge applicatifs | tous les systèmes | une fois par frame | un delta unique, le même pour tout le moteur avant dilatation |
| sortie | temps de monde (réel, dilaté, en pause) | gameplay | une fois par frame et par monde | trois horloges distinctes |
| sortie | lots de commandes de rendu | thread de rendu | par frame | mises à jour de fin de frame, début/fin de frame, dessin |
| sortie | événements de frame | modules abonnés | début, fin, avant/après tick | diffusion synchrone |
| sortie | marqueurs de latence | outils de mesure | par frame | simulation et entrée |

## 6. Modèle d'exécution

**Threads.** Le thread de jeu possède la boucle, le temps, les mondes et tout l'état de jeu. Le thread de rendu possède l'état de rendu ; il ne lit pas l'état de jeu, il reçoit des commandes copiées ou des données de proxy. Le thread RHI est optionnel et se règle (désactivé, dédié, ou sur tâches). Sur Mac avec Metal, il est déclaré pris en charge dès le niveau de fonctionnalités SM5 ; le mode par défaut est le thread dédié, sauf paramètre de ligne de commande de désactivation. Les fonctions de tick peuvent s'exécuter sur d'autres threads si elles l'ont déclaré.

**Fonctions de tick.**
- Enregistrement : une fonction de tick est un descripteur possédé par son objet, enregistré auprès d'un niveau. Par défaut, un acteur n'a pas de tick (opt-in), un composant non plus ; les acteurs ticquent par défaut dans le groupe « avant physique », les composants dans « pendant la physique ».
- Groupes, dans l'ordre : avant physique, démarrage de la physique, pendant la physique, fin de la physique, après la physique, après mise à jour, groupe final (le plus tardif), plus un pseudo-groupe réservé aux fonctions créées en cours de tick. Une fonction a un groupe de début et un groupe de fin (où elle doit être terminée) ; le thread de jeu bloque en fin de groupe de fin.
- Prérequis : une fonction peut exiger la fin d'autres fonctions. Une fonction dont un prérequis est plus tardif est repoussée au groupe suivant, au plus jusqu'au groupe final. Les prérequis garantis par l'ordre des groupes sont ignorés (optimisation active par défaut), sauf ceux du groupe « pendant la physique », qui n'a pas de barrière dure.
- Intervalle : une fonction avec un intervalle > 0 sort de la liste « active » et entre dans une liste triée « en refroidissement » ; chaque frame, on soustrait le delta du premier élément, on en réactive autant que nécessaire, avec crédit du dépassement. Une fonction à intervalle ticque au plus une fois par frame même si le delta est plus grand que l'intervalle.
- Parallélisme : chaque fonction qui ticque devient une tâche du système de tâches (une tâche par fonction ; le regroupement en lots est désactivé par défaut). Les fonctions marquées « sur tout thread » s'exécutent en parallèle du thread de jeu et entre elles ; les autres sont lancées sur le thread de jeu. Les fonctions « haute priorité » sont lancées en tête de groupe. Ce mode parallèle se coupe sur serveur dédié, sur moins de trois cœurs, ou si le multithreading est indisponible : tout passe alors sur le thread de jeu. L'attente de fin de groupe peut, selon un réglage (désactivé par défaut), faire travailler le thread de jeu sur d'autres tâches au lieu de dormir. La mise en file des tâches se fait sur le thread de jeu par défaut ; une mise en file concurrente et un envoi asynchrone existent mais sont désactivés par défaut.
- Pause : en pause, aucun groupe n'est exécuté. Un chemin séparé exécute, synchrone sur le thread de jeu, uniquement les fonctions marquées « tick même en pause », sans groupe, sans prérequis, sans création d'acteurs.
- Mode « acteurs seulement joueurs » : un type de tick réduit au temps et aux fenêtres, sans acteurs.
- Désenregistrement : interdit en pleine frame de tick ; les descripteurs doivent rester valides jusqu'à la fin.

**Place de la physique.** La physique est encadrée par deux fonctions de tick : démarrage (groupe 2) et fin (groupe 4), la seconde ayant la première en prérequis. Le démarrage prépare le delta puis lance le solveur ; le solveur tourne sur des tâches pendant le groupe « pendant la physique », en parallèle de la logique de ce groupe ; la fin attend le solveur et recopie les transformations vers les composants. Le monde n'enregistre ces fonctions que s'il simule la physique. Trois régimes existent pour le pas : (a) par défaut, un pas unique par frame, avec le delta de la frame plafonné (valeur par défaut 1/30 s) ; (b) sous-pas, désactivés par défaut : le delta est découpé en au plus 6 pas, chacun d'au plus 1/60 s par défaut, et au-delà le temps est perdu (la simulation ralentit par rapport au temps réel) ; (c) pas fixe asynchrone, désactivé par défaut, expérimental : la physique accumule le temps et exécute un nombre entier de pas de taille fixe (1/30 s par défaut), en ne bloquant pas forcément le thread de jeu, avec un plafond de pas en attente et un mode d'interpolation optionnel des résultats entre pas. Le thread de jeu pousse son état vers le solveur au début de la frame, et lit les résultats à la fin.

**Pas de temps.** Variable par défaut : le delta est la différence entre deux lectures de l'horloge monotone, ramené à un delta unique pour tout le moteur. Options : pas fixe global (surtout pour les bancs et le rendu hors ligne : l'horloge « ment » et avance du pas fixe) ; cadence fixe « d'attente » (le moteur attend jusqu'au pas, et si la frame dure plus, le temps logique prend du retard sur le temps réel, « acceptable ») ; lissage de cadence (moyenne glissante exponentielle sur 300 frames, chaque delta plafonné à 0,2 s, bornée entre deux FPS configurables, 22 et 62 par défaut ; désactivé par défaut, et sans effet sur serveur dédié) ; plafond de delta par jeu (zéro dans la configuration de base, donc désactivé) appliqué seulement aux modes de jeu autonomes, jamais au réseau client ou hôte ; bornes min/max par monde, actives par défaut (0,5 ms et 0,4 s, voir étape 15) : le delta de gameplay est donc plafonné à 0,4 s même sans plafond de jeu, mais le delta applicatif (minuteries du ticker de base, interface) ne l'est pas ; une fonction d'horloge externe (carte de synchronisation) peut piloter entièrement le pas. Un delta négatif est corrigé (ou fatal selon la build, ou rejeté avec 0,01 s). **Interpolation entre simulation et rendu** : absente pour le gameplay. Le rendu utilise l'état de la frame qui vient d'être simulée, à l'instant de fin de simulation ; il n'y a pas d'état « précédent / suivant » pour extrapoler. L'interpolation ne concerne que la physique asynchrone à pas fixe, et reste optionnelle.

**Limiteur et pacing.** Calculé en tête de frame : attente = pas cible − temps déjà écoulé. Cadence cible = réglage global de plafond, sinon cadence fixe, sinon limite issue du lissage ; nulle = illimité (valeur par défaut). Sur bureau : si l'attente dépasse 5 ms, sommeil de (attente − 2 ms), puis boucle de cession de quantum jusqu'à l'échéance, sans boucle d'attente active pure. Sur serveur dédié : sommeil direct. Un module externe de gestion de cadence (fournisseur de synchronisation d'affichage, par exemple) peut prendre la main. Sous Windows, le démarrage règle la granularité du minuteur système à 1 ms. Sous macOS, aucun réglage équivalent n'existe : le sommeil passe par l'appel POSIX à la microseconde, et une durée nulle équivaut à céder le quantum. Conséquence lue : la marge de 2 ms réservée avant l'échéance est consommée par une boucle de cessions de quantum, donc une attente quasi active de jusqu'à 2 ms par frame cadencée ; la précision du sommeil, elle, dépend de l'ordonnanceur du système et n'est pas bornée par le code. L'attente est comptée comme temps mort du thread de jeu. La synchronisation verticale est un réglage séparé, désactivée par défaut (valeur de base 0 aussi pour l'éditeur) ; aucune surcharge de plateforme Mac n'a été trouvée dans la configuration.

**Couplage jeu / rendu / RHI.** En fin de frame, le thread de jeu appelle la synchronisation de fin de frame : il insère un jalon dans la file du thread de rendu, puis un second jalon selon le mode, puis attend les jalons trop anciens. Règles lues :
- Par défaut, le thread de jeu a le droit d'avoir une frame d'avance sur le thread de rendu : il n'attend que le jalon de rendu de la frame N−1, donc simulation de la frame N+1 et préparation de rendu de la frame N se recouvrent. Un réglage (activé par défaut) autorise ce retard d'une frame ; le désactiver force l'attente complète du rendu de la frame courante, sans recouvrement.
- Mode par défaut (zéro ou négatif) : synchronisation avec le thread RHI avec chevauchement de 2 frames (le thread de jeu attend le jalon RHI de la frame N−2) ; chaque unité négative ajoute une frame de chevauchement.
- Mode 1 : synchronisation avec le RHI de la frame N−1.
- Mode 2 : synchronisation avec le retournement de la chaîne d'échange (latence minimale) ; repli sur le mode RHI si la synchronisation verticale est coupée ; plateformes qui le supportent seulement ; le chemin Metal gère l'accès à la présentation selon que le RHI tourne sur un thread séparé. Lu (recherche dans tout le source) : l'attente d'un retournement de la chaîne d'échange n'a aucune implémentation sur aucune couche graphique de bureau, Metal comprise ; seule la version de base, qui renvoie une réponse vide, et un proxy de validation qui la relaie existent. Le suivi générique, qui reçoit cette réponse vide, ne libère l'attente que pour des présentations d'index très bas. Le mode 2 n'a donc aucun support lu sur Metal (ni ailleurs), et son comportement n'est pas établi (il pourrait ne jamais se terminer). Il n'a pas d'effet dans la configuration de base : il exige la synchronisation verticale, désactivée par défaut, sans quoi il retombe sur le mode RHI. `[à vérifier]` par exécution seulement : régler le mode 2 avec la synchronisation verticale active sur la machine de référence et observer si le thread de jeu se bloque ; la lecture ne peut pas le trancher.
- Avant d'attendre, le thread de jeu exécute au moins une fois ses tâches nommées en attente. Les appels récursifs forcent une attente complète.
- Qui attend qui : le thread de jeu attend les jalons ; le thread de rendu attend le thread de jeu par manque de commandes ; le thread RHI attend le rendu. Le thread de jeu attend aussi, en cours de frame, la fin des tâches de fonctions de tick, des mises à jour de fin de frame, de la tâche concurrente réseau, et parfois le GPU (fenêtres masquées).

**Mises à jour de fin de frame.** Tout composant dont l'état de rendu a changé se marque pour mise à jour de fin de frame. En fin de tick, les composants marqués sont traités en parallèle (boucle parallèle) : chacun émet ses commandes de rendu dans des listes par tâche, assemblées et soumises au thread de rendu. Trois modes : tout sur le thread de jeu ; boucle parallèle sur le thread de jeu (défaut) ; tâche asynchrone lancée avant le tick de fenêtre et terminée juste avant le dessin, pour recouvrir tick de fenêtre et réseau. Certains composants ont une synchronisation préalable (tissu, par exemple) qui peut bloquer. Cas particulier : composants à traiter seulement sur le thread de jeu. Si un composant est modifié alors qu'une mise à jour asynchrone est en vol, c'est une erreur fatale (condition de concurrence).

**Ramasse-miettes.** Évalué dans le tick de chaque monde, via un contrôle conditionnel exécuté une fois par frame : si un monde a commencé le jeu, un compteur de temps avance ; lorsqu'il dépasse l'intervalle (60 s par défaut dans le code, 61,1 s dans la configuration de base), un cycle démarre. Lu : l'analyse d'accessibilité (le marquage de tous les objets) n'est PAS incrémentale par défaut. Une variante incrémentale, avec un budget de 5 ms par frame (valeur du code), est déclarée expérimentale et désactivée par défaut dans le code, sans surcharge dans la configuration de base ; sans elle, le marquage se fait d'un seul bloc, parallélisé sur les workers, dans la frame où le cycle démarre : un à-coup qui croît avec le nombre d'objets. Seule la destruction des objets non atteignables est étalée sur les frames suivantes, par un budget de temps de 2 ms par frame (valeur du code), qui ne change pas en cas de manque de mémoire par défaut (le seuil de manque est à zéro, donc inactif) ; le temps n'est relevé qu'après un lot de dix destructions, et une destruction isolée n'est pas interrompue, donc la borne est approximative et non stricte. Un dernier tick, après la fin de la destruction, appelle le trim de l'allocateur (voir `core-memoire-conteneurs`). Le ramasse-miettes peut être mis en pause (utilisé pendant les chargements). La pause reprend d'elle-même dans deux cas : au bout de 30 s, ou quand la mémoire physique libre passe sous 300 Mo (deux valeurs du code) ; il saute les cycles pendant le chargement asynchrone sauf réglage contraire. Cycles complets, sans étalement, forcés lors des changements de carte.

**Mondes multiples.** Le moteur de jeu tient une liste de contextes de mondes. À chaque frame, tous les mondes qui doivent ticquer le font, séquentiellement sur le thread de jeu, dans l'ordre de la liste ; un monde global « courant » est positionné avant chaque tick puis restauré. Les mondes ne ticquent pas en parallèle. Les minuteries ont un gestionnaire par monde.

## 7. Mémoire

- Une tâche du système de tâches est allouée par fonction de tick qui ticque, par frame ; les tableaux de tâches par groupe sont remis à zéro à la fin de chaque groupe. Sans regroupement (défaut), le coût d'allocation et de planification croît linéairement avec le nombre de fonctions actives. Le nettoyage peut être poussé sur une tâche au-delà de 50 événements `[désactivé par défaut]`.
- Une pile mémoire de frame est marquée au début du tick du monde, relâchée à la fin.
- Les mises à jour de fin de frame allouent un contexte et des listes de commandes de rendu par frame, avec un tableau de composants à déplacer.
- Les fonctions de tick, les listes d'activation et les listes de refroidissement sont des structures chaînées (pointeurs de suivant), avec prérequis en tableaux par fonction : indirections à chaque frame.
- Les minuteries : tas de poignées plus tableau de données ; accès par recherche de poignée.
- Les délégués de frame sont des diffusions synchrones, à allocations possibles selon les abonnés.
- Les objets mis en nettoyage différé sont conservés sur deux frames pour laisser le rendu finir de les utiliser.

## 8. Invariants

- INV-1 : une seule frame active à la fois côté thread de jeu ; l'horloge est écrite une fois par frame, avant tout autre travail du tick.
- INV-2 : les groupes de tick s'exécutent dans l'ordre fixe ; un groupe ne démarre qu'après la barrière du précédent (hors « pendant la physique »).
- INV-3 : un prérequis ne peut pas être plus tardif que sa fonction ; sinon la fonction est repoussée, jamais exécutée avant.
- INV-4 : une fonction à intervalle ticque au plus une fois par frame.
- INV-5 : avec le réglage par défaut, le thread de jeu ne dépasse jamais d'une frame le thread de rendu ; sans ce réglage, il n'a aucune avance et attend la fin du rendu de la frame courante.
- INV-6 : les commandes de rendu d'une frame sont soumises dans l'ordre d'émission de la frame.
- INV-7 : aucun désenregistrement de tick n'est sûr pendant un passage de groupes.
- INV-8 : en pause, le temps de jeu n'avance pas, les minuteries ne tournent pas, les groupes ne tournent pas ; le temps réel et les entrées continuent.
- INV-9 : le delta de monde est toujours positif ou nul après correction.
- INV-10 : un composant modifié pendant une mise à jour asynchrone de fin de frame est une erreur, pas un état toléré.

## 9. Cas limites et pièges

- CL-1 : scène immobile. Voir section 4. UE dessine, synchronise et ticke tout ce qui est actif à pleine cadence ; seul l'opt-in du tick et le marquage des composants limitent le travail. Aucun mode « redessin à la demande » en jeu. Lu : l'éditeur en a un, par fenêtre de vue : une vue marquée « temps réel » est redessinée à chaque frame ; une vue non temps réel ne l'est que si une demande de redessin a été posée (un changement, un événement de l'interface) ; une vue peut être forcée en temps réel pour un nombre de frames ou par des systèmes qui en ont besoin. Lu : dans les dispositions de vues par défaut de l'éditeur (une, deux, trois et quatre vues), la vue en perspective principale est créée en temps réel, sauf en session distante ; les vues orthogonales et le cas générique sont créés non temps réel. L'état temps réel d'une vue est ensuite relu de la configuration de l'utilisateur à la création, donc il peut différer. Une scène immobile dans la vue principale de l'éditeur est donc redessinée à chaque frame, comme en jeu. Le jeu autonome n'a rien d'équivalent, et l'éditeur peut en outre ralentir le moteur quand il n'est pas au premier plan, selon un réglage de l'éditeur, actif par défaut dans le code et sans surcharge dans la configuration de base.
- CL-2 : frame très longue. Le delta de monde est plafonné à 0,4 s par défaut (donc un pas de gameplay peut valoir 0,4 s), le delta applicatif ne l'est pas ; aucun plafond de jeu plus serré par défaut. Les minuteries bouclantes rattrapent leurs appels manqués dans la même frame (jusqu'à plusieurs appels par minuterie), ce qui peut ajouter du coût à la frame déjà longue (spirale). Les fonctions à intervalle, elles, ne rattrapent pas. Le plafond physique (1/30 s) fait ralentir la physique par rapport au temps de jeu sans sous-pas.
- CL-12 : ralenti et pause : la dilatation est bornée par un minimum de 0,0001 et un maximum de 20 par défaut ; la pause exige un mode de jeu et refuse un client distant en build de production.
- CL-3 : le lissage de cadence ajoute une attente volontaire pour ramener la frame à la moyenne ; l'auteur du code lit lui-même qu'il évite des « boucles de rétroaction négative » avec la charge GPU.
- CL-4 : arrière-plan. Avec le réglage « inactif si pas au premier plan » (désactivé par défaut), la frame dort 100 ms, ne ticke pas les mondes, ne ticke pas l'interface ni le dessin, mais pompe quand même les messages ; sauf si les niveaux toujours chargés ne le sont pas encore. Sans ce réglage, l'arrière-plan tourne à pleine cadence. Fenêtre minimisée : le rendu continue ou est suspendu selon un état ; si toutes les fenêtres sont masquées, attente explicite du GPU pour éviter l'accumulation.
- CL-5 : création récursive d'acteurs pendant le tick : bornée à 100 itérations par groupe.
- CL-6 : une fonction « sur tout thread » touchant l'état du jeu non protégé est une erreur du côté de l'appelant ; lu : la tâche de tick exécute la fonction telle quelle, sans marquage « thread de jeu parallèle » ni contrôle d'accès ; la protection tient à des assertions « thread de jeu » dispersées dans certains composants (transformations de scène, par exemple) et à la discipline des auteurs. Un composant d'animation bascule même son indicateur « sur tout thread » selon que l'animation est activée.
- CL-7 : changement entre pas fixe et pas variable : le moteur recale la dernière lecture réelle pour éviter un delta énorme ou négatif.
- CL-8 : la mise à jour de fin de frame lancée tôt (asynchrone) ne doit pas toucher aux composants en cours de mise à jour ; une modification est fatale.
- CL-9 : les entrées sont relevées avant le tick du monde, la caméra est mise à jour à la fin du tick, avant le rendu : de l'entrée à l'image, l'intervalle dépend du mode de synchronisation (voir `presentation-et-latence`).
- CL-10 : un chargement bloquant ou un film d'attente peut bloquer le thread de jeu en milieu de frame ; la frame suivante ne démarre qu'après.
- CL-11 : dans une frame, deux minuteries ou deux ticks dont l'ordre relatif dépend de la liste des mondes ou du tas ne sont pas ordonnés de manière garantie hors prérequis. Levé par la lecture pour l'égalité d'échéance. Minuteries : elles sont rangées dans un tas binaire comparé sur la seule échéance, sans critère de départage (ni numéro d'ordre de création, ni poignée) ; un tas n'est pas stable, donc l'ordre de deux minuteries de même échéance n'est pas garanti et dépend de l'historique des insertions. Une minuterie ne se déclenche que si l'horloge interne dépasse strictement son échéance : à l'égalité exacte, elle attend la frame suivante. Fonctions de tick à intervalle : les fonctions à replanifier dans une frame sont triées par durée de refroidissement avec un tri non stable, donc l'ordre à durées égales n'est pas défini ; face à une fonction déjà en refroidissement de même échéance, la nouvelle passe après. Cela n'a pas de conséquence visible : une fois sorties du refroidissement, les fonctions deviennent des tâches du groupe, sans ordre entre elles hors prérequis.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| thread de jeu séquentiel : pompe, tick de fenêtre, tick des mondes, ramasse-miettes, dessin | thread | chaque frame | nombre de mondes, de fonctions de tick, d'acteurs |
| une tâche par fonction de tick active | allocation, planification | chaque frame, chaque groupe | nombre de fonctions de tick actives |
| barrière après chaque groupe | verrou, attente | 5 à 7 fois par frame | latence de la tâche la plus lente du groupe |
| tick de ce qui est actif même sans changement | travail inutile | chaque frame | acteurs et composants avec tick |
| marquage et envoi des composants modifiés | allocation, indirection | chaque frame avec modifications | composants modifiés |
| synchronisation de fin de frame | attente | chaque frame | écart de débit entre jeu et rendu |
| attente de cadence | attente volontaire | si plafond ou lissage | cadence demandée |
| tick de l'interface séquentiel avant le dessin | thread | chaque frame | nombre de widgets |
| attente de cadence sur macOS | thread, travail inutile | si plafond actif | cadence demandée |
| diffusion de délégués de frame | indirection | début, fin, avant/après tick | abonnés |
| ramasse-miettes : marquage d'un bloc puis destruction étalée | travail différé | toutes les ~60 s en cycle (61,1 s dans la configuration de base) ; marquage d'un coup dans une frame, destruction par tranches de 2 ms | taille du tas d'objets |
| copie de l'état de jeu vers le rendu | allocation | par composant modifié | composants modifiés |
| physique : poussée d'état et recopie des résultats | indirection | par frame de monde simulé | corps actifs |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `FRM-F1` | Frame séquentielle sur un thread de jeu principal | pompe, interface, tick des mondes dans l'ordre de la liste, ramasse-miettes, dessin, tous sur le thread de jeu ; parallélisme limité aux tâches de tick qui l'ont déclaré, derrière des barrières de groupe | le débit de la frame est borné par le thread de jeu ; peu de scalabilité au-delà de quelques cœurs | D2 | haute |
| `FRM-F2` | Parallélisme opt-in par fonction, une tâche par fonction | indicateur « sur tout thread » facultatif et non vérifié ; regroupement de fonctions désactivé par défaut ; barrière par groupe | surcoût linéaire en nombre de fonctions ; la majorité du code reste sur le thread de jeu ; courses possibles non détectées par le gestionnaire (la tâche de tick n'ajoute aucune étiquette de thread ni vérification d'accès ; seules des assertions locales à certains composants, et un chronométrage de lenteur, existent) | D2, D4 | haute |
| `FRM-F3` | Recouvrement jeu, rendu et RHI de profondeur réglable, lié par des jalons d'attente | par défaut le thread de jeu peut avoir une frame d'avance sur le rendu puis attend le jalon RHI de la frame N−2 : le recouvrement existe, mais sa profondeur se règle en nombre de frames de chevauchement (une frame d'avance sur le rendu et 2 frames avec le RHI par défaut, voir la section 6), mais elle est assurée par des attentes bloquantes en fin de frame ; le dessin et la remise du travail se font en fin de tick du jeu ; la cadence de simulation reste celle du rendu (pas de simulation découplée, pas de pas fixe pour le gameplay) | toute attente sur un jalon se répercute sur le pas de temps de la frame suivante, donc irrégularité ; latence d'entrée de plusieurs frames (voir FRM-F11) ; impossible de faire tourner la simulation à sa propre cadence ou d'étaler le surcoût d'une frame lente | D3, D15 | moyenne |
| `FRM-F4` | Travail identique refait à chaque frame quand rien ne change | tick de tout ce qui est actif, évaluation des minuteries et du ramasse-miettes, dessin complet de chaque fenêtre, synchronisation de fin de frame, aucun test d'invariance | coût CPU et GPU constant en scène immobile ; consommation et chaleur | D16 | haute |
| `FRM-F5` | Pas de temps variable, plafond large (0,4 s), sans interpolation de rendu | delta réel ; plafond de jeu désactivé, bornes de monde à 0,4 s ; état rendu = dernier état simulé | frames irrégulières → mouvement irrégulier ; un pas de gameplay jusqu'à 0,4 s ; physique qui ralentit en frame longue ; rejeu non reproductible hors pas fixe | D15 | moyenne |
| `FRM-F6` | Attente de cadence peu précise | sommeil puis cession de quantum ; dépend de la granularité du minuteur système ; frame dormie avant le travail (au lieu de pacer à la présentation) | gigue de cadence, latence d'entrée ajoutée à l'attente | D15 | moyenne |
| `FRM-F7` | Allocation de tâches et de contextes à chaque frame | tâche par tick, contexte de mise à jour de fin de frame, listes de commandes, délégués | pression sur l'allocateur dans la boucle chaude | D4 | moyenne |
| `FRM-F8` | Ramasse-miettes déclenché dans le tick du monde | contrôle conditionnel exécuté à chaque frame, cycle périodique ; le marquage de tous les objets se fait d'un bloc dans une frame (la variante incrémentale est expérimentale et coupée), seule la destruction est étalée en tranches de 2 ms | pic de frame proportionnel au nombre d'objets toutes les ~60 s, irrégularité, couplage de la boucle à un système dépendant du modèle objet | D1, D15 | moyenne |
| `FRM-F9` | Monde global courant et mondes ticqués séquentiellement | positionnement d'un monde courant avant chaque tick ; boucle séquentielle | impossibilité de simuler plusieurs mondes en parallèle ; état global partagé | D2 | moyenne |
| `FRM-F10` | Frame de pause ou d'arrière-plan à comportement non uniforme | pause : chemin distinct, sans groupes ni prérequis ; arrière-plan : sommeil de 100 ms, désactivé par défaut | coûts et comportements différents selon l'état, dont l'arrière-plan à pleine cadence par défaut | D16 | basse |
| `FRM-F11` | Entrées consommées avant le tick du monde sans échantillonnage tardif | pompe et traitement avant le tick ; caméra mise à jour à la fin du tick du monde | latence d'entrée de plus d'une frame | D15 | moyenne |
| `FRM-F12` | Parallélisme des ticks sans contrôle d'accès | la tâche de tick n'étiquette pas le thread et ne vérifie rien ; assertions locales à quelques composants | courses détectées tard ou jamais ; correction reposant sur la discipline | D2 | moyenne |
| `FRM-F13` | Attente de cadence en quasi-attente active sous macOS | marge de 2 ms finie par cessions de quantum, aucun réglage de granularité de minuteur hors Windows | consommation CPU et gigue sur la machine de référence | D15 | moyenne |
| `FRM-F14` | Pause, ralenti et pas-à-pas dépendants d'un contrôleur de joueur ou de l'éditeur | commandes portées par des objets de jeu absents des builds de production ; pas-à-pas éditeur seulement | pas de pilotage de la frame sans interface ni objet de jeu | hors liste | moyenne |

## 12. Comportements discutables à ne pas reproduire

- Le temps de jeu rattrapé par minuterie bouclante dans la même frame : un seul retard de frame peut déclencher plusieurs appels en rafale.
- Une frame de rendu non suspendue par un monde immobile : aucune distinction entre « contenu inchangé » et « contenu changé ».
- Barrières de groupe obligatoires entre toutes les fonctions : l'ordre réel nécessaire est celui des dépendances, pas celui de sept groupes.
- Un seul delta global puis dilatation par monde, avec bornes par monde et plafond de jeu appliqué seulement sous conditions de réseau.
- Un monde « courant » global positionné à la main pendant la boucle.
- Chemin de pause séparé, aux capacités réduites.
- Plusieurs modes de synchronisation de fin de frame dont les noms numériques cachent des garanties différentes ; valeurs négatives pour « plus de chevauchement ».
- Ticks du moteur qui bloquent en milieu de frame (films, chargements bloquants).
- Pas de temps « fixe » qui laisse le temps logique prendre du retard sur le temps réel sans rattrapage borné.
- Ramasse-miettes cadencé en secondes, dont le marquage tient dans une seule frame et dont seule la destruction est étalée.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Un seul point d'écriture de l'horloge et un ordre de phases explicite et stable ; tous les systèmes lisent le même delta.
- Tick par opt-in : par défaut rien ne ticke ; les fonctions désactivées ou en intervalle ne coûtent presque rien ; l'intervalle avec crédit du dépassement.
- Prérequis explicites entre fonctions, avec repoussement automatique plutôt que blocage, et optimisation des prérequis redondants.
- Fonctions de fin demandée : la fonction peut lancer du travail asynchrone et déclarer où il doit être terminé.
- La physique encadrée par deux fonctions et exécutée en parallèle de la logique « pendant la physique » : un vrai recouvrement logique / simulation.
- Mise à jour de fin de frame fondée sur le marquage : seuls les composants modifiés sont traités, en parallèle, sans copie d'état complet, avec détection fatale des courses.
- Recouvrement de l'interface et du réseau par une tâche concurrente.
- Synchronisation de fin de frame paramétrable (nombre de frames de chevauchement, mode « chaîne d'échange ») ; attente du GPU si toutes les fenêtres sont masquées pour borner les ressources.
- Trois horloges par monde (réel, de jeu, hors pause) et dilatation du temps par monde ; bornes de delta par monde.
- Pas fixe global pour les bancs et les rejeux ; physique à pas fixe asynchrone avec accumulation, plafond de pas et interpolation optionnelle.
- Mode d'arrière-plan « inactif » ; limite de création récursive ; marqueurs de latence de simulation et d'entrée ; mode mono-thread complet pour serveur.
- Journal temporel (traces par phase) aux frontières de la frame.

## 14. Exigences et questions pour le design

**Exigences**
- EX-1 : un ordre de phases documenté et vérifiable ; un point unique d'écriture de l'horloge ; le delta est le même pour tous les systèmes d'une frame.
- EX-2 : les systèmes déclarent leurs dépendances de lecture/écriture ; aucun parallélisme par indicateur facultatif non vérifié (D2).
- EX-3 : les systèmes sans changement ne coûtent rien : ni tick, ni commande de rendu, ni dessin si rien n'a changé (D16).
- EX-4 : l'avance de la simulation sur le rendu et du rendu sur le GPU est bornée, configurable, et mesurable (D3).
- EX-5 : le pas de temps est configurable en variable, fixe, plafonné, et le design dit comment la simulation est découplée du rendu (interpolation ou non) (D15).
- EX-6 : la cadence maximale et le pacing sont précis et n'ajoutent pas de latence mesurable ; la méthode d'attente est documentée.
- EX-7 : pause, arrière-plan, minimisation, mode sans fenêtre ont un comportement défini, identique en structure à la frame normale.
- EX-8 : plusieurs mondes peuvent coexister sans état global « courant ».
- EX-9 : le coût de la frame s'attribue par phase, par système et par monde ; les marqueurs de latence existent.
- EX-10 : aucune allocation dans les phases chaudes de la frame (D4).
- EX-11 : un rejeu à pas fixe donne un résultat reproductible.
- EX-13 : les fonctions de tick parallèles déclarent ce qu'elles lisent et écrivent, et une vérification (au moins en développement) détecte les accès non déclarés.
- EX-14 : pause, ralenti, pas-à-pas d'une frame, pas fixe et cadence sont des actions du moteur, sans dépendre d'un objet de jeu, d'un type de build ou de l'éditeur.
- EX-12 : tout ce qui est réglable ou lisible dans cette spec l'est sans interface graphique (section 16).

**Questions**
- Q-1 : quelle est l'unité d'ordonnancement d'une frame : groupes ordonnés, graphe de dépendances par données, ou les deux ?
- Q-2 : comment s'exprime « la frame n'a rien à faire » pour la simulation, pour la mise à jour de rendu et pour le dessin ?
- Q-3 : quel nombre de frames d'avance est toléré entre simulation, préparation de rendu et GPU, et qui en décide ?
- Q-4 : la simulation est-elle à pas fixe, avec quelle règle de rattrapage et quelle interpolation de rendu ?
- Q-5 : où est le pacing (début de frame, présentation, les deux), et comment est-il relié à la synchronisation d'affichage ?
- Q-6 : que devient le ramasse-miettes dans la frame (si un équivalent existe) ?
- Q-7 : comment se déroule un monde de simulation parallèle à un monde d'aperçu ?
- Q-8 : quelle est la contrainte sur les entrées : échantillonnage tardif, séparation du thread de pompe ?
- Q-9 : comment les commandes de pilotage sont-elles appliquées aux frontières de frame sans coût en l'absence de client ?
- Q-10 : que garantit le moteur lorsque la frame dépasse son budget (étalement, abandon, ralentissement) ?

## 15. Limites de cette spec

- Levé par la seconde lecture : bornes de delta, cadence et lissage par défaut, mode du thread RHI sur Metal, attente du limiteur sous macOS, absence de détection de courses sur les ticks parallèles, actions de pause, de ralenti et de pas-à-pas.
- Levé par la troisième lecture (2026-11-17) : égalité d'échéance des minuteries et des intervalles de tick (CL-11), redessin à la demande de l'éditeur (CL-1), budget et nature incrémentale du ramasse-miettes (section 6), jeu de bornes de lissage de l'éditeur, modification à chaud des fonctions de tick (section 16).
- Reste ouvert : comportement du mode « chaîne d'échange » sur Metal (aucun support lu, vérifiable seulement par exécution, voir section 6) et sur Vulkan (non lu), valeurs de plateforme de la synchronisation verticale au-delà de la configuration de base.
- Implémentation du dessin d'une vue (construction des vues, culling, soumission) et du thread de rendu : renvoyées à `render-graph` et `presentation-et-latence`.
- Détail du solveur physique, de l'interpolation asynchrone et du modèle de rejeu : seulement leur couplage temporel a été lu.
- Réglage de l'éditeur qui ralentit le moteur hors premier plan : valeur par défaut lue (actif, dans le code ; aucune surcharge dans la configuration de base) ; l'effet exact du ralentissement n'a pas été suivi (CL-1) `[à vérifier : à lire dans la boucle de l'éditeur]`.
- Seuil de « manque de mémoire » du ramasse-miettes : lu, zéro par défaut dans le code, donc désactivé ; et son budget relevé a la même valeur par défaut (2 ms).
- Ce qui traverse la frontière jeu → rendu (ce que le thread de jeu transmet de l'état de la scène au rendu, et sous quelle forme) n'est décrit ici qu'en une ligne, à l'étape de mise à jour de fin de frame : la lecture complète est dans `renderer-scene-et-culling.md`.
- Les tâches elles-mêmes : `core-taches-threads`. Modèle objet et ramasse-miettes : `core-modele-objet`. Réseau, audio, interface, cinématique, streaming : non spécifiés ici.
- Les réglages « par défaut » sont ceux du code et de la configuration de base du moteur ; la configuration d'un projet peut les modifier. La configuration de base contient deux jeux de bornes de lissage : 22-62 pour la classe de base du moteur, dont hérite tout moteur sauf celui de l'éditeur, et 5-120 pour le moteur de l'éditeur (levé par la lecture des sections qui les portent) ; le lissage est désactivé dans les deux. Les bornes servent de plancher et de plafond à la cadence cible issue de la moyenne glissante.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| plafond de cadence (lecture et écriture) | réglage | console, configuration, code | oui | une variable de console ; aussi accessible par code |
| cadence fixe, lissage, bornes de lissage | réglage | configuration du moteur, éditeur ; code | partiel | pas de commande directe pour tous ; configuration à relire au démarrage |
| pas de temps fixe global, cadence fixe imposée, mode déterministe, durée de banc | réglage | paramètres de ligne de commande (pas fixe, déterministe, banc, secondes de banc, FPS) ; forçage de cadence par console hors production | oui | tout au démarrage ; le pas fixe ne se change pas à chaud par commande lue |
| plafond de delta de jeu | réglage | configuration du moteur de jeu (valeur zéro par défaut) | partiel | lu au tick ; pas de commande lue pour le changer à chaud |
| dilatation du temps par monde, bornes de delta | réglage | réglages du monde (éditeur, configuration), scripts de jeu ; commande de ralenti du gestionnaire de triche | partiel | le ralenti passe par une commande de console, mais celle-ci n'existe qu'avec un contrôleur de joueur local et un gestionnaire de triche, absent des builds de production |
| pause du jeu, mode « joueurs seulement » | action | commande de console du contrôleur de joueur et du gestionnaire de triche, scripts, code | partiel | exige un contrôleur et un mode de jeu ; un client distant ne peut pas mettre en pause en production ; « joueurs seulement » bascule à la frame suivante |
| pas-à-pas d'une frame | action | éditeur seulement (débogage de scripts visuels en jeu dans l'éditeur) | non | aucun pas-à-pas dans le jeu autonome ; réservé à l'interface de l'éditeur |
| activation de l'inactivité en arrière-plan | réglage | console (marqué « cheat ») | oui | réservé aux builds de test |
| synchronisation de fin de frame : retard autorisé, mode | réglage | console | oui | lu à chaque frame |
| activation et mode du thread de rendu et du thread RHI | action | commande de console, ligne de commande | oui | redémarre les threads de rendu ; appliqué au début de frame suivante |
| mode des mises à jour de fin de frame | réglage | console | oui | |
| mode des fonctions de tick (parallèle, regroupé, dispatch asynchrone, attente active) | réglage | console | oui | |
| liste des fonctions de tick enregistrées | lecture | commande de console (sortie dans le journal) | partiel | texte non structuré |
| journal des ticks par frame, affichage des prérequis | lecture | console | partiel | texte non structuré |
| groupe, prérequis, intervalle d'une fonction de tick | réglage | éditeur (propriétés d'acteur), scripts visuels, code | partiel | modifiables à chaud par code : activer ou désactiver une fonction (elle change de liste), changer son intervalle (avec une variante qui replanifie le refroidissement ; l'écriture simple de l'intervalle ne touche pas une fonction déjà en refroidissement), ajouter un prérequis, changer de groupe ; aucune commande de console générique trouvée (recherche faite dans le gestionnaire de ticks) |
| activation/désactivation d'un tick | action | code et scripts de jeu | non | code ou script seulement |
| création, annulation de minuterie | action | scripts visuels, code | non | aucune commande de console de création ni de liste de minuteries n'a été trouvée dans le gestionnaire ; seuls des réglages de seuil de trace existent |
| liste des minuteries actives, seuil de trace | lecture | commande de console, configuration | partiel | journal |
| pas physique (plafond, sous-pas, asynchrone, pas fixe) | réglage | configuration de projet, éditeur | partiel | valeurs de code non surchargées dans la configuration de base ; pas de commande directe de modification à chaud lue |
| activation de la physique par monde | réglage | réglages du monde, code | partiel | |
| cycle de ramasse-miettes forcé, pause, reprise | action | commande de console, code | oui | |
| intervalle de ramasse-miettes et budget par frame | réglage | console | oui | |
| mesures de frame (FPS, temps par thread, attentes) | lecture | commandes d'affichage de statistiques en jeu, enregistreurs CSV, traces d'outil de profilage | partiel | affichage à l'écran ; export fichier pour CSV et traces |
| marqueurs de latence | lecture | code, outils de mesure | non | consommés par des modules |
| compteur de frames, horloges applicatives | lecture | code, scripts de jeu (temps de monde) | non | pas de commande de lecture générique lue |
| événements de frame (début, fin, avant/après tick de monde) | événement | délégués, code uniquement | non | aucun abonnement distant |
| sortie du moteur après N frames ou N secondes, test de sortie | action | ligne de commande | oui | pour bancs et CI |
| mode sans fenêtre (serveur, rendu désactivé) | action | ligne de commande | oui | |
| suspension du rendu | action | code seulement (propriété de la classe de moteur, redéfinie par des plateformes) | non | non pilotable par commande |
| capture d'écran, capture de frame GPU | action | console, éditeur | partiel | |

Trous à ne pas reproduire : la lecture de l'état de la frame (compteurs, horloges, liste de ticks) n'est accessible qu'en texte de journal ou par du code ; les événements de frame ne sont accessibles que par du code ; la création de minuteries et l'activation des ticks ne le sont que par du code ou des scripts ; aucune API distante structurée n'a été relevée pour la frame `[à vérifier]` (voir `pilotage-et-automatisation`).
