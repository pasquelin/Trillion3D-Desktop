# Graphe de rendu — 3. Architecture … 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, GRF-R12) (partie 2/2)
Index : [Sommaire et validation](001-render-graph-sommaire-et-validation.md)

### 3.10 La mémoire des transitoires : placement compilé, partagé par appareil (EX-4, Q-4, Q-10, GRF-R3, GRF-R4, GRF-R5)

**Le placement** se fait à la compilation, par classe de tas que l'appareil exige (Direct3D 12 au
palier 1 : tampons, cibles, autres textures ; palier 2, Vulkan et Metal : une classe ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8).
Chaque transitoire a une taille et un alignement (lus par `010-carte-graphique/001-gpu-sommaire-et-validation.md` : l'empreinte de sa description),
et un intervalle de vie (§3.8 étape 8). L'algorithme est le **placement « du plus gros au plus
petit »** sur les intervalles (Pisarchyk et Lee, *Efficient Memory Management for Deep Neural Net
Inference*, 2020 ; leur résumé annonce jusqu'à 11 % de mémoire en moins que les meilleures méthodes d'alors ;
l'article n'a pas été relu en entier, et rien ici ne suppose qu'il atteigne la borne basse) : les
ressources sont prises de la plus grosse à la plus petite ; chacune prend, parmi les trous alignés que
laissent les ressources déjà placées **dont la vie recoupe la sienne**, **le plus petit trou qui la
tient**, et sinon la place au-dessus de la plus haute. La taille du tas est le plus haut décalage
atteint ; la **borne basse** (la somme des tailles vivantes à la pire passe) est publiée à côté, avec
l'écart du placement à elle ; seuil proposé : **10 % au plus** sur les graphes du banc. Le banc mesure
aussi l'écart à l'optimum exact, calculé hors du moteur par un placeur exact (MiniMalloc, Google,
ASPLOS 2023, Apache-2.0 : un outil du banc, jamais une dépendance). Coût : O(R²) au pire pour R
transitoires, à la compilation seulement (R est de quelques centaines).

**Deux transitoires aliasées sur deux files.** Leurs vies sont disjointes dans l'ordre de leur file,
mais rien ne les ordonne entre files sans une attente : la règle des vies du §3.8 (étape 8) les étend
jusqu'au point de synchronisation de la file principale ; à défaut d'un tel point entre elles, le
placement **les sépare**. Essai `aliased_transients_on_two_queues_never_overlap_in_time` (le cas exact
corrigé depuis).

**L'alias des historiques dans le temps** (C-11). Un historique à `n` couches (§3.6) n'a, à chaque
image, que deux couches vivantes sur une partie de l'image : la couche d'avant jusqu'à sa dernière
lecture, la couche courante depuis sa première écriture. Dans ces trous, le placement met d'autres
transitoires, et le placement **tourne d'une image à l'autre** avec la couche courante : la forme
compile `n` placements, un par rang de couche, et l'image prend celui de son rang (ses bandes gardées
sont tenues par rang, comme une importation variable, §6). Une source publique donne « plusieurs dizaines de
mégaoctets » gagnés ainsi, surtout aux très hautes définitions (Birtwistle et Durand,
REAC 2023, matériel non dit) ; sur l'écran du mainteneur, de l'ordre de 4 112 × 2 658 pixels, un
historique en demi-précision à quatre canaux pèse 87 Mio par couche. L'API (`history`) est dans
`graphe-L1` ; les trous viennent au lot `graphe-historiques`.

**Les coupures d'alias.** Quand une ressource prend une plage qu'une autre a occupée, sa première
passe porte une coupure `Alias { before, after }` (§3.11) : barrière d'alias sous Direct3D 12,
barrière à disposition indéfinie sous Vulkan, barrière de file sous Metal 4 (ressources non suivies),
fence sous Metal 3 (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9). Sous Metal, ce sont des **tas de placement**, que l'application
gère elle-même : Apple réserve la fonction qui rend une ressource « recouvrable » aux tas à allocation
automatique, renvoie aux tas de placement pour qui gère sa mémoire, et demande un événement ou une
barrière pour protéger les accès aux ressources aliasées (*makeAliasable()*, documentation Apple, page
lue en entier le 2026-12-11) ; la sûreté vient donc entièrement de nos coupures.

**Ce qui vérifie un alias, et ce qui ne le vérifie pas** (F6). Le contrôle des alias de `010-carte-graphique/001-gpu-sommaire-et-validation.md`
(`gpu.validate.aliases`) le vérifie **en essai**, pas dans le jeu livré : `010-carte-graphique/001-gpu-sommaire-et-validation.md` P168 le dit, son
coût en production restant à mesurer (`bench/gpu-alias-controle`). En production, la sûreté d'un
alias repose sur la compilation : (1) chaque premier occupant d'une plage porte sa coupure `Alias`,
par construction, et la compilation refuse une forme où ce n'est pas le cas ; (2) le rejeu strict de
chaque forme compilée (§3.14) contre le modèle de Direct3D 12 et de Vulkan, en essai sur des graphes
tirés au hasard ; (3) la règle de première utilisation ci-dessous.

**La première utilisation d'une ressource aliasée l'initialise** (AMD, *RDNA Performance Guide*,
22 mars 2023 : une ressource placée doit être entièrement initialisée, par un effacement, un rejet ou
une copie, avant tout usage, sinon blocage ou corruption). La compilation exige que la première passe
d'un occupant de plage **écrive toute la ressource** : une cible avec l'action de chargement
« effacer » ou « ne rien garder », une copie entière, ou une écriture non ordonnée marquée
`full_write` ; sinon elle ajoute elle-même un `Discard` d'entrée (Vulkan : disposition indéfinie ;
Direct3D 12 : rejet ; Metal : action de chargement « ne rien garder ») si la première passe n'en lit
rien, et **refuse** la forme si la première passe lit le contenu (`render_graph.aliased_read_uninitialized`).
Essai `first_use_of_an_aliased_resource_initializes_it`.

