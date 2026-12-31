# Graphe de rendu — 13. Écarts, risques, questions ouvertes … 13.6 Ce que ce design demande aux autres designs
Index : [Sommaire et validation](001-render-graph-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| La garde des bandes qui lisent un bloc de l'image attend la racine d'image (G1) | ces passes se réenregistrent à chaque image tant que G1 n'est pas codé (mesuré, scénario « caméra seule ») | au lot de `010-carte-graphique/001-gpu-sommaire-et-validation.md` qui écrit G1 |
| EX-14 ne retire rien avant la réflexion des shaders | une déclaration inutile allonge des vies jusqu'à la réflexion ; elle est dite | au premier lot de `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` qui donne la réflexion |
| Aucune passe ne franchit deux appareils | un rendu sur deux GPU passe par deux sorties | T-GPU-15 (P10) |
| **Pas de recouvrement d'une image à l'autre** (écart voulu) : le graphe finit joint sur la file principale | le gain du recouvrement du post-traitement d'une image avec le début de la suivante, que NVIDIA dit possiblement fort quand on présente depuis la file de calcul ; non chiffré pour nous | rouvert si B-GPU-3, ou une machine à file de calcul réelle, montre un gain de l'asynchrone ; il demanderait alors un réservoir par image en vol (§3.10) |
| Coupures, fusion, asynchrone et portée du réservoir non mesurés sur Vulkan et Direct3D 12 | les tables de ces cartes restent « non mesuré », avec leur défaut sûr | à la première machine de mesure de ces API (DEC-148) |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| Le réordonnancement `memory` allonge le temps de la carte (moins de recouvrement naturel) | `bench/graphe-rendu` compare `memory` et `declared` ; DEC-130 décide ; les ancres fixent ce qui doit l'être |
| La mémoire commune à un appareil coûte du temps de la carte par sa coupure d'entrée | la table `arena.scope`, remplie par `render_graph.arena.measure` ; repli `image` |
| La mémoire commune demande que toute forme commence et finisse sur la file principale | refus à la compilation ; essai `every_form_starts_and_ends_on_the_main_queue` ; le contrôle des alias de `010-carte-graphique/001-gpu-sommaire-et-validation.md` en essai |
| Un alias sans coupure n'est pas vérifié en production (`010-carte-graphique/001-gpu-sommaire-et-validation.md` P168) | coupure posée par construction, refus à la compilation, rejeu strict en essai, règle de première utilisation (§3.10) |
| Sous Metal, nos ressources non suivies : *Blade* rapporte qu'une option qui coupe le suivi du pilote sous Metal a coûté cher aux passes dépendantes | B-GPU-2 compare nos coupures au suivi du pilote Metal 3 sur une chaîne dépendante avant de remplir la table de Metal ; repli possible : une classe de ressources suivies pour les chaînes dépendantes, par amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md` si la mesure le demande |
| Les coupures au plus juste perdent sur une carte intégrée (*Blade*, +42,4 %) | table `cuts.mode` par carte ; repli `coarse` |
| La fusion perd sur certaines puces à tuiles (Arm) | table de la fusion par carte ; repli passes séparées |
| Une empreinte mal écrite par un auteur garde une bande fausse | le défaut est `Stamp::ALWAYS` ; `render_graph.kept.enabled = false` pour lever le doute ; essai de chaque passe du renderer avec et sans garde, images comparées |
| La fusion sous Metal 4 se heurte au déplacement par Metal du point d'application d'une barrière de file (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9, non vérifié) | les coupures d'une chaîne sont à ses bords, jamais dedans ; B-GPU-4 |
| Une longue passe coupée en plusieurs bandes coûte sur tuiles (REAC, 2023) | B-GPU-4 (scénario dédié) ; la coupe se règle sur la mesure |
| La compilation dépasse 1 ms sur un grand graphe | elle est en fond ; l'image n'attend pas ; un dépassement se mesure et se dit |

### 13.3 Ce qui n'a pas pu être vérifié

- La forme exacte des options d'ordonnancement de la bibliothèque d'AMD (noms des drapeaux), et sa
  licence (MIT d'après son dépôt, qui cite aussi une licence d'évaluation d'AMD) : sans effet, la
  bibliothèque n'est pas reprise.
- Le gain chiffré de la fusion sur un GPU d'Apple : aucun chiffre public d'Apple ; B-GPU-4 le mesure.
- L'article de Pisarchyk et Lee n'a été lu que par son résumé.
- Les chiffres de Qualcomm sur le rendu en tuiles et l'extension `VK_QCOM_tile_shading` : non lus.
- Le coût d'un tampon Vulkan resoumis encore en vol (`SIMULTANEOUS_USE`) pour une bande gardée : à
  `010-carte-graphique/001-gpu-sommaire-et-validation.md`, non relu ici.
- Le contenu de l'article de 2024 sur la fusion automatique des passes (page inaccessible).

La page d'Apple sur `makeAliasable()` a été lue en entier le 2026-12-11 ; la règle retenue
y est confirmée mot pour mot.

### 13.4 Questions pour le mainteneur (recommandation en premier)

1. **L'ordre des passes.** (a) **Recommandé** : le graphe réordonne pour baisser la mémoire
   (`render_graph.order = memory`), avec des ancres pour fixer ce qui doit l'être et l'ordre déclaré
   comme référence des essais ; la mesure peut rendre `declared` par défaut si elle gagne ; (b) garder
   l'ordre de déclaration, sans réordonnancement.
2. **La mémoire de travail commune à toutes les fenêtres d'une carte, et à ses images en vol.**
   Le gain : l'éditeur à cinq fenêtres paie la mémoire de travail une fois au lieu de cinq ; sur
   l'écran du mainteneur, une seule image de travail en demi-précision pèse de l'ordre de 87 Mio. Le
   coût : une synchronisation de plus au début de chaque image, qui empêche la carte de commencer
   pendant la fin de l'image d'avant ; l'article le plus récent chiffre ce genre de synchronisation à
   **29 à 32 %** de la durée de passes indépendantes sur deux cartes séparées, et son retrait à
   **+42 %** sur une carte intégrée AMD : le signe dépend de la carte. (a) **Recommandé** : un
   réservoir par carte par défaut, et une mesure par carte (`render_graph.arena.measure`) qui garde
   la forme gagnante, réservoir par carte ou par image en vol ; (b) un réservoir par image en vol,
   plus gourmand, sans synchronisation de plus ; (c) un par fenêtre.
3. **Une passe qui ne dit pas de quoi elle dépend.** (a) **Recommandé** : elle se réenregistre à
   chaque image (toujours juste), et le statut la compte pour qu'on la corrige ; (b) elle se garde par
   défaut (plus rapide, mais une image fausse possible en silence).
4. **La « racine d'image » demandée à `010-carte-graphique/001-gpu-sommaire-et-validation.md` (G1)**, pour qu'une caméra qui bouge sur une scène
   immobile ne réenregistre rien. (a) **Recommandé** : l'écrire par amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md` avant le
   premier lot de `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` ; (b) la remettre à plus tard (les passes qui lisent la caméra se
   réenregistrent à chaque image en attendant).
5. **La présentation construit son graphe par le graphe de rendu** (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, demande P1,
   sans toucher à la composition, qui reste sur le chemin `compose`) et **le remplacement d'un graphe
   en marche** (`002-boucle-d-image/001-frame-sommaire-et-validation.md`, demande F1). (a) **Recommandé** : les deux amendements, écrits par
   l'architecte après la validation de ce design, avant les lots `graphe-sortie` et
   `frame-graphe-remplace` ; (b) garder la chaîne de `present` à part et ne brancher le graphe que pour
   le renderer (deux façons de faire le graphe d'une image : un doublon).
6. **L'ordre des lots.** (a) **Recommandé** : `graphe-L1`, puis `frame-graphe-remplace` et
   `graphe-sortie`, avant le premier lot de `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` ; les tuiles, les politiques, les
   historiques, les encodeurs, le diagnostic et les variantes ensuite ; (b) tout le graphe d'un bloc
   avant le renderer (plus long avant la vue 3D).
7. **Les historiques temporels possédés par le graphe**, à trancher avant que le renderer ne
   s'écrive. (a) **Recommandé** : oui, dès `graphe-L1` (`history`), pour que leurs trous puissent
   recevoir d'autres images de travail (des dizaines de mégaoctets (REAC, 2023), plus sur un
   écran de 4 112 × 2 658) ; le partage des trous au lot `graphe-historiques` ; (b) les laisser
   importés par le renderer (plus simple, rien ne se partage).
8. **Les techniques qui dépendent de la carte décidées par une mesure par carte** (synchronisations
   au plus juste ou larges, fusion en tuile, calcul en parallèle, portée du réservoir). (a)
   **Recommandé** : une seule table par carte, remplie par des commandes de mesure, avec un défaut sûr
   quand la carte n'est pas mesurée et la mesure proposée par l'éditeur à la première ouverture ;
   (b) une règle fixe par famille de cartes (plus simple, mais une carte intégrée peut perdre 42 %).

### 13.5 Questions pour le lecteur de specs

Aucune qui pèse sur un choix : la spec suffit. Une mesure resterait utile en
P3 : le coût de la mise en place et de la compilation de notre graphe refait à chaque image, sur
une scène `scene-*`, pour chiffrer GRF-R1 à côté de B-GPU-9.

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte jusque-là |
|--------|---------|------------------------|
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G1, la racine d'image** : une adresse que la frontière pose au début de chaque liste ou encodeur (constante de racine sous Direct3D 12, adresse poussée par la frontière sous Vulkan, entrée de la table d'arguments de l'encodeur sous Metal), égale au début d'une tranche que la couche réserve en tête de chaque région de l'anneau d'envoi (`gpu.image_root_bytes`, réglage de build) ; le shader la lit sans octet poussé ; une bande qui n'emploie l'anneau que par elle **se garde** ; `rewrite_before_submit` s'applique à cette tranche ; pour une bande gardée sous Metal, le tampon de commandes indirectes hérite de la table de l'encodeur ; la couche donne `GpuDevice::image_root(region)` au nœud du plan | un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, écrit après la validation de ce design (§13.4 question 4) |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G2**, à confirmer seulement : `ImageTapesSlot` tient une place gardée par unité et par case d'image en vol ou par rang de couche (le rang devient `unité × cases + case`, déjà permis par `kept_places`) | le lot `graphe-L1`, qui le dit au départ |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G3, le budget de tuile** : publier dans les capacités un nombre de cibles et un nombre de bits par pixel au plus pour une passe à phases, lus de l'API quand elle les donne (Metal : la taille de bloc d'image et les limites de cibles par famille ; Vulkan : les propriétés de la lecture locale et de `VK_EXT_shader_tile_image`), « inconnu » sinon | un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avant `graphe-tuiles` |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G4, la phase de calcul dans la tuile** : une commande de bande qui lance un shader de tuile dans la passe de rendu ouverte (Metal) ; bloquée et dite ailleurs | idem, avant `graphe-tuiles` ; réalisée par `metal-L3` |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G5, les groupes d'encodeur** : un marquage de l'en-tête de bande « même encodeur que la bande d'avant » que la réalisation de Metal 4 honore (passes de calcul et de copie voisines dans un encodeur de calcul, barrières internes) ; ignoré ailleurs | un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avant `graphe-encodeurs` |
| `002-boucle-d-image/001-frame-sommaire-et-validation.md` | **F1** : une troisième sorte de demande au tableau des sorties, `OutputBoard::replace_graph(&self, lease: &StageLease, graph: BoundGraph) -> Result<(), BoundGraph>`, appliquée par le conducteur au retour du lot de service quand l'image de l'étage est rentrée (`install_graph` sur la place de l'étage, l'ancien graphe vidé et rendu), avec son événement `frame.output_graph_replaced` ; c'est la demande que `002-boucle-d-image/014-decoupage-en-lots.md` A39.16 annonce | un amendement de `002-boucle-d-image/001-frame-sommaire-et-validation.md` ; lot `frame-graphe-remplace` (§14) |
| `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | **P1** : `present` construit le graphe de chaque sortie par ce design (§3.17) : sa tête, son nœud du verrou et son nœud de l'avis en crochets ; sa copie de la mire en contribution ; l'adresse du bloc de la caméra lue par `ImageBlocks` ; la marge de bord donnée dans `OutputDesc` ; le module `present` requiert `render_graph` ; le premier nœud de l'image qui prend la case des bandes est `GatherTapesTask` (au lieu de la copie, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `023-comment-present-pose-ses-etages-et-atteint-l-appareil` (archive) ligne 5). **La composition ne change pas** : elle reste sur le chemin `compose` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, jouée par le fil de présentation, et lit les exportations du graphe | écrite le 2026-12-21 : P1.1 à P1.20 de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ([partie 024](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md)), en brouillon ; lot `graphe-sortie` |
| `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | lire la caméra **par l'adresse de son bloc de l'image** dans toute passe qui la lit (demande de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §13.6, rappelée) ; doter chaque passe d'une empreinte ; déclarer la vue de l'éditeur comme exportation `keeps_output` (§3.17) ; déclarer ses historiques par `history` ; dire l'étage qui lit ; déclarer les pipelines de chaque passe ; marquer `async_candidate` les passes que le design du rendu désigne | le brief de P3 et `002-table-des-lots.md` |
| `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | **S1** : préparer **au chargement** les pipelines que chaque forme déclare (la liste est donnée par le module) ; donner, à la création d'un pipeline, la **réflexion** des paramètres qu'il lit, sous une forme que la compilation du graphe compare aux usages d'une passe (EX-14) ; compiler au chargement les variantes de la passe de copie de `present` (déjà demandé par `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) | son design (le prochain de P2, DEC-312) |
| `009-editeur/009-editeur-sommaire-et-validation.md` | un pas `editeur-graphe-rendu` dans la file unique, après P3b : les vues de diagnostic du §9 « Dans l'éditeur », et la proposition de mesurer une carte jamais mesurée | un amendement d'`009-editeur/009-editeur-sommaire-et-validation.md` au départ de P3b |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G6, l'empreinte d'une ressource** : `GpuDevice::footprint(ResourceDesc) -> Result<Footprint, GpuError>`, publique (R1.5 (a)) ; sans elle, une forme qui tient une transitoire est refusée par son budget | un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; le premier lot du renderer l'attend ; `graphe-sortie` n'en a pas besoin (R5.11) |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G7** : `CommandTape::try_keep(self) -> Result<KeptTape, CommandTape>`, ou la lecture publique de « la bande nomme l'anneau d'envoi » (point 14) | un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; d'ici là, une bande qui lit un bloc s'enregistre à chaque image |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G8** (faible) : une texture et un tampon neutres publics de la couche (point 30) | un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; d'ici là, les objets neutres du module |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G9** : la couche rouvre elle-même la région d'une image une fois la carte passée (point 31) | fait en partie (`010-carte-graphique/001-gpu-sommaire-et-validation.md` G-R3.20 : l'image ouvre sa région à son plan) ; chaque image qui porte des blocs demande le service du module |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G10** : l'état de résidence d'une texture importée, lu par le plan (point 42) | un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; l'essai `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image` part avec lui |
| `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | **R1** : une déclaration « pas encore lu » d'un réglage, que `setting.set` rend en avertissement (R1.45, REG-14) | un amendement de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; d'ici là, la description du réglage le dit |
| `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | **Un événement en champs nommés** : un événement porte des champs nommés et décrits, au lieu de six mots (R1.54) | un amendement de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, lot **`commandes-evenements-nommes`** ; d'ici là, les six mots, décrits par le résumé de chaque sujet |
| `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | **le travail de fond d'un module** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande` (archive) et §15.86, validés : `spawn_background`, `background_done`, l'annulation, l'étagère des pas indivisibles) pour la compilation en fond (R3.2) ; **le mélangeur unique du socle** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `085-t3dd-base-gagne-le-melangeur-unique-du-moteur-mix` (archive), validé avec R1, précisé par l'ancien texte `095-le-pas-de-xorshift-et-la-constante-du-nombre-d-or-ecrits` (archive) : `t3dd_base::mix`, avec `xorshift` et `GAMMA`, R1.50) ; **l'annulation d'un travail qui n'a pas commencé et la lecture d'un ticket** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `098-annuler-un-travail-de-fond-seulement-s-il-est-au-repos-lire` (archive), brouillon : `cancel_background_idle`, `BackgroundTicket::case` et `::sequence`, `test_support::ticket` ; R3.4 et R3.8). La file bornée, le hachage de contenu et l'allocateur de comptage existent | le lot `graphe-compilation-de-fond` pour les anciens textes `084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande` (archive) et `098-annuler-un-travail-de-fond-seulement-s-il-est-au-repos-lire` (archive) ; `graphe-L1` pour l'ancien texte `085-t3dd-base-gagne-le-melangeur-unique-du-moteur-mix` (archive) |
| `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | rien : `FrameTask`, `ExclusiveTask`, `BlockOutput`, `spawn_boxed` et `PlanInput::participants` suffisent | — |
| `docs/regles/16-decoupage-en-crates.md` (`tools/crates.tsv`) | la ligne de `t3dd_render_graph` dit « Render graph: passes declared once, compiled off the image, recorded only when they change; aliasing, tile fusion, cuts and async by measured policy » ; le manifeste porte `kind = "module"` dans `[package.metadata.t3dd]` | le lot `graphe-L1` |


#### Règles de réalisation

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.5** **Ce que la crate ne peut pas encore écrire, faute d'un type ou d'une lecture d'un autre design** :
   (a) **G6, l'empreinte d'une ressource**, demandée à `010-carte-graphique/001-gpu-sommaire-et-validation.md` : `GpuDevice::footprint(ResourceDesc)
   -> Result<Footprint, GpuError>`, publique (la lecture existe dans la couche, derrière
   `ObjectBackend::footprint`, sans voie publique) ; la compilation la prend par le trait
   `FootprintSource`, que le point de service réalisera par elle. **Tant que G6 n'est pas fait, toute
   forme qui tient une transitoire (ou une ressource à elle) est refusée par son budget**
   (`NoFootprints`, `render_graph.memory_over_budget`) : seules les formes faites d'importations
   passent ; **le premier lot du renderer attend G6**, sa vue passant par des transitoires ; la mire de `graphe-sortie` n'en a aucune (R5.11, vérifié dans le code le 2026-12-21).
   **G6 est réalisé par le lot `gpu-empreinte`** ([partie 016](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md), G6.1 à G6.13) : la compilation pose la question elle-même et `NoFootprints` n'existe plus ; (b) **`import_set`, `reads_set`,
   `DeclaredSet`** attendent le type d'ensemble de textures liées par indice (`BindlessSet`), absent
   de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; (c) **`accel_read`, `accel_build`, `DeclaredAccel`** attendent une voie de
   déclaration d'une structure d'accélération (le §4 n'a pas de méthode qui rende un
   `DeclaredAccel`) ; (d) **`Extent::OutputFixed`** n'est pas écrit : le §4 ne dit pas en quoi il
   diffère d'`Explicit` ; à préciser ; (e) **les niveaux et les couches d'une texture importée** sont
   pris à un : `import_texture` ne les porte pas ; une importation à plusieurs niveaux demande
   qu'elle les porte.

**R1.14** **Une bande recordée se garde seulement si sa passe a une empreinte propre**, ne lit aucun bloc
    et n'écrit aucune lecture en retour : `CommandTape::keep` jette la bande qu'il refuse, et la
    couche ne dit pas d'avance si une bande nomme l'anneau d'envoi (`names_upload_ring` n'est pas
    publique). **Demande G7 à `010-carte-graphique/001-gpu-sommaire-et-validation.md`** : `CommandTape::try_keep(self) -> Result<KeptTape,
    CommandTape>`, ou la lecture publique de ce fait.
