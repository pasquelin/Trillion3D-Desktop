# Spec — Particules et effets (de l'émetteur à l'image)

| | |
|---|---|
| **Chantier** | P6b |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-05 |
| **Modules de l'app de référence parcourus** | greffon du système de particules de l'app de référence (système, émetteur, simulation de système, simulation GPU, gestion des comptes GPU, rendeurs de sprites, de maillages, de rubans, de lumières et de volumes, collisions, interfaces de données, canaux de données, cache de simulation, émetteurs sans état, type d'effet et mise à l'échelle), VectorVM, Engine (budget global des effets) ; Cascade seulement pour dire qu'il existe |
| **Design associé** | `docs/design/particules.md` |

## 1. Périmètre

Cette spec décrit comment l'app de référence fait vivre des particules : la structure d'un effet (système, émetteurs, modules), la simulation sur processeur et sur GPU, la naissance et la mort des particules, les événements entre émetteurs et vers le jeu, le rendu (sprites, maillages, rubans, lumières, volumes), le tri et la transparence, les collisions, la mise à l'échelle (budgets, niveaux de détail, culling), le cache et la réutilisation, et ce que voit la personne qui fabrique l'effet. Elle recense aussi ce qu'elle ne couvre pas.

Hors périmètre, couvert ailleurs : le rendu en général et la transparence (`renderer-scene-et-culling`, `renderer-shading-et-eclairage`, `ombres-ciel-et-image`), les éclairages et ombres que reçoivent les particules (`renderer-shading-et-eclairage`), la physique (`physique`), l'audio que déclenchent les particules (`audio`), le vent et la végétation (non lus ici). Non lus : l'ancien moteur de particules (Cascade, remplacé), la compilation des scripts (génération des shaders, caches), l'éclairage des particules translucides, les rubans en détail, les fluides et grilles en détail, le séquenceur, la réplication, l'éditeur au-delà de ce que les en-têtes disent. Chacun porte `[à vérifier]` en section 15.

## 2. Rôle du système

Le système de particules transforme un effet décrit par la personne qui le fabrique (feu, fumée, impacts, pluie, magie) en milliers de petits éléments animés, puis en pixels. Ses responsabilités :

