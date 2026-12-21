# Spec — Particules et effets (de l'émetteur à l'image)

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-18 |
| **Modules de l'app de référence parcourus** | greffon du système de particules de l'app de référence (système, émetteur, simulation de système, simulation GPU, gestion des comptes GPU, rendeurs de sprites, de maillages, de rubans, de lumières, de volumes, de décalques et de composants, collisions, interfaces de données, canaux de données, émetteurs sans état, type d'effet, mise à l'échelle, validation), greffon de cache de simulation (en-têtes), greffon de fluides (en-têtes de shaders), VectorVM, Engine (budget global des effets, tri GPU), Renderer (volume de lumière des surfaces translucides), MetalRHI (limites de tampons) ; Cascade seulement pour dire qu'il existe |
| **Design associé** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` |

Les valeurs par défaut portent leur origine : **code** (valeur lue à sa déclaration) ou **configuration livrée** (fichier de réglages du moteur ou du greffon). Quand les deux existent, la configuration livrée l'emporte. Pour ce système, la configuration livrée ne pose presque rien (voir la section 15) : presque toutes les valeurs viennent du code.

## 1. Périmètre

Cette spec décrit comment l'app de référence fait vivre des particules. Elle couvre : la structure d'un effet (système, émetteurs, modules) ; la simulation sur processeur et sur GPU ; la naissance et la mort ; les événements ; le rendu (sprites, maillages, rubans, lumières, volumes, décalques, composants) ; le tri et la transparence ; les collisions ; la mise à l'échelle (budgets, niveaux de qualité, culling) ; le cache de simulation ; l'émetteur sans état ; l'outillage de l'auteur.

Hors périmètre, couvert ailleurs : le rendu en général et la transparence (`renderer-scene-et-culling`, `renderer-shading-et-eclairage`, `ombres-ciel-et-image`) ; la physique (`physique`) ; l'audio (`audio`) ; le vent et la végétation ; le séquenceur.

Non lus, avec leur raison : le contenu des modules, des entrées dynamiques et des fonctions livrés (environ 830 actifs binaires, illisibles) ; les modules du greffon de fluides (actifs binaires : seuls les noms de leurs énumérations sont lisibles) ; l'ancien moteur de particules ; l'éditeur au-delà de ses règles de validation et de l'outil de cuisson de planches. La section 15 les reprend.

## 2. Rôle du système

Le système transforme un effet décrit par l'auteur (feu, fumée, impacts, pluie, magie) en milliers d'éléments animés, puis en pixels. Ses responsabilités :

1. Décrire un effet comme un système qui contient des émetteurs ; chaque émetteur a une pile de modules ordonnés (naissance, mise à jour, événements, rendu).
2. Décider combien de particules naissent à chaque image (taux, rafales, événements d'un autre émetteur) et leur donner des valeurs initiales.
3. Faire avancer les particules : sur processeur par une machine virtuelle, sur GPU par des shaders de calcul, ou en forme fermée pour l'émetteur sans état.
4. Faire communiquer les émetteurs entre eux (événements, lecture de particules) et avec le jeu (paramètres, canaux de données, rappels, sons).
5. Déformer, éclairer et dessiner les particules par des rendeurs.
6. Trier et réduire ce qui est dessiné (tri de transparence, culling par distance et par champ de vision).
7. Faire entrer l'effet dans un budget (plafonds d'instances, distance, visibilité, budget global, niveaux de qualité).
8. Réutiliser les instances (réserve de composants), geler et rejouer une simulation (cache de simulation).
9. Outiller l'auteur : aperçu, relevé de coût, débogueur, règles de validation, outil de cuisson.

Le reste du moteur en dépend : le rendu, la physique (collisions), l'audio, le jeu (effets déclenchés par événements), le séquenceur (effets rejoués) et l'éditeur.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Le système de particules de l'app de référence | moteur de particules et d'effets | Remplace l'ancien moteur Cascade |
| Un système | effet complet : un ou plusieurs émetteurs, des scripts de système, des paramètres exposés | Un actif ; ses instances vivent dans des composants |
| Un émetteur | générateur d'un type de particules avec sa pile de modules et ses rendeurs | Cible de simulation choisie par émetteur : processeur ou GPU |
| Module, pile | fragment de logique ordonné qui lit et écrit des attributs de particule | Compilé depuis un graphe ; étapes : naissance, mise à jour, événements |
| Script de système, d'émetteur, de particule | trois niveaux de code, exécutés à la naissance et à chaque mise à jour | Le niveau « particule » tourne une fois par particule |
| Interface de données (Data Interface) | accès contrôlé à une ressource extérieure depuis un script | Plusieurs dizaines : courbes, textures, grilles, maillages, collisions, audio, lecture de particules |
| Étape de simulation (Simulation Stage) | passe GPU supplémentaire par image, sur les particules ou sur une grille | Sert aux grilles de fluide et aux voisinages |
| Type d'effet (Effect Type) | profil partagé de mise à l'échelle | Distance, instances, visibilité, budget, réaction, signifiance |
| Niveau de qualité, ensemble de plateformes (Platform Set) | masque qui active ou règle un émetteur selon la qualité et l'appareil | Cinq niveaux nommés : Bas, Moyen, Haut, Épique, Cinéma |
| Budget global d'effets (FX Budget) | temps maximal par image alloué à tous les effets | Désactivé par défaut |
| Canal de données (Data Channel) | flux typé de données publiées par le jeu et lues par des émetteurs | Rafales, positions d'événements |
| Cache de simulation (Sim Cache) | enregistrement d'images de simulation, rejouable sans calcul | Capturé par l'outil de cuisson, le séquenceur ou un script |
| Émetteur sans état (Stateless), dit aussi « léger » dans l'éditeur | émetteur sans script : une chaîne fixe de modules qui calcule l'état en forme fermée | Notion neutre choisie ici |
| Rendeur de sprites, de maillages, de rubans, de lumières, de volumes, de décalques, de composants | manière de dessiner les particules d'un émetteur | Un émetteur peut en avoir plusieurs |
| Réserve de composants (Pool) | réserve de composants d'effet réutilisés | Évite de créer et détruire en cascade |

## 4. Flux de bout en bout

### Flux A — un système avec un émetteur sur processeur (une explosion de débris)

1. **Création, thread de jeu.** Le jeu demande l'effet. Une instance est créée ou prise dans la réserve de composants. Elle rejoint une simulation de système partagée par toutes les instances du même actif dans le même groupe de tick. Si les PSO ne sont pas prêts, deux modes existent : retarder le rendu (défaut du projet, simulation continue) ou retarder l'activation. Un émetteur d'importance critique bloque simulation et rendu tant qu'il n'est pas chargé. Aucun délai maximal d'attente n'existe.
2. **Début de tick, thread de jeu.** Chaque instance copie ses paramètres dans un jeu de données. Le tick suit les composants qu'il lit (comportement par défaut du composant). Le pas de temps est plafonné à 0,125 s pour un système sans pas fixe (code, réglage de projet). Après la naissance, une petite mise à jour est donnée à l'instance.
3. **Scripts de système, workers.** La simulation de système exécute le script de naissance pour les nouvelles instances et celui de mise à jour pour toutes, par lots de quatre instances (code). Le dernier lot tourne dans la tâche principale ; les autres lots ont chacun une tâche. Chaque lot se termine par une tâche de finalisation épinglée au thread de jeu.
4. **Émetteurs, un par un, dans le même lot.** L'ordre d'exécution est calculé à la compilation du système, automatiquement, d'après les interfaces de données, les sources d'événements et la liste de dépendances de l'auteur. Les émetteurs d'une instance s'exécutent l'un après l'autre. Pour un émetteur : (a) somme des naissances demandées (taux, rafales, événements) ; (b) allocation du tableau : maximum entre l'estimation apprise et le nombre requis, borné par le plafond (1 000 000 particules sur processeur, code) ; (c) **mise à jour des particules existantes** ; (d) **naissance** des nouvelles particules par groupes de naissance (script de naissance ; avec temps fractionnaire pour que le taux ne dépende pas du pas) ; (e) naissances par événements, en un instant fictif au milieu du pas ; (f) gestionnaires d'événements ; (g) fin. La mort retire la particule pendant l'écriture : le tableau reste compact. Le script s'exécute en un seul appel de machine virtuelle par groupe, sur un seul thread.
5. **Collision.** Un module de collision émet un lancer de rayon contre la scène physique. Deux fonctions existent : synchrone (résultat tout de suite, sur le thread qui exécute le script) et asynchrone (résultat à l'image suivante, double tampon).
6. **Finalisation, thread de jeu.** Par lot : bornes de l'effet (mode dynamique, processeur seulement ; multiplicateur 1,1 par défaut, code), état d'exécution, données de rendu.
7. **Rendu, thread de rendu.** Pour chaque rendeur, une fois par appel de collecte (avant la boucle sur les vues), les attributs de sa disposition sont recopiés dans un tampon de lecture dynamique. Par vue : indices de tri ou de culling (si demandés), lot de dessin instancié.
8. **Fin de vie.** Quand tous les émetteurs sont terminés et sans particule, le système signale sa fin. Le composant retourne à la réserve ou est détruit.

### Flux B — un émetteur GPU (un nuage de poussière de dizaines de milliers de particules)

1. **Thread de jeu.** L'émetteur calcule seulement les naissances et leurs paramètres d'interpolation. Au plus **8 groupes de naissance** par image (code). Un « tick GPU » par instance contient ces données et les paramètres du système.
2. **Envoi.** Les ticks partent par lots de quatre instances vers le thread de rendu. Les ticks non consommés (fenêtre sans focus) sont vidés au-delà de 10 ticks en attente ou de 3 images avec ticks en attente (code).
3. **Calcul GPU, dans le graphe de rendu, à trois points fixes.** (i) Au tout début de l'image (cas par défaut). (ii) Après la préparation des vues, si une interface de données lit les données de vue précoces (caméra, maillage statique). (iii) Après l'opaque, si une interface lit le tampon de profondeur, le champ de distance global, la scène de rayons, les données NDC de l'image courante, ou si un shader demande l'uniforme de vue. Un émetteur d'un système exécute naissance et mise à jour dans **un même shader** ; puis viennent les étapes de simulation supplémentaires.
4. **Comptes.** Les mortes ne sont pas retirées une à une : chaque groupe de fils réserve sa plage de sortie par **un seul ajout atomique** sur un tampon de comptes. Les mortes écrivent dans une particule « poubelle ». L'ordre des survivantes dépend donc de l'ordonnancement GPU. Les arguments de dessin indirect sont produits sur GPU. Le processeur garde un **majorant** du nombre de vivantes ; il le corrige quand une relecture non bloquante arrive. Une seule relecture est en vol à la fois, lancée en fin d'image.
5. **Tri et culling.** Tri GPU partagé : algorithme bitonique si le nombre ≤ 131 072, radix sinon (défaut, code). Culling par particule : jusqu'à 12 plans.
6. **Rendu.** Dessin indirect depuis les tampons de la simulation, sans copie. Pour un matériau translucide, le défaut du projet est de lire les données de l'image courante.
7. **Retour au jeu.** Interfaces d'export : 64 éléments par image (défaut, code), ou nombre proportionnel plafonné à 1 000 ; écritures au-delà ignorées ; rappel sur le thread de jeu avec retard.

### Flux C — rien ne change, hors champ, trop loin, trop nombreux

- La mise à l'échelle d'un type d'effet se vérifie à une fréquence choisie : à la naissance seulement (**défaut, code**), toutes les secondes, toutes les 0,5 s, toutes les 0,25 s, ou à chaque image. Au plus 50 instances sont mises à jour par image (code). Un effet qui échoue un test réagit selon le type : tuer en laissant mourir les particules, tuer en effaçant (**défaut, code**), dormir, dormir en effaçant, ou mettre en pause. Un effet du joueur local échappe à la coupure par défaut (code ; le type d'effet peut l'autoriser).
- **Type d'effet par défaut du projet : aucun** (code). Aucun type n'est livré dans le greffon principal. Un système sans type d'effet n'est jamais coupé.
- Un « proxy » est possible : une seule simulation, dessinée à l'emplacement de chaque effet coupé (plafond de 32 proxies par système, code). Il est éteint par défaut.
- **Instance figée.** Une instance vivante dont rien ne bouge est simulée et dessinée à chaque image ; aucune détection de pose inchangée.
- **Cache de simulation.** L'état enregistré est lu image par image sans script.

### Flux D — un impact avec son et lumière

Le jeu publie une rafale dans un canal de données ; un émetteur lit le canal et fait naître des étincelles aux positions reçues. Une interface audio met en file un son par particule naissante : à la fin du tick, au plus **10 sons** (défaut, code) sont joués ; le reste de la file est jeté, dans l'ordre d'arrivée de la file, qui dépend des fils. Un rendeur de lumière transforme chaque particule en lumière simple sans ombre. Le canal est écrit dans un groupe de tick et lu dans un groupe ultérieur, ou lu avec une image de retard (défaut : le canal garde l'image précédente ; l'ordre n'est pas imposé, code).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | paramètres utilisateur, position, échelle, couleurs, objets liés | jeu, séquenceur | chaque image ou sur changement | lus par les scripts via des interfaces de données |
| entrée | naissance, activation, désactivation, réinitialisation, pause | jeu, mise à l'échelle | événementiel | l'activation est repoussée si du travail asynchrone est en cours |
| entrée | canaux de données | jeu, autres effets | par image | types : global, îlots, carte à clé, rafales de jeu |
| entrée | scène physique, profondeur, champ de distance, scène de rayons | physique, rendu | chaque image | selon le mode de collision |
| entrée | squelette, maillage, spline, paysage, texture virtuelle | animation, monde | par image | interfaces dédiées |
| sortie | éléments de rendu | rendu | chaque image visible | lots par rendeur et par vue |
| sortie | événements (collision, mort, personnalisés) | autres émetteurs du même système | par image | processeur seulement ; non pris en charge sur GPU |
| sortie | rappels de données de particules | jeu | par image, retard sur GPU | 64 éléments par défaut |
| sortie | sons | audio | par image | 10 par tick par interface (défaut) |
| sortie | bornes de l'effet | culling | chaque image | dynamiques (processeur), fixes ou programmées |
| sortie | statistiques, comptes, coûts par émetteur | outils | continu | console, affichage tête haute, débogueur |

## 6. Modèle d'exécution

**Threads.** Le thread de jeu possède les composants, les instances, la finalisation, la mise à l'échelle et les canaux de données. Des tâches (workers) exécutent la simulation de système et les émetteurs processeur. Le thread de rendu possède les rendeurs, les tampons dynamiques, le gestionnaire de calcul GPU, les comptes et les arguments indirects. Le GPU exécute simulation, tri, culling et génération de rubans.

**Granularité.**
- L'unité de parallélisme est le **lot de quatre instances** (code ; la taille et le mode de lot se règlent par console, pas par système).
- Dans une instance, les émetteurs s'exécutent en série.
- L'exécuteur de scripts n'a aucune tâche interne : une particule de l'émetteur le plus lourd ne bénéficie d'aucun autre cœur. L'exécuteur traite 4 instances par registre ; les instances d'un appel se découpent en blocs dont les registres temporaires tiennent dans une page de 64 Ko (valeur du code, lecture seule).
- Un pas fixe d'effet impose le thread de jeu au système (le code le dit) ; le nombre maximal de sous-pas par image est 100 (code).
- Un préchauffage s'exécute de façon synchrone sur le thread de jeu, un pas après l'autre, à l'activation.

**Ordre dans la frame.** La tick de composant suit les composants dont l'effet dépend (comportement par défaut). Le calcul GPU part en trois points fixes (flux B). Les ticks GPU de plusieurs instances sont soumis par lots.

**Pas de temps.** Pas de pas fixe, pas de préchauffage par défaut (durée nulle ; si on l'active, le pas par défaut est 1/15 s). Le plafond de 0,125 s s'applique au pas de jeu d'un système sans pas fixe qui contient au moins un émetteur à script : en cas de grosse image, **le temps de simulation est perdu** (l'effet ralentit au lieu de rattraper).

**Émetteurs GPU.** Les particules vivent dans au moins deux tampons (courant et destination) ; un seul tampon quand rien ne lit en même temps. Un émetteur GPU ne lit pas l'état d'un autre sur processeur ; la lecture entre émetteurs passe par une interface de lecture de particules ; une liste de dépendances évite l'exécution simultanée (elle est calculée automatiquement pour les interfaces connues).

**États d'exécution.** Actif, inactif (finit ses particules), inactif avec effacement, complet, désactivé. Les émetteurs désactivés par la plateforme ou le niveau de qualité sont retirés à la cuisson (défaut, code).

## 7. Mémoire

- **Données de particules.** Un jeu de données = tableaux par composante : flottants (4 octets), entiers 32 bits (4 octets), demi-flottants (2 octets). Il contient 2 ou 3 tampons : courant, destination, libres ; tout tampon encore tenu par le rendu reste vivant. Les attributs jamais lus peuvent être retirés à la cuisson (réglage de système, **vrai à la cuisson**, code). La compression en demi-précision est un réglage de système, **éteint** par défaut. Les index changent d'une image à l'autre (tassement) ; un identifiant persistant est une option payante (table d'indices).
- **Vecteurs de mouvement précis.** Réglage de projet, **actif par défaut** (code) : les émetteurs stockent les attributs de l'image précédente (position, taille, rotation…). La mémoire par particule augmente. L'alternative déduit le mouvement de la vitesse.
- **Allocation processeur.** Tableau dimensionné à max(estimation, requis). Estimation : médiane des maxima atteints par les instances (au plus 10 déclarations conservées, une au hasard retirée au-delà). Avertissement à la 3e réallocation si 5 déclarations existent. Un tampon grandit s'il manque de place et rétrécit seulement s'il dépasse 3 fois le besoin ; taille minimale 512 octets. Aucun tableau n'est refait à chaque tick si l'estimation tient.
- **Trois modes d'allocation.** Estimation automatique (**défaut**), estimation manuelle (nombre de préallocation), nombre fixe (plafond dur).
- **Plafond processeur** : 1 000 000 particules par émetteur ; au-delà, toutes les naissances sont refusées (avertissement à l'écran) et l'estimation est effacée.
- **Plafond GPU** : (éléments maximaux d'un tampon typé de la plateforme) ÷ (nombre de composantes du plus gros tampon de l'émetteur), arrondi à 64, moins une particule de travail. Sur Metal, la limite de la plateforme est de 2^28 éléments (code du RHI) ; sur Vulkan, la limite de l'appareil ; sinon 2^32. Taille d'allocation GPU : multiples de 4096 octets, rétrécissement au-delà de 2 fois.
- **Réserve des arguments indirects** : 256 entrées au minimum, croissance ×2, rétrécissement après 150 images sous la moitié (code). **Tampon de comptes** : 2048 entrées au minimum, facteur 1,5, ajout par blocs de 64.
- **Tri GPU** : tampon minimal 8192 éléments, facteur ×2, rétrécissement après 100 images (code). Clés de 16 bits (basse précision, **défaut du projet**) ou de 32 bits.
- **Par instance.** Chaque instance a ses paramètres, ses jeux de données (système, émetteurs, événements) et ses contextes d'exécution. Le code reconnaît que beaucoup d'informations de disposition sont dupliquées.
- **Rendu.** Pour un émetteur processeur : une copie par rendeur et par collecte, limitée aux attributs que le rendeur lit, vers un tampon dynamique global. Pour un émetteur GPU : aucune copie.
- **Cache de simulation.** Blocs bruts float/demi/entier par image, sans compression propre. Défauts : tous les attributs ; interpolation éteinte ; extrapolation éteinte ; rebasage des positions actif ; cache des interfaces de données actif. Mémoire des volumes en cache : 5000 Mo (code).
- **Réserve de composants.** Active par défaut. Un composant libéré reste enregistré (invisible) ; il est détruit après 180 s inutilisé ; nettoyage toutes les 30 s (code). Le rendeur de composants garde ses composants libres 5 s.
- **Grilles.** Dense, en texture 3D : attributs rangés en tuiles ; format demi-flottant par défaut (code). Aucune grille creuse.

## 8. Invariants

- **INV-1.** Un émetteur est sur processeur ou sur GPU, pas les deux. Seuls le processeur offre : les bornes dynamiques, les événements, la collision par lancer de rayons contre la scène physique, les rendeurs de composants, de décalques et de lumières en mode « une par particule ». Les événements n'existent pas sur GPU.
- **INV-2.** L'ordre des émetteurs satisfait les dépendances connues à la compilation (interfaces de données, événements, liste de l'auteur). Les émetteurs de même priorité peuvent se chevaucher sur GPU ; les autres sont séparés par une synchronisation.
- **INV-3.** Le nombre de particules d'un émetteur ne dépasse jamais son plafond. Sur processeur, les naissances en trop sont tronquées en silence jusqu'au plafond d'allocation (rien n'est signalé avant 1 000 000). Sur GPU, le plafond est appliqué côté rendu à la préparation du tampon.
- **INV-4.** Le mode de naissance par défaut n'exécute pas la mise à jour pour une particule dans son premier pas (**pas d'interpolation**, code). Deux autres modes exécutent la mise à jour : sans interpolation de valeurs, ou avec interpolation partielle.
- **INV-5.** Un matériau translucide lit les données de l'image courante par défaut. Si l'auteur ou le projet choisit « latent », il lit l'image précédente quand la simulation tourne après l'opaque. Jamais un état partiel.
- **INV-6.** Les événements d'un émetteur sont lus après leur production, dans la même image. Un gestionnaire peut limiter le nombre d'événements consommés ; la valeur par défaut est zéro, soit **aucune limite**.
- **INV-7.** Une instance qui s'éteint laisse les particules mourir ou les efface selon la réaction du type d'effet ; le nombre d'instances d'un type est suivi pour les plafonds.
- **INV-8.** Un cache de simulation rejoue des données ; il n'exécute pas les scripts.
- **INV-9.** L'émetteur sans état est une fonction de (graine, âge, informations de naissance) : l'état à tout âge se calcule sans historique.

## 9. Cas limites et pièges

- **CL-1. Bornes d'un émetteur GPU.** Le mode dynamique n'existe que sur processeur ; un émetteur GPU a des bornes fixes ou programmées, et une règle de validation le signale si elles manquent. Trop petites : l'effet disparaît quand son centre sort du champ. Trop grandes : plus de culling.
- **CL-2. Comptes GPU en retard.** Le processeur tient un majorant (le nombre ne baisse qu'à l'arrivée de la relecture). Une seule relecture est en vol ; sa latence dépend du nombre d'images en vol du GPU.
- **CL-3. Grande rafale.** Plus de 2 000 000 de naissances GPU par image (défaut global, code ; réglable par émetteur), ou plus de 8 groupes de naissance, sont écartés avec un message de journal et un message à l'écran.
- **CL-4. Tri insuffisant.** Le tri est par rendeur et par vue ; entre rendeurs, seuls une priorité de tri et un décalage de distance du composant corrigent. **Le tri est éteint par défaut** pour les sprites et les maillages (mode « aucun »).
- **CL-5. Précision de tri.** La clé de tri est en demi-précision par défaut : des particules proches se mélangent.
- **CL-6. Latence GPU.** Un émetteur qui lit la profondeur ou le champ de distance tourne après l'opaque. Un matériau translucide lit alors l'image courante (défaut du projet) ou, en mode « latent », l'image précédente. Une passe de rendu qui demande les particules en dehors des deux points de calcul (par exemple les ombres) n'a pas de génération GPU permise pour l'émetteur sans état : celui-ci se replie sur le processeur.
- **CL-7. Collision sur GPU.** Quatre requêtes : profondeur de scène, profondeur partielle, profondeur personnalisée, champ de distance global. Les trois premières n'existent que **dans la vue principale** : une particule hors écran a « hors vue » et ne touche rien. La normale vient du tampon G (modèle de shader 5) ou des profondeurs voisines. **Si la profondeur varie de plus de 500 unités entre voisins, le test est annulé.** Le champ de distance renvoie une distance et un gradient ; il est invalide au-delà de la portée du champ global (réglage du projet) ou s'il est vide. Un traçage GPU asynchrone existe (rayons matériels ou champ de distance, un rayon par particule, 0 relance par défaut) : son résultat arrive **une image plus tard**.
- **CL-8. Collision sur processeur.** Deux fonctions : synchrone (résultat immédiat mais bloque le thread de l'exécuteur de script) et asynchrone (image suivante). La seconde laisse passer une particule rapide.
- **CL-9. Gestionnaires d'événements « chaque particule ».** Le script est exécuté **une fois par événement sur toutes les particules vivantes** : coût événements × particules. Un gestionnaire de type « particules nées » exécute d'abord le script de naissance sur les nouvelles particules, puis son propre script sur chacune. Aucune limite par défaut.
- **CL-10. Sons par particule.** Dépasser 10 sons par tick jette le reste de la file dans l'ordre de la file (instable) ; un son « tire et oublie » survit à l'effet.
- **CL-11. Retour de données du GPU.** 64 éléments par défaut ; mode proportionnel plafonné à 1000 ; le surplus est ignoré sans erreur.
- **CL-12. Réinitialisation pendant un calcul.** Une nouvelle activation demandée pendant du travail asynchrone est repoussée jusqu'à la finalisation.
- **CL-13. Grandes coordonnées.** Les positions sont rebasées par tuile (mode par défaut : rebasage). Une variante remet la simulation à zéro après 4 tuiles traversées (réglage de projet). Le rebasage se coupe si une interface ou un rendeur ne le gère pas.
- **CL-14. Déterminisme.** Éteint par défaut (système et émetteur). Activé, il fixe la graine ; il ne couvre ni la file audio, ni l'ordre des survivantes GPU, ni les fils parallèles. Le pas fixe est une autre option ; il force le thread de jeu.
- **CL-15. PSO manquants.** Un émetteur critique bloque simulation et rendu ; un émetteur d'importance faible est omis. Aucun délai maximal n'est lu : l'attente dure jusqu'à la fin de la compilation.
- **CL-16. Lumières de particules.** Une lumière simple par particule, sans ombre, ne touche les surfaces translucides que si le rendeur le demande (éteint par défaut). Le coût croît avec le rayon. Aucun plafond de nombre dans le rendeur.
- **CL-17. Éclairage des particules translucides.** Le volume de lumière des surfaces translucides a 2 cascades de 64³ cellules, finissant à 1500 puis 5000 unités de la caméra (défaut, code). Au-delà, une particule translucide n'a pas cet éclairage.
- **CL-18. Pas de temps long.** Le plafond de 0,125 s fait perdre du temps de simulation ; le script ne voit jamais un pas plus grand.
- **CL-19. Nombre de groupes de naissance sans état.** 8 au plus ; les autres sont ignorés avec avertissement.
- **CL-20. Grilles.** Une grille de 3D, de voisinage ou de rastérisation qui dépasse son plafond (128³×64, 512³ et 1024³ cellules par défaut) fait avertir et arrêter la simulation.
- **CL-21. Rubans.** La génération recommence à chaque image : tri des particules par ruban et par ordre de lien (tri par fusion en mémoire de groupe), somme préfixe des distances, réduction des sommets, calcul du facteur de tessellation, indices, dessin indirect. Les segments plus courts que 1 unité sont réduits (défaut, code). Le facteur de tessellation vient de l'angle et de la courbure moyens des segments, lissés avec l'image précédente pour éviter les sauts ; il est plafonné à 16 (angle minimal 15°, erreur d'écran 0,2 %, erreur absolue minimale 0,5 ; défauts, code). Les modes de tessellation sont : automatique, personnalisé, éteint.
- **CL-22. Décalques et composants.** Un décalque est un objet de scène par particule, ajouté, mis à jour et retiré par commande chaque image ; le fondu des petits décalques selon la taille à l'écran est éteint par défaut (0) ; un attribut d'ordre évite le scintillement des recouvrements. Un rendeur de composants crée un vrai composant par particule, avec un plafond de **15 composants par émetteur** (défaut, code) ; l'association stable particule → composant par identifiant est active par défaut et coûte plus cher ; les composants libres restent 5 s dans la réserve du rendeur.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Tick de composant, paramètres, finalisation | thread (jeu) | chaque instance vivante, chaque image | instances |
| Tâches par lot de 4 instances | ordonnancement | chaque lot, chaque image | instances ÷ 4 |
| Scripts de particules sur processeur | travail (VM, 4 instances par registre) | par particule vivante et par script | particules × longueur du script, un seul cœur par émetteur |
| Gestionnaires d'événements « chaque particule » | travail inutile | par événement | événements × particules |
| Tassement et allocation | allocation | réallocation, ou à chaque tick si l'estimation varie | particules |
| Copie vers le rendu (processeur) | copie | par rendeur et par collecte | particules × attributs lus |
| Tri processeur (introspectif en dessous de 400, radix au-dessus) | travail | par vue et par rendeur trié | particules, vues |
| Simulation GPU | travail GPU | chaque émetteur, chaque image | particules, étapes de simulation |
| Tri GPU, culling GPU | travail GPU | par rendeur et par vue | particules |
| Arguments indirects, comptes | travail GPU | chaque image | émetteurs et rendeurs |
| Relecture des comptes | I/O non bloquante | une à la fois | émetteurs |
| Rubans (GPU) | travail GPU | chaque image, par rendeur | particules : tri par fusion, somme préfixe, réduction de sommets, indices, tessellation |
| Rubans (processeur) | travail | chaque image | particules, segments |
| Sprites | travail GPU | chaque rendeur, chaque vue | recouvrement de pixels |
| Décalques | scène | chaque image | un objet de scène par particule, mis à jour chaque image |
| Composants | objets du jeu | par particule | un composant réel par particule (pool) |
| Lumières de particules | travail GPU | chaque lumière | nombre × rayon (surfaces translucides) |
| Émetteur sans état | travail GPU ou processeur | chaque image, au moment du rendu | **particules actives seulement**, pas les mortes |
| Collisions processeur | requêtes | par particule qui teste | particules testantes, scène |
| Collisions GPU | travail GPU | par particule qui teste | particules testantes |
| Préchauffage | thread (jeu), bloquant | à l'activation | pas × coût d'un pas |
| Mise à l'échelle | thread (jeu) | à la fréquence choisie, 50 instances par image au plus | instances actives |
| Budget global | travail | chaque image s'il est actif | effets |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `PTC-F1` | Parallélisme limité à l'instance ; un gros émetteur processeur reste sur un seul fil ; finalisation par lot épinglée au thread de jeu ; pas fixe et préchauffage forcent le thread de jeu | lots fixes de quatre instances ; exécuteur de script sans tâche interne ; émetteurs d'une instance en série | un effet à beaucoup de particules plafonne à un cœur ; le thread de jeu paie la finalisation et les préchauffages | D2 | haute |
| `PTC-F2` | Copie processeur→rendu à chaque image par rendeur, tri sur processeur dès que l'auteur l'allume (seuil de passage sur GPU : jamais) | tampons dynamiques ; indices triés par vue ; copie répétée pour chaque appel de collecte | coût de rendu d'un émetteur processeur croît avec les rendeurs et les appels de collecte ; une particule immobile coûte autant qu'une mobile | D7 · D16 | haute |
| `PTC-F3` | Le processeur ne connaît le nombre de vivantes d'un émetteur GPU que par un majorant corrigé par une seule relecture ; pas de bornes dynamiques sur GPU ; ordre des survivantes non déterministe | compteur GPU, un ajout atomique par groupe, relecture non bloquante unique | fin d'effet, événements, culling approximatifs ; auteur forcé de deviner des bornes | hors liste | moyenne |
| `PTC-F4` | Trois points d'exécution GPU fixes et choix de latence par rendeur | dépendances (profondeur, champ, rayons) rangent l'émetteur après l'opaque | sérialisation du travail GPU ; retard d'une image possible dans un effet rapide | D3 · D8 | moyenne |
| `PTC-F5` | Tableaux dimensionnés par estimation apprise ; réallocations à l'exécution | médiane de 10 déclarations au plus ; avertissement tardif | pics de coût au démarrage des effets | D4 | moyenne |
| `PTC-F6` | Mise à l'échelle sans effet par défaut : aucun type d'effet, aucun plafond, budget global éteint, budget mesuré sur des threads processeur seulement | tout est optionnel ; type par défaut vide ; fréquence par défaut « à la naissance » | tant que l'auteur ne configure rien, rien ne borne le coût ; le GPU n'est jamais surveillé | D16 | haute |
| `PTC-F7` | Tri de transparence local à un rendeur et à une vue, éteint par défaut | tri par rendeur ; priorité de tri et décalage de distance du composant seulement | recouvrement entre effets mal ordonné ; correctifs manuels | hors liste | moyenne |
| `PTC-F8` | Collision sans contrat commun : processeur synchrone, processeur asynchrone, GPU (profondeur de vue, champ de distance), traçage GPU asynchrone | une interface de données par technique ; retards différents (0 ou 1 image) | un effet se comporte autrement selon la cible ; une particule rapide traverse ; une particule hors écran ne collisionne pas | hors liste | haute |
| `PTC-F9` | Un traducteur, deux exécuteurs (machine virtuelle sur processeur, shader sur GPU) qui divergent ; un indicateur de compatibilité garde un ancien comportement | graphe de modules traduit une fois, exécuté de deux façons ; événements impossibles sur GPU | résultats différents entre cibles ; correction de bogue repoussée | D9 | moyenne |
| `PTC-F10` | PSO et shaders par émetteur et par variante de rendeur ; attente sans délai maximal | compilation par émetteur GPU ; priorité d'émetteur | retard d'apparition ; effet manquant à la première apparition | D6 | moyenne |
| `PTC-F11` | Déterminisme partiel et éteint ; pas fixe force un thread ; sons rejetés dans un ordre de fils | sources d'aléa et de parallélisme hors de la graine | un effet ne se rejoue pas à l'identique sans cache de simulation | hors liste | moyenne |
| `PTC-F12` | Trois moteurs dans l'arbre lu : ancien (Cascade), scripté, sans état | refonte en cours | chemins, outils et contenus multiples | hors liste | basse |
| `PTC-F13` | Retours du GPU vers le jeu par réservations fixes et relectures retardées | interfaces d'export de taille fixe | données perdues sans erreur forte | D15 | basse |
| `PTC-F14` | Un gestionnaire d'événements « chaque particule » exécute son script par événement sur toutes les particules ; aucune limite par défaut | boucle événements × particules | coût quadratique dès qu'un effet reçoit beaucoup d'événements | hors liste | haute |
| `PTC-F15` | Décalque, composant et lumière dessinés « un objet par particule », sur processeur seulement | un proxy de scène par particule (décalque), un composant par particule, une lumière simple par particule | coût proportionnel au nombre de particules en objets de scène ; pas d'instanciation | D7 | haute |
| `PTC-F16` | Mémoire par particule gonflée par défaut : mouvement précis actif, 2 à 3 tampons, tampon de rendu copié, attributs en 32 bits, demi-précision éteinte | réglages de système et de projet | plus de mémoire par particule, moins de particules par image à budget fixe | D4 | moyenne |
| `PTC-F17` | Plafond de pas à 0,125 s qui perd du temps de simulation | rognage du pas de jeu | effet ralenti pendant une saccade | hors liste | basse |
| `PTC-F18` | Grilles denses uniquement ; plafonds en cellules fixes par type d'interface | texture 3D dense, format demi-flottant par défaut | mémoire et coût croissent avec le volume, pas avec la matière | hors liste | moyenne |
| `PTC-F19` | Émetteur sans état limité : pas d'événements, pas de collision, pas d'interface de données, pas de script ; 8 groupes de naissance | chaîne fixe de modules | l'effet sans état ne couvre qu'une partie des cas ; il faut changer de moteur pour le reste | hors liste | basse |
| `PTC-F20` | Collision de scène par lancer synchrone sur processeur dans un script | requête bloquante dans l'exécuteur | coût imprévisible sur un fil de simulation | D2 | moyenne |

## 12. Comportements discutables à ne pas reproduire

- **Un traducteur, deux exécuteurs** qui divergent, plus un indicateur de compatibilité pour garder un ancien défaut.
- **Une instance de composant par effet** comme unité de planification, de réserve, de finalisation et de mise à l'échelle.
- **Les bornes d'un émetteur GPU décidées par l'auteur.**
- **Le nombre vivant d'un émetteur GPU connu par un majorant et une relecture unique.**
- **Un budget global désactivé par défaut**, qui ne regarde que le thread de jeu et le thread de rendu.
- **Aucune coupure par défaut** : type d'effet absent, fréquence « à la naissance », aucun plafond.
- **Les tris propres à chaque rendeur et à chaque vue**, éteints par défaut.
- **Un champ « événements par image » du producteur qui ne sert à rien** (jamais relu) et des gestionnaires sans limite par défaut.
- **L'ordre des survivantes GPU laissé au hasard** et des sons jetés dans l'ordre d'une file.
- **Les modules « sans état » comme troisième moteur** au lieu d'un seul moteur qui sait calculer en forme fermée quand c'est possible.
- **Un plafond de pas de temps qui perd du temps** au lieu de rattraper par sous-pas bornés.
- **Une profondeur de vue comme seule collision GPU**, rejetée par un seuil de 500 unités entre voisins.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **La pile de modules** : naissance, mise à jour, événements, rendu ; les mêmes modules servent sur processeur et sur GPU (sauf événements).
- **Un compactage GPU à un ajout atomique par groupe de fils**, des tampons de comptes et des arguments de dessin indirects produits par le GPU, un tri adaptatif (bitonique jusqu'à 131 072 éléments, radix au-delà) et un culling par particule jusqu'à 12 plans.
- **L'ordre des émetteurs calculé à la compilation** d'après les interfaces de données et les événements.
- **L'émetteur sans état** : particules en forme fermée (traînée exponentielle, bruit lu dans une table), attributs de l'image précédente calculés sans stockage, nombre actif calculé directement, génération sur GPU ou sur processeur à chaque image, rejouable à tout âge.
- **Les interfaces de données** : accès contrôlé aux textures, grilles, maillages squelettiques, splines, paysage, texture virtuelle, caméra, collisions et audio. Aucun objet de jeu ne fuit dans la simulation.
- **Les types d'effet** : cinq réactions au dépassement, un proxy instancié, un gestionnaire d'importance (distance ou âge), des niveaux de qualité par plateforme, un échelonnement du nombre de naissances par émetteur, un budget lissé à hystérésis (usage qui monte tout de suite et descend à 0,1 par seconde).
- **La réserve de composants** (libération automatique pour les tirs, manuelle pour les persistants).
- **Les rendeurs spécialisés** : sprites avec géométrie de découpe à 4 ou 8 sommets (cuite) pour réduire le recouvrement, couverture de pixels, rubans à formes (plan, multi-plan, tube) et UV réglables, volumes hétérogènes, lumières de particules.
- **Le cache de simulation et l'outil de cuisson** : enregistrer, rejouer, interpoler, rebaser ; planches, volumes, maillages et caches produits par un outil (60 images par seconde, 4 s par défaut).
- **Les règles de validation** (environ vingt-six : sans préchauffage, sans événements, bornes GPU fixées, nombre d'émetteurs, rendeurs interdits, tri activé, type d'effet présent, tick, interfaces interdites, etc.), les relevés de coût par émetteur, l'aperçu en direct, le débogueur, l'affichage tête haute.
- **Le rebasage des positions** par tuile pour les grands mondes.
- **Des effets purement locaux** : aucun état de particule n'est répliqué ; un serveur dédié ne crée aucun effet visuel.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Un seul moteur de simulation, un seul langage de description des effets, compilé une fois vers deux cibles dont les résultats sont identiques à la précision près ; aucun comportement divergent conservé par compatibilité. (DEC-297 (1))
- **EX-2.** Les émetteurs d'un effet se simulent en lots parallèles sur des workers ; un gros émetteur se divise en tranches ; la finalisation n'est pas par instance sur le thread de jeu ; ni le pas fixe ni le préchauffage ne ramènent l'effet sur le thread de jeu.
- **EX-3.** Les bornes d'un émetteur GPU viennent d'une règle sûre par défaut ; l'auteur n'a pas à les deviner.
- **EX-4.** Le nombre de particules vivantes est connu sans bloquer ; son retard est borné, mesuré et documenté ; il sert à la fin d'effet, aux événements et au culling.
- **EX-5.** Les particules processeur ne sont pas recopiées chaque image si elles n'ont pas changé ; le rendu partage les tampons entre vues et passes ; le tri passe sur GPU dès que le volume le justifie.
- **EX-6.** Un ordre global de la transparence des particules existe (ou une transparence sans ordre), raccordé à la spec de l'image finale ; le tri est actif quand un matériau translucide l'exige.
- **EX-7.** La collision a un contrat unique : mêmes entrées, mêmes événements, mêmes retards, même réponse, quelle que soit la technique ; le choix dépend de la plateforme, jamais du comportement ; hors écran, elle ne ment pas.
- **EX-8.** Un budget d'effets en millisecondes existe pour le processeur et pour le GPU, actif par défaut ; il dégrade graduellement (naissances, fréquence de simulation, lumières) avant de couper. (DEC-297 (2))
- **EX-9.** Les effets hors champ ou immobiles ne coûtent presque rien ; un effet figé ne simule ni ne copie rien.
- **EX-10.** La mise à l'échelle décide avec des critères de visibilité à jour, une fréquence de vérification courte par défaut, et un moyen de ne pas démarrer ce qui sera coupé ; un effet sans réglage a un type d'effet par défaut raisonnable.
- **EX-11.** Zéro allocation dans les systèmes chauds de simulation et de rendu ; les tableaux sont dimensionnés par une règle connue du design, sans apprentissage au premier tick, vérifiés par un test.
- **EX-12.** Le déterminisme est un mode complet (pas fixe, graine, ordre fixé, tri stable, pas de rejet non ordonné), exigé pour le séquenceur et le rendu image par image. (DEC-201)
- **EX-13.** Les retours GPU→jeu (événements, sons, positions) ont une capacité réglable, une latence bornée, un ordre défini et un signalement des pertes.
- **EX-14.** Les événements entre émetteurs, vers le jeu et vers l'audio sont des messages typés, ordonnés, bornés et consommés sans rappel qui modifie l'état en cours ; ils existent aussi sur GPU.
- **EX-15.** Un cache de simulation compressé et cuit existe, rejouable à la vitesse de rendu, avec interpolation, rebasage et tolérance aux changements de qualité.
- **EX-16.** Les effets simples (âge seulement) se calculent en forme fermée sans état ; les effets complexes gardent un état ; le même modèle d'auteur couvre les deux, et l'état à l'image précédente se déduit sans stockage quand c'est possible.
- **EX-17.** Les lumières de particules sont reliées à l'éclairage commun avec un plafond de nombre et de rayon par défaut. (DEC-202 pour la grille)
- **EX-18.** L'ancien et le nouveau moteur ne coexistent pas : un seul moteur de particules livré.
- **EX-19.** Chaque action sur les effets est une commande ; événements et compteurs sont lisibles par commande (voir section 16).
- **EX-20.** Chaque réglage (budget, plafonds, seuils de tri et de culling, taille de lot, délais de réserve, fréquences de vérification, capacités de retour, plafond de pas) a un défaut et se règle ; aucun n'est figé.
- **EX-21.** La mémoire par particule est un objectif mesuré : attributs inutilisés retirés, demi-précision par défaut là où elle est sûre, mouvement déduit sans stockage de l'image précédente quand c'est possible, pas de copie pour le rendu.
- **EX-22.** Un gestionnaire d'événements ne coûte jamais événements × particules ; il agit sur la particule concernée ou en lot indexé.
- **EX-23.** Les plafonds de particules par émetteur sont connus et dits par plateforme (limites de tampon, nombre de composantes) et signalés quand ils sont atteints.
- **EX-24.** Décalques, composants et lumières de particules ne créent pas un objet de scène par particule ; ils passent par des rendeurs instanciés ou par la grille de lumières.
- **EX-25.** Un pas de temps long se rattrape par sous-pas bornés ; le temps perdu éventuel est signalé ; le comportement est le même sur processeur et sur GPU.
- **EX-26.** Les sons déclenchés par des particules ont un ordre défini (par identifiant stable) et un plafond réglable ; les pertes sont comptées.
- **EX-27.** Le calcul GPU est planifié dans le graphe de rendu avec ses dépendances (profondeur, champ de distance, rayons) déclarées par l'effet ; le nombre de points fixes ne limite pas l'ordre.
- **EX-28.** Un effet dont le PSO ou le shader manque a un délai maximal, une règle de repli (omettre ou simplifier) et un signalement.

### Questions

- **Q-1.** Quelle unité de parallélisme pour la simulation de particules sur processeur : l'effet, l'émetteur, une tranche de particules ? Comment charger équitablement des émetteurs très inégaux ?
- **Q-2.** Quelle frontière entre processeur et GPU ? **Tranchée** : la physique d'effets va sur GPU sans retour vers le processeur, avec repli visible (DEC-174) ; un répartiteur CPU/GPU déplace ce qui sait tourner des deux côtés selon la charge mesurée (DEC-173). Reste au design : le critère exact de bascule.
- **Q-3.** Quel langage de description des effets, compilé comment ? **Tranchée** : un seul langage, compilé vers le processeur et vers la carte, même résultat (DEC-297 (1)).
- **Q-4.** Comment calculer des bornes sûres pour un émetteur GPU sans relecture bloquante ?
- **Q-5.** Comment connaître le nombre vivant d'un émetteur GPU sans bloquer, et à quoi s'en sert-on (terminaison, événements, culling) ?
- **Q-6.** Comment trier la transparence entre particules de rendeurs et d'effets différents, à coût raisonnable ?
- **Q-7.** Quel contrat de collision unique, et quelle technique par défaut sur chaque plateforme ?
- **Q-8.** Quel budget et quelle dégradation ? **Tranchée** : budget en millisecondes sur processeur et sur carte, actif par défaut, dégradation progressive (DEC-297 (2)) ; quatre niveaux de détail d'effets par défaut, réglables (DEC-202). Reste au design : les valeurs de départ, mesurées.
- **Q-9.** Le calcul GPU des particules se fait-il dans le graphe de rendu avec barrières automatiques, ou à des points fixes ? Quelle latence pour le translucide ?
- **Q-10.** Quel déterminisme ? **Tranchée** : identique au bit près sur une même machine ; entre deux cartes, tolérance mesurée et bornée, avec un chemin sans atomiques ordonnés pour le film (DEC-201).
- **Q-11.** Quel format de cache de simulation (taille, compression, interpolation) et quel rôle en production (effets lourds cuits) ?
- **Q-12.** Quel éclairage pour les particules ? **Tranchée pour l'éclairage** : grille de lumières partagée (DEC-202). Reste : le plafond de nombre et de rayon des lumières de particules.
- **Q-13.** Comment l'effet est-il exporté vers un moteur plus limité (export web) : quelles fonctions disparaissent, quelles dégradations sont automatiques ?
- **Q-14.** Quelle place pour l'outil d'auteur ? **Tranchée** : modules plus graphe de valeurs (DEC-202). Reste au design : ce que voit la personne en direct.
- **Q-15.** Une réserve de composants est-elle utile quand les effets sont des données dans un monde d'entités ?
- **Q-16.** Quelle cible de mémoire par particule et quel format par défaut (précision, mouvement, identifiants) ?

## 15. Limites de cette spec

**Lu en profondeur :** structure et valeurs par défaut du système et de l'émetteur ; tick de l'instance, de l'émetteur (ordre complet) et de la simulation de système ; chemin GPU (ticks, étapes, comptes, arguments indirects, compactage) ; sélection des points d'exécution GPU ; machine virtuelle (jeu d'instructions, exécution par blocs) ; traducteur (une seule traduction, deux cibles) ; types d'effet, gestionnaire d'importance, budget global, mise à l'échelle et ses défauts ; réserve de composants ; tri CPU et GPU ; rendeurs (propriétés, cibles admises, défauts) ; collision (shaders et fonctions) ; émetteur sans état (shader, ordre des modules, résolution) ; cache de simulation (paramètres, stockage) ; canaux de données (types et défauts) ; interfaces d'audio et d'export ; règles de validation et outil de cuisson (listes) ; limites de tampons de la plateforme Metal.

**Valeurs par défaut avec origine.**

| Valeur | Défaut | Origine |
|--------|--------|---------|
| Niveau de qualité des effets | 3 sur 5 (Épique) ; chaque palier de qualité de la mise à l'échelle générale pose 0 à 4 | code ; configuration livrée (paliers) |
| Type d'effet du projet | aucun | code (réglage de projet vide) |
| Réaction de coupure d'un type d'effet | tuer et effacer | code |
| Fréquence de vérification | à la naissance | code |
| Distance, instances, visibilité, budget d'un type | éteints | code |
| Plafond de pas de jeu | 0,125 s, actif | code (réglage de projet) |
| Pas fixe, déterminisme, préchauffage | éteints ; pas fixe de 0,01667 s s'il est activé ; pas de préchauffage de 1/15 s | code |
| Budget global | éteint ; 2 ms jeu, 2 ms jeu + concurrent, 2 ms rendu ; historique 60 images ; descente 0,1/s ; plafond 2,0 | code |
| Lot de simulation de système | 4 instances ; mode « tout sauf le dernier » | code |
| Plafond de particules processeur | 1 000 000 par émetteur | code |
| Plafond de naissances GPU | 2 000 000 par image ; 8 groupes | code |
| Mode d'allocation | estimation automatique | code |
| Événements consommés par un gestionnaire | illimité (0) | code |
| Tri processeur → GPU | jamais ; culling processeur → GPU : toujours ; seuil radix processeur 400 | code |
| Tri GPU | auto : bitonique ≤ 131 072, radix au-dessus | code |
| Précision de tri ; latence translucide | basse ; image courante | code (réglage de projet) |
| Mode de tri d'un sprite ou d'un maillage | aucun | code |
| Mouvement précis | actif | code (réglage de projet) |
| Réserve de composants | active ; 180 s ; nettoyage 30 s | code |
| Canal de données : image précédente | gardée ; ordre non imposé ; groupe d'écriture final « fin de physique » | code |
| Sons par tick | 10 | code |
| Export GPU | 64 éléments ; 1000 au plus en mode proportionnel | code |
| Cache de simulation | interpolation éteinte ; rebasage actif | code |
| Appareil sans GPU particules | casque autonome : particules GPU éteintes | configuration livrée |

**Non lu ou illisible, chacun marqué :**

- Le détail et le coût de chaque module, entrée dynamique et fonction livrés : actifs binaires `[à vérifier : illisible sans l'éditeur ; seule la liste des familles est lue]`.
- Les modules de simulation du greffon de fluides (gaz 2D et 3D, eau peu profonde, FLIP, champ de hauteur, SDF implicites) : actifs binaires ; seules les noms d'énumérations et la grille 3D dense sont lus `[à vérifier : algorithmes, résolutions, coûts]`.
- La version d'introduction de l'émetteur sans état : aucune note de version dans le source `[à vérifier]`.
- L'éclairage et les ombres des surfaces translucides au-delà des deux cascades du volume de lumière : hors de cette spec, voir `renderer-shading-et-eclairage`.
- La réplication des effets : aucune propriété répliquée, aucun effet créé sur un serveur dédié ; le comportement des clients dépend du jeu (**lu : aucun mécanisme**).
- Le comportement du tri, des comptes et des traçages sur Metal au-delà des limites de tampons : aucun code propre à Metal lu dans le greffon `[à vérifier : essai]`.
- Les conversions depuis l'ancien moteur et les greffons voisins (rendu vers image, interface de rendu, géométrie virtualisée de l'app de référence) : hors périmètre, noms seulement.

