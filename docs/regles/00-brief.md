# Brief — Nouveau moteur Rust à partir de la lecture du code de l'app de référence

> **Document d'autorité.** Texte du mainteneur, repris tel quel (seule la mise en forme
> des tableaux a été restaurée). Tous les autres documents du dépôt le précisent sans
> le contredire. En cas de conflit entre ce texte et une décision du mainteneur,
> la décision l'emporte (sous « Choix du mainteneur » de la spec du sujet) ; celles qui contredisent un MUST de ce
> texte sont inscrites ci-dessous.
>
> `<MACHINE_REF>` est résolu dans `docs/regles/08-machine-de-reference.md`.
> Les décisions prises depuis sont consignées dans les specs, sous « Choix du mainteneur ».
>
> **Amendements du mainteneur, postérieurs à ce texte et qui l'emportent sur lui :**
>
> - **DEC-141, DEC-142, DEC-148** — Règle d'or : la machine du mainteneur n'est pas une
>   référence, seulement la machine de mesure du moment. Le moteur vise toutes les
>   plateformes et tous les matériels à égalité (PC, Linux, consoles, mobiles, plusieurs
>   GPU) ; aucune fonction n'est absente parce qu'une machine ne la porte pas.
>
> - **DEC-005** — Règle n°3 : toute action du moteur est jouable depuis un terminal, par
>   MCP et par UTCP (`docs/regles/09-tout-pilotable.md`).
> - **DEC-010** — Ni script visuel, ni C++ : tout s'écrit en Rust, y compris
>   les jeux. Le « graphe visuel compilé vers WASM » de D9, de la stack et de P7 est
>   abandonné.
> - **DEC-017, DEC-018** — L'app de référence est une base d'étude et un point de comparaison, rien
>   d'autre : tout agent peut le lire, on ne fait jamais pareil, et rien dans le moteur ne
>   porte un de ses noms. La couche GPU s'appelle « gpu », plus « RHI » (DEC-027).
> - **DEC-019, DEC-028, DEC-037, DEC-057** — Trillion3D, le moteur web du mainteneur, est
>   la cible de l'export web et une source de notions (style d'interface, niveaux de
>   rendu, difficultés déjà rencontrées). Il n'est ni un modèle ni un plafond : le moteur
>   natif doit être bien plus puissant, faire mieux que l'app de référence dans tous les cas, et ne se
>   bride qu'à l'export (`docs/regles/11-trillion3d.md`).
> - **DEC-042** — Du Rust propre : aucun `unsafe`, rien qui contourne le compilateur,
>   hors de petites crates-frontière inscrites par l'agent qui conduit le chantier, après
>   la recherche sur le web et le dossier de DEC-083, que le mainteneur relit dans le
>   rapport (DEC-086).
> - **DEC-020, DEC-021** — Un jeu s'exporte en application native par une commande de
>   notre outillage Rust ; l'export vers le web est prévu, par Trillion3D.
> - **DEC-022 à DEC-025** — Un chantier P6b couvre l'animation, l'audio et l'interface en
>   jeu, que ce texte ne plaçait dans aucun chantier.
> - **DEC-026** — Les shaders s'écrivent en Slang ou en Rust, au choix, par un réglage.
> - **DEC-040** — L'éditeur est bâti sur le système d'interface du moteur, pas sur egui :
>   egui et egui_dock sortent de la stack.
> - **DEC-029** — Règle n°4 : tout est réglable, rien n'est en dur
>   (`docs/regles/10-tout-reglable.md`).
> - **DEC-060** — Trillion3D est une cible d'export, comme le serait une autre
>   plateforme : nos noms l'emportent partout, la correspondance se fait à l'export.
> - **DEC-061** — Licences : en plus de GPL et LGPL, MPL-2.0 et CDLA-Permissive-2.0 sont
>   refusées. Seules les licences permissives de `deny.toml` sont admises.
> - **DEC-062** — Chaque lot d'implémentation a son arbre de travail git et sa branche ;
>   l'implémenteur y committe, jamais sur `main`.
> - **DEC-064** — Audio : kira ou mixage maison, tranché par DEC-185 (mixage maison sur `cpal`) ; kira tire une dépendance
>   sous une licence refusée par DEC-061.
> - **DEC-063, DEC-065** — Deux chantiers s'insèrent après P3 : P3b, un premier éditeur
>   avec le socle d'interface, puis P3c, l'image complète (ombres classiques, ciel,
>   post-traitement, transparence). P8 devient l'éditeur complet et le mode Play.
> - **DEC-066** — Le format de scène se conçoit en P1, avec l'ECS.
> - **DEC-067** — Le code livré n'est pas lisible : exécutable natif sans symboles, moteur
>   en dépôt privé.
> - **DEC-068** — Lancer de l'app de référence sur la machine de mesure est permis pour comprendre un
>   fonctionnement d'ensemble.
> - **DEC-069** — L'app de référence est le minimum à faire : toujours plus d'images par seconde que
>   lui, pour une image bien plus belle. Deux critères s'ajoutent, C-10 (plancher : plus
>   que l'app de référence ; cible : le double) et C-11 (qualité d'image, mesurée).
> - **DEC-070** — Toutes les techniques les plus récentes : la liste ci-dessous est un
>   plancher ; chaque design fait l'état de l'art à sa date.
> - **DEC-071** — On ne copie pas, on s'inspire et on fait mieux, y compris à travers
>   Trillion3D : rien de ce qu'il tient de l'app de référence n'entre, ni nom, ni valeur, ni code.
> - **DEC-072** — Les maths sont communes, dans une seule crate. Sa « bibliothèque de maths
>   de Trillion3D candidate » est remplacée par DEC-122 : calcul par calcul, la forme la
>   plus rapide mesurée (glam, `wide` là où il gagne) ; la bibliothèque de Trillion3D n'est
>   pas versée, ses quatre méthodes gagnantes sont réécrites chez nous, sous nos noms.
> - **DEC-086** — Une crate-frontière n'est pas « autorisée par le mainteneur » : l'agent
>   qui conduit le chantier l'inscrit dans `tools/frontieres-autorisees.txt`, dossier fait,
>   et le rapport de chantier cite chaque inscription. Un gain de vitesse justifie un
>   `unsafe` quand une mesure montre qu'aucune voie sûre ne fait aussi bien ; alors la voie
>   la plus rapide prime (DEC-311).
> - **DEC-089** — Le travail courant se fait sur `develop` ; `main` est la branche de la CI,
>   et n'avance qu'à la fin de chaque chantier, avant la porte (là où ce texte dit `main`
>   pour le travail courant, lire `develop`).
> - **DEC-149** — La famille ReSTIR (DI, GI, PT), citée dans la section sur le rendu, est
>   écartée : des brevets accordés la couvrent. Arbre de lumières, caches de lumière en
>   espace monde, sondes et filtre à nous la remplacent.
> - **DEC-153** — Sur téléphone et tablette, le jeu livré prend l'allocateur du système,
>   non mimalloc (le MUST sur l'allocateur global vaut ailleurs).
> - **DEC-157** — La latence se mesure par les marqueurs du moteur seuls, sans capteur sur
>   l'écran ni marqueurs d'un fabricant : elle se publie comme latence mesurée par le
>   moteur, jamais de bout en bout.
> - **DEC-158** — Présentation : FIFO piloté à l'heure par défaut, MAILBOX en repli
>   visible (amende T-LAT-1) ; le MUST « jamais Fifo par défaut » ne vaut plus.
> - **DEC-175, DEC-296, DEC-346** — Le moteur physique est la bibliothèque
>   Trillion3D-Physics, le module Jolt partagé avec le moteur web. Le banc (Rapier et
>   PhysX en repère) donne les chiffres ; il ne choisit pas.
> - **DEC-185** — Audio : le mélangeur est écrit par nous sur `cpal`, sans kira ; aucun pont
>   vers FMOD ni Wwise (`docs/regles/03-techniques-de-pointe/06-a-ne-pas-faire.md`, T-NON-22).
> - **DEC-204** — Une panique dans un système du jeu livré est attrapée à la frontière du
>   système, qui est suspendu et signalé : `panic = "abort"` ne vaut pas pour le code de
>   jeu (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, T-BUILD-1 amendée, T-JEU-8).
>
> - **DEC-073 à DEC-077** — Réponses du mainteneur au questionnaire du 2026-11-16 : une
>   origine non établie est un indice permis ; la qualité d'image se mesure en P3c, P6 et
>   P10, face au rendu hors temps réel de l'app de référence ; l'allocateur de test passe par une
>   bibliothèque, à défaut par une crate-frontière dédiée ; l'export web lance le
>   compilateur de Trillion3D comme un programme séparé.
> - **DEC-322, DEC-323, DEC-366** — Il n'y a plus d'amendement : une précision s'écrit dans
>   le texte de la spec. Le mainteneur délègue à l'agent qui conduit la validation d'une
>   spec RELUE ; un sous-agent ne valide jamais.
> - **Organisation des specs (mainteneur, 2026-12-18)** — Une spec est un dossier
>   `docs/specs/P#-<chantier>/NNN-<sujet>/` ; son rapport est `rapport.md` dans ce dossier,
>   et non `RAPPORT-Px.md`.

## Rôle et objectif

Tu construis un moteur de jeu en Rust dont l'objectif est d'être plus rapide, plus
fluide et à plus faible latence que l'app de référence, avec les techniques les plus
performantes disponibles aujourd'hui. Tu as accès au code source de l'app de référence. Il te
sert de référence fonctionnelle, pas de code à traduire : tu le lis pour comprendre ce
que fait chaque système, les cas limites et les pièges, puis tu conçois la version Rust
nativement.

Machine de mesure : `<MACHINE_REF>` (CPU, GPU, RAM, OS).

## Règle n°1 — Lire, spécifier, puis concevoir (jamais traduire)

**MUST**

- Ne jamais traduire un fichier C++ ligne à ligne ou classe par classe vers Rust.
- Ne jamais copier de code, de commentaires, de noms de fichiers internes ou de
  structures de classes de l'app de référence dans le dépôt Rust.
- Pour chaque sous-système, suivre ce cycle :
  1. Lire les fichiers de l'app de référence concernés.
  2. Rédiger une spec `docs/specs/<systeme>.md` en tes propres mots : responsabilités,
     entrées/sorties, invariants, cas limites, coûts observés (threads, allocations,
     synchronisations), et défauts identifiés.
  3. Concevoir le design, dans le dossier de la spec (`docs/specs/P#-…/NNN-<systeme>/`, fichier `*-sommaire-et-validation.md` et ses parties) : l'architecture Rust cible, qui corrige
     explicitement chaque défaut listé et indique quelles techniques de la section
     « Techniques de pointe » elle applique.
  4. **STOP** : attendre ma validation du design avant d'écrire du code.
  5. Implémenter, puis mesurer contre les critères chiffrés.
- Les specs décrivent des comportements, pas du code : aucun extrait C++ dans `docs/`.

## Règle n°2 — Défauts de l'app de référence à ne pas reproduire

Chaque doc de design contient une section « Défauts évités » qui coche ces points quand
ils s'appliquent.

| # | À éviter | À la place |
|---|----------|------------|
| D1 | Graphe d'objets avec ramasse-miettes (le modèle objet de l'app de référence/GC), pointeurs partout | ECS par archétypes, handles générationnels, pas de Rc/Arc dans les données de jeu, pas de GC |
| D2 | Logique de jeu sur un thread principal unique | Ordonnanceur de tâches (work stealing) + graphe de dépendances par frame, systèmes parallèles par défaut |
| D3 | Simulation et rendu synchronisés | Pipelining : simu N+1 ‖ préparation rendu N ‖ GPU N-1 |
| D4 | Allocations dans la boucle chaude | Arènas par frame, pools, zéro allocation dans les systèmes chauds (vérifié par test) |
| D5 | Réflexion runtime lourde et macros de génération de code | Réflexion à la compilation (derive macros), métadonnées seulement là où l'éditeur en a besoin |
| D6 | Explosion des permutations de shaders, saccades de compilation des pipelines | Ubershaders + spécialisation tardive, tous les pipelines compilés au chargement, cache disque, zéro compilation en jeu |
| D7 | Rendu piloté par le CPU, un draw call par objet | Rendu piloté par le GPU (voir « Rendu ») |
| D8 | Synchronisations GPU manuelles | Render graph avec barrières automatiques, aliasing des ressources transitoires, ordonnancement async compute |
| D9 | Interpréteur de script visuel lent | Script sandboxé compilé (WASM via wasmtime), graphe visuel compilé vers WASM, jamais interprété |
| D10 | Itération lente (compilation, cook) | Hot reload du code Rust en dev, cook incrémental adressé par contenu, assets rechargeables à chaud |
| D11 | Un crash du jeu emporte l'éditeur | Mode Play exécuté dans un process enfant, connecté à l'éditeur par protocole |
| D12 | Monde ouvert et réseau ajoutés après coup | Partition du monde, coordonnées f64 et rendu relatif à la caméra, réplication dans l'ECS dès la conception |
| D13 | Chargement bloquant, désérialisation coûteuse | I/O asynchrones, formats lisibles sans désérialisation (rkyv), décompression GPU |
| D14 | Temps de compilation C++ énormes | Petites crates, génériques hors des API publiques, liaison dynamique + Cranelift + mold en dev |
| D15 | Latence d'entrée élevée, frames irrégulières | Voir « Latence et régularité des frames » |
| D16 | Travail effectué même quand rien ne change | Scène immobile = coût quasi nul (CPU et GPU), redessin à la demande dans l'éditeur |