1. Décrire un effet comme un système qui contient des émetteurs, chacun avec une pile de modules ordonnés (naissance, mise à jour, événements, rendu).
2. Décider combien de particules naissent à chaque image (taux, rafales, événements d'un autre émetteur) et leur donner des valeurs initiales.
3. Faire avancer les particules : sur processeur par un exécuteur de code compilé en instructions, ou sur GPU par des calculs.
4. Faire communiquer les émetteurs entre eux (événements de collision, de mort, lecture de particules d'un autre émetteur) et avec le jeu (paramètres, canaux de données, rappels, sons).
5. Déformer, éclairer et dessiner les particules par des rendeurs (sprites, maillages, rubans, lumières, décalques, volumes, composants).
6. Trier et réduire ce qui est dessiné (tri de transparence, culling par distance et par champ de vision).
7. Faire entrer l'effet dans un budget : limites d'instances, culling par distance, par visibilité et par budget global, niveaux de qualité par plateforme.
8. Réutiliser les instances (réserve de composants), geler et rejouer une simulation (cache de simulation).
9. Offrir à la personne qui fabrique : aperçu en direct, relevé de coût, débogueur, outil de cuisson de simulations, règles de validation.

Le reste du moteur en dépend : le rendu (lots de dessin, tri, lumière), la physique (collisions), l'audio (sons d'impact, d'ambiance), le jeu (effets déclenchés par événements), le séquenceur (effets rejoués à l'identique), l'éditeur (outil d'auteur).

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Le système de particules de l'app de référence | moteur de particules et d'effets de l'app de référence | Remplace l'ancien moteur Cascade |
| Un système du système de particules de l'app de référence | effet complet : un ou plusieurs émetteurs, des scripts de système, des paramètres exposés | Un asset ; ses instances vivent dans des composants |
| Un émetteur du système de particules de l'app de référence | générateur d'un type de particules avec sa pile de modules et ses rendeurs | Cible de simulation : processeur ou GPU, choisie par émetteur |
| Module, pile (stack) | fragment de logique ordonné qui lit et écrit des attributs de particule | Issu d'un graphe ; la pile a des étapes : naissance, mise à jour, événements |
| Script de système, d'émetteur, de particule | trois niveaux de code exécutés à la naissance et à chaque mise à jour | Le niveau « particule » tourne une fois par particule |
| Interface de données (Data Interface) | accès contrôlé à une ressource externe depuis les scripts : courbe, texture, grille, maillage, collision, audio, particules d'un autre émetteur | Plusieurs dizaines existent |
| Étape de simulation (Simulation Stage) | passe supplémentaire de calcul GPU par image, qui itère sur les particules ou sur une grille | Sert aux grilles de fluide et aux voisinages |
| Type d'effet (Effect Type) | profil partagé de mise à l'échelle : distance, nombre d'instances, visibilité, budget, réaction au dépassement | Un par catégorie d'effets |
| Niveau de qualité, ensemble de plateformes (Platform Set) | masque qui active ou règle un émetteur ou un rendeur selon la qualité et l'appareil | Utilisé aussi pour l'échelle du nombre de naissances |
| Budget global d'effets (FX Budget) | temps maximal par image alloué à l'ensemble des effets, utilisé pour réduire l'agressivité des réglages | Désactivé par défaut |
| Canal de données (canaux de données du système de particules de l'app de référence) | flux typé de données publiées par le jeu ou des effets et lues par des émetteurs | Sert aux rafales de jeu, aux positions de nombreux événements |
| Cache de simulation (Sim Cache) | enregistrement d'images de simulation, rejouable sans recalcul | Capturé par l'outil de cuisson, le séquenceur ou le script |
| Émetteur sans état (Stateless) | émetteur sans script : une chaîne fixe de modules ordonnés (naissance, forces, résolution des vitesses, mises à l'échelle), qui fournit les attributs courants et précédents de chaque particule | Notion neutre choisie ici ; nom interne, récent `[à vérifier : version d'introduction et mode de calcul]` |
| Rendeur de sprites, de maillages, de rubans, de lumières, de volumes, de décalques, de composants | manière de dessiner les particules d'un émetteur | Un émetteur peut en avoir plusieurs |
| Pool de composants | réserve de composants d'effet réutilisés | Évite de créer et détruire en cascade |
| Cascade | ancien moteur de particules | Remplacé ; un outil convertit |

## 4. Flux de bout en bout

### Flux A — un système avec un émetteur sur processeur (une explosion de débris)

1. **Création, thread de jeu.** Le jeu demande l'apparition de l'effet. Une instance de système est créée (ou prise dans la réserve de composants, qui est active par défaut) et rattachée à une simulation de système partagée par toutes les instances du même asset dans le même groupe de tick. Si des shaders ou des ressources ne sont pas prêts, l'activation peut être retardée selon l'importance des émetteurs (un émetteur « critique » bloque l'activation et le rendu du système jusqu'à sa prêt).
2. **Début de tick, thread de jeu.** Chaque instance copie ses paramètres (position, paramètres utilisateur) dans un jeu de données ; l'âge avance ; l'effet peut être retardé s'il dépend d'un autre composant ou d'une interface de données (le tick est ordonné après les composants qu'il lit, sauf si le comportement demandé est de l'ignorer ou de s'exécuter en premier ou en dernier).
3. **Scripts de système, worker.** La simulation de système exécute le script de naissance du système pour les nouvelles instances et celui de mise à jour pour toutes, en traitant ensemble les instances du même asset. Les instances sont regroupées par lots de quatre (valeur du code) pour être traitées par des tâches ; par défaut, toutes les tâches de lot sont lancées sauf le dernier lot, qui s'exécute dans la tâche principale.
4. **Émetteur, worker.** Chaque émetteur de l'instance, dans un ordre qui place d'abord ceux dont les événements sont lus par d'autres, calcule le nombre de naissances (taux, rafales, événements reçus), puis dimensionne son tableau de particules : le maximum entre une estimation (apprise des exécutions précédentes) et le nombre requis, borné par un plafond. Il exécute le script de naissance sur les seules nouvelles particules, puis le script de mise à jour sur toutes ; chaque particule écrit ses nouvelles valeurs, la mort est marquée par un état et les survivantes sont tassées. Les particules nées en cours d'image reçoivent un temps fractionnaire (interpolation de naissance) pour que le taux ne dépende pas du pas de l'image. Les événements générés (collision, mort, événements personnalisés) sont écrits dans des tableaux nommés, avec un plafond d'événements par image.
5. **Collision, worker.** Si un module de collision est présent, il émet des lancers de rayons contre la scène physique ; les résultats ne reviennent qu'à la frame suivante (double tampon) ; des événements « Collision » peuvent naître de la réponse.
6. **Finalisation, thread de jeu.** Une tâche de finalisation épinglée au thread de jeu termine chaque lot : bornes de l'effet recalculées (mode dynamique, processeur seulement), fin de vie des émetteurs, mise à jour de l'état d'exécution, préparation des données pour le rendu.
7. **Rendu, thread de rendu.** Pour chaque rendeur et chaque vue, les données des particules sont copiées dans des tampons dynamiques du rendu ; si un tri ou un culling par particule est demandé, les indices sont calculés (sur processeur par défaut) ; le lot est ajouté aux éléments de rendu. Sprites, maillages (instances), rubans (segments reliant des particules) ont chacun leur géométrie.
8. **Fin de vie.** Quand tous les émetteurs ont terminé et que les particules sont mortes, le système signale sa complétion ; le composant retourne à la réserve ou est détruit.

### Flux B — un émetteur GPU (un nuage de poussière de dizaines de milliers de particules)

1. **Thread de jeu.** L'émetteur calcule seulement le nombre de naissances et leurs paramètres d'interpolation, sans toucher aux particules. Ces informations (taux, rafales, événements, jusqu'à quelques groupes de naissance par image) et les paramètres du système sont empaquetés dans un « tick GPU » par instance. Le nombre de naissances par image est plafonné globalement (deux millions par défaut dans le code, réglable par émetteur).
2. **Envoi.** Les ticks sont remis, par lots de quatre instances, au gestionnaire de calcul GPU, qui les consomme sur le thread de rendu. S'ils s'accumulent sans être consommés (fenêtre sans focus), un nettoyage est prévu pour éviter un blocage au retour.
3. **Calcul GPU.** À un des deux points de l'image (au début de la vue, ou après le rendu opaque quand l'émetteur doit attendre ce rendu, par exemple pour lire des champs de distance `[à vérifier : liste exacte des conditions]`), le gestionnaire alloue les tampons de destination, ajuste le nombre de naissances au maximum permis, exécute le script de naissance puis de mise à jour, puis, si l'émetteur en a, les étapes de simulation supplémentaires (itérations sur particules ou sur une grille). Un tampon de comptes sur GPU garde le nombre de particules vivantes ; des arguments de dessin indirect sont produits sur GPU. Le processeur n'apprend les nombres que tardivement, par une relecture non bloquante.
4. **Tri et culling.** Si un tri est demandé, le gestionnaire de tri partagé produit les clés et trie sur GPU ; si un culling par particule est demandé, il tourne aussi sur GPU.
5. **Rendu.** Le rendeur dessine directement depuis les tampons, avec les arguments indirects. Pour un matériau translucide, il lit soit les données de l'image courante (si l'émetteur est calculé au début de la vue), soit celles de l'image précédente (si la simulation doit attendre l'opaque) : le choix est un réglage nommé « latence ».
6. **Retour au jeu.** Pour faire revenir des données (positions, événements, audio), des interfaces dédiées réservent un nombre fixe ou proportionnel d'éléments et relisent par lots avec retard.

### Flux C — rien ne change, hors champ, trop loin, trop nombreux

- **Hors champ ou trop loin.** La vérification de mise à l'échelle d'un type d'effet se fait à une fréquence choisie : seulement à la naissance, toutes les secondes, toutes les demi-secondes, tous les quarts de seconde, ou à chaque image. Quand l'effet échoue un test (distance, visibilité depuis trop longtemps, trop d'instances de son type ou de son système, budget global), il réagit selon une règle commune au type : s'éteindre en laissant mourir les particules, s'éteindre en les effaçant, dormir et se rallumer, ou se mettre en pause. Un effet possédé par le joueur local peut être exempté. Un « proxy » instancié peut remplacer les effets coupés : une seule simulation dessinée à leur place.
- **Instance immobile.** Une instance dont les particules sont mortes et qui n'émet plus se termine ; une instance vivante mais figée (par exemple un feu continu) est simulée et dessinée à chaque image sans détection de pose inchangée.
- **Rejeu d'une simulation figée.** Un cache de simulation peut remplacer la simulation : l'état enregistré est lu image par image, sans script ; l'interpolation entre deux images est optionnelle (désactivée par défaut).

### Flux D — un effet d'impact déclenché par le jeu, avec son et lumière

Le jeu publie un événement de rafale dans un canal de données ; un émetteur lit le canal et fait naître des étincelles aux positions reçues ; une interface audio lit les particules naissantes et joue un son par particule, jusqu'à un maximum de sons par image, les particules en trop étant écartées sans ordre stable ; un rendeur de lumière dessine une lumière par particule ou une seule pour l'émetteur. Le résultat dépend de l'ordre des groupes de tick : le canal peut être écrit dans un groupe donné et lu dans les suivants, ou lu avec une image de retard.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Paramètres utilisateur, position, échelle, couleurs, objets liés (maillage, spline) | Jeu, séquenceur | Chaque image ou sur changement | Lus par les scripts via des interfaces de données |
| entrée | Événement de naissance, activation, désactivation, réinitialisation, mise en pause | Jeu, scalabilité | Événementiel | L'activation est retardée si du travail asynchrone est en cours |
| entrée | Canaux de données | Jeu, autres effets | Par image | Ordre de lecture et d'écriture surveillé par groupe de tick |
| entrée | Scène physique, tampon de profondeur, champs de distance, lancer de rayons matériel | Physique, rendu | Chaque image | Selon le mode de collision |
| entrée | Squelette, maillage, spline, paysage, texture virtuelle | Animation, monde | Par image | Interfaces de données dédiées |
| sortie | Éléments de rendu (sprites, maillages, rubans, lumières, décalques, volumes) | Rendu | Chaque image visible | Lots par rendeur et par vue |
| sortie | Événements (collision, mort, personnalisés) vers d'autres émetteurs | Même système | Par image | Plafond par image, nombre consommé borné |
| sortie | Rappels de données de particules | Jeu | Par image, avec retard sur GPU | Réservation d'éléments fixe ou proportionnelle |
| sortie | Sons des particules | Audio | Par image | Maximum par image, rejet non déterministe |
| sortie | Bornes de l'effet | Culling | Chaque image | Dynamique (processeur), fixes ou programmées |
| sortie | Statistiques, comptes de particules, coûts par émetteur | Outils | Continu | Console, débogueur, panneau d'informations |

## 6. Modèle d'exécution

**Threads.** Le thread de jeu possède les composants, les instances de système, la finalisation, la mise à l'échelle et les canaux de données. Des tâches du système de tâches (workers) exécutent la simulation de système et les émetteurs sur processeur. Le thread de rendu possède les rendeurs, les tampons dynamiques, le gestionnaire de calcul GPU, les comptes et les arguments indirects. Le GPU exécute la simulation, le tri et le culling.

**Granularité.** L'unité de parallélisme sur processeur est le lot de quatre instances de système : les instances de même asset sont simulées ensemble pour les scripts de système, puis chacune lance ses émetteurs. Au sein d'un émetteur, l'exécuteur de code traite les particules par morceaux, quatre à la fois, et un lot regroupe quatre morceaux ; le runtime lu ne lance aucune tâche en son sein, donc un gros émetteur sur processeur s'exécute sur un seul thread `[à vérifier : l'appelant]`.

**Ordre dans la frame.** La tick de composant dépend du groupe qu'on choisit : après les composants que l'effet lit (par défaut), dans le groupe du composant, en premier ou en dernier. La finalisation est épinglée au thread de jeu. Les ticks GPU partent à la fin du travail de jeu, vers le thread de rendu, qui exécute les calculs soit avant l'image, soit après l'opaque.

**Réchauffement et pas de temps.** Par défaut, il n'y a ni réchauffement (durée nulle ; si on l'active, son pas par défaut est 1/15 s), ni pas fixe, ni plafond de pas : un effet qui commence après une longue image reçoit un grand pas. Le plafond de pas est optionnel. Un pas fixe et un déterminisme sont des réglages explicites, désactivés par défaut.

**Particules sur GPU.** Les particules vivent dans des tampons doubles ; le nombre vivant est sur GPU. Les émetteurs GPU ne peuvent pas lire sur le processeur l'état des particules sans relecture retardée. Plusieurs émetteurs d'un même système peuvent se lire mutuellement : une liste de dépendances explicite évite leur exécution simultanée.

## 7. Mémoire

- **Données de particules.** Tableaux par attribut (flottants, entiers, demi-flottants), double tampon courant et précédent ; les attributs jamais lus par les scripts peuvent être retirés (option « retrait » de la construction), et les valeurs peuvent être comprimées en demi-précision (option de système). Les particules sont tassées : l'index d'une particule change d'une image à l'autre ; un identifiant stable est une option payante.
- **Allocation.** Trois modes : estimation automatique à partir des exécutions précédentes, estimation manuelle, ou nombre fixe. Une préallocation minimale existe. Après plusieurs réallocations, un avertissement conseille de passer en manuel. Les tableaux sont alloués par tick quand la taille change `[à vérifier : stratégie exacte de réutilisation]`.
- **Par instance.** Chaque instance de système possède sa réserve de paramètres, ses jeux de données (système, émetteurs, événements) et ses contextes d'exécution ; un commentaire du code reconnaît que beaucoup de ces informations de disposition sont dupliquées par instance.
- **GPU.** Tampons de particules par émetteur, tampon de comptes partagé (avec indices alloués et libérés), pool de tampons d'arguments indirects (rétrécit après 150 images sans usage par défaut), listes d'indices libres pour les identifiants persistants, tampons de clés de tri.
- **Rendu.** Les données des particules sur processeur sont recopiées dans des tampons dynamiques par rendeur et par vue, chaque image.
- **Cache de simulation.** Les images enregistrées contiennent, selon la capture, tout ou une partie des attributs ; des caches d'interfaces de données et un rebasage des positions sont des options.
- **Réserve de composants.** Les composants libérés restent enregistrés (réglage par défaut) et sont détruits s'ils restent inutilisés au-delà d'un délai `[à vérifier : valeur du délai]`.

## 8. Invariants

- **INV-1.** Un émetteur est sur processeur ou sur GPU, pas les deux ; le choix est fait par émetteur et pèse sur toutes les fonctions disponibles (les bornes dynamiques, l'accès direct aux particules par le jeu et la collision par lancers de rayons contre la scène physique n'existent que sur processeur).
- **INV-2.** Les émetteurs d'un système s'exécutent dans un ordre où les producteurs d'événements précèdent les récepteurs ; la liste de dépendances explicite sert aux autres lectures.
- **INV-3.** Le nombre de particules d'un émetteur ne dépasse jamais son plafond ; les naissances excédentaires sont écartées silencieusement ou avec un avertissement.
- **INV-4.** La naissance d'une particule exécute le script de naissance ; selon le mode de naissance interpolée, elle exécute aussi la mise à jour sur son premier pas.
- **INV-5.** Le rendu d'un émetteur GPU lit, pour un matériau translucide, l'image courante ou l'image précédente selon le réglage ; jamais un état partiel.
- **INV-6.** Les événements d'un émetteur sont lus par les récepteurs après leur production dans la même image ; un récepteur ne consomme qu'un nombre borné d'événements.
- **INV-7.** Une instance qui s'éteint laisse les particules mourir ou les efface selon la réaction ; le nombre d'instances d'un type d'effet est suivi pour les plafonds.
- **INV-8.** Un cache de simulation rejoue des données ; il n'exécute pas les scripts.

## 9. Cas limites et pièges

- **CL-1. Bornes d'un émetteur GPU.** Le mode dynamique n'existe que sur processeur ; un émetteur GPU a des bornes fixes ou fournies par script. Des bornes trop petites font disparaître l'effet quand son centre sort du champ ; trop grandes elles empêchent le culling. Le piège est entièrement laissé à l'auteur.
- **CL-2. Comptes GPU en retard.** Le nombre de particules vivantes sur GPU n'est connu du processeur qu'avec du retard ; les naissances sont donc envoyées sans limite et ajustées côté rendu ; les totaux comptés par les scripts de jeu peuvent dépasser la réalité.
- **CL-3. Grande rafale.** Dépasser le plafond de naissances par image écarte les excédents ; les limites ne sont pas annoncées au jeu autrement que par un message de journal.
- **CL-4. Tri insuffisant.** Le tri se fait par rendeur et par vue ; deux effets qui se recouvrent se trient mal l'un par rapport à l'autre ; seules une priorité de tri et un décalage de distance au niveau du composant corrigent.
- **CL-5. Précision de tri.** Le tri GPU utilise par défaut une clé en demi-précision (réglage projet) : des particules proches se mélangent.
- **CL-6. Latence GPU pour le translucide.** Un émetteur qui lit le tampon de profondeur est calculé après l'opaque ; le matériau translucide doit alors lire l'image précédente (latence) ou l'image courante (le rendu attend) : un choix entre un retard visible et une dépendance.
- **CL-7. Collision sur GPU.** Le tampon de profondeur ne contient que ce que la caméra voit (hors champ ou caché, rien à heurter) `[à vérifier : comportement exact]` ; le champ de distance est une approximation grossière `[à vérifier]` ; les lancers de rayons sont latents d'une image et dépendent de la prise en charge matérielle ; les trois donnent des résultats différents.
- **CL-8. Collision sur processeur.** Les résultats d'un lancer de rayons arrivent à l'image suivante : une particule rapide a déjà traversé la surface.
- **CL-9. Événements perdus.** Un récepteur ne consomme qu'un nombre borné d'événements ; les autres sont ignorés.
- **CL-10. Sons par particule.** Dépasser le maximum par image jette les sons restants sans ordre stable ; un son joué une seule fois par particule survit à l'effet et ne peut plus être arrêté.
- **CL-11. Retour de données du GPU.** Les rappels GPU réservent un nombre fixe d'éléments (64 par défaut) ; au-delà, les écritures sont ignorées.
- **CL-12. Réinitialisation brutale.** Une nouvelle activation demandée pendant du travail asynchrone est repoussée jusqu'à la finalisation, pour ne pas bloquer le thread de jeu.
- **CL-13. Grandes coordonnées.** Les positions sont rebasées à l'activation pour tenir en flottant simple ; ce rebasage doit être coupé si une interface de données ou un rendeur personnalisé ne le gère pas.
- **CL-14. Déterminisme.** Désactivé par défaut ; activé, il fixe la graine des tirages au sort de l'émetteur ; il ne couvre ni les naissances par audio, ni les événements écartés, ni l'ordre d'exécution parallèle.
- **CL-15. Shaders manquants.** Un émetteur critique dont les shaders ne sont pas prêts bloque l'activation ou le rendu de tout le système ; un émetteur de faible importance est simplement omis `[à vérifier : durée d'attente maximale]`.
- **CL-16. Particules lumineuses.** Les lumières de particules qui touchent le translucide ou l'éclairage par échantillonnage de lumières coûtent plus cher à mesure que leur rayon augmente ; la documentation du code conseille d'en créer peu et de petites.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Tick de composant, paramètres, finalisation par instance | thread (jeu) | Chaque instance vivante, chaque image | Nombre d'instances |
| Tâches par lot de quatre instances (scripts de système, tick concurrent, finalisation) | thread, ordonnancement | Chaque instance, chaque image | Nombre d'instances ÷ 4 |
| Exécution des scripts de particules sur processeur | travail (interprétation par instruction, 4 instances par boucle) | Par particule vivante, par script | Particules × longueur du script |
| Allocation de tableaux de particules, tassement des mortes | allocation, travail inutile | Au redimensionnement et à chaque image | Particules, nombre de réallocations |
| Copie des données des particules du processeur vers le rendu | I/O, copie | Chaque rendeur, chaque vue, chaque image | Particules × rendeurs × vues |
| Tri sur processeur (introspectif en dessous de 400 instances, par radix au-dessus) | travail | Par vue, par rendeur trié, chaque image | Particules (n log n ou n) × vues |
| Simulation GPU : naissance, mise à jour, étapes supplémentaires | travail GPU | Chaque émetteur GPU, chaque image | Particules, itérations des étapes, taille des grilles |
| Tri GPU et culling GPU | travail GPU | Par rendeur, par vue | Particules |
| Génération des arguments indirects, mise à jour des comptes | travail GPU, synchronisation | Chaque image | Nombre d'émetteurs GPU et de rendeurs |
| Relecture des comptes GPU | I/O (non bloquante), retard | Chaque image avec émetteur GPU | Nombre d'émetteurs |
| Dessin des sprites, rubans, maillages en instances | travail GPU | Chaque rendeur, chaque vue | Particules (recouvrement de pixels pour les sprites) |
| Lumières de particules | travail GPU | Chaque lumière | Nombre de lumières × rayon |
| Collisions processeur (lancers de rayons contre la scène physique) | requêtes, thread | Par particule qui teste | Particules testant × complexité de la scène |
| Collisions GPU (profondeur, champ de distance, rayons) | travail GPU | Par particule qui teste | Particules testant |
| Mise à l'échelle : vérification de chaque instance à la fréquence choisie | travail (thread de jeu) | À chaque période de vérification | Nombre d'instances actives |
| Budget global : mesure du temps de jeu, de jeu concurrent et de rendu | travail | Chaque image, si activé | Nombre d'effets |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `PTC-F1` | L'unité de parallélisme sur processeur est l'instance de système, par lots de quatre ; un émetteur lourd s'exécute sur un fil, et la finalisation de chaque lot reste sur le thread de jeu | Tâches par lot fixe de quatre instances (le code reconnaît qu'un lot variable serait mieux) ; finalisation épinglée au thread de jeu ; pas de tâche interne à l'exécuteur de code | Un effet à beaucoup de particules sur processeur plafonne à un cœur ; le thread de jeu paie la finalisation de tous les effets | D2 | haute |
| `PTC-F2` | Les particules simulées sur processeur sont recopiées vers le rendu chaque image, par rendeur et par vue, et triées sur processeur par défaut ; le tri ne passe sur GPU que si un seuil explicite est réglé (désactivé par défaut) | Rendu piloté par le processeur : tampons dynamiques, indices triés et copiés par vue | Le coût de rendu d'un émetteur processeur croît avec le nombre de vues et de rendeurs ; une particule immobile coûte autant qu'une mobile | D7 · D16 | haute |
| `PTC-F3` | L'émetteur sur GPU n'expose son nombre de particules au processeur qu'avec retard ; les naissances sont envoyées sans limite et corrigées côté rendu ; les bornes dynamiques n'existent pas sur GPU | Comptes sur GPU, relecture non bloquante, bornes calculées sur processeur | Terminaison, événements et culling approximatifs ; l'auteur doit deviner des bornes fixes | hors liste | moyenne |
| `PTC-F4` | Le calcul GPU d'un émetteur se fait à l'un de deux points de l'image ; le matériau translucide lit l'image courante (le rendu attend) ou précédente (latence) | Calcul GPU planifié par le gestionnaire de calcul hors du graphe de rendu ; choix de latence par rendeur | Dépendance d'ordre ou retard d'une image visible dans un effet rapide | D3 · D8 | moyenne |
| `PTC-F5` | Les tableaux de particules sont dimensionnés par estimation apprise ; les réallocations se font à l'exécution et ne sont signalées qu'après plusieurs | Mode d'allocation « estimation automatique » par défaut | Pics de coût au démarrage des effets ; avertissement tardif | D4 | moyenne |
| `PTC-F6` | La mise à l'échelle dépend de la configuration du type d'effet ; le budget global est désactivé par défaut, ne mesure que du temps processeur (jeu, jeu concurrent, rendu) et n'a aucun budget GPU relevé ; les vérifications se font à une fréquence choisie (jusqu'à une seconde) | Réglages par type d'effet ; budget optionnel | Tant qu'aucun type d'effet n'est configuré et que le budget n'est pas activé, rien ne borne le coût `[à vérifier : valeurs par défaut du type d'effet]` ; le GPU, souvent le goulot, n'est pas surveillé | D16 | haute |
| `PTC-F7` | Le tri de transparence est local à un rendeur et à une vue ; pas de tri entre émetteurs ni entre effets | Un rendeur trie ses propres particules ; entre rendeurs, seuls une priorité et un décalage de distance du composant | Recouvrement d'effets (fumée devant des flammes d'un autre effet) mal ordonné ; correctifs manuels | hors liste | moyenne |
| `PTC-F8` | Trois chemins de collision sans contrat commun : lancers de rayons processeur à une image de retard, profondeur d'écran, champ de distance, rayons GPU latents | Une interface de données par technique, résultats et retards différents | Un même effet se comporte autrement selon la cible et la plateforme ; une particule peut traverser une paroi | hors liste | haute |
| `PTC-F9` | Deux modèles d'exécution pour le même graphe : instructions interprétées sur processeur, shaders de calcul sur GPU ; des comportements divergent (un indicateur de compatibilité conserve un ancien comportement des scripts GPU pour ne pas changer les contenus) | Un graphe visuel compilé deux fois par deux compilateurs | Résultats différents entre cibles ; correction de bogue repoussée pour préserver l'existant | D9 | moyenne |
| `PTC-F10` | Chaque émetteur GPU et chaque variante de rendeur compile ses shaders ; le système peut attendre leur disponibilité à l'activation | Compilation par émetteur, importance d'émetteur et préparation par type d'effet | Retard d'apparition ou effet manquant à la première apparition ; saccades de compilation | D6 | moyenne |
| `PTC-F11` | Déterminisme désactivé par défaut et partiel ; pas fixe optionnel ; sons par particule rejetés sans ordre stable | Un grand nombre de sources d'aléa et de parallélisme hors du contrôle de la graine | Impossible de rejouer à l'identique un effet sans cache de simulation ; film image par image fragile | hors liste | moyenne |
| `PTC-F12` | Trois moteurs de particules coexistent dans l'arbre lu : ancien (Cascade), scripté, sans état, avec modules différents | Refonte en cours | Chemins de code, outils et contenus multiples | hors liste | basse |
| `PTC-F13` | Les retours du GPU vers le jeu (rappels, sons) passent par des réservations fixes et des relectures retardées, et rejettent le surplus | Interfaces d'export à taille fixe | Données perdues sans erreur forte ; latence variable | D15 | basse |