**La mémoire commune à un appareil.** Le graphe d'une sortie **commence et finit sur la file
principale** (toute bifurcation part d'un point de la file principale de la même image et toute
jonction y revient avant la fin, §3.12). La file principale exécutant les soumissions dans l'ordre,
deux images d'un même appareil — deux images en vol d'une sortie, ou les images de deux sorties —
n'emploient jamais en même temps la mémoire de leurs transitoires, quand la première passe de chaque
occupant porte sa coupure d'alias depuis « tout ce qui précède ». Ce design tient donc **un seul
réservoir de transitoires par appareil** (`TransientArena`), dimensionné au plus grand pic des formes
compilées en place sur cet appareil, et non un par sortie ni un par image en vol. Avec l'éditeur ouvert
sur cinq fenêtres, la mémoire des transitoires est celle de la plus gourmande, non la somme
(§13.4 question 2).

**Son coût en temps de la carte, chiffré.** La coupure d'entrée de chaque premier occupant d'une
image attend « tout ce qui précède » sur la file : elle empêche la carte de commencer cette passe
pendant que la fin de l'image d'avant (ou de l'autre sortie) s'exécute encore. C'est le cas que
mesure l'article *Blade* (Malyshau, juillet 2026) : entre 16 passes de calcul **indépendantes**, retirer
15 barrières inutiles baisse la durée de la carte de 29,3 % sur une RTX 5070 et de 32,3 % sur une
RX 7900 XT ; mais sur une carte intégrée (Radeon 780M), la durée **monte de 42,4 %** à 32 passes ; et
aucun effet n'est établi sur des passes dépendantes. Une barrière de plus entre deux images n'a donc
pas un coût connu d'avance : sur une carte séparée, jusqu'à de l'ordre de 30 % de la durée des
passes qu'elle sépare quand elles auraient pu se recouvrir ; sur une carte intégrée, possiblement un
gain. **Le banc tranche** : `bench/graphe-rendu` (scénario « réservoir ») compare un réservoir par
appareil à un réservoir **par image en vol** (sans coupure d'entrée entre deux images), temps de la
carte et pic de mémoire, sur la machine de mesure ; le réglage `render_graph.arena.scope` (`device`,
`image`) prend la forme qui gagne, par appareil, par la même table de politique que les coupures
(§3.11). Défaut : `device` (la mémoire d'abord), à confirmer par le banc (§13.4 question 2).

**Quand le réservoir change, les bandes gardées qui le nomment tombent.** Le réservoir change de
taille (une forme plus gourmande, `render_graph.memory.trim`, la pression `critical`) : ses ressources
placées sont refaites à leurs nouveaux décalages, donc avec de nouvelles poignées. Règle : chaque forme
tient la **génération du réservoir** sur laquelle elle a été placée ; au point de service qui installe
un réservoir neuf, toute forme de l'appareil est replacée (sans recompiler : ses intervalles et ses
décalages relatifs ne changent pas), sa génération montée, et ses bandes gardées rendues ; la première
image qui suit les réenregistre. L'ancien réservoir est retiré par `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.12 après le compteur
des images qui l'emploient encore. Essai `arena_change_drops_the_kept_tapes_of_its_forms` (faute
posée : une bande gardée d'une génération passée soumise ; le contrôle des accès la refuse par une
poignée périmée et l'essai tombe).

**Ce qui n'est pas transitoire** : les importations, les ressources exportées, et celles qu'une passe
`keeps_output` écrit (elles doivent survivre à l'image) ; elles sont **gardées**, chacune à sa place
dans le tas des ressources gardées de la sortie, jamais partagées.

**Ni pool à verrou, ni recherche linéaire** (GRF-R3, GRF-R4) : il n'y a pas de pool de cibles. Un
objet de la carte placé est retrouvé par l'empreinte de sa description et de son décalage, dans une
table de hachage du module, hors de l'image ; à l'image, la forme ne fait que lire des poignées.

### 3.11 Coupures, chaînes fusionnées, GPU à tuiles (EX-12, Q-5, GRF-R6, GRF-R14, T-GPU-8, T-GPU-9)

**Où sont les coupures.** À la frontière de la passe qui lit ou écrit, du côté de celle qui attend
(`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9 et §13.6) : c'est aussi la place qui laisse le plus de travail se recouvrir entre les
deux passes. Pour chaque frontière, la compilation fusionne en **une** coupure `Stages` l'union des
étages et des accès que la passe doit attendre (une seule écriture par lot de coupures, `010-carte-graphique/001-gpu-sommaire-et-validation.md`), et
ajoute :

- `Layout` pour chaque plage de texture qui change de disposition, **seulement** sous Direct3D 12 et
  Vulkan : sous Metal, la compilation n'en produit aucune (EX-12, GRF-R14 : on ne paie pas un état que
  l'API ignore) ;
- `Alias` à la première passe d'un occupant de plage (§3.10) ;
- `Handoff` et une attente de file quand la ressource change de file (§3.12) ;
- `Discard` à la dernière passe d'un transitoire, là où l'API en tire quelque chose (cible sans
  mémoire, rejet du contenu sous Direct3D 12, disposition indéfinie sous Vulkan) ; ailleurs rien.

Tout cela est calculé **une fois**, à la compilation, pour l'API de l'appareil ; à l'image,
l'enregistreur pose la liste compilée de sa frontière (`PassRecorder::cuts`), une écriture. Aucun suivi
d'état par ressource n'existe sur le chemin de l'image (T-GPU-9, R2). L'article *Blade* (juillet 2026)
appuie ce choix avec réserve : elle compare une couche sans suivi à une couche qui suit chaque
ressource, mais écrit elle-même que l'écart de coût « ne peut pas être attribué au suivi seul » (la
validation, la forme des barrières et la machinerie des commandes diffèrent aussi) ; elle laisse au
moteur l'alias, l'usage entre files et les arêtes arbitraires, ce que ce design fait.

**Des coupures au plus juste, ou larges : une table mesurée par carte** (DEC-148). Le même article
montre que retirer les barrières inutiles gagne près d'un tiers sur deux cartes séparées et **perd
42,4 %** sur une carte intégrée AMD (chiffres ci-dessus, §3.10). Les coupures ne sont donc pas
présumées « au plus juste » partout. Le réglage `render_graph.cuts.mode` vaut `auto` : la **table de
politique** de l'appareil (`MeasuredPolicy`, la même que l'asynchrone et la fusion) dit, pour cette
carte, `precise` (les coupures au besoin, les étages de lecture du §3.6) ou `coarse` (une coupure
« tout avant tout » à chaque frontière de passe, comme la couche de *Blade*) ; la commande
`render_graph.cuts.measure` joue les deux sur la forme en place, en travail de fond, et écrit le
résultat ; une carte jamais mesurée prend `precise` (le cas que les deux cartes séparées et l'exemple
de Khronos donnent gagnant), et le statut dit « non mesuré ». La forme `coarse` reste juste par
construction ; elle ne change que le recouvrement.

**Sous Metal, le suivi du pilote coupé** (nos tas de placement ont des ressources non suivies) : la
même article dit qu'une option qui coupe le suivi du pilote sous Metal a coûté cher aux passes
**dépendantes**. C'est un risque suivi (§13.2) : `bench/prep-gpu-barrieres` (B-GPU-2, `010-carte-graphique/001-gpu-sommaire-et-validation.md`)
compare nos coupures au suivi du pilote Metal 3 sur une chaîne dépendante, avant que la table de
Metal ne soit remplie.

**Les barrières fractionnées** (début et fin séparés) ne sont pas employées : le contrat de `010-carte-graphique/001-gpu-sommaire-et-validation.md`
n'en a pas, Metal ne les connaît pas, et la place des coupures du côté de la passe qui attend laisse
déjà travailler tout ce qui est entre les deux passes. Elles reviennent par amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md` si
`bench/graphe-rendu` montre, sous Direct3D 12 ou Vulkan, un gain au-delà du bruit (§11).

**Les chaînes fusionnées** (T-GPU-8, MUST quand `tile_based` est lu ; `render_graph.fusion.mode`).
La fusion **n'est pas toujours gagnante** : Arm écrit qu'elle retarde le début du travail des
fragments, charge davantage les caches, peut couper l'élimination des tuiles vides, et que des
fabricants la coupent dans leurs pilotes pour d'anciennes puces (*Vulkan subpasses: the good, the bad
and the ugly*, 6 novembre 2025) ; Apple documente que la carte peut commencer les sommets d'une passe
pendant que les fragments de la précédente finissent, recouvrement qu'une fusion supprime. Elle passe
donc, elle aussi, par la **table de politique** de l'appareil : `fusion.mode = auto` fusionne sur une
carte à tuiles que la table ne dit pas perdante (B-GPU-4 la remplit sur la machine de mesure ;
`render_graph.fusion.measure` ailleurs). Sur l'ordre trouvé, des passes de rendu **voisines** forment
une chaîne quand :

- elles ont les mêmes cibles (couleurs, profondeur), la même étendue, le même nombre d'échantillons et
  de vues (« vues » au pluriel : une passe multivue pour un casque, T-XR-1, fusionne avec une passe
  du même nombre de vues) ;
- la chaîne tient dans le **budget de tuile** de l'appareil : un nombre de cibles et un nombre de
  bits par pixel au plus, lus de la carte quand l'API les donne (demande G3 à `010-carte-graphique/001-gpu-sommaire-et-validation.md`, §13.6) ; pour
  ordre de grandeur, Arm donne sur Mali au plus 8 cibles et 128 bits par pixel (256 sur des puces
  récentes), un format plus gros doublant le nombre de tuiles (exemple Khronos *Subpasses*,
  Mali-G76) ; sans valeur lue, la règle prudente est celle de Vulkan : une seule cible multiéchantillon
  n'est relue que si l'appareil le dit ;
- toute lecture d'une cible d'une passe d'avant de la chaîne est une `local_read` (au même pixel) ;
- aucune n'écrit hors de ses cibles une ressource qu'une autre de la chaîne lit (une écriture non
  ordonnée lue plus loin coupe la chaîne) ;
- aucune attente ni transfert de file n'est nécessaire entre elles (§3.12) ;
- la capacité de l'appareil porte ce que la chaîne mêle (une passe à rayons et une passe à mesh ne
  partagent pas une passe de rendu sous Metal, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.18) ;
- **sous Vulkan**, la lecture locale du rendu dynamique est au cœur de Vulkan 1.4, mais le cœur
  n'exige que les ressources de stockage et les cibles de couleur à un échantillon ; la lecture d'une
  profondeur ou d'une cible multiéchantillon dépend de deux propriétés de l'appareil
  (`dynamicRenderingLocalReadDepthStencilAttachments`, `dynamicRenderingLocalReadMultisampledAttachments`,
  page de référence Khronos de `VK_KHR_dynamic_rendering_local_read`, lue le 2026-12-11), que la
  compilation lit ; et la lecture locale **ne garantit pas** la mémoire de tuile (« peut être gardée
  dans la mémoire de tuile ou dans des caches », Arm, *Framebuffer fetch in Vulkan*, 30 janvier 2024) :
  là où `VK_EXT_shader_tile_image` est offert, c'est lui qui est pris, parce qu'il la garantit ; sinon
  la lecture locale, sous la table de politique.

**Une phase de calcul dans la tuile** (Apple). Une chaîne peut contenir une phase `tile_dispatch`
(§3.6) : un shader de tuile, fonction de calcul qui s'exécute dans la passe de rendu et lit et écrit la
mémoire de tuile, avec un bloc d'image qui persiste entre les dessins et les lancements (Apple,
*Tailor your apps for Apple GPUs and tile-based deferred rendering*). C'est la voie de la **résolution
multiéchantillon sur mesure** dans la tuile (un meilleur filtre que la moyenne fixe, C-11), de
l'éclairage par tuile et de la transparence sans ordre, sans aller-retour avec la mémoire. Sous Vulkan
et Direct3D 12, il n'y a pas d'équivalent garanti : la phase devient une passe de calcul séparée
après la chaîne (même résultat, bande passante payée), dit par la table des chemins. Demande G4 à
`010-carte-graphique/001-gpu-sommaire-et-validation.md` (une commande de phase de tuile dans la bande, réalisée sous Metal), lot `graphe-tuiles`.

Une chaîne devient **une passe de rendu à phases** (`RenderPassDesc` à phases, `next_phase`, `010-carte-graphique/001-gpu-sommaire-et-validation.md`
§3.16) : la première passe ouvre la passe de rendu et porte les coupures d'entrée de toute la chaîne,
chaque passe suivante commence par `next_phase`, la dernière ferme et porte les coupures de sortie.
Une cible qui ne vit que dans la chaîne (aucune lecture ni exportation après elle) devient une **cible
transitoire** (`TextureUsage::TRANSIENT` : sans mémoire sous Metal, allouée paresseusement sous
Vulkan, rejetée en fin de passe sous Direct3D 12) et **sort du placement** : elle ne coûte aucun
octet. C'est là que se gagne la bande passante sur Apple (lecture et écriture de la tuile vers la
mémoire évitées, documentation Apple, *Tailor your apps for Apple GPUs and tile-based deferred
rendering* ; et *MTLStorageMode.memoryless* : « les ressources sans mémoire emploient la mémoire de
tuile, n'existent que le temps d'une passe », et la plupart des passes n'ont pas à garder leur
profondeur ni leurs cibles multiéchantillon, lu le 2026-12-11) et sous Vulkan par la voie ci-dessus.

