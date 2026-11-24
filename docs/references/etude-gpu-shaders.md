# Étude de la couche GPU, des shaders et du render graph (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-140, DEC-150, vague 2). Elle sert d'entrée à P2 (couche GPU,
render graph, shaders et pipelines, présentation) et à P3 (renderer). Elle complète
`docs/references/etude-rendu.md`, qui traite la lumière, la géométrie et le ciel : ici, on
regarde en dessous, la couche qui parle aux cartes graphiques. Specs couvertes : `docs/specs/rhi.md`,
`docs/specs/shaders-et-pipelines.md`, `docs/specs/render-graph.md`, plus le cas de plusieurs GPU dans
une machine.

## Comment lire ce document

Chaque affirmation porte une marque :

- **source** : lue dans une page, un article, une présentation ou un fichier du dépôt ; le nom ou
  le lien est donné, la liste complète est à la fin ;
- **inférence** : mon raisonnement pour notre moteur, à confirmer par un banc ;
- **non vérifié** : lu dans un résumé, connu de mémoire, ou page inaccessible. Une piste, jamais un fait.

Règle sur les chiffres : **aucun chiffre ci-dessous n'a été mesuré sur notre moteur ni sur le M2 Max.**
Les chiffres viennent de tiers, avec leur matériel quand il est connu. Ce sont des mesures de
leurs scènes, pas des promesses pour les nôtres. Tout chiffre à nous viendra d'un banc de
`bench/`. Unreal n'est nommé que pour comparer (DEC-071).

Date de la recherche : 2026-11-18. **Limite de la recherche** : le budget de recherches web de
la session s'est épuisé avant la fin. Les sujets cherchés en dernier (convertisseur de
shaders d'Apple, binaires de pipelines de Vulkan, déchargement sur un second GPU, graphes de
travail de Vulkan, brevets) n'ont pas pu être confirmés ; ils sont marqués « non vérifié » et listés en
section 9. Aucune requête n'a contenu le nom du mainteneur, du projet ou du dépôt.

Vocabulaire minimal, expliqué une fois :

- **Bindless** : au lieu de « brancher » chaque texture et chaque tampon avant chaque dessin, on dépose
  tous les descripteurs (petites fiches qui décrivent une ressource) dans un grand tableau, et le
  shader lit la fiche par son numéro.
- **Barrière** : consigne donnée au GPU, « attends que la passe A ait fini d'écrire avant que la passe
  B lise ».
- **Render graph** : la liste des passes d'une image et des ressources qu'elles lisent ou écrivent ; il
  en déduit seul les barrières et la mémoire à partager.
- **Ressource transitoire** : une image ou un tampon qui ne vit que le temps de quelques passes ; deux
  transitoires qui ne vivent pas en même temps peuvent partager la même mémoire (alias).
- **PSO** (pipeline state object) : l'objet qui regroupe les shaders et l'état d'un dessin ; le créer
  coûte du temps, et un PSO créé en plein jeu provoque une saccade.
- **GPU à tuiles** : GPU qui découpe l'écran en tuiles et garde le travail de chaque tuile sur la puce ;
  c'est le cas des GPU d'Apple et de la plupart des GPU de téléphone.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 Les décisions qui cadrent l'étude

| Décision | Ce qu'elle impose ici |
|----------|----------------------|
| DEC-148 (règle d'or) | la machine du mainteneur n'est pas une référence ; toutes les plateformes à égalité : D3D12 (Windows, Xbox), Vulkan (Linux, Android), Metal (macOS, iOS), PlayStation par son interface ; tous les matériels : GPU séparé ou intégré, plusieurs GPU, mémoire séparée ou unifiée ; rien n'est supposé, tout se lit au démarrage ; **les trois backends sont implémentés en P2** |
| DEC-142 | aucune fonction absente : chaque technique dépendante du matériel a tous ses chemins écrits, choisis d'après les capacités lues, forçables par commande, bloqués et visibles là où le matériel manque ; table « capacité, chemin, repli, état » |
| DEC-141 | la machine de mesure est un plancher : le moteur monte avec le matériel (plusieurs GPU, unités de rayons, écrans rapides) |
| DEC-130 | tout gain lisible compte, on choisit toujours l'option la plus performante |
| DEC-083 / DEC-086 | `unsafe` seulement en dernier recours, après recherche web d'une solution qui s'en passe |
| DEC-026 | deux langages de shader, Slang (défaut) et Rust, vers une même forme intermédiaire |
| DEC-049 | la machine annonce Metal 4 ; le brief disait Metal 3 : l'écart est à mesurer |
| DEC-146, DEC-149 | rendu : écarte la famille ReSTIR (brevets) ; débruiteur MetalFX seulement en option |
| C-3, C-5, C-6, C-10 | zéro compilation de pipeline après le chargement ; scène immobile quasi gratuite côté GPU ; régularité ; 120 images par seconde |

### 1.2 La question

> Pour chacune des fonctions de la couche GPU (liaison des ressources, barrières, files,
> render graph, commandes générées par le GPU, mesh shaders, compilation, plusieurs GPU, plantages,
> rayons), quelle est la meilleure solution connue, sur chacune des trois API, qui permet de tenir
> 120 images par seconde avec une image réaliste ? Que prévoient déjà nos specs et nos briefs ? Que faut-il changer avant
> d'écrire les designs de P2 ?

Réponse en une phrase : **un seul modèle de moteur au-dessus de trois backends minces, où le
render graph, et non la couche GPU, porte la connaissance des dépendances ; un seul modèle de
liaison par tas de descripteurs et petites données poussées ; des files reliées par des
compteurs monotones ; chaque fonction récente (graphes de travail, mesh shaders,
rayons) écrite comme un chemin à côté d'un chemin de calcul indirect qui marche partout.**

---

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
- Le graphe d'Unreal est reconstruit à chaque image, sans réordonnancement, et sans alias transitoire sur Metal (source : specs du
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

### 2.8 Plusieurs GPU dans une machine

Le mainteneur le dit : « un PC avec deux cartes graphiques de dernière génération » (DEC-148). Il y a quatre cas, qui n'ont pas la
même réponse.

**Cas 1 : plusieurs GPU, un seul utilisé (le cas général).** Choisir le bon et le dire. Metal : `MTLCopyAllDevices` et un observateur
d'ajouts/retraits (source : Apple, « Multi-GPU systems ») ; D3D12 : énumération des adaptateurs (source : docs Microsoft) ; Vulkan : les
périphériques physiques. **Piège** : sur portable à GPU hybride, Windows envoie l'image du GPU séparé vers l'écran branché au GPU intégré. Deux
copies avant Windows 11 ; **une seule** avec le « Cross Adapter Scan-Out » (CASO), activé d'office sur les machines qui le
portent (AMD Ryzen 6000 et après, Intel Iris Xe 11e génération et après ; NVIDIA à partir du pilote R515), avec **jusqu'à 16 % d'images par seconde en plus
et 27 % de latence en moins** d'après Microsoft (source : documentation Microsoft « Supporting CASO » ; chiffres par pc.watch.impress.co.jp ;
**chiffres du constructeur**). Avec un commutateur matériel (NVIDIA Advanced Optimus, AMD Smart Access Graphics), l'écran se branche
directement sur le GPU séparé (source : même résumé). **Inférence** : le moteur ne choisit pas seul ; il lit quel GPU possède l'écran, demande
au système le GPU « haute performance », et mesure le coût de la copie de présentation (marqueur de latence).