Dépend d'autres specs : le rendu des éléments de particules et le tri (`renderer-scene-et-culling`, `renderer-shading-et-eclairage`, `ombres-ciel-et-image`), les collisions (`physique`), le son (`audio`), la boucle de frame et les tâches (`core-boucle-de-frame`, `core-taches-threads`), la préparation des assets (`assets-registre-et-cook`).

## 16. Actions et états pilotables

Les noms de variables de console et de commandes de l'app de référence ne sont pas repris ; seules les actions sont décrites.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Faire apparaître, activer, désactiver, réinitialiser un effet ; l'attacher à un objet | action | script, code | non | aucune commande console générale lue |
| Régler un paramètre utilisateur d'un effet | action | script, code, éditeur | non | pas par la console |
| Choisir la méthode de réserve à la création | réglage | script, code | non | aucune, libération automatique, manuelle |
| Activer ou désactiver la réserve ; vider la réserve | réglage, action | console | oui | |
| Activer ou désactiver les rendeurs par type | réglage de diagnostic | console | oui | sprites, maillages, rubans, lumières, décalques, volumes |
| Régler le nombre maximal de naissances GPU par image ; l'échelle du nombre de naissances | réglage | console, éditeur | partiel | l'échelle par émetteur est dans l'actif ; le runtime ne l'applique pas lui-même, les modules la lisent |
| Régler la taille et le mode de lot de simulation | réglage | console | oui | pas par système |
| Régler les seuils de tri, de culling et de passage sur GPU | réglage | console | oui | |
| Régler le budget (jeu, concurrent, rendu), l'historique, la descente | réglage | console | oui | éteint par défaut |
| Activer le suivi du budget | réglage | console | oui | double interrupteur (suivi et usage côté système) |
| Définir un type d'effet | réglage | éditeur (actif) | non | aucune commande équivalente : trou à ne pas reproduire |
| Choisir le niveau de qualité ; forcer un niveau | réglage | console, profil d'appareil | oui | |
| Lire l'état d'un effet (actif, endormi, nombre de particules, coût) | lecture | console, affichage tête haute, débogueur | partiel | débogueur externe |
| Capturer et rejouer un cache de simulation | action | éditeur, séquenceur, script | non | pas d'API unifiée |
| Choisir le mode de collision d'un module ; l'ordre des fournisseurs de traçage GPU | réglage | éditeur, configuration du projet | non | |
| Publier ou lire un canal de données | action | script, code | non | |
| Activer le déterminisme, un pas fixe, un plafond de pas, un préchauffage | réglage | éditeur (actif), réglage de projet (plafond) | non | |
| Abonnement aux événements de fin et de collision | événement | script, code | non | délégué, pas de flux externe |
| Valider un effet ; générer la base de performance | action | éditeur, ligne de commande | partiel | règles listées plus haut |
| Visualiser bornes, comptes, particules | lecture | console, éditeur | partiel | |
| Listes de refus par plateforme (GPU, interfaces, émetteurs, systèmes) | réglage | console | oui | |

Valeurs figées dans le code qui gênent : le nombre d'instances par lot (4, réglable par console mais pas par système) ; le nombre de groupes de naissance (8, en dur, GPU et sans état) ; les registres de 4 instances de la machine virtuelle ; le seuil de rejet de collision par la profondeur (500 unités, en dur dans le shader) ; les 12 plans de culling du tri GPU ; le nombre de cascades du volume de lumière translucide (2) ; le plafond de 8 groupes pour l'émetteur sans état ; le champ « 64 événements par image » du producteur (déclaré, jamais lu). Aucun n'est un réglage de projet.