**Fusion et asynchrone ne s'excluent pas** (Q-5, CL-4, GRF-R6). L'asynchrone
reste actif avec la fusion :
une attente ou un transfert vers une autre file **coupe la chaîne à cet endroit seulement** ; la
compilation, quand l'ordre `memory` est actif, regroupe d'abord les passes fusionnables avant les
points de synchronisation ; et si une passe asynchrone casse une chaîne qui gagnerait davantage
fusionnée, la table de politique (§3.12), mesurée, tranche paire par paire. Sous Metal, l'asynchrone
est replié par défaut (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9, B-GPU-3) : la question ne se pose pas tant que B-GPU-3 n'a pas
montré de gain.

**Bande gardée d'une chaîne.** Une chaîne est une seule passe de rendu ; ses unités restent des
bandes séparées (une par passe), que l'encodage de `010-carte-graphique/001-gpu-sommaire-et-validation.md` recoud par la suspension et la reprise de
la passe (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10, « une passe de rendu découpée sur plusieurs bandes » ; Metal 4 le prévoit,
Apple, *Understanding the Metal 4 core API*) ; une passe inchangée de la chaîne garde sa bande.
**Réserve** : la même présentation de REAC 2023 écrit que couper ainsi une longue passe sur plusieurs tampons de commandes
« n'était pas viable » sur une carte à tuiles (une pénalité de performance, REAC 2023, matériel non
dit). B-GPU-4 mesure donc un scénario « longue passe coupée en 1, 2, 4, 8 bandes » sur la machine de
mesure ; la règle de coupe d'une passe `splittable` (§3.13) prend sur une carte à tuiles le nombre de
bandes que le banc montre sans perte (au besoin, une seule).