## Techniques de pointe à appliquer

Niveaux : **MUST** = dans la première version du système · **SHOULD** = avant la fin du
chantier · **NICE** = après P10, si les mesures le justifient.

### CPU et mémoire

- MUST Données en SoA (structure de tableaux) dans l'ECS, alignement sur les lignes de
  cache, pas de faux partage entre threads (padding 64/128 octets).
- MUST SIMD sur les boucles chaudes (transformations, culling CPU, animation) via
  `core::arch` / `wide`, avec repli scalaire.
- MUST Allocateur global mimalloc, arènas par frame (bumpalo), pools par type.
- MUST Ordonnanceur conscient de la topologie : cœurs performance vs efficacité (Intel
  hybride, Apple Silicon), affinité des threads critiques (rendu, audio, physique), un
  worker par cœur physique.
- MUST Files sans verrou pour les échanges entre threads, pas de mutex sur le chemin
  d'une frame.
- MUST Simulation à pas fixe découplée du rendu, avec interpolation des transformations.
- SHOULD Grandes pages mémoire (huge pages) pour les gros tas d'assets et de l'ECS.
- SHOULD Changements d'état ECS différés (command buffers) appliqués en lot, jamais de
  changement d'archétype au milieu d'un système.

### Build release

- MUST Profil release : `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`,
  `opt-level = 3`.
