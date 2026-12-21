# Spec — Physique : le contrat entre le moteur et le système physique (vu à travers le moteur physique de l'app de référence)

| | |
|---|---|
| **Chantier** | P5 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 ; complétée le 2026-12-05 ; relue et complétée le 2026-12-18 (DEC-323) |
| **Modules de l'app de référence parcourus** | PhysicsCore, Engine (couche physique, collisions, composants de mouvement), le moteur physique de l'app de référence (cadre d'exécution, échange de données, interface du solveur de corps rigides), solveur du moteur physique ; en 2026-12-05 : asset physique d'un squelette, composant de mouvement de personnage et greffons de mouvement (Mover, Mover du moteur physique de l'app de référence), cuisson des données de collision, réplication et prédiction physiques, endormissement du solveur ; en 2026-12-18 : réglages du solveur, parallélisme par îlots, détection continue, configuration livrée, terrain (champ de hauteur), véhicules, destruction (collection de géométries), tissu (survol), contrôle à distance ; hors de l'app de référence : documentation publique et code source de Jolt Physics (licence MIT), version 5.6.1 en développement (après la version 5.6.0), telle qu'épinglée par le dépôt partagé de la physique |
| **Design associé** | `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec décrit ce que le reste du moteur attend d'un système physique : les objets exposés
(scène, corps, formes, matériaux, filtrage, contraintes), les requêtes de scène, le pas de
simulation et sa place dans la frame, l'échange de données entre le jeu et la simulation, les
événements, les threads et les verrous, l'usage des requêtes par les composants de mouvement, le
déterminisme et la resimulation, et les outils de visualisation. La physique de l'app de référence est lue à
travers le moteur physique de l'app de référence ; le moteur Rust, lui, branchera Jolt. L'algorithmique du solveur (détection de
collision, résolution des contraintes, îlots, arbres d'accélération) n'est pas spécifiée : seul le
contrat compte.

Renvois : la boucle de frame et les groupes de tick relèvent de `core-boucle-de-frame` ; le système
de tâches et les threads de `core-taches-threads` ; la réplication des objets de jeu de
la spec `reseau`. La réplication et la prédiction de la physique elle-même ne sont portées par
aucune spec (section 15). Les points de contact avec ces trois specs sont signalés au fil du
texte, sans être traités.

Hors lecture volontaire : destruction par fragments (Geometry Collection), tissus et déformables,
véhicules, animation physique. Ils sont cités seulement quand ils éclairent une interface.

Complétée le 2026-12-05 : la cuisson des données de collision, la structure physique d'un squelette
(poupée), le mouvement de personnage, la resimulation et la prédiction côté physique, la
sémantique du sommeil, et, hors de l'app de référence, ce que la documentation publique de Jolt promet (formes,
capacités, détection continue, couches et filtres, capteurs, déterminisme, retour arrière, grands
mondes, contrôleurs de personnage, poupée). Ces ajouts sont les flux F à J de la section 4. Ce qui
vient de Jolt est signalé comme tel : ce n'est pas une lecture du source de l'app de référence.

Relue le 2026-12-18 (DEC-323) : le source de Jolt (version 5.6.1 en développement, épinglée par le dépôt partagé de la physique, jamais modifiée) a été lu pour les plafonds, le sommeil, le balayage continu contre les capteurs, la sauvegarde d'état, les véhicules et les corps mous ; le source de l'app de référence pour la configuration livrée, les valeurs de sommeil, les réglages et le parallélisme du solveur, le thread de jeu et les tâches nommées, la création du monde et des solveurs, la cuisson à la volée, les terrains, le mouvement de personnage (vol, nage, maillage de navigation, réseau, greffon), la réplication physique, les véhicules, la destruction, le tissu et le contrôle à distance.

**Règle de lecture des valeurs par défaut.** Dans toute la spec, une valeur de l'app de référence « vient du code » : la configuration livrée avec le moteur ne fixe, pour la physique, que la gravité (−980 cm/s²), l'arrêt du mode 2D et la classe du solveur par défaut ; aucun fichier de profils de plateforme, d'échelle de qualité ou de variables de console livrés ne surcharge un réglage de simulation, de sommeil, de resimulation ou de mouvement. Un projet peut tout changer ; ce qu'un projet ne change pas est donc la valeur du code. Les valeurs du réseau de mouvement de personnage ont aussi une copie dans un fichier de configuration livré, identique au code.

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

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Le moteur physique de l'app de référence | Système physique de référence | Une scène peut posséder plusieurs solveurs ; le solveur du monde est le principal |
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
| Le débogueur visuel du moteur physique de l'app de référence | Outil d'enregistrement et de relecture de la simulation | Trace par canaux de données activables |
| Asset physique | Ensemble des corps, formes et liaisons d'un squelette, partagé par tous ses composants | Sert de poupée dans le monde ou de solveur dans le graphe d'animation |
| Poupée (ragdoll) | Squelette dont les os deviennent des corps reliés par des liaisons | Côté Jolt : une structure à part, avec sa pose et ses moteurs |
| Mouvement de personnage | Déplacement d'une capsule par balayages, avec modes (marche, chute, vol, nage) | Composant ancien, successeur expérimental (Mover) et variante physique (Mover du moteur physique de l'app de référence) |
| Prédiction physique | Le client simule en avance et se corrige quand l'état du serveur diverge | Désactivée par défaut, exige le pas fixe asynchrone |
| Couche d'objets (Jolt) | Catégorie d'un corps pour la simulation et les requêtes | Remplace, en plus pauvre (collide ou non), les canaux et profils de l'app de référence |
| Couche de phase large (Jolt) | Arbre d'accélération à part pour un groupe de couches d'objets | Peu nombreuses ; chacune coûte à entretenir |
| Capteur (Jolt) | Corps qui rapporte ses contacts sans les résoudre | Sert de déclencheur |
| Personnage virtuel (Jolt) | Contrôleur de personnage fait de requêtes, hors du monde simulé | Avance quand on l'appelle |
| Qualité de mouvement (Jolt) | Discrète (par défaut) ou balayage linéaire contre l'effet tunnel | Par corps |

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

### Flux F — ce que Jolt offre (documentation publique, hors source de l'app de référence)

Cette partie ne vient pas du source de l'app de référence : elle résume la documentation publique de Jolt Physics (licence MIT, lecture permise), c'est-à-dire la page d'architecture (rubriques sur les corps, les formes, les contraintes, la détection de collision, les contrôleurs de personnage, le pas de simulation, les conventions et limites, les grands mondes, le déterminisme, le retour arrière, plusieurs systèmes physiques, la gestion mémoire) et les en-têtes publics des réglages de physique, du système physique, du système de tâches, du personnage virtuel, de la poupée, des formes maillage et champ de hauteur, de l'enregistreur d'état et des identifiants de corps. La branche principale a été consultée le 2026-12-05. Le 2026-12-18, le code source de la bibliothèque, tel que le dépôt partagé de la physique l'épingle sans le modifier, a été lu pour vérifier les points douteux : c'est la version 5.6.1 en développement (après la version 5.6.0). Chaque puce dit d'où elle vient (page d'architecture, en-tête public, ou code source relu le 2026-12-18).

1. **Corps** (architecture, rubrique Bodies). Trois types : statique, dynamique (poussé par des forces), cinématique (déplacé par des vitesses seulement). Un statique n'a pas de données de mouvement, sauf demande à la création s'il doit devenir mobile un jour. Masse et inertie viennent de la forme et de la densité ; on peut imposer la masse seule, ou la masse et l'inertie (obligatoire pour une forme maillage), et mettre à l'échelle l'inertie. On peut retirer des degrés de liberté (un préréglage « plan 2D » existe ; n'en laisser aucun est invalide : il faut alors un statique). Frottement et restitution sont par corps ; le frottement de deux corps se combine par moyenne géométrique et la restitution par maximum, et la fonction de combinaison se remplace pour tout le système en recevant les deux corps et les sous-formes touchées, donc par matériau ou par zone. L'amortissement est une décroissance exponentielle simple, sans base physique.
2. **Formes** (architecture, rubrique Shapes). Sphère, boîte, capsule, capsule conique, cylindre (la moins stable, à éviter), cylindre conique, enveloppe convexe, triangle, plan infini, composé statique (arbre de formes, construit une fois), composé modifiable (liste, pour changer en cours de jeu), maillage de triangles (surtout statique), champ de hauteur (statique obligatoirement), forme vide. Trois décorateurs : mise à l'échelle, translation et rotation d'une forme fille, décalage du centre de masse. Un identifiant de sous-forme de 32 bits code le chemin jusqu'à la feuille (enfant d'un composé, triangle d'un maillage). Une forme se recentre sur son centre de masse à la création : les fonctions parlent en espace du centre de masse, ce qui piège les conversions. Les formes convexes portent un rayon d'arrondi (0,05 m par défaut, en-tête des réglages) : plus il est grand, plus c'est rapide et moins c'est fidèle. Un maillage peut être cinématique ou dynamique s'il ne touche aucun autre maillage ni champ de hauteur, mais c'est coûteux, sans intérieur défini, et il faut fournir masse et inertie. L'échelle d'une forme ne se change pas en place (par sécurité des requêtes concurrentes) ; toutes les échelles ne sont pas valides pour toutes les formes, et une fonction propose l'échelle valide la plus proche. On peut ajouter ses propres formes, au prix d'écrire les tests de collision contre toutes les autres formes.
3. **Capacités fixes** (en-tête du système physique et des réglages). L'initialisation fixe le nombre maximal de corps, le nombre de verrous de corps (puissance de deux de 1 à 64, ou détection automatique), le nombre maximal de paires de corps proches et le nombre maximal de contraintes de contact ; au-delà des deux derniers, les corps « tombent à travers le monde » (texte de l'en-tête) : ce sont des pertes silencieuses, pas des erreurs. L'identifiant de corps réserve 23 bits à l'index, soit au plus 8 388 608 corps, plus un numéro de séquence de 8 bits qui retarde la réutilisation d'un index. Les plafonds de paires et de contacts sont calculés à partir de la taille de leurs structures, et l'en-tête prévient qu'il faut en prendre de bien plus petits pour la mémoire. Le nombre de paires en vol vaut 16 384 par défaut, le nombre de tâches 2 048 et de barrières 8 au maximum. Code relu le 2026-12-18 : les plafonds de paires et de contacts acceptés à l'initialisation sont seulement bornés par la taille d'un mot machine divisée par la taille de leur structure (donc très hauts : la limite pratique est la mémoire, pas la bibliothèque) ; les contraintes sont dans un tableau extensible, sans plafond, et les capteurs sont des corps ordinaires sans plafond propre ; seuls les corps, les paires et les contacts ont un plafond fixé à l'initialisation. Les couches d'objets font 16 bits par défaut (choix à la compilation).
4. **Filtrage** (architecture, rubrique Collision Filtering). Chaque corps est dans une couche d'objets (16, 32 ou 64 bits, choix à la compilation de la bibliothèque, qui change aussi le format des données cuites). Un filtre de paires de couches dit si deux couches se heurtent (symétrique : le doc exige que A contre B égale B contre A) ; une correspondance couche d'objets vers couche de phase large place le corps dans un arbre ; un filtre dit quelles couches d'objets interrogent quels arbres. Chaque couche de phase large est un arbre quaternaire : peu de couches, parce que chacune coûte à interroger et à entretenir ; l'usage conseillé sépare statique, dynamique et débris. Deux implémentations toutes faites : une table de couches, et un couple groupe-masque (deux corps se heurtent si le groupe de chacun est dans le masque de l'autre). La chaîne de tests va de la couche de phase large, à la couche d'objets, au filtre de groupe (simulation seulement, par exemple pour désactiver les collisions entre os voisins d'une poupée), au filtre de corps (requêtes), au filtre de formes (simulation et requêtes, pour écarter une sous-forme d'un composé), puis à la possibilité de rejeter un contact dans l'écouteur, ce qui coûte cher parce que le travail est déjà fait. Il n'y a que deux réponses (se heurter ou non) : bloquer, recouvrir et ignorer, tels que l'app de référence les offre par canal, ne sont pas natifs ; le recouvrement passe par les capteurs. Un corps n'est que dans une couche : la double représentation (forme simple pour simuler, forme détaillée pour les tirs) se fait par deux corps, ou par un composé et des filtres de formes, avec une donnée utilisateur pour distinguer les formes.
5. **Détection continue** (architecture, rubrique Continuous Collision Detection ; en-têtes des réglages et de la qualité de mouvement). Deux qualités de mouvement par corps. Discrète (par défaut) : détection au début du pas, puis le corps avance selon sa vitesse, donc un petit corps rapide traverse un mur mince. Balayage linéaire : après le pas, la forme est balayée du départ à l'arrivée ; si elle touche, le corps s'arrête à la première collision, « le temps lui est volé » (il avance moins loin que prévu), il garde toujours le droit d'avancer d'une fraction de son rayon intérieur pour ne pas rester coincé (donc il peut quand même finir par traverser), le balayage part de l'orientation finale (un objet long et fin qui tourne vite peut encore passer à travers), et l'écouteur peut recevoir des contacts « ajoutés » qui n'auront pas lieu. Réglages par défaut du code : le balayage ne s'active que si le corps avance de plus de 75 % de son rayon intérieur par pas, et il peut pénétrer de 25 % de ce rayon ; la distance des contacts spéculatifs est de 2 cm. Code relu le 2026-12-18 : le balayage linéaire ne s'applique qu'aux corps dynamiques qui ne sont pas des capteurs (un cinématique ne peut pas être arrêté) ; le balayage continu **ignore les capteurs** (le code porte un « à faire » sur ce point), et un corps balayé n'est donc jamais arrêté ni signalé par un capteur qu'il traverse ; la tolérance de pénétration générale est de 2 cm, la distance de séparation maximale contre un capteur est nulle.
6. **Capteurs** (architecture, rubrique Sensors). Un capteur est un corps qui rapporte ses contacts avec les dynamiques et cinématiques sans qu'ils soient résolus : c'est le déclencheur. Le moins cher est un capteur statique, qui ne voit que les corps éveillés (le contact se perd quand le corps s'endort) ; un capteur cinématique ou dynamique actif voit aussi les endormis, à plus de coût. Un capteur n'a que la qualité de mouvement discrète. Pour qu'il voie aussi des statiques, il faut une option, déconseillée avec un grand capteur contre un terrain en maillage (nuée de contacts). On le désactive en le retirant ou en le plaçant dans une couche qui ne heurte rien. Code relu le 2026-12-18 : un capteur ne dort jamais ; il n'est jamais vu par le balayage continu, et ses contacts viennent de la détection discrète, faite aux positions de début de pas. **Un petit corps rapide peut donc traverser un capteur mince en un seul pas sans qu'aucun contact ne soit rapporté**, même en balayage linéaire. Un déclencheur fiable pour un corps rapide demande un test de balayage supplémentaire hors du solveur, ou un capteur épais.
7. **Sommeil** (architecture, rubrique Sleeping ; en-tête des réglages). Les corps dynamiques sont groupés en îlots (reliés par contact ou contrainte) ; à la fin du pas, un îlot entier dort s'il est au repos. Le repos se mesure sur trois points du corps (le centre de masse, et les points situés sur ses deux plus grands axes de boîte englobante). Code relu le 2026-12-18 : chaque point est enfermé dans une sphère qui grandit tant qu'il bouge ; si le rayon dépasse 3 cm/s × 0,5 s = 1,5 cm, le test repart de zéro ; le corps peut dormir quand ses trois points sont restés dans leur sphère pendant 0,5 s, et l'îlot dort quand tous ses corps le peuvent (valeurs par défaut du code : 0,5 s et 3 cm/s). Un capteur ne dort jamais. Un endormi détecte encore les corps éveillés qui le touchent et se réveille à leur contact ; retirer un corps du monde ne réveille pas ses voisins (un appel dédié existe pour réveiller dans une boîte) ; changer une vitesse directement sur le corps ne réveille pas, il faut passer par l'interface de corps. **À comparer avec le moteur physique de l'app de référence** (lu dans son code, relu le 2026-12-18) : la mesure n'est pas celle de Jolt. À chaque pas, le solveur calcule pour chaque corps une vitesse déduite de son déplacement réel (position finale moins position de départ, divisée par le pas), la lisse (mélange de 30 % de la mesure à chaque pas) et la compare au seuil ; les unités sont des cm/s et des rad/s, **pas** normalisées par la masse (les commentaires du code qui parlent de « masse unité » sont trompeurs). Un compteur sur 8 bits (au plus 127) compte les pas sous le seuil ; le corps (isolé) ou l'îlot dort quand le compteur dépasse le seuil du compteur, soit seuil + 1 pas ; un îlot dort quand tous ses corps sont sous leurs seuils, avec le plus long compteur des corps ; un corps réglé « ne dort jamais » ou à seuils nuls interdit le sommeil de son îlot. **Deux jeux de défauts coexistent et ne se ressemblent pas.** Quand le corps a un matériau physique (c'est presque toujours le cas : le matériau par défaut livré ne stocke que sa couleur de debug, donc ses valeurs sont celles du constructeur), les seuils viennent du matériau : 1 cm/s linéaire, 0,05 rad/s angulaire, 4 pas. Seulement sans matériau, ils viennent de valeurs du solveur : 0,001 cm/s, 0,0087 rad/s, 20 pas (mille fois plus stricts). Le seuil angulaire peut être réduit pour les grands objets (réglage éteint par défaut). Chaque corps porte aussi un multiplicateur de seuil. L'endormissement partiel (un corps immobile dort même relié à des corps qui bougent ; réveil à dix fois le seuil ; au moins 10 % de corps immobiles pour l'activer ; propagation de 30 % de la quantité de mouvement au réveil) est expérimental et éteint par défaut, au niveau du projet comme du solveur. Valeurs : code seulement ; la configuration livrée ne les change pas.
8. **Pas de simulation** (architecture, rubriques The Simulation Step et Detail). Un seul appel avance le monde de dt ; il se divise en pas de collision (par exemple deux à 60 Hz) ; la bibliothèque est dite stable à 60 Hz avec un seul pas de collision. Solveur à impulsions séquentielles avec démarrage à chaud : 10 itérations de vitesse et 2 de position par défaut (en-tête des réglages), la vitesse devant être au moins à 2 pour que le frottement agisse. Étapes : mise à jour de la phase large, écouteurs de pas, gravité, contraintes actives, îlots depuis les contraintes, recherche des collisions (avec un cache de paires qui évite de refaire la détection si l'orientation relative n'a pas changé), contraintes de vitesse, résolution par îlot (les grands îlots sont découpés en lots parallèles), intégration, collisions continues, nettoyage du cache et rappels de contact retiré, contraintes de position. La phase large est un arbre quaternaire ; les corps qui bougent élargissent les nœuds sans verrou, et un arbre serré est reconstruit en tâche de fond pendant le pas puis échangé avant sa fin, ce qui est possible parce qu'on ne peut ni ajouter ni retirer de corps pendant un pas.
9. **Accès concurrent** (architecture, rubriques Multithreaded et Single Threaded Access ; en-tête du système de tâches). Deux interfaces de corps : avec verrous (un tableau de verrous, les corps y sont répartis par hachage) et sans verrou. On désigne un corps par un identifiant, jamais un pointeur ; le verrouillage échoue proprement si le corps a disparu entre-temps ; pour plusieurs corps il faut le verrou multiple (ordre cohérent, sinon blocage). Pendant la mise à jour, tous les verrous de corps sont pris : aucune lecture ni écriture de corps ou de contrainte depuis l'extérieur ; les rappels de contact et d'activation se lisent seulement et sont appelés depuis plusieurs threads ; les écouteurs de pas peuvent lire et écrire corps et contraintes sans en ajouter ni en retirer. Le système de tâches est une interface à fournir par l'application (création de tâche avec dépendances, barrière, attente, concurrence maximale) : une implémentation à pool de threads est livrée en exemple ; l'attente d'une barrière peut exécuter des tâches en attendant. Un allocateur temporaire est aussi une interface à fournir.
10. **Requêtes** (architecture, rubriques Collision Detection et Narrow Phase). Phase large seule (boîtes), phase fine (algorithmes de distance convexe), rayon, forme posée, forme balayée, point contenu. La phase fine prend les formes sous verrou le temps d'en faire un instantané cohérent (forme comptée en références, pose, identifiant), puis travaille hors verrou ; pour une tâche très longue (génération de maillage de navigation), une fonction rassemble tous les instantanés d'une zone. Les rayons contre un maillage peuvent rater exactement une arête commune à deux triangles (arrondi) : la documentation conseille un petit balayage de sphère ou plusieurs rayons décalés. Les personnages virtuels ne sont pas vus par les requêtes du monde sauf avec un corps intérieur.
11. **Déterminisme** (architecture, rubriques Deterministic Simulation, Rolling Back a Simulation, Being Sloppy). Déterministe si les appels qui modifient le monde se font dans le même ordre et si le même code binaire tourne. Une option de compilation donne le déterminisme entre compilateurs, systèmes (dont macOS), architectures (x86, ARM, RISC-V, PowerPC, LoongArch), tailles de mot, pour environ 8 % de coût ; elle est vérifiée à chaque construction sur une liste de quatorze configurations dont macOS ARM 64 bits et WebAssembly, et la page admet que c'est moins testé que le reste. Limites : mêmes sources et mêmes définitions de compilation partout ; les requêtes de phase large ne sont pas déterministes (les boîtes sont élargies jusqu'à la prochaine maintenance) ; l'ordre des résultats des requêtes de phase fine et des rappels (contact, activation, écouteur de pas) varie parce qu'ils viennent de plusieurs threads ; la liste des corps actifs sort dans un ordre non déterministe ; l'application doit compiler en virgule flottante stricte, sans fusion multiplication-addition, avec un état de l'unité flottante identique et la même gestion des dénormaux, et ne pas utiliser les fonctions trigonométriques, de tri, de tas ou de hachage de la bibliothèque standard (leurs résultats varient d'une plate-forme à l'autre). Retour arrière : sauvegarder l'état à chaque frame (global, corps, contacts, contraintes au choix) puis le restaurer ; seul ce que la mise à jour modifie est enregistré (un changement de frottement ne l'est pas) ; ajouter ou retirer un corps entre la sauvegarde et la restauration casse la restauration ; les identifiants de corps doivent être identiques des deux côtés (création avec identifiant imposé, ou retrait puis rajout plutôt que destruction). L'application d'exemple de la bibliothèque propose un test qui enregistre l'état, refait le pas et compare. Un serveur et un client doivent aussi appeler la création dans le même ordre pour obtenir les mêmes identifiants. Des libertés sont permises si l'on sait ce que l'on fait (par exemple fixer la priorité de chaque contrainte rend leur ordre d'ajout indifférent). Code relu le 2026-12-18 : il n'y a aucun réglage d'exécution « déterministe » dans les réglages de la bibliothèque : le déterminisme entre plates-formes est un choix de compilation (qui exclut notamment la multiplication-addition fusionnée) ; l'enregistreur d'état a un mode de validation qui compare l'état courant à l'état attendu et trouve l'octet qui diverge (il exige un état complet, sans filtre), et le banc de la bibliothèque sait calculer un condensé de l'état final pour comparer deux machines.
12. **Grand monde** (architecture, rubriques Big Worlds et Space Simulations). Par défaut tout est en simple précision : correct jusqu'à environ 5 km de l'origine. Une option de compilation passe les positions en double (coût de 5 à 10 % selon la page ; une mesure naïve toute en double dépasse 2 fois) : les fonctions de requête prennent alors un décalage de base, les résultats sortent en simple précision relatifs à ce décalage, qu'il faut choisir près de l'endroit attendu. Même en double, la phase large reste en simple précision : à 10 000 km de l'origine sa résolution tombe à 1 m (plus de tests inutiles, pas de perte de qualité) ; les vitesses et les rotations restent en simple précision (une poupée qui va très vite fait des contraintes mal résolues). Pour l'espace, la page conseille plusieurs systèmes physiques, chacun près de son origine et à faible vitesse. Plusieurs systèmes coexistent s'ils ne partagent aucun corps ni contrainte ; seules les formes se partagent ; l'usine de types, le matériau par défaut, le rendu de debug, les fonctions de collision et les allocateurs sont communs.
13. **Contraintes** (architecture, rubrique Constraints). Fixe, distance, point, charnière, cône, glissière, rotule à limites de balancement et de torsion, six degrés de liberté, chemin sur courbe, engrenage, crémaillère, poulie ; des moteurs sur la plupart (arrêt, vitesse, position, position et vitesse ; raideur et amortissement, ou fréquence et amortissement ; limites de force et de couple, en newtons : trop bas, le moteur ne fait rien) ; pas de rupture native : après chaque pas, l'application lit l'impulsion appliquée et désactive la contrainte au-delà d'un seuil. Des corps mous (tissus, déformables) et des véhicules existent aussi. Code relu le 2026-12-18 : un véhicule est une contrainte qui est aussi un écouteur de pas (il faut l'enregistrer auprès du système), avec des contrôleurs de roues, de chenilles et de moto, des testeurs de collision par rayon ou par balayage, des barres anti-roulis, un différentiel, une boîte de vitesses et un moteur ; l'en-tête avertit que la caisse peut s'enfoncer sur des gravats légers (le solveur est itératif : une pièce légère prise entre deux pièces lourdes ne transmet pas assez de force), avec trois parades : plus d'itérations de vitesse (réglables pour le seul véhicule), des masses plus proches, des roues factices ; la roue peut sauter d'une image à l'autre quand le contact apparaît et disparaît, il faut lisser le rendu. Un corps mou se crée avec 5 itérations, un amortissement linéaire de 0,1, un frottement de 0,2, une restitution nulle, une pression nulle, et il peut dormir ; il a son propre écouteur de contacts.
14. **Unités et conventions** (architecture, rubrique Conventions and Limits). Mètres, radians, secondes, kilogrammes ; objets dynamiques de 0,1 à 10 m, vitesses de 0 à 500 m/s, gravité de 0 à 10 m/s² ; statiques de 0,1 à 2 000 m ; la précision des tolérances est réglée pour ces ordres de grandeur. L'axe vertical est Y par défaut mais se change par la gravité (et par la déclaration de l'axe haut des personnages et véhicules). L'app de référence compte en centimètres : toute frontière entre les deux impose une mise à l'échelle explicite.

### Flux G — squelette physique et poupée

**Du côté de l'app de référence (lu).** Un squelette animé reçoit un asset physique unique, partagé par tous ses composants, avec une possibilité de le remplacer par composant. Cet asset est une liste de corps (un par os, chacun portant ses formes primitives : sphère, boîte, capsule, capsule conique, enveloppe convexe, et des formes de champ de distance), une liste de liaisons entre deux os, et une table de paires de corps dont la collision est coupée. Une liaison porte son repère dans chaque corps (position, axe principal de torsion, axe secondaire), des limites linéaires, une limite de balancement en cône et une de torsion, des moteurs linéaire et angulaire, des seuils de rupture linéaire et angulaire, une plasticité (le but du moteur se déplace après une déformation), la désactivation des collisions entre les deux corps liés, un « parent dominant » (le parent ne subit pas le mouvement de l'enfant), une projection (correction semi-physique des écarts de liaison après la résolution, avec tolérance et dosage), une propagation de choc et un conditionnement des masses. L'asset contient aussi des profils nommés (profils de liaison, profils d'animation physique), des réglages de résolveur pour le mode « dans le graphe d'animation » (itérations de position, de vitesse, de projection, distance d'ignorance des collisions, vitesse maximale de dépénétration, pas fixe conseillé, solveur de liaison linéaire ou non linéaire, manifolds) qui sont sans effet quand l'asset sert de poupée dans le monde, une liste d'os qui comptent pour les limites englobantes, et un drapeau pour ne pas créer les corps sur un serveur dédié.

À la création, un corps naît pour chaque corps d'asset dont l'os existe dans le squelette ; il part non simulé (la simulation vient du type physique de l'os : suivre le propriétaire, cinématique, ou simulé), reçoit les mêmes nombres d'itérations que le composant, et seul le corps racine hérite des verrouillages d'axes du composant. Une liaison n'est créée que si ses deux corps sont valides ; les positions sont mises à l'échelle (la plus petite composante absolue de l'échelle du composant). Les corps sont regroupés dans un agrégat avant leur ajout à la scène. Une variable de console peut empêcher la création de tous les corps sauf la racine.

**Mélange avec l'animation.** Chaque corps a un poids de mélange physique de 0 à 1 ; on peut rendre simulés tous les corps, ou ceux sous un os ; un indicateur force l'usage des corps même cinématiques ; la mise à jour des os non simulés vers la physique se règle (tous sauf les simulés, ou aucun) ; un indicateur envoie la pose animée aux moteurs des liaisons pour que la poupée « suive » l'animation ; un composant d'animation physique pilote chaque corps par des forces de rappel (raideur d'orientation, de vitesse angulaire, de position et de vitesse linéaire, forces maximales, repère local ou monde, profils nommés, multiplicateur global) ; enfin le mode de mise à jour du transform du composant dit si la simulation le déplace ou si le composant reste maître (cinématique). Tout ce pilotage vit côté jeu et animation, pas dans le solveur.

**Valeurs lues le 2026-12-18 (code).** Liaison créée sans réglage : limites souples (raideur 50, amortissement 5, restitution 0, distance de contact 1), cône de balancement de 45° sur les deux axes, torsion de 45°, limite linéaire nulle ; projection **active** par défaut : tolérance linéaire 5 et angulaire 180°, dosage linéaire 1 et angulaire 0 ; propagation de choc éteinte (dosage 0,3 si on l'allume) ; conditionnement des masses actif ; solveur de liaison linéaire actif ; seuils de rupture 300 (linéaire) et 500 (angulaire) mais rupture **éteinte** tant que la liaison n'est pas déclarée cassable ; plasticité : seuils 0,1 (linéaire) et 10° (angulaire), éteinte par défaut ; collision entre les deux corps liés **non** désactivée par défaut (l'outil de génération la désactive, voir plus bas) ; transfert de contact nul ; parent dominant faux. La génération automatique d'un asset physique depuis un maillage (outil d'éditeur) part de : os plus courts que 20 ignorés, capsule par défaut, poids de sommet dominant, os enfants inclus, liaisons créées, collisions coupées entre corps liés, mouvement angulaire limité, 4 enveloppes convexes de 16 sommets au plus, champ de distance de résolution 8, treillis de résolution 8. Le composant d'animation physique a toutes ses raideurs et forces maximales à 0 par défaut (il ne pilote rien tant qu'un profil ne les règle pas), avec un multiplicateur global de 1. Un solveur d'animation à part existe pour le mode « dans le graphe d'animation » (flux G, constat d) : il n'a pas été relu en profondeur.

**Du côté de Jolt (documentation publique, en-tête de la poupée et page d'architecture).** Une poupée est un squelette plus, par os, un corps (réglages de création complets) et la contrainte qui le relie à son parent, plus une liste de contraintes supplémentaires entre deux corps quelconques. Des fonctions de préparation : stabiliser les contraintes ; donner aux contraintes proches des feuilles une priorité plus basse que celles de la racine ; désactiver les collisions entre parents et enfants (crée une table de groupe, donne à chaque corps un sous-groupe égal à l'index d'os, détecte aussi les collisions déjà présentes dans une pose donnée) ; l'identifiant de groupe doit être unique dans tout le système physique. À l'instance : créer (échoue, renvoie rien, si le système n'a plus de corps), ajouter et retirer du système, activer, tester l'activité, fixer le groupe, poser ou lire la pose (soit par pose de squelette, soit par matrices d'os en monde), réinitialiser le démarrage à chaud, fixer des vitesses globales. Deux manières de piloter vers une pose : par vitesses cinématiques (le pas suivant atteindra la pose) ou par moteurs de contraintes (position et vitesse cible). L'état binaire se sauvegarde, formes et filtres de groupe au choix.

**Constats.** (a) Les deux côtés ont la même forme : une liste de corps liés par os plus des liaisons avec moteurs, limites, désactivation des collisions entre voisins. (b) Jolt n'a pas de rupture, de plasticité, de projection ni de mélange pondéré natifs : ils se réécrivent au-dessus, ce que fait déjà le jeu côté de l'app de référence. (c) La table de paires sans collision de l'app de référence et le filtre de groupe de Jolt sont deux réponses au même besoin. (d) Le mode « solveur dans le graphe d'animation » de l'app de référence est un second solveur, indépendant du monde, avec ses propres itérations.

### Flux H — mouvement de personnage

**Du côté de l'app de référence, composant de mouvement ancien (lu).** Le personnage est une capsule déplacée par balayages, pas un corps simulé. Il y a plusieurs modes (marche, chute, vol, nage, marche sur maillage de navigation, mode personnalisé). À chaque frame le composant (sur le thread de jeu ; un mode asynchrone, en deux temps avant et après la physique, existe mais le code le dit « pas entièrement développé » et en décourage l'usage, il est éteint par défaut) découpe le temps en pas d'au plus 0,05 s, avec au plus 8 itérations. En marche, une itération : recalculer la vitesse à partir de l'accélération, du frottement au sol (8) et du freinage (accélération maximale 2 048, vitesse maximale 600, en cm), y mêler le mouvement d'animation s'il y en a ; balayer la capsule le long du sol ; en cas de blocage, glisser le long de la surface ; en cas de marche à franchir (hauteur maximale 45 cm), essayer de monter, avancer, redescendre ; retrouver le sol (un balayage vers le bas plus une ligne, avec rejet des contacts sur le bord de la capsule, et une distance de plancher tolérée entre 1,9 et 2,4 cm) ; si le sol n'est pas praticable (angle : la normale doit avoir une composante verticale d'au moins 0,71, soit environ 44,8 degrés), tomber ou chercher un déplacement de longe de rebord ; recaler la hauteur ; dériver la vitesse du déplacement réellement obtenu ; s'arrêter si rien n'a bougé. Il gère la dépénétration : le déplacement de sortie est plafonné par un maximum qui dépend de ce qui est touché et du rôle du personnage (relu dans le code le 2026-12-18) : contre la géométrie, 500 cm pour le personnage qui fait autorité ou qui est contrôlé, 100 cm pour une copie simulée ; contre un autre pion, 100 cm pour le premier, 2 cm pour une copie simulée (un texte d'aide de l'en-tête répète la même phrase pour deux réglages, mais le code est sans ambiguïté). Il gère aussi les plates-formes mobiles (base, vitesse transmise), le saut, l'eau, la force de poussée sur les corps simulés (coefficients proportionnels à la vitesse, 750 000 par défaut), la force du toucher et le poids sur le corps sous les pieds. Valeurs : code seulement.

**Réseau du composant ancien (lu, relu le 2026-12-18).** Le client propriétaire simule tout de suite et envoie ses mouvements (entrées plus état) ; le serveur rejoue chaque mouvement, compare l'état, et répond par un accusé (au plus un par 0,1 s) ou par une correction (au plus une par 0,1 s, 0,05 s si l'écart dépasse 15 cm). Le serveur corrige quand l'erreur de position dépasse 3 cm² de distance au carré (soit environ 1,7 cm). L'envoi est limité : au moins 0,0166 s entre deux mouvements envoyés (0,0222 s quand la bande est étroite ou que plus de 10 joueurs sont présents) ; au-dessus de ce rythme, les mouvements d'images successives sont fusionnés en un seul, sauf les mouvements dits importants (changement de drapeaux, de mode, d'accélération notable). Un mouvement dure au plus 0,125 s. Les copies simulées lissent leur position sur 0,1 s et leur rotation sur 0,05 s (exponentielle, 0,04 et 0,033 s sur un serveur d'écoute), avec une distance d'écart maximale de 256 cm en cours de lissage et sans lissage au-delà de 384 cm. Le temps de chaque mouvement vient du temps de frame du client (plafonné à 0,125 s) : le modèle lie le mouvement au taux de frame du client, tout en bornant la fréquence des messages à environ 60 par seconde. Les valeurs viennent du code ; une copie identique existe dans un fichier de configuration livré. La fusion détaillée des mouvements n'a pas été relue ligne à ligne.

**Autres modes du composant ancien (lu le 2026-12-18).** Valeurs par défaut du code : friction au sol 8, vitesse de saut 420, rotation 360°/s, pente praticable 0,71, marche haute 45, vitesses maximales 600 (marche, vol), 300 (nage), moitié de la marche accroupi, contrôle aérien 0,05 (avec un coup de pouce ×2 sous 25 cm/s), freinage au sol égal à l'accélération maximale (2 048) avec un facteur de freinage 2 et des sous-pas de freinage de 1/33 s, masse 100, flottabilité 1. En vol : frottement = moitié du frottement du fluide du volume physique, balayage, marche automatique quand l'obstacle est presque vertical (composante verticale de la normale sous 0,2), glissement, vitesse déduite du déplacement obtenu. En nage : l'eau est un drapeau de volume physique (aucune simulation de fluide) ; une immersion de 0 à 1 règle la flottabilité nette (flottabilité × immersion), le frottement (moitié du frottement du fluide × immersion), la gravité appliquée (gravité × (1 − flottabilité nette)), et amortit la montée hors de l'eau au-dessus d'un tiers de la vitesse de nage ; l'accélération verticale est plafonnée à 0,1 sous 65 % d'immersion. En marche sur maillage de navigation : la vitesse reste horizontale, la position cible est projetée sur le maillage (glissement le long des bords et projection en hauteur en option, cache du dernier nœud), le balayage de la capsule est actif par défaut, la vitesse est déduite du déplacement obtenu, et le mode retombe en marche normale si aucun point n'est trouvé. Le mouvement racine d'animation prend la priorité sur la vitesse calculée dans tous ces modes.

**Greffon de mouvement : valeurs et exécution (lu le 2026-12-18).** Valeurs par défaut des réglages communs : vitesse maximale 800 (contre 600 pour l'ancien), accélération et freinage 4 000, friction au sol 8, pente 0,71, marche haute 40 (contre 45), balayage de sol 40, saut 500 ; nage : départ à 64,5 d'immersion, flottaison à 51,66, sortie à 39,9. Il existe des modes de marche, de chute, de vol, de nage et de marche sur maillage de navigation, avec des variantes « asynchrones ». Le moteur d'exécution autonome (sans réseau) place trois tâches de tick avant la physique : production des entrées, simulation (priorité haute), application de l'état ; par défaut tout reste sur le thread de jeu (deux variables permettent d'exécuter entrées et simulation sur n'importe quel thread, à condition que les modes soient sûrs pour les threads) ; **le pas de simulation est le temps de la frame**, donc variable. Un changement de mode en cours de pas découpe le pas en sous-pas, sans borne de temps ni d'itérations (un « à faire » du code le dit). Les modes de marche, de chute et de vol réutilisent les mêmes balayages, montées de marche, glissements et sondes de sol que l'ancien composant. Variante physique : le personnage est une contrainte de « sol de personnage » du solveur, dont les réglages par défaut sont : force radiale maximale 1 500, force de friction 100 (sur pente non praticable), couple de torsion 1 000, couple de balancement 5 000, cosinus de pente 0,633 (environ 50,7°), « supposé au sol » sous 2 cm, amortissement nul, masse du personnage non conditionnée.

**Du côté de l'app de référence, successeur modulaire expérimental (lu, README du greffon).** Le greffon de mouvement (marqué expérimental, « APIs et formats de données susceptibles de changer à tout moment ») sépare : modes de mouvement (marche, chute, vol, nage, marche sur maillage de navigation, un seul actif à la fois), mouvements en couches (poussées temporaires, mouvement d'animation, attraction vers une cible), effets instantanés (téléportation, lancement, changement de mode, appliqués sans consommer de temps), modificateurs (accroupi, furtif), transitions de mode. L'état du mobile n'est pas modifiable de l'extérieur : on passe par des modes, des couches ou des effets, et les entrées d'un pas forment une seule commande. Trois moteurs d'exécution : (1) avec le greffon de prédiction réseau : tous les participants simulent sur une ligne de temps commune à pas fixe, les clients en avance sur le serveur ; un client n'envoie que ses entrées pour un instant précis, le serveur les met en mémoire tampon jusqu'à l'instant, diffuse l'état, et les clients décident d'un retour arrière avec resimulation ; (2) autonome, sans réseau ; (3) un mode physique : le personnage est piloté par une contrainte « sol de personnage » du solveur physique, avec le système de physique en réseau, à pas fixe devant le thread de jeu, le thread de jeu interpolant vers le dernier état physique. Limites du README : le mode physique ajoute de la latence entre l'entrée et l'écran, certains mécanismes (téléportation) ne marchent pas, les interactions avec des objets mobiles non physiques sont de mauvaise qualité, plusieurs événements de jeu sont absents ou peu fiables ; la prédiction en avance d'un personnage d'un autre joueur est jugée mauvaise (on conseille l'interpolation, au prix d'un retard visuel) ; le pas fixe plus un rendu à fréquence variable donne un mouvement saccadé sans lissage visuel (réglage « décalage du composant visuel ») ; le greffon n'a pas passé de projet livré et « peu de temps a été passé sur l'échelle et les performances ».

**Du côté de Jolt (documentation publique).** Deux contrôleurs. Le premier est un corps rigide configuré pour ne faire que de la translation et rester droit ; il est simulé avec les autres corps, donc réagit à eux, bon marché, conseillé pour des personnages d'IA simples ; il faut appeler une mise à jour de ses contacts au sol après chaque pas. Le second, virtuel, est fait de requêtes de collision seulement et n'est pas dans le monde : il avance quand on l'appelle, interagit avec les corps rigides par des impulsions pendant cet appel, glisse contre les murs, suit les ascenseurs et plates-formes, détecte les pentes trop raides (même dans un entonnoir), monte les marches et colle au sol en descente par un appel étendu, accepte un système de coordonnées local (un vaisseau en mouvement), a son écouteur de contacts à lui, une interface pour les collisions entre personnages virtuels, et plusieurs personnages virtuels peuvent avancer en même temps. Il peut avoir un corps intérieur qui le rend visible aux capteurs et aux requêtes. Défauts de mise à jour déclarés : le personnage bouge à un moment différent des corps rigides (un personnage peut sembler flotter au-dessus d'un ascenseur qui descend). Valeurs par défaut du code : masse 70 kg, force maximale 100 N, pente maximale 50 degrés, distance prédictive 0,1 m, 5 itérations de collision, 15 d'itérations de contrainte, marge de 2 cm, récupération de pénétration à vitesse 1, 256 contacts conservés au plus ; marche : montée de 0,4 m, test d'avance de 0,15 m, colle au sol sur 0,5 m, angle d'avant de 75 degrés.

**Constats pour le design.** (a) Le composant ancien est un balayage de capsule fait pour un client à frame variable ; c'est la source de PHY-F8. (b) Le successeur modulaire prend la bonne décision de séparer modes, effets et modificateurs et d'écrire les entrées par pas ; mais il est expérimental et lui-même couplé à un greffon de prédiction qui impose son ordre dans la frame. (c) Jolt fournit la brique de requêtes (personnage virtuel) mais pas la couche de jeu (modes, mouvements en couches, prédiction) : celle-ci est à concevoir.

### Flux I — données de collision cuites

**Du côté de l'app de référence (lu).** Chaque forme de collision d'un objet vit dans une description par corps : formes primitives (cuisson inutile) ; enveloppes convexes (listes de sommets déjà fournies, une enveloppe par ensemble de sommets) ; maillage de triangles pour la collision « complexe » (par face), valable seulement pour des corps statiques en simulation. Un réglage choisit simple et complexe, simple vu comme complexe, ou complexe vu comme simple. La cuisson prend ces descriptions et produit : les convexes (marge à zéro : elles sont faites pour être instanciées), en deux variantes si l'on veut gérer les échelles négatives (miroir) en plus des positives (désactiver la variante miroir divise les données par deux mais coupe la collision des instances en miroir) ; le maillage (nettoyage des sommets (activé par défaut) et abandon des triangles dégénérés ; ordre des sommets de chaque triangle posé selon le sens de rotation propre à la physique, que le commentaire du code dit être l'inverse de la convention du reste du moteur, avec un drapeau d'inversion des normales ; indices sur 16 bits si moins de 65 535 sommets, sinon 32 ; indices de matière par triangle ; arbre de volumes englobants avec bornes par face en octets quantifiés ou en vecteurs) ; des tables optionnelles de correspondance face-d'origine et sommet-d'origine (pour les coordonnées de texture lues depuis une requête, pour les masques de matière physique, et pour la collision par polygone sur les squelettes) ; un drapeau de géométrie à deux faces pour les requêtes. Le résultat écrit : la taille du réel utilisé, les formes simples, les formes complexes, les informations de texture et la table de faces. Il est placé dans le cache de données dérivées avec une clé faite du nom de format, de la clé de géométrie, de la taille du réel et, pour les processeurs ARM, d'une marque à part, parce que le commentaire du code dit que les compilateurs x64 et ARM ne produisent pas la même donnée pour la même entrée ; la version du format est un identifiant global qui change dès que les types physiques changent. La construction n'est pas déclarée sûre en parallèle. Les données cuites sont stockées dans l'asset propriétaire, par format, en bloc de données chargé à la demande ; au chargement, les formes physiques se créent soit de façon synchrone, soit en tâche asynchrone ; un drapeau dit « ne jamais avoir de données cuites » pour éviter la recherche ; un autre partage les données entre plusieurs descriptions. Relu le 2026-12-18 : un asset qui n'a pas de données cuites et dont l'objet propriétaire est dans un monde de jeu (donc aussi une partie lancée depuis l'éditeur, et rien dans le code ne le limite à l'éditeur) les cuit à la volée, de façon synchrone sur le thread qui demande, sans cache ; sinon les données viennent du cache de données dérivées. Une option de création asynchrone existe (tâche sur un worker, fin sur le thread de jeu). Le terrain a sa propre voie : un champ de hauteur par composant de terrain, hauteurs sur 16 bits non signés, un indice de matière sur 1 octet par cellule (la valeur 255 marque un trou), un second champ de hauteur plus grossier pour la collision « simple », partagés entre composants par un identifiant déterministe (nom plus empreinte), cuits dans le composant avec le même cache de données dérivées. Le champ de hauteur se modifie par sous-région (édition du terrain) sans reconstruction totale.

**Du côté de Jolt (documentation publique, en-têtes).** Les formes se construisent depuis des réglages (qui se sérialisent dans un format texte ou binaire stable d'une version à l'autre, sans garantie à 100 %), et la forme construite se sauvegarde en état binaire « cuit », rapide à charger mais « très probablement incompatible d'une version à l'autre », qui dépend aussi de la précision double et du nombre de bits des couches ; la page dit de ne jamais en faire le format principal. Réglages de maillage : triangles maximaux par feuille (8), qualité de construction (priorité à la vitesse d'exécution ou à celle de construction), seuil d'arête active (5 degrés), données utilisateur par triangle, matières par triangle. Réglages de champ de hauteur : nombre d'échantillons, décalage et échelle, taille de bloc (2 par défaut, la culling se fait par bloc), bits par échantillon (8 par défaut ; l'échantillon est compressé relativement aux min et max de son bloc), indices de matière par carré, seuil d'arête active. Les enveloppes convexes se construisent avec une tolérance et un rayon d'arrondi.

**Constats.** (a) Les deux mondes distinguent données source (stables) et données cuites (rapides, fragiles d'une version à l'autre) ; la cuisson de l'app de référence vit dans un cache de données dérivées adressé par contenu, ce qui est la bonne idée. (b) Les tables de face d'origine et de sommet d'origine, absentes de Jolt, sont ce qui permet de rendre des coordonnées de texture ou des matières physiques à partir d'un impact : à prévoir ou à refuser. (c) Aucune spec d'assets ne décrit ce flux ; la spec de cuisson d'assets le renvoie à la physique.

### Flux J — resimulation et prédiction côté physique

Le flux E a décrit l'interface de rembobinage. Voici le reste de la lecture côté physique ; la diffusion des états et des entrées sur le réseau est pour la spec réseau et le design de P9.

1. **Interrupteurs (lu, réglages de projet).** La prédiction physique est éteinte par défaut ; elle exige la simulation à pas fixe asynchrone ; elle règle une latence aller-retour prise en charge de 1 000 ms par défaut. L'historique de capture seul (sans resimulation) existe aussi, déconseillé pour le réseau. Quatre modes de réplication physique par acteur : défaut ; interpolation prédictive (interpole les vitesses, sans avance prédite : insuffisant pour un acteur contrôlé par le joueur si la latence d'entrée compte) ; resimulation (étiquetée travail en cours : le client simule en avance et se corrige en rejouant depuis un état exact du passé) ; aucun.
2. **Quand resimuler (lu).** À la réception d'un état serveur daté d'un numéro de pas, le client compare l'état serveur à son propre état enregistré à ce même pas, sans tenir compte de l'état courant. Quatre seuils, chacun activable : position (10 cm par défaut, actif), rotation (4 degrés, actif), vitesse linéaire (5 cm/s, inactif), vitesse angulaire (2 degrés/s, inactif) ; un écart de sommeil (endormi d'un côté, éveillé de l'autre) déclenche aussi, par défaut. Les seuils peuvent être surchargés corps par corps par un composant de réglages. La demande ne se fait qu'une fois par état reçu, uniquement si le pas est dans l'historique, et après le dernier pas bloqué. Valeurs : code ; la configuration livrée, relue le 2026-12-18, ne les surcharge pas.
3. **Correction pendant le rejeu (lu).** Entre deux resimulations, un correctif optionnel, éteint par défaut, répartit l'écart passé-serveur sur les pas prédits : position et rotation avec des multiplicateurs de stabilité de 0,5 et 1,0, vitesses avec 0,5 et 0,5 si la correction de vitesse est activée ; il peut déplacer aussi les corps reliés. La correction visuelle de ce qui est affiché est celle du flux E (lissage 0,3 s, seuils de recalage), séparée de la correction de simulation.
4. **Niveaux de détail de la prédiction (lu).** Éteint par défaut. Un joueur local est un point focal ; les objets dans une première distance de base (200 cm plus 75 % du rayon du point focal, puis 0,25 de cette base) resimulent, ceux dans 0,8 de cette base sont en avance prédite, au-delà ils reculent dans le temps de 0,15 ms par cm de distance au-delà de cette limite (exemple du code : 37,5 ms à 500 cm).
5. **Synchronisation du temps (lu).** Le serveur mesure l'écart entre le numéro de pas du client et le sien, ajoute une marge de 90 ms, met à jour toutes les 100 ms, et corrige en dilatant le temps du client de 2,5 % (et davantage si l'écart est grand, entre 0,75 et 1,25 au plus) ; en cas de désynchronisation prolongée (plus de 2 s de décalage, puis 5 s sans retrouver la synchronisation) l'écart est remis à zéro. Le client attend des entrées pour les pas futurs : elles sont tamponnées côté serveur jusqu'à leur heure.
6. **Entrées et états par pas (lu, en surface).** Les composants de physique en réseau tiennent un historique par pas des entrées et des états, avec redondance des derniers pas envoyés ; les entrées des autres joueurs sont « prolongées » avec une décroissance réglable quand la prédiction les devine. Relu le 2026-12-18 (code, valeurs par défaut) : l'état d'un corps rigide sur le fil comprend la position quantifiée au centième, le quaternion complet, les vitesses linéaire et angulaire quantifiées au centième et un octet de drapeaux (sommeil, besoin de mise à jour, simulé en réplication). Chaque message non fiable répète des entrées : 2 en plus du pas courant du client vers le serveur, 1 en plus du serveur vers les autres clients, 0 état en plus ; le nombre d'entrées client-serveur est de plus ajusté dynamiquement (actif par défaut : le serveur le règle selon la fréquence des trous de son tampon, au plus 10 % de la cadence de simulation, soit 3 entrées à 30 Hz) ; un message porte au plus 16 éléments. La décroissance des entrées prédites est active par défaut ; une version « sur durée fixée » (0,15 s) et une version pour les copies simulées (0,25) existent, éteintes par défaut. Un arrondi optionnel de l'état simulé à la grille de quantification réseau, appliqué après chaque résolution, pour que serveur et client intègrent à partir de la même grille, existe, éteint par défaut. Un cache côté jeu, rempli par le thread physique, garde l'état répliqué d'un acteur pendant 1 s après son dernier accès. Le format de bits exact des sérialiseurs réseau n'a pas été relu ; il relève de la spec réseau.
7. **Du côté de Jolt.** Retour arrière par sauvegarde et restauration d'état à chaque frame (flux F, puce 11) avec les limites : pas de création ou de destruction de corps pendant la fenêtre, identifiants de corps identiques, états hors mise à jour à refaire à la main. Code relu le 2026-12-18 : la sauvegarde d'état se choisit par morceaux (global, corps, contacts, contraintes) et se filtre par corps, par contrainte et par contact ; une restauration en plusieurs parties sur des ensembles disjoints est prévue ; une restauration partielle de quelques corps est donc possible avec l'interface, mais la bibliothèque ne rejoue pas un îlot seul : le pas suivant simule tout le monde. La sauvegarde parcourt tous les corps présents dans la phase large, statiques compris (leur position et rotation sont écrites), donc son coût suit le nombre total de corps tant qu'un filtre ne le réduit pas. À la restauration sans validation, un corps absent du monde fait échouer l'opération, et un corps ajouté depuis la sauvegarde n'est pas touché ; en mode validation, le nombre de corps doit être identique. Le côté de l'app de référence, lui, ne recalcule que les corps désynchronisés et fait suivre les autres l'historique (flux E).
8. **Du côté du mouvement de personnage.** Le successeur modulaire utilise la ligne de temps partagée de la prédiction réseau (rollback complet des entrées de mouvement), le mode physique celle du système de physique en réseau ; l'ancien composant utilise des « mouvements » client/serveur sans ligne de temps commune (flux H).

### Flux K — le solveur de l'app de référence vu de l'extérieur (relu le 2026-12-18)

Cette partie lève la lacune « le solveur n'est pas lu » : elle ne décrit pas l'algorithme, seulement ce qui se règle, dans quel ordre, avec quelles valeurs par défaut (code ; la configuration livrée ne les change pas), et ce qui peut tourner en parallèle.

1. **Création du monde et des solveurs.** Un monde de jeu crée sa scène physique par défaut au chargement (en faisant apparaître un acteur solveur par défaut s'il n'y en a pas), et cette scène devient la scène par défaut où naissent les corps ; un corps appartient à un seul solveur. Un acteur solveur supplémentaire crée sa propre scène, avec son verrou et ses tâches ; il est avancé non par les groupes de tick physiques du monde mais par le gestionnaire de simulation de graphes de données, qui appelle sa phase d'écriture puis sa phase de lecture. Aucun corps, aucune requête ni aucune contrainte ne se partage entre solveurs. Un monde avec deux solveurs a donc deux scènes indépendantes, que le jeu doit relier lui-même.
2. **Réglages par défaut du solveur (code).** Itérations : 8 de position, 2 de vitesse, 1 de projection. Marge de collision : 5 % de la taille, 10 cm au plus. Distance au-delà de laquelle les contacts sont abandonnés : 3 cm. Vitesse maximale de sortie de pénétration : 1 000 cm/s. Vitesse de dépénétration initiale : non imposée. Solveur de contacts : Gauss-Seidel (deux variantes proposées : Gauss-Seidel à données en tableaux séparés, Jacobi partiel). Les contraintes sont évaluées par ordre de priorité (priorité nulle pour les contacts, les liaisons, la suspension et la contrainte de sol de personnage ; les plus grandes valeurs passent plus tard). Les positions, vitesses et masses du solveur sont en double précision ; seuls certains seuils et réglages sont en simple précision.
3. **Parallélisme.** Les collisions sont détectées en parallèle. La résolution se fait par groupes d'îlots : le nombre de groupes est celui des workers du système de tâches (borné), chaque groupe est résolu par une tâche ; un îlot (ensemble de corps reliés par contact ou liaison) est confié tout entier à un seul groupe, jamais découpé entre plusieurs ; les îlots sont triés du plus chargé au moins chargé et répartis dans le premier groupe qui a de la place, sinon dans le moins chargé ; une tâche doit avoir au moins 50 contraintes et 50 corps. **Un monde dont presque tous les corps sont reliés dans un seul îlot se résout donc sur un seul groupe**, sans gain à avoir plus de cœurs. La collecte et la redistribution des données du solveur se découpent en plus de tâches.
4. **Détection continue.** Active par corps selon le déplacement : un corps est balayé quand son déplacement dans le pas dépasse 40 % de sa plus petite extension (chaque axe prend la forme la plus mince de cet axe) ; après retour au temps d'impact, il garde 20 % de cette extension de pénétration ; un seul traitement de contrainte continue par contrainte ; une nouvelle passe de balayage pour attraper les contacts secondaires est active ; 4 itérations de correction après la résolution, tolérance 0,02 ; les sondes ne sont pas balayées. Le code admet qu'arrêter le traitement après une seule interaction continue peut produire un saut visible de vitesse, jugé sans importance parce que l'impact est de toute façon très énergique.
5. **Ordre déterministe.** Quand le déterminisme est demandé (réglage, rembobinage actif ou prédiction réseau), les contacts détectés en parallèle sont triés avant résolution ; la clé de tri s'appuie sur les identifiants des particules : le code note que deux ensembles identiques créés dans un ordre différent se comportent différemment, ce qui n'est pas corrigé. Rien n'établit un résultat identique entre architectures : le solveur dépend de noyaux ISPC et d'une bibliothèque d'algèbre tierce, et aucune option de calcul flottant strict n'est déclarée dans son fichier de construction (les options globales de la chaîne de build n'ont pas été lues) ; la cuisson des formes diffère déjà entre x64 et ARM (flux I).
6. **Thread de jeu et tâches nommées.** La tâche qui exécute les callbacks de simulation « gelés » est liée au thread de jeu (priorité haute). Le thread de jeu ne l'exécute que quand il traite ses tâches nommées : à la libération d'un groupe de tick (le groupe « pendant la physique » ne bloque pas : il traite seulement ce qui est déjà prêt à sa libération) ou pendant l'attente de fin de physique. La simulation attend donc le thread de jeu jusqu'à ce point ; la durée de cette attente n'est pas mesurée.
7. **Destruction, véhicules, tissu, champs (survol borné).** Les véhicules sont simulés par un rappel de simulation avant le pas, sur le thread physique, en parallèle d'un véhicule à l'autre ; leurs traces de suspension sont des requêtes de scène faites depuis le thread physique ; leurs entrées passent par le système d'entrées réseau et la resimulation les connaît ; moteur par défaut : 6 000 tr/min au maximum, ralenti 1 200 tr/min. La destruction par fragments (collection de géométries) est une hiérarchie de grappes cassée par un modèle de dégâts : valeurs par défaut du composant : corps dynamique, niveau de grappe maximal 100, niveau simulé maximal 100, seuils de dégâts 500 000, 50 000 et 5 000 selon le niveau ; le solveur peut limiter le nombre de cassures par avance (illimité par défaut) et reporter les suivantes ; il peut ne créer les particules des fragments qu'à la première cassure (éteint par défaut). Le tissu a son propre solveur, à 60 Hz, 1 itération (10 au plus) et 1 sous-pas par défaut, avancé par la simulation de vêtements du squelette, hors du solveur rigide. Les champs (forces et effets appliqués à des zones) sont traités par le solveur au début du pas, juste après les callbacks (survol : leur évaluation n'a pas été relue).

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
| entrée | Pose cible d'un squelette, poids de mélange par corps, raideurs de rappel | Animation | Chaque frame d'un personnage animé en physique | Flux G ; le pilotage vit côté jeu, pas dans le solveur |
| sortie | Pose d'un squelette simulé | Animation, rendu | Chaque frame d'une poupée active | Lue depuis les poses des corps, mêlée à la pose animée |
| entrée | Intention de mouvement d'un personnage (direction, saut, mode) | Entrées du joueur, IA, réseau | Chaque pas du personnage | Flux H |
| sortie | État du personnage (position, vitesse, sol, mode) | Animation, caméra, réseau | Chaque pas | Un seul instantané par pas |
| entrée | Numéros de pas et états reçus du serveur | Réseau | À chaque état reçu | Flux J : déclenche ou non une resimulation |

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
moteur, avec un plafond de workers et des seuils minimaux de lot. La résolution se répartit par groupes d'îlots entiers (flux K, point 3) ; les callbacks « gelés » attendent le thread de jeu aux points de libération des groupes de tick (flux K, point 6).

**Avec Jolt (documentation publique).** Une mise à jour s'exécute comme un graphe de tâches fournies par l'application : aucun thread propre à la bibliothèque n'est requis, ce qui est le contrat voulu par le brief. Elle verrouille tous les corps pendant sa durée, appelle ses rappels depuis plusieurs threads et attend la fin de ses barrières en pouvant exécuter des tâches en attendant. Les personnages virtuels, eux, avancent hors de cette mise à jour et plusieurs peuvent avancer en parallèle. Le moment où l'application les avance (avant, pendant, après la mise à jour) est un choix de l'application, avec le défaut d'ordre déclaré dans le flux H.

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
- **Avec Jolt** (documentation publique). Les capacités (corps, paires, contacts) sont fixées à l'initialisation, avec perte silencieuse au-delà pour les paires et les contacts ; les identifiants de corps portent un numéro de séquence de 8 bits ; une forme est comptée en références et partagée entre systèmes ; un corps appartient à un seul système ; les instantanés de formes pris pour une requête gardent la forme en vie jusqu'à leur destruction ; les données de mouvement n'existent pas pour un statique créé tel quel.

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
- **INV-13** (Jolt) Aucun corps ni aucune contrainte n'est ajouté ou retiré pendant la mise à jour ; les écouteurs de pas peuvent lire et écrire sans ajouter ni retirer ; les rappels de contact et d'activation ne font que lire.
- **INV-14** (Jolt) Le filtre de paires de couches est symétrique ; une couche d'objets n'est que dans une couche de phase large.
- **INV-15** (Jolt) Le déterminisme suppose le même ordre d'appels modifiant le monde et le même code binaire (ou l'option inter-plates-formes) ; les requêtes de phase large et l'ordre des rappels sont exclus de la garantie.
- **INV-16** (Jolt) Une restauration d'état n'est valable que si l'ensemble des corps et des contraintes est le même qu'à la sauvegarde et si les identifiants de corps sont les mêmes.
- **INV-17** (le moteur physique de l'app de référence, resimulation) Un état serveur n'est comparé qu'à l'état client enregistré au même numéro de pas, jamais à l'état courant ; il n'est donc utilisable que si ce pas est encore dans l'historique.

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
- **CL-16 Capacités silencieuses (Jolt).** Dépasser le nombre de paires de corps ou de contacts n'est pas une erreur : les corps en trop traversent le monde. Le dimensionnement est donc une donnée de contenu à valider (nombre de corps du niveau, tas de débris), pas un réglage de confort.
- **CL-17 Rayon contre arête commune (Jolt).** Un rayon qui passe exactement sur l'arête partagée de deux triangles peut ne rien toucher ; la documentation conseille un petit balayage de sphère. Un jeu de tir avec rayons de précision doit le savoir.
- **CL-18 Dynamique en maillage (Jolt).** Un maillage dynamique ou cinématique ne peut pas heurter un autre maillage ni un champ de hauteur (collision ignorée, assertion en développement), n'a pas d'intérieur défini et exige masse et inertie fournies.
- **CL-19 Qualité de mouvement (Jolt).** Même avec le balayage linéaire, un objet long et fin qui tourne vite peut traverser, un corps peut à terme traverser pour ne pas rester coincé, les contacts « ajoutés » peuvent être annulés, et les capteurs ne l'acceptent pas.
- **CL-20 Contacts avec endormis (Jolt).** Un capteur statique perd son contact quand le corps éveillé s'endort ; il faut un capteur cinématique ou dynamique actif pour voir les endormis, au prix d'un coût plus élevé.
- **CL-21 Échelle et forme (Jolt).** Une échelle invalide pour une forme donnée est refusée ; changer l'échelle en cours de partie impose de reconstruire la forme ; un cisaillement (rotation puis échelle non uniforme) n'est pas supporté.
- **CL-22 Personnage virtuel hors du monde (Jolt).** Il n'est pas vu par les requêtes du monde, ne voit les corps qu'au moment de son appel, et n'est vu des capteurs qu'avec un corps intérieur ; son heure d'avance par rapport aux corps rigides crée des défauts d'ordre (ascenseur).
- **CL-23 Resimulation désynchronisée par le jeu (le moteur physique de l'app de référence).** Toute modification du monde faite hors du pas pendant la fenêtre rejouée (frottement, création) n'est pas dans l'historique : elle doit être refaite à la main lors du rejeu, avec le moteur physique de l'app de référence comme avec Jolt.
- **CL-24 Unités (Jolt).** Les tolérances de la bibliothèque sont réglées pour des objets de 0,1 à 10 m et des vitesses jusqu'à 500 m/s ; un monde en centimètres, ou des objets très éloignés de ces ordres de grandeur, se comporte mal sans mise à l'échelle explicite.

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
| Mouvement de personnage ancien : sous-pas de 0,05 s au plus, 8 itérations, chaque itération balaie, retrouve le sol (balayage plus ligne), tente une marche | requêtes synchrones, thread de jeu | Chaque personnage, chaque frame | Personnages × itérations |
| Création d'une poupée : un corps par os, une liaison par paire | travail synchrone | Apparition d'un personnage | Os × personnages |
| Cuisson de maillage : nettoyage des sommets, arbre de volumes, tables de correspondance | travail hors ligne, non sûr en parallèle | À la cuisson et à la première utilisation | Triangles du maillage |
| Resimulation : jeu de pas rejoués dans la tâche physique | travail, latence | Après un écart de position, rotation ou sommeil | Pas rejoués × corps désynchronisés ou en interaction |
| Jolt : une mise à jour entière verrouille tous les corps, les rappels viennent de plusieurs threads | verrou, synchronisation | Chaque pas | Corps actifs, contacts |
| Jolt : arbre serré reconstruit en tâche de fond à chaque pas qui a élargi des nœuds | travail | Chaque pas avec corps mobiles | Corps mobiles |
| Jolt : double précision, +5 à 10 % annoncés ; option inter-plates-formes, +8 % annoncés | travail | Toujours, si l'option est choisie | Charge entière |
| Solveur de l'app de référence : un îlot entier va dans un seul groupe de résolution | thread (parallélisme perdu) | Tout monde dont les corps sont presque tous reliés (tas, pont, foule collée) | Taille du plus grand îlot |
| Solveur de l'app de référence : sommeil évalué à chaque pas pour chaque corps éveillé, avec vitesse lissée et recherche de matériau | travail, indirection | Chaque pas, chaque corps éveillé | Corps éveillés (le code note lui-même que la recherche du matériau est « très chère » pour les corps isolés) |
| Jolt : sauvegarde d'état de tous les corps de la phase large, statiques compris | travail, mémoire | Chaque image de rembobinage si aucun filtre | Nombre total de corps, pas seulement les corps actifs |
| Callback « gelé » : la tâche de simulation attend le thread de jeu | attente croisée | Chaque pas avec un tel callback ; durée = temps jusqu'au prochain point de libération de groupe de tick | Position du callback dans la frame ; non mesuré |
| Cuisson à la volée en jeu quand les données cuites manquent | travail synchrone, I/O | À la première création du corps | Triangles et enveloppes de l'asset |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `PHY-F1` | Pas variable par défaut, pas fixe en option expérimentale | Temps de frame borné à 1/30 s ; pas fixe asynchrone désactivé, étiqueté expérimental | Résultats dépendants de la fréquence de rendu, ralenti sous la borne, jeu et physique couplés | D3 | haute |
| `PHY-F2` | Retard d'interpolation de deux pas fixes | Temps de lecture placé deux pas en arrière du temps écoulé pour garantir un résultat futur | Tout corps simulé s'affiche avec 66 ms de retard à 30 Hz, ce qui s'additionne à la latence d'entrée | D15 | haute |
| `PHY-F3` | Callbacks de jeu qui suspendent la simulation | Un callback « gelé » est une tâche nommée sur le thread de jeu que la chaîne physique attend ; le thread de jeu ne la prend qu'aux points de libération d'un groupe de tick (le groupe « pendant la physique » ne bloque pas) ou à l'attente de fin de physique | La simulation est bloquée par ce thread, au moins jusqu'au prochain point de libération (durée non mesurée) ; couplage fort ; resimulation impossible pour ces callbacks | D2, D3 | moyenne |
| `PHY-F4` | Synchronisation de fin de frame monolithique | Récupération des résultats sous verrou en écriture, corps par corps, avec déplacement de composant et recouvrements | Le thread de jeu porte le coût de chaque corps mobile ; les requêtes d'autres threads sont bloquées | D2 | haute |
| `PHY-F5` | Verrou de scène unique et non vérifié | Un verrou lecteurs-rédacteur par solveur ; promotion impossible ; vérifications d'hypothèses désactivées partout | Courses silencieuses, inversions, attentes entre threads d'anim, d'audio et de jeu | D2 | moyenne |
| `PHY-F6` | Deux copies de chaque corps | Copie jeu et copie simulation marshalées par propriété et par pas | Mémoire doublée, coût proportionnel au nombre de modifications, complexité d'horodatage | hors liste | moyenne |
| `PHY-F7` | Accélérateur recopié à chaque cycle, même au repos | Le solveur relance un cycle de copie vers la structure externe à chaque pas de simulation dès que le précédent est fini, sans test de changement (suspendu pendant une resimulation) ; la partie dynamique est recopiée en entier à chaque cycle, la partie statique n'est reconstruite que si elle a changé mais est recopiée par tranches bornées en octets (100 000 par pas par défaut, valeur du code), forcée d'un seul coup quand la file de mises à jour dépasse 1 000 entrées ; en fin de frame, le jeu installe la dernière copie publiée sous verrou en écriture et rejoue une file d'opérations en attente | Travail constant par pas de simulation même quand rien ne bouge ; le code décrit un double tampon : l'accélérateur externe est un instantané décalé qui permet aux requêtes du jeu de lire sans toucher au solveur, et le cycle tourne en continu pour publier un instantané frais dès que le précédent est consommé ; les structures « intactes » sont réutilisées sans copie « la plupart du temps » (commentaire du code, relu le 2026-12-18), mais aucun commentaire n'explique pourquoi la partie dynamique n'a pas de test de changement ; l'ampleur du coût n'est pas mesurée | D16 | moyenne |
| `PHY-F8` | Requêtes de mouvement sur le thread de jeu | Boucle de mouvement à 8 itérations maximum, chacune avec balayage, sondes au sol, ligne, recouvrements, verrou et conversion de résultats | Le coût du personnage est sériel et croît avec le nombre de personnages ; pas d'accès par lot | D2 | haute |
| `PHY-F9` | Traces asynchrones tardives et limitées au thread de jeu | Émises seulement par le thread de jeu, exécutées à la fin du tick, rappels au début du suivant | Une frame de latence minimale ; aucune requête différée depuis un worker | D2 | moyenne |
| `PHY-F10` | Événements : course connue sur objets détruits et allocations par frame | Collecte côté simulation, nettoyage au pas suivant ; tables de paires et tableaux de notification réalloués | Notifications sur objets morts ; pression d'allocation avec beaucoup de contacts | D4 | moyenne |
| `PHY-F11` | Déclencheurs calculés par requêtes de jeu | Aucun volume de déclenchement dans le solveur ; recouvrement testé à chaque déplacement de composant | Déclencheurs manqués à grande vitesse ; coût de requête par composant | D2 | moyenne |
| `PHY-F12` | Déterminisme conditionnel et non garanti entre plateformes | Tri de contraintes activé seulement sur demande, avec rembobinage ou avec prédiction réseau ; la clé de tri dépend des identifiants de particules, donc de l'ordre de création (le code l'écrit) ; noyaux ISPC et algèbre tierce, aucune option de calcul flottant strict déclarée dans le fichier de construction du solveur ; aucune garantie inter-plateformes lue | La prédiction réseau repose sur un déterminisme non démontré, et deux serveurs qui créent les mêmes objets dans un ordre différent divergent | D12 | haute |
| `PHY-F13` | Rewind greffé après coup | Historique des paquets, états, entrées de callbacks, resimulation dans la tâche physique ; fonctions de resimulation partiellement désactivées | Latence ajoutée au pas qui resimule ; plusieurs chemins non pris en charge | D12 | haute |
| `PHY-F14` | Mode de blocage par défaut qui borne le pipelining | Attente des pas des frames passées ; mode sans attente qui abandonne des pas au-delà de trois | Simulation d'au plus une frame de décalage, ou perte de temps simulé | D3 | moyenne |
| `PHY-F15` | Matériaux dupliqués et verrou partagé simulation-requête | Copie complète chaque frame ; verrou que la simulation et les requêtes se disputent, que le code qualifie lui-même de palliatif | Attente possible du thread de jeu ; matériaux de requête en retard | D16 | basse |
| `PHY-F16` | Sémantique d'état floue | « Endormi » vrai pour les non-dynamiques ; capacité de simuler en stub | Code de jeu fondé sur des réponses fausses | hors liste | basse |
| `PHY-F17` | Mouvement de personnage ancien lié au jeu, au temps de frame et au client | Capsule balayée par sous-pas de 0,05 s au plus ; vitesse dérivée du déplacement obtenu ; modèle réseau à mouvements client et serveur sans ligne de temps commune ; un mode asynchrone que le code lui-même déconseille | Comportement dépendant de la fréquence de rendu, difficile à rendre déterministe, impossible à resimuler | D3, D12 | haute |
| `PHY-F18` | Trois systèmes de mouvement de personnage coexistent | Composant ancien ; successeur modulaire expérimental adossé à un greffon de prédiction ; variante physique du successeur, avec ses propres limites (latence, téléportation impossible, objets non physiques mal synchronisés) | Aucun ne couvre tous les besoins ; coût de choix et de maintenance ; le successeur n'a passé aucun projet livré | hors liste | moyenne |
| `PHY-F19` | Resimulation étiquetée travail en cours, désactivée par défaut | Le mode resimulation et la prédiction sont des réglages de projet éteints ; la synchronisation des temps passe par une dilatation du temps de jeu du client (au plus 25 % de part et d'autre, 2,5 % de base) | Le temps de jeu du joueur est modifié pour tenir la physique ; une fonctionnalité centrale du réseau n'est pas offerte par défaut | D12 | haute |
| `PHY-F20` | Déclenchement de la resimulation sur la seule comparaison au pas passé, avec vitesses éteintes | Seuils de position (10 cm) et de rotation (4 degrés) actifs, de vitesses éteints par défaut ; état de sommeil comparé | Une divergence de vitesse qui ne déplace pas encore le corps n'est vue qu'au pas où la position diverge ; resimulation tardive donc plus longue | D12 | moyenne |
| `PHY-F21` | Données de collision cuites non identiques entre architectures | Le commentaire du code constate que x64 et ARM ne produisent pas la même donnée pour la même entrée ; la clé de cache les sépare | Un déterminisme inter-plates-formes est perdu dès la cuisson ; deux caches à remplir | D12 | moyenne |
| `PHY-F22` | La cuisson de forme n'est pas sûre en parallèle | Le constructeur de données dérivées déclare ne pas être sûr pour la construction parallèle | Le temps de cuisson d'un niveau physique est sériel par cette étape | D10 | basse |
| `PHY-F23` | Poupée : pas de rupture, plasticité ni mélange natifs côté Jolt | Jolt n'a pas d'équivalent des seuils de rupture, de la plasticité, de la projection ni du poids de mélange par corps que l'app de référence expose ; ils seraient à réécrire au-dessus | Risque de perte d'une promesse (casser un lien, mélanger animation et physique) en passant à Jolt | hors liste | moyenne |
| `PHY-F24` | Jolt : deux réponses de collision seulement | Couche d'objets et filtres de paires disent « se heurte » ou non ; bloquer, recouvrir, ignorer de l'app de référence ne sont pas natifs | Le contrat de filtrage de l'app de référence (EX-8) doit être reconstruit au-dessus, avec les capteurs pour le recouvrement | hors liste | moyenne |
| `PHY-F25` | Jolt : capacités fixées à l'initialisation avec perte silencieuse | Maximum de paires et de contacts à l'initialisation ; au-delà les corps tombent à travers le monde | Un niveau trop chargé donne des défauts sans erreur | D16 | moyenne |
| `PHY-F26` | Jolt : requêtes de phase large non déterministes et ordre des rappels variable | Les boîtes sont élargies jusqu'à la maintenance suivante ; les rappels viennent de plusieurs threads | Le déterminisme promis ne couvre pas les requêtes ni les événements : la prédiction réseau doit trier et re-tester | D12 | moyenne |
| `PHY-F27` | Jolt : un seul mode de rembobinage complet | Sauvegarde et restauration de l'état entier ; pas de resimulation par îlot lue ; pas de création ni de destruction pendant la fenêtre | Le coût du rejeu est celui du monde entier | D12 | moyenne |
| `PHY-F28` | Jolt : vitesses, rotations et phase large en simple précision même en double précision | Positions seules passent en double ; la phase large perd de la résolution loin de l'origine | Le grand monde (monde.md) ne peut pas reposer sur un seul système physique à très grande distance | D12 | moyenne |
| `PHY-F29` | Sommeil : deux jeux de défauts incohérents, vitesse déduite du déplacement | Matériau : 1 cm/s, 0,05 rad/s, 4 pas ; solveur sans matériau : 0,001 cm/s, 0,0087 rad/s, 20 pas ; vitesse lissée à 30 % par pas, calculée à partir du déplacement ; commentaires de code qui parlent de masse unité alors que rien n'est normalisé | Avec le matériau par défaut, un corps dort après 5 pas consécutifs sous 1 cm/s : le temps réel dépend donc du pas (42 ms à 120 Hz, 167 ms à 30 Hz) ; le code note lui-même le risque d'endormir un corps libre à l'apex d'une trajectoire et prévoit des multiplicateurs pour les corps isolés, tous à 1 par défaut (donc sans effet) ; le défaut « strict » du solveur ne sert que sans matériau | hors liste | moyenne |
| `PHY-F30` | Jolt : le balayage continu ignore les capteurs | Le code écarte les capteurs de la détection continue (« à faire ») et la détection de capteur est discrète | Un corps rapide traverse un capteur mince sans déclencher ; un déclencheur fiable est à construire (balayage supplémentaire ou capteur épais) | hors liste | haute |
| `PHY-F31` | Résolution parallèle limitée par la taille du plus grand îlot | Un îlot n'est jamais découpé entre groupes de résolution | Un tas ou une foule en contact continu s'exécute sur un seul groupe ; la montée en cœurs s'arrête | D2 | moyenne |
| `PHY-F32` | Trois moteurs de mouvement de personnage avec des défauts différents | Composant ancien : vitesse 600, marche 45 cm, pas variable ; successeur : vitesse 800, marche 40 cm, pas variable en mode autonome et fixe seulement avec le greffon de prédiction ; variante physique : forces bornées | Un jeu qui change de moteur change de sensation sans changer un réglage ; la fonction « pas fixe » dépend du moteur d'exécution choisi | hors liste | moyenne |
| `PHY-F33` | Cuisson à la volée silencieuse et synchrone en jeu | Données cuites absentes + objet dans un monde de jeu : cuisson sur le thread appelant, sans cache | Un accroc imprévisible pendant la partie, sans journal d'erreur à l'écran ; en jeu livré, le contenu devrait toujours être cuit | D10 | basse |

## 12. Comportements discutables à ne pas reproduire

- Tâche nommée sur le thread de jeu comme condition d'avancement de la simulation : héritage de
  l'époque où la physique tournait en tâche persistante et où le jeu faisait autorité.
- Verrou lecteur-rédacteur récursif sans promotion, accompagné de vérifications désactivées :
  contrainte d'architecture, sans garantie.
- Recopie de l'accélérateur à chaque cycle du solveur, même au repos : le code borne la copie statique en octets par pas mais la rend complète dès que la file de mises à jour est longue ; le double tampon qui sert les requêtes du jeu explique le cycle continu (commentaires du code), mais aucun commentaire n'explique l'absence de test de changement de la partie dynamique.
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
- Un mouvement de personnage dont la vitesse se déduit du déplacement obtenu et dont la physique du sol dépend du temps de frame.
- Une synchronisation des temps de simulation qui passe par la dilatation du temps de jeu du client.
- Un solveur d'animation à part, avec ses propres itérations, à côté du solveur du monde (le mode « dans le graphe d'animation » de l'asset physique).
- Des données cuites qui diffèrent selon l'architecture du processeur.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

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
- **Un asset physique par squelette**, partagé, avec profils nommés de liaisons et d'animation physique, une table de paires sans collision, et un poids de mélange par corps : le mélange animation-physique est riche et fin.
- **Une cuisson par contenu** : données de collision dans un cache de données dérivées adressé par la clé de géométrie, avec version du format, et correspondance face et sommet d'origine pour les requêtes.
- **Le successeur modulaire du mouvement** : modes, mouvements en couches, effets instantanés, modificateurs et transitions, entrées par pas ; l'état n'est modifiable que par ces canaux, ce qui rend la prédiction possible.
- **La resimulation déclenchée par comparaison au pas passé**, avec correction répartie sur les pas prédits, niveaux de détail de la prédiction par distance, et synchronisation des numéros de pas.
- **Les seuils de resimulation surchargeables par corps.**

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
  Lecture du 2026-12-18 : Jolt sait restaurer un sous-ensemble de corps (filtre), pas rejouer un îlot seul ; le rejeu par îlot est donc à construire au-dessus.
- **EX-17** Le moteur doit pouvoir mettre en pause un monde, avancer d'un pas et couper la simulation
  sans l'arrêter.
- **EX-18** Les créations et destructions de corps en masse (chargement de niveau) ne doivent pas
  bloquer la frame ; elles doivent être sérialisées sur le pas, pas sur le thread de jeu.
- **EX-19** Les poses de monde doivent supporter des coordonnées en double précision (D12) sans
  perte au passage dans la physique.
- **EX-20** Tout réglage, toute action et tout état listés en section 16 doivent être joignables par
  commande (règle n°3).
- **EX-21** Le contrat de filtrage doit rester exprimable avec ce que Jolt offre (couches d'objets, couches de phase large, filtres de groupe, de corps et de formes, capteurs pour le recouvrement) : les trois réponses bloquer, recouvrir, ignorer d'EX-8 sont à construire au-dessus, et le dimensionnement des couches de phase large est une décision du design, pas un détail.
- **EX-22** Les capacités fixes de la simulation (corps, paires de corps, contacts) doivent être déduites du contenu à la création du monde, déclarées réglables, et leur dépassement doit être signalé : jamais de chute silencieuse de corps à travers le monde.
- **EX-23** La détection continue doit être un choix par corps, documenté avec ses limites (objet long et fin qui tourne vite, temps volé, contacts annulés), et offrir un moyen de choisir un corps rapide sans coût pour les autres.
- **EX-24** Les déclencheurs de EX-13 doivent s'appuyer sur des corps capteurs sans résolution de contact, avec un coût annoncé selon leur type de mouvement (statique : ne voit que les éveillés ; mobile actif : voit aussi les endormis) et un choix explicite de voir ou non les statiques. Lecture du 2026-12-18 : le balayage continu de Jolt ignore les capteurs ; la détection d'un traversant rapide mince doit donc être garantie par un test de balayage ajouté (ou par l'épaisseur du capteur), annoncé avec son coût.
- **EX-25** Un squelette physique doit se décrire par données : corps par os avec formes primitives, liaisons avec repères, limites, moteurs, désactivation des collisions entre voisins, profils nommés ; le mélange animation-physique par corps (poids, moteurs vers la pose, raideurs de rappel) est un contrat du moteur, pas du solveur.
- **EX-26** Si le solveur choisi n'offre pas la rupture, la plasticité, la projection et le poids de mélange, le design doit dire comment ces promesses de l'app de référence sont tenues, ou lesquelles sont retirées, avec l'accord du mainteneur.
- **EX-27** Le mouvement de personnage doit être une simulation à pas fixe dont l'état par pas est entier, copiable et rejouable (position, vitesse, mode, appui au sol, plate-forme), indépendante de la fréquence de rendu, avec ses requêtes de sol et de marche en lot, et une interpolation visuelle séparée.
- **EX-28** Le mouvement de personnage doit se composer de modes, de mouvements temporaires en couches, d'effets instantanés et de modificateurs, où l'état n'est modifié que par ces canaux et où les entrées d'un pas forment une seule commande.
- **EX-29** Les données de collision cuites doivent être séparées des données source stables, adressées par contenu, versionnées, avec les correspondances face et sommet d'origine en option, et déterministes d'une architecture à l'autre ou, à défaut, déclarées différentes avec la raison.
- **EX-30** La resimulation doit déclencher sur la comparaison de l'état serveur à l'état client enregistré au même pas, avec seuils de position, de rotation, de vitesses et de sommeil réglables globalement et par corps, une correction répartie sur les pas prédits optionnelle, et un historique dont la profondeur découle de la latence prise en charge.
- **EX-31** La synchronisation des numéros de pas entre client et serveur ne doit pas altérer l'écoulement du temps de jeu visible du joueur au-delà d'une borne réglable, et doit annoncer sa dérive.
- **EX-32** Le système physique doit offrir un instantané de l'état (global, corps, contacts, contraintes) restaurable à l'identique, avec des identifiants de corps stables d'un côté à l'autre, pour la prédiction ; ce qui ne peut pas être restauré (création, destruction, réglages hors pas) doit être listé. Lecture du 2026-12-18 : le coût de la sauvegarde doit suivre les corps utiles à la prédiction, pas le nombre total de corps (Jolt sauve tout sans filtre, statiques compris).
- **EX-33** Les seuils de sommeil doivent avoir un seul jeu de défauts, exprimé en unités physiques (vitesse, durée) indépendantes du pas de simulation, avec un réglage par matériau et par corps ; le sommeil d'un corps libre au sommet d'une trajectoire ne doit pas figer le corps (PHY-F29).
- **EX-34** L'ordre de résolution des contacts, quand le déterminisme est demandé, ne doit pas dépendre de l'ordre de création des objets ni des identifiants attribués (PHY-F12).
- **EX-35** La résolution doit continuer à monter en cœurs quand presque tous les corps forment un seul îlot, ou annoncer la limite (PHY-F31).
- **EX-36** La simulation ne doit jamais attendre un callback exécuté par le thread de jeu ; un callback de jeu s'exprime par des entrées et des sorties datées (PHY-F3, EX-14).
- **EX-37** Un contenu physique non cuit rencontré en jeu doit être signalé et refusé ou cuit hors de la frame, jamais cuit en silence sur le thread appelant (PHY-F33).

### Questions

- **Q-1** Le pas fixe est-il la seule voie, ou le design garde-t-il un pas variable borné pour
  l'éditeur et les outils ? *Tranchée : le monde avance à 120 pas par seconde par défaut (DEC-116) et le pas de physique est de 120 Hz avec un sous-pas par défaut, sous-pas réglables par îlot et budget en ms qui dégrade doucement (DEC-176) ; le mode variable n'est pas retenu.*
- **Q-2** Quel est le retard d'interpolation acceptable pour la latence d'entrée (D15) ? Faut-il une
  extrapolation à la place, ou un mélange selon l'importance du corps ?
- **Q-3** Faut-il une seule copie par corps, avec des tampons d'état, plutôt que deux copies, compte
  tenu de ce que Jolt expose ?
- **Q-4** Comment un verrou externe à lecteurs multiples cohabite-t-il avec une simulation qui avance
  sur plusieurs workers : par instantané versionné de la scène, par verrou, ou par copie à la
  demande ? *Cadrée par une règle de code, pas par une décision : aucun verrou sur le chemin d'une frame (conventions Rust, `AGENTS.md`) ; reste le choix entre instantané et copie à la demande.*
- **Q-5** Quelle est la politique de requête pour les composants de mouvement : sur le thread de
  jeu, par lot parallèle, ou dans un système ECS dédié, avec quels budgets par frame ?
- **Q-6** Qui possède l'accélérateur de requêtes : le moteur de collision de Jolt, une structure
  propre, ou les deux selon la fréquence de requête ?
- **Q-7** Où détecter les déclencheurs et comment les relier aux composants ECS sans repasser par
  une requête de jeu ?
- **Q-8** Quelle forme prennent les événements dans l'ECS : file d'événements par pas, composant
  éphémère, canal par abonnement ?
- **Q-9** Quelle garantie de déterminisme offre Jolt sur les trois plates-formes cibles et à quel
  coût ? Suffit-elle pour le rewind demandé par la prédiction côté client ? *Réponse de lecture : choix de compilation, environ 8 % annoncés ; elle exclut les requêtes de phase large et l'ordre des rappels. Décision : déterminisme inter-plates-formes de Jolt dans les seuls modules qui prédisent ou rejouent, avec cuisson identique partout (DEC-298 (1)) ; le défaut ailleurs reste « même binaire, même machine » (DEC-176).*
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
- **Q-15** Le contrat de filtrage à trois réponses de l'app de référence est-il à reconstruire intégralement au-dessus des couches de Jolt, ou la personne qui fabrique n'a-t-elle besoin que de collide, capteur et ignorer ? *Tranchée : trois réponses par canal (bloquer, traverser en le signalant, ignorer) et profils nommés, reconstruits sur les couches de Jolt (DEC-296 (2)).*
- **Q-16** Les promesses de l'app de référence que Jolt n'a pas (rupture de liaison, plasticité, projection, poids de mélange par corps) se réécrivent-elles, ou se retirent-elles (décision du mainteneur) ? *Tranchée : elles s'ajoutent dans le module partagé (lien qui casse, déformation qui reste, mélange animation-physique par corps) (DEC-296 (1)) ; la projection n'est pas nommée par la décision : à confirmer au design.*
- **Q-17** Faut-il un seul mouvement de personnage (à base de requêtes, à pas fixe, rejouable) ou deux : l'un par requêtes pour le joueur et l'IA, l'autre simulé pour les personnages qui doivent pousser et être poussés ? *Tranchée : deux systèmes, un rapide à requêtes pour le joueur et l'IA, un simulé pour les cas très physiques (DEC-296 (3)) ; contrôleur léger écrit par nous en Rust (DEC-176).*
- **Q-18** La prédiction (resimulation) est-elle livrée activée par défaut dans les modules réseau, ou comme l'app de référence éteinte par défaut ? *Tranchée : active dans les modules réseau (DEC-296 (4)) ; le réseau est lui-même le défaut de toute partie (DEC-136).*
- **Q-19** Quelle option de déterminisme inter-plates-formes retenir (coût annoncé d'environ 8 %) et pour quels modules, quand la cuisson des formes doit elle aussi être identique d'une architecture à l'autre ? *Tranchée : option de compilation de Jolt, dans les seuls modules qui prédisent ou rejouent, cuisson identique partout (DEC-298 (1)).*
- **Q-20** Le rejeu complet d'un monde physique est-il acceptable (coût du monde entier) ou faut-il des îlots indépendants rejoués seuls ? *Réponse de lecture du 2026-12-18 : le code de Jolt restaure un sous-ensemble de corps par filtre mais ne rejoue pas un îlot seul (flux J, point 7) ; le rejeu par îlot serait à construire.*
- **Q-21** Les capteurs de Jolt suffisent-ils à détecter un traversant rapide mince en un seul pas ? *Répondue par lecture du code le 2026-12-18 : non, le balayage continu ignore les capteurs (flux F, puce 6, PHY-F30) ; reste à décider comment le design couvre le cas (EX-24).*
- **Q-22** Les maillages cuits portent-ils les tables de face et de sommet d'origine par défaut, ou seulement sur demande, pour les requêtes qui lisent une texture ou une matière physique ?

## 15. Limites de cette spec

Relue le 2026-12-18 (DEC-323) : tous les `[à vérifier]` précédents ont été levés par lecture ou remplacés ci-dessous par un manque précis avec sa raison. Aucune mesure n'a été faite ; tout ce qui demande une mesure reste une mesure à faire par un banc.

- **Réplication de la physique (P9) : interface lue, format de bits non lu.** Le contenu de l'état répliqué, la redondance, la mise à l'échelle des entrées, la quantification optionnelle, le cache de réplication, les seuils et les niveaux de détail sont lus (flux J). Le format binaire exact des sérialiseurs réseau et le protocole de l'historique d'entrées ne sont pas relus `[à vérifier]` : ils relèvent de la spec `reseau` et du design de P9. Raison : lisible, mais hors du contrat moteur-physique ; à lire avant le design de P9.
- **Jolt : code source lu en partie.** Le code de Jolt (version 5.6.1 en développement, épinglée par le dépôt partagé, jamais modifiée) a été lu pour les plafonds, le sommeil, le balayage continu contre les capteurs, la sauvegarde d'état, les véhicules et les corps mous (en-têtes). Non relus : l'algorithme du solveur de contacts, les arbres de phase large, la phase fine, les formes personnalisées. Les pages détaillées de performance donnent des scènes de banc, pas de chiffres à reprendre ; les chiffres annoncés de surcoût (5 à 10 % en double précision, environ 8 % pour le déterminisme inter-plates-formes) restent ceux de la documentation, non reproduits ici.
- **Solveur de l'app de référence : lu par ses réglages, pas par son algorithme.** Lus : valeurs par défaut, ordre des étapes d'un pas, répartition par groupes d'îlots, détection continue (seuils et itérations), sommeil, tri déterministe, précision (flux K). Non lus : l'algorithme interne des contraintes et des contacts, la détection de collision elle-même, le coût de l'accélérateur au repos (le motif du double tampon est lu, le coût n'est pas mesuré : c'est une mesure, pas une lecture).
- **Déterminisme inter-plates-formes du solveur de l'app de référence : non garanti par la lecture.** Le solveur est en double précision, dépend de noyaux ISPC et d'une bibliothèque d'algèbre tierce, trie ses contacts par identifiants de particules ; aucune option de calcul flottant strict n'est déclarée dans son fichier de construction. Les options globales de la chaîne de build (drapeaux du compilateur par plate-forme) n'ont pas été lues : `[à vérifier]` seulement pour ce point précis. La cuisson des formes diffère déjà entre x64 et ARM (flux I).
- **Latence de la tâche « gelée » du thread de jeu : mécanisme lu, durée à mesurer.** Établi par la lecture : la tâche est liée au thread de jeu et n'est prise qu'aux points de libération d'un groupe de tick ou à l'attente de fin de physique (flux K, point 6). Non établi : combien de temps la simulation attend en pratique ; seule une mesure en exécution le dira, et elle n'a pas été faite.
- **Plusieurs solveurs : lu.** Un monde crée sa scène par défaut ; un acteur solveur supplémentaire crée une scène autonome avancée par le gestionnaire de simulation de graphes de données ; aucun corps n'est partagé (flux K, point 1). Non lu `[à vérifier]` : l'ordre exact de mise à jour entre ce gestionnaire et les groupes de tick du monde (lisible, hors du chemin du jeu courant).
- **Cuisson : lue pour les convexes, les maillages, le terrain (champ de hauteur) et la création automatique d'assets.** Non lus `[à vérifier]` : l'implémentation de la cuisson des champs de distance, les corps de physique de terrains autres que le champ de hauteur, et le chemin exact de cuisson d'un niveau complet (lisibles ; à lire avant le design de la cuisson).
- **Mouvement de personnage : lu pour tous les modes de l'ancien composant** (marche, chute, vol, nage, marche sur maillage de navigation, mouvement racine d'animation) **et pour la liaison autonome, les réglages et la variante physique du greffon.** Non lus `[à vérifier]` : l'implémentation interne de chaque mode du greffon et la fusion détaillée des mouvements réseau de l'ancien composant (lisibles ; le greffon reste expérimental, donc peu utile à copier).
- **Destruction, véhicules, tissu, champs : survol borné, suffisant pour l'inventaire.** Lus : mode d'exécution des véhicules (rappel de simulation sur le thread physique, traces de suspension depuis ce thread), valeurs par défaut du moteur de véhicule et de la destruction (composant, solveur), solveur de tissu (fréquence, itérations), place des champs dans le pas. Non lus `[à vérifier]` : la physique des roues et des pneus en détail, le graphe de support et la propagation de dégâts, les contraintes de tissu, l'évaluation des champs (lisibles) ; ces sujets sont des modules à part (DEC-174, DEC-176) et leurs études les liront.
- **Animation physique : lue pour les valeurs par défaut** (toutes à 0, flux G) ; le solveur d'animation et le comportement de chaque profil relèvent de P6.
- Les valeurs par défaut citées sont des constats de lecture sur la version 5.8 (code ; la configuration livrée ne les change pas, hors gravité et mode 2D) ; les projets peuvent les modifier. Les valeurs de Jolt viennent de son code et de ses en-têtes publics.
- Aucune mesure n'a été faite : les coûts sont des mécanismes, pas des durées.
- **Tension entre décisions, à confirmer au design (pas une question ouverte pour cette spec).** DEC-176 dit « origine locale par cellule du monde, `f32` dans la cellule, `f64` pour le monde » ; DEC-298 (2) dit « un seul système physique en double précision, sa portée mesurée par un banc ». Le flux F, puce 12, montre que Jolt en double précision garde la phase large, les vitesses et les rotations en simple précision.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Inventaire de ce que l'app de référence permet de déclencher ou de lire
sur la physique. Spec voisine de référence côté l'app de référence : `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md`.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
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
| Profil de collision d'un composant, réponses par canal, type de collision | action | éditeur, script visuel, code | partiel | |
| Matériaux physiques : friction, restitution, densité, seuils de sommeil | réglage | éditeur (assets) | non | Pas de commande |
| Création, destruction, déplacement, téléportation d'un corps | action | script visuel, code | partiel | Pas de commande générique par identifiant |
| Forces, impulsions, vitesses, masse, amortissement, verrouillage d'axes | action | script visuel, code | partiel | |
| Mettre un corps en sommeil ou le réveiller | action | script visuel, code | partiel | |
| Contraintes : création, limites, moteurs, rupture | action | éditeur, script visuel, code | partiel | |
| Rupture, violation et déformation plastique de contrainte | événement | rappels de composant, script visuel | partiel | |
| Requêtes de scène (rayon, balayage, recouvrement ; synchrones et asynchrones) | action | script visuel, code ; outil de debug de collision en éditeur | partiel | Pas de commande console générale |
| Lecture : nombre de corps éveillés, liste des corps éveillés | lecture | console (commande de liste) | oui | Hors build final |
| Lecture : statistiques de l'arbre d'accélération (éléments sales, feuilles, profondeur) | lecture | console (commande de liste de requêtes) ; groupes de statistiques ; profileur à échantillons | oui | |
| Lecture : statistiques de solveur, compteurs, temps par phase | lecture | statistiques, enregistrement par canaux, profileur | oui | |
| Événements de contact | événement | script visuel, abonnement de composant, code | partiel | |
| Événements de sommeil et de réveil | événement | rappels de composant, script visuel | partiel | |
| Détection de requêtes lentes (relance et journal) | réglage et lecture | console | oui | Hors build final |
| Dessiner : formes, masse, densité, hiérarchie, collisions, îlots, état de sommeil, joints, suspension, arbre d'accélération, bornes, contacts | réglage | console (nombreux commutateurs) | oui | Rendu en jeu |
| Dessiner : échelle, épaisseur, longueurs, priorité, filtre simple, complexe, serveur, client | réglage | console | oui | |
| Enregistrer et relire la simulation (outil de débogage visuel du moteur physique de l'app de référence) | action | commande console de canaux de données, fenêtre d'outil | partiel | La relecture est un outil d'éditeur |
| Capture d'analyse de collision | action | éditeur | non | |
| Callbacks de simulation et leurs options | action | code seulement | non | À rendre appelables sous forme de commandes de script |
| Commandes à usage unique et commandes planifiées par pas | action | code seulement | non | |
| Création de corps asynchrone sur workers | réglage | console (lecture seule, au démarrage) | oui | Expérimental |
| Budget de temps pour la création d'état physique asynchrone | réglage | console | oui | |
| Changer de solveur courant pour les nouveaux objets, activer ou couper la simulation d'un solveur d'acteur | action | éditeur, script visuel | partiel | |
| Sauvegarde et rechargement de l'état de corps et de contraintes | action | code seulement (tampon d'état de particule ou de contrainte, par acteur) ; aucune commande console de sauvegarde de scène | non | Relu le 2026-12-18. L'historique de rembobinage est un autre mécanisme (flux E) |
| Accès par API distante aux réglages et propriétés de corps | action et lecture | greffon de contrôle à distance (HTTP : appel de fonction, lecture, écriture, ajout, insertion et retrait de propriété, description d'objet, recherche d'assets ; port 30010 par défaut) | partiel | Relu le 2026-12-18. Éteint par défaut (greffon non activé d'office). Atteint les objets par réflexion (fonctions et propriétés exposées), pas des commandes physiques dédiées ; aucun inventaire machine des corps, formes, contraintes et contacts |
| Activer la prédiction physique, la capture d'historique, la latence prise en charge | réglage | config de projet | partiel | Éteint par défaut ; exige le pas fixe asynchrone |
| Mode de réplication physique d'un acteur (défaut, interpolation prédictive, resimulation, aucun) | réglage | éditeur, code | partiel | Surcharge possible par composant de réglages |
| Seuils de resimulation (position, rotation, vitesses, sommeil) et correction pendant le rejeu | réglage | config de projet, console, composant de réglages | oui | Une partie n'existe qu'en console |
| Niveaux de détail de la prédiction (distances de base, temps par distance) | réglage | config de projet | partiel | Éteint par défaut |
| Synchronisation des pas client-serveur (intervalle, marge, dilatation du temps) | réglage | console (côté serveur) | oui | |
| Créer, activer, poser, piloter vers une pose une poupée ; poids de mélange par corps | action | script visuel, code | partiel | Pas de commande générique par identifiant |
| Rendre simulés tous les corps ou ceux sous un os ; envoyer la pose animée aux moteurs ; forces de rappel par corps | action | script visuel, code | partiel | |
| Asset physique : corps, formes, liaisons, profils, table de paires sans collision | réglage | éditeur (outil d'asset physique) | non | |
| Modes, vitesses, accélération, hauteur de marche, pente praticable, friction du mouvement de personnage | réglage | éditeur, script visuel, code ; console pour quelques-uns | partiel | |
| Changer de mode de mouvement, lancer un personnage, téléporter | action | script visuel, code | partiel | |
| Mouvement de personnage asynchrone | réglage | console | oui | Déconseillé par le code |
| Nettoyage de maillage à la cuisson ; forme de collision complexe ou simple d'un objet | réglage | éditeur, console | partiel | |
| Reconstruire les données de collision d'un asset | action | éditeur | non | Pas de commande machine |
| Endormissement partiel, seuils et compteur de sommeil | réglage | console, matériau physique | partiel | Expérimental |
| Seuils de sommeil par matériau (vitesse linéaire, angulaire, compteur) et multiplicateur par corps | réglage | éditeur (matériau physique), code | partiel | Valeurs du matériau : 1, 0,05, 4 ; valeurs du solveur sans matériau : 0,001, 0,0087, 20 (console) ; relu le 2026-12-18 |
| Itérations (8, 2, 1), marge de collision, distance d'élimination, vitesse de sortie de pénétration, type de solveur de contacts, priorités de contraintes, parallélisme par groupes d'îlots (mode, multiplicateur de workers, bornes) | réglage | acteur solveur (éditeur), console | oui (console) | Valeurs figées dans le code, sans réglage : compteur de sommeil limité à 127 (entier sur 8 bits), 16 éléments au plus par message de physique réseau |
| Détection continue : seuil (40 %), profondeur tolérée (20 %), itérations de correction (4), traitement par contrainte (1), balayage de sondes | réglage | console | oui | Globaux : pas de réglage par corps lu dans cette passe (chaque variable porte un « à faire : par particule ») |
| Quantification de l'état répliqué, redondance des entrées (2, 1) et des états (0), mise à l'échelle dynamique, décroissance des entrées prédites | réglage | console, composant de réglages réseau | oui | Quantification éteinte par défaut |
| Envoi des mouvements du personnage (0,0166 s, 0,0222 s limité), durée de mouvement maximale (0,125 s), erreur de position maximale | réglage | fichier de configuration du jeu, code | partiel | Lu le 2026-12-18 ; copie identique dans la configuration livrée |
| Réglages du greffon de mouvement (vitesse 800, accélération 4 000, marche 40, saut 500) et exécution sur tout thread | réglage | éditeur, code, console | partiel | Expérimental |
| Réglages de la contrainte de sol de personnage (force radiale 1 500, couple de torsion 1 000, de balancement 5 000, pente 0,633) | réglage | code | non | Variante physique du greffon |
| Collection de géométries : niveaux de grappe et simulé (100), seuils de dégâts (500 000, 50 000, 5 000) ; solveur : cassures par avance | réglage | éditeur, acteur solveur | non | Destruction : module à part |
| Création automatique d'un asset physique depuis un maillage (paramètres de l'outil) | action | éditeur | non | Pas de commande machine |
| Jolt : capacités, couches, filtres, qualité de mouvement, déterminisme | réglage | sans objet (à concevoir) | — | À rendre pilotables par le moteur ; la bibliothèque ne livre aucun canal |

Trous à ne pas reproduire : le pas à pas, le réglage des canaux de collision et des matériaux, la
gestion des contraintes, la resimulation et les callbacks sont des gestes d'éditeur ou de code
seulement ; aucun inventaire machine des corps, formes, contraintes et paires de contact n'est
exposé par commande.