**Les passes de calcul et de copie voisines dans un seul encodeur, sous Metal 4.** Metal 4 réunit
calcul, copie et construction d'accélération dans un même encodeur (Apple, *Understanding the Metal 4
core API*). La compilation marque les suites de passes voisines de calcul et de copie, sur une même
file, sans phase de rendu entre elles, comme **un groupe d'encodeur** ; leurs coupures deviennent des
barrières internes à l'encodeur. L'en-tête de chaque bande porte ce marquage ; c'est `010-carte-graphique/001-gpu-sommaire-et-validation.md` qui
encode (demande G5, §13.6). L'article *Blade* rapporte, sous Metal sur une Apple M3, un coût processeur
de 68 à 85 µs pour 16 passes avec un encodeur par passe, sans isoler la part de l'encodeur : le gain
est un candidat de banc (`bench/gpu-enregistrement`), pris s'il gagne au-delà du bruit.

### 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, GRF-R12)

**Jamais présumé** (T-GPU-3, R3, B-GPU-3). Une passe marquée `async_candidate` part sur la file
`Compute` seulement si la **table de politique** de l'appareil (`MeasuredPolicy`, la même que pour les
coupures et la fusion, §3.11) le dit pour cette paire de passes et l'appareil lu ; la table est remplie **par mesure** : la commande `render_graph.async.measure` joue une paire de
passes ensemble et séparément sur l'appareil, en tâche de fond, et y écrit le gain ou la perte (au-delà
du bruit, DEC-103) ; une paire qui perd revient sur la file principale. `gpu.queue.compute` (`010-carte-graphique/001-gpu-sommaire-et-validation.md`)
reste le maître : repliée, la file de calcul est la file principale, et le graphe compile **le même
ordre et les mêmes coupures** sans une ligne d'appelant changée (EX-13).

