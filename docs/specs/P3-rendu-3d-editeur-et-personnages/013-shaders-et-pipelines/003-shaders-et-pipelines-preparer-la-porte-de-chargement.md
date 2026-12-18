# shaders-et-pipelines — 3. Architecture … 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13) (partie 2/2)
Index : [shaders-et-pipelines.md](001-shaders-et-pipelines-sommaire-et-validation.md)

### 3.8 Préparer : la porte de chargement, la largeur, les créations d'avance (C-3, S1, EX-1, EX-6, Q-4, Q-10)

**Tout pipeline passe par `shader`.** Un propriétaire de passes obtient ses `PipelineId` par
`ShaderSystem::request(recette, valeurs, besoin, propriétaire)`. `shader` remplit la description,
crée par `gpu.create_pipeline` (état `Pending`), ou rend le pipeline existant.

**C-3, tel qu'il est promis aujourd'hui, et tenu sans rien retirer.** La promesse est écrite à quatre
endroits : `gpu.md` §3.14 (le compteur `created_after_load`, qui compte **toute** création après
`GpuDevice::mark_loading_done`) et §12 (l'essai bloquant `no_pipeline_created_after_load`), la règle 05
(« le banc échoue si le compteur bouge après la fin du chargement »), la recommandation R7 (g) de
l'étude GPU, et le brief de P2 (D6 : « zéro compilation de pipeline après le chargement »). Ce design
la tient **telle quelle** : au défaut (`shader.after_load.creations = none`), aucune création, d'aucune
sorte, n'a lieu dans un jeu livré après la fin du chargement. Pour cela :

1. **Toute la partie atteignable de l'inventaire est demandée `ForLoad` à la première porte** (§3.6 :
   le contenu de toutes les scènes du jeu, toutes les valeurs que les niveaux de rendu et les réglages
   déclarés peuvent prendre, toutes les options d'un catalogue) ; elle reste résidente jusqu'à l'arrêt
   du module (Q-10).
2. **Après la porte, `request` ne crée plus rien** : une demande `Ahead` ou `Reconfigure` trouve son
   pipeline déjà prêt, puisqu'il est à l'inventaire ; une combinaison absente de l'inventaire est un
   **cas imprévu** (§3.9) : repli, compté, capté, jamais créé.
3. **Les créations du développement** (rechargement à chaud, `shader.axis.measure`, `shader.prepare.run`
   lancé à la main) n'existent que dans l'hôte éditeur et une sortie de développement ; elles font
   bouger le compteur, honnêtement. Le banc de C-3 joue une sortie de livraison, aux réglages par
   défaut, et n'en lance aucune.
4. **Les politiques qui créeraient après le chargement** (`shader.after_load.policy = fast_link` ou
   `background`, §3.9) ne sont jamais le défaut d'un jeu ; un projet qui les choisit fait bouger le
   compteur, et le banc de C-3 le dit.

Le coût de cette lecture est le temps de la première porte d'un très grand jeu (tout l'inventaire
d'un coup) : il est mesuré et publié (Q-4, `bench/pipelines-chargement`, à un worker et à tous).

| Besoin | Quand | Effet au défaut (`after_load.creations = none`) | Effet sous la lecture (a) de la question 1 (`after_load.creations = ahead`) |
|--------|-------|----------------------------------------------|------------------------------------------------------------------------------|
| `ForLoad` | pendant un chargement | entre dans la porte : le chargement ne finit pas avant `Ready` ou `Failed` | idem |
| `Ahead` | chargement progressif d'un asset prévu (P4, P6), pendant le jeu | rend le pipeline déjà prêt ; absent de l'inventaire : cas imprévu (§3.9) | création hors de la porte, cause `ahead`, sous plafond et budget (ci-dessous) ; l'asset n'est prêt à dessiner qu'avec ses pipelines |
| `Reconfigure` | un réglage changé demande un autre jeu de variantes | rend les pipelines déjà prêts (toutes les valeurs atteignables sont à l'inventaire) ; l'ancien rendu reste jusqu'à la bascule au point de service | création en fond, cause `reconfigure`, même budget ; l'ancien rendu reste jusqu'à ce qu'elles soient prêtes |
| `OnDemand` | un dessin découvre une combinaison après le chargement | **aucune création** : repli (§3.9) | idem, cause `on_demand` si une politique non défaut en crée |

**Si le mainteneur répond (a) à la question 1** (et seulement alors) : la demande G-S4 à `gpu.md` entre
en vigueur (une cause par création, des compteurs par cause), la définition de C-3 s'amende dans la
règle 05 et dans le brief de P2 (« créations **à la demande** après le chargement : 0 », les autres
causes publiées à part : écart déclaré au §13.1), et la valeur `ahead` de
`shader.after_load.creations` est déclarée, offerte à un projet dont le monde ne tient pas en une
porte ; le défaut d'un projet neuf reste `none`. **Tant que la question n'est pas tranchée, ou si elle
l'est en (b)**, G-S4 n'est pas écrite, la valeur `ahead` n'existe pas, et l'essai
`no_pipeline_created_after_load` de `gpu.md` reste le juge de C-3, tel qu'il est validé. L'essai de
`render-graph.md` §12 (`recompiling_the_graph_compiles_no_pipeline`) est tenu sous les deux réponses.

**S1, tenue telle que `render-graph.md` (VALIDÉ) l'écrit.** `graphe-L1`, en cours de code sur la
branche `lot/graphe-L1`, écrit ce que dit §3.6 de `render-graph.md` : chaque passe déclare ses
pipelines (`PassDecl::pipeline(id)`), et **la forme compilée en tient la liste**, « donnée à
`shaders-et-pipelines.md` au chargement ». Ce design **reçoit cette liste**, sans rien demander de la
changer : la façade, à chaque forme compilée pendant un chargement, la remet à
`ShaderSystem::admit_shape(device, pipelines, owner)`. `shader` y vérifie que chaque identifiant vient
de lui (un identifiant inconnu est refusé, `shader.unknown_pipeline`, avec la forme qui le déclare),
fait entrer dans la porte ceux qui ne sont pas prêts, et compte la forme comme propriétaire de chacun
(Q-10). Une forme compilée **après** le chargement (cent recompilations de l'essai du graphe) passe
par la même fonction : ses pipelines sont déjà prêts, rien n'est créé ; un identifiant non prêt y est
compté et la passe est sautée avec son groupe, comme `render-graph.md` le dit. La liste n'est donc
pas une seconde source : les identifiants viennent de `shader` (`request`), la liste les rattache à la
forme et à la porte. Les deux autres points demandés à `render-graph.md` (le refus nommé d'un écart de
cibles, la déclaration des variantes de repli) partent dans un lot à part, `graphe-accord-pipelines`
(§13.6, §14), sur des fichiers neufs, après `graphe-L1` : rien de `graphe-L1` n'est à refaire.

**La façade attend la porte** avant `GpuDevice::mark_loading_done` (demande à `core.md`).

**La largeur, API par API.** Qui fait le travail d'une création, et sur quel fil :

| API | Ce que fait une création | Drapeau de la tâche, plafond | Largeur |
|-----|--------------------------|------------------------------|---------|
| Metal 4 | `MTL4Compiler` asynchrone, sur une file de qualité de service choisie ; « multithread par défaut, s'adapte au matériel » ([Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)) | aucune tâche du moteur : la fonction de fin de Metal prévient `gpu` | le compilateur répartit lui-même |
| Metal 3 | **création asynchrone** : `newRenderPipelineStateWithDescriptor:completionHandler:` « rend la main tout de suite », la fonction de fin est appelée quand le pipeline est prêt ; `shouldMaximizeConcurrentCompilation` de l'appareil fait employer « autant de fils que possible » à la compilation ([WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/)) ; demande G-S8 à `gpu.md` | aucune tâche du moteur | le système répartit ; la compilation maximale est allumée pendant la porte et éteinte dès `mark_loading_done`, pour rendre les cœurs à l'image |
| Vulkan | un appel de création par pipeline, sur le fil appelant, **non coupable** | tâche de fond de `gpu` (bande `Deferred`, `gpu.md` §3.14), **sans** `TaskFlags::BLOCKING` : elle calcule, elle ne dort pas (le drapeau est réservé à un fil qui s'endort sur une entrée-sortie, `ordonnanceur.md` §3.13) ; `task.service.max_blocking` ne s'applique donc pas | les workers de la famille de service (`s` de `ordonnanceur.md` §3.3) |
| Direct3D 12 | un appel de création par pipeline, **non coupable** | idem | idem |

**Ce que cela donne selon la machine.** Une création non coupable ne peut pas tourner sur un worker de
frame (elle n'est pas un « travail en pas », `ordonnanceur.md` §3.13). Sur un PC de seize cœurs d'un
seul niveau, la règle de §3.3 de l'ordonnanceur donne `s = 1` : la porte préparerait sous Vulkan et
Direct3D 12 **sur un seul fil**. Sur la machine de mesure (Metal), rien de cela ne joue. **Demande
d'amendement à `ordonnanceur.md`** (§13.6), qui **n'est le prérequis d'aucun lot de ce design** : un
travail non coupable déclaré « préparation » est admis sur les workers de frame **quand aucune piste
ne joue** (écran de chargement, porte d'un éditeur arrêté), et seulement là ; dès qu'une piste joue, il
retourne à la famille de service. Le temps de la porte est publié **à un worker et à tous**
(`bench/pipelines-chargement`) : il dit ce que vaudrait l'amendement et ce que vit une petite machine.
Vulkan offre aussi la création « d'essai » qui échoue au lieu de compiler si le pipeline n'est pas
dans le cache (`VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT`, cœur de Vulkan 1.3) :
proposée à `gpu.md` (G-S8 b) pour servir d'abord, en quelques microsecondes, ce que le cache tient.

**Les créations d'avance pendant le jeu** (lecture (a) seulement). `Ahead` et `Reconfigure` ont un
**plafond** de créations en cours (`shader.ahead.max_in_flight`, défaut 1) et un **budget** de
créations lancées par seconde (`shader.ahead.max_per_second`), parce qu'une création non coupable
sous Vulkan ou Direct3D 12 occupe un worker de service. Leur effet sur la régularité est mesuré :
scénario « chargement progressif » de `bench/pipelines-chargement`, C-6 publié avec et sans créations
d'avance.

**L'ordre** (`shader.prepare.order`). Le but de la porte est sa **fin** : avec m créateurs, lancer
**les créations les plus longues d'abord** (durée lue dans les statistiques de l'inventaire, §3.6 ; à
défaut, la taille des artefacts) borne la fin à 4/3 de l'optimum (ordonnancement « LPT » de Graham,
*Bounds on Multiprocessing Timing Anomalies*, SIAM J. Appl. Math. 17(2), 1969) ; lancer dans l'ordre
de la première image laisserait une création longue partir en dernier et allonger seule la fin. Les
programmes du moteur passent en tête (sans eux, aucune image). **Escalade de priorité** : `shader` ne
remet à `gpu` qu'un nombre borné de créations à la fois (`shader.prepare.in_flight`) et garde le reste
dans sa propre file ; une demande `Ahead` dont l'asset devient nécessaire plus tôt passe en tête. Un
chargement qui dépasse `shader.prepare.warn_after_ms` le dit, avec les pipelines restants ; il ne coupe
jamais.

**Pipelines résidents (Q-10, SHD-F9, CL-8).** Chaque pipeline a un compte de propriétaires (formes,
assets, sorties). Au défaut, tout l'inventaire reste résident jusqu'à l'arrêt du module : rendre un
pipeline obligerait à le recréer, donc à créer après le chargement. Sous la lecture (a), un pipeline
sans propriétaire est rendu après `shader.release.after_unload_ms`. Jamais de minuterie
d'inactivité ; `shader.trim` rend tout de suite ce que plus rien ne demande (un outil de
développement : sous le défaut, ce qui est rendu ne revient qu'au chargement suivant, et le dit).

### 3.9 Jamais d'attente : la chaîne de repli (EX-21, Q-2, Q-11, SHD-F2, SHD-F4, SHD-F21)

Au dessin, le propriétaire pose un `PipelineId` qu'il tient. S'il découvre une combinaison qu'il n'a
pas demandée, il lit la **table des variantes** (`VariantTable::get`, tableau trié publié au point de
service, sans allocation ni verrou) :

1. **la variante spécialisée**, si elle est prête ;
2. sinon **la variante à branchements** de la recette : **même image**, plus lente ; le cas est
   déposé dans une file bornée ;
3. sinon la **matière neutre** du moteur pour cette famille et cette passe, comptée ;
4. sinon la passe est **sautée avec son groupe** (`gpu.pipeline_not_ready`), comptée.

**Un cas déjà vu est compté une fois.** Au point de service, `shader` range chaque cas dans un
ensemble de cas connus (capacité réservée, `shader.unforeseen.distinct_slots`) : `shader.unforeseen`
compte les cas **distincts**, inscrits une seule fois dans la capture ; les dépôts répétés d'un même
cas ne font que monter son compte d'usages en repli. La file de dépôt pleine perd un dépôt, compté
(`shader.unforeseen.dropped`), jamais une attente.

**Pour que le repli tienne avec le graphe de rendu.** `render-graph.md` refuse à l'enregistrement un
pipeline qu'une passe n'a pas déclaré (`undeclared_pipeline`) : le repli d'une passe qui ne déclare que
la variante spécialisée serait refusé. **Aucune règle d'auteur n'est demandée** : `gpu` garde, avec
chaque pipeline, ses deux replis (la variante à branchements de sa recette et la matière neutre de sa
famille et de sa passe, G-S2), que `shader` lui donne à la création ; la compilation du graphe **ajoute
d'elle-même** à la déclaration d'une passe les replis de chaque pipeline qu'elle déclare, lus par
`GpuDevice::pipeline_fallbacks(id)`, et les met dans la liste de la forme (donc dans la porte). C'est
le point (3) de la demande à `render-graph.md`, porté par le lot `graphe-accord-pipelines` (§13.6,
§14). **Avant lui**, le repli d'un pipeline non déclaré est refusé et compté, la passe dessine sans ce
dessin : une perte comptée, jamais une attente ; la première image (§14.1) ne l'emploie pas, son
inventaire étant complet.

**Une liste de pipelines choisis par la carte** (pilotage de niveau 2, T-GPU-12 ; `gpu.md` §3.15 :
tampon indirect dont chaque commande pose son pipeline sous Metal, commandes générées sous Vulkan,
sans objet sous Direct3D 12). Le propriétaire n'y pose pas un pipeline : la carte choisit un **indice**
dans une liste. **Règle** : chaque case de la liste reçoit, par la même chaîne, le meilleur pipeline
prêt de sa recette et de ses valeurs (spécialisé, sinon à branchements, sinon la matière neutre) ;
**l'indice d'une case ne change jamais**, seul son contenu monte en qualité. `shader` remplit les cases
par `VariantTable::fill_list` (sans allocation, dans un tableau que tient le propriétaire) ; quand une
variante spécialisée devient prête, il le dit au point de service, et le propriétaire refait la liste
de `gpu` (`create_pipeline_list`) avec les mêmes indices ; l'ancienne vit jusqu'à son dernier usage
par la carte (retrait au compteur, `gpu.md`). Une case pour laquelle aucun des trois n'est prêt rend
la liste **non prête** : la passe est sautée avec son groupe, comptée, comme un pipeline non prêt
(`gpu.pipeline_not_ready`) ; jamais une case vide, que la carte lirait. Essai
`gpu_chosen_list_slot_falls_back_without_waiting` (`shader-L1`).

**Après le chargement, rien n'est créé par défaut** (`shader.after_load.policy = never`) : le cas
imprévu est capté, versé à l'inventaire (§3.6) et préparé au chargement suivant. Autres valeurs, jamais le défaut d'un jeu
temps réel, et chacune fait bouger le compteur de C-3 quand elle crée : `fast_link` (lier à partir de morceaux déjà compilés, §3.15), `background` (compiler la
spécialisée en fond, comme Godot 4.4 :
[documentation](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html)),
et `wait_offline`, réservée à une sortie dont l'horloge est hors temps réel (§3.17).

**Un écart de cibles n'est pas un cas imprévu** : si la forme des cibles d'une passe diffère de la
`TargetShape` d'un pipeline qu'elle déclare, la compilation du graphe **refuse en le nommant**, avec
un code du domaine `render_graph` (`render_graph.target_mismatch`), sauf cibles flexibles sous Metal 4
(point (2) de la demande à `render-graph.md`, lot `graphe-accord-pipelines`).

**L'image égale** : `branching_matches_specialized_image` rend chaque recette du moteur sous ses deux
formes et compare ; une recette qui diffère est refusée à la préparation. **La tolérance dépend de la
cible** : cible normalisée sur n bits (8 bits, 10 bits de HDR10, 16 bits) : au plus
`shader.check.branching_tolerance` pas de quantification de **cette** cible par canal (1 pas : 1/255 sur
8 bits, 1/1023 sur 10 bits) ; **cible flottante** (16 ou 32 bits, image linéaire étendue ou HDR) : écart
relatif au plus `shader.check.branching_tolerance_relative` (défaut 2⁻¹⁰, l'écart entre deux nombres
voisins d'un flottant de 16 bits autour de 1), avec un plancher absolu de 2⁻¹⁴ (le plus petit
flottant normal de 16 bits) pour les valeurs proches de zéro. **Pourquoi pas zéro** : les deux formes
font les mêmes calculs, mais le compilateur du pilote peut fusionner une multiplication et une
addition dans l'une et pas dans l'autre, d'où un arrondi de différence par chaîne d'opérations. Cet
essai exige une carte et des shaders compilés : il vit dans le module `sealed_tests` de sa crate,
sous le garde existant de l'étape `sealed-draw` (§12) ; **jamais compté comme passé sans avoir
tourné**.

### 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13)

**Un paquet par API** :

| Partie | Contenu |
|--------|---------|
| en-tête | version du format, API, identité du compilateur ; **aucun horodatage** : l'identité du paquet est l'empreinte de son contenu (deux constructions des mêmes sources donnent les mêmes octets) |
| table signée | ses octets, tels quels (forme ci-dessous), et sa signature Ed25519 (64 octets, `gpu.md` §3.14) |
| artefacts | octets par point d'entrée |
| interfaces | `ShaderInterface` : structures et empreintes, réflexion |
| recettes | axes, sortes, état fixe, forme des cibles, variante à branchements |
| inventaire | §3.6, avec ses statistiques |
| archives | archive de Metal (scellée) ; sous Windows, la référence de la base d'états livrée par le magasin |

**La forme de la table signée, reprise telle quelle** (`workspace.md` amendement 50 point 5 ;
`gpu.md` amendement 62 ligne 13 (b)) : **un mot de 32 bits petit-boutiste, la version `1`** ; **le
nombre d'artefacts** (mot de 32 bits petit-boutiste) ; puis **par artefact**, dans l'ordre des
artefacts du paquet, **son empreinte BLAKE3** (32 octets, un `t3dd_collections::ContentHash`), **le
nombre de ses capacités** (mot de 32 bits), et **chacune, sa longueur** (mot de 32 bits) **avant ses
octets UTF-8**. La signature est déterministe (RFC 8032, sans bruit) : une même table et une même clé
donnent la même signature. **Un seul lecteur** : `verify_package` des frontières (`seal.rs` de
`t3dd_metal_bridge`, et ses pendants Vulkan et Direct3D 12 à leurs lots L2) ; **un seul écrivain** :
`t3dd_shader_package::signed_table_bytes`, **sous l'option `write` de la crate, que le jeu et le module `shader` ne prennent pas** (seuls `t3dd_shader_build` et l'outillage l'allument : le jeu livré ne contient pas l'écrivain), avec sa propre erreur, `SignedTableError`, dans le même fichier neuf `src/signed_table.rs` (rien n'est ajouté à `PackageError`, fichier de `shader-L1`), où `shader-build-L1` déplace celui de l'outillage
(`xtask/src/test_shaders.rs`, `table_bytes` et `TABLE_VERSION`) sans en changer un octet ; l'outillage
l'appelle ensuite. « L'ordre des artefacts du paquet » est l'ordre des clés des travaux (§3.11) dans
un paquet du moteur, l'ordre des sources dans le paquet d'essai de l'outillage : la forme ne dit que
l'ordre, l'écrivain le reçoit. Un changement de forme ne toucherait que ces deux places, et ferait
monter la version.

Le paquet est un fichier `rkyv` **lu d'un trait dans un tampon aligné**, **vérifié une fois** (`rkyv`
avec contrôle d'octets, puis `gpu.verify_package`), puis lu en place. **La lecture est un travail de
fond du module** (`core.md` amendement 86 : `ModuleOpener::spawn_background`, validé) : `shader` pose
un `BackgroundWork` qui possède le chemin, lit le fichier et fait le contrôle d'octets de `rkyv` ;
ses `JobTraits` le disent **bloquant** (il dort sur une lecture de fichier : l'étagère bloquante de la
bande `Deferred`, au plus `task.service.max_blocking` à la fois, amendement 86 point 4) ; jamais un
worker de frame, jamais un pas de l'image. Le module reçoit `PackageBytes` dans `background_done`, au
point de service, appelle `gpu.verify_package` (une vérification de signature, une fois par paquet)
et déclare les recettes. Un second chargement du même chemin annule le premier par son ticket.
La projection en mémoire est écartée : elle est `unsafe` (`memmap2::Mmap::map`) et le gain
est nul pour un fichier lu une fois. Pas de compression en P2 (P4).

**Le poids du paquet, et la vie de ses octets.** Ordre de grandeur, à mesurer : le paquet du moteur
en P2 compte quelques dizaines de programmes, de l'ordre de 1 à 5 Mio par API ; un jeu de 2 000
programmes, de l'ordre de 20 à 60 Mio (SPIR-V et bibliothèques Metal de quelques dizaines de Kio
chacune). Les tables (recettes, interfaces, inventaire) restent en mémoire tant que le module vit ;
les **octets des artefacts** suivent `shader.package.keep_bytes` : `release_after_load` (rendus une
fois la porte passée) ou `keep`. **Le défaut est une règle** : `release_after_load` quand plus rien ne
peut créer après la porte (sortie de livraison, `after_load.creations = none`, aucun rechargement),
puisque les octets n'y servent plus ; `keep` sinon (hôte éditeur, rechargement, lecture (a) de la
question 1), pour recréer sans relire le disque ; une création tardive qui les trouve rendus relit le
fichier par le même travail de fond, hors image. Le poids réel et la mémoire tenue sont publiés par `bench/pipelines-chargement`.

**Archive de Metal (Q-6, SHD-F14, CL-15).** À la préparation, l'inventaire est exporté en script de
pipelines ; `metal-tt` en tire des binaires pour les familles de `shader_build.archive.metal.gpu_families`
(défaut : **les familles que porte la cible de déploiement** du projet, version minimale des systèmes
d'Apple visés), à côté de la forme intermédiaire
([WWDC22 10102](https://developer.apple.com/videos/play/wwdc2022/10102/)). Au chargement, la création
cherche d'abord dans l'archive (`MTL4Archive` : forme intermédiaire, binaires propres au GPU et au
système, ou les deux, [documentation](https://developer.apple.com/documentation/metal/mtl4archive)) ;
un binaire refusé retombe sur la forme intermédiaire, au chargement.

**Base d'états de Windows (Advanced Shader Delivery).** Une SODB est « un fichier indépendant du GPU
qui contient les shaders et les pipelines », compilé par la plateforme par famille de carte
([spécification](https://microsoft.github.io/DirectX-Specs/d3d/StateObjectDatabase.html)).
`shader_build.archive.generate` l'écrit par l'outil de Microsoft lancé à part, sous Windows.
**Disponibilité, tranchée par le billet de Microsoft du 2026-10-21** : « largement disponible dans
l'écosystème Windows », sur cartes AMD (RDNA 1 à 4), Intel (Arc B570, B580, Core Ultra séries 2 et 3),
NVIDIA (toutes les RTX) et Qualcomm (Snapdragon X2), Windows 11 24H2 au moins, par le Microsoft Store
et l'application Xbox sur PC, « bientôt » par la boutique de l'éditeur de l'app de référence et Steam
([billet](https://devblogs.microsoft.com/directx/advanced-shader-delivery-is-available-now-across-hardware)).
**Plusieurs bases par jeu** (découpées par contenu téléchargeable) depuis Agility 1.620, mais « la
prise en charge de plusieurs bases par titre depuis Xbox n'est pas disponible pour l'instant »
([annonce du 2026-10-28](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/)) :
`shader_build.archive.generate` écrit **une base par sortie Xbox**, une par paquet de contenu
ailleurs. Le chemin est conçu, non mesuré (aucune machine Windows ici) ; il ne dépend plus que du
magasin choisi par le projet.

**Vulkan** n'a pas de forme préparée neutre de la carte ; le cache du pilote et les binaires KHR sont
à `gpu.md` §3.14.

**Invalidation (EX-15, Q-5, CL-10, CL-14).** `DriverIdentity` change : `shader.cache_invalidated`,
recompilation au chargement suivant. Aucune purge en bloc.

**Le cache du pilote se vide par commande** (`shader.pipeline_cache.clear`), par une fonction de
`gpu` qui seule y touche (G-S5) ; **l'archive moissonnée en développement** par le sérialiseur de
Metal 4 s'exporte par `shader.archive.export`, par une fonction de `gpu` (G-S6) : la frontière est
seule à écrire ces fichiers (`gpu.md` §3.14).

