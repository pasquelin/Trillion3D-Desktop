# Étude de la couche GPU, des shaders et du render graph (état de l'art au 18 novembre 2026) — partie 2/4
Index : [etude-gpu-shaders.md](../etude-gpu-shaders.md)

## 2. L'état de l'art, technique par technique

Pour chaque point : ce que c'est, qui le fait le mieux, les chiffres avec leur source et matériel,
les pièges, puis ce que nos documents prévoient déjà, l'écart, la recommandation.

### 2.1 Liaison des ressources : bindless et descripteurs

**Ce que c'est.** Voir le vocabulaire : un grand tableau de fiches, lues par numéro.

**Où en sont les trois API.**

- **Vulkan.** Le 23 janvier 2026, Vulkan 1.4.340 a publié `VK_EXT_descriptor_heap` (source : Phoronix,
  « Vulkan 1.4.340 Released With Descriptor Heap »). Khronos l'appelle « la première tentative
  concrète de remplacer totalement » le sous-système des jeux de descripteurs, et dit qu'il a vocation à devenir
  une fonction du noyau (source : Khronos, 5 février 2026). Le modèle : deux tas, un de ressources
  (images, tampons, structures d'accélération, tenseurs) et un de samplers, posés dans de la mémoire que
  l'application gère comme n'importe quel tampon ; plus de dispositions de pipeline ; les descripteurs s'écrivent par lots
  directement en mémoire ; une seule petite zone de « données poussées » (au moins 256 octets) remplace
  les constantes poussées, les descripteurs poussés et les décalages dynamiques ; tailles minimales
  (alignement 65 536 octets, descripteur de sampler 32, d'image 64, de tampon 128 octets) ; limites dérivées de celles de
  D3D12 (source : proposition Vulkan `VK_EXT_descriptor_heap`). Le modèle suit explicitement le tas de
  descripteurs de D3D12 et l'indexation directe du Shader Model 6.6 (même source).
  Support des pilotes : au lancement limité ; un pilote NVIDIA bêta (580.94.16) et des pilotes Mesa
  en projet ; RADV l'a fusionné pour Mesa 26.1 ; DXVK a fusionné son usage en février 2026
  (source : Phoronix, GamingOnLinux, résumés de recherche). Le jalon « Vulkan Roadmap 2026 » (VRS,
  copies d'images depuis l'hôte, dérivées en calcul, améliorations de la chaîne d'images) **n'exige pas** le tas
  de descripteurs ; Khronos cherche des retours avant une version KHR visant un jalon futur (source :
  Phoronix, « Vulkan Roadmap 2026 Milestone » ; résumé de recherche). Son prédécesseur
  `VK_EXT_descriptor_buffer` est plus ancien et plus largement présent (**non vérifié** pour la part
  exacte des pilotes) ; l'indexation de descripteurs « classique » (Vulkan 1.2) marche partout où
  le Vulkan 1.2 existe (**inférence**).
- **D3D12.** Le Shader Model 6.6 permet au shader de lire les tas de ressources et de samplers par
  indice (source : spécifications DirectX, citées par la proposition Vulkan). C'est le modèle que
  Vulkan copie. **Inférence** : c'est donc le modèle le plus sûr à prendre comme « forme
  de référence ».
- **Metal 4.** Les « tables d'arguments » sont des objets explicites qu'on lie par étage ; pour un moteur bindless,
  une table n'a besoin que d'une liaison de tampon (source : session WWDC25 205, et résumé de metalbyexample).
  Les « ensembles de résidence » disent à Metal quelles ressources doivent être en mémoire ; ils se
  remplissent au démarrage, s'attachent à une file, et valent pour toutes les commandes de la file (source : session WWDC25 205).
  Un ensemble de résidence couvre la présence en mémoire, **pas la durée de vie de l'objet** : l'application
  garde ses propres références (source : forum développeurs Apple, « Metal 4 and object lifetime »).
  Metal 4 est offert à partir du M1 et de l'A14, sous macOS 26 et iOS 26 (source : Apple, page « Support for Metal on Apple devices », et
  résumés) ; la table des capacités déjà lue dans `etude-rendu.md` § 2.0 le place à partir d'Apple7.

**Ce qui se fait de mieux.** Le consensus des trois API converge sur « tas de descripteurs + indice dans
une petite zone de données poussées » (**inférence** tirée des trois sources ci-dessus). C'est aussi l'ordre qu'il
faut pour D7 (rendu piloté par le GPU), car un shader de calcul qui choisit ses dessins n'a pas besoin de brancher des
ressources.

**Pièges.**

- Sur Metal, la résidence est à déclarer (EX-6 de `rhi.md` le prévoit). Un ensemble qui bouge souvent coûte ;
  le coût d'ajout et de retrait n'est pas publié (**non vérifié**). Il faut un banc.
- Les descripteurs de Vulkan sont de tailles différentes selon le matériel : le moteur lit les tailles
  au démarrage, jamais en dur (**source** : la proposition donne des minimums, pas des valeurs fixes).
- Le tas de Vulkan impose un pipeline sans disposition de pipeline : le moteur ne peut pas à la fois utiliser l'ancien
  chemin de jeux de descripteurs et celui-ci dans un même pipeline (**source** : proposition).

**Ce que nos documents prévoient.** T-GPU-1 : « bindless complet : descriptor buffers / indexation (Vulkan), tas de
descripteurs (D3D12), tampons d'arguments niveau 2 (Metal 3) ». EX-6 de `rhi.md` : bindless modèle principal avec
déclaration de résidence. Q-4, Q-11 de `rhi.md` : périmètre du bindless sur Metal, copie du tas.

**Écart.** (1) T-GPU-1 est antérieur au tas de descripteurs de Vulkan (publié 2026) et à Metal 4. Il faut le
mettre à jour : Vulkan en tête de chaîne = tas de descripteurs. (2) Les jeux de descripteurs « anciens » ne
sont pas dans le moteur, mais le chemin pour un pilote qui n'a ni tas ni tampon de descripteurs doit exister (DEC-142).

**Table « capacité, chemin, repli » (inférence, état : conçu sans être mesuré sauf Metal).**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| D3D12, SM 6.6 | tas de ressources et de samplers lus par indice | — (SM 6.6 est le plancher de D3D12 retenu) | conçu |
| Vulkan avec `descriptor_heap` | tas + données poussées | `descriptor_buffer` | conçu |
| Vulkan avec `descriptor_buffer` seul | tampon de descripteurs + indice | indexation de descripteurs (Vulkan 1.2) | conçu |
| Vulkan avec indexation seule | grand jeu de descripteurs « mis à jour après liaison » | — | conçu |
| Metal 4 (Apple7 et après) | une table d'arguments, tampon de descripteurs, ensemble de résidence | chemin Metal 3 : tampons d'arguments niveau 2 | à mesurer |
| Metal 3 | tampons d'arguments niveau 2, résidence par `useResource` | — | à mesurer |
| Console (interface) | selon son kit | — | non vérifié |

**Recommandation (R1).** Le design de `gpu.md` fixe **un seul modèle de moteur** : « tas de
descripteurs + indices + petites données poussées + déclaration de résidence », que chaque backend traduit par la
ligne de la table. L'API du moteur n'expose ni jeux, ni dispositions, ni tables : seulement des indices
générationnels vers le tas.

### 2.2 Barrières et états des ressources

**Ce que c'est.** Voir le vocabulaire. Chaque API a sa forme : D3D12 « enhanced barriers » (états de
mise en page, étapes de synchronisation, vidage des caches séparés), Vulkan « synchronization2 », Metal 4 des
barrières « d'étape à étape » (source : documentation Apple, « Synchronizing passes with consumer barriers and producer barriers ».
La page décrit deux familles : barrières dans une même file, et barrières producteur/consommateur).

