# Spec — Outils de débogage pour les créateurs de jeux (vus à travers ceux de l'app de référence)

| | |
|---|---|
| **Chantier** | P8 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-18 |
| **Modules de l'app de référence parcourus** | GameplayDebugger (exécution et éditeur), AIModule (catégories fournies), Engine (journal visuel, dessin de débogage, tricheries, affichage de débogage, avance d'une image), LogVisualizer, Core (console, trace, statistiques), TraceLog, TraceServices, TraceInsights, TraceBasedDebuggers, GameplayInsights (greffon Animation Insights, dont le Rewind Debugger), ChaosVisualDebugger, UnrealEd (débogueur de script visuel, avance d'une image) |
| **Design associé** | à écrire dans ce dossier : `NNN-debogage-sommaire-et-validation.md` (numéro à attribuer) |

Cette spec complète l'étude du 2026-11-18 (`001-…` à `003-…`). L'étude disait ce que font les autres moteurs, de mémoire ou d'après leurs pages d'aide. Cette spec dit ce que le **source** de l'app de référence fait, avec ses valeurs par défaut et ses coûts lus. Quand la lecture corrige l'étude, le texte le dit (section 15).

## 1. Périmètre

**Couvert.**

- Le débogueur visuel de jeu (Gameplay Debugger) : catégories, choix d'un acteur, réplication, affichage.
- Le journal visuel (Visual Logger) : enregistrement de messages et de formes datés, outil de lecture.
- Le débogueur de rembobinage (Rewind Debugger) et son enregistrement par traces.
- L'outil de traces et de profilage (Unreal Insights) et sa couche d'émission (Trace) ; les statistiques à l'écran.
- Le dessin de débogage dans le monde, l'affichage de débogage par acteur, les drapeaux d'affichage.
- Les commandes et variables de console utiles au débogage, les tricheries, le ralenti.
- L'inspection du monde en direct dans l'éditeur (jeu lancé depuis l'éditeur).
- Les points d'arrêt et le pas à pas du jeu.
- Un regard sur le débogueur visuel de la physique (Chaos Visual Debugger), pour ce qu'il montre du modèle d'enregistrement.

**Laissé à d'autres specs.**

| Sujet | Où |
|-------|----|
| Dessin des formes de physique, contacts, îlots (catégories `debug.draw.physics_*`) | `docs/specs/P5-physique/027-physique/` |
| Mesure réseau, simulateur de mauvaises conditions, fantômes de prédiction | `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/` |
| Rapports de plantage, sentinelle, rechargement du code | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/`, `023-jeu-livre-au-joueur/` |
| Capture d'image de rendu, durées par passe GPU | P2 et P3 |
| Débogueur natif de code Rust (LLDB, GDB) | outils de la plateforme ; `029-…` §3.14 et suivants |
| Débogueurs propres à un domaine (animation, audio, foules, particules) | specs de leur domaine ; cette spec en fixe seulement la place |

**Déjà posé dans le moteur Rust (à ne pas refaire).**

| Pièce | Où | Ce que cette spec en tire |
|-------|----|---------------------------|
| Profilage par zones et traces (Tracy), coût nul sans la fonctionnalité de build | `crates/t3dd_profiling` ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/192-…` | la base d'émission existe ; il manque le flux de mesures commun et la lecture par commande |
| Journal du moteur sans allocation, lu par commande | `…/001-socle-…/005-core-t3dd-journal-…` | un journal de texte existe ; il n'a ni entité ni pas dans ses enregistrements |
| Pause, pas à pas, historique des pas, empreintes par composant | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` | le pas à pas est déjà par pas de simulation, pas par image |
| Retour en arrière du monde, resimulation, pistes liées | `…/002-boucle-d-image/` (lots 094, 095), `…/004-monde-entites-et-composants/` (lots 075, 340) | la brique du « retour dans le temps » existe |
| Catégories `debug.draw.<catégorie>.enabled`, famille de réglages `debug.*` | `…/001-socle-…/169-reglages-…` ; physique 009, 015 | la forme des réglages est posée ; le dessin lui-même n'est pas conçu |
| Sentinelle et rapports de plantage | spec RELUE `029-…/006-…`, `023-…/025-…` | le plantage et le blocage sont traités ailleurs |
| Décisions de DEC-144 (module `console`, crate de dessin compilée à vide, domaines `debug`, `inspect`, `trace`, `replay`, visionneur à nous, compteurs en production éteints par défaut, règle « allumer ne change jamais la simulation ») | `docs/regles/14-…` | ne se rouvrent pas ; les questions de la section 14 les respectent |

## 2. Rôle du système

L'app de référence n'a pas **un** système de débogage. Elle a une famille d'outils bâtis à des époques différentes. Chacun répond à une question.

- **Montrer** ce que le jeu pense, en surimpression, pour un acteur choisi (Gameplay Debugger).
- **Dessiner** une forme dans le monde, à la demande du code (dessin de débogage).
- **Enregistrer** des messages et des formes datés, par objet, pour les relire après coup (Visual Logger).
- **Rejouer à l'écran** ce qui a été tracé : poses, propriétés, événements (Rewind Debugger).
- **Mesurer** le temps, la mémoire, le réseau, les chargements, avec un seul format de capture (Trace et Insights).
- **Afficher** des compteurs en direct sur l'écran (statistiques, affichage de débogage).
- **Régler** le jeu en marche par variables et commandes de console, et par tricheries.
- **Inspecter et modifier** le monde du jeu lancé depuis l'éditeur.
- **Arrêter et avancer** le jeu : pause, avance d'une image, ralenti, points d'arrêt du script visuel.

Le reste du moteur en dépend de trois façons. Le code de jeu appelle les macros d'enregistrement et les fonctions de dessin. Les modules (IA, physique, animation) enregistrent leurs catégories et leurs extensions. L'éditeur héberge les panneaux de lecture.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| pawn | objet de jeu qu'on peut contrôler (personnage, véhicule) | seul type qu'un regard peut choisir dans le Gameplay Debugger |
| Gameplay Debugger | surimpression de débogage par catégories, pour un acteur choisi | cible surtout l'IA ; données calculées côté serveur, dessinées côté joueur |
| catégorie (du Gameplay Debugger) | un jeu de lignes de texte, de formes et de données, allumable | porte un emplacement (0 à 9) et un état par défaut |
| extension (du Gameplay Debugger) | un comportement sans données, par exemple une autre façon de choisir l'acteur | sans affichage propre |
| acteur de débogage | l'objet que l'outil regarde | choisi par le regard ou par un clic |
| Visual Logger | journal daté de messages et de formes, par objet propriétaire | lecture dans un outil à frise de temps |
| entrée (du journal visuel) | tout ce qu'un objet a écrit à un même instant | horodatée en secondes de monde |
| Rewind Debugger | lecteur de pistes tracées avec curseur de temps | ne restaure pas l'état du jeu |
| Unreal Insights | programme d'analyse des traces, en direct ou sur fichier | tourne hors du jeu |
| Trace | couche d'émission d'événements typés par canaux | canaux allumables un à un |
| canal | famille d'événements de trace qu'on allume ou éteint | ex. processeur, GPU, mémoire, journal, signets |
| signet, région | repère daté ou intervalle nommé posé dans une trace | posé par commande ou par le code |
| Chaos Visual Debugger | enregistreur et lecteur de l'état de la physique | une capture complète, puis des écarts |
| Animation Insights | greffon qui porte le Rewind Debugger | désactivé par défaut |
| dessin de débogage | fonctions qui tracent une forme dans le monde | durée en secondes ; coupées des builds livrés |
| drapeau d'affichage | interrupteur de ce que la vue montre | une centaine d'entrées ; certaines figées en jeu livré |
| statistiques à l'écran | compteurs par groupes, affichés en texte | un groupe s'allume par commande |
| variable de console, commande de console | réglage ou action nommé, saisi en texte | milliers de déclarations |
| tricherie | commande de jeu pour tester (dieu, fantôme, ralenti…) | hors jeu livré |
| ralenti | facteur de temps appliqué au monde | change le pas de simulation |
| jeu depuis l'éditeur (PIE) | jeu lancé dans le processus de l'éditeur | le monde est inspectable en direct |
| mode simulation | jeu sans joueur, caméra libre, dans l'éditeur | |
| avance d'une image | un tick de monde, puis pause | éditeur seulement |
| débogueur de script visuel | points d'arrêt et pas à pas dans les graphes | éditeur seulement |

## 4. Flux de bout en bout

### 4.1 Gameplay Debugger, jeu en réseau depuis l'éditeur

1. Au chargement d'un monde, un acteur gestionnaire naît seul (variable de console, vraie par défaut, code). Il tourne toutes les 0,5 s, ou toutes les 5 s quand il suit des joueurs (code ; sens exact `[à vérifier]`).
2. Le joueur presse la touche d'activation (apostrophe, code ; réglable en configuration). Le contrôleur local demande l'activation au serveur par un appel fiable. Le serveur crée **un acteur réplicateur par joueur**, pertinent pour son propriétaire seul.
3. Le contrôleur choisit l'acteur de débogage. Un minuteur local de 10 ms parcourt **tous les pawns du monde**, écarte les cachés, ceux sans collision, les spectateurs et le pawn du joueur, garde ceux qui sont à moins de 25 000 unités du monde et à moins de 45 degrés de l'axe de vue (code), et prend le meilleur score d'alignement. Un changement de candidat part au serveur par un appel fiable.
4. Le joueur bascule des catégories au pavé numérique (code ; chaque emplacement porte une ou plusieurs catégories). L'état part au serveur. Les noms des catégories actives se sauvent sur disque (réglage utilisateur).
5. À chaque tick du réplicateur, le serveur parcourt les catégories **actives**. Pour chacune dont l'intervalle est écoulé (zéro par défaut = chaque tick ; 2 s pour les requêtes d'environnement et 5 s pour le maillage de navigation, code, réglables par variable de console), il vide les lignes et les formes, remet à zéro les paquets de données marqués « à chaque tick », puis appelle la collecte avec le joueur et l'acteur choisi.
6. La catégorie remplit des lignes de texte, des formes (onze types dont la capsule) et des paquets de données structurés. Un CRC dit si un paquet a changé.
7. Un paquet de plus de 512 octets est compressé (zlib) puis envoyé par morceaux de 512 octets (code). Avec le système de réplication récent, les morceaux partent par appels et l'acteur est marqué « débogage » pour ne pas compter dans le budget de bande passante.
8. Le client dessine le texte sur le canevas de l'écran (balises de couleur dans le texte) et les formes par un objet de dessin de débogage.

**Chemin « rien ne change ».** Un paquet au CRC identique ne repart pas. Une catégorie éteinte ne collecte rien. Sans outil activé, le coût qui reste est le gestionnaire du monde et la ressource du module (`[à vérifier]` : existence du réplicateur avant l'activation).

### 4.2 Visual Logger, une session d'IA

1. Une personne lance l'enregistrement. Dans l'éditeur, il garde les entrées en mémoire pour l'outil. Hors éditeur, la même commande écrit un fichier binaire dans le dossier de journaux du projet.
2. Le code appelle une macro avec l'objet propriétaire, une catégorie, une verbosité, une forme ou un texte. Les appels sortent tôt si : l'enregistrement est éteint, le moteur coupe l'IA, l'objet est un objet modèle de classe, la catégorie est bloquée, ou la classe ou l'objet est hors liste d'autorisation.
3. Un propriétaire peut être **redirigé** vers un parent : ses messages vont dans l'entrée du parent.
4. L'appel écrit dans l'entrée **du thread courant** pour ce propriétaire. Quand un appel arrive avec un horodatage plus récent, l'entrée du thread est fusionnée dans l'entrée globale (sous verrou en écriture) et l'entrée globale précédente part vers les périphériques de sortie.
5. À la création d'une entrée, le journal note la position du propriétaire (acteur ou composant) et, si l'objet le propose, un instantané d'état. Les enfants redirigés proposent le leur.
6. L'horodatage est le temps du monde en secondes. Dans l'éditeur, c'est une horloge murale depuis le premier appel, pour aligner serveur et client du même processus. Un jeu peut fournir sa propre horloge.
7. L'outil range les entrées par propriétaire, trace une frise de temps par propriétaire, filtre par catégorie, verbosité, nom, classe, texte. Il dessine les formes de l'entrée sous le curseur et déplace la caméra vers l'objet au double clic.

### 4.3 Rewind Debugger, un segment de jeu

1. L'auteur active le greffon (désactivé par défaut) puis lance le jeu. Il lance l'enregistrement à la main. Option : enregistrer dès le lancement ; dans ce cas, **le fil de jeu attend jusqu'à 3 s** que les canaux de trace soient ouverts, pour ne pas perdre les premiers événements (code).
2. L'enregistrement allume les canaux « objets », « propriétés d'objets » et « image », plus ceux des extensions (animation, choix, journal visuel). Il parcourt tous les mondes et tous les contrôleurs pour tracer qui possède quel pawn, sur le fil de jeu.
3. Les événements partent vers le serveur de traces local, en direct vers l'éditeur par socket (transport « direct », code), ou vers un fichier.
4. Pour les propriétés, un ticker du cœur, à intervalle zéro, parcourt **les objets inscrits** à chaque image. Pour chacun, il exporte **chaque propriété en texte** et l'envoie avec des identifiants de chaînes.
5. L'auteur met le jeu en pause. Le curseur de temps se déplace. Chaque extension pose alors ce qu'elle a enregistré à cet instant (poses, transformations, formes du journal).
6. Un pas arrière ou avant saute à l'événement voisin de la piste choisie, ou à l'image enregistrée voisine.

**Chemin d'erreur.** Si le canal n'est pas ouvert à temps, les premiers événements de vie des objets manquent. Si l'objet n'a pas été inscrit avant l'enregistrement, ses propriétés n'existent pas dans la trace.

### 4.4 Trace en direct vers Insights

1. L'auteur envoie la trace vers un hôte, vers un fichier, ou lance le jeu avec des canaux choisis. Le jeu de canaux par défaut d'une commande de départ est : processeur, GPU, image, journal, signet, capture d'écran, région (code). Les préréglages mémoire ajoutent étiquettes, allocations, piles d'appels, modules.
2. Chaque fil écrit ses événements dans un tampon local par blocs de 4 Kio, pris dans une réserve plafonnée à 79 Mio (code). Un fil de travail envoie les blocs.
3. Une **queue circulaire de 4 Mio** (code, builds à trace complète) garde les derniers événements en mémoire. Une commande « instantané » peut les écrire **après coup**, vers un fichier ou un hôte.
4. Insights, programme séparé, analyse en direct ou sur fichier. Plus de vingt analyseurs construisent des modèles : processeur, GPU, mémoire, allocations avec piles, chargements, réseau, tâches, compteurs, journal, signets, activité de fichiers, objets.

### 4.5 Point d'arrêt et pas à pas, jeu lancé depuis l'éditeur

1. L'auteur pose un point d'arrêt sur un nœud de script visuel. Le jeu tourne.
2. Le nœud est atteint. Le débogueur de script visuel s'arrête. L'éditeur garde son interface et montre le nœud courant, les valeurs, une pile de traces de 1 024 échantillons pour l'animation des fils d'exécution.
3. L'auteur choisit : continuer, entrer dans la fonction, passer au-dessus, sortir.
4. « Avancer d'une image » demande un pas dans le script, laisse le monde faire **un tick** avec le temps réel écoulé, puis le remet en pause. Un drapeau du monde note que l'avance a eu lieu cette image (éditeur seulement).

### 4.6 Jeu livré

Rien de cela n'existe, sauf ce que le projet compile exprès. Le Gameplay Debugger est exclu des builds « test » et « livré » par défaut ; son cœur peut y être compilé à part. Le dessin de débogage et le journal visuel disparaissent de la compilation (section 8, INV-1). La trace est absente du build livré ; une trace minimale existe, déclarée expérimentale. La console est coupée en build livré, sauf demande du projet.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | catégories et leur état par défaut | modules (IA, mouvement, objets intelligents, capacités, foules) | au chargement du module | enregistrement par code natif |
| entrée | choix de l'acteur de débogage | joueur, regard | minuteur de 10 ms | balayage de tous les pawns |
| entrée | touches (apostrophe, pavé numérique, plus, moins) | clavier | à la demande | pas d'entrée manette ni toucher ; commandes de console équivalentes |
| sortie | texte + formes + paquets de données | client | par tick d'une catégorie active | réplication sur le réseau du jeu |
| entrée | appels d'enregistrement (texte, formes, événements, histogrammes, blocs binaires) | code de jeu, composants | par appel | un propriétaire, une catégorie, une verbosité |
| sortie | fichier binaire d'entrées | disque | par lots (durée réglable) | pas de borne de taille lue |
| entrée | appels de dessin (forme, couleur, durée, épaisseur, priorité de profondeur) | code de jeu | par appel | un interrupteur global |
| sortie | lots de segments, points, maillages | rendu | image | reconstruits à chaque dessin |
| sortie | événements de trace par canaux | Insights, Rewind, Chaos VD, fichier | par événement | tampons locaux par fil |
| entrée | commandes de trace (envoyer, fichier, stopper, pause, canaux, instantané, signet, région) | console | à la demande | texte libre |
| entrée | variables et commandes de console | console, ligne de commande, fichiers de configuration | à la demande | milliers de déclarations |
| sortie | texte de statistiques, affichage de débogage par acteur | canevas de l'écran | image | texte seulement |
| entrée | point d'arrêt, pas, continuer | éditeur | à la demande | script visuel seulement |
| entrée | pause, avance d'une image, ralenti, éjection du joueur | éditeur, console, tricheries | à la demande | le ralenti change le pas |

Le contrat que le moteur Rust doit offrir : **un monde observable sans le changer, des enregistrements bornés, un coût nul quand rien n'est allumé, et les mêmes données lisibles par l'écran, la commande et l'IA**.

### Valeurs par défaut lues, et laquelle l'emporte

| Valeur | Défaut | Origine | Ce qui la change |
|--------|--------|---------|------------------|
| Gameplay Debugger compilé | oui sauf builds « test » et « livré » | code (règles de build) | option de la cible ; son cœur seul se compile à part |
| Gameplay Debugger dans l'éditeur sans jeu | éteint | code (valeur nulle ; aucune ligne dans la configuration livrée) | réglage utilisateur |
| Touche d'activation, pavé numérique, plus, moins | apostrophe, 0 à 9, plus, moins | code (constructeur de la classe de configuration) | configuration ; aucune ligne livrée ne les fixe, le code l'emporte |
| Portée de vue, angle | 25 000 unités, 45° | code | réglage utilisateur |
| Taille de police, marges de l'écran | 10 ; 10 | code | commande ; réglage |
| État par défaut des catégories | IA : actif en jeu et en simulation, emplacement 1 ; arbre de comportement : actif en jeu, emplacement 2 ; navigation : éteint, emplacement 0 ; navigation locale : cachée ; les autres : éteintes | code (celui qui enregistre) | configuration utilisateur, par catégorie, avec « valeur par défaut » |
| Intervalle de collecte | 0 (chaque tick) ; 2 s requêtes d'environnement ; 5 s navigation | code | variable de console pour les deux dernières |
| Taille d'un morceau de données | 512 octets | code | aucune |
| Créer le gestionnaire seul | oui | code (variable de console) | variable de console |
| Journal visuel : enregistrement | éteint | code | commande, outil |
| Journal visuel : filtre de verbosité à l'enregistrement | faux | code | réglage, commande |
| Journal visuel : durée de regroupement du fichier | 1,0 s dans la configuration ; lue comme un booléen par le code | **le code l'emporte** | configuration |
| Journal visuel : compression du fichier | faux | configuration (usage `[à vérifier]`) | configuration |
| Outil du journal : distance de caméra, seuil de journal trivial, volumes de filtre | 150 ; 1 ; oui | code | réglage utilisateur |
| Dessin de débogage : interrupteur global | vrai | code | variable de console |
| Dessin de débogage : durée par défaut d'un lot | 1,0 s | code | aucune |
| Rewind Debugger : greffon | désactivé | descripteur du greffon | l'auteur l'active |
| Rewind Debugger : caméra, tri, éjection, enregistrement auto, vitesse | rejeu, par temps, faux, faux, 1,0 | code | réglage utilisateur |
| Rewind Debugger : transport serveur et client | direct | code | éditeur (non enregistré) |
| Attente des canaux au lancement | 3,0 s | code | aucune |
| Trace : canaux d'une commande de départ | processeur, GPU, image, journal, signet, capture d'écran, région | code | argument de la commande |
| Trace : queue, réserve de blocs, bloc | 4 Mio (trace complète) ; 79 Mio ; 4 Kio | code | queue : configuration et ligne de commande |
| Trace : port d'envoi | 1981 | code | argument |
| Débogueur physique : greffon, intervalle de capture complète | activé (bêta) ; 10 s | descripteur ; code | variable de console |
| Console en build livré | coupée | code | option de projet |
| Plancher et plafond du delta, ralenti | 0,0005 s et 0,4 s ; 0,0001 et 20 | **configuration** livrée (le code n'en met que si la valeur est négative) | configuration du monde |

## 6. Modèle d'exécution

- **Fil de jeu.** Il porte tout ce qui touche aux objets : collecte du Gameplay Debugger côté serveur, minuteur de choix de l'acteur, ticker des propriétés du Rewind Debugger, décompte de durée des lots de dessin, démarrage de l'enregistrement (parcours des objets).
- **Fils quelconques.** Le journal visuel écrit dans des entrées **par thread**, puis fusionne sous un verrou en lecture et écriture. La trace écrit dans des tampons locaux sans verrou sur le chemin d'écriture (`[à vérifier]` : détail de l'allocation d'un bloc quand la réserve est vide).
- **Fil de travail de la trace.** Il envoie les blocs. Sa pause entre deux envois est zéro par défaut (code ; réglable pour un processus dupliqué).
- **Fil de rendu.** Il reçoit le proxy de dessin. Chaque dessin de débogage marque l'état de rendu du lot comme sale ; le proxy copie alors **tout le tableau de segments**.
- **Processus séparé.** Insights, et le programme de lecture de la physique.
- **Éditeur et jeu.** Dans une session depuis l'éditeur, le jeu est dans le processus de l'éditeur. Un point d'arrêt arrête donc le jeu **et** laisse l'éditeur dans un état de débogage.
- **Ordre dans l'image.** Le lot de dessin se met à jour à son tick de composant. Le réplicateur collecte à son tick d'acteur. Les extensions du Rewind Debugger se mettent à jour à chaque tick de l'éditeur. L'avance d'une image se joue en fin de tick de monde.
- **Parallélisme.** La collecte des catégories est séquentielle sur le fil de jeu. Aucun système de débogage n'est parallèle par défaut.

## 7. Mémoire

- **Dessin de débogage** : un tableau de segments, de points et de maillages par lot et par monde. Chaque segment porte début, fin, couleur 32 bits, durée restante, épaisseur, priorité, identifiant de lot. Le proxy de rendu copie le tableau.
- **Journal visuel** : une entrée par propriétaire et par thread. Une forme garde ses points (vecteurs), une matrice, une description (chaîne), une couleur sur 8 bits et une valeur de 16 bits partagée entre épaisseur, rayon et grandeur de flèche. Un rayon n'a donc pas de fraction et plafonne à 65 535 (lecture du type). Aucune borne de taille de l'outil ni du fichier n'a été trouvée (`[à vérifier]`).
- **Gameplay Debugger** : copies de lignes, de formes et de paquets par catégorie active, côté serveur **et** côté client ; état de réplication par joueur.
- **Trace** : réserve de blocs de 79 Mio au plus, queue de 4 Mio en trace complète (code, réglable en configuration pour un processus dupliqué et par ligne de commande sinon), tampons de partage, cache des événements « importants ». Les compteurs d'usage de la trace sont publiés dans le suivi de mémoire du moteur.
- **Propriétés tracées** : par image, une chaîne par valeur plus ses chaînes de nom et de type, construites à la volée (allocations à l'image).
- **Indirections.** Les formes du Gameplay Debugger, les lignes du journal et les valeurs de propriété sont des listes de chaînes et de tableaux dynamiques, copiés au passage d'une couche à l'autre.

## 8. Invariants

- **INV-1** Les fonctions de dessin et le journal visuel n'existent que si le drapeau « dessin de débogage » est vrai à la compilation : vrai hors « test » et « livré », ou toujours vrai dans un build d'éditeur (code). Le journal visuel exige de plus une plateforme de bureau.
- **INV-2** Le journal visuel n'enregistre rien tant qu'on ne l'a pas lancé (code).
- **INV-3** Une catégorie du Gameplay Debugger éteinte ne collecte pas, et sa collecte n'a lieu que côté serveur pour les données répliquées.
- **INV-4** Un paquet du Gameplay Debugger au CRC inchangé n'est pas renvoyé, sauf marque « sale ».
- **INV-5** L'entrée d'un propriétaire est vidée vers les périphériques dès qu'un appel porte un horodatage plus récent.
- **INV-6** Le Rewind Debugger lit des données tracées. Il ne remet pas le monde dans l'état passé ; le jeu reste en pause.
- **INV-7** La trace ne tourne pas dans le build livré sans choix explicite et expérimental de projet.
- **INV-8** Un événement de trace n'est écrit que si son canal est ouvert.
- **INV-9** Le dessin de débogage ne fait rien sur un serveur dédié.
- **INV-10** L'avance d'une image et le pas dans le script visuel n'existent que dans l'éditeur.

## 9. Cas limites et pièges

- **CL-1 Deux appels du même propriétaire à des instants différents dans la même image.** Le journal vide l'entrée à l'arrivée du plus récent ; il ne les écrase pas. Mais l'horodatage est en secondes de monde : deux événements à des pas différents peuvent porter la même valeur si le temps n'avance pas (monde en pause), et se mêler `[à vérifier]`.
- **CL-2 Horloges différentes.** Dans l'éditeur, une horloge murale ; hors éditeur, le temps du monde. Un fichier enregistré hors éditeur ne s'aligne pas avec un autre sans horloge fournie par le jeu.
- **CL-3 Durée de lot.** Une forme sans durée, ni « persistante », entre dans un lot « d'une image » ; avec une durée, dans un lot persistant. La durée décroît avec le **delta du tick du composant** : elle suit le ralenti et la pause du monde (code). Quand la durée expire, tout le lot est reconstruit. Le moment exact où le lot d'une image est vidé n'a pas été lu `[à vérifier]`.
- **CL-4 Serveur dédié.** Aucun dessin. Le dessin d'un serveur n'apparaît chez les clients que s'ils sont dans le même processus (jeu en réseau depuis l'éditeur) et que le drapeau d'affichage est allumé ; la couleur se teinte pour distinguer (code). Un vrai serveur distant n'a que le Gameplay Debugger et le journal visuel.
- **CL-5 Clé de configuration lue avec le mauvais type.** La configuration livrée donne 1,0 s pour la durée de regroupement du fichier du journal. Le code la lit comme un booléen. La valeur réelle est un booléen converti, ou zéro (`[à vérifier]` ; code et configuration se contredisent, c'est le code qui l'emporte).
- **CL-6 Sections de configuration héritées.** La configuration livrée garde des sections d'un ancien débogueur d'IA (réplicateur, composants de menu, touches) qui ne correspondent plus aux classes actuelles. Elles sont mortes ; elles brouillent la lecture.
- **CL-7 Catégorie cachée ou désactivée.** Une catégorie « cachée » n'apparaît pas dans le menu ; elle reste atteignable par nom. Les états par défaut viennent du code qui enregistre ; l'utilisateur les surcharge dans sa configuration (activé en jeu, activé en simulation, caché, emplacement, touches), avec un mode « valeur par défaut ».
- **CL-8 Enregistrement dès le lancement.** Il bloque le fil de jeu jusqu'à 3 s. Un jeu lent à ouvrir ses canaux fait attendre le lancement.
- **CL-9 Propriétés non inscrites.** Un objet qui n'a pas été inscrit avant l'enregistrement n'a aucune propriété dans la trace.
- **CL-10 Retour sur une trace d'un autre monde.** Le Rewind Debugger choisit un monde à afficher (premier client ou jeu autonome par défaut). Un second client ou un serveur se choisit à la main.
- **CL-11 Pause du jeu et avance.** L'avance d'une image dure le temps réel écoulé depuis la dernière image, borné par la configuration livrée (0,0005 s à 0,4 s). Ce n'est pas un pas fixe.
- **CL-12 Débogage dans le processus de l'éditeur.** Un point d'arrêt gèle le jeu ; un blocage du jeu gèle l'éditeur. Un plantage du jeu emporte l'éditeur.
- **CL-13 Modification en direct.** Les changements faits dans l'éditeur pendant le jeu depuis l'éditeur sont perdus à l'arrêt, sauf si l'auteur choisit de les garder avant de s'arrêter. Aucune trace datée de la modification n'est gardée.
- **CL-14 Console absente.** En build livré, la console est coupée par défaut (code). Une commande saisie n'est pas reconnue.
- **CL-15 Plusieurs instances de trace.** Le port d'envoi par défaut est 1981 (code). La trace part en réseau vers l'hôte nommé ; l'authentification n'a pas été lue `[à vérifier]`.

## 10. Coûts observés

Constats de lecture. Rien n'est mesuré.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Balayage de tous les pawns pour choisir l'acteur | travail inutile | toutes les 10 ms tant que l'outil est actif, même si rien ne bouge | nombre de pawns |
| Collecte par catégorie active, chaque tick par défaut | travail inutile | côté serveur, pour chaque joueur qui a l'outil | joueurs × catégories actives |
| Compression zlib des paquets > 512 octets | travail inutile | à chaque changement de paquet | taille des données |
| Réplication de texte et de formes sur le réseau du jeu | I/O | par tick de catégorie | formes, joueurs |
| Dessin de débogage : état de rendu sale à chaque appel, copie complète du tableau par le proxy | indirection, allocation | à chaque image où l'on dessine | nombre total de segments du lot |
| Décompte de durée des segments : parcours linéaire par tick | travail inutile | chaque tick, lignes persistantes comprises | nombre de segments, même inchangés |
| Une capsule, une sphère : plusieurs segments chacune | allocation | par forme dessinée, selon le nombre de côtés demandé | formes × côtés |
| Journal visuel : verrou en lecture et écriture pour les redirections et pour la fusion | verrou | par appel (redirection), par changement d'horodatage (fusion) | threads et propriétaires |
| Journal visuel : entrée globale fusionnée sous verrou en écriture | verrou | à chaque nouvel instant par propriétaire | propriétaires actifs |
| Instantané d'état d'un propriétaire à la création de l'entrée | travail inutile | à chaque nouvelle entrée | propriétaires × instants |
| Propriétés tracées : export texte de chaque propriété de chaque objet inscrit | allocation, travail inutile | chaque image, sur le fil de jeu | objets × propriétés |
| Attente de l'ouverture des canaux au lancement | thread | une fois, jusqu'à 3 s | — |
| Parcours de tous les objets de monde au lancement de l'enregistrement | travail inutile | une fois, sur le fil de jeu | objets |
| Événement de trace : écriture dans un tampon local | allocation (bloc), I/O | par événement, canal ouvert | événements par image |
| Envoi des blocs de trace par un fil de travail | thread, I/O | en continu quand connecté | débit d'événements |
| Queue de 4 Mio et réserve de 79 Mio | mémoire | trace complète, toujours réservée | — |
| Aucune borne lue pour le fichier du journal visuel ni pour la base de l'outil | I/O, mémoire | session longue | durée d'enregistrement |
| Capture complète de la physique toutes les 10 s, écarts entre | I/O | pendant l'enregistrement | taille du monde physique |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `DBG-F1` | « Rembobiner » ne rend pas l'état | le Rewind Debugger lit des événements tracés, le jeu reste en pause, des extensions posent des poses | impossible de reprendre le jeu depuis le passé, d'essayer « et si », ou de lire une valeur qui n'a pas été tracée | hors liste (proche de D12 : retour dans le temps non pensé avec la simulation) | haute |
| `DBG-F2` | Il faut préparer ce qu'on veut voir avant d'enregistrer | l'enregistrement des propriétés ne couvre que les objets inscrits à l'avance | le bogue passe sans trace ; l'auteur relance et recommence | hors liste | haute |
| `DBG-F3` | Propriétés tracées en texte, à chaque image, sur le fil de jeu | un ticker à intervalle zéro exporte chaque propriété en chaîne et l'envoie avec des identifiants de chaînes | coût en objets × propriétés par image ; l'auteur limite ce qu'il suit | D4, D16 | haute |
| `DBG-F4` | Dessin : reconstruction du lot entier à chaque appel | chaque dessin marque l'état de rendu sale ; le proxy copie tout le tableau de segments ; un parcours linéaire décompte les durées | le coût suit le nombre de segments, même immobiles ; les lignes persistantes coûtent à chaque tick | D16, D4 | haute |
| `DBG-F5` | Dessin sans catégories | un interrupteur global et des paramètres par appel (durée, épaisseur, profondeur) | impossible d'allumer « les contacts » sans « les rayons » ; chaque équipe invente ses interrupteurs | hors liste | moyenne |
| `DBG-F6` | Les outils disparaissent du jeu livré et de plusieurs plateformes | le dessin et le journal visuel dépendent d'un drapeau « hors test et livré » ; le journal visuel exige en plus le bureau ; le Gameplay Debugger est coupé en « test » | un bogue vu chez un joueur ou sur console se diagnostique sans ces outils ; les équipes recopient le dessin pour le garder | hors liste | haute |
| `DBG-F7` | Cinq interrupteurs de compilation, cinq matrices | un drapeau pour le dessin, un pour le journal visuel, un pour le Gameplay Debugger (et son cœur et son menu), un pour la trace, un pour la physique, un pour les statistiques | impossible de dire d'un coup ce qu'un build contient ; un projet compile sans le savoir des outils partiels | hors liste | moyenne |
| `DBG-F8` | Le Gameplay Debugger est une surimpression, sans sortie lisible par programme | il dessine du texte et des formes ; il n'y a pas de lecture des données | une IA ou un outil ne lit pas ce que l'outil montre ; il faut une capture d'écran | hors liste (règle n°3) | haute |
| `DBG-F9` | Le Gameplay Debugger se pilote au clavier | touches du pavé numérique, apostrophe, plus, moins (code) ; commandes de console pour quelques gestes | inutilisable sur manette, sur toucher, sur portable sans pavé | hors liste | moyenne |
| `DBG-F10` | Choix de l'acteur par balayage de tous les pawns toutes les 10 ms | minuteur local qui parcourt chaque pawn | coût proportionnel aux pawns, même immobile ; seuls les pawns se choisissent par le regard | D16 | moyenne |
| `DBG-F11` | Étendre demande du code natif et une recompilation | catégories, extensions et macros du journal s'écrivent en C++ ; seules les variables de console s'ajoutent sans recompiler | un créateur de jeu ne montre pas ses propres données sans outils de build | D10 | haute |
| `DBG-F12` | Le temps du journal visuel est en secondes de monde, ou en horloge murale | deux horloges selon l'éditeur ; pas de numéro de pas | impossible d'aligner le journal avec un rejeu, ou avec un autre processus, sans horloge fournie | hors liste | moyenne |
| `DBG-F13` | Le journal visuel n'a pas de borne lue | le fichier et la base de l'outil grossissent tant qu'on enregistre | une session longue remplit le disque ou la mémoire `[à vérifier]` | hors liste | moyenne |
| `DBG-F14` | Une forme perd de l'information | couleur sur 8 bits, rayon en entier de 16 bits | couleurs approximées ; rayons sans fraction | hors liste | basse |
| `DBG-F15` | Un format et un outil par domaine | trace (Insights), ancien fichier de statistiques (déprécié en 5.8 au profit de la trace), profileur CSV, fichier du journal visuel, enregistrement de la physique, texte de statistiques à l'écran | pas de frise commune entre profil, formes et messages ; chaque outil a son lecteur | hors liste | haute |
| `DBG-F16` | Le ralenti et l'avance changent la simulation | le ralenti multiplie le delta du monde ; l'avance d'une image dure le temps réel écoulé ; borne de delta de 0,0005 s à 0,4 s | observer un bogue de physique au ralenti peut le faire disparaître | D3 | haute |
| `DBG-F17` | Points d'arrêt réservés au script visuel et à l'éditeur | l'infrastructure ne couvre que les graphes ; le code natif passe par un débogueur de plateforme | pas d'arrêt sur une valeur du monde, ni sur un événement, sans écrire du script | D9 | moyenne |
| `DBG-F18` | Le jeu depuis l'éditeur partage le processus avec l'éditeur | l'arrêt, le blocage et le plantage du jeu touchent l'éditeur | le débogage d'un blocage gèle l'outil qui le montre | D11 | haute |
| `DBG-F19` | Données du serveur voyageant par le réseau du jeu | le Gameplay Debugger réplique texte et formes par le canal d'acteurs | le débogage change le trafic observé ; il échoue en cas de congestion `[à vérifier]` | D12 | moyenne |
| `DBG-F20` | Console en texte libre, sans schéma | variables et commandes se tapent ; la sortie est du texte ; plus de huit mille déclarations de variables et plusieurs centaines de commandes (comptage approximatif) | aucune lecture typée par un outil ni par une IA ; des variables « tricherie » masquées selon la cible | hors liste (règle n°3) | moyenne |
| `DBG-F21` | Trace réseau sans authentification lue | envoi vers un hôte et un port par commande ; aucune vérification de jeton lue | un jeu de développement joignable envoie sa trace à qui est nommé `[à vérifier]` | hors liste | moyenne |

## 12. Comportements discutables à ne pas reproduire

- **Le débogage dans le mode de jeu de l'éditeur seulement.** L'avance d'une image et les points d'arrêt n'existent que par historique d'architecture : l'éditeur et le jeu partagent un processus.
- **Un « pas » qui est une image.** L'avance d'une image dure le temps réel écoulé. C'est un héritage du pas variable.
- **Le texte avec balises de couleur dans les chaînes.** C'est une commodité de l'affichage ; une donnée lisible par programme n'a pas de couleur dans sa chaîne.
- **Des sections de configuration d'un outil disparu.** La configuration livrée garde des noms de classes qui n'existent plus.
- **L'état par défaut d'une catégorie donné par celui qui l'enregistre.** Chaque module décide seul ; l'utilisateur surcharge ensuite. Le défaut devrait être déclaré, vérifiable, et visible sans lire le code.
- **Les tricheries qui changent le monde.** « Détruire tous les acteurs », « fantôme », « dieu » agissent sans enregistrement ni retour ; ce sont des actions de jeu invisibles à l'historique.
- **Une clé de configuration à faute d'orthographe lue avec le mauvais type.** C'est un accident, pas un choix.
- **Le débogage qui passe par le réseau du jeu** pour joindre un serveur : le serveur envoie ses données comme du gameplay.
- **Un format par sujet.** C'est l'héritage de dix ans d'ajouts, pas un parti pris.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Catégories avec emplacements et états par défaut.** Un joueur allume ce qu'il veut en un geste. Le choix se garde d'une session à l'autre, par nom. Les défauts se surchargent sans toucher au code.
- **On ne paie que ce qu'on regarde.** Le Gameplay Debugger ne collecte que les catégories actives, pour l'acteur choisi, et seulement pour le joueur qui l'a demandé. Chaque catégorie a son intervalle (2 s pour les requêtes d'environnement, 5 s pour la navigation).
- **Le choix de l'acteur par le regard.** On vise, on voit. L'éditeur peut aussi y envoyer la sélection.
- **Marche en réseau.** Les données se calculent chez le serveur, qui sait, et s'affichent chez le client. Le journal visuel de chaque côté se rapproche par identifiants de session.
- **Journal visuel : un modèle de données riche.** Texte, segments, chemins, flèches, sphères, boîtes, cônes, cylindres, **capsules**, maillages, convexes, repères, histogrammes, événements nommés, blocs binaires. Chaque donnée porte une catégorie et une verbosité.
- **Un instantané d'état à la création de chaque entrée** et une redirection d'un enfant vers son parent : on lit l'histoire d'un objet, pas d'un composant.
- **Filtres puissants.** Catégorie, verbosité, nom, classe, recherche dans le texte, **volumes de filtre posés dans le niveau** (on ne voit que ce qui se passe dans la zone).
- **Horloge synchronisée dans l'éditeur** entre serveur et client du même processus.
- **Le Rewind Debugger : une frise par objet, une lecture dans les deux sens, une vitesse, une caméra qui rejoue, un monde au choix** (client ou serveur), des fichiers ouvrables après coup, une API d'extension (pistes, vues).
- **Insights : un seul format de capture pour le processeur, le GPU, la mémoire avec piles, les chargements, le réseau, les tâches.** Il se lit en direct ou sur fichier. Des signets et des régions se posent. Des jeux de canaux se choisissent par nom.
- **La capture après coup.** La queue de 4 Mio permet d'écrire les derniers instants, **une fois le problème vu**. C'est la barre sur ce point.
- **Le débogueur de physique enregistre une capture complète puis des écarts**, toutes les 10 s par défaut. Le chargement de deux enregistrements côte à côte (client et serveur) vient de la documentation publique, pas de la lecture `[à vérifier]`.
- **Le dessin de débogage est simple à appeler** (une ligne), avec durée, épaisseur et priorité de profondeur, et un interrupteur global qui vide ce qui reste.
- **L'affichage de débogage par acteur** montre les propriétés d'un acteur par catégories qu'on bascule, pour l'acteur visé.
- **Points d'arrêt du script visuel complets** : entrer, passer, sortir, nœud courant, pile de traces.
- **Garder les changements de la simulation.** L'auteur peut régler le monde en jeu et reporter le résultat dans le niveau.
- **Les variables de console ont des priorités de source** (code, configuration, console) : on sait qui a le dernier mot.

## 14. Exigences et questions pour le design

Chaque exigence se rattache à un défaut ou à un point de la barre. Elle ne dit pas comment.

### Exigences

- **EX-1** Le moteur doit enregistrer des formes, des messages et des mesures **par numéro de pas de simulation**, avec l'heure murale en champ à part. (`DBG-F12`)
- **EX-2** Le moteur doit pouvoir **remettre le monde dans l'état d'un pas passé et reprendre le jeu**, pas seulement le montrer. Le rejeu exact et le retour en arrière de P1 sont la base. (`DBG-F1`)
- **EX-3** Un auteur doit pouvoir voir les formes, les messages et les valeurs de **n'importe quel pas passé**, sans avoir choisi à l'avance ce qu'il voulait voir. (`DBG-F2`, `DBG-F3`)
- **EX-4** Une donnée de débogage doit être **un enregistrement typé**, lisible par commande, par l'éditeur et par une IA. Le texte à l'écran n'est qu'une vue. (`DBG-F8`, `DBG-F20`)
- **EX-5** Le dessin de débogage doit être **par catégories**, allumables une à une, avec un coût nul à l'état éteint (arguments non construits). (`DBG-F5`)
- **EX-6** Le coût du dessin doit suivre ce qui **change**, pas le nombre total de formes persistantes. Une forme immobile n'a aucun coût de reconstruction ni de décompte. (`DBG-F4`)
- **EX-7** Une catégorie, une vue, une extension de l'éditeur doit pouvoir être **déclarée par un créateur de jeu**, en Rust du projet ou en données, sans recompiler le moteur. (`DBG-F11`)
- **EX-8** Chaque module déclare ses vues de débogage avec : nom stable, phrase d'explication, catégorie de dessin, coût annoncé allumé et éteint, présence par sortie. L'état par défaut est lisible sans lire le code. (§12, `DBG-F7`)
- **EX-9** Les sorties « développement », « test » et « production » (DEC-113) doivent avoir **un seul tableau** qui dit, pour chaque outil, ce qui est compilé et ce qui est allumé. (`DBG-F7`, `DBG-F6`)
- **EX-10** Les outils doivent marcher sur **toutes les plateformes** de la liste de DEC-148, pas seulement sur le bureau. (`DBG-F6`)
- **EX-11** Les outils de développement doivent se piloter **sans clavier** : manette, toucher, commande, MCP, UTCP. (`DBG-F9`)
- **EX-12** Le coût du choix de l'objet à examiner ne doit pas croître avec le nombre d'objets à chaque cycle quand rien ne change. Le choix couvre tout objet, pas seulement ceux qui bougent. (`DBG-F10`)
- **EX-13** Un enregistrement de débogage doit être **borné** (taille, durée) par un réglage déclaré avec un défaut, et dire quand il perd des données. (`DBG-F13`)
- **EX-14** Un seul format d'enregistrement et un seul axe de temps pour les mesures, les formes, les messages et les poses. Les lecteurs spécialisés lisent ce format. (`DBG-F15`)
- **EX-15** Une **capture après coup** doit exister : garder en mémoire les derniers instants, et les écrire quand l'auteur voit le problème. Son coût et sa borne sont déclarés. (§13)
- **EX-16** Le ralenti et le pas à pas doivent agir sur **le pas de simulation fixe** et ne jamais changer le résultat. Le pas à pas s'étend au jeu livré en sortie « test ». (`DBG-F16`)
- **EX-17** Allumer un outil ne change jamais la simulation. Une partie rejouée avec toutes les catégories allumées doit donner les mêmes empreintes (DEC-144).
- **EX-18** Les actions qui modifient le monde (détruire, déplacer, régler) doivent être des **commandes datées du pas**, annulables, qui se rejouent. (§12, tricheries)
- **EX-19** Un point d'arrêt doit pouvoir porter sur **une valeur du monde** et sur **un événement**, évalué à la frontière du pas, sans écrire de code. (`DBG-F17`)
- **EX-20** Le jeu en cours d'exécution depuis l'éditeur est un **processus enfant** (D11) : l'arrêt ou le blocage du jeu ne gèle pas le panneau qui l'examine. (`DBG-F18`)
- **EX-21** Les données d'un serveur distant doivent voyager sur **le fil de commandes** (jeton, portées), pas sur le canal de jeu. (`DBG-F19`, `DBG-F21`)
- **EX-22** Le multijoueur doit se déboguer **par défaut** (DEC-136) : les deux pistes côte à côte, les empreintes, le pas où deux mondes divergent.
- **EX-23** L'éditeur doit montrer **tout objet**, ses composants et leurs champs, d'après la réflexion, et suivre un changement par abonnement, au plus un message par pas et par abonné.
- **EX-24** Les valeurs modifiables à la main dans l'éditeur pendant le jeu doivent pouvoir **se reporter dans la scène** par une commande, et se voir dans l'historique.
- **EX-25** Les coûts annoncés (dessin allumé, journal allumé, trace allumée, photos) doivent être **mesurés par un banc** avant de figer un défaut. Aucun chiffre de cette spec n'est une mesure.
- **EX-26** Avant d'adopter une technique de rejeu, de trace ou de compression, on vérifie les brevets (DEC-332).

### Questions

- **Q-1** Que promet « revenir dans le temps » à un créateur : seulement **voir** le passé, ou **le reprendre avec un changement** ?
- **Q-2** Quel est l'**axe de temps commun** des mesures, des formes, des messages et du rejeu : le numéro de pas, l'heure murale, ou les deux ?
- **Q-3** Un **point d'arrêt sur une valeur du monde** entre-t-il dans ce chantier, ou seulement dans le code de jeu (029) ?
- **Q-4** Une **capture après coup** tourne-t-elle par défaut en sortie de développement, ou reste-t-elle un choix de l'auteur ?
- **Q-5** Les outils de développement se pilotent-ils **à la manette et au toucher** dans le jeu, ou par commande et clavier seulement ?
- **Q-6** À partir de quel chantier un outil se **connecte-t-il à un jeu sur un autre appareil** (téléphone, console) ? Et à un serveur en ligne ?
- **Q-7** Le **débogage d'un jeu exporté au web** (sortie « test » dans un navigateur) entre-t-il dans ce chantier ?
- **Q-8** Une catégorie de débogage se **déclare en données seulement** (formes, tableaux, graphes), ou aussi en code Rust du projet ?

## 15. Limites de cette spec

**Ce que la lecture corrige dans l'étude du 2026-11-18.**

- Le journal visuel n'écrase pas les appels du même propriétaire à la même image. Il garde une entrée par thread puis la fusionne ; il vide l'entrée quand l'horodatage avance. Le risque réel est l'horodatage en secondes de monde (`DBG-F12`).
- Le dessin de débogage et le journal visuel sont coupés des builds « test » et « livré » : confirmé. Mais en « test », les macros d'enregistrement de débogage passent directement par la trace, car la trace est compilée hors build livré sur les plateformes de bureau et Android.
- Le Rewind Debugger **ne rembobine pas l'état**. L'étude disait « on rembobine pour voir l'animation » : c'est une relecture de données tracées.
- Les outils d'Unity et de Godot, de Bevy et de Roblox ne sont pas relus ici. Ils restent des sources de l'étude.

**Non lu ou incertain.**

- L'interface d'Insights (panneaux, recherche, découverte des sessions) ; le coût réel par événement de trace ; ce qui arrive quand la réserve de blocs est pleine.
- La durée apparente d'une forme du journal visuel entre deux entrées ; le format exact du fichier ; l'usage de l'option de compression de ce fichier.
- Les débogueurs propres à l'animation (au-delà du Rewind Debugger), à l'audio, aux foules, aux particules.
- L'existence du réplicateur du Gameplay Debugger avant l'activation.
- L'authentification d'une trace envoyée sur le réseau.
- Le comportement de la pause et de l'avance d'une image dans un jeu autonome (hors éditeur).
- Aucun programme n'a été lancé. Aucune mesure n'a été faite.
- Les brevets sur les techniques de rejeu, de trace et de compression ne sont pas passés en revue ici (DEC-332). La recherche web est une étape à part (DEC-323).

**Dépend d'autres specs.** La physique (027) pour le dessin et le rejeu par îlot ; le réseau (028) pour les mesures de bande passante et la prédiction ; le code de jeu (029) pour la sentinelle, les points d'arrêt natifs et le rechargement ; le jeu livré (023) pour les rapports de plantage.

## 16. Actions et états pilotables

Les noms de commandes et de variables sont écrits en mots, pas en identifiants.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou couper le Gameplay Debugger | action | touche, commande de console | partiel | la touche est le chemin prévu ; quelques commandes existent |
| Basculer une catégorie par numéro ou par nom | action | touche du pavé, commande de console | partiel | par nom ou par sous-chaîne possible |
| Choisir la ligne de catégories (suivante, précédente) | action | touches, commandes | partiel | |
| Choisir le joueur local comme acteur | action | commande de console | oui | |
| Choisir un acteur au regard ou au clic | action | minuteur local, éditeur | non | pas de commande pour désigner un acteur nommé `[à vérifier]` |
| Taille de police du débogueur | réglage | commande de console, configuration utilisateur | oui | clampée de 1 à 100 (code) |
| Touches, emplacements, états par défaut des catégories | réglage | configuration (éditeur de réglages) | partiel | surcharge par catégorie |
| Portée de vue (distance 25 000, angle 45°) | réglage | configuration utilisateur | partiel | |
| Intervalle de collecte d'une catégorie | réglage | variable de console (EQS, navigation) ; code sinon | partiel | zéro par défaut pour les autres catégories |
| Lire ce que montre le Gameplay Debugger | lecture | aucun | non | trou majeur (`DBG-F8`) |
| Lancer, arrêter l'enregistrement du journal visuel | action | commande de console, outil | oui | en éditeur : mémoire ; ailleurs : fichier |
| Bloquer toutes les catégories sauf une | action | commande de console | oui | |
| Filtrer par verbosité à l'enregistrement | réglage | commande de console, réglages | oui | faux par défaut (code) |
| Lire les entrées du journal visuel | lecture | outil, fichier binaire | partiel | pas de lecture par commande |
| Volumes de filtre du journal | réglage | acteur placé dans le niveau | non | éditeur |
| Lancer, arrêter, pauser l'enregistrement de trace | action | commandes de console | oui | |
| Choisir les canaux, un préréglage de canaux | réglage | commandes, ligne de commande | oui | défaut : processeur, GPU, image, journal, signet, capture d'écran, région |
| Écrire un instantané de la queue en mémoire | action | commande de console | oui | fichier ou hôte |
| Poser un signet, ouvrir ou fermer une région | action | commande de console, code | oui | |
| Taille de la queue, pause du fil d'envoi | réglage | configuration (processus dupliqué), ligne de commande | partiel | 4 Mio ; zéro ms |
| Lire l'état de la trace (mémoire, canaux) | lecture | commande de console | oui | sortie texte |
| Lancer, arrêter l'enregistrement du Rewind Debugger | action | outil, commande de console | partiel | une commande pour lancer, l'adresse d'hôte par commande |
| Aller à un instant, lire, lire à l'envers, pas | action | outil | non | éditeur seulement |
| Mode de caméra, tri des pistes, éjection, enregistrement automatique, vitesse | réglage | configuration utilisateur | partiel | défauts : rejeu, par ordre d'apparition, faux, faux, 1,0 |
| Transport des données de rembobinage (direct, serveur de traces, relais) | réglage | éditeur | non | non enregistré par conception |
| Dessin de débogage : interrupteur global | réglage | variable de console | oui | vrai par défaut (code) |
| Dessiner une forme | action | code seulement, quelques fonctions exposées au script visuel | non | trou : pas de commande pour tracer une forme |
| Effacer les dessins persistants | action | code, variable de console (vidage à la coupure) | partiel | |
| Drapeaux d'affichage (collision, bornes, navigation, volumes…) | réglage | commande de console, menu | partiel | certains figés en jeu livré |
| Affichage de débogage par acteur et catégories | réglage | commande de console, menu | partiel | sortie texte à l'écran |
| Groupes de statistiques à l'écran, copies de statistiques dans le journal | action | commandes de console | partiel | texte |
| Ralenti | action | tricherie, script, commande | oui | change le pas de simulation (`DBG-F16`) |
| Pause, avance d'une image | action | éditeur, commande de console | partiel | avance : éditeur seulement |
| Éjecter le joueur, caméra de débogage | action | éditeur, tricherie | partiel | |
| Tricheries (dieu, fantôme, détruire, voir un acteur…) | action | console avec tricheries actives | oui | hors jeu livré ; non annulable |
| Point d'arrêt, entrer, passer, sortir, continuer | action | éditeur | non | script visuel seulement |
| Modifier une valeur d'un objet du jeu | action | panneau de détails de l'éditeur | non | perdu à l'arrêt, sauf si gardé |
| Garder les changements de la simulation | action | éditeur | non | |
| Début et arrêt de l'enregistrement de la physique, intervalle de capture complète (10 s) | action, réglage | commandes de console, variable de console | oui | |
| Lire une variable ou lancer une commande | action | console, ligne de commande, fichiers de configuration | oui | texte libre, pas de schéma |

**Trous que le moteur Rust ne doit pas reproduire.** Lire ce que le Gameplay Debugger montre ; désigner un acteur nommé ; tracer une forme par commande ; lire le journal visuel par commande ; pas à pas et rembobinage hors éditeur ; modification de valeur sans trace.

**Valeurs figées dans le code qui gênent.** Le paquet de 512 octets du Gameplay Debugger ; l'intervalle de 10 ms du choix d'acteur ; l'attente de 3 s au lancement du Rewind Debugger ; la queue de 4 Mio, la réserve de 79 Mio et le bloc de 4 Kio de la trace (réglables seulement en partie) ; la pile de 1 024 échantillons du débogueur de script ; les 25 000 unités et 45 degrés de la portée de vue (réglables) ; la couleur sur 8 bits et le rayon sur 16 bits du journal visuel ; la durée par défaut de 1,0 s d'un lot de dessin ; le plafond de 20 et le plancher de 0,0001 du ralenti (configuration). La règle n°4 interdit de les figer.
