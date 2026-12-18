# Carte de lecture du source de l'app de référence

> Quels modules lire pour quel chantier. Niveau **module** uniquement : aucun nom de
> fichier (règle n°1, §3). Les chemins précis sont dans `.ue-ref/`, hors dépôt.
> Version lue : la version 5.8 de l'app de référence.

## Par chantier

| Chantier | Spec | Modules et systèmes de l'app de référence |
|----------|------|-------------------------------------|
| P1 | `core-memoire-conteneurs` | Core : allocateurs, mémoire plateforme, suivi mémoire, conteneurs, noms internés |
| P1 | `core-taches-threads` | Core : TaskGraph, système de tâches, boucles parallèles, threads, affinité, primitives de synchronisation |
| P1 | `core-boucle-de-frame` | Launch, Engine (tick du monde, groupes de tick, minuteries), synchronisation de fin de frame de RenderCore |
| P1 | `core-modele-objet` | Le modèle objet de l'app de référence (ramasse-miettes, réflexion), Engine (Actor, Component), son ECS en survol |
| P1 | `pilotage-et-automatisation` | Core (console, ligne de commande, tests d'automatisation), commandlets, scripting Python de l'éditeur, contrôle à distance, commandes de la boîte d'interface, Messaging |
| P1 | `modules-et-compilation` | Son outil de compilation, son outil d'en-têtes, son accélérateur de compilation, gestion des modules de Core, Projects, Launch, rechargement à chaud, compilation en direct |
| P2 | `rhi` | RHI, RHICore, MetalRHI en priorité, D3D12RHI et VulkanRHI en survol |
| P2 | `render-graph` | RenderCore : thread de rendu, RDG, pool de cibles de rendu ; allocateur transitoire de RHICore |
| P2 | `shaders-et-pipelines` | RenderCore (types de shaders, bibliothèque de code), RHI (caches de pipelines), Engine (matériaux, compilation, précache de PSO), Renderer (shaders par géométrie), outils de compilation de shaders |
| P2 | `presentation-et-latence` | ApplicationCore, la boîte d'interface (routage des entrées), Engine (viewport, entrée du joueur, cadence), viewports des trois RHI, intégration basse latence, Enhanced Input |
| P3 | `renderer-scene-et-culling` | Renderer (visibilité, GPU Scene, culling d'instances, commandes de dessin de mesh, HZB), Engine (représentants de rendu, données d'instance) |
| P3 | `renderer-shading-et-eclairage` | Renderer (renderer différé, passe de base, grille de lumières, shading de la géométrie virtualisée, modèle de matière en couches et éclairage à très grand nombre de lumières en survol), Engine (matériaux au runtime) |
| P3 | `upscaling-temporel` | Renderer (TSR, interface d'upscaler tiers, vecteurs de mouvement), Engine (résolution dynamique) |
| P3 | `interface-en-jeu` | Son interface en jeu, sa boîte d'interface (cœur, rendu), Engine (viewport de jeu, widget placé dans le monde) ; à compléter : saisie de texte et méthodes de saisie, menus, glisser-déposer, arbres, styles |
| P3, P8 | `editeur` | Son éditeur (moteur d'éditeur, transactions, mode Play), LevelEditor, PropertyEditor, sa boîte d'interface (cœur, rendu) ; à compléter pour P3 : ancrage des panneaux, arbre de scène, manipulateurs, vues ; pour P8 : éditeurs d'assets, extensibilité, exports |
| P3 | `ombres-ciel-et-image` (à écrire) | Renderer (ombres projetées et leur cache, atmosphère du ciel, brouillard de hauteur et volumétrique, nuages volumétriques, translucidité, chaîne de post-traitement : exposition, tons, bloom), Engine (composants de lumière et de ciel) |
| P4 | `assets-registre-et-cook` | AssetRegistry, son modèle objet (sauvegarde de paquets), DerivedDataCache, cooker de son éditeur, IoStore, PakFile, TargetPlatform |
| P4 | `assets-chargement-et-streaming` | Son modèle objet (chargement asynchrone), Core (répartiteur d'I/O), PakFile, Engine (streaming de textures et de meshes) |
| P5 | `physique` | PhysicsCore, Engine (moteur physique, collisions), son moteur physique (interfaces, cadre d'exécution, solveur) |
| P6 | `monde` | Engine (World Partition, HLOD, instances de niveau, streaming de niveaux), Core (Large World Coordinates), Renderer en survol |
| P6 | `animation` | Engine (animation, mesh squelettique), AnimGraphRuntime, AnimationCore, Renderer (skinning, cache de skinning sur GPU), greffons d'animation en survol, ragdoll du moteur physique |
| P6 | `audio` | AudioMixer, AudioMixerCore, Engine (périphérique audio, composants, sons actifs), backends audio Apple, SignalProcessing en survol |
| P7 | `script-et-code-de-jeu` | Son modèle objet (machine de script), Engine (classes de scripts visuels, actions différées, cadre de jeu, sous-systèmes), exécution des scripts visuels, compilateur des scripts visuels en survol, Projects |
| P9 | `reseau` | Engine (pilote réseau, canaux, réplication), Net Core, Iris, Replication Graph, Network Prediction, mouvement de personnage |
| P10 | `geometrie-virtualisee` | Constructeur et outils de la géométrie virtualisée, Engine et Renderer (partie géométrie virtualisée) |
| P10 | `ombres-virtuelles` | Renderer (Virtual Shadow Maps, ombres) |
| P10 | `illumination-globale` | Renderer (éclairage global, ray tracing, champs de distance, éclairage à très grand nombre de lumières en survol), interfaces de ray tracing de RHI |
| P10 | `texturing-virtuel` | Renderer (texturing virtuel), Engine (texturing virtuel) |

## Non couvert

Systèmes de l'app de référence qu'aucune spec ne lit encore. Particules (son système de particules), terrain et végétation
ont leur chantier (DEC-139 : tous dans P6) : leur spec s'écrit au début de ce chantier.
Sans chantier : séquenceur (la question O-3 est tranchée par DEC-170 : navigation et IA ont leur chantier, dans P6) ; et localisation, plateformes en
ligne.

L'export web (P8) n'a pas de spec de l'app de référence : sa référence est Trillion3D.

## Trillion3D

Trillion3D se lit aussi : c'est la cible de l'export web et une source de notions. Ses études
sont dans le dossier de la spec de chaque sujet, sous `docs/specs/P#/` ; `docs/regles/11-trillion3d.md` dit quel design
lit laquelle.

## Observer l'app de référence en marche

Lire reste la méthode. Quand la lecture ne suffit pas à saisir un fonctionnement
d'ensemble, lancer de l'app de référence sur la machine de référence est permis (DEC-068) ; les règles
sont dans `docs/regles/06-methode-de-lecture-de-l-app-de-reference.md`. Ce qu'on y observe entre dans la spec
comme constat d'observation, en mots propres.

## Compléter une lecture

Quand un design bute sur un `[à vérifier]` ou sur une lacune déclarée en section 15 d'une
spec :

1. L'architecte formule la question précise.
2. Un agent lecteur-spec reprend la trace `.ue-ref/lecture/<systeme>.md`, lit ce qui
   manque, et **amende la spec** (pas le design).
3. La spec garde son historique : la réponse remplace le `[à vérifier]`, la section 15
   est mise à jour.

La trace locale dit ce qui a déjà été lu ; on ne relit pas tout.