**Cas 2 : GPU intégré + GPU séparé, travail réparti (« adaptateurs multiples hétérogènes »).** D3D12 : un jeu d'adaptateurs liés se voit comme un seul ;
des adaptateurs quelconques (n'importe quel constructeur, intégré ou séparé) peuvent participer ; le partage passe par des tas
marqués « partagés entre adaptateurs » et des barrières et fences entre adaptateurs ; **ces tas sont dans un pool mémoire peu efficace
pour les GPU séparés ou NUMA**, et la disposition déterministe des textures réduit la bande passante (source : docs Microsoft, « Multi-engine » et
« Shared heaps »). Le seul retour d'expérience trouvé : l'exemple d'Intel (GDC 2020) qui exécute la **simulation de particules sur le GPU
intégré**, avec une file de copie sur le GPU séparé ; le gain dépend de la part du travail déchargée ; une démonstration (Intel HD 530 avec
AMD RX 480) est rapportée par Tom's Hardware (source : Intel, « Multi-Adapter with Integrated and Discrete GPUs » ; aucune
mesure comparable sur matériel récent trouvée, **non vérifié**). Vulkan : mémoire et sémaphores externes (descripteurs de fichiers sous Linux, DMA-BUF) ;
(source : docs Vulkan, « External Memory and Synchronization » ; registre). **Sur Linux, le GPU « secondaire » a longtemps été mal servi** : un billet KDE de
juillet 2026 décrit le travail pour faire les copies multi-GPU aussi vite que possible côté compositeur, et le protocole actuel n'annonce qu'un GPU
utilisable (source : blog KDE, planet.kde.org, 31 juillet 2026).

