# Spec — Physique : le contrat entre le moteur et le système physique (vu à travers Chaos)

| | |
|---|---|
| **Chantier** | P5 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | PhysicsCore, Engine (couche physique, collisions, composants de mouvement), Chaos (cadre d'exécution, échange de données, interface du solveur de corps rigides), ChaosSolverEngine |
| **Design associé** | `docs/design/physique.md` |

## 1. Périmètre

Cette spec décrit ce que le reste du moteur attend d'un système physique : les objets exposés
(scène, corps, formes, matériaux, filtrage, contraintes), les requêtes de scène, le pas de
simulation et sa place dans la frame, l'échange de données entre le jeu et la simulation, les
événements, les threads et les verrous, l'usage des requêtes par les composants de mouvement, le
déterminisme et la resimulation, et les outils de visualisation. La physique d'Unreal est lue à
travers Chaos ; le moteur Rust, lui, branchera Jolt. L'algorithmique du solveur (détection de
collision, résolution des contraintes, îlots, arbres d'accélération) n'est pas spécifiée : seul le
contrat compte.

Renvois : la boucle de frame et les groupes de tick relèvent de `core-boucle-de-frame` ; le système
de tâches et les threads de `core-taches-threads` ; la réplication des objets de jeu de
la spec `reseau`. La réplication et la prédiction de la physique elle-même ne sont portées par
aucune spec (section 15). Les points de contact avec ces trois specs sont signalés au fil du
texte, sans être traités.

Hors lecture volontaire : destruction par fragments (Geometry Collection), tissus et déformables,
véhicules, cuisson des formes, animation physique, caractères ragdoll. Ils sont cités seulement
quand ils éclairent une interface.

## 2. Rôle du système

1. **Posséder** une scène physique par monde, avec son solveur, ses corps, ses contraintes et ses
   structures d'accélération spatiale.
2. **Accepter** les modifications du jeu (créer, détruire, déplacer, forcer, changer de type,
   changer de filtre) sans bloquer la simulation en cours.
3. **Simuler** les corps rigides à pas variable ou à pas fixe, avec sous-pas éventuels.
4. **Restituer** au jeu des poses, des vitesses et des états (éveillé, endormi), éventuellement
   interpolés pour le rendu.
5. **Répondre** à des requêtes spatiales (rayon, balayage, recouvrement) synchrones depuis le thread
   de jeu et des threads travailleurs, et en différé pour les appels de jeu non urgents.
6. **Notifier** : contacts, rupture de contraintes, sommeil et réveil, retrait d'objets.
7. **Filtrer** : décider quels couples de formes interagissent par la simulation et quels objets
   répondent à quelle requête.
8. **Permettre** au code de jeu de s'insérer dans le pas de simulation (avant intégration, avant
   résolution, modification de contacts) et de rejouer des pas passés pour la prédiction.
9. **Se laisser observer** : tracer, dessiner, pauser, avancer d'un pas.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Chaos | Système physique de référence | Une scène peut posséder plusieurs solveurs ; le solveur du monde est le principal |
| Solveur (solver) | Instance de simulation d'une scène | Possède la simulation, un tampon de résultats, une file d'entrées |
| Corps rigide statique / cinématique / dynamique | Trois types de corps | Cinématique : déplacé par le jeu ou par cible, pousse les dynamiques sans être poussé ; dynamique : simulé |
| Sommeil (sleeping) | État d'un dynamique au repos | Le solveur l'endort et le réveille ; le jeu peut forcer l'un ou l'autre |
| Proxy physique | Représentant d'un objet de jeu dans le solveur | Un par corps simple, plus des variantes pour fragments et unions |
| Particule côté jeu / côté physique | Deux copies d'un même corps | La copie jeu est lue et écrite par le thread de jeu ; la copie physique par la simulation |
| (pas de terme public) | paquet de modifications : ensemble des changements du jeu vers la simulation, daté | Un par pas de simulation |
| (pas de terme public) | paquet de résultats : ensemble des résultats de la simulation vers le jeu, daté | Une file à producteur et consommateur uniques |
| Canal de collision | Catégorie d'objet pour le filtrage | 64 canaux ; 50 laissés au jeu |
| Profil de collision | Préréglage nommé de réponses par canal | Bloquer, recouvrir, ignorer |
| Requête de scène (scene query) | Rayon, balayage de forme, recouvrement | Mono-résultat, multi-résultats, ou simple test booléen |
| Trace asynchrone | Requête différée, résultat à la frame suivante | Réservée au thread de jeu |
| Matériau physique | Frottement, restitution, densité, seuils de sommeil | Attaché aux formes, avec combinaison des valeurs de deux matériaux |
| Contrainte (constraint, joint) | Lien entre deux corps | Limites, moteurs (drives), seuils de rupture, plasticité |
| Callback de simulation | Code de jeu exécuté dans le pas | Pré-simulation, pré-intégration, pré-résolution, modification de contacts, etc. |
| Pas fixe asynchrone (Async Physics Tick) | Simulation à pas constant, indépendante de la frame de jeu | Désactivée par défaut, déclarée expérimentale |
| Rewind / resimulation | Retour en arrière puis rejeu avec entrées corrigées | Support de la prédiction côté client |
| Chaos Visual Debugger | Outil d'enregistrement et de relecture de la simulation | Trace par canaux de données activables |

## 4. Flux de bout en bout

### Flux A — une frame en pas variable (réglage par défaut)

1. **Début du tick du monde, thread de jeu.** Les résultats des requêtes asynchrones lancées à la
   frame précédente sont livrés à leurs rappels, dans l'ordre de soumission.
2. **Préparation, thread de jeu.** Le temps de la frame est borné : 1/30 s au maximum par défaut,
   ou, si les sous-pas sont activés, le produit du nombre de sous-pas maximal (6 par défaut) par le
   pas maximal de sous-pas (1/60 s par défaut). Un temps trop petit est ignoré (pas de simulation).
   La gravité du monde est transmise au solveur par la file des callbacks.
3. **Groupe de tick « démarrage de la physique », thread de jeu.** Les maillages animés dont les
   corps cinématiques doivent suivre le squelette sont mis à jour (boucle parallèle) ; la
   réplication physique tourne ; les abonnés de pré-tick sont prévenus. Le solveur reçoit alors le
   pas à exécuter : chaque corps modifié depuis la dernière frame est copié, en parallèle, de sa
   copie jeu vers un paquet de modifications (forces cumulées moyennées sur les pas externes,
   impulsions appliquées une fois). Les callbacks qui veulent produire leurs entrées au dernier
   moment sont appelés. Le paquet est daté et empilé.
