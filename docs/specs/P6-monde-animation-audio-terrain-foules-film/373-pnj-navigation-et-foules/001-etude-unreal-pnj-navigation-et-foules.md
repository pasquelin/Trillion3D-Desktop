# Spec — PNJ, navigation et foules : lecture de l'app de référence

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-19 |
| **Modules de l'app de référence parcourus** | NavigationSystem, Navmesh (Recast et Detour adaptés), AIModule (perception, arbres de comportement, requêtes d'environnement, suivi de chemin, foule Detour), StateTree, SmartObjects, GameplayBehaviors, MassEntity, MassGameplay (niveaux de détail, représentation, réplication), MassAI (navigation, évitement, comportement), MassCrowd, ZoneGraph, NavCorridor, HTNPlanner (survol), LearningAgents et MetaHumanCrowd (existence seulement) |
| **Design associé** | `003-pnj-navigation-et-foules-sommaire-et-validation.md` de ce dossier |

## 1. Périmètre

Cette lecture couvre ce qu'il faut pour faire vivre des personnages non joueurs (PNJ) : (A) le
maillage de navigation et ses requêtes ; (B) le suivi de chemin et l'évitement ; (C) la décision
(arbres de comportement, arbres d'états, planificateur) ; (D) la perception ; (E) les requêtes
d'environnement (choisir un point) ; (F) les objets intelligents ; (G) la foule à entités (Mass),
ses niveaux de détail et son graphe de voies.

La spec 367 a déjà lu la génération du maillage, la requête de chemin, le suivi et la foule Detour
(`../367-sequenceur-et-navigation/004-etude-reference.md`, §4.3, §4.4, §7, §9 à §16). Cette
lecture la reprend par renvoi et complète ce qu'elle n'a pas lu (§15 de 367).

| Sujet | Où il est lu |
|-------|--------------|
| Contrôleur de personnage, marche sur le maillage, requêtes de collision | `docs/specs/P5-physique/027-physique/001-etude-reference.md` |
| Animation de foule, textures d'animation cuites | `../019-animation/001-etude-reference.md` |
| Cellules du monde, partition, chargement | spec du monde ouvert (372, en écriture) et `docs/specs/P1-coeur-du-moteur/` |
| Réplication des acteurs | `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/` |
| Débogueur visuel, journal visuel | `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/004-etude-reference.md` |
| Dialogues, quêtes, capacités | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/001-etude-reference.md` |

L'étude de Trillion3D sur la navigation est dans le dossier 367 (`002-…`, partie B ; `003-…`,
§10.2). Elle dit que Trillion3D n'a ni maillage, ni chemin, ni foule, ni décision.

## 2. Rôle du système

Dans l'app de référence, le système :

1. **construit** un maillage de marche par tuiles, un par profil d'agent, depuis la collision ;
2. **répond** aux requêtes de chemin, de rayon sur le maillage, de projection et d'accès ;
3. **conduit** un personnage le long d'un chemin, détecte l'arrivée et le blocage ;
4. **évite** les voisins, par une foule sur maillage (Detour) ou par des forces (Mass) ;
5. **décide** de l'action d'un PNJ, par arbre de comportement, arbre d'états ou planificateur ;
6. **perçoit** : vue, ouïe, dommage, contact, équipe, prédiction ;
7. **choisit** un point ou un objet par une requête d'environnement notée ;
8. **réserve** un objet intelligent et joue le comportement qu'il propose ;
9. **simule** de grandes foules par entités, avec niveaux de détail et graphe de voies.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Navigation System, navmesh | maillage de marche par tuiles, un par profil d'agent | Recast construit, Detour répond |
| nav area, query filter | catégorie de zone avec coût ; filtre de requête | 64 catégories au plus |
| nav link, smart link | lien hors maillage ; lien à état | l'état change la zone du lien |
| nav modifier, dynamic obstacle | volume qui change la zone d'une partie du maillage | mode « modificateurs seuls » |
| navigation invoker | objet autour duquel le maillage se génère | rayons de génération et de retrait |
| path following | suivi de chemin d'un agent | arrivée, blocage, replanification |
| Detour crowd | foule à évitement par échantillons de vitesse | sur le fil de jeu |
| AI Perception | sens d'un PNJ et mémoire des stimulus | vue, ouïe, dommage, contact, équipe, prédiction |
| Behavior Tree, Blackboard | arbre de décision ; mémoire nommée du PNJ | décorateurs, services, tâches |
| State Tree | arbre d'états hiérarchique avec transitions | sélection par ordre, hasard ou utilité |
| EQS (Environment Query System) | requête d'environnement : générer des points, les tester, les noter | découpée dans le temps |
| Smart Objects | objet qui offre des places réservables et un comportement | réservation à priorités |
| Mass | cadre à entités en colonnes, processeurs par blocs | expérimental |
| Mass LOD | niveau de détail par distance et par plafond d'effectif | quatre niveaux |
| ZoneGraph | graphe de voies cuit (trottoirs, routes) | utilisé par la foule Mass |
| NavCorridor | couloir de largeur donnée autour d'un chemin | expérimental |
| HTN planner | planificateur hiérarchique de tâches | bêta, éteint |
| Gameplay Debugger, Visual Logger | débogueur en jeu par catégories ; journal visuel | lus par 365 |

## 4. Flux de bout en bout

### 4.1 Un garde entend un bruit, va voir, puis s'assoit sur un banc

1. Un objet du jeu déclare un bruit : position, intensité, portée, étiquette. Le bruit entre dans
   une file du sens de l'ouïe.
2. À la mise à jour du système de perception (fil de jeu), le sens de l'ouïe parcourt **chaque
   auditeur** puis **chaque bruit** de la file. Il compare la distance à vol d'oiseau à la portée
   d'écoute, multipliée par l'intensité. Il filtre par équipe. Il simule le retard du son par un âge
   négatif du stimulus. Aucun mur n'arrête le bruit (lecture de la boucle).
3. Le composant de perception du garde reçoit le stimulus. Il le range par sens, avec un âge. Un âge
   maximal par sens fait oublier un stimulus.
4. L'arbre de comportement du garde a un décorateur qui observe une clé du tableau noir. Le
   stimulus écrit la clé. Le décorateur interrompt la branche en cours (mode « priorité plus
   basse »). La branche « enquêter » démarre.
5. Une tâche lance une requête d'environnement : elle génère des points autour du bruit, les teste
   (distance, chemin, visibilité), les note, rend le meilleur. La requête avance par tranches de
   temps sur le fil de jeu.
6. Une tâche « aller à » demande un déplacement au contrôleur d'IA. Le système de navigation
   choisit le maillage du profil de l'agent et cherche un chemin (spec 367, §4.3).
7. Le suivi de chemin conduit le personnage. Le mouvement du personnage passe en marche sur le
   maillage quand c'est réglé (spec 027).
8. Arrivé, le garde ne voit rien. L'arbre passe à « se reposer ». Une tâche cherche un objet
   intelligent libre (un banc) dans un rayon, avec un filtre d'étiquettes. Elle **réserve** une
   place, va à son entrée, joue le comportement proposé (s'asseoir), puis **libère** la place.

Chemin d'erreur : chemin introuvable, place prise entre la recherche et la réservation, perception
perdue. Chaque étape rend un état d'échec à l'arbre, qui choisit une autre branche.

Chemin « rien ne change » : un service de l'arbre tourne à son intervalle (0,5 s, écart 0,1 s,
code) même si rien ne bouge. Le sens de la vue reteste ses paires à son rythme. Les arbres d'états
ne coûtent rien entre deux événements quand aucune tâche ne tourne [à vérifier].

### 4.2 Une foule de piétons traverse une place (Mass)

1. Un générateur crée des entités Mass. Chaque entité a des fragments : position, vitesse, voie,
   but, niveau de détail.
2. Le niveau de détail de simulation se calcule par **distance** au spectateur (0, 50 m, 100 m,
   300 m, code), corrigée par un **plafond d'effectif** par niveau (les distances se réduisent si
   un niveau déborde). Le niveau de représentation suit d'autres distances (0, 10, 25, 100 m, code),
   avec plafonds 50, 100, 500.
3. Le comportement de chaque piéton est un arbre d'états Mass. Le processeur qui le fait tourner
   n'est pas parallèle par défaut (code).
4. Le piéton suit une **voie du graphe de voies** (trottoir) cuit dans l'éditeur. Aux carrefours,
   des annotations ouvrent et ferment des voies ; les piétons attendent dans des places d'attente.
5. L'évitement agit par **forces** : séparation, évitement prédictif, obstacles de l'environnement.
   Une trentaine de constantes en règlent la raideur et la portée (code).
6. La représentation choisit : acteur complet proche, instance de maillage plus loin, rien au-delà.
   Les processeurs de visualisation tournent sur le fil de jeu (code).
7. En réseau, la foule se réplique par « bulles » de client, agent par agent [à vérifier].

Variante maillage : une tâche Mass de suivi de chemin sur le maillage demande le chemin **de façon
synchrone** dans la tâche (code).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | géométrie de collision, modificateurs, liens, invocateurs, profils d'agent | monde, éditeur | par changement | profil = rayon, hauteur, pente, marche |
| entrée | requête de chemin, de rayon, de projection, d'accès ; filtre | IA, jeu | à la demande | synchrone ou en file |
| sortie | chemin (points, drapeaux de zone et de lien) ; état du suivi | personnage, arbre | par requête ; par image | |
| entrée | stimulus (bruit, dommage, contact, équipe, prédiction) ; cibles de la vue | jeu, physique | par événement ; par image | |
| sortie | perception mise à jour, avec âge et sens dominant | décision | par image | rappels sur le fil de jeu |
| entrée | tableau noir, événements, résultats de tâches | arbre de comportement, arbre d'états | par image | clés lues par nom |
| sortie | ordres de déplacement, d'animation, d'action | contrôleur, animation, jeu | par décision | |
| entrée | requête d'environnement (générateur, tests, contexte) | décision | à la demande | tranches de temps |
| sortie | meilleur point ou objet ; tous les points notés | décision, débogueur | par requête | |
| entrée et sortie | recherche, réservation, usage, libération d'un objet intelligent | décision, jeu | à la demande | |
| sortie | positions et niveaux des entités de foule ; instances à dessiner | rendu, animation, réseau | par pas | |

## 6. Modèle d'exécution

- **Maillage.** Génération des tuiles en tâches de fond ; collecte et application sur le fil de jeu
  (spec 367, §6). La collecte entièrement asynchrone existe mais est éteinte par défaut (code).
- **Requêtes de chemin.** Synchrones sur le fil appelant, ou groupées en **une seule tâche** qui les
  traite en série (spec 367, `NAV-F3`).
- **Suivi de chemin et foule Detour.** Fil de jeu, en série (spec 367, `NAV-F2`).
- **Perception.** Une mise à jour par image sur le fil de jeu. La vue lance au plus 6 rayons
  synchrones par tick par défaut, ou 10 asynchrones si on les choisit (code), avec un budget de
  temps et une priorité par importance de la paire.
- **Arbres de comportement.** Un composant par PNJ, sur le fil de jeu. Les services tournent par
  intervalle ; les décorateurs observent des clés et interrompent par mode.
- **Arbres d'états.** Évalués par PNJ (acteur) ou par lots d'entités (Mass). Le lot Mass peut aller
  en parallèle, mais pas par défaut.
- **Requêtes d'environnement.** Gestionnaire unique, fil de jeu, tranches de temps par image.
- **Mass.** Processeurs groupés et ordonnés, par blocs d'entités, en tâches ; certains (arbres
  d'états, visualisation, représentation serveur) exigent le fil de jeu.

## 7. Mémoire

- **Maillage.** Spec 367, §7 : pool de tuiles, couches, identifiant de polygone de 64 bits.
- **Perception.** Par PNJ, une table des acteurs perçus, chacun avec un stimulus par sens. Les
  sens gardent leurs propres tables (paires observateur-cible pour la vue).
- **Arbre de comportement.** Mémoire d'instance par nœud, réservée à l'activation de l'arbre ;
  tableau noir par PNJ, clés nommées.
- **Requête d'environnement.** Points générés stockés en tableau par requête ; réservé à chaque
  requête [à vérifier : réemploi des tampons].
- **Mass.** Fragments en colonnes par archétype, blocs de taille fixe. C'est la bonne forme.
- **Objets intelligents.** Définitions partagées, emplacements à l'exécution, index spatial (grille
  de hachage ou octree).

## 8. Invariants

- **INV-1.** Un maillage sert un seul profil d'agent ; un agent prend le maillage de son profil.
- **INV-2.** Un lien à état change de zone sans reconstruire sa tuile.
- **INV-3.** Une place d'objet intelligent n'a qu'un réservant à la fois ; la priorité départage.
- **INV-4.** Un stimulus a un âge ; au-delà de l'âge maximal de son sens, il est oublié.
- **INV-5.** Un arbre de comportement n'exécute qu'une tâche à la fois par branche active.
- **INV-6.** Une entité Mass a un niveau de détail de simulation et un niveau de représentation,
  calculés séparément.

## 9. Cas limites et pièges

- **CL-1. Valeurs en double.** L'ouïe a une portée de 3 000 dans le code et 768 dans la
  configuration livrée. Le gestionnaire des requêtes d'environnement a 10 ms et « en largeur »
  dans son constructeur, 3 ms et « en profondeur » dans sa structure de configuration ; le
  commentaire dit « largeur par défaut ». La distance « éteinte » de la représentation Mass vaut
  100 m dans un trait et 150 m dans la structure. Piège : la valeur effective dépend du chemin de
  chargement.
- **CL-2. Bruit à travers un mur.** L'ouïe ne teste aucun obstacle. Un PNJ entend à travers un
  bâtiment comme en plein air.
- **CL-3. Ouïe quadratique.** Chaque auditeur contre chaque bruit, à chaque image : mille auditeurs
  et cent bruits font cent mille tests.
- **CL-4. Rayons de vue plafonnés.** 6 rayons synchrones par tick par défaut. Avec deux cents gardes
  et un joueur, une paire attend plusieurs secondes son rayon ; l'importance décide de l'ordre.
- **CL-5. Service sans changement.** Un service d'arbre tourne à son intervalle, même si rien ne
  change.
- **CL-6. Clés par nom.** Le tableau noir se lit par nom. Une faute de frappe se voit à l'exécution.
- **CL-7. Réservation en deux temps.** Chercher puis réserver un objet intelligent laisse une
  fenêtre où un autre PNJ prend la place.
- **CL-8. Chemin synchrone dans la foule Mass.** La tâche de suivi sur maillage demande le chemin de
  façon synchrone. Mille piétons qui repartent ensemble font mille recherches dans l'image.
- **CL-9. Niveaux par distance.** Mass choisit le niveau par distance puis réduit la distance quand
  un niveau déborde. Un PNJ important et lointain (un témoin) tombe au niveau bas.
- **CL-10. Liens générés expérimentaux.** Les liens de saut générés existent mais sont marqués
  expérimentaux ; sans eux, chaque saut ou chute se pose à la main.
- **CL-11. Recherche hiérarchique de nom seulement.** La fonction de recherche hiérarchique est la
  même que la recherche plate (constructeur du maillage ; spec 367, `NAV-F5`).
- **CL-12. Valeurs de spec 367.** Cellule 25 dans le code, 19 dans la configuration ; foule Detour de
  50 agents allouée à la création ; 2 048 nœuds de recherche (spec 367, CL-14, CL-15).

## 10. Coûts observés

Constats de lecture. Aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| ouïe | travail sur le fil de jeu | chaque image avec un bruit | auditeurs × bruits |
| vue | rayons sur le fil de jeu, plafond par tick | chaque image | paires observateur-cible |
| arbre de comportement | fil de jeu, par PNJ | chaque image ; services par intervalle | PNJ actifs |
| requête d'environnement | fil de jeu, tranches de temps | par requête | points × tests |
| suivi de chemin, foule Detour | fil de jeu, en série | chaque image | agents |
| arbres d'états Mass | fil de jeu par défaut | chaque pas | entités actives |
| chemin d'une tâche Mass | A* synchrone dans la tâche | à chaque départ | piétons qui repartent |
| évitement Mass | blocs d'entités, grille | chaque pas | entités × voisins |
| visualisation de la foule | fil de jeu | chaque pas | entités visibles |
| génération du maillage | tâche de fond ; collecte au fil de jeu | tuile sale | tuiles, triangles |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `PNJ-F1` | La décision et la perception tournent sur le fil de jeu, PNJ par PNJ | arbre de comportement par composant ; perception mise à jour en série ; requêtes d'environnement au fil de jeu | le coût monte avec le nombre de PNJ sur un seul cœur | D2 | haute |
| `PNJ-F2` | Le nombre de PNJ ne se règle pas par un budget de temps | niveaux Mass par distance et par plafond d'effectif ; acteurs classiques sans niveau d'IA | un pic de PNJ ralentit l'image ; un PNJ important et lointain perd son détail | D15 | haute |
| `PNJ-F3` | L'ouïe ignore les obstacles et coûte auditeurs × bruits | boucle double, distance à vol d'oiseau | PNJ qui entend à travers les murs ; coût quadratique | hors liste | haute |
| `PNJ-F4` | La vue est plafonnée par un nombre de rayons synchrones par tick | 6 rayons synchrones par défaut | détection en retard de plusieurs secondes avec beaucoup de gardes | D2 | moyenne |
| `PNJ-F5` | Trois cadres de décision non reliés, deux cadres de foule | arbre de comportement, arbre d'états, planificateur bêta ; foule Detour et foule Mass | un projet choisit et colle ; outils et débogueurs différents | hors liste | moyenne |
| `PNJ-F6` | Les fonctions utiles sont des greffons éteints, souvent expérimentaux | arbres d'états, objets intelligents, Mass, graphe de voies, liens générés | une foule moderne demande cinq greffons expérimentaux ; aucune promesse de stabilité | hors liste | moyenne |
| `PNJ-F7` | Valeurs contradictoires entre code et configuration | ouïe 3 000 contre 768 ; requêtes d'environnement 10 ms contre 3 ms, largeur contre profondeur ; distance « éteinte » 100 contre 150 m | résultat différent selon le chemin de chargement | hors liste | moyenne |
| `PNJ-F8` | Le tableau noir se lit par nom, la logique d'un nœud peut être un script visuel | clés nommées ; tâches et services en script visuel | erreurs à l'exécution ; interprétation coûteuse | D5, D9 | moyenne |
| `PNJ-F9` | Les services et sens tournent même quand rien ne change | intervalle fixe ; mise à jour de la perception à chaque image | travail sans effet | D16 | moyenne |
| `PNJ-F10` | La foule Mass demande ses chemins de façon synchrone | requête synchrone dans la tâche | pic d'image quand beaucoup repartent | D2, D15 | moyenne |
| `PNJ-F11` | Réservation d'objet intelligent en deux temps | chercher, puis réserver | échec fréquent sous contention ; PNJ qui marchent vers une place prise | hors liste | basse |
| `PNJ-F12` | La foule se réplique agent par agent [à vérifier] | bulles de client par agent | bande passante qui monte avec la foule | D12 | moyenne |
| `PNJ-F13` | Le graphe de voies se cuit à part du maillage | formes de zones posées à la main, construites dans l'éditeur | deux données de marche à tenir à jour ; pas de lien avec le maillage | hors liste | moyenne |

Défauts déjà relevés par la spec 367 et repris ici : `NAV-F1` (maillage statique par défaut, tuile
refaite entière), `NAV-F2` (foule Detour petite et en série), `NAV-F3` (requêtes en une tâche),
`NAV-F4` (valeurs en double), `NAV-F5` (recherche hiérarchique confondue), `NAV-F6` (maillage
partitionné expérimental).

## 12. Comportements discutables à ne pas reproduire

- Trois cadres de décision et deux cadres de foule, chacun avec son débogueur et ses données.
- Une mémoire de PNJ lue par nom, et des nœuds de logique en script visuel.
- Un sens de l'ouïe sans géométrie et une vue plafonnée par un compte fixe de rayons.
- Un niveau de détail choisi par la distance, puis corrigé par un plafond.
- Des valeurs écrites deux fois, dans le code et dans la configuration.
- Une foule expérimentale qui demande cinq greffons pour marcher.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Navigation.** Chaîne voxels, régions, contours, polygones ; tuiles ; zones et coûts ; filtres ;
  plusieurs profils d'agent ; liens à état sans reconstruction ; modificateurs et obstacles
  dynamiques ; invocateurs ; trois résolutions par tuile ; liens générés (expérimentaux) ; couloir
  de navigation (expérimental) ; génération en fond par tranches de temps.
- **Perception.** Six sens ; mémoire par âge ; sens dominant ; équipes et affiliations ; priorité
  des rayons par importance ; rayons asynchrones au choix.
- **Décision.** Arbre de comportement avec interruptions par observation ; arbre d'états
  hiérarchique, avec sélection par utilité et transitions par événements ; liaison de propriétés ;
  débogueur d'arbre d'états avec trace.
- **Requêtes d'environnement.** Générateurs et tests composables, notation normalisée, découpage
  dans le temps, visualisation des points notés.
- **Objets intelligents.** Places réservables avec priorité, entrées annotées, filtres par
  étiquettes, index spatial, comportement fourni par l'objet.
- **Foule Mass.** Entités en colonnes, processeurs par blocs, niveaux de simulation et de
  représentation séparés, fréquence variable par niveau, graphe de voies, carrefours, outil
  d'analyse (Mass Insights).
- **Débogage.** Débogueur en jeu par catégories ; journal visuel ; dessin du maillage, des chemins,
  de la perception et des requêtes (lu par 365).

## 14. Exigences et questions pour le design

**Exigences.**

- **EX-1.** Le maillage se corrige en jeu, par tuile, sous un budget par image ; il est cuit avec le
  monde (DEC-357, `NAV-F1`).
- **EX-2.** Les requêtes de chemin se répartissent sur plusieurs fils ; aucun fil d'image ne les
  attend ; un chemin trop long a une issue dite (`NAV-F3`, CL-15 de 367).
- **EX-3.** Une recherche à longue distance par niveaux existe par défaut (`NAV-F5`, CL-11).
- **EX-4.** Plusieurs profils d'agent ; le nombre de profils est un réglage (Q-10 de 367).
- **EX-5.** Un lien à état change sans reconstruire de tuile ; les liens de saut et de chute se
  génèrent, et se vérifient (INV-2, CL-10).
- **EX-6.** Le monde ouvert se découpe en tuiles qui suivent les cellules du monde ; aucun
  invocateur posé à la main (`NAV-F6`).
- **EX-7.** Le nombre de PNJ se règle par un budget de temps d'IA par pas ; au-delà, les PNJ
  descendent de niveau ; le pas ne ralentit jamais (`PNJ-F2`, DEC-171).
- **EX-8.** Le niveau d'un PNJ suit son importance, pas seulement sa distance (CL-9).
- **EX-9.** Décision, perception et évitement tournent en parallèle, par lots (`PNJ-F1`, D2).
- **EX-10.** Une seule forme de décision, en données ou en Rust, couvre l'arbre, l'arbre d'états,
  l'utilité et le plan (`PNJ-F5`, règle « Tout en Rust »).
- **EX-11.** La mémoire d'un PNJ est typée et vérifiée au chargement (`PNJ-F8`, CL-6).
- **EX-12.** L'ouïe tient compte des obstacles et coûte moins que auditeurs × bruits (`PNJ-F3`).
- **EX-13.** La vue n'a pas de plafond fixe de rayons ; elle a un budget et une priorité ; ses
  rayons partent en lots vers la physique (`PNJ-F4`).
- **EX-14.** Rien ne tourne quand rien ne change : ni service, ni sens, ni requête (`PNJ-F9`, D16).
- **EX-15.** La réservation d'un objet intelligent se fait en une opération : chercher et réserver
  (`PNJ-F11`).
- **EX-16.** La foule ne demande jamais un chemin de façon synchrone (`PNJ-F10`).
- **EX-17.** La foule ambiante se réplique par graine ; seuls les PNJ proches voyagent un par un
  (`PNJ-F12`, T-IA-8).
- **EX-18.** Les voies de foule se déduisent du maillage et des routes du monde, ou se posent ; une
  seule donnée de marche (`PNJ-F13`).
- **EX-19.** Toute valeur est un réglage déclaré, avec un seul défaut (`PNJ-F7`, règle n°4).
- **EX-20.** Toutes ces fonctions sont des modules au choix du projet, stables, et non des
  greffons expérimentaux (`PNJ-F6`, DEC-101).
- **EX-21.** Toute action et tout état du §16 est une commande ou une lecture enregistrée (règle n°3).

**Questions.**

- **Q-1.** Quelle forme unique de décision : arbre d'états avec utilité, arbre de comportement, ou
  les deux sur un même moteur d'exécution ?
- **Q-2.** Le planificateur hiérarchique entre-t-il dans la première version ?
- **Q-3.** La foule suit-elle un graphe de voies, un champ de flux, le maillage, ou les trois selon
  le niveau ?
- **Q-4.** Quelle part de l'évitement passe sur la carte graphique, et à partir de combien d'agents ?
- **Q-5.** Les requêtes d'environnement sont-elles un système à part, ou des requêtes de décision
  comme les autres ?
- **Q-6.** Comment l'ouïe propage-t-elle le son : graphe de zones partagé avec l'audio, ou rayons ?

## 15. Limites de cette spec

Lu : liste des propriétés et défauts du maillage, liens à état, liens générés, invocateurs,
réglages du système de navigation, perception (vue, ouïe, mémoire), intervalle des services,
gestionnaire des requêtes d'environnement, foule Detour, arbres d'états (modes de sélection),
objets intelligents (priorités, annotations, index), Mass (niveaux, évitement, arbres d'états,
tâche de chemin sur maillage), graphe de voies et couloir (survol). Détail : trace locale.

Non lu ou incertain :

- Le détail de l'exécution d'un arbre de comportement (pile, interruptions imbriquées) et d'un arbre
  d'états (ordre des transitions, coût par tick).
- Le planificateur hiérarchique, les comportements de jeu des objets intelligents, l'apprentissage
  par renforcement (Learning Agents), la foule de personnages numériques (MetaHumanCrowd).
- La réplication de la foule Mass : bulles par agent [à vérifier].
- Le coût réel des processeurs Mass, et la parallélisation effective des arbres d'états Mass.
- Aucune mesure : tous les coûts sont des constats de lecture.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| construire, reconstruire le maillage ; verrouiller la génération | action | éditeur, console, code | oui | spec 367 §16 |
| profils d'agent, cellule, tuile, résolution, liens générés | réglage | configuration du projet | oui | valeurs en double (CL-1, CL-12) |
| lien à état : activer, zone active et inactive, diffusion | action, réglage | composant, code, script visuel | partiel | |
| requête de chemin, de rayon, de projection, test d'accès | action, lecture | code, script visuel, acteur d'essai | partiel | aucune commande de console lue |
| perception : sens, portées, âges, affiliations ; bruit, dommage | réglage, événement | composant, code, script visuel | partiel | pas de commande lue |
| arbre de comportement, arbre d'états : lancer, arrêter, état | action, lecture | code, débogueur | partiel | débogueur graphique surtout |
| requête d'environnement : lancer, lire le résultat | action, lecture | code, acteur d'essai, débogueur | partiel | |
| objet intelligent : chercher, réserver, utiliser, libérer | action | code, script visuel | partiel | |
| foule Mass : générer, niveaux, densité des voies, fermer une voie | action, réglage | éditeur, code, console | partiel | |
| débogueur en jeu, journal visuel | lecture | console, éditeur | partiel | spec 365 |

**Valeurs figées dans le code qui gênent.** 6 rayons de vue synchrones par tick ; 10 asynchrones ;
intervalle de service 0,5 s ; 64 zones ; 2^20 tuiles ; 50 agents de foule Detour ; distances de
niveau Mass ; une trentaine de constantes d'évitement Mass ; heuristique 0,999.