**Cas 3 : plusieurs GPU liés (même constructeur, même modèle), répartition des images.** Vulkan : groupes de périphériques (noyau depuis 1.1), y compris
un mode où chaque image est présentée par un sous-périphérique différent (source : guide Vulkan, « Device Groups »). Limites : ne couvre
que les GPU que le pilote expose en groupe, pas des GPU mixtes (source : PC Perspective 2017, **ancien**) ; la prise en charge varie : NVIDIA oui, AMD (RADV)
rapporte surtout des groupes de taille un (source : résumé d'une documentation tierce, **non vérifié**). D3D12 : nœuds liés
(source : docs Microsoft). **Aucun retour récent de moteur** n'a été trouvé sur la répartition alternée des images (AFR) : je n'ai
trouvé aucune preuve que des moteurs 2025–2026 la maintiennent (**non vérifié** ; **inférence** : AFR a la mauvaise réputation de la latence supplémentaire
et des effets temporels, qui sont justement ceux dont on a besoin pour la reconstruction temporelle).

**Cas 4 : Apple.** Sur Mac Intel, Metal a des groupes de pairs (`peerGroupID`, `peerCount`, `peerIndex`) pour des GPU reliés par un lien
rapide, et gère l'ajout et le retrait de GPU externes (source : Apple, « Multi-GPU systems » ; pages sur `peerGroupID`). La documentation parle de Macs
Intel pour les cas multiples (source : même page : « Intel-based Mac »). **Inférence** : sur Apple Silicon, un SoC expose un GPU ; la page ne le
dit pas (**non vérifié**).

**Ce que nos documents prévoient.** DEC-148 (plusieurs GPU, identiques ou non, GPU intégré + séparé, des cas prévus), brief P2 (« il
prévoit plusieurs GPU et la mémoire séparée d'une carte graphique »), T-GPU-4 (« un seul device partagé par la scène et l'UI »).

**Écart.** T-GPU-4 dit « un seul device » : il faut dire « un device **par GPU**, un seul par défaut ». Aucun document ne dit
**quel travail** on envoie à un second GPU, ni comment la mémoire s'y partage.

**Ce qui se déchargerait bien (inférence, à mesurer).** Le travail **peu couplé** à l'image : génération d'images intermédiaires ou
agrandissement (si l'un des GPU est moins chargé), simulation de particules ou physique en calcul, cuisson de sondes, débruitage hors ligne, encodage vidéo, rendu
d'aperçus de l'éditeur. Ce qui se décharge mal : tout ce qui retourne dans la même image (coût de copie par le bus ; sur un portable, la copie
traverse la mémoire principale).

**Table.**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Un GPU | cas général | — | mesuré (Metal) |
| Plusieurs GPU, un seul utilisé | GPU de l'écran ou « haute performance », choix forçable | premier GPU | conçu |
| Hybride sans commutateur | rendu sur le GPU séparé, présentation par copie (CASO si le système l'offre) | rendu sur l'intégré | conçu sans être mesuré |
| Intégré + séparé, travail déchargé | calcul asynchrone peu couplé sur le second GPU, résultat copié par tas partagé | tout sur un GPU | conçu sans être mesuré ; bloqué sans second GPU |
| GPU liés (Vulkan groupes, D3D12 nœuds) | **expérience** seulement (répartition par régions d'image, pas par images alternées) | un GPU | conçu, bloqué sans le matériel |
| Mac avec GPU externe | observateur d'ajout/retrait | un GPU | non vérifié |

**Recommandation (R8).** `gpu.md` : (1) le « device » est **un objet par GPU physique**, la liste est lue au démarrage et à chaud (ajout /
retrait) ; (2) le GPU principal se choisit d'après l'écran et la puissance, forçable ; (3) l'API prévoit **dès P2** la notion de ressource
partagée entre deux devices (ses trois traductions : tas partagé entre adaptateurs, mémoire et sémaphore externes, mémoire de pairs) et des compteurs
monotones entre devices, **même si le premier usage n'arrive qu'en P10** ; (4) un seul usage écrit au début : décharger une tâche de calcul peu couplée
sur le second GPU, derrière un module éteint par défaut ; (5) **pas d'AFR** pour le jeu en temps réel (la reconstruction temporelle et la latence
en dépendent) ; une répartition par régions d'image est une piste P10 pour les stations de travail. Banc B-GPU-10 (bloqué tant que la
machine n'a qu'un GPU).

### 2.9 Débogage et plantage du GPU

**État.**

- Vulkan : `VK_EXT_device_fault` donne le type de défaut et, selon le pilote, l'adresse GPU fautive et des « binaires de crash » pour des
  outils ; on peut la rapprocher des plages d'adresses de `VK_EXT_device_address_binding_report` pour retrouver la ressource (source :
  proposition Vulkan ; blog Arm sur les Mali, « Diagnosing VK_ERROR_DEVICE_LOST »).
- NVIDIA Nsight Aftermath (vidages de crash et marqueurs d'événements) ; AMD Radeon GPU Detective (D3D12 depuis août 2023, Vulkan depuis la 1.1) ;
  Microsoft DRED pour D3D12 (source : blog de S. Sherief sur la télémétrie des défauts GPU ; NVIDIA ; AMD GPUOpen). Les vidages du système ne contiennent en général pas
  l'état GPU (source : tutoriel Vulkan « Crash handling »). Aftermath a un coût non nul (même blog).
- Metal : on peut demander que la commande garde des **informations par encodeur** (état « fautif », étiquettes, signets) ; la couche de **validation
  des shaders** instrumente les shaders et peut indiquer l'appel, la fonction et parfois la ligne, car un accès hors limites ne fait
  pas toujours échouer la commande (source : WWDC20 session 10616 ; docs Apple `MTLCommandBufferErrorOption`). Rien trouvé de nouveau pour Metal 4 (**non vérifié**).

**Ce que nos documents prévoient.** EX-10, EX-11, EX-17 de `rhi.md` (état exploitable, validation sans recompiler, fil d'Ariane GPU propre), Q-7 et
Q-8 (granularité, validation en livraison), T-GPU-7 (RenderDoc, PIX, Aftermath).

**Écart.** EX-17 (notre fil d'Ariane) est la bonne idée, car les outils de vendeur ne couvrent pas tout le monde ; mais le texte ne dit pas
**comment** (tampon de marqueurs écrit par le GPU en début et fin de passe, lu après la perte du device) ni à quel coût, ni la **liaison avec les
vidages des outils de vendeur**. Aucun chiffre de coût trouvé.

**Recommandation (R9).** Trois étages, tous derrière des commandes : (1) toujours actif : un petit tampon de marqueurs par frame en vol
(identifiant de passe en début et en fin, écrit par le GPU) ; coût à publier (B-GPU-11) ; (2) en test et en développement :
validation d'API et de shaders (Vulkan, D3D12, Metal) ; (3) à l'exécution, par plateforme : `device_fault` + rapport d'adresses (Vulkan), DRED
(D3D12), informations par encodeur (Metal), et les crochets Aftermath et GPU Detective **quand l'outil est présent** (jamais une dépendance). Le
rapport de plantage écrit la dernière passe, les ressources liées, l'état des files, et les compteurs de pipeline.

### 2.10 Rayons : accès matériel et repli

**État (la partie lumière est dans `etude-rendu.md` et `etude-brevets-lumiere.md` ; ici, l'accès).**

- *D3D12 : DXR 1.2* ajoute les micro-cartes d'opacité (OMM) et le réordonnancement des exécutions de shaders (SER) ; Microsoft annonce **jusqu'à 2,3 fois**
  (OMM, scènes de chemin tracé) et **jusqu'à 2 fois** (SER dans certains cas) ; PC Gamer doute que ces gains arrivent tels quels en images par seconde (source : blog
  DirectX, GDC 2025 ; Tom's Hardware ; PC Gamer). OMM : GPU NVIDIA depuis Turing ; SER : depuis la série 40 ; Intel annonce OMM pour Xe3 (source : Tom's Hardware). Le
  SDK d'agilité 1.619 + SM 6.9 le porteraient (source : 3dtested, **non confirmé par une page Microsoft**).
- *Vulkan.* `VK_EXT_ray_tracing_invocation_reorder` est ratifiée (numéro 582), version multi-constructeurs de l'extension NVIDIA ; `VK_EXT_opacity_micromap`
  est ratifiée (397) ; une version KHR de l'opacity micromap apparaît dans Vulkan 1.4.351 d'après un site d'actualité (source : registre ; digitalcitizen ;
  **non vérifié**). Le support par AMD et Intel n'a pas été trouvé.
- *Metal.* L'API de rayons existe sur les unités ordinaires à partir d'Apple6 ; l'unité dédiée à partir d'Apple9 (M3) (source : `etude-rendu.md`). Tables de fonctions
  d'intersection (source : Apple, doc `MTLIntersectionFunctionTable`). Un article dit « le M4 double les performances de rayons du M3 » d'après l'annonce Apple :
  **non vérifié** (source secondaire).
- *Téléphones.* Mali Immortalis G715, G720, G925 ont des rayons matériels ; Mali G1-Ultra a une deuxième génération d'unité (RTUv2), « sans nouvelle extension » ; Arm a annoncé le
  Mali G2-Ultra NX le 8 septembre 2026, avec une troisième génération ; Adreno 750 et 830 sont mesurés dans le banc Basemark « Mobile Raytracing » (source :
  Arm, newsroom ; Vulkanised 2026 « Mobile Ray Tracing Demystified » ; Basemark).
- *Brevets.* Voir 2.13.

**Ce que nos documents prévoient.** `etude-rendu.md` § 2.4 (tables de chemins), DEC-141 (P10 chemin principal là où le matériel accélère les rayons),
DEC-142.

**Écart.** Côté couche GPU : l'API des **structures d'accélération** (construction, mise à jour, compactage, mise à jour partielle) n'est dans aucune
spec de `rhi.md` ; Metal interdit de mêler rayons et mesh shaders dans la même passe de dessin (étude du rendu, note 6) : le graphe doit le savoir.

**Table.**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Unité de rayons (DXR, Vulkan KHR, Metal Apple9, Mali, Adreno) | rayons matériels via structure d'accélération | rayons en calcul sur structure logicielle (P3c) | conçu sans être mesuré |
| Réordonnancement (D3D12 SER, Vulkan EXT) | tri des rayons avant l'ombrage | sans tri | conçu |
| Micro-cartes d'opacité | alpha testé dans la structure | test alpha dans le shader | conçu |
| Metal avant Apple9 | rayons en calcul sur unités ordinaires | chemin P3c | à mesurer |
| Aucun | chemin P3c (sondes, cônes) | — | — |

**Recommandation (R10).** `gpu.md` expose les structures d'accélération comme une ressource du graphe (construction, mise à jour, compactage, vues), avec des
**capacités séparées** : rayons dans les shaders de calcul (« ray query »), rayons par pipeline, réordonnancement, micro-cartes d'opacité, unité dédiée. Chacune se lit et se
force. Le graphe sait qu'une passe « rayons » et une passe « mesh » ne se mélangent pas sur Metal.

### 2.11 Code ouvert utilisable, et `unsafe` (DEC-083)

Les trois backends ont besoin d'appeler des API qui ne sont pas du Rust (DEC-042) : il faudra des crates-frontière.

| Brique | Rôle | Licence et état d'après ce tour |
|---|---|---|
| `ash` | Vulkan brut | version 0.38 vue comme dépendance de `gpu-allocator` ; **licence non confirmée dans ce tour** (non vérifié) |
| `objc2-metal` | Metal brut, y compris les types de Metal 4 (`MTL4Compiler`, `MTL4Archive`, `MTL4AccelerationStructure`…) | version 0.3 vue ; types Metal 4 présents dans le source généré (source : code source consulté via moteur de recherche) ; **licence non confirmée** |
| `windows` (windows-rs) | D3D12 brut | versions 0.53 à 0.62 vues comme dépendance ; **licence non confirmée** |
| `gpu-allocator` | allocation de mémoire GPU, Vulkan, D3D12, Metal | 0.28.0, **MIT OU Apache-2.0** (source : Cargo.toml de la bibliothèque vue dans le source de Firefox) |
| `wgpu` / `wgpu-hal` | couche GPU sûre au-dessus des trois API | dépôt à double licence MIT OU Apache-2.0 (source : version 0.19.3 de wgpu-hal, **ancienne**) |
| Slang | compilateur | Apache-2.0 avec exception LLVM (source : README) |
| Rust-GPU | compilateur Rust vers SPIR-V | licence **non lue** (non vérifié) |
| Granite | exemple de graphe de rendu et de couche Vulkan | licence **non lue** (non vérifié) |

**DEC-083.** La seule solution « sans `unsafe` dans notre code » trouvée est de s'appuyer sur `wgpu`, qui enveloppe déjà les trois API. Elle est écartée **pour
l'instant** par **inférence** : un moteur qui vise le tas de descripteurs, les graphes de travail, les files multiples à compteurs, l'alias mémoire et
les ensembles de résidence a besoin de contrôles que `wgpu` choisit à notre place ; l'étude Blade note que `wgpu` suit chaque ressource et que son coût
d'enregistrement est de 1,3 à 5,9 fois plus haut dans ses six charges, **sans pouvoir l'attribuer au suivi seul** (source : article Blade). Les
fonctions de `wgpu` n'ont **pas été relues en détail** dans ce tour : **non vérifié**. Le dossier `unsafe` de P2 doit donc refaire cette comparaison avant
l'inscription des crates-frontière.

### 2.12 Par plateforme

| Plateforme | API | Ce que la recherche dit | Écart ou risque |
|---|---|---|---|
| **Windows** | D3D12 (Vulkan aussi) | SM 6.6 (indices), barrières renforcées, graphes de travail 1.0, DXR 1.2, Advanced Shader Delivery, CASO, adaptateurs multiples | ASD : disponibilité floue ; mesh nodes : retail non confirmé |
| **Xbox** | D3D12 (GDK) | ASD déjà en production sur la console portable ROG Xbox Ally ; docs publiques sur devdocs.xbox.com | le reste du kit est sous accord : **non vérifié** |
| **Linux** | Vulkan | tas de descripteurs (RADV 26.1), commandes générées EXT, objets de shader, bibliothèque de pipelines, DMA-BUF ; pré-cache Steam (Fossilize) | multi-GPU côté compositeur encore en chantier (KDE, juillet 2026) |
| **Android** | Vulkan | jalon « Roadmap 2026 » ; Mali (rayons matériels), Adreno (mesh shaders selon Qualcomm) ; GPU à tuiles | profil de base Vulkan 1.4 d'Android et mesh shaders par appareil **non trouvés** ; la fusion de passes est un gain majeur (**inférence**) |
| **macOS** | Metal 4 (Metal 3 pour les anciens) | tables d'arguments, résidence, barrières d'étape, compilateur explicite, archives ; pas d'asynchrone connu côté Unreal | bêta : un plantage du sérialiseur rapporté ; mesh indirect = Apple9 ; un seul GPU sur Apple Silicon (**non vérifié**) |
| **iOS / iPadOS** | Metal 4 (A14+) | mêmes API, GPU à tuiles ; **pas d'atomiques 64 bits complets** sur ces générations (étude du rendu) | mémoire et chauffe : à mesurer |
| **PlayStation** | interface propre au constructeur | **aucune source publique** consultée (accord de confidentialité) | l'interface de P2 est écrite sans elle (DEC-148 point 4) ; tout reste **non vérifié** |
| **Web (export)** | WebGPU | hors de cette étude (étude de l'export web, vague 5) | |

**Un point commun à trois plateformes** : tout chemin qui compte (tas de descripteurs, barrières, graphes, pipelines précompilés) a une forme voisine sur
D3D12 et Vulkan et une forme différente sur Metal. Le moteur écrit l'API de ses concepts (tas, coupure, compteur, pipeline en morceaux), jamais celle d'une API.

### 2.13 Brevets et licences de technique

Je n'ai **pas pu faire la recherche de brevets** de ce tour (budget de recherche web épuisé). Je dis donc seulement ce qui doit être vérifié avant un design, sans présumer du résultat :

- Réordonnancement des exécutions de shaders (SER) : technique d'un vendeur (NVIDIA), maintenant dans une spécification D3D (SM 6.9) et une extension Vulkan
  multi-constructeurs ratifiée ; **le régime de propriété industrielle de ces spécifications n'a pas été lu** (**non vérifié**). Le moteur ne l'utilise que par ces API, donc
  sous la licence de leur spécification ; à vérifier avant tout chemin « maison ».
- Graphes de travail (AMD, Microsoft), micro-cartes d'opacité (NVIDIA, Intel), distribution de shaders précompilés (Microsoft) : même remarque.
- L'étude `etude-brevets-lumiere.md` couvre la lumière (DEC-149) ; rien dans la couche GPU de cette étude n'en dépend.
- Les kits fermés (DLSS, Reflex, Aftermath, Streamline) ne sont jamais le seul chemin (DEC-146, DEC-142). Leur licence (non libre) les rend « en option branchée », hors de `deny.toml`.

---

## 3. Ce qui fera de nous les meilleurs

### 3.1 La combinaison d'ensemble

1. **Un modèle de liaison unique** (R1) : tas + indices + données poussées + résidence ; les trois API le traduisent. Le graphe et les shaders de tri ne voient jamais un « jeu » ou une « table ».
2. **Une couche GPU sans suivi d'état en production** (R2) : le graphe sait, la couche exécute ; un vérificateur strict en développement. Cela évite la perte
   observée sur certaines cartes quand on sur-synchronise (Blade) et la dette d'Unreal où les états sont à la charge de l'appelant.
3. **Des files reliées par compteurs** (R3), l'asynchrone **mesuré puis allumé** par paire de passes.
4. **Un graphe compilé, gardé et réordonnant** (R4), avec alias, fusion à tuiles et rien d'alloué par image : la scène immobile ne coûte presque rien (C-5), là où le graphe d'Unreal est reconstruit à chaque image.
5. **Un pilotage par le GPU en trois niveaux** (R5), le premier partout, les deux autres là où le matériel les porte.
6. **Mesh shaders et rayons comme chemins** (R6, R10), mesurés contre leurs repli.
7. **Aucune saccade de pipeline** (R7) : inventaire propre, pipelines en morceaux, caches exportés vers les formats des trois systèmes.
8. **Plusieurs GPU prévus dans l'API dès P2** (R8), un seul usage écrit au départ.
9. **Un plantage qui s'explique** (R9) : fil d'Ariane maison, plus les outils de vendeur quand ils sont là.

Pourquoi cela bat ce qui existe : Unreal est limité par ses choix (états à la main, graphe reconstruit, pas d'alias ni d'asynchrone sur Metal, compilation
des pipelines tardive : source, specs du dépôt). Les moteurs ouverts (Granite, Blade, wgpu) montrent des morceaux (fusion, absence de suivi, sûreté), aucun ne
réunit trois backends avec un graphe qui réordonne, des pipelines en morceaux et une gestion du second GPU (**inférence** ; je n'ai pas fait de revue exhaustive des
moteurs).

### 3.2 Les dix recommandations

| # | Recommandation | Chantier |
|---|----------------|----------|
| R1 | Un seul modèle de liaison : tas de descripteurs + indices + petites données poussées + résidence ; chaîne de repli par API | P2 `gpu.md` |
| R2 | Pas de suivi d'état par ressource en production ; le graphe émet des coupures groupées par passe ; vérificateur strict en développement | P2 `gpu.md`, `render-graph.md` |
| R3 | Compteurs monotones par file (sémaphore à compteur, fence, événement partagé) ; asynchrone par politique mesurée, jamais présumée | P2 |
| R4 | Render graph compilé et gardé, qui réordonne, alias les transitoires dans des tas placés sur les trois API, fusionne les passes sur GPU à tuiles ; T-GPU-8 passe en MUST pour ces GPU | P2, P3 |
| R5 | Pilotage par le GPU en trois niveaux sous un nom : indirect + compte GPU ; commandes générées ; graphes de travail optionnels | P2, P3 |
| R6 | Mesh shaders comme un chemin à mesurer contre le calcul indirect, jamais supposé gagnant | P3 |
| R7 | Slang en chaîne unique ; inventaire de pipelines propre exporté vers SODB, archive Metal, cache Vulkan ; pipelines en morceaux ; objets de shader pour l'itération seulement ; Rust-GPU en option | P2 `shaders-et-pipelines.md` |
| R8 | Un device par GPU, ressources et compteurs partageables entre devices dès l'API de P2 ; un seul usage au départ (calcul peu couplé sur le second GPU, module éteint) ; pas d'AFR | P2, P10 |
| R9 | Débogage en trois étages : marqueurs GPU maison toujours actifs ; validation en test ; crochets des outils de vendeur et des mécanismes d'API quand ils existent | P2 |
| R10 | Structures d'accélération comme ressource du graphe ; capacités de rayons lues séparément ; passes « rayons » et « mesh » séparées sur Metal | P2, P3c, P10 |

### 3.3 Techniques à la mode qui ne conviennent pas (ou pas encore)

- **Graphes de travail comme cœur du moteur** : pas portables (AMD sur Vulkan, expérimental ; aucun équivalent Apple trouvé) ; en option seulement.
- **Objets de shader comme chemin principal** : la spécification tolère 150 % du coût processeur d'un dessin statique ; hors NVIDIA, les dessins ne sont
  pas aussi rapides (source : proposition Vulkan) ; réservés à l'itération.
- **Répartition alternée des images sur deux GPU** : aucun retour récent de moteur trouvé ; latence et reconstruction temporelle s'y opposent (inférence).
- **S'appuyer sur la seule API de barrières renforcées pour gagner** : une thèse n'y trouve pas de gain ; le gain est dans les barrières évitées (source : thèse ; Blade).
- **Rust-GPU comme langage par défaut** : alpha, compilateur de nuit, pas de sortie directe vers Metal ni D3D12.

---

## 4. Ce que les designs et specs doivent prévoir dès maintenant

| Document | Section ou point | Changement proposé |
|---|---|---|
| `docs/regles/03-techniques-de-pointe.md` T-GPU-1 | tableau | citer le tas de descripteurs de Vulkan (EXT, janvier 2026) et Metal 4 (tables d'arguments + ensembles de résidence) en tête de chaîne ; garder les anciens en repli |
| T-GPU-2 | tableau | Vulkan 1.3+ reste ; ajouter « barrières renforcées D3D12, barrières d'étape Metal 4 » ; résoudre DEC-049 par un banc |
| T-GPU-3 | tableau | remplacer « plusieurs files avec timelines à vérifier » par « compteur monotone par file, trois traductions » ; lever le `[à vérifier]` : événements partagés de Metal 4 couvrent le besoin (source) |
| T-GPU-4 | tableau | « un device **par GPU**, un seul par défaut ; la scène et l'UI partagent le device principal » |
| T-GPU-5 | tableau | ajouter SODB, archive Metal 4, bibliothèque de pipelines Vulkan, caches exportables |
| T-GPU-8 | SHOULD vers MUST pour GPU à tuiles | R4 |
| `gpu.md` § 3 (modèle de threads, ressources) | à écrire | R1, R2, R3, R8, R9, R10 ; capacités lues (liste de DEC-142 + : tas de descripteurs, commandes générées, graphes de travail, mesh indirect, rayons séparés, GPU à tuiles, mémoire unifiée ou non, taille des descripteurs) |
| `gpu.md` § frontières non Rust | à écrire | un dossier DEC-083 qui refait la comparaison avec `wgpu` (2.11) et inscrit les crates-frontière |
| `render-graph.md` | déclaration des passes | « candidate à l'asynchrone » ; « fusionnable » ; « mode d'accès aux rayons » ; ordre libre (réponse à Q-8, Q-13) ; alias placés (Q-4, Q-10) |
| `render-graph.md` | réutilisation | grain par sous-graphe avec empreinte des déclarations (Q-1, Q-2), mesuré par B-GPU-9 |
| `shaders-et-pipelines.md` | chaîne et cache | inventaire propre, trois exports, pipelines en morceaux, pipeline souple de Metal 4, politique du pipeline imprévu (réponse à Q-2) |
| `presentation.md` | présentation hybride | lire quel GPU possède l'écran ; coût de la copie de présentation en marqueur de latence |
| `docs/plan/P2-gpu-et-presentation.md` | « Machine de référence » | corriger : Metal 4 n'est pas « annoncé », il est la principale voie ; ajouter les bancs B-GPU-* |
| `docs/specs/rhi.md` | exigences | ajouter une exigence « structures d'accélération » et une exigence « ressources partagées entre devices » (les specs décrivent Unreal : l'ajout se fait côté design) |

---

## 5. Où le reste se range dans le plan, chantier par chantier

- **P2.** Tout ce qui précède : `gpu.md`, `render-graph.md`, `shaders-et-pipelines.md`, `presentation.md`. Les trois backends sont écrits ; Vulkan et D3D12 sont vérifiés
  par des pilotes logiciels en CI (DEC-148), ce qui ne dit rien de leur vitesse. La liste des chemins conçus sans être mesurés est dans le rapport.
- **P3.** Mesh shaders contre calcul indirect (B1 de l'étude du rendu) ; fusion à tuiles sur les passes du renderer ; premier usage des commandes
  générées par le GPU pour le tri des objets.
- **P3c.** Capacités de rayons lues ; passes de lumière qui profitent de l'asynchrone ; structures d'accélération en repli logiciel.
- **P8.** Rechargement à chaud avec objets de shader ; visionneur des rapports de plantage ; liste des GPU dans l'éditeur.
- **P8b.** Chaîne WebGPU : à traiter dans l'étude de l'export web.
- **P10.** Rayons matériels, réordonnancement, micro-cartes d'opacité, second GPU en production, graphes de travail.
- **Études voisines.** `etude-affichage-latence.md` (présentation hybride, CASO, régularité), `etude-ombres.md` et `etude-image-temporelle.md` (usage du second GPU pour les images intermédiaires).

---

## 6. Les bancs de préparation à écrire (sur la machine de mesure du moment, avec tableau des autres machines à venir)

Tous se lancent un à la fois, sur le M2 Max ; ceux qui demandent un autre matériel sont écrits et bloqués (DEC-142).

| Banc | Mesure | Décide | Matériel |
|------|--------|--------|----------|
| B-GPU-1 liaison | coût de mise à jour du tas, d'ajout et retrait de résidence, de lecture par indice, selon le nombre de ressources | R1 ; Q-4, Q-11, Q-12 de `rhi.md` | M2 Max ; D3D12 et Vulkan à venir |
| B-GPU-2 barrières | placement des barrières (aucune, par passe, par ressource) sur chaînes de passes indépendantes et dépendantes, au sens de Blade | R2 | M2 Max (Metal : suivi du pilote activé) ; autres à venir |
| B-GPU-3 asynchrone | paires de passes (bande passante contre calcul), deux files de Metal 4, gain ou perte | R3 ; Q-9 | M2 Max |
| B-GPU-4 tuiles | passes fusionnées avec attachements sans mémoire contre passes séparées | R4 ; T-GPU-8 ; C-10 | M2 Max |
| B-GPU-5 alias | tas placés avec alias contre ressources dédiées : mémoire, temps de création, coût de barrière d'alias | R4 ; Q-4, Q-10 | M2 Max |
| B-GPU-6 pilotage GPU | dessin indirect, tampon de commandes indirect encodé par le GPU, par lot de 1 000 à 1 000 000 d'objets ; sur D3D12 les graphes de travail si possible | R5 | M2 Max (Metal), autres bloqués |
| B-GPU-7 pipelines | temps de création Metal 4 (compilateur explicite), chargement d'archive, pipeline souple contre pipelines spécialisés, concurrence du sérialiseur | R7 ; C-3 | M2 Max |
| B-GPU-8 shaders | même shader en Slang vers MSL contre MSL écrit à la main : temps de compilation, instructions, vitesse ; couverture de Rust-GPU | R7 ; R-20 | M2 Max |
| B-GPU-9 graphe immobile | coût processeur du graphe gardé contre reconstruit, scène immobile | R4 ; C-5 | M2 Max |
| B-GPU-10 second GPU | bande passante et latence d'une copie entre deux devices ; gain d'un déchargement | R8 | **bloqué** : exige deux GPU |
| B-GPU-11 plantage | coût du tampon de marqueurs ; validation de shaders ; rapport sur un plantage provoqué | R9 | M2 Max |
| B-GPU-12 rayons | intersection en calcul sur Apple8 ; unité dédiée sur Apple9 ; repli P3c | R10 | M2 Max ; M3 et après bloqué |

---

## 7. Questions pour le mainteneur (recommandation en premier)

1. **Plancher des API.** Quelle version minimale par API ?
   *Recommandation* : D3D12 avec modèle de shader 6.6, Vulkan 1.3 avec chaîne de repli (tas de descripteurs, tampon de descripteurs, indexation), Metal 4 principal avec chemin Metal 3 écrit. Autres choix : Vulkan 1.4 obligatoire (perd du matériel), ou un plancher plus bas (plus de chemins).
2. **Le tas de descripteurs de Vulkan est-il le chemin principal alors qu'il n'est encore qu'EXT et peu présent ?**
   *Recommandation* : oui comme tête de chaîne, avec le tampon de descripteurs en repli, parce que la forme est celle de D3D12 et que la proposition dit viser le noyau. Autre choix : tampon de descripteurs d'abord, plus de pilotes aujourd'hui.
3. **Second GPU.** Quelle portée en P2 ?
   *Recommandation* : API prête (ressources et compteurs entre devices), un seul usage écrit (calcul peu couplé), module éteint, pas d'AFR. Autres choix : rien avant P10 (risque de refaire l'API) ou répartition par régions d'image dès P2 (coût élevé sans machine pour la mesurer).
4. **Graphes de travail.** Les écrire dès P2 ?
   *Recommandation* : oui, comme module optionnel D3D12, derrière le niveau 1 qui marche partout ; Vulkan AMDX seulement en expérience. Autre choix : attendre une norme multi-constructeurs.
5. **Rust-GPU.** Quelle promesse ?
   *Recommandation* : option admise, vérifiée en CI à vide, aucune promesse avant B-GPU-8. Autre choix : le retirer du brief P2 (risque R-20).
6. **Le convertisseur de shaders d'Apple et les bibliothèques DXIL de Microsoft** sont-ils admis comme outils de compilation, à côté du moteur, sans entrer dans le jeu livré ?
   *Recommandation* : oui comme outils de build, après lecture de leurs licences ; jamais dans le jeu livré. Autre choix : se limiter à Slang seul, avec le risque Metal.
7. **Rapports de plantage.** Envoyés à quelqu'un ?
   *Recommandation* : écrits en local seulement, partageables par commande, rien envoyé sans accord explicite du joueur.

---

## 8. Ce qui reste un pari

- Gain réel de l'asynchrone sur Apple (aucun chiffre trouvé) ; gain de la fusion de passes sur Apple (aucun chiffre Apple trouvé, mais forte inférence).
- Qualité du code Metal généré par Slang (« expérimental ») ; stabilité du compilateur Metal 4 sous plusieurs threads.
- Utilité d'un second GPU : tout dépend du bus et du travail choisi.
- Mesh shaders contre calcul : les sources vont de 1,3 fois (NVIDIA, Lucy, RTX 3090) à une perte, selon la charge.
- Disponibilité réelle d'Advanced Shader Delivery hors Xbox App.

---

## 9. Ce qui n'est pas vérifié

- **Recherches échouées par épuisement du budget web** : convertisseur DXIL vers Metal d'Apple (existence connue de mémoire, licence inconnue) ; `VK_KHR_pipeline_binary` ; déchargement sur un second
  GPU (mesures récentes, cadence d'images, bande passante) ; état 2026 des graphes de travail dans Vulkan et de leurs nœuds de mesh en D3D12 « retail » ; brevets (2.13).
- **Licences non lues** : ash, objc2-metal, windows-rs, Rust-GPU, Granite, Naga, SPIRV-Cross, bibliothèques DXC de Microsoft. Aucune ne doit entrer avant lecture de sa licence contre `deny.toml` (DEC-061).
- **Chiffres de seconde main** : +39 % des graphes de travail (presse, méthode non vue) ; 95 % du temps de chargement avec ASD sur Forza Horizon 6 (presse) ; « le M4 double les rayons du M3 »
  (site secondaire) ; 20,7 contre 7,4 milliards de triangles par seconde (via un blog, matériel non lu) ; CASO 16 % et 27 % (via un site japonais, chiffres du constructeur).
- **Étude Blade** : date de juillet 2026, page lue **tronquée** (46 731 caractères non lus), auteurs non nommés, charges synthétiques ; pas relue par des pairs à ma connaissance.
- **Disponibilité** : tas de descripteurs sur les pilotes AMD, Intel, Mali, Adreno ; mesh shaders sur Mali ; profil de base d'Android ; SDK d'agilité 1.619 et SM 6.9 (une seule source secondaire) ; support de DXR 1.2 par AMD, Intel et Qualcomm.
- **Apple** : pas de page lue sur le fonctionnement de la mémoire « sans mémoire » sur Metal 4 dans ce tour ; pas de mesure de coût de l'ensemble de résidence ; un seul GPU sur Apple Silicon, y compris les
  puces multi-puces (de mémoire, non vérifié) ; plantage du sérialiseur de Metal 4 rapporté sur macOS 27.2 bêta.
- **PlayStation** : rien de public ; tout est à lire dans le kit du constructeur.
- **D3D12** : les fences comme compteurs, ExecuteIndirect et SM 6.6 sont connus de mémoire dans cette étude hors de la proposition Vulkan.
- **Moteurs concurrents** : aucune revue exhaustive de ce que font d'autres moteurs (au-delà d'Unreal, de Granite, de Blade et de wgpu).

---

## Sources (consultées le 18 novembre 2026, sauf mention)

- Phoronix, « Vulkan 1.4.340 Released With Descriptor Heap & Other New Extensions », 23 janv. 2026 ; Phoronix, « Mesa 26.1 RADV merges descriptor heap » ; GamingOnLinux, janv. 2026.
- Khronos, « Simplifying Vulkan one subsystem at a time » (5 févr. 2026) ; Khronos, « Vulkan introduces Roadmap 2026 and new descriptor heap extension » ; Phoronix, « Vulkan Roadmap 2026 Milestone ».
- docs.vulkan.org : proposals `VK_EXT_descriptor_heap`, `VK_EXT_shader_object`, `VK_EXT_device_generated_commands`, `VK_EXT_device_fault`, `VK_AMDX_shader_enqueue`, `VK_EXT_ray_tracing_invocation_reorder` ; guides « Tile Based Rendering Best Practices », « Device Groups », « External Memory and Synchronization » ; tutoriels « Timeline Semaphores », « Crash Handling ».
- Apple : WWDC25 session 205 « Discover Metal 4 » ; documentation « Understanding the Metal 4 core API », « Resource synchronization », « Using the Metal 4 compilation API », `MTL4Archive`, `MTL4PipelineDataSetSerializer`, « Indirect command encoding », « Multi-GPU systems », `MTLDevice.peerGroupID` ; WWDC20 session 10616 ; page « Support for Metal on Apple devices » ; fils du forum développeurs 844755 et 856142.
- Microsoft : blog Xbox Game Dev, « GDC 2026: Advanced Shader Delivery on Windows » (12 mars 2026) ; docs D3D12 « Multi-engine », « Shared heaps », « Supporting CASO » ; spécification D3D12 Enhanced Barriers ; DirectX Developer Blog, « Announcing DXR 1.2 … GDC 2025 ».
- AMD GPUOpen : « GPU Work Graphs mesh nodes in Microsoft DirectX 12 » (juillet 2024, mis à jour 24 nov. 2025) ; « GPU Work Graphs in Vulkan » ; GDC 2017 « Asynchronous Compute Deep Dive » ; « Maxing out GPU usage in nBodyGravity » ; Radeon GPU Detective 1.1.
- NVIDIA : diapositives GDC 2019 « Nsight GPU Trace » (L. Bavoil) ; blogs « New Vulkan device generated commands », « Using mesh shaders for professional graphics » ; Nsight Aftermath SDK.
- « Global Pass Barriers Without Per-Resource RHI Tracking: A Cross-Vendor Study with Blade », juillet 2026, huggingface.co/papers/2607.26506.
- Arm : diapositives GDC 2020 (zeux.io/data/gdc2020_arm.pdf) ; blog « Diagnosing VK_ERROR_DEVICE_LOST on Mali GPUs » ; Newsroom (Mali G1-Ultra, G2-Ultra NX) ; Vulkanised 2026 « Mobile Ray Tracing Demystified ».
- Khronos, présentation « Slang in action » (2026) ; communiqué Slang (nov. 2024) ; dépôt Slang (licence) ; docs.rs `shader-slang`.
- Rust GPU : dépôt, blog (avril 2025), PenguinPulse (avril 2026).
- Tom's Hardware, Neowin, PC Gamer, 3dtested sur DXR 1.2 ; Intel, « Multi-Adapter with Integrated and Discrete GPUs » (GDC 2020) ; Tom's Hardware (Intel HD 530 + RX 480) ; pc.watch.impress.co.jp (CASO) ; planet.kde.org (31 juill. 2026).
- JCGT 12(2), 2023 (mesh shaders) ; blog johannesugb.github.io ; Jon Peddie Research / UL (3DMark mesh shader) ; Qualcomm « Adreno GPU on Mobile: Best Practices » ; Phoronix « Mesa 26.2 ».
- Granite (dépôt de H.-K. Arntzen) ; Vulkanised 2026 (diapositives sur un render graph) ; GamingOnLinux (Fossilize, 2020) ; thèse sur les barrières renforcées (uppsatser.se) ; PCPer (Time Spy, 2016, et limites multi-GPU Vulkan, 2017).
- Dépôt : `docs/specs/rhi.md`, `shaders-et-pipelines.md`, `render-graph.md`, `docs/plan/P2-gpu-et-presentation.md`, `docs/regles/03-techniques-de-pointe.md`, `docs/references/etude-rendu.md`, `docs/plan/decisions.md` (DEC-140 à DEC-150).