4. **Tâches physiques, workers du système de tâches, priorité haute.** Une chaîne de tâches par
   solveur : application éventuelle d'un rewind ; application du paquet (création, destruction,
   propriétés, commandes à usage unique, enregistrement des callbacks) ; callbacks qui exigent le
   thread de jeu, programmés comme tâche nommée sur le thread de jeu pendant que la chaîne attend ;
   avance du solveur (sous-pas internes si le temps dépasse le pas maximal, jusqu'au nombre de
   sous-pas permis ; le temps non consommé est perdu) ; remplissage des événements ; copie des
   résultats des corps éveillés et modifiés dans un paquet de résultats, placé dans une file
   à producteur unique. Les boucles internes du solveur et la copie des résultats vont sur les
   workers par lots (au moins 50 corps par lot, au plus 100 workers).
5. **Pendant la physique, thread de jeu.** Le jeu continue sa frame. Les requêtes de scène lues
   ici voient l'état de la frame précédente (copie jeu non encore rafraîchie).
6. **Groupe de tick « fin de la physique », thread de jeu.** On attend la fin des tâches de cette
   frame (mode synchrone). Puis, scène verrouillée en écriture : la structure d'accélération
   externe est remplacée par la dernière copie du solveur ; chaque corps modifié est relu dans sa
   copie jeu (pose, vitesses, état), sauf si le jeu a écrit cette valeur plus récemment ; si le
   corps a bougé, il est replacé dans la structure d'accélération et son composant est mis en
   file pour déplacement ; joints cassés ou violés notifiés. Le verrou est relâché, puis les
   composants sont déplacés (ce qui déclenche leurs mises à jour de recouvrement) et les événements
   de réveil et de sommeil sont distribués. Le tampon d'événements est basculé et distribué : contacts
   agrégés par paire, notifications aux acteurs ; les matériaux de requête sont resynchronisés.
7. **Après la physique et fin de tick.** Le gameplay lit les nouvelles poses. À la fin du tick du
   monde, les requêtes asynchrones accumulées partent en lots sur des workers.

### Flux B — pas fixe asynchrone (option)

1. Le temps de frame, borné comme ci-dessus, s'ajoute à un accumulateur. Le nombre de pas est la
   partie entière du quotient de l'accumulateur par le pas fixe (1/30 s par défaut). Zéro pas est
   possible. Avec la borne par défaut (1/30 s) et un pas de 1/30 s, la simulation ne peut jamais
   rattraper plus d'un pas par frame : sous 30 images par seconde seulement le temps simulé prend du
   retard (au-dessus, la borne n'est jamais atteinte). Quand la prédiction physique est active avec la simulation asynchrone, cette borne est relevée au moins à la latence maximale supportée par la prédiction (et la borne minimale est annulée).
2. Pour chaque pas, un paquet daté est empilé. Les modifications du jeu sont partagées entre les
   pas d'une même frame ; les forces non nulles sont recopiées dans les paquets suivants, les
   impulsions seulement dans le premier.
3. Les tâches des pas successifs forment une chaîne : chaque pas attend le précédent.
4. Le thread de jeu n'attend pas les pas qu'il vient de lancer. Il attend par défaut ceux des frames
   passées. Deux autres politiques existent : attendre tout sauf le pas le plus récent ; ou ne rien
   attendre, auquel cas des pas peuvent être abandonnés au-delà de trois en retard.
5. À la fin de la physique, le jeu choisit un temps de lecture situé deux pas fixes avant le temps
   écoulé et interpole entre les deux derniers paquets de résultats qui encadrent ce temps :
   position et rotation interpolées, vitesses interpolées, état (éveillé, endormi) en marche
   d'escalier. Si aucun résultat futur n'existe, le dernier est conservé.
6. Les rappels qui doivent s'exécuter dans le pas, côté jeu (tick de composants ou d'acteurs « en
   physique asynchrone », commandes planifiées à un numéro de pas), tournent sur le thread de jeu
   que la simulation attend, c'est-à-dire que la chaîne est suspendue jusqu'à ce que ce thread
   traite la tâche.

### Flux C — une requête de scène

