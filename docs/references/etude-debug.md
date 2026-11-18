# Étude : le débogage pour les créateurs de jeux

Étude de recherche et développement (DEC-140), écrite le 2026-11-18. Elle ne contient ni design, ni spec, ni code.

**Marques.** Chaque affirmation porte une marque :

- **source** : lue dans le dépôt, ou sur une page web citée en fin d'étude ;
- **inférence** : mon raisonnement pour notre moteur, à contester ;
- **non vérifié** : vu dans un résumé, une page illisible, ou de mémoire. À contrôler avant d'en faire une règle.

**Dates.** Les pages de documentation des moteurs sont des pages « vivantes », sans date de publication lisible : elles ont toutes été consultées le 2026-11-18 et valent pour les versions courantes à cette date. Les sources datées le disent (rr 2014, présentation d'Insomniac 2012). **non vérifié** pour la version exacte de chaque page.

**Aucun chiffre de cette étude n'est une mesure de notre moteur.** Les chiffres cités viennent des sources nommées ; les budgets de la partie 3 sont des propositions à mesurer. Aucune commande de build, de banc ou de git n'a été lancée. Aucune requête web ne contenait le nom du mainteneur, du projet ni un détail du dépôt.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 La demande

Demande du mainteneur : « on doit avoir un système de debug aussi très performant même sur les jeux ; il faut prévoir tous les outils pour les créateurs de jeu, [...] voir les éléments dans leur capsule, leur position, et toutes les informations ; je sais pas trop comment font les autres apps pour toute la partie debug mais on doit le prévoir également ». **source**

La question : quels outils de débogage faut-il, comment les autres les font, et que doivent prévoir dès maintenant les designs de P1 pour ne pas avoir à les refaire ?

### 1.2 Ce que le dépôt prévoit déjà

C'est beaucoup. La plupart des pièces existent sous un autre nom.

Règles et décisions :

- **PIL-4** (`docs/regles/09-tout-pilotable.md`) : tout état observable se lit par commande : scène, entités, composants, assets, réglages, métriques, journaux, captures d'image. **source**
- **PIL-12** : un client s'abonne aux événements au lieu d'interroger. **PIL-10** : un client absent ne coûte rien, aucune allocation de plus dans les systèmes chauds. **source**
- **PIL-13 et DEC-132** : une IA peut jouer, mettre en pause, avancer d'un pas, ralentir, enregistrer et rejouer à l'identique ; la sortie « production » n'embarque rien de cela. **source**
- **DEC-113** : le module `link` (le fil par lequel un outil se connecte au jeu) est présent mais éteint dans la sortie « test », retiré dans la sortie « production ». **DEC-101** : une fonctionnalité non choisie n'est pas dans le jeu livré, choisie mais éteinte elle ne coûte rien. **source**
- **DEC-136** : tout est multijoueur par défaut, le solo est un serveur local ; **DEC-137** : un serveur de simulation sans fenêtre (P9b) ; **DEC-141** : la machine de référence est un plancher, jamais un plafond. **source**

Designs de P1 (déjà soumis) :

- **Journal** (`core.md` §3.5, crate `t3dd_journal`) : anneaux sans verrou, lecture par `journal.read`, sujet `journal.record`, mise en forme à la lecture. **source**
- **Profilage** (`workspace.md` §3.2, crate `t3dd_profiling`, livrée en P0) : zones processeur, noms de threads, interface de zones GPU, pour Tracy ; coût nul sans la feature. `core.md` §9 : commande `profiling.status`, modes `off`, `full`, `on_demand`. **source**
- **Ordonnanceur** (`ordonnanceur.md` §3.17, §3.20) : compteurs, durées, sonde. **source**
- **Réflexion** (`ecs.md` §3.14) : une description statique de chaque type, partagée par les commandes, les réglages, la scène, l'inspecteur de l'éditeur et le réseau. Elle porte déjà bornes, unité, drapeaux `saved`, `replicated`, `read_only`, `entity_ref`, `world_position`, et une « empreinte de forme » ; les textes d'aide ne sont présents qu'avec la feature `descriptions`. **source**
- **Détection de changement** (`ecs.md` §3.6) ; **empreintes par composant** du monde (`ecs.md` §3.17, `World::fingerprint_components`) ; **retour en arrière** (`frame.resim.run`, option `rollback`), **deux pistes liées** (`frame.pairing.*`, qui rend les empreintes des deux mondes), **historique des pas** (`frame.history.read`), pause et pas à pas (`frame.pause`, `frame.step`). **source** : `ecs.md`, `frame.md` §9.
- **Rejeu exact** (`frame.md` §3.11) : le résultat de la simulation ne dépend ni de l'écran, ni du ralenti, ni du nombre de workers ; test `replay_is_exact_across_rates`. **source**
- **Commandes** (`commandes.md`) : une déclaration, trois surfaces ; événements et abonnements (§3.7) ; sécurité (§3.9) ; module `link` ; accès distant chiffré conçu mais refusé en P1. **source**
- **Modules et marques** (`core.md` §3.6) : la marque `only_in` a trois valeurs (développement, test, production). **source**

### 1.3 Ce qui manque

Après recherche dans `docs/design/` et `docs/plan/` : **inférence**

- une interface de **dessin de débogage** commune (formes dans le monde) ;
- un **enregistreur visuel** (journal de formes et de décisions daté par pas) ;
- la définition de **ce qu'un enregistrement de partie contient** ;
- des **vues de débogage déclarées par module** ;
- un **flux d'observation** pour l'inspecteur (suivre un composant qui change, sans interroger en boucle) ;
- une **règle de coût pour ce qui est allumé** (le dépôt n'en a que pour ce qui est éteint) ;
- des **outils de désynchronisation** côté interface (les empreintes existent, pas l'outil qui les compare dans le temps).

Côté Unreal, `docs/specs/pilotage-et-automatisation.md` cite Trace / Unreal Insights ; aucune spec du dépôt ne couvre le Gameplay Debugger, le Visual Logger ni le Rewind Debugger. Les specs disent que le rewind de la physique d'Unreal a été « greffé après coup » (`physique.md`, PHY-F13) : un défaut à éviter, pas un modèle. **source**

---

## 2. L'état de l'art, outil par outil

Pour chaque outil : ce qu'il montre, ce qu'il coûte éteint, s'il marche sur un jeu livré ou à distance, ses faiblesses.

### 2.1 Unreal (pour comparer)

**Gameplay Debugger.** Une surimpression sur la vue de jeu : personnages, contrôleurs d'IA, arbres de comportement, requêtes d'environnement, perception, maillage de navigation. On vise un ennemi, on bascule les catégories au pavé numérique. Cinq catégories par défaut, cinq de plus pour des données de projet ; seules les catégories allumées sont répliquées, ce qui économise la bande passante. Il marche dans l'éditeur, en simulation, en jeu autonome et chez un client en réseau. La page ne dit pas s'il existe dans un jeu livré ; son exemple de code est entouré de gardes qui l'excluent des builds « Shipping » et « Test ». Faiblesses : étendre demande du C++ ; les données ajoutées sont répliquées et coûtent de la bande passante. **source** (documentation Epic, lien en §8)

**Visual Logger.** Il enregistre l'état du jeu au fil du temps et le rend dans l'éditeur, en direct ou après coup. Trois sortes de données : des photos d'acteur (une par image), des messages, des formes de débogage (segments, boîtes, sphères, cônes, cylindres, **capsules**, maillages, flèches), qui peuvent durer plusieurs images. Une barre de temps permet de revenir voir l'état à un instant. Les appels « disparaissent de la compilation » dans les builds qui ne le supportent pas. Faiblesses : plusieurs appels du même acteur dans la même image s'écrasent ; le texte n'apparaît que dans l'image où il a été écrit ; la page ne dit pas s'il marche en jeu livré. **source** C'est le modèle le plus proche de ce que décrit le mainteneur (voir les éléments, leur capsule, leur position, toutes les informations, avec une barre de temps). **inférence**

**Dessin de débogage dans le monde, « show collision », commandes « stat ».** Les fonctions de dessin sont coupées de la compilation dans les builds « Shipping » et « Test » : le drapeau `ENABLE_DRAW_DEBUG` y vaut faux, selon des messages de développeurs du forum d'Epic ; plusieurs recopient l'interface pour la garder, signe que le besoin existe aussi en jeu livré. **source** (forum, donc indirect). Le contenu exact de `show collision` et de `stat` n'a pas été lu : je les cite de mémoire comme des interrupteurs de console en texte libre, sans schéma. **non vérifié** ; cela rejoint le constat de la spec `pilotage-et-automatisation.md` (la console est du texte libre). **inférence**

**Unreal Insights.** Capture de télémétrie à haut débit : processeur et GPU, mémoire (chaque allocation), réseau, chargements d'assets, interface, cuisson, audio ; en fichier ou en direct depuis un jeu qui tourne. Le serveur de traces a « un impact minimal », sans chiffre sur la page. **source** Faiblesse probable : un format et un outil par domaine, qui s'additionnent. **non vérifié**

**Chaos Visual Debugger.** Enregistre une simulation physique et relit son état, dans l'éditeur ou en programme séparé, sur la machine, une machine distante ou une plateforme connectée ; la version 1.2 charge plusieurs enregistrements à la fois (un client et un serveur côte à côte). **source** Le détail image par image n'a pas été lu. **non vérifié**

**Rewind Debugger.** On enregistre un segment de jeu et on le rembobine pour voir l'animation : pistes sur une ligne de temps, curseur qu'on glisse, panneau de détails synchronisé. Il demande le greffon Animation Insights et de marquer à l'avance les nœuds à surveiller ; les traces sont des fichiers ouverts ensuite dans Insights. Faiblesse : il faut préparer ce qu'on veut voir avant d'enregistrer. **source** (résultat de recherche, page non lue en entier)

**Network Profiler.** Page illisible ; Networking Insights est cité comme l'outil réseau d'Insights. **non vérifié** pour le reste.

### 2.2 Unity

- **Physics Debugger** : fenêtre qui montre les colliders par type, avec filtres, dessinés par-dessus la géométrie. **source**
- **Frame Debugger** : les événements de rendu d'une image, parcourus un par un, avec leur géométrie et leur shader ; il se branche aussi sur un jeu déjà compilé. **source**
- **Profiler** : se connecte à un appareil sur le réseau ou branché ; modules, profilage « profond », Memory Profiler, Profile Analyzer. Le détail et le surcoût n'ont pas été lus. **source** pour l'existence, **non vérifié** pour le reste.
- **Fenêtre Hiérarchie du paquet Entities** : liste les entités de chaque monde, recherche par nom, identifiant ou composant, trois modes (création, exécution, mixte) ; le choix d'une entité l'envoie dans l'inspecteur. **source**
- **Gizmos et `Debug.DrawLine`** : pages en erreur 404. De mémoire, ils ne s'affichent que dans l'éditeur et les builds de développement. **non vérifié**
- Faiblesse commune : ce sont des fenêtres d'éditeur ; l'usage sur un jeu livré passe par un build de développement. **inférence**

### 2.3 Godot

- **Arbre de scène distant** : quand le jeu tourne depuis l'éditeur, le panneau Scène offre les modes Distant et Local ; Distant inspecte et modifie les nœuds du jeu en marche. La page ne dit pas s'il marche sur un jeu exporté. **source**
- **Formes visibles** : une option dessine collisions, rayons, chemins, maillages de navigation et formes d'évitement dans le jeu en cours. **source**
- **Débogueur** : pause, pas à pas, points d'arrêt (mot-clé `breakpoint` dans le script). **Profileur** : temps d'image, de physique, par fonction, « inclusif » et « propre » ; éteint par défaut parce que « coûteux » ; pas de C#. **source**

### 2.4 Bevy (Rust et ECS : le plus proche de nous)

- **Gizmos** : dessin « en mode immédiat » : un système prend le paramètre `Gizmos` et appelle `gizmos.line(...)`. Formes : arcs, flèches, cercles, croix, grilles, boîtes arrondies, cadres de caméra, boîtes englobantes, texte en traits. Chaque groupe se configure à part (`GizmoConfig<T>`) ; un module « retenu » existe pour ce qui doit durer. La page parle d'un cycle collecter, propager, effacer, ce qui suggère des tampons par image ; coût et manière d'éteindre : rien. **source** pour les fonctions, **inférence** pour les tampons.
- **`bevy_remote`** : protocole JSON-RPC sur HTTP pour lire et modifier un monde en marche : requête d'entités avec composants, lecture, insertion, retrait, modification d'un champ par chemin, **observation avec suivi des changements** (`+watch`), ressources, événements, schéma de types. Aucun transport par défaut ; la page ne parle ni d'authentification ni d'adresse d'écoute. **source**
- **`bevy-inspector-egui`** (greffon communautaire) : fenêtre dans le jeu qui montre entités, ressources et assets d'après la réflexion ; son interface change d'une version à l'autre. **source**
- Faiblesses : l'inspecteur en jeu est dans le même processus (il coûte au jeu) ; le protocole distant n'a ni sécurité ni enregistrement du temps. **inférence**

### 2.5 Roblox

- **Developer Console** (F9) : marche pendant un jeu en ligne réel. Onglets : journal (bascule client / serveur, ligne de commande), mémoire (par catégorie, instantanés du tas de scripts comparables), réseau, profileur de scripts. La vue serveur est réservée au propriétaire et aux membres autorisés ; la vue client est visible par tout joueur. **source**
- **MicroProfiler** : découpe chaque image en tâches du moteur sur une chronologie. Sur mobile on l'allume dans les réglages puis on ouvre l'adresse de l'appareil dans un navigateur du même réseau ; sur serveur, via la console, durée limitée (60 images au plus). On peut ajouter ses étiquettes ; il produit des fichiers qu'on compare. Surcoût : non dit. **source**
- Leçon : c'est le seul exemple lu où des outils de débogage sont **dans le produit livré**, derrière un droit d'accès, avec une vue serveur ; ce qu'ils offrent est volontairement limité (journal, mémoire, réseau, profil), jamais le dessin de formes. **inférence**

### 2.6 Outils d'analyse hors moteur

- **RenderDoc** : capture une image de rendu pour rejouer chaque appel. Une interface « dans l'application » déclenche la capture depuis le jeu ; elle s'écrit sur disque après la fin de l'image. **source**
- **PIX** : aucun résultat lisible. **non vérifié** (le dépôt ne peut pas l'exécuter : machine de référence Apple).
- **Débogueur Metal (Xcode)** : capture d'image par un bouton, compteurs GPU par passe, éditeur de shaders avec performance par ligne, rechargement du shader ; Metal System Trace (Instruments) pour la durée. La partie débogueur vient d'Apple ; Metal System Trace de pages tierces. **source** / **source tierce**
- **Tracy** : profileur de zones et d'échantillons en temps réel, à la nanoseconde, connexion distante ; processeur, GPU (dont Metal et WebGPU), mémoire, verrous, captures d'écran jointes aux images ; liaisons tierces pour Rust. Surcoût par zone : **8 à 18 ns** d'après des messages de l'auteur et l'historique du dépôt ; un chiffre plus bas (2,25 ns) circule, contesté ; matériel non précisé. **source** (secondaire). Un mode « sur demande » n'enregistre que quand un client est connecté (FAQ ancienne). **source** Le dépôt l'a choisi en P0. **source**
- **Superluminal** : profileur par échantillonnage (8 à 40 kHz selon les sources), commercial, voit aussi le code tiers ; PlayStation et Xbox. **source** Pas de mobile selon un message de forum. **source** (forum)
- **Insomniac** (présentation 2012 sur la refonte de ses outils : infos visibles à l'exécution, connexion au jeu en marche, menu de débogage) : titre seulement, contenu non lu. **non vérifié**. **Remedy** : aucun document trouvé. **non vérifié**
- **Rerun** : bibliothèque de journal visuel : l'application journalise des données typées (points, images, transformations) vers un visionneur local ou distant, ou des fichiers `.rrd` ; visionneur natif et web, la version web est limitée à environ 2 Gio et un seul fil. **source** Le modèle de temps (« timelines ») : **non vérifié**.
- **rr et Pernosco** : rr enregistre l'exécution d'un programme pour la rejouer en arrière ; surcoût en général moins de 1,5x pour des programmes peu parallèles (objectif moins de 2x) ; processeurs x86 avec compteurs matériels, pas ARM ni Mac. Pernosco : Linux x86-64, C, C++, Rust. **source** Conséquence : sur Apple ils ne servent pas ; notre retour dans le temps doit venir de notre propre rejeu. **inférence**
- **Hot reload et inspecteur vivant** : pas de recherche à part. **non vérifié** ; le dépôt prévoit du code rechargé en pleine partie « quand P7 le permet » (DEC-132). **source**
- **Rejeu à grande échelle** : un GDC sur le rejeu d'Overwatch existe (titre seul, contenu payant) ; un résumé tiers dit que son ECS et un mouvement très déterministe permettent de reproduire l'état. **source tierce**, **non vérifié** pour le détail.
- **Désynchronisation** : les bibliothèques de retour en arrière de style GGPO (en Rust : `ggrs`) comparent une empreinte du monde par pas entre joueurs pour dire le pas exact où deux machines divergent, et offrent un essai local qui rejoue pour vérifier le déterminisme. **source** (documentation de crate)

### 2.7 Ce qu'on retient

| Tendance | Qui | Pour nous |
|----------|-----|-----------|
| Le dessin de débogage est coupé de la compilation en jeu livré | Unreal (forum) | oui, avec une porte pour la sortie « test » |
| Les formes se rangent par catégories qu'on allume | Gameplay Debugger, groupes de gizmos Bevy | oui |
| Un journal visuel daté avec barre de temps | Visual Logger, Rerun | oui, bâti sur notre rejeu |
| L'inspecteur vit sur la réflexion | Bevy, Godot | oui, déjà prévu |
| Un protocole d'observation à distance | `bevy_remote`, Godot | oui, via `link` |
| Profilage sur appareil par le réseau | Roblox, Tracy, Unity | oui, un client réseau suffit |
| Outils dans le jeu en ligne réel, derrière un droit | Roblox | à garder pour P9b |
| Un format par outil | Unreal | à éviter : un seul flux de mesures |
| Enregistrer un processus pour revenir en arrière | rr, Pernosco | inutilisable sur Apple ; notre rejeu le remplace |

---

## 3. Ce qui fera de nous les meilleurs

### 3.1 Les principes

1. **Une donnée de débogage est une donnée.** Une forme, un message, une mesure sont des enregistrements typés, dans des tampons bornés, lus par commande. L'affichage, l'enregistrement et l'envoi à distance consomment ces enregistrements.
2. **Allumer ne dérange pas la simulation.** Le débogage lit le monde, il ne le change pas. Ce qu'un outil écrit (modifier une valeur à la main) passe par une commande, donc par les transactions et le journal, et se rejoue. **inférence**
3. **Le coût est annoncé par vue** et mesuré. DEC-101 s'applique tel quel : non choisi, absent ; choisi mais éteint, rien.
4. **Rien d'Unreal** : les noms ci-dessous sont à nous.

### 3.2 Le dessin de débogage commun (« voir dans leur capsule »)

Le mainteneur veut, pour un personnage, sa capsule, sa position, sa direction, sa vitesse, son état ; pour un projectile, sa trajectoire ; pour une zone, son volume. C'est du dessin de formes dans le monde plus du texte attaché. **inférence**

Forme proposée (nom de travail `debug_draw`, crate de bas niveau au-dessus des maths) : **inférence**

- **Formes** : point, segment, ligne brisée, flèche, repère à trois axes, cercle, sphère, **capsule**, boîte alignée ou orientée, cône, cylindre, cadre de caméra, grille, maillage fil de fer, texte dans le monde (ancrage, taille écran fixe), texte en surimpression. Même liste que les gizmos de Bevy et le Visual Logger. **source**
- **Des données, pas des appels de dessin.** Chaque appel écrit un petit enregistrement (forme, paramètres, couleur, durée en pas, catégorie, entité liée facultative) dans un tampon que le rendu lit plus tard. Aucun appel ne touche le GPU.
- **Tampons par pas.** Un tampon d'écriture par worker (un écrivain par anneau, sans verrou, comme les anneaux du journal), publié à la frontière du pas. Une forme porte le numéro de pas ; « une image » disparaît au pas suivant, « N pas » reste. Cela donne en même temps le mode immédiat et le mode retenu de Bevy. Appuyé sur `core.md` §3.4 et §3.5.
- **Catégories** : un nom (`physics.contacts`, `ai.target`, `net.prediction`), un réglage `debug.draw.<catégorie>.enabled` éteint par défaut, couleur et échelle réglables (règle n°4). Une catégorie éteinte se teste avant de construire les arguments.
- **Coût éteint** : une lecture atomique par catégorie avant toute construction d'argument (macro qui n'évalue les arguments que si la catégorie est allumée). À mesurer. **non vérifié** (aucun chiffre pour Rust ici).
- **Coût en « production »** : rien. Les macros se compilent en rien sans la fonctionnalité de développement, comme le Visual Logger. **source** pour le principe. Le contrôle de présence existant (`project.module.check_presence`, `core.md`) vérifie qu'aucun symbole n'est resté. **source** pour le contrôle, **inférence** pour son usage ici.
- **À ne pas confondre** : des formes **dans le jeu livré** (carte tactique, visée d'artilleur) sont du rendu de jeu, pas du débogage ; elles passent par le module de rendu des lignes. Sinon on retombe sur le détour par recopie des développeurs d'Unreal. **inférence**
- **Pour le code de jeu** (P7) : mêmes macros, mêmes catégories ; compilées à vide en production.
- **Commandes** : liste des catégories avec état et coût, allumer, éteindre, vider, **lire les formes d'un pas en JSON** (une IA vérifie ce qui est dessiné sans voir l'image), capturer l'image (PIL-4 : « les captures d'image »). Attention aux noms : la grammaire de `commandes.md` §9.3 n'admet que ses verbes (`read`, `list`, `set`, `clear`, `export`…) ; `dump` et `capture` n'y sont pas, et la liste ne s'allonge que par amendement. **source**

Défauts à éviter : appels du même objet qui s'écrasent (Visual Logger : chaque forme a son enregistrement) ; texte d'une seule image (la durée est un paramètre) ; C++ obligatoire pour étendre (chez nous une catégorie se déclare par données).

### 3.3 L'inspecteur vivant et l'accrochage à distance

- **Ce qu'on lit** : entités d'un monde (recherche par nom, identifiant, composant, comme la Hiérarchie d'Unity), composants et champs par la réflexion, ressources, systèmes (durée, ordre, accès), réglages avec provenance, événements. **inférence**
- **Ce qu'on écrit** : seulement par commande, avec essai à blanc et annulation (PIL-9). Une valeur changée à la main est une commande de jeu datée du pas : elle se rejoue. Avantage possible sur Godot et Bevy dont la modification distante n'est pas décrite comme rejouable ; je n'ai lu aucune page qui dise le contraire. **inférence**
- **Observation sans interrogation** : un abonnement du genre `+watch` de Bevy sur une entité, une requête ou un composant, appuyé sur la détection de changement (`ecs.md` §3.6) et PIL-12 ; au plus un message par pas et par abonné, regroupé. **inférence**
- **Aucun coût sans client** : même engagement que PIL-10 et le test `no_link_thread_when_off` de `commandes.md`. **source**
- **À distance** : par `link` (socket locale, jeton obligatoire, portées). Le design refuse l'accès hors de la machine en P1 (« conçu, non livré »). Il faudra le lever pour un appareil et pour un serveur dans le nuage (P9b). Proposition : décider dès P1 que le protocole du fil est le même (`t3dd.link.v1`) et que seul le transport change. **source** pour l'état, **inférence** pour la proposition.
- **En production** : Roblox livre une console derrière un droit. **source** Pour nous, la sortie « production » n'embarque pas `link` (DEC-113). Un accès d'exploitation à un serveur en ligne (P9b) serait un module distinct, à portées. **inférence**
- **Plusieurs mondes** (DEC-136) : l'inspecteur choisit un monde. **inférence**
- À éviter : un inspecteur dans le processus du jeu qui lui coûte (celui de Bevy) : chez nous l'éditeur est un autre processus (P8), l'inspecteur « dans le jeu » est un module facultatif ; l'absence de contrôle d'accès (page `bevy_remote` muette) : le jeton de `link` s'applique. **inférence**

### 3.4 L'enregistreur visuel et le retour dans le temps

Deux outils différents, à ne pas mélanger :

1. **Le journal visuel** (Visual Logger, Rerun) : on regarde ce qui s'est passé, formes et messages de chaque pas, sans refaire tourner le jeu.
2. **Le retour dans le temps** : on revient à un pas, on regarde l'état exact, on reprend, éventuellement avec un changement. Il repose sur le rejeu exact.

Ce qu'il faut enregistrer pour le retour dans le temps. Le rejeu est exact par construction (`frame.md` §3.11) : mêmes entrées, même cadence, même graine, mêmes maths → même monde. **source** Donc : **inférence**

| À enregistrer | Pourquoi |
|---------------|----------|
| cadence de simulation, version du moteur | un relevé rejoué à une autre cadence est refusé (`frame.md`) |
| graine et réglages de départ | le monde initial |
| chaque commande de jeu, datée du pas et attribuée à un joueur | DEC-132 et DEC-136 |
| les commandes de débogage qui changent le monde | ce sont des commandes aussi |
| des photos du monde, une toutes les N secondes (N réglable) | ne pas resimuler depuis le début ; la plus grosse part |
| une empreinte du monde tous les M pas | détecter une divergence ; les empreintes par composant existent (`ecs.md` §3.17) |
| les valeurs d'environnement non déterministes lues par la simulation | le rejeu les retrouve (`frame.md`) |

À ne pas enregistrer : l'image rendue, les formes de débogage, les mesures GPU, le journal. Tout cela se recalcule en refaisant tourner la simulation (formes, journal) ou n'appartient pas à la simulation (rendu). **inférence** : c'est ce que permet un rejeu exact, je ne l'ai vu écrit nulle part. La preuve se fait par un test : rejouer depuis une photo redonne les mêmes formes que la partie d'origine.

**Aller à un pas** : prendre la photo la plus proche avant, la restaurer, resimuler jusqu'au pas visé, allumer les catégories voulues. La photo du monde de DEC-136 (retour en arrière pour la prédiction) est la même brique, et `frame.resim.run` existe déjà. **source**, **inférence** pour la réutilisation. Un anneau de photos récentes pour le retour immédiat, plus des photos espacées sur disque pour les longues parties.

**Journal visuel de longue durée**, sans resimuler : un anneau de formes et de messages par pas, écrit si besoin dans un fichier, format à nous, lisible par commande. Rerun montre le principe mais son visionneur web est limité en mémoire. **source** À décider : un visionneur à nous dans l'éditeur (P8, « l'interface est un client comme les autres ») plutôt qu'une dépendance externe. **inférence**

**Une IA** peut ainsi lancer une partie, la mettre en pause, avancer d'un pas, lire les formes du pas, changer une valeur, rejouer, comparer deux empreintes : DEC-132 dans sa forme complète. **inférence**

**À ne pas répéter** : Unreal a greffé le rewind de sa physique après coup, resimulation partiellement désactivée (specs, PHY-F13) ; chez nous le rejeu exact est un contrat de la frame (`FRM-F5`). **source**

### 3.5 Les profileurs

Un seul flux de mesures, plusieurs vues. Tracy, Insights et le MicroProfiler montrent tous : chronologie de zones par fil, compteurs, tracés. `t3dd_profiling` est déjà bâti pour Tracy. **source**

| Domaine | Ce qu'on veut voir | Déjà là | À prévoir |
|---------|--------------------|---------|-----------|
| processeur | zones par fil, durée de chaque système et nœud d'un pas, retard des pas | Tracy (P0) ; compteurs de l'ordonnanceur | lecture par commande des durées par système ; marque de pas |
| GPU | durées par passe | interface de zones GPU (P0) | P2 : implémentation Metal ; capture |
| mémoire | par étiquette, par monde, pics | `memory.*` | instantanés comparables (Roblox, **source**) |
| réseau | octets par canal, message, entité ; retard ; prédictions corrigées | rien | un flux de mesures alimenté par les canaux ; simulateur de mauvaises conditions |
| chargement | durée de chaque asset, ordre, attente | rien | un canal de mesures, comme Insights |

- Tracy sur demande : mesure présente mais n'écrivant rien sans client en sortie « test » ; ni zone ni tracé en « production ». **inférence**
- Un **petit bloc de compteurs toujours présent** (images par seconde, durée du pas, mémoire) même en production, réglage éteint par défaut, une écriture par pas ; Roblox montre que le besoin existe (mémoire client et ping en haut de la console). **inférence** / **source**
- `link` et le profileur sur le même chemin réseau, à débit borné, jamais sur le fil de rendu. **inférence**
- **Capture GPU** : RenderDoc a une interface dans l'application ; Metal a le bouton de capture dans Xcode. **source** Sur la machine de référence c'est le débogueur Metal qui compte ; une commande demanderait la capture à l'outil du système. Le déclenchement par programme côté Metal : **non vérifié**.
- Aucune lecture GPU qui bloque l'image (règle AGENTS.md) : les durées GPU arrivent avec un retard de quelques images. **source** (règle), **inférence** (retard)

### 3.6 Les vues de débogage par système

Chaque module déclare, dans son `declare` (`core.md` §3.6), des **vues** : nom stable (`physics.collision_shapes`), ce qu'elle montre en une phrase (pour l'éditeur et pour une IA), catégorie de dessin et panneau liés, réglages avec défauts, **coût annoncé** allumée et éteinte, mode particulier requis, présence en sortie « test ». L'éditeur construit son menu « Débogage » en lisant ce catalogue, comme il lit les commandes ; le test de parité (PIL-11) échoue si une vue n'a pas de commande. **inférence**, appuyée sur PIL-1, PIL-11 et P3b. **source** pour ces règles.

Vues attendues, par chantier : **inférence**

| Chantier | Vues |
|----------|------|
| P2 | durées GPU par passe, images perdues, latence entrée → image |
| P3 | volumes de culling, niveaux de détail choisis, boîtes englobantes, instances visibles |
| P5 | formes de collision (dont les **capsules**), contacts, normales, articulations, îlots endormis, rayons ; le brief de P5 prévoit déjà un affichage de débogage dans la vue 3D, pause et pas à pas (**source**) |
| P6 / P6b | cellules chargées ; squelettes, poses, ragdoll (DEC-133), zones d'interface, sons actifs |
| P7 | pile d'appels du code de jeu, variables, points d'arrêt, code rechargé |
| P10 | lumière indirecte, ombres, ciel |

### 3.7 Éditeur, mode Play, multijoueur

- Un panneau par vue, ancré comme les autres (P3b : points d'accroche pour les chantiers suivants). L'éditeur ne fait que des commandes (PIL-3) : tout ce qu'il montre se lit aussi au terminal, par MCP et UTCP. **source**
- Le mode Play de P8 est un jeu lancé comme processus, piloté par un flux d'état (`commandes.md` §3.1) ; la même connexion porte inspecteur, vues, profil et barre de temps (pause, pas à pas, ralenti, « aller au pas N », marques d'événements). **source** pour le flux, **inférence** pour l'ensemble.
- **Multijoueur** : c'est là que le débogage est le plus dur. Deux pistes côte à côte (solo : serveur et client locaux, DEC-136 ; `frame.pairing.*` existe) ; **fantômes** dans la vue du client (monde prédit plein, monde confirmé transparent, flèche de l'écart, catégorie `net.prediction`) ; journal des retours en arrière (pas de départ et d'arrivée, raison, durée) ; **désynchronisation** : empreinte tous les M pas, le pas de divergence se trouve, la photo précédente permet de resimuler des deux côtés et de comparer composant par composant, comme font les bibliothèques de retour en arrière en Rust (**source**). Le déterminisme n'étant pas le défaut (DEC-136, `math.deterministic` optionnel), l'empreinte compare ce qui doit être égal (monde autoritaire contre monde confirmé du client), pas tout. **inférence**
- **Mauvaises conditions simulées** (retard, gigue, perte, réordonnancement) par commande, pour reproduire un bogue réseau sans réseau. **inférence**, **non vérifié** pour la forme exacte.
- **Réseau mesuré** : octets par canal, type de message, entité, joueur ; Networking Insights le fait pour Unreal ; Roblox ne montre que les appels web. **source**
- **Serveurs de production** (P9b) : métriques et journaux en lecture seule, par portées ; enregistreur de rejeu à la demande pour une partie signalée. **inférence**

### 3.8 Ce qui existe dans chaque sortie

| Capacité | Développement | Test | Production |
|----------|---------------|------|------------|
| dessin de débogage | oui | oui (catégories éteintes) | **absent** |
| journal du moteur | tous niveaux | oui | niveaux limités |
| journal visuel | oui | à la demande | absent |
| inspecteur et commandes `link` | oui | présent, éteint au lancement (DEC-113) | **absent** |
| profil CPU / GPU | oui | présent, sur demande | absent |
| compteurs minimaux | oui | oui | réglage, éteint par défaut |
| enregistrement et rejeu | oui | oui | un relevé d'entrées peut rester si le jeu le veut (fonction de jeu, pas de débogage) |
| retour dans le temps, capture GPU, outils de désynchronisation | oui | oui | absent |

Les lignes `link` découlent de DEC-113 (**source**) ; le reste est une **inférence**.

### 3.9 Budgets proposés

Aucun chiffre n'est mesuré : ce sont des propositions à porter dans les designs puis à mesurer sur la machine de référence. **non vérifié**

| Situation | Budget proposé | Ce qui le prouve |
|-----------|----------------|------------------|
| module absent (production) | 0 octet de code, 0 symbole | `project.module.check_presence` |
| présent, tout éteint | une lecture atomique par catégorie et par appel ; aucune allocation ; aucun thread | test d'allocation (C-2), banc `bench/debug-off` |
| dessin allumé, une catégorie | proportionnel aux formes, sans verrou | banc `bench/debug-draw` |
| inspecteur connecté | au plus un message par pas et par abonné ; ne retarde jamais un pas | banc `bench/commandes-latence` étendu |
| journal visuel allumé | borné par une part de la mémoire (comme `journal.rings_max_bytes`, **source**) | test de borne |
| profil connecté | 8 à 18 ns par zone (Tracy, **source** secondaire) | banc avec et sans client |
| photos pour le retour dans le temps | fréquence réglable ; l'écriture ne bloque pas la frame | banc de photo |

Règle de fond : **un outil de débogage allumé ne change jamais le résultat de la simulation** (sinon le bogue disparaît quand on le regarde). Le rejeu exact en donne le test : une partie rejouée avec toutes les catégories allumées donne les mêmes empreintes. **inférence**, appuyée sur `FRM-F5`.

### 3.10 Les dix recommandations les plus importantes

1. Un seul dessin de débogage (capsules, boîtes, flèches, texte), en données dans des tampons par pas, catégories allumables une à une, compilé à vide en production.
2. Un inspecteur vivant sur la réflexion, par commande, avec abonnement aux changements (au plus un message par pas et par abonné).
3. Un seul protocole de fil (`link`) pour l'éditeur, le terminal, l'IA, l'appareil et le serveur ; seul le transport change, plus tard.
4. Un enregistrement de partie défini : cadence, graine, commandes datées, photos, empreintes ; on ne stocke ni image, ni formes, ni journal.
5. Le retour dans le temps bâti sur notre rejeu exact et la photo du monde de DEC-136, puisque rr et Pernosco ne tournent pas sur Apple.
6. Un journal visuel avec barre de temps, visionneur à nous dans l'éditeur (P8).
7. Un seul flux de mesures pour tous les profileurs, Tracy sur demande, plus un petit bloc de compteurs réglable en production.
8. Chaque module déclare ses vues de débogage avec un coût annoncé ; l'éditeur construit son menu depuis ce catalogue.
9. Multijoueur : fantômes prédit / confirmé, journal des corrections, empreinte tous les M pas, mauvaises conditions simulées.
10. Une règle testée : allumer un outil ne change jamais la simulation ; trois sorties (développement, test, production) avec un contenu écrit pour chacune.

---

## 4. Ce que les designs de P1 doivent prévoir dès maintenant

Les sept designs de P1 sont soumis ; les ajouts ci-dessous sont des **places réservées**, pas des fonctionnalités. Pour chacun : ce qui y est déjà (vérifié dans les designs le 2026-11-18), et ce qui manque.

| # | Design et section | Déjà là | À prévoir |
|---|-------------------|---------|-----------|
| 1 | `core.md` §3.1 (crates) et §3.6 (modules) | marque `only_in` (développement / test / production) ; contrôle de présence | une famille « débogage » : une crate de bas niveau pour les formes et les vues, qui se **compile à vide** quand le module est absent ; une crate de plus à faire accepter |
| 2 | `core.md` §3.5 (journal) | enregistrements, anneaux, `journal.record` ; aucun champ d'entité ni de pas relevé | un **sujet facultatif** (handle d'entité, numéro de pas) pour afficher les messages sur l'objet et les ranger dans le journal visuel ; sinon changer le format plus tard |
| 3 | `core.md` §9 et `workspace.md` §3.2 (profilage) | zones, `profiling.status`, modes | ouvrir l'interface à des **compteurs et tracés** avec étiquette de domaine (processeur, GPU, mémoire, réseau, chargement) ; lecture des compteurs par commande (PIL-4) |
| 4 | `ecs.md` §3.14 (réflexion) | bornes, unité, `read_only`, `entity_ref`, empreinte de forme ; textes sous la feature `descriptions` | les attributs **d'affichage** de l'inspecteur : « ne pas afficher », forme d'affichage (couleur, angle, longueur) ; l'empreinte de forme sert déjà à détecter une description changée (rechargement de code), à confirmer |
| 5 | `ecs.md` §3.6 (détection de changement) | suivi des changements | un mode **lecteur observateur** : un abonné de débogage lit les changements sans devenir lecteur de gameplay ; l'inspecteur est un argument pour garder le suivi par objet |
| 6 | `frame.md` §3.11 (rejeu) et §3.15, `ecs.md` §3.17 | rejeu exact, photo du pas, `frame.resim.run`, `frame.history.read`, empreintes par composant, `frame.pairing.status` | **définir ce qu'un enregistrement contient** (tableau de §3.4) ; donner à la photo deux usages écrits (prédiction et retour dans le temps) ; une empreinte tous les M pas (M réglable) au contrat du pas ; écrire que le débogage n'écrit rien dans l'état simulé |
| 7 | `frame.md` §3.9 (publication par pas) | publication de l'état affiché | publier les **tampons de débogage** par le même mécanisme ; une forme porte son numéro de pas |
| 8 | `commandes.md` §9.3 (grammaire) et §3.7 (événements) | verbes `read`, `list`, `set`, `clear`, `subscribe`, `export`… ; domaines du socle publiés (`CORE_DOMAINS`) ; `frame.*`, `session.export_script` | **réserver** `debug`, `inspect`, `trace`, `replay` (aucun n'est dans la liste : un domaine appartient à un module ou au socle, d'où un module `debug` qui possède `debug.*`, absent en production) ; amender la liste des verbes si `capture` ou `dump` sont voulus (sinon `export` et `read`) ; abonnement à débit borné et forme d'un **flux continu** sur le fil de `link` |
| 9 | `commandes.md` §3.9 (sécurité) | accès distant conçu, refusé en P1 | écrire que le transport levé plus tard est **le même fil** (jetons à portées), pour qu'inspecteur, profil et éditeur n'aient pas de second protocole |
| 10 | `reglages.md` §3.3 (déclaration) | aucune valeur en dur, défauts déclarés | un groupe `debug.*` et la marque « développement seulement » sur chaque réglage de débogage (la marque `only_in` existe pour les modules) |
| 11 | `ordonnanceur.md` §3.17 et §3.20 | compteurs, durées, budget d'un lot | lecture par commande de la **durée de chaque système** et du retard d'un pas sur son échéance |

Un point de procédure : ces ajouts changent des designs déjà soumis ; DEC-136 a suivi le même chemin par amendement (« ce que P1 porte avant la validation de ses designs »). **source**

---

## 5. Où le reste se range dans le plan

| Chantier | Ce qui s'y range |
|----------|------------------|
| **P2** (GPU) | rendu des formes et du texte de débogage (passe légère hors des passes de jeu) ; zones GPU sur Metal ; capture par l'outil du système ; compteurs de latence ; images perdues |
| **P3** (rendu) | vues de culling, de détail, de visibilité ; images de débogage des tampons (couleur, normales, profondeur, identifiants) |
| **P3b** (premier éditeur) | menu « Débogage » depuis le catalogue ; inspecteur sur la réflexion et `link` ; barre de temps ; panneau de profil ; sélection d'objet avec ses formes |
| **P3c** | vues des passes d'image complète (ombres, réflexions) |
| **P4** (assets) | profil de chargement, assets en mémoire, instantanés comparables |
| **P5** (physique) | formes de collision, capsules, contacts, articulations, rayons ; pause et pas à pas (déjà au plan) ; physique lisible dans la barre de temps |
| **P6 / P6b** | cellules chargées ; squelettes, poses, ragdoll, interface, sons ; rembobinage d'animation |
| **P7** (code de jeu) | macros de débogage compilées à vide en production, points d'arrêt, rechargement à chaud, variables ; sorties « test » et « production » (DEC-113) |
| **P8** (éditeur complet) | mode Play branché sur inspecteur et barre de temps ; visionneur du journal visuel ; comparaison de deux enregistrements (client et serveur) |
| **P8b / P8c** | sortie « test » dans un navigateur, à étudier ; une IA locale qui lit formes et vues (outil de développement seulement) |
| **P9 / P9b** | fantômes, corrections, empreintes, mauvaises conditions, profil réseau ; vues de serveur, accès d'exploitation à portées, relevés de parties signalées |
| **P10** | lumière indirecte, ciel, ombres virtuelles |

---

## 6. Les bancs de préparation à écrire avant de choisir

Sur la machine de référence (MacBook Pro M2 Max, Metal) seulement ; les autres plateformes restent conçues sans être mesurées.

1. **`debug-off` / `debug-draw`** : coût d'un appel de dessin éteint, puis allumé, avec le modèle d'anneaux de `core.md` §3.4 ; il tranche les budgets de §3.9. À faire avant de figer le journal et la réflexion.
2. **Photo du monde** : coût et taille d'une photo, d'une restauration, de N pas resimulés, selon la taille du monde ; décide la fréquence par défaut des photos du retour dans le temps.
3. **Observation** : latence et coût d'un abonné `+watch` sur N composants ; vérifie « au plus un message par pas ».
4. **Allumer ne change rien** : rejeu avec toutes les catégories allumées, mêmes empreintes.
5. **Capture GPU par programme sous Metal** : possible ou non, et comment (point `non vérifié`).

---

## 7. Ce qui n'est pas vérifié

- Les chiffres de Tracy (8 à 18 ns, 2,25 ns contesté) viennent de miroirs de son dépôt et de sa FAQ ; matériel non précisé ; licence non lue (la décision de P0 vaut, DEC-061).
- Gizmos et `Debug.DrawLine` d'Unity (404) ; PIX ; `show collision` et `stat` d'Unreal ; Network Profiler d'Epic ; modules du Profiler d'Unity et surcoût ; diagnostics de Bevy ; modèle de temps de Rerun ; contenu des présentations d'Insomniac, de Remedy et d'Overwatch.
- Le coût réel des tampons de dessin en Rust : aucun chiffre trouvé.
- Capture GPU déclenchée par programme sous Metal.
- Savoir si les outils de Godot et d'Unity existent dans un jeu exporté : les pages sont muettes.
- Les noms et numéros de design de la partie 4 ont été relus dans les designs le 2026-11-18 ; une section peut bouger aux amendements.
- Rerun, `puffin`, `bevy_remote` : aucune n'est recommandée comme dépendance ; si l'une l'est un jour, `deny.toml` tranche (DEC-061).

---

## 8. Questions pour le mainteneur

À poser en questionnaire (DEC-088). Ma recommandation est en premier.

1. **Une console dans le jeu livré ?** (touche pour taper une commande dans la fenêtre du jeu, menu de débogage, cheats). **Recommandation : réglable, par un module `console` que le projet choisit (DEC-101) ; présent en sortie « test », absent par défaut en « production », et un jeu qui la veut en production la choisit et la protège par un droit (comme Roblox).** Alternatives : oui toujours (coûte du code et une surface d'attaque en production) ; non jamais (ferme la porte aux jeux qui en font une fonction).
2. **Une crate de plus pour le débogage** (`debug_draw`), comme `t3dd_journal` en DEC-108 : **oui** : c'est ce qui permet de la compiler à vide.
3. **Le visionneur du journal visuel : à nous dans l'éditeur (P8), ou un outil externe ?** **Recommandation : à nous**, cohérent avec « l'interface est un client comme les autres » ; Rerun reste une référence d'étude, pas une dépendance.
4. **Un accès d'exploitation aux serveurs en ligne (P9b) à la manière de Roblox ?** **Recommandation : oui, comme module distinct à portées, décidé en P9b ; rien en P1** que le principe « même fil, transport levé plus tard ».
5. **Des compteurs minimaux (images par seconde, durée du pas, mémoire) en production ?** **Recommandation : oui, réglage éteint par défaut**, une écriture par pas.

---

## 9. Sources

Les pages de documentation ont été consultées le 2026-11-18. Les liens sont ceux de la recherche d'origine.

Unreal (base d'étude seulement) :
- Gameplay Debugger : https://dev.epicgames.com/documentation/en-us/unreal-engine/using-the-gameplay-debugger-in-unreal-engine
- Visual Logger : https://dev.epicgames.com/documentation/en-us/unreal-engine/visual-logger-in-unreal-engine
- Unreal Insights : https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-insights-in-unreal-engine
- Chaos Visual Debugger : https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-visual-debugger-in-unreal-engine
- Animation Rewind Debugger (résultat de recherche, page non lue en entier) : https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-rewind-debugger-in-unreal-engine
- Dessin de débogage et builds livrés (forum) : https://forums.unrealengine.com/t/how-can-i-use-drawdebug-functions-in-a-shipping-build/409965

Unity :
- Physics Debugger : https://docs.unity3d.com/es/Manual/PhysicsDebugVisualization.html
- Frame Debugger : https://docs.unity.com/en-us/engine/current/manual/analysis/graphics-performance-profiling/profiling/frame-debugger-window
- Profiler : https://docs.unity.com/en-us/engine/current/manual/analysis/profiler
- Fenêtre Hiérarchie des entités : https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/editor-hierarchy-window.html

Godot :
- Outils de débogage : https://docs.godotengine.org/en/stable/tutorials/scripting/debug/overview_of_debugging_tools.html
- Profileur : https://docs.godotengine.org/en/stable/tutorials/scripting/debug/the_profiler.html

Bevy :
- Gizmos : https://docs.rs/bevy/latest/bevy/gizmos/index.html
- Protocole distant : https://docs.rs/bevy/latest/bevy/remote/index.html
- `bevy-inspector-egui` (via résultats de recherche) : https://github.com/jakobhellermann/bevy-inspector-egui

Roblox :
- Developer Console : https://create.roblox.com/docs/studio/developer-console
- MicroProfiler : https://create.roblox.com/docs/studio/microprofiler

Autres :
- Tracy : https://github.com/wolfpld/tracy (surcoût via des miroirs de son dépôt et de sa FAQ, secondaire)
- RenderDoc, interface dans l'application : https://renderdoc.org/docs/how/how_capture_frame.html
- Débogueur Metal : https://developer.apple.com/documentation/xcode/metal-debugger
- Superluminal : https://superluminal.eu
- Rerun : https://www.rerun.io/docs/concepts/how-does-rerun-work
- rr : https://arxiv.org/pdf/1705.05937 et https://robert.ocallahan.org/2014/03/introducing-rr.html
- Pernosco : https://pernos.co/about/overview/
- `puffin` : https://docs.rs/crate/puffin/latest ; `tracing` et filtrage à la compilation : https://docs.rs/tracing/latest/tracing/level_filters/index.html
- Désynchronisation et retour en arrière (`ggrs`) : https://docs.rs/crate/ggrs/0.12.0/source/src/sessions/p2p_session.rs
- Insomniac, refonte des outils, 2012 (titre) : https://fr.slideshare.net/cellperformance/rebooting-the-insomniac-tools-pax-dev12
- Rejeu d'Overwatch (titre) : https://gdcvault.com/play/1024053/contactUs

Dépôt : `docs/regles/09-tout-pilotable.md`, `docs/plan/decisions.md` (DEC-101, 113, 132, 133, 136, 137, 141), `docs/design/core.md`, `ecs.md`, `frame.md`, `commandes.md`, `ordonnanceur.md`, `workspace.md`, `reglages.md`, `docs/plan/P3b`, `P5`, `P7`, `P8`, `docs/specs/pilotage-et-automatisation.md`, `docs/specs/physique.md`.