- MUST Builds par niveau de CPU (x86-64-v3 pour AVX2, apple-m1+ sur Mac), sélection au
  lancement.
- SHOULD PGO (optimisation guidée par profil) à partir des scènes de banc, puis BOLT sur
  Linux.

### RHI (couche GPU)

- MUST Bindless complet : descriptor buffers / descriptor indexing (Vulkan), descriptor
  heaps (D3D12), argument buffers niveau 2 (Metal 3).
- MUST Vulkan 1.3+ : dynamic rendering, synchronization2, timeline semaphores, buffer
  device address. D3D12 : enhanced barriers. Metal 3.
- MUST Plusieurs files GPU : graphique, async compute, copie, avec synchronisation par
  timelines.
- MUST Un seul device GPU partagé par la scène et l'UI, pas de second contexte.
- MUST Cache de pipelines sur disque, préchauffé au chargement.
- SHOULD Lectures GPU→CPU toujours asynchrones (résultat utilisé une ou plusieurs frames
  plus tard), jamais d'attente bloquante.
- SHOULD Intégration RenderDoc, PIX et NVIDIA Aftermath (dumps de crash GPU).

### Rendu

- MUST Pipeline GPU-driven : culling GPU en deux passes (frustum + occlusion via HZB),
  multi-draw indirect, compaction GPU.