1. **Synchrone.** Le code de jeu (thread de jeu ou worker, y compris audio ou animation) appelle un
   rayon, un balayage ou un recouvrement avec un canal ou un ensemble de types d'objet, des
   réglages (ignorer acteurs ou composants, forme complexe ou simple, retour de matériau ou
   d'indice de face, ignorer blocages ou touches) et une forme.
2. Un verrou de lecture de la scène est pris pour la durée de la requête. L'accélérateur externe
   est interrogé ; chaque candidat passe un pré-filtre (canal, masque d'ignorance, drapeaux de
   formes, callbacks), le test fin, puis un post-filtre.
3. Les résultats, convertis en structures de jeu, sont rendus. Si le gestionnaire de requêtes
   détecte une durée excessive, il peut rejouer la requête pour la diagnostiquer.
4. **Asynchrone.** Un appel de jeu (thread de jeu seulement) range la requête dans le tampon de la
   frame courante et reçoit une poignée. À la fin du tick, le tampon part en lots sur un worker (ou
   s'exécute sur le thread de jeu si les workers sont désactivés). Les résultats sont lus par
   poignée ou livrés par rappel au début du tick suivant, sur le thread de jeu.
5. Une requête peut aussi lire les données de la simulation (côté physique) quand le code appelant
   est lui-même un callback de simulation : trois contextes existent (copie jeu interpolée ;
   données physiques avec retour vers les objets de jeu ; données physiques seules).

### Flux D — rien ne change

Les corps endormis ne sont pas copiés ; un corps qui ne change pas n'apparaît dans aucun paquet.
Mais la machinerie tourne : les paquets sont créés, la chaîne de tâches s'exécute, les compteurs
sont mis à jour. Côté solveur, un cycle de copie de la structure d'accélération vers la copie
externe est relancé à chaque pas de simulation dès que le précédent est terminé, sans test de
changement : la partie dynamique est recopiée en entier à chaque cycle ; la partie statique n'est
pas reconstruite si elle n'a pas changé, mais sa copie est refaite par tranches. Un monde au repos
garde donc un coût fixe par pas, sans lien direct avec le nombre de corps modifiés ; l'ampleur de
ce coût sur une scène réelle n'est pas mesurée.

### Flux E — rewind et resimulation (niveau interface)

1. Le jeu active la capture : l'historique conserve les paquets de modifications et les états des corps sur
   un nombre de pas égal à la latence maximale prise en charge (1 s par défaut) divisée par le pas
   fixe, soit 30 pas par défaut.
2. Après un pas, un callback de rewind peut demander un retour au pas N. Le solveur restaure les
   états enregistrés, rejoue les paquets de l'historique pas par pas, dans la tâche physique
   elle-même, puis termine. Seuls les corps désynchronisés sont recalculés ; les autres suivent
   l'historique. Une coalescence adaptative regroupe des pas si le budget de temps est dépassé.
3. Les résultats de resimulation arrivent côté jeu comme des résultats ordinaires ; l'écart entre
   la position affichée et la nouvelle est lissé sur une durée (0,3 s par défaut) ou repris
   brutalement selon deux seuils combinés. L'erreur est lissée tant qu'elle reste sous l'un ou
   l'autre : un plancher de distance (250 cm par défaut) **ou** une distance proportionnelle à la
   vitesse du corps (0,6 s multiplié par la vitesse, actif par défaut ; une valeur négative le
   désactive). Le recalage brutal n'a donc lieu que si l'erreur dépasse les deux ; 250 cm n'est que
   le plancher valable aux basses vitesses, et un corps rapide est lissé sur une distance bien plus
   grande. Le test de vitesse regarde la vitesse courante du corps et celles des deux résultats
   encadrants. Les seuils peuvent aussi être imposés corps par corps par un composant de réglages
   réseau de la physique. Origine des valeurs : code seulement (lissage 0,3 s, plancher 250 cm,
   facteur 0,6 s) ; aucune configuration livrée ne les surcharge.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Création et destruction de corps, ajout de formes, matériaux, filtres | Composants de scène, chargement de niveau | À la création et à la destruction des composants | Immédiat côté jeu ; effet physique au prochain paquet. Création asynchrone sur workers : expérimentale, désactivée |
| entrée | Pose forcée (téléportation) ou cible cinématique | Déplacement de composants | Chaque déplacement | Un cinématique simulé déplacé sans téléportation reçoit une cible : le solveur calcule sa vitesse pour pousser les dynamiques ; avec téléportation, la pose est écrasée et les vitesses annulées |
| entrée | Forces, couples, impulsions, vitesses, amortissements, masse, inertie, verrouillage d'axes | Gameplay, véhicules, composants de mouvement | À la demande | Forces et couples sont cumulés et moyennés sur les pas externes d'une frame ; impulsions appliquées une fois |
| entrée | Réveil, mise en sommeil, changement de type (statique, cinématique, dynamique) | Gameplay | À la demande | L'ordre du jeu prime sur un changement d'état décidé par la simulation dans le même intervalle |
| entrée | Contraintes : limites linéaires, cône, torsion ; moteurs ; seuils de rupture ; plasticité ; projection ; collision désactivée entre liés ; parent dominant | Composants de contrainte, ragdoll | À la création, puis réglages | Retour : contrainte cassée, violée, déformation plastique |
| entrée | Callbacks de simulation avec entrées typées | Gameplay avancé, réseau | Une entrée par pas | Les callbacks doivent être purs : mêmes entrées, mêmes effets ; sinon la resimulation diverge |
| entrée | Modification de contacts, de collisions de phase intermédiaire, de CCD | Gameplay avancé | Chaque pas, en simulation | Désactiver un contact, changer restitution, frottement, normale, masses et inerties inverses |
| entrée | Requêtes de scène | Gameplay, mouvement, caméra, IA, audio | Plusieurs centaines par frame possibles | Voir Flux C |
| entrée | Réglages du monde | Réglages de projet | Au chargement | Pas variable ou fixe, sous-pas, bornes de dt, itérations de solveur, gravité, marges, activation des événements |
| sortie | Pose, vitesse linéaire et angulaire, état de chaque corps modifié | Composants de scène, rendu, audio | Chaque frame (ou pas) | Seules ces cinq valeurs reviennent pour un corps simple |
| sortie | Événements de contact | Acteurs, composants, gameplay | Chaque frame, agrégés | Point, normale, impulsion cumulée, vitesses avant et après, masses, pénétration, matériaux, indicateur de sonde, indices de formes. Un drapeau par forme décide qui est notifié |
| sortie | Sommeil et réveil | Composants | Quand l'état change | Attachés au corps, distribués après le déplacement du composant |
| sortie | Rupture, retrait, effondrement, traînée | Destruction | Selon activation | Hors périmètre sauf pour la rupture de contrainte |
| sortie | Structure d'accélération spatiale externe | Requêtes | Recopiée à chaque cycle du solveur, même au repos (voir PHY-F7) | Interrogée sous verrou de lecture |
| sortie | Historique et états passés | Réseau | À la demande | Pour rewind ; bornes dictées par la latence |

## 6. Modèle d'exécution

**Threads.** Le thread de jeu (appelé « externe ») possède les copies de jeu des corps, l'accélérateur
externe et le tampon producteur. Les workers du système de tâches exécutent la chaîne physique à
priorité haute. Le thread dédié à la physique n'existe plus que de nom. Un mode mono-thread
exécute la chaîne à l'appel ; une option exécute l'avance du solveur sur le thread de jeu en
parallélisant seulement ses boucles internes.

**Propriété des données.** Chaque corps existe en deux exemplaires. Le thread de jeu lit et écrit
la copie jeu ; la simulation lit et écrit la sienne. Les deux ne se touchent jamais directement : la
copie jeu produit des modifications datées (par propriété : position, vitesses, dynamiques, masses,
cible cinématique, filtres et matériaux de forme, paramètres de contraintes) qui descendent par
les paquets de modifications ; la simulation produit des résultats qui remontent par les paquets de résultats. Une
horodatage par corps permet d'ignorer un résultat plus ancien que la dernière écriture du jeu.

**Points de synchronisation.**
- Verrou de scène externe, recourant à un verrou lecteurs-rédacteur récursif par solveur. Il
  protège la copie jeu, l'accélérateur externe et les matériaux de requête entre threads non
  physiques. Il ne protège pas la simulation, qui a ses propres données.
- Lecture : requêtes sur n'importe quel thread. Écriture : modifications d'un corps par le jeu,
  mises à jour de l'accélérateur, synchronisation de fin de frame (par défaut toute la récupération des résultats se fait
  sous verrou en écriture, un réglage permet de ne le garder que pour la mise à jour de
  l'accélérateur).
- Un verrou lecture ne peut pas être promu en verrou écriture. Les vérifications de ces
  hypothèses sont désactivées dans tous les profils de construction.
- Un verrou partagé sur les matériaux de simulation, pris en lecture par les requêtes et en
  écriture par la simulation quand elle change un matériau.
- Une file à producteur et consommateur uniques pour chaque sens de l'échange.
- Un verrou optionnel sur le gestionnaire d'échange et sur la table composant-vers-proxy, activé
  seulement avec la création de corps asynchrone.
- Attente de fin de frame : le groupe de tick de fin de physique attend les tâches de cette frame
  en mode synchrone, de la frame précédente en mode asynchrone par défaut.

**Ordre dans la frame.** Préparation, démarrage de la physique, jeu parallèle à la physique, fin
de la physique (attente puis synchronisation), post-physique, fin du tick (lancement des traces
asynchrones). Les mises à jour cinématiques des maillages animés se placent soit avant, soit après
la réplication physique, au choix d'un réglage.

**Parallélisme.** Copie des modifications vers le paquet, copie des résultats et boucles internes du
solveur vont en parallèle. La relecture des résultats côté jeu se fait sur un seul thread
(la source le marque comme travail restant). Les requêtes asynchrones se fondent sur un worker
par lot. L'évolution interne du solveur s'appuie sur le même système de tâches que le reste du
moteur, avec un plafond de workers et des seuils minimaux de lot.

## 7. Mémoire

- Deux copies par corps : une pour le jeu, une pour la simulation. Chaque copie porte les formes,
  matériaux, filtres et drapeaux ; la géométrie est partagée.
- Les paquets de modifications sont recyclés par un bassin ; leur contenu est un ensemble de tableaux par
  type de proxy et par propriété, avec index de bascule par corps. Ils sont conservés dans
  l'historique si le rewind est actif (donc jusqu'à 30 pas par défaut), avec les entrées des
  callbacks et les commandes.
- Les paquets de résultats sont aussi recyclés ; chacun contient une entrée par corps modifié, jamais plus.
- La structure d'accélération externe est dupliquée (interne, externe) ; la dernière copie
  disponible remplace l'ancienne à la fin de frame. Une file d'opérations en attente est rejouée
  pour ne pas perdre les ajouts et suppressions faits par le jeu entre deux copies.
- Les événements de contact sont accumulés dans un tampon à double exemplaire ; la répartition par
  proxy utilise des tables associatives allouées dans la frame ; l'agrégation côté jeu alloue un
  tableau de notifications et une table de paires par frame.
- Indirection : le chemin chaud suit un pointeur du composant vers le corps, du corps vers le
  proxy, du proxy vers la particule ; les requêtes retournent des pointeurs vers les objets de jeu.
- Les identifiants d'objets physiques sont des index recyclés ; leur libération est retardée aussi
  longtemps que les résultats asynchrones peuvent traîner, pour qu'ils ne désignent jamais un index
  déjà réutilisé par un autre corps.

## 8. Invariants

- **INV-1** Le thread de jeu ne touche jamais l'état interne de la simulation ; la simulation ne
  touche jamais la copie jeu.
- **INV-2** Toute modification passe par un paquet daté ; son effet apparaît au pas qui consomme le
  paquet, pas avant.
- **INV-3** Un résultat plus ancien que la dernière écriture du jeu pour la même valeur n'écrase pas
  cette écriture ; il l'écrase seulement quand la simulation a consommé l'écriture.
- **INV-4** Un corps détruit par le jeu est exclu des résultats futurs dès l'instant de la
  destruction ; l'objet physique reste vivant jusqu'à la sortie de l'historique.
- **INV-5** Pour tout couple de formes, le filtre de simulation est symétrique : il y a collision
  seulement si chaque forme bloque le canal de l'autre.
- **INV-6** Le filtre de requête est le plus faible des deux sens : blocage si les deux bloquent,
  recouvrement si l'un recouvre et l'autre bloque, sinon aucun résultat.
- **INV-7** Un corps statique ne bouge pas ; un cinématique ne réagit pas à la physique ; seul un
  dynamique éveillé est intégré.
- **INV-8** Les événements d'un pas ne sont distribués qu'après la synchronisation des poses du
  même pas.
- **INV-9** Pour un même solveur, une chaîne de tâches par pas est strictement ordonnée.
- **INV-10** Un callback de simulation reçoit pour chaque pas les entrées datées de ce pas ; sans
  entrée, il reçoit l'entrée par défaut.
- **INV-11** Les sous-pas d'une frame partagent les mêmes modifications du jeu ; la liste des
  suppressions et créations est appliquée avant eux.
- **INV-12** Une requête dont le verrou est pris ne voit jamais un état de corps à moitié mis à jour
  par la synchronisation de fin de frame.

## 9. Cas limites et pièges

- **CL-1 Temps perdu.** Si le temps de frame dépasse ce que les sous-pas peuvent absorber, ou s'il
  est inférieur au minimum, le solveur perd ce temps sans le reporter. La simulation paraît ralentie.
  Piège : le comportement dépend de la fréquence de rendu et des bornes.
- **CL-2 Forces moyennées.** Les forces cumulées en une frame sont moyennées sur le nombre de pas
  externes en supposant un dt externe stable. Si le dt varie, la force efficace n'est pas celle
  attendue.
- **CL-3 Cible cinématique répétée.** Plusieurs cibles dans le même pas : la dernière gagne et la
  vitesse n'est pas relue côté jeu. Piège : un cinématique déplacé deux fois dans la frame
  « téléporte » aux yeux des corps qu'il touche.
- **CL-4 Pose écrite pendant un pas asynchrone.** Un corps simulé dont la pose est écrite par le
  jeu pendant que la simulation avance : la pose du jeu gagne tant que la simulation n'a pas
  consommé l'écriture, avec une interpolation partielle depuis cette pose pour le pas qui
  l'a consommée. Piège : un saut visible si le jeu écrit à chaque frame.
- **CL-5 Événement sur objet détruit.** En mode asynchrone, un événement de contact peut déjà avoir
  été collecté quand le jeu détruit l'objet ; la purge ne passe qu'au pas suivant. Le gestionnaire
  doit vérifier que l'objet est marqué détruit. La documentation du code l'assume.
- **CL-6 Handle pendant.** Une requête qui trouve une entrée d'accélérateur dont l'identifiant ne
  correspond plus à son corps ignore l'entrée et alerte. Cas rares, mais qui indiquent un défaut
  d'ordre entre suppressions et copies d'accélérateur.
- **CL-7 Requête pendant la mise à jour.** Les requêtes lues pendant la physique voient l'état de
  la frame précédente ; celles lues après la synchronisation voient le nouvel état. Piège :
  le même code donne un résultat différent selon le groupe de tick.
- **CL-8 Deux scènes.** Verrouiller deux acteurs qui ne sont pas dans la même scène : le verrou est
  ignoré avec un avertissement. Le code continue sans protection.
- **CL-9 Recouvrements.** Les événements de recouvrement (déclencheurs) ne viennent pas du solveur :
  ils sont calculés par le jeu avec une requête de recouvrement à chaque déplacement de composant.
  Un déclencheur traversé par un corps rapide à l'intérieur d'une seule frame peut être manqué.
- **CL-10 Sommeil des non-dynamiques.** L'interface jeu répond « endormi » pour tout corps non
  dynamique, statique et cinématique compris ; la capacité de simuler est un stub qui répond oui.
- **CL-11 Matériaux de requête décalés.** Les matériaux de requête sont recopiés en fin de frame ;
  une modification de matériau en cours de frame n'est pas vue des requêtes avant la fin de frame.
- **CL-12 Rewind.** Les corps créés pendant la fenêtre rejouée ne peuvent pas être recréés ; les
  changements d'ajout de proxy sont retirés de l'historique à la destruction. La resimulation ne
  rejoue pas les callbacks exigeant le thread de jeu : cette fonctionnalité est dite non prise en
  charge.
- **CL-13 Fixe asynchrone sans rattrapage.** Voir Flux B : avec un pas de 1/30 s et la borne
  par défaut de 1/30 s, le simulateur ne rattrape pas son retard sous 30 images par seconde.
- **CL-14 Commandes de gameplay en physique asynchrone.** Une commande rangée pour un numéro de pas
  déjà passé s'exécute au pas courant ; la variante prévue pour être rejouée en resimulation est,
  dans cette version, désactivée dans le code.
- **CL-15 Balayage de départ.** La recherche des recouvrements initiaux est active par défaut :
  un balayage qui démarre en pénétration le signale ; le composant de mouvement doit alors gérer
  ce cas en repoussant le corps hors de la pénétration.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Copie des modifications vers le paquet de modifications (parallèle) | travail, allocation (bassin) | Chaque frame avec corps modifiés | Corps modifiés par le jeu |
| Récupération des résultats sous verrou en écriture, un corps à la fois | verrou, thread unique | Fin de la physique | Corps éveillés et modifiés |
| Mise à jour de l'accélérateur externe par corps déplacé | travail, verrou | Chaque corps qui bouge | Corps mobiles |
| Déplacement de composant puis mise à jour de recouvrement par corps simulé | indirection, requête | Chaque corps qui bouge | Corps mobiles, composants avec événements de recouvrement |
| Recopie de l'accélérateur interne vers l'externe | travail inutile | Chaque pas de simulation, même au repos (partie dynamique recopiée en entier, partie statique recopiée par tranches) | Taille de la scène, même au repos |
| Verrou de lecture par requête, conversion des résultats | verrou, allocation | Chaque requête | Nombre de requêtes |
| Mouvement de personnage : plusieurs balayages, sondes au sol, lignes, recouvrements par itération | requêtes synchrones, thread de jeu | Chaque personnage, chaque frame | Personnages × 8 itérations maximum |
| Traces asynchrones : lot en worker, rappels sur le thread de jeu au tick suivant | thread, allocation | Chaque frame avec traces | Traces émises |
| Attente de fin de physique | attente bloquante | Chaque frame | Charge de simulation |
| Callbacks exigeant le thread de jeu | attente croisée | Chaque pas avec ces callbacks | Nombre de callbacks |
| Événements de contact : filtre parallèle, agrégation par paire, allocations côté jeu | allocation | Chaque frame avec contacts notifiables | Contacts notifiables |
| Matériaux : recopie complète et verrou partagé | verrou, travail inutile | Chaque frame | Nombre de matériaux |
| Historique des paquets et états pour rewind | mémoire | Tant que le rewind est actif | Profondeur d'historique × corps modifiés |
| Tri des contraintes pour le déterminisme | travail | Rewind ou déterminisme demandé | Contraintes actives |
| Resimulation dans la tâche physique | travail, latence | Après chaque déviation détectée | Pas à rejouer × corps désynchronisés |
| Création de corps | travail synchrone, verrou | Chargement, apparition | Formes par corps |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `PHY-F1` | Pas variable par défaut, pas fixe en option expérimentale | Temps de frame borné à 1/30 s ; pas fixe asynchrone désactivé, étiqueté expérimental | Résultats dépendants de la fréquence de rendu, ralenti sous la borne, jeu et physique couplés | D3 | haute |
| `PHY-F2` | Retard d'interpolation de deux pas fixes | Temps de lecture placé deux pas en arrière du temps écoulé pour garantir un résultat futur | Tout corps simulé s'affiche avec 66 ms de retard à 30 Hz, ce qui s'additionne à la latence d'entrée | D15 | haute |
| `PHY-F3` | Callbacks de jeu qui suspendent la simulation | Un callback « gelé » est une tâche nommée sur le thread de jeu que la chaîne physique attend | La simulation est bloquée par ce thread ; couplage fort ; resimulation impossible pour ces callbacks | D2, D3 | moyenne |
| `PHY-F4` | Synchronisation de fin de frame monolithique | Récupération des résultats sous verrou en écriture, corps par corps, avec déplacement de composant et recouvrements | Le thread de jeu porte le coût de chaque corps mobile ; les requêtes d'autres threads sont bloquées | D2 | haute |
| `PHY-F5` | Verrou de scène unique et non vérifié | Un verrou lecteurs-rédacteur par solveur ; promotion impossible ; vérifications d'hypothèses désactivées partout | Courses silencieuses, inversions, attentes entre threads d'anim, d'audio et de jeu | D2 | moyenne |
| `PHY-F6` | Deux copies de chaque corps | Copie jeu et copie simulation marshalées par propriété et par pas | Mémoire doublée, coût proportionnel au nombre de modifications, complexité d'horodatage | hors liste | moyenne |
| `PHY-F7` | Accélérateur recopié à chaque cycle, même au repos | Le solveur relance un cycle de copie vers la structure externe à chaque pas de simulation dès que le précédent est fini, sans test de changement (suspendu pendant une resimulation) ; la partie dynamique est recopiée en entier à chaque cycle, la partie statique n'est reconstruite que si elle a changé mais est recopiée par tranches bornées en octets (100 000 par pas par défaut, valeur du code), forcée d'un seul coup quand la file de mises à jour dépasse 1 000 entrées ; en fin de frame, le jeu installe la dernière copie publiée sous verrou en écriture et rejoue une file d'opérations en attente | Travail constant par pas de simulation même quand rien ne bouge ; le motif de cette absence de test de changement n'est pas établi par la lecture ; l'ampleur du coût n'est pas mesurée | D16 | moyenne |
| `PHY-F8` | Requêtes de mouvement sur le thread de jeu | Boucle de mouvement à 8 itérations maximum, chacune avec balayage, sondes au sol, ligne, recouvrements, verrou et conversion de résultats | Le coût du personnage est sériel et croît avec le nombre de personnages ; pas d'accès par lot | D2 | haute |
| `PHY-F9` | Traces asynchrones tardives et limitées au thread de jeu | Émises seulement par le thread de jeu, exécutées à la fin du tick, rappels au début du suivant | Une frame de latence minimale ; aucune requête différée depuis un worker | D2 | moyenne |
| `PHY-F10` | Événements : course connue sur objets détruits et allocations par frame | Collecte côté simulation, nettoyage au pas suivant ; tables de paires et tableaux de notification réalloués | Notifications sur objets morts ; pression d'allocation avec beaucoup de contacts | D4 | moyenne |
| `PHY-F11` | Déclencheurs calculés par requêtes de jeu | Aucun volume de déclenchement dans le solveur ; recouvrement testé à chaque déplacement de composant | Déclencheurs manqués à grande vitesse ; coût de requête par composant | D2 | moyenne |
| `PHY-F12` | Déterminisme conditionnel et non garanti entre plateformes | Tri de contraintes activé seulement sur demande ou avec rewind ; aucune garantie inter-plateformes lue | La prédiction réseau repose sur un déterminisme non démontré | D12 | haute |
| `PHY-F13` | Rewind greffé après coup | Historique des paquets, états, entrées de callbacks, resimulation dans la tâche physique ; fonctions de resimulation partiellement désactivées | Latence ajoutée au pas qui resimule ; plusieurs chemins non pris en charge | D12 | haute |
| `PHY-F14` | Mode de blocage par défaut qui borne le pipelining | Attente des pas des frames passées ; mode sans attente qui abandonne des pas au-delà de trois | Simulation d'au plus une frame de décalage, ou perte de temps simulé | D3 | moyenne |
| `PHY-F15` | Matériaux dupliqués et verrou partagé simulation-requête | Copie complète chaque frame ; verrou que la simulation et les requêtes se disputent, que le code qualifie lui-même de palliatif | Attente possible du thread de jeu ; matériaux de requête en retard | D16 | basse |
| `PHY-F16` | Sémantique d'état floue | « Endormi » vrai pour les non-dynamiques ; capacité de simuler en stub | Code de jeu fondé sur des réponses fausses | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Tâche nommée sur le thread de jeu comme condition d'avancement de la simulation : héritage de
  l'époque où la physique tournait en tâche persistante et où le jeu faisait autorité.
- Verrou lecteur-rédacteur récursif sans promotion, accompagné de vérifications désactivées :
  contrainte d'architecture, sans garantie.
- Recopie de l'accélérateur à chaque cycle du solveur, même au repos : le code borne la copie statique en octets par pas mais la rend complète dès que la file de mises à jour est longue ; le motif de l'absence de test de changement n'est pas établi par la lecture.
- Recouvrements calculés par le gameplay à chaque mouvement : choix historique, pas une propriété
  du solveur.
- « Dormir » pour un statique, « peut simuler » toujours vrai.
- Résultat de requête qui renvoie des pointeurs vers des objets de jeu à durée de vie incertaine.
- Un mode de blocage par défaut dont l'un des deux autres modes abandonne du temps de simulation
  silencieusement.
- Collision, recouvrement et sonde exprimés par un champ à six valeurs mêlant requête et simulation :
  le design pourra séparer les concepts sans reprendre cette énumération.
- Hypothèse que le temps de frame est stable pour moyenner des forces.
- Le thread dédié à la physique, hors service, laisse subsister des modes et des réglages morts.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Séparation des deux copies et des paquets datés** : le jeu n'attend jamais la simulation pour
  écrire ; l'horodatage évite les écrasements incohérents.
- **Mise à jour par propriétés modifiées** : on ne copie que ce qui a changé ; un corps immobile ne
  coûte rien dans l'échange.
- **Résultats minimaux** : pose, vitesses, état ; le reste (événements, contraintes) suit ses canaux.
- **Interpolation des résultats pour le rendu**, avec alpha entre deux pas encadrant le temps de
  lecture, et lissage d'erreur après resimulation.
- **Filtrage riche et peu coûteux** : 64 canaux, masques de blocage et de recouvrement, masque
  d'ignorance de 8 bits, drapeaux de forme, profils nommés ; un test de masques à deux directions.
- **Type de collision en six valeurs** (aucune, requête seule, physique seule, les deux, sonde,
  requête et sonde) : l'idée de séparer requête et simulation par forme est utile.
- **Sonde** : contact reporté sans réaction physique.
- **Trois contextes de lecture pour une requête** : jeu interpolé, physique avec retour vers le
  jeu, physique seule.
- **Pré-filtre et post-filtre** de requête avec trois résultats : aucun, touche, bloque.
- **Callbacks de simulation purs et typés** avec options (avant intégration, avant résolution,
  modification de contacts, etc.) ; entrées créées côté jeu, libérées côté simulation.
- **Modification de contacts** : désactivation, restitution, frottement, normale, échelles de masse.
- **Commandes à usage unique** exécutées après l'application des modifications.
- **Cible cinématique** pour déplacer un corps en lui donnant une vitesse.
- **Historique borné par la latence** et resimulation par îlot désynchronisé seulement.
- **Pause, pas à pas et activation par solveur**, utiles pour l'éditeur et les tests.
- **Visualisation par canaux activables** et enregistrement relisible hors du jeu.
- **Verrou externe par solveur** : accès concurrent sûr des threads non physiques à la copie jeu.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** Le moteur doit pouvoir écrire dans la physique sans jamais attendre la simulation. Les
  modifications sont datées et appliquées à un pas précis.
- **EX-2** Les résultats consommés par le jeu doivent être horodatés et ne jamais écraser une écriture
  du jeu plus récente tant que la simulation ne l'a pas consommée.
- **EX-3** Le pas de simulation doit pouvoir être fixe, découplé de la frame de rendu (brief :
  T-CPU-6), avec interpolation pour le rendu.
- **EX-4** Un monde au repos doit coûter quasi rien (D16) : aucune copie de scène ni de matériaux
  sans changement.
- **EX-5** La physique doit utiliser le système de tâches du moteur (brief : Jolt branché sur
  l'ordonnanceur), pas son propre pool, et ne pas exiger que le thread de jeu traite des tâches
  pour avancer.
- **EX-6** Les requêtes de scène doivent être utilisables depuis tout thread qui a le droit de
  lire l'état physique, avec une garantie de cohérence : un état entier, avant ou après la
  synchronisation, jamais à moitié.
- **EX-7** Il doit exister une forme asynchrone et groupée de requêtes (lot) dont le résultat est
  consommable sans repasser par le thread de jeu.
- **EX-8** Le contrat de filtrage doit offrir au moins 64 canaux, un masque d'ignorance, des
  réponses bloquer, recouvrir, ignorer, des profils nommés et un pré-filtre et un post-filtre de
  requête.
- **EX-9** Les types de corps statique, cinématique, dynamique et leur sommeil doivent être
  distincts dans l'interface ; l'ordre du jeu doit primer sur l'état décidé par la simulation dans
  le même intervalle.
- **EX-10** Un cinématique déplacé sans téléportation doit pousser les dynamiques avec une vitesse
  cohérente ; avec téléportation, aucune vitesse ne doit être déduite.
- **EX-11** Les événements de contact doivent contenir au minimum : point, normale, impulsion,
  vitesses avant et après, masses, pénétration, matériaux, indicateur de sonde, identifiants de formes
  et de corps, et un drapeau par forme pour être notifié.
- **EX-12** Les événements ne doivent jamais référencer un objet déjà détruit sans l'indiquer.
- **EX-13** Les déclencheurs (volumes de recouvrement) doivent être détectés à l'intérieur de la
  simulation, pas par le gameplay à chaque mouvement, et ne doivent pas manquer un traversant rapide.
- **EX-14** Les callbacks de simulation doivent être purs et rejouables ; l'interface doit l'imposer
  (entrées explicites, sorties explicites).
- **EX-15** L'interface doit exposer un moyen de forcer le déterminisme et de le désactiver, avec
  son coût annoncé.
- **EX-16** Le rewind doit être possible avec un historique borné, par îlot désynchronisé, et
  l'interface de prédiction doit pouvoir être branchée par le réseau (manque signalé en section 15).
- **EX-17** Le moteur doit pouvoir mettre en pause un monde, avancer d'un pas et couper la simulation
  sans l'arrêter.
- **EX-18** Les créations et destructions de corps en masse (chargement de niveau) ne doivent pas
  bloquer la frame ; elles doivent être sérialisées sur le pas, pas sur le thread de jeu.
- **EX-19** Les poses de monde doivent supporter des coordonnées en double précision (D12) sans
  perte au passage dans la physique.
- **EX-20** Tout réglage, toute action et tout état listés en section 16 doivent être joignables par
  commande (règle n°3).

### Questions

- **Q-1** Le pas fixe est-il la seule voie, ou le design garde-t-il un pas variable borné pour
  l'éditeur et les outils ?
- **Q-2** Quel est le retard d'interpolation acceptable pour la latence d'entrée (D15) ? Faut-il une
  extrapolation à la place, ou un mélange selon l'importance du corps ?
- **Q-3** Faut-il une seule copie par corps, avec des tampons d'état, plutôt que deux copies, compte
  tenu de ce que Jolt expose ?
- **Q-4** Comment un verrou externe à lecteurs multiples cohabite-t-il avec une simulation qui avance
  sur plusieurs workers : par instantané versionné de la scène, par verrou, ou par copie à la
  demande ?
- **Q-5** Quelle est la politique de requête pour les composants de mouvement : sur le thread de
  jeu, par lot parallèle, ou dans un système ECS dédié, avec quels budgets par frame ?
- **Q-6** Qui possède l'accélérateur de requêtes : le moteur de collision de Jolt, une structure
  propre, ou les deux selon la fréquence de requête ?
- **Q-7** Où détecter les déclencheurs et comment les relier aux composants ECS sans repasser par
  une requête de jeu ?
- **Q-8** Quelle forme prennent les événements dans l'ECS : file d'événements par pas, composant
  éphémère, canal par abonnement ?
- **Q-9** Quelle garantie de déterminisme offre Jolt sur les trois plates-formes cibles et à quel
  coût ? Suffit-elle pour le rewind demandé par la prédiction côté client ?
- **Q-10** Comment la resimulation s'articule-t-elle avec l'ordonnanceur : dans la tâche physique,
  ou sur un thread dédié, pour ne pas bloquer le pas courant ?
- **Q-11** Le jeu écrit-il la pose d'un dynamique, et dans quelles conditions (téléportation,
  correction réseau, outil d'éditeur) ? Quelle sémantique donner à cet écrasement ?
- **Q-12** Quels événements de simulation doivent être garantis exactement une fois (contact entrant,
  sortant, sommeil) et lesquels peuvent être agrégés ?
- **Q-13** Comment exprimer la combinaison des matériaux (frottement, restitution) et le sommeil
  par matériau avec les capacités de Jolt ?
- **Q-14** Quelle hiérarchie de temps entre horloge de jeu, horloge physique, horloge de rendu, et
  comment la physique en rend compte quand elle est en pause ?

## 15. Limites de cette spec

- **Manque : réplication et prédiction de la physique.** Aucune spec ne porte ce sujet (la spec `reseau` le signale aussi comme manque). Ici, seules sont lues l'interface de rembobinage et de resimulation (flux E) et la relève de la borne de temps de frame à la latence maximale supportée. À lire avant le design de physique (P5) pour la resimulation (politique, seuils de déviation, correction visuelle) et avant le design de réseau (P9) pour la réplication (état envoyé, quantification, cache de réplication). `[à vérifier]`
- Le solveur lui-même n'est pas lu : contraintes, îlots, coloration, CCD, boucle de résolution,
  marges, géométrie de collision ; la structure d'accélération n'est lue que pour son cycle de copie (PHY-F7), pas pour sa construction ni ses requêtes internes. À lire dans la documentation de Jolt avant le design de physique (P5).
- La destruction par fragments, les tissus, les déformables, les véhicules, la suspension, les
  champs et l'animation physique sont seulement nommés ; à lire avant le design de physique (P5) pour ceux que le jeu livré utilise, et avant celui de l'animation (P6b) pour l'animation physique.
- La réplication physique, le cache de réplication, la quantification et les composants réseau de
  physique sont seulement relevés comme interfaces ; leur comportement n'est lu dans aucune spec (voir le manque ci-dessus), à lire avant le design de réseau (P9).
- La cuisson des formes et le format des données de collision relèvent des specs d'assets et de
  cuisson ; or **aucune** de ces specs ne décrit les données de collision cuites : ce manque n'est
  couvert ni ici ni dans les specs d'assets. À lire avant le design d'assets (P4) et avant celui de physique (P5).
- Hors de cette spec, à lire dans la documentation de Jolt avant le design : les formes
  disponibles, leurs capacités fixes (bornes de corps, de contraintes, de paires de contact), la
  détection continue contre l'effet tunnel, le système de couches et de filtres de collision, et le
  contrôleur de personnage de Jolt (avant le design de physique, P5).
- La structure des corps et des contraintes d'un squelette (poupée de chiffon, ragdoll) n'est
  décrite par aucune spec ; seule la simulation de corps est décrite ici. À lire avant le design de l'animation (P6b) et celui de physique (P5).
- Les garanties de déterminisme entre plates-formes de Chaos ne sont pas établies par la lecture
  `[à vérifier]` ; à trancher avant le design de physique (P5), car la resimulation en dépend.
- La sémantique exacte du sommeil (seuils, compteurs, propagation partielle d'îlot) n'est lue qu'à
  son interface externe ; à lire avant le design de physique (P5).
- Que le thread de jeu traite bien, pendant le groupe de tick « pendant la physique », les tâches
  nommées à priorité haute dont la simulation attend dépend de la planification du moteur ;
  la lecture établit la condition, pas la latence réelle `[à vérifier]` ; à observer avant le design de physique (P5).
- Un point reste ouvert : le comportement réel quand plusieurs solveurs sont présents dans un même
  monde (solveurs d'acteurs séparés) n'est lu que sur la création et l'ordre de mise à jour
  `[à vérifier]` ; à lire avant le design de physique (P5).
- Les valeurs par défaut citées (bornes, pas, sous-pas, retard d'interpolation, historique, seuils
  de lissage) sont des constats de lecture sur la version 5.8 ; les projets peuvent les modifier.
- Les canaux de pilotage par API distante et la sauvegarde d'état (section 16) n'ont pas été lus
  `[à vérifier]`.
- Aucune mesure n'a été faite : les coûts sont des mécanismes, pas des durées.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Inventaire de ce que UE permet de déclencher ou de lire
sur la physique. Spec voisine de référence côté UE : `docs/specs/pilotage-et-automatisation.md`.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou couper toute la simulation | réglage | console | oui | Coupe le tick de la scène physique |
| Mettre en pause tous les solveurs, reprendre, avancer d'un pas | action | éditeur (boutons de pause et de pas en session de jeu) ; acteur de solveur (cases à cocher de debug) | non | Aucun équivalent console lu pour le pas à pas d'exécution ; le pas à pas de solveur de debug est un réglage d'éditeur |
| Choisir pas variable ou fixe, pas fixe, sous-pas, bornes de dt, nombre de sous-pas | réglage | fichier de config de projet, éditeur | partiel | Lu au démarrage de la scène ; changement en cours de partie non supporté pour le mode asynchrone |
| Politique d'attente du thread de jeu (trois modes) | réglage | console | oui | |
| Multiplicateur du retard d'interpolation | réglage | console | oui | |
| Forcer l'arrêt de la physique asynchrone, ou son exécution sur le thread de jeu | réglage | console, ligne de commande | oui | |
| Nombre maximal de pas par frame en mode sans attente | réglage | console | oui | |
| Limiter la physique à un seul worker ou désactiver les boucles parallèles | réglage | console | oui | Utile pour déterminisme et débogage |
| Itérations de position, de vitesse, de projection | réglage | console (forçage), config de solveur | oui | |
| Forcer le déterminisme | réglage | console, config de projet | oui | Implicite avec rewind ou prédiction |
| Activer l'historique pour rewind, durée de latence prise en charge | réglage | config de projet | partiel | Pas de commande pour le changer en cours de partie |
| Seuils de resimulation (position, rotation, vitesses) | réglage | config de projet | partiel | |
| Paramètres de lissage d'erreur de resimulation | réglage | console | oui | |
| Demander une resimulation à partir d'un pas | action | code seulement (callback de rewind) | non | Une fonction de resimulation de N pas est désactivée dans le code |
| Gravité du monde | réglage | réglages du monde, éditeur, code | partiel | |
| Canaux de collision, profils, types de surface | réglage | éditeur (réglages du projet) | non | Aucun chemin console lu |
| Profil de collision d'un composant, réponses par canal, type de collision | action | éditeur, Blueprint, code | partiel | |
| Matériaux physiques : friction, restitution, densité, seuils de sommeil | réglage | éditeur (assets) | non | Pas de commande |
| Création, destruction, déplacement, téléportation d'un corps | action | Blueprint, code | partiel | Pas de commande générique par identifiant |
| Forces, impulsions, vitesses, masse, amortissement, verrouillage d'axes | action | Blueprint, code | partiel | |
| Mettre un corps en sommeil ou le réveiller | action | Blueprint, code | partiel | |
| Contraintes : création, limites, moteurs, rupture | action | éditeur, Blueprint, code | partiel | |
| Rupture, violation et déformation plastique de contrainte | événement | rappels de composant, Blueprint | partiel | |
| Requêtes de scène (rayon, balayage, recouvrement ; synchrones et asynchrones) | action | Blueprint, code ; outil de debug de collision en éditeur | partiel | Pas de commande console générale |
| Lecture : nombre de corps éveillés, liste des corps éveillés | lecture | console (commande de liste) | oui | Hors build final |
| Lecture : statistiques de l'arbre d'accélération (éléments sales, feuilles, profondeur) | lecture | console (commande de liste de requêtes) ; groupes de statistiques ; profileur à échantillons | oui | |
| Lecture : statistiques de solveur, compteurs, temps par phase | lecture | statistiques, enregistrement par canaux, profileur | oui | |
| Événements de contact | événement | Blueprint, abonnement de composant, code | partiel | |
| Événements de sommeil et de réveil | événement | rappels de composant, Blueprint | partiel | |
| Détection de requêtes lentes (relance et journal) | réglage et lecture | console | oui | Hors build final |
| Dessiner : formes, masse, densité, hiérarchie, collisions, îlots, état de sommeil, joints, suspension, arbre d'accélération, bornes, contacts | réglage | console (nombreux commutateurs) | oui | Rendu en jeu |
| Dessiner : échelle, épaisseur, longueurs, priorité, filtre simple, complexe, serveur, client | réglage | console | oui | |
| Enregistrer et relire la simulation (outil Chaos Visual Debugger) | action | commande console de canaux de données, fenêtre d'outil | partiel | La relecture est un outil d'éditeur |
| Capture d'analyse de collision | action | éditeur | non | |
| Callbacks de simulation et leurs options | action | code seulement | non | À rendre appelables sous forme de commandes de script |
| Commandes à usage unique et commandes planifiées par pas | action | code seulement | non | |
| Création de corps asynchrone sur workers | réglage | console (lecture seule, au démarrage) | oui | Expérimental |
| Budget de temps pour la création d'état physique asynchrone | réglage | console | oui | |
| Changer de solveur courant pour les nouveaux objets, activer ou couper la simulation d'un solveur d'acteur | action | éditeur, Blueprint | partiel | |
| Sauvegarde et rechargement de l'état de la scène | action | non lu | non | `[à vérifier]` |
| Accès par API distante aux réglages et propriétés de corps | action et lecture | non lu | non | `[à vérifier]` ; voir la spec de pilotage |

Trous à ne pas reproduire : le pas à pas, le réglage des canaux de collision et des matériaux, la
gestion des contraintes, la resimulation et les callbacks sont des gestes d'éditeur ou de code
seulement ; aucun inventaire machine des corps, formes, contraintes et paires de contact n'est
exposé par commande.