## 12. Comportements discutables à ne pas reproduire

- **Deux compilateurs pour un même graphe** (instructions sur processeur, shaders sur GPU), avec des comportements qui divergent et un indicateur de compatibilité pour garder un ancien défaut.
- **Une instance de composant par effet** comme unité de planification, de réserve, de finalisation et de mise à l'échelle.
- **Les bornes décidées par l'auteur** pour les émetteurs GPU.
- **Le retour du nombre vivant par relecture retardée** comme seul moyen de savoir ce que l'émetteur GPU fait.
- **Un budget global désactivé par défaut**, qui ne regarde que le thread de jeu et le thread de rendu.
- **Les tris propres à chaque rendeur et à chaque vue**, sans ordre global de la transparence.
- **L'ordre d'exécution déduit des lectures** (producteurs avant récepteurs d'événements, liste de dépendances à la main pour le reste).
- **Les tirages au sort non déterministes par défaut.**
- **Les modules « sans état » comme troisième moteur** au lieu d'un seul moteur qui sait calculer en forme fermée quand c'est possible.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Un modèle de pile de modules** que la personne qui fabrique comprend : naissance, mise à jour, événements, rendu ; les mêmes modules servent sur processeur et sur GPU.
- **Les émetteurs GPU à grands nombres** : tampons doubles, comptes sur GPU, arguments de dessin indirects, tri et culling par particule sur GPU, étapes de simulation supplémentaires pour des grilles (fumée, fluides).
- **Les interfaces de données** : accès contrôlé aux textures, grilles, maillages squelettiques, splines, paysage, texture virtuelle, caméra, collisions et audio ; il n'y a pas de fuite d'objet de jeu dans la simulation.
- **Les événements entre émetteurs** (collision, mort, personnalisés) et les canaux de données qui relient le jeu et l'effet sans lien direct.
- **Les types d'effet** : un profil partagé de mise à l'échelle, avec cinq réactions au dépassement, un proxy instancié, une signifiance, des niveaux de qualité par plateforme, et un échelonnement du nombre de naissances par émetteur.
- **La réserve de composants** et les méthodes de libération (automatique pour les tirs, manuelle pour les persistants).
- **Les rendeurs spécialisés** : sprites avec géométrie de découpe pour réduire le recouvrement de pixels, couverture de pixels, rubans à formes et UV réglables, lumières de particules, volumes, décalques, composants.
- **Le cache de simulation et l'outil de cuisson** : enregistrer, rejouer, inspecter une simulation, pour le séquenceur et pour déboguer.
- **La validation à la création** : règles par type d'effet, base de performance, relevés de coût par émetteur, aperçu en direct, débogueur.
- **L'émetteur sans état** : une chaîne fixe de modules, sans script à interpréter ni état conservé d'une image à l'autre, sur processeur ou sur GPU `[à vérifier : calcul exact]`.
- **Le rebasage à l'activation** pour les grands mondes.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Un seul moteur de simulation, un seul langage de description des effets, compilé une fois vers deux cibles dont les résultats sont identiques à la précision près ; aucun comportement divergent conservé par compatibilité.
- **EX-2.** Les émetteurs d'un effet se simulent en lots parallèles sur des workers ; un gros émetteur se divise en tranches ; aucune tâche épinglée au thread de jeu par effet ; la finalisation n'est pas par instance sur le thread de jeu.
- **EX-3.** Les bornes d'un émetteur GPU sont fournies par une règle sûre par défaut (calculée sans relecture bloquante ou conservatrice prouvée) ; l'auteur n'a pas à les deviner.
- **EX-4.** Le nombre de particules vivantes est connu par des moyens qui ne bloquent jamais ; son retard est borné, mesuré et documenté.
- **EX-5.** Les particules simulées sur processeur ne sont pas recopiées chaque image si elles n'ont pas changé ; le rendu partage les tampons entre vues ; le tri passe sur GPU dès que le volume le justifie.
- **EX-6.** Un ordre global de la transparence des particules existe (tri entre rendeurs et effets, ou transparence sans ordre pour les cas qui le permettent), raccordé à la spec de l'image finale.
- **EX-7.** La collision a un contrat unique : mêmes entrées, mêmes événements, mêmes retards et même réponse, quelle que soit la technique (rayons, profondeur, champs de distance) ; le choix d'une technique dépend de la plateforme, jamais du comportement.
- **EX-8.** Un budget d'effets en millisecondes existe pour le processeur et pour le GPU, actif par défaut ; il dégrade graduellement (réduction du nombre de naissances, de la fréquence de simulation, du nombre de lumières) avant de couper.
- **EX-9.** Les effets hors champ ou immobiles ne coûtent presque rien ; un effet complètement figé ne simule ni ne copie rien.
- **EX-10.** La mise à l'échelle est décidée avec des critères de visibilité à jour, une fréquence de vérification courte et un moyen de ne pas démarrer ce qui sera coupé.
- **EX-11.** Zéro allocation dans les systèmes chauds de simulation et de rendu des particules ; les tableaux sont dimensionnés par une règle connue du design, sans apprentissage au premier tick, et vérifiés par un test.
- **EX-12.** Le déterminisme est un mode complet, activable (pas fixe, graine, ordre fixé, pas de rejet non ordonné), exigé pour le séquenceur et le rendu image par image.
- **EX-13.** Les retours de données du GPU vers le jeu (événements, sons, positions) ont une capacité réglable, une latence bornée et un signalement des pertes.
- **EX-14.** Les événements entre émetteurs, vers le jeu et vers l'audio sont des messages typés, ordonnés, bornés et consommés sans rappel qui modifie l'état en cours de simulation.
- **EX-15.** Un cache de simulation compressé et cuit existe, rejouable à la vitesse de rendu, avec interpolation et tolérant aux changements de qualité.
- **EX-16.** Les effets simples (âge seulement) se calculent en forme fermée sans état ; les effets complexes gardent un état ; le même modèle d'auteur couvre les deux.
- **EX-17.** Les lumières de particules sont reliées à l'éclairage commun avec un plafond de nombre et de rayon par défaut.
- **EX-18.** L'ancien et le nouveau moteur ne coexistent pas : un seul moteur de particules livré.
- **EX-19.** Chaque action sur les effets (activer, arrêter, régler un paramètre, forcer le niveau de qualité, vider la réserve, capturer un cache, lire le coût) est une commande ; les événements et les compteurs sont lisibles par commande (voir section 16).
- **EX-20.** Chaque réglage (budget, plafonds, seuils de tri, de culling, taille de lot, délais de réserve, fréquences de vérification, capacités de retour) a un défaut et se règle ; aucun n'est figé.

### Questions

- **Q-1.** Quelle unité de parallélisme pour la simulation de particules sur processeur : l'effet, l'émetteur, une tranche de particules ? Comment charger équitablement des émetteurs très inégaux ?
- **Q-2.** Quelle frontière entre processeur et GPU ? Quels effets restent sur processeur (collision de scène, lecture par le jeu) et lesquels passent sur GPU ? Un effet peut-il changer de côté selon sa taille ou sa distance ?
- **Q-3.** Quel langage de description des effets, compilé comment, sans interpréteur lent et sans second compilateur qui diverge ?
- **Q-4.** Comment calculer des bornes sûres pour un émetteur GPU sans relecture bloquante ?
- **Q-5.** Comment connaître le nombre vivant d'un émetteur GPU sans bloquer, et à quoi s'en sert-on (terminaison, événements, culling) ?
- **Q-6.** Comment trier la transparence entre particules de rendeurs et d'effets différents, à coût raisonnable ?
- **Q-7.** Quel contrat de collision unique, et quelle technique par défaut sur chaque plateforme ?
- **Q-8.** Quel budget (millisecondes processeur, millisecondes GPU, nombre de particules) et quelle règle de dégradation graduée ?
- **Q-9.** Le calcul GPU des particules se fait-il dans le graphe de rendu (barrières automatiques) ou à des points fixes ? Quelle latence pour le translucide ?
- **Q-10.** Comment garantir le déterminisme exigé par le séquenceur et le rendu image par image sans pénaliser le temps réel ?
- **Q-11.** Quel format de cache de simulation (taille, compression, interpolation) et quel rôle en production (effets lourds cuits) ?
- **Q-12.** Quel éclairage pour les particules (lumière commune, grille de lumière partagée, ombres) et quel plafond de lumières de particules ?
- **Q-13.** Comment l'effet est-il exporté vers un moteur plus limité (export web) : quelles fonctions disparaissent, quelles dégradations sont automatiques ?
- **Q-14.** Quelle place pour l'outil d'auteur : une pile de modules, un graphe, des gabarits ? Que voit la personne en direct (coût par émetteur, comptes, bornes) ?
- **Q-15.** Une réserve de composants est-elle utile quand les effets sont des données dans un monde d'entités ?

## 15. Limites de cette spec

Lu en profondeur : structure d'un système et d'un émetteur (réglages versionnés), tick de l'instance, de l'émetteur et de la simulation de système (naissance, allocation, lots, finalisation), chemin GPU (ticks, gestionnaire de calcul, comptes, arguments indirects, étapes de simulation), types de rendeurs (sprites, maillages, rubans, lumières, volumes : en-têtes de propriétés et tri), mise à l'échelle (type d'effet, budget global), réserve de composants, en-têtes du cache de simulation, des canaux de données, de la collision et de plusieurs interfaces de données, émetteurs sans état (liste des modules et ordre).