**Bifurcation et jonction.** Une passe asynchrone attend, sur la file de calcul, le point de la file
principale qui suit le dernier producteur de ce qu'elle lit (`ImageTapes::wait`) ; la première passe
principale qui lit ce qu'elle produit attend le point de la file de calcul qui suit ce dernier
producteur. Les ressources qui changent de file portent un `Handoff` (transfert de propriété de famille
sous Vulkan en mode exclusif, disposition commune sous Direct3D 12, rien de plus sous Metal que
l'attente, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9). **Le graphe finit joint** : la dernière passe de l'image est sur la file
principale et attend toute file qui a travaillé (§3.10).

**Vies.** Une ressource qui touche la file asynchrone vit, pour le placement, jusqu'au point de
synchronisation de la file principale qui suit son dernier usage (§3.8 étape 8) ; c'est plus serré
que l'extension à toute la région entre bifurcation et jonction, et toujours sûr : au-delà de ce point,
plus rien sur aucune file ne peut toucher sa plage sans l'avoir attendu.

**Le réordonnancement** (Q-8) fait le recouvrement : l'ordre `memory` avance au plus tôt une passe
asynchrone et recule ses consommatrices au plus tard ; l'auteur n'a pas à déplacer ses déclarations ni
à poser une dépendance artificielle (contre GRF-R12). Les passes asynchrones restent courtes devant
celles qu'elles recouvrent, pour ne jamais faire attendre la file principale (NVIDIA, *Advanced API
Performance: Async Compute and Overlap*) : la mesure d'une paire le voit.