- MUST Géométrie en meshlets (meshoptimizer), mesh shaders + task/amplification shaders
  quand disponibles, repli compute + indirect sinon.
- MUST Visibility buffer + matériaux appliqués en passe différée (shading par
  tuiles/bins de matériaux).
- MUST Éclairage clusterisé (milliers de lumières).
- MUST Upscaling temporel maison + intégration DLSS, FSR, XeSS et MetalFX via leurs SDK,
  dernières versions disponibles.
- SHOULD Géométrie virtualisée façon de la géométrie virtualisée de l'app de référence : hiérarchie de clusters avec LOD continu,
  rastérisation logicielle des micro-triangles en compute (atomics 64 bits).
- SHOULD Ombres virtuelles (virtual shadow maps) avec mise en cache des pages
  inchangées.
- SHOULD Texturing virtuel / ressources éparses (sparse/tiled) pour le streaming de
  textures.
- SHOULD Illumination globale et réflexions temps réel : ray queries matérielles
  (DXR 1.1 / Vulkan RT / Metal RT) avec ReSTIR DI/GI et débruitage ; repli logiciel
  (champs de distance ou probes) sur les GPU sans RT matériel.
- SHOULD Variable rate shading.
- SHOULD Génération de frames (DLSS FG, FSR FG) en option, désactivée par défaut en
  compétitif.
