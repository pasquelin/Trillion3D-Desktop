# Carte de lecture du source de l'app de référence

> Quels modules lire pour quel chantier. Niveau **module** uniquement : aucun nom de
> fichier (règle n°1, §3). Les chemins précis sont dans `.ue-ref/`, hors dépôt.
> Version lue : UE 5.8.

## Par chantier

| Chantier | Spec | Modules et systèmes UE de référence |
|----------|------|-------------------------------------|
| P0 | `modules-et-build` | Outil de build (UBT), outil d'en-têtes (UHT), accélérateur de build (UBA), gestion des modules de Core, Projects, Launch, HotReload, Live Coding |
| P1 | `core-memoire-conteneurs` | Core : allocateurs, mémoire plateforme, suivi mémoire, conteneurs, noms internés |
| P1 | `core-taches-threads` | Core : TaskGraph, système de tâches, boucles parallèles, threads, affinité, primitives de synchronisation |
| P1 | `core-boucle-de-frame` | Launch, Engine (tick du monde, groupes de tick, minuteries), synchronisation de fin de frame de RenderCore |
| P1 | `core-modele-objet` | CoreUObject (UObject, GC, réflexion), Engine (Actor, Component), MassEntity en survol |
| P1 | `pilotage-et-automatisation` | Core (console, ligne de commande, tests d'automatisation), commandlets, scripting Python de l'éditeur, contrôle à distance, commandes d'interface de Slate, Messaging |
| P2 | `rhi` | RHI, RHICore, MetalRHI en priorité, D3D12RHI et VulkanRHI en survol |
| P2 | `render-graph` | RenderCore : thread de rendu, RDG, pool de cibles de rendu ; allocateur transitoire de RHICore |
| P2 | `shaders-et-pipelines` | RenderCore (types de shaders, bibliothèque de code), RHI (caches de pipelines), Engine (matériaux, compilation, précache de PSO), Renderer (shaders par géométrie), outils de compilation de shaders |
| P2 | `presentation-et-latence` | ApplicationCore, Slate (routage des entrées), Engine (viewport, entrée du joueur, cadence), viewports des trois RHI, intégration basse latence, Enhanced Input |
| P3 | `renderer-scene-et-culling` | Renderer (visibilité, GPU Scene, culling d'instances, commandes de dessin de mesh, HZB), Engine (représentants de rendu, données d'instance) |
| P3 | `renderer-shading-et-eclairage` | Renderer (renderer différé, passe de base, grille de lumières, shading Nanite, Substrate et MegaLights en survol), Engine (matériaux au runtime) |
| P3 | `upscaling-temporel` | Renderer (TSR, interface d'upscaler tiers, vecteurs de mouvement), Engine (résolution dynamique) |
| P3b | `interface-en-jeu` | UMG, Slate, SlateCore, SlateRHIRenderer, Engine (viewport de jeu, widget placé dans le monde) ; à compléter : saisie de texte et méthodes de saisie, menus, glisser-déposer, arbres, styles |
| P3b, P8 | `editeur` | L'app de référenceEd (moteur d'éditeur, transactions, mode Play), LevelEditor, PropertyEditor, Slate, SlateCore, SlateRHIRenderer ; à compléter pour P3b : ancrage des panneaux, arbre de scène, manipulateurs, vues ; pour P8 : éditeurs d'assets, extensibilité |
| P3c | `ombres-ciel-et-image` (à écrire) | Renderer (ombres projetées et leur cache, atmosphère du ciel, brouillard de hauteur et volumétrique, nuages volumétriques, translucidité, chaîne de post-traitement : exposition, tons, bloom), Engine (composants de lumière, de ciel et de volume de post-traitement) |
| P4 | `assets-registre-et-cook` | AssetRegistry, CoreUObject (sauvegarde de paquets), DerivedDataCache, cooker de l'app de référenceEd, IoStore, PakFile, TargetPlatform |
| P4 | `assets-chargement-et-streaming` | CoreUObject (chargement asynchrone), Core (répartiteur d'I/O), PakFile, Engine (streaming de textures et de meshes) |
| P5 | `physique` | PhysicsCore, Engine (moteur physique, collisions), Chaos (interfaces, cadre d'exécution), ChaosSolverEngine |
| P6 | `monde` | Engine (World Partition, HLOD, instances de niveau, streaming de niveaux), Core (Large World Coordinates), Renderer en survol |
| P6b | `animation` | Engine (animation, mesh squelettique), AnimGraphRuntime, AnimationCore, Renderer (skinning, cache de skinning sur GPU), greffons d'animation en survol, ragdoll du moteur physique |
| P6b | `audio` | AudioMixer, AudioMixerCore, Engine (périphérique audio, composants, sons actifs), backends audio Apple, SignalProcessing en survol |
| P7 | `script-et-code-de-jeu` | CoreUObject (machine de script), Engine (classes Blueprint, actions différées, cadre de jeu, sous-systèmes), BlueprintRuntime, compilateur Blueprint en survol, Projects |
| P9 | `reseau` | Engine (pilote réseau, canaux, réplication), Net Core, Iris, Replication Graph, Network Prediction, mouvement de personnage |
| P10 | `geometrie-virtualisee` | NaniteBuilder, NaniteUtilities, Engine (Nanite), Renderer (Nanite) |
| P10 | `ombres-virtuelles` | Renderer (Virtual Shadow Maps, ombres) |
| P10 | `illumination-globale` | Renderer (Lumen, ray tracing, champs de distance, MegaLights en survol), interfaces de ray tracing de RHI |
| P10 | `texturing-virtuel` | Renderer (texturing virtuel), Engine (texturing virtuel) |

## Non couvert

Systèmes de l'app de référence qu'aucune spec ne lit encore. Particules (Niagara), terrain et végétation
ont désormais leur chantier (DEC-139 : P6b, P6c) : leur spec s'écrit au début de ce chantier.
Sans chantier : séquenceur (la question O-3 est tranchée par DEC-170 : navigation et IA ont leur chantier, P6d) ; et localisation, plateformes en
ligne.

P8b (export web) n'a pas de spec de l'app de référence : sa référence est Trillion3D.

## Trillion3D

Trillion3D se lit aussi : c'est la cible de l'export web et une source de notions. Ses études
sont dans `docs/references/` ; `docs/regles/11-trillion3d.md` dit quel design
lit laquelle.

## Observer de l'app de référence en marche

Lire reste la méthode. Quand la lecture ne suffit pas à saisir un fonctionnement
d'ensemble, lancer de l'app de référence sur la machine de référence est permis (DEC-068) ; les règles
sont dans `docs/regles/06-methode-lecture-ue.md`. Ce qu'on y observe entre dans la spec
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