**Pas de recouvrement d'une image à l'autre** (un écart voulu, §13.1). NVIDIA cite le recouvrement
du post-traitement de l'image N avec le début de l'image N+1 comme un gain possible fort, quand on peut
présenter depuis la file de calcul. Ce design l'écarte : le graphe finit joint, parce que la mémoire
commune d'un appareil (§3.10) et la reprise des bandes par image (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive)) en dépendent.
Sous Metal, l'asynchrone est replié de toute façon (B-GPU-3). Le gain perdu n'est pas chiffré ; la
question se rouvre si B-GPU-3, ou une machine de mesure à file de calcul réelle, montre un gain.


#### Règles de réalisation

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.7** **Les classes de tas** se lisent de l'API : trois sous Direct3D 12 (le palier 1, toujours juste au
   palier 2), une ailleurs ; la capacité ne dit pas le palier. Une lecture du palier par `010-carte-graphique/001-gpu-sommaire-et-validation.md`
   rendrait une classe au palier 2.

**R1.8** **Les coupures d'une ressource qui sort** (importation, exportation, historique) se posent à la
   sortie de sa dernière passe (`exit`), vers l'usage de sortie ; une ressource gardée entre à chaque
   image depuis son usage de sortie, la disposition de la première image comprise.

**R1.15** **Le réglage `arena.scope = image`** donne le réservoir par image en vol (choix (b) de la question 2
    du mainteneur) : chaque sortie a un jeu de tas **par région de l'anneau d'envoi de son appareil**
    (les images en vol de l'appareil), et chaque transitoire un objet dans chacun ; une image prend le
    jeu de la région que l'appareil lui donne (`claim_image_cases`), et non son numéro modulo les images
    en vol de la sortie : l'appareil ne rend une région qu'une fois finie l'image d'avant sur elle,
    toutes ses sorties ensemble, si bien que l'attente par région couvre l'image qui a tenu ces objets,
    même avec plusieurs sorties sur un appareil ou une sortie qui a moins d'images en vol que de
    régions (`an_arena_per_image_follows_the_region_of_the_image`, deux sorties sur un appareil). Aucune
    image n'attend à son entrée l'image d'avant ; une transitoire ne porte une coupure d'alias que si une
    autre de la même image partage ses octets. Les places de bandes gardées d'une passe sont son
    **cycle** (cases d'une importation variable, couches d'un historique : leur plus petit commun
    multiple) fois ses **tours de région** (les régions, quand elle touche une transitoire de ce
    réservoir ; sinon un) : l'image `n` sur la région `r` prend la place `n mod cycle + cycle × (r mod
    tours)` (`FormPass::cycle`). `CompileInput` porte la portée et les régions (`regions`, lues de
    l'appareil, constantes pour sa vie : hors de la clé de forme). Le budget, son avertissement et
    `arena_bytes` comptent un réservoir par région (`an_arena_per_image_counts_every_case_against_the_budget`).
    **Une forme neuve placée dans les tas de la forme d'avant de sa sortie** (des tas assez grands,
    gardés) les reprend : à la première image de chaque région, pour chaque passe, toute transitoire
    placée qui n'a pas de coupure d'alias en reçoit une, depuis « tout ce qui précède » (ses octets sont
    ceux d'un objet de la forme d'avant) ; les bandes de cette image ne sont pas gardées, et la passe
    perd sa reprise sur cette région une fois son image soumise
    (`a_new_form_on_the_heaps_of_the_one_before_takes_them_over`). La reprise se tient **par passe et
    par région**, non par case : l'objet d'une transitoire ne dépend que de la région, et une passe d'un
    cycle de plus d'une image ne visite pas toutes ses cases
    (`a_new_form_takes_the_heaps_over_once_per_region_whatever_its_cycle`). `ImagePlan::case_of`
    devient `pub(crate)` : il prend la passe (son cycle et ses tours de région), qui n'est pas publique.
    `render_graph.memory.get` montre l'ensemble des réservoirs (`arena_bytes`) et celui d'une région
    (`region_arena_bytes`).
    Les tas de chaque case sont rendus à la fermeture comme au changement de forme
    (`the_heaps_of_every_case_are_given_back`). La mesure qui choisit entre les deux portées
    (`render_graph.arena.measure`) reste au lot `graphe-politiques`.

**R1.16** **Les coupures d'une passe de rendu** sont posées juste après l'ouverture de la passe (le
    recorder de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ouvre la passe de rendu dans `begin_render`) ; la réalisation les hisse
    devant la passe (`HeadCuts`). À confirmer par `010-carte-graphique/001-gpu-sommaire-et-validation.md`.

**R1.24** **Une profondeur en lecture seule dont le chargement n'est pas `Load`** (un effacement) est une
    écriture entière de la ressource.

**R1.25** **Une ressource gardée par une passe `keeps_output`, sans exportation**, sort de chaque image par
    son dernier usage dans l'ordre compilé, et y rentre de même : jamais « indéfinie » (une disposition
    depuis l'indéfini jetterait son contenu). Elle reste dans le graphe : aucune coupure de sortie. Une
    importation, une exportation, un historique sortent (`exits`) ; leurs coupures de sortie portent
    les écritures d'avant, celles de la passe ou d'une passe antérieure, vers l'usage de sortie, et,
    quand cet usage la réécrit (une écriture, un changement de disposition), toutes les lectures depuis
    la dernière écriture qui la couvre entière, comme l'entrée d'une passe ; une ressource seulement
    lue, qui sort dans la même disposition vers une lecture, n'en porte aucune.

**R1.55** **La première disposition d'une texture gardée** (exportée, gardée par `keeps_output`, historique)
    se pose à la tête de la première image de sa forme, depuis l'indéfini, jamais au point de service.
    Le moteur sert ses modules sur un fil de l'image : une soumission hors image y est refusée
    (`gpu.background_in_frame`), et la forme l'était avec elle. La tête attend tout ce qui précède. Elle
    déclare chaque texture écrite aux étapes de son usage d'entrée, que la première passe attend déjà.
    Une image perdue laisse cette pose à la suivante. Une image à qui il manque une commande (une ressource
    pas encore résidente) l'a faite (`an_image_short_of_a_draw_laid_its_textures_out`) ; dès qu'une image est partie, la tête n'en porte
    plus. Une image refaite sur les mêmes textures (code neuf, anneau des temps d'une autre taille, forme
    reprise) ne les pose pas de nouveau : l'indéfini jetterait leur contenu. Sous une interface sans
    dispositions (Metal), rien n'est posé (`a_texture_exported_is_laid_out_by_the_first_image`,
    `a_texture_exported_is_laid_out_until_an_image_ran`,
    `an_image_made_again_keeps_what_its_textures_hold`,
    `the_layers_of_a_new_history_are_laid_out_once`).

**R1.26** **Un changement de disposition compte comme une écriture** pour les étapes, entre deux lectures
    comme vers `Present` (une coupure vers un usage sans étage, la présentation, ordonne quand même le
    changement après la passe) ; le rejeu strict le vérifie, ainsi que la sortie de chaque ressource.

**R1.27** **La coupure d'alias** est posée, en portée `device`, à la première passe de toute transitoire
    placée : ses octets sont ceux des images en vol d'avant et ceux des autres sorties ; en portée
    `image`, à celle d'une transitoire dont une autre de l'image partage les octets, et, à la première
    image de chaque région, **pour chaque passe**, d'une forme qui reprend les tas de la forme d'avant,
    à toute transitoire placée (R1.15 : la reprise se tient par passe et par région). **En portée
    `device`, elle ne nomme aucun occupant** (« tout ce qui précède ») : d'autres images et d'autres
    sorties ont tenu les mêmes octets (`aliased_transients_share_ranges_on_every_backend`). En portée
    `image`, elle nomme l'unique ancien occupant quand il n'y en a qu'un, fini avant dans l'image et
    tenant **tous** ses octets ; sinon aucun. Le rejeu strict
    refuse une transitoire placée sans sa coupure. Un `Discard` d'entrée ne se pose que sur une texture.

**R1.28** **Une passe qui touche une importation variable et un historique** a pour **cycle** le plus petit
    commun multiple de leurs cases ; ses places sont ce cycle fois ses tours de région (R1.15) :
    l'image `n` sur la région `r` prend la place `n mod cycle + cycle × (r mod tours)`, et chaque objet
    son tour `n mod cases` dans le cycle (au lieu du plus grand des deux).

**R1.29** **Les couches d'un historique neuf, et toute texture gardée ou exportée** faite avec sa forme,
    passent une fois de l'indéfini à la disposition que leur première image suppose, à la tête de cette
    image (R1.55), sous Direct3D 12, Vulkan et une console ; sous Metal, rien.

**R1.35** **Les objets d'une forme remplacée** sont rendus quand la forme neuve est éprouvée, c'est-à-dire quand
    une image d'elle est rendue (R5.6) ; ceux d'une forme dont aucun graphe n'a été pris sont rendus dès son
    remplacement. Un code neuf pris seul garde les objets de la forme en place : le graphe qui tourne s'en
    sert encore, même si une autre forme arrive avant que le propriétaire prenne un graphe.
    Les tas d'un réservoir remplacé sont rendus quand toutes les sorties de l'appareil ont pris un graphe lié aux
    tas en place. Avec la portée `image`, chaque sortie a ses tas, grandis seulement au besoin. Un refus
    rend tout ce que l'essai avait fait ; l'essai (clé et génération du réservoir) est noté, réussi ou
    non. La fin du module rend tout (sorties, tas, texture neutre). Une pression de mémoire
    (`trim`) rend les réservoirs au point de service qu'elle demande.

**R1.38** **L'ordre à pic mémoire bas, pistes du banc** (DEC-313, sources vérifiées) : le programme linéaire
    en nombres entiers d'arXiv 2308.13898 (Zhong et al., 2023 : l'ordre optimal d'un graphe de calcul,
    l'ordre seulement), MemoriaNova (ACM TACO 22(1), 2025), les ordres certifiés d'arXiv 2610.23328
    (Fomin et al., 2026) ; `bench/graphe-rendu` compare leurs pics à celui de l'ordre `memory`.
    **`lower_bound` est le pic de l'ordre retenu** (la somme des tailles vivantes à sa pire passe), la
    borne basse du placement de cet ordre, **pas l'optimum** sur tous les ordres.

**R1.49** **Les transitoires qui partagent des octets** (le choix des coupures d'alias) : en portée
    `device`, toute transitoire placée, sans liste ni tri ; en portée `image`, un tri par classe et par
    adresse d'une liste des placements, puis un seul balayage qui garde la fin la plus haute de la
    série en cours (O(T log T) au lieu de comparer chaque paire) : le balayage de Shamos et Hoey
    (*Geometric intersection problems*, FOCS 1976, doi:10.1109/SFCS.1976.16), ici en une dimension
    (DEC-313, vérifié le 2026-12-14). La compilation et le rejeu strict appellent le même calcul ; le
    rejeu lui donne les placements de la forme sans les recopier d'abord (la liste triée est la seule
    qu'il fait) (`aliased_ranges_are_found_by_one_sweep`). Sans partage (`alias.mode = off`), chaque
    transitoire se pose au-dessus du haut courant de sa classe, tenu à mesure, sans relire celles
    déjà posées.