- SHOULD Animation et skinning en compute sur GPU.
- NICE Work graphs (D3D12, et l'extension Vulkan équivalente) pour le culling et la
  génération de travail GPU.
- NICE Compression neuronale de textures et matériaux neuronaux (cooperative vectors)
  quand le matériel le permet.

### Latence et régularité des frames

- MUST Mode de présentation Mailbox (ou Immediate + limiteur), jamais Fifo par défaut ;
  flip model DXGI sous Windows, CAMetalLayer configuré pour faible latence sous macOS.
- MUST 2 frames en vol maximum, réglable.
- MUST Entrées brutes (raw input), lues le plus tard possible ; late latching de la
  caméra (matrice mise à jour juste avant la soumission GPU).
- MUST Limiteur de FPS précis (attente active fine + timer haute résolution), pacing
  régulier.
- MUST NVIDIA Reflex et AMD Anti-Lag 2 intégrés.
- MUST Aucune compilation, allocation système ou I/O bloquante pendant une frame.
- SHOULD Thread audio dédié à faible latence, buffers courts.

### I/O et assets

- MUST io_uring (Linux), DirectStorage avec décompression GPU GDeflate (Windows),
  Metal IO (macOS).
- MUST Formats runtime lisibles sans désérialisation (rkyv), assets cookés adressés par
  leur contenu, streaming par priorité de distance et de visibilité.

### Réseau

- SHOULD Transport QUIC (quinn) ou UDP maison, compression delta des états, réplication
  par intérêt (zones), prédiction client et réconciliation ; rollback en option pour les
  jeux compétitifs.

## Stack imposée

**MUST** (sauf justification chiffrée dans un doc de design)

- Maths : glam
- Fenêtrage / entrées : winit, gilrs, entrées brutes natives par OS si winit ne suffit
  pas
- RHI : couche fine maison, bindless d'abord, sur ash (Vulkan), windows-rs (D3D12),
  objc2-metal (Metal). wgpu autorisé comme backend de compatibilité/web, pas comme
  socle.
- Shaders : Slang (une source, tous les backends)
- Géométrie : meshoptimizer
- Textures : KTX2 + Basis Universal
- Import : gltf
- Physique : Jolt via bindings, branché sur l'ordonnanceur de tâches du moteur (pas son
  propre pool de threads)
- Audio : kira (ou FMOD/Wwise via bindings si besoin)
- Sérialisation : rkyv (runtime), serde (outils, configs)
- Script : wasmtime
- Allocateur : mimalloc + bumpalo
- Profilage : Tracy (tracy-client) CPU et GPU (timestamps) dès le premier commit
- Éditeur : 100 % Rust avec egui + egui_dock
  - La vue 3D est une texture rendue par le moteur (render target), affichée par egui
    sans copie, sur le même device GPU.
  - Plusieurs vues possibles, résolution de la vue indépendante de l'UI.
  - Menus et dialogues natifs via muda et rfd.
  - Redessin à la demande : rien n'est rendu si rien ne change.
  - Le mode Play tourne dans un process enfant, connecté à l'éditeur par protocole.

**INTERDIT**

- Toute dépendance GPL/LGPL.
- Tout code repris de l'app de référence.

## Ordre des chantiers

Chaque chantier : spec → design → STOP validation → code → mesures → `RAPPORT-Px.md`.