**Chiffres et études.**

- *Blade* (étude croisée, juillet 2026, auteurs non nommés dans la page lue) : une couche GPU Vulkan **sans suivi
  d'état par ressource**, avec des barrières globales aux frontières de passes, comparée à wgpu qui suit chaque ressource.
  Matériel : NVIDIA RTX 5070 ; AMD RX 7900 XT, Radeon 780M et un iGPU Raphael ; un GPU Intel ;
  un Apple M3 à titre exploratoire. Résultats : en retirant 15 barrières redondantes sur 16 passes de calcul
  indépendantes, environ **29 % plus rapide** sur la RTX 5070 et **32 %** sur la RX 7900 XT ; sur
  des passes de rendu indépendantes, 32 % plus rapide sur RTX 5070, 7 % sur RX 7900 XT, et **42 % plus lent** sur
  la Radeon 780M à 32 passes ; sur des chaînes dépendantes, aucun effet net. Dériver la portée de la barrière de la **nature**
  des passes voisines, sans suivi : environ 5 % (chaîne graphique NVIDIA) et 7 % (chaîne de calcul AMD).
  Conclusion de l'étude : le **placement** des barrières compte plus que la finesse du suivi ; une
  application qui connaît ses dépendances en récupère l'essentiel. Limites : charges synthétiques denses en barrières,
  GPU mobiles à tuiles non testés, résumé tronqué (source : page de l'article, huggingface.co/papers/2607.26506).
  Sur Metal, l'option qui coupe le suivi du pilote a coûté cher aux passes dépendantes (même source).
- *Barrières renforcées de D3D12.* Microsoft annonce moins de transitions inutiles et moins de vidages de caches
  (source : spécification D3D12 Enhanced Barriers). Une thèse (Suède) qui a remplacé les barrières classiques par des
  barrières renforcées dans trois applications AMD FidelityFX (FSR, FSR2, SSSR) n'a trouvé **aucune différence
  significative** de temps d'image ni de nombre de vidages de cache (source : thèse listée sur uppsatser.se).
  **Inférence** : ne pas promettre un gain de la seule API ; le gain vient de moins de barrières et de mieux placées.

**Ce qui se fait de mieux.** Un render graph qui connaît les dépendances, qui regroupe les barrières, et une couche
GPU **sans** table d'états à jour par ressource sur le chemin chaud (**inférence** sur la base de Blade).

**Pièges.** Sur Metal le pilote suit les dangers de lui-même (source : EX-15 de `rhi.md` ; WWDC25) : écrire du code
correct sur Metal ne prouve rien sur D3D12 ou Vulkan (point d'attention de P2). Il faut donc une validation qui
rejoue la déclaration du graphe contre le modèle le plus strict (D3D12 / Vulkan), même sur Metal.

**Ce que nos documents prévoient.** D8 ; EX-1 de `render-graph.md` (barrières déduites des déclarations) ; EX-4 de `rhi.md`
(état connu et vérifié) ; EX-12 de `render-graph.md` (le modèle reflète ce que Metal offre) ; Q-3 de `rhi.md`.

**Écart.** EX-4 de `rhi.md` (« l'état de chaque ressource doit être connu ») peut se lire comme « suivi par ressource
dans la couche GPU ». Blade montre un coût et un chemin plus léger.

**Recommandation (R2).** La couche GPU ne tient **pas** de suivi par ressource en production. Le graphe émet des
« coupures » (étape source, étape destination, mise en page, vidage de cache) groupées par passe. Un mode
de développement active un vérificateur complet (suivi par ressource) qui rejoue les déclarations et refuse
les accès non déclarés, y compris quand l'enregistrement est parallèle (EX-11 de `render-graph.md`). Banc B-GPU-2.

### 2.3 Plusieurs files et synchronisation par compteurs

**Ce que c'est.** Plusieurs files (graphique, calcul, copie) tournent en parallèle ; un compteur qui ne fait
que croître (« timeline ») dit jusqu'où chacune est arrivée.

**État.** Vulkan : les sémaphores à compteur 64 bits (Vulkan 1.2) servent à ordonner les files, sans « désignaler » ; une
file de calcul asynchrone peut attendre une valeur signalée par la file graphique (source : exemple Khronos « Timeline
semaphore » ; tutoriel Vulkan sur les ressources en vol, qui utilise la valeur du compteur pour savoir quand
libérer). Les ressources en mode exclusif exigent un transfert de propriété explicite entre familles de files (source :
tutoriel Vulkan « Concurrent Execution »). D3D12 : les « fences » jouent ce rôle (**non vérifié**, de mémoire).
Metal 4 : les événements partagés (`MTLSharedEvent`) se signalent et s'attendent sur la file Metal 4 ; ils fonctionnent
avec n'importe quelle combinaison d'anciennes files et de files Metal 4 ; il n'y a plus de fonction de fin sur la
commande, le signal passe par la file (source : documentation Apple, « Resource synchronization » et résumé).

**Chiffres sur le gain de l'asynchrone.**

- NVIDIA, GDC 2019 (L. Bavoil), RTX 2080 : recouvrir les mises à jour de structures de rayons avec du calcul asynchrone
  fait passer le temps GPU de 1,83 ms à 1,30 ms (1,41 fois) ; ombres avec occlusion/reflets/découpe de lumières : 1,14 fois ;
  un **mauvais appariement perd 4 %** (0,96 fois) (source : « NSIGHT GPU TRACE Bavoil », diapositives).
- AMD, exemple GPUOpen, Radeon Fury X : de 8 ms à 7 ms, 15 % (source : GPUOpen « Maxing out GPU usage »).
- 3DMark Time Spy, test de PCPer (2016) : GTX 1080 +6,84 %, GTX 1070 +5,42 %, GTX 980 et 970 sans changement
  (source : PCPer).
- Ces chiffres sont **anciens** (2016 à 2019) et d'autres GPU ; ils montrent la forme, pas la valeur pour nous.
  AMD parle de « taxe de l'asynchrone » qui peut effacer le gain (source : AMD GDC 2017).

**Ce qui se fait de mieux.** Un moteur qui n'allume l'asynchrone que pour des paires de passes **mesurées**
complémentaires (une passe qui sature la bande passante avec une qui sature le calcul), et qui sait l'éteindre
(**inférence**, de ces mesures).

**Ce que nos documents prévoient.** T-GPU-3 (plusieurs files, timelines, à vérifier pour Metal), EX-5 de `rhi.md`,
EX-5 et Q-8 de `render-graph.md`. `rhi.md` Q-9 : que garantir sur D3D12 et Vulkan que Metal ne peut offrir.

**Écart.** `render-graph.md` EX-13 dit « aucune fonction du graphe ne doit dépendre du calcul asynchrone sur la cible
de référence » : bon. Mais rien ne dit encore **comment le graphe décide** d'envoyer une passe sur la file de calcul, ni comment
il revient en arrière si le gain est négatif.

**Recommandation (R3).** L'abstraction du moteur est le « compteur monotone par file » (un par file, un par
frame en vol), traduit en sémaphore à compteur (Vulkan), fence (D3D12), événement partagé (Metal). Le graphe marque une
passe « candidate à l'asynchrone » ; une table de politique, **remplie par mesure** (un banc de paires de passes),
décide au démarrage, et une commande peut la forcer. Le gain n'est jamais présumé : une passe asynchrone qui perd
retourne sur la file principale (réglage `gpu.async.*`). Sur GPU à tuiles, la fusion de passes et l'asynchrone s'excluent
peut-être (Q-5 de `render-graph.md`) : à mesurer (B-GPU-3).

### 2.4 Le render graph : transitoires, alias mémoire, GPU à tuiles

**Ce que c'est.** Voir le vocabulaire.

**État de l'art.**

- Alias mémoire : réutiliser la même mémoire pour des ressources qui ne vivent pas en même temps (source : définition
  reprise dans plusieurs exposés ; résumé de recherche).
- Graphe de passes qui fusionne les passes en une seule passe de rendu pour les GPU à tuiles : Granite (code ouvert,
  H.-K. Arntzen) fait l'alias de cibles, la fusion de passes en sous-passes et l'usage automatique des attachements transitoires
  (source : page du dépôt Granite, via un moteur de recherche d'écosystème). Les guides officiels de Vulkan
  recommandent d'organiser les passes pour que le pilote fusionne les sous-passes, et de marquer « transitoire » ce qui ne vit que dans
  une passe (source : guide Vulkan « Tile Based Rendering Best Practices »). Arm (GDC 2020) : les attachements
  transitoires peuvent vivre dans de la mémoire allouée paresseusement, et les pilotes fusionnent les sous-passes quand les dépendances sont
  « par région » (source : diapositives Arm, zeux.io/data/gdc2020_arm.pdf). L'équivalent Metal est la mémoire « sans
  mémoire » (memoryless) pour les attachements qui ne quittent pas la tuile (**non vérifié** dans ce tour : c'est un fait que
  `etude-rendu.md` et le brief P2 mentionnent déjà, T-GPU-8).
- Études de moteurs récents : Vulkanised 2026 (diapositives « Hodaka Morishima ») sur un graphe de rendu qui
  identifie les passes fusionnables ; des projets Rust (`myth-engine`) décrivent un graphe déclaratif en forme SSA (source :
  résultats de recherche ; **non vérifié** sur le contenu détaillé, pages non lues).
- Le graphe de l'app de référence est reconstruit à chaque image, sans réordonnancement, et sans alias transitoire sur Metal (source : specs du
  dépôt, `render-graph.md` et brief P2). C'est la barre à dépasser.
- Débat réel : l'alias place des ressources dans des tas « placés » ; il faut des barrières d'alias entre deux occupants ; sur
  Metal, il faut des tas placés avec suivi par le programme (Q-10 de `render-graph.md`).

**Ce qui se fait de mieux (inférence).** Un graphe **compilé une fois et gardé** tant que les déclarations ne changent
pas (D16), avec : ordre libre des passes (un vrai réordonnancement pour recouvrir l'asynchrone), alias sur les trois API, fusion
de passes là où le matériel est à tuiles, et zéro allocation par image.

**Ce que nos documents prévoient.** EX-2, EX-3, EX-4, EX-15 de `render-graph.md`, Q-1, Q-2 (réutilisation), Q-4 et Q-10 (alias
sur Metal), Q-5 (fusion), Q-8 et Q-13 (ordre des passes). T-GPU-8 (tuiles, SHOULD).

**Écart.** (1) La fusion de passes est SHOULD (T-GPU-8) alors que sur tous les GPU d'Apple et sur tous les téléphones, elle
est la première source de gain de bande passante : **inférence** forte, mais aucun chiffre Apple publié n'a été trouvé dans ce
tour (**non vérifié**). (2) Q-13 « l'ordre des passes reste-t-il l'ordre d'ajout ? » : sans réordonnancement, aucun recouvrement
asynchrone intelligent. (3) D3D12 sur PC n'a pas de tuiles : la fusion y est neutre, donc la décision de fusionner
est une propriété de la capacité « GPU à tuiles » lue au démarrage, jamais d'un nom de machine (DEC-148).

**Table.**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| GPU à tuiles déclaré (Apple ; Mali, Adreno, PowerVR) | fusion des passes, attachements sans mémoire / transitoires paresseux | passes séparées | à mesurer (B-GPU-4) ; conçu pour le reste |
| GPU à mémoire immédiate (PC) | passes séparées, alias de tas | pas d'alias (ressources dédiées) | conçu |
| Tas placés (D3D12, Vulkan, Metal) | alias de transitoires avec barrière d'alias | une ressource par transitoire | à mesurer (B-GPU-5) |
| Calcul asynchrone disponible et gagnant | passe sur la file de calcul | file principale | voir 2.3 |

**Recommandation (R4).** Le render graph de P2 est **compilé et gardé**, réordonne les passes (pour l'asynchrone et pour
fusionner), alias les transitoires dans des tas placés **sur les trois API**, et fusionne les passes quand la
capacité « à tuiles » est lue. T-GPU-8 passe de SHOULD à MUST pour les GPU à tuiles (le choix reste une capacité lue, et une
commande peut le désactiver). Le graphe vérifie, en développement, qu'aucun alias ne porte deux occupants vivants.

### 2.5 Commandes générées par le GPU : dessin indirect, commandes générées, graphes de travail

**Ce que c'est.** Le GPU décide lui-même quoi dessiner (D7). Du plus simple au plus puissant : dessin indirect
(arguments dans un tampon), commandes générées par le GPU (séquence de commandes écrite par un shader,
avec changement de pipeline ou de liaison), graphes de travail (des « nœuds » de calcul qui se lancent entre eux
sans retour par le processeur).

**État de l'art.**

- *Vulkan, commandes générées.* `VK_EXT_device_generated_commands` est ratifiée (numéro 573) ; elle reprend un sous-ensemble des
  extensions NVIDIA et ajoute des fonctions nouvelles ; c'est l'équivalent de `ExecuteIndirect` de D3D12, avec en plus
  la possibilité de **changer de shader** sur le GPU, ce que D3D12 ne permet pas (source : proposition Vulkan ; article
  NVIDIA « New Vulkan device generated commands » ; registre). Pas de comparaison chiffrée publiée entre les deux trouvée (**non vérifié**).
- *Graphes de travail, D3D12.* Version 1.0 en mars 2024 ; nœuds de mesh en aperçu (SDK d'agilité 1.715, 2024) ; AMD note que les dessins
  peuvent s'exécuter en parallèle des nœuds (source : GPUOpen, « GPU Work Graphs mesh nodes », mis à jour le 24 novembre
  2025). Chiffre cité par la presse : **+39 %** sur Radeon RX 7900 XTX contre `ExecuteIndirect`, sur une démonstration d'AMD (source :
  Club386 ; la méthode n'a **pas pu être vérifiée**). L'état « retail » des nœuds de mesh n'a pas pu être confirmé.
- *Graphes de travail, Vulkan.* `VK_AMDX_shader_enqueue` : expérimentale, **AMD seulement**, non ratifiée ; un module SPIR-V ne
  définit qu'un nœud ; AMD dit viser un jour une extension EXT ou KHR (source : GPUOpen, registre Vulkan). Aucun autre
  vendeur n'a été trouvé (source : même recherche ; **non vérifié** pour 2026, ma dernière recherche sur ce point a échoué).
- *Metal.* Les tampons de commandes indirects peuvent être **encodés par le GPU** : un noyau de calcul écrit dans un
  tampon de résultats, et le tampon de commandes indirectes s'exécute (source : Apple, « Indirect command encoding »). L'exécution
  par Metal 4 (`executeCommands`) demande un ensemble de résidence (même source). Le dessin de mesh lancé en indirect
  demande Apple9 (source : `etude-rendu.md` § 2.0, d'après Apple).

**Pièges.** Les graphes de travail n'existent pas encore sur toutes les cartes ni dans toutes les API ; Apple n'en a pas.
Un moteur qui bâtit son tri sur eux perd Metal, la plupart de Vulkan, et les téléphones (**inférence**).

**Ce que nos documents prévoient.** EX-12 de `rhi.md` : dessins et dispatches indirects au minimum, et dire ce qu'il faut
émuler pour les comptes GPU et l'encodage par le GPU. D7.

**Écart.** Aucun document ne parle des graphes de travail, ni d'une couche « commandes générées » commune.

**Table.**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Graphes de travail (D3D12, matériel qui les porte) | culling hiérarchique et amplification par nœuds | traversée par niveaux, un lancement par niveau, files à compteurs | conçu sans être mesuré |
| Commandes générées (Vulkan EXT, D3D12 `ExecuteIndirect`) | séquence de commandes écrite par un shader, avec changement de pipeline si permis | dessin indirect + comptes GPU | conçu |
| Tampon de commandes indirect (Metal) | encodage par le GPU | un dessin indirect par lot | à mesurer |
| Dessin de mesh indirect (Apple9) | voie A | lancement par le processeur (voies de `etude-rendu.md`) | voir étude du rendu |
| Rien de tout cela | dessin indirect classique + compte lu par le GPU | boucle de dessins directs | conçu |

**Recommandation (R5).** `gpu.md` expose **trois niveaux** sous un seul nom (« lot de dessins piloté par le GPU »), du plus
simple au plus avancé : dessin indirect avec compte GPU (partout), commandes générées (D3D12, Vulkan EXT, tampons indirects de
Metal), graphes de travail (module optionnel, D3D12 d'abord ; Vulkan AMDX en expérience). Le moteur ne **dépend** d'aucun
niveau supérieur : le niveau 1 est écrit et testé en premier. Banc B-GPU-6.

### 2.6 Mesh shaders

**Ce que c'est.** Deux programmes (un qui trie des paquets de triangles, un qui les fabrique) à la place de
l'assemblage classique des sommets.

**Chiffres publiés.**

- Banc « niagara » d'A. Kapoulkine : environ 20,7 milliards de triangles par seconde avec mesh shaders contre
  7,4 milliards avec shaders de sommets (cité par le blog de J. Unterguggenberger ; **matériel non indiqué dans le résumé lu**).
  Le même blog trouve un gain plus faible sur ses maillages animés, et un portage de la tessellation vers task/mesh
  qui tombe à environ un quart de la vitesse (source : blog johannesugb.github.io).
- NVIDIA, statue Lucy, RTX 3090 : 0,9 ms (mesh) contre 1,8 ms (sommets) avec indices 32 bits, 0,8 ms contre 1,1 ms avec indices 16 bits ;
  « ne comptez pas toujours sur un gros gain » (source : blog NVIDIA, « Using mesh shaders for professional graphics »).
- Étude universitaire (JCGT, 2023) : l'élimination par cône ne gagne que jusqu'à **1,6 fois** au mieux ; le gain
  dépend du taux de recouvrement (source : JCGT 12(2)).
- 3DMark mesh shader : gain énorme sur un test fait pour (730 % cités par JPR), mais « en jeu le bénéfice sera plus petit »
  (source : Jon Peddie Research ; test UL).

**Support.** Vulkan `VK_EXT_mesh_shader` ; Metal depuis Apple7 (source : `etude-rendu.md`) ; Adreno : la documentation de
Qualcomm cite les mesh shaders (source : Qualcomm, « Adreno GPU on Mobile: Best Practices ») ; Mesa 26.2 (août 2026) ajoute les mesh shaders
à NVK (source : Phoronix). Arm : non trouvé dans ce tour (**non vérifié**).

**Ce que nos documents prévoient.** `etude-rendu.md` (géométrie) a déjà les deux voies (A : mesh shaders, B : calcul +
indirect) et la table de chemins. `rhi.md` ne fait que mentionner le multi-draw.

**Écart.** Aucun côté couche GPU : il faut que l'API expose les **limites** de mesh shaders lues sur l'appareil (jamais supposées) et le
dessin de mesh indirect avec ses repli.

**Recommandation (R6).** Mesh shaders = un chemin, jamais « le » chemin : voie A et voie B sont mesurées l'une contre l'autre sur chaque
matériel (B1 de l'étude du rendu), et la table de capacités tranche. Pas de gain annoncé avant mesure : les sources
montrent de 1,3 à 2 fois sur des scènes favorables, une perte sur d'autres.

### 2.7 Compilation de shaders et de pipelines

C'est le cœur de D6 et de C-3 : aucune compilation après le chargement.

**2.7.1 Langages et chaîne.**

- **Slang.** Passé sous l'égide de Khronos (projet officiel lancé en novembre 2024, source : Khronos, communiqué). Licence **Apache 2.0 avec
  exception LLVM** (source : README du dépôt Slang) : permissive, **admise** par la liste blanche (DEC-061, à confirmer
  contre `deny.toml` par l'agent qui conduit ; **inférence**). Cibles : SPIR-V, HLSL/DXIL, GLSL, WGSL, Metal Shading Language. **Metal est
  « expérimental »** dans le README ; une feuille de route de Khronos (2026) place Metal et CPU dans la version 2026.13 (source :
  diapositives « Slang in action » ; **dates provisoires**, **non vérifié**). Un sondage Khronos 2026 : 39 % des répondants utilisent SPIR-V
  directement, Slang 4e (source : même présentation) ; **ce n'est pas une mesure de qualité**. Les liaisons Rust sont des
  paquets de la communauté (`shader-slang`, `slang-rs`), la sortie DXIL exige les bibliothèques de Microsoft (`dxil.dll`, `dxcompiler.dll`) à côté
  de l'exécutable (source : docs.rs). **Piège** : la sortie DXIL ne peut donc pas se faire sans ces fichiers
  de Microsoft ; leur licence est à vérifier (**non vérifié**).
- **Rust-GPU.** Compilateur Rust vers SPIR-V, qui se branche comme un « backend » de `rustc` et exige un compilateur de nuit précis (source :
  dépôt). Version 0.10.0-alpha.1 en avril 2026 : mesh shaders, cible WGSL, Vulkan 1.3 et 1.4, chaîne `nightly-2026-04-11` (source : page d'actualités
  PenguinPulse ; **à confirmer sur la page des versions du dépôt**). Le projet se dit toujours « très en développement » (source : README) ;
  son billet de 2025 conclut qu'il est « prêt pour l'expérimentation » (source : blog Rust GPU, avril 2025). Sortie : SPIR-V. **Pas de sortie directe vers Metal ni
  D3D12** : elle passe par une conversion (brief P2 « à vérifier ») ; une conversion SPIR-V vers MSL existe (Naga, SPIRV-Cross : **non vérifié** dans ce
  tour, de mémoire).
- **Convertisseur DXIL vers Metal d'Apple (Metal Shader Converter).** Outil fourni par Apple qui convertit du DXIL en bibliothèques Metal et attend un modèle de
  liaison par tables au sommet (**non vérifié** : cherché, non confirmé par manque de budget ; connu de mémoire). C'est une piste réelle pour
  lire du HLSL/Slang-DXIL sur Metal ; sa licence est **non vérifiée**.

**2.7.2 Pipelines : éviter la saccade.**

- *Vulkan.* `VK_EXT_graphics_pipeline_library` permet de compiler les morceaux d'un pipeline séparément et tôt ;
  `VK_EXT_shader_object` supprime les pipelines : un objet par étage, avec la contrainte que Khronos a fixée à « au plus 150 % du temps
  processeur d'un dessin de pipeline statique », donc **les dessins par objets de shader ne sont pas aussi rapides** hors NVIDIA (source :
  proposition Vulkan `shader_object` et commentaires). Mesa NVK a fusionné les deux (source : Phoronix). Valve : Fossilize collecte l'état et les
  shaders, et Steam compile avant le jeu (source : GamingOnLinux 2020 ; sources **datées**). `VK_KHR_pipeline_binary` (récupérer
  et réutiliser les binaires de pipelines) : **non vérifié**, cherché sans résultat.
- *D3D12 : « Advanced Shader Delivery ».* Microsoft livre aux joueurs des shaders **précompilés pour leur matériel**, dans une base
  (« PSDB ») issue d'une base d'états d'objets (« SODB ») que le studio collecte et envoie. Déjà utilisée sur la console portable ROG Xbox Ally ;
  étendue à Windows 11 en 2026 (GDC 2026, 12 mars 2026) ; **l'API d'identité et l'API de statistiques** (taux de réussite du
  cache) sont dans le SDK d'agilité 1.619 ; les « programmes de graphique partiels » (pipelines coupés en morceaux liés à l'exécution)
  sont annoncés « bientôt », la spécification est publiée (source : blog Xbox Game Dev, 12 mars 2026). Aucun chiffre de gain dans cette page.
  La presse cite une réduction de 95 % du temps de chargement dans Forza Horizon 6 sur AMD (source : résumé de presse, **non vérifié**) ;
  sa disponibilité varie selon les sources (Xbox App seulement ou tous) : **conflit non résolu** entre la documentation Xbox
  (« tout développeur D3D12 ») et un article de Microsoft (« jeux de l'application Xbox ») (source : résumés de recherche).
- *Metal 4.* Un compilateur explicite (`MTL4Compiler`), multithread par défaut ; un « sérialiseur » qui collecte les données de **tous**
  les pipelines créés et les écrit dans une archive ; une archive en lecture seule (`MTL4Archive`) d'où l'on crée des pipelines ; l'archive
  de Metal 3 se lit aussi sous Metal 4 ; un pipeline « souple » non spécialisé que l'on réutilise avec des encodeurs différents grâce à une
  correspondance des sorties à l'exécution de la passe (source : documentation Apple, « Using the Metal 4 compilation API »). **Piège
  signalé** : un fil du forum développeurs rapporte un plantage quand plusieurs threads captent des binaires dans un même sérialiseur (macOS 27.2 bêta) ; non
  confirmé corrigé (source : forum Apple, fil 856142).
- *Cache de pipelines sur disque, partageable* : EX-5 et EX-15 de `shaders-et-pipelines.md`. La clé doit contenir la version du pilote et du système.

**2.7.3 Ce que nos documents prévoient.** T-GPU-5, C-3, EX-1 à EX-19 de `shaders-et-pipelines.md`, DEC-026, brief P2 « Deux langages ».

**Écart.**

1. EX-7 / Q-7 : « quel format intermédiaire ? » : la recherche répond **Slang vers SPIR-V / DXIL / MSL**, avec le risque
   que **Metal soit encore expérimental dans Slang**. Le design doit donc prévoir un banc de qualité de code Metal
   (B-GPU-8) et un chemin de repli : SPIR-V vers MSL, ou DXIL vers Metal par l'outil d'Apple.
2. EX-15 « cache alimentable hors ligne » : Microsoft (SODB) et Apple (sérialiseur, archive) offrent chacun un format ;
   le moteur a **besoin de son propre inventaire de pipelines** (le même pour les trois) d'où l'on tire le SODB, l'archive
   Metal et le cache Vulkan.
3. Les pipelines « partiels » et la bibliothèque de pipelines de Vulkan fournissent le même gain : un pipeline
   se découpe en morceaux liés tardivement. C'est la réponse à D6 sans exploser les permutations (Q-3).
4. Rust-GPU est en version alpha et lié à un compilateur de nuit : ce que dit déjà le brief P2 (risque R-20). Aucune sortie directe vers
   Metal et D3D12.

**Table.**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Slang vers SPIR-V | direct | — | conçu |
| Slang vers DXIL | via les bibliothèques de Microsoft | HLSL vers DXC | conçu |
| Slang vers MSL | direct (expérimental) | SPIR-V vers MSL, ou DXIL vers Metal (outil d'Apple) | à mesurer (B-GPU-8) |
| Shaders Rust | Rust-GPU vers SPIR-V, puis conversion | Slang seul | alpha, à mesurer |
| Vulkan avec bibliothèque de pipelines | compilation par morceaux au chargement | pipelines complets précompilés | conçu |
| D3D12 avec SODB/PSDB | SODB collecté par le moteur, PSDB livré | cache local, compilation au chargement | conçu |
| Metal 4 | archive hors ligne + compilateur explicite | binaires Metal 3 | à mesurer (B-GPU-7) |
| Pipeline imprévu | **échec visible, jamais attente** (EX-1) ; repli explicite à un pipeline générique | — | à tester |
| Objets de shader (Vulkan EXT) | **développement et rechargement à chaud seulement** | — | conçu |

**Recommandation (R7).** (a) Slang en chaîne unique, vérifiée en CI pour les trois cibles ; (b) **inventaire de pipelines propre** (un fichier du
moteur qui énumère tous les PSO d'un build, EX-2), duquel on exporte SODB (D3D12), archive (Metal) et cache (Vulkan) ; (c) pipelines coupés en
morceaux (bibliothèque Vulkan, programmes partiels D3D12, pipeline souple Metal 4) pour tenir D6 sans permutations ; (d) objets de shader
réservés à l'itération d'éditeur ; (e) Rust-GPU **admis comme option**, jamais promis avant le banc ; (f) la compilation des shaders se fait au *cook*, avec
le hash de disposition (EX-18) ; (g) le compteur « pipelines créés après le chargement » reste un test **bloquant** (C-3).