Valeurs par défaut avec origine : lots de quatre instances (code) ; plafond de naissances GPU par image, deux millions (code) ; budgets de 2 ms chacun pour le jeu, le jeu concurrent et le rendu (code), suivi désactivé (code) ; seuil de tri radix, 400 (code) ; seuil de déplacement du tri sur GPU, jamais ; seuil du culling GPU, toujours (code) ; déterminisme, pas fixe et plafond de pas : désactivés (code) ; pas de réchauffement, 1/15 s (code) ; réserve de composants activée (code) ; pool d'arguments indirects : rétrécissement après 150 images (code) ; réservation de 64 éléments pour l'export GPU (code) ; cible de simulation processeur et mode d'allocation « estimation automatique » (code). Aucune valeur de configuration livrée n'a été lue pour ce système `[à vérifier : configuration de base des niveaux de qualité et de la mise à l'échelle]`.

Non lu ou survolé, chacun marqué `[à vérifier]` :

- La compilation des scripts de particules (production des shaders de calcul et des instructions, caches de compilation, préparation à la première utilisation) `[à vérifier]`.
- Le jeu d'instructions de l'exécuteur et l'exécution de plusieurs lots en parallèle par l'appelant `[à vérifier]`.
- Le détail des modules fournis et de leur coût `[à vérifier]`.
- Les interfaces de données de grilles et de fluides (fumée, liquides) et le plugin des fluides `[à vérifier]`.
- L'éclairage des particules translucides (volumes de lumière translucide, ombres) `[à vérifier]`.
- La génération de géométrie des rubans et la tessellation `[à vérifier]`.
- Les rendeurs de volumes, de décalques et de composants (seulement leurs réglages) `[à vérifier]`.
- Le plafond d'événements par image (valeur par défaut) et leur ordre exact `[à vérifier]`.
- La mise à l'échelle : valeurs par défaut des fréquences et des distances (les fichiers de configuration n'ont pas été lus) `[à vérifier]`.
- La réplication des effets et les effets en réseau (aucun cas lu) `[à vérifier]`.
- Le détail du proxy de culling et de la signifiance `[à vérifier]`.
- Les outils d'auteur (éditeur de pile, débogueur, outil de cuisson, aperçu, relevés) : seuls les en-têtes sont lus `[à vérifier]`.
- Les conversions depuis Cascade et les plugins voisins (fluides, rendu vers image, interface de rendu, la géométrie virtualisée de l'app de référence) : noms seulement `[à vérifier]`.
- Le comportement sur Metal : aucune des fonctions GPU (tri, comptes, traces) n'a été suivie jusqu'à la couche de Metal `[à vérifier]`.

Dépend d'autres specs : le rendu des éléments de particules et le tri (`renderer-scene-et-culling`, `renderer-shading-et-eclairage`, `ombres-ciel-et-image`), les collisions (`physique`), le son (`audio`), la boucle de frame et les tâches (`core-boucle-de-frame`, `core-taches-threads`), la préparation des assets (`assets-registre-et-cook`).

## 16. Actions et états pilotables

Les noms de variables de console et de commandes de l'app de référence ne sont pas repris ; seules les actions sont décrites.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Faire apparaître, activer, désactiver, réinitialiser un effet ; l'attacher à un objet | action | script, code | non | Aucune commande console générale lue |
| Régler un paramètre utilisateur d'un effet (nombre, vecteur, couleur, objet) | action | script, code, éditeur | non | Ne passe pas par la console |
| Choisir la méthode de réserve à la création (aucune, libération automatique, manuelle) | réglage | script, code | non | |
| Activer ou désactiver la réserve de composants ; vider la réserve | réglage, action | console | oui | |
| Activer ou désactiver les rendeurs par type (sprites, maillages, rubans, lumières) | réglage de diagnostic | console | oui | Utile pour isoler un coût |
| Régler le nombre de naissances par image maximal ; l'échelle du nombre de naissances par qualité | réglage | console, éditeur | partiel | L'échelle par émetteur est dans l'asset |
| Régler la taille de lot de simulation de système, le mode de lot | réglage | console | oui | |
| Régler les seuils de tri et de culling par particule (déplacement sur GPU, tri radix) | réglage | console | oui | |
| Régler les budgets (jeu, concurrent, rendu), l'historique, le déclin | réglage | console | oui | Désactivé par défaut |
| Activer le suivi du budget global | réglage | console | oui | |
| Définir un type d'effet : distance, nombre d'instances, visibilité, budget, réaction, signifiance | réglage | éditeur (asset) | non | Aucune commande équivalente : trou à ne pas reproduire |
| Choisir le niveau de qualité d'un ensemble de plateformes | réglage | console, profil d'appareil | oui | |
| Lire l'état d'un effet (actif, endormi, en attente, nombre de particules, coût) | lecture | console, panneau de statistiques, débogueur | partiel | Le débogueur est externe |
| Capturer et rejouer un cache de simulation | action | éditeur (outil de cuisson), séquenceur, script | non | Pas d'API de commande unifiée |
| Choisir le mode de collision d'un module ; régler l'ordre des fournisseurs de traces GPU | réglage | éditeur, configuration du projet | non | |
| Publier ou lire un canal de données | action | script, code | non | |
| Activer le déterminisme, un pas fixe, un plafond de pas, un réchauffement d'un système | réglage | éditeur (asset) | non | |
| Ajouter les événements de fin, de collision | événement | script, code | non | Abonnement par délégué, pas de flux externe |
| Valider un effet (règles du type d'effet) ; générer la base de performance | action | éditeur, ligne de commande | partiel | |
| Visualiser les bornes, les comptes, les particules (débogage en vue) | lecture | console, éditeur | partiel | |

Valeurs figées dans le code qui gênent : le nombre d'instances par lot de simulation de système (quatre, réglable par console mais pas par système), le nombre de groupes de naissance GPU par image (borne en dur), le seuil de tri radix (réglable seulement par console), les nombres de morceaux par lot de l'exécuteur de code (quatre, en dur), les douze plans de culling d'un tri GPU (en dur dans les définitions partagées). Aucun d'eux n'est un réglage de projet.