| Chantier | Contenu | Systèmes de l'app de référence à lire en référence |
|----------|---------|---------------------------------|
| P0 | Squelette du workspace (crates, CI, Tracy, profils de build, mesure du temps de build) | Organisation des modules Runtime, système de build |
| P1 | Cœur : mémoire, ordonnanceur conscient de la topologie, ECS SoA, pipelining de frames, pas fixe | Core (containers, TaskGraph, threading), boucle de frame |
| P2 | RHI bindless multi-files + render graph + présentation faible latence | RHI, RenderCore, RDG |
| P3 | Renderer GPU-driven : visibility buffer, meshlets, culling deux passes, éclairage clusterisé, upscalers | Renderer (la géométrie virtualisée de l'app de référence, instance culling, base pass), TSR |
| P4 | Pipeline d'assets : cook, streaming, I/O natifs, décompression GPU, rechargement à chaud | AssetRegistry, cook, streaming |
| P5 | Physique Jolt sur l'ordonnanceur du moteur | Le moteur physique de l'app de référence (pour les interfaces attendues) |
| P6 | Monde : partition, streaming de cellules, coordonnées larges | World Partition, Large World Coordinates |
| P7 | Script WASM + hot reload Rust | script visuel VM (pour les besoins, pas l'implémentation) |
| P8 | Éditeur egui + mode Play en process enfant | Éditeur, transactions, undo |
| P9 | Réseau : réplication ECS, prédiction | NetDriver, Iris |
| P10 | Géométrie virtualisée, ombres virtuelles, GI/réflexions RT, texturing virtuel | La géométrie virtualisée de l'app de référence, Virtual Shadow Maps, l'éclairage global de l'app de référence |

**STOP après P0 et après chaque doc de design. Ne jamais enchaîner deux chantiers sans
validation.**

## Critères chiffrés (à mesurer dans chaque rapport)

**MUST**

- Build incrémental en dev après modification d'une crate feuille : < 5 s.
- Zéro allocation par frame dans les systèmes chauds (vérifié par un allocateur de
  test).
- Zéro compilation de pipeline après le chargement (compteur exposé).
- Scaling de l'ordonnanceur : ≥ 80 % d'efficacité de 1 à 8 cœurs sur le banc ECS.
- Scène immobile : coût CPU et GPU de la frame quasi nul.
- Régularité : écart-type du temps de frame < 0,5 ms sur les bancs ; 1 % les plus lents
  ≥ 90 % du FPS moyen.
- Latence entrée → affichage mesurée (marqueurs Reflex ou capteur) et publiée à chaque
  rapport.

**SHOULD**

- Banc de rendu : 1 M d'instances, 10 k meshes uniques, ≥ 60 fps sur la machine de
  référence.
- Chargement d'un niveau de référence : < 2 s depuis un SSD NVMe.

### Comparaison avec l'app de référence (à partir de P3)

Scènes de référence reproduites à l'identique dans l'app de référence et dans le moteur, sur la
machine de mesure :

1. Scène dense en objets dynamiques (test CPU).
2. Scène de géométrie massive (test GPU).
3. Traversée de monde ouvert (test de streaming et de saccades).

Comparer FPS moyen, 1 % les plus lents, temps de frame CPU/GPU, mémoire, latence, et
captures visuelles côte à côte. L'app de référence sert uniquement de point de comparaison chiffré.

Chaque chiffre est mesuré sur un banc reproductible dans `bench/`, avec la machine, la
commande et le commit.

## Livrables par chantier

- La spec, dans `docs/specs/P#-…/NNN-<systeme>/` : ce que fait le système de l'app de référence, en tes mots, avec ses défauts.
- Le design, dans le même dossier (`*-sommaire-et-validation.md` et ses parties) : architecture Rust, sections « Défauts évités » (D1–D16)
  et « Techniques appliquées », alternatives rejetées et pourquoi.
- Le code + tests unitaires + un exemple exécutable dans `examples/`.
- `RAPPORT-Px.md` : ce qui est fait, mesures vs critères, écarts, risques, prochaine
  étape proposée.

## Méthode de lecture du code de l'app de référence

- Commencer par les en-têtes publics et les points d'entrée (boucle de frame, init du
  module), pas par l'implémentation.
- Tracer un flux de bout en bout (ex. un mesh de l'asset jusqu'au draw) avant de
  spécifier un système.
- Noter pour chaque système : quels threads le touchent, quelles synchronisations,
  quelles allocations, quelles indirections. C'est là que se trouvent les défauts à
  corriger.
- Ignorer le code de compatibilité legacy, les plateformes non ciblées et les chemins
  dépréciés.
- Quand un comportement de l'app de référence est discutable, ne pas le reproduire : le signaler dans la
  spec et proposer mieux dans le design.

## Première tâche

1. Créer le workspace P0 (crates vides, CI, Tracy CPU+GPU, profils dev et release,
   mesure du temps de build).
2. Lire Core (containers, mémoire, TaskGraph, threading) et la boucle de frame du
   moteur.
3. Rédiger la spec et son étude de lecture, dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/`, et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.
4. **STOP** : me soumettre le design de P1 avant toute implémentation.
