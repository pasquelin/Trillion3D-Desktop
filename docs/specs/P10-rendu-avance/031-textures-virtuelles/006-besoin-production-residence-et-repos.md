# Textures virtuelles — 3.10 à 3.19 : besoin, production, résidence, invalidation, adaptative, racines, repos

Index : [003-textures-virtuelles-sommaire-et-validation.md](003-textures-virtuelles-sommaire-et-validation.md)

### 3.10 Le besoin : quelles pages sont voulues (Q-1, T-IO-10, `VTX-F1`, `VTX-F6`, `VTX-F8`)

Trois sources se combinent (étude `002` §3.1).

#### 3.10.1 Le plancher : la prédiction de 017

Le client de ce design (§3.14) rend à 017, pour chaque texture virtuelle, le **niveau voulu de la
texture entière** par la taille projetée et la prédiction de la vue (017 §3.27, classe `Soon` sur
`stream.predict.horizon_ms`). Ce plancher précharge les niveaux grossiers de la zone racine avant
que le shader les demande. Il ne descend jamais sous `vt.prefetch.floor_level` (défaut : le niveau où
la texture tient en `vt.prefetch.floor_pages` pages, défaut 16).

#### 3.10.2 L'écriture conditionnelle par le shader

Dans `vt_sample` (§3.8.1), une demande s'écrit **seulement si toutes ces conditions tiennent** :

1. `feedback_on` est vrai dans les constantes de vue (§3.19) ;
2. le pixel est dans le jeu échantillonné de l'image : `(x + ox) mod s = 0` et `(y + oy) mod s = 0`,
   avec `s = vt.feedback.stride_px` (défaut par niveau de rendu, §9) et `(ox, oy)` tiré par Philox
   (socle) à chaque image, sur une suite à faible discrépance ;
3. le niveau servi est plus grossier que `⌊λ⌋`, ou l'entrée porte le drapeau « version périmée »
   (§3.16).

**Dédoublonnage par vague.** Les pixels d'une vague qui demandent la même clé (texture, zone,
niveau, page) élisent un seul écrivain ; il ajoute le nombre de pixels de la vague au poids (étude
`002` §3.2). Sans opérations de vague (table des chemins), chaque pixel écrit.

**Forme d'une demande** : trois `u32` : (index du descripteur sur 20 bits, niveau sur 5 bits, famille
de producteur sur 1 bit, génération courte sur 6 bits) ; (x de page sur 16 bits, y sur 16 bits) ;
(index de zone, ou poids si la texture n'a qu'une zone). Deux listes d'ajout : **carte** (pages
produites par la carte) et **disque**. Aucun plafond d'espaces : l'index du descripteur suffit.

**Préchargement de niveaux intermédiaires** : si l'écart entre le niveau servi et `⌊λ⌋` dépasse
`vt.request.max_jump` (défaut 2), la demande porte aussi le niveau intermédiaire. Une page moins
floue arrive plus tôt (`VTX-F6`).

**Quand tout est résident, rien n'est écrit.** La compaction se lance par dispatch indirect : zéro
groupe. La copie vers le processeur se réduit à un compteur de 4 octets.

#### 3.10.3 Le retour matériel, en option (Q-VT-3)

`vt.feedback.source` vaut `shader` (défaut), `hardware` ou `both`, par plateforme :

- **Direct3D 12** : une carte de retour `MinMip` par zone éparse, résolue par `vt_compact` en
  demandes de même forme. Conçu sans être mesuré.
- **Metal, palier 2** : compteurs d'accès par tuile lus par la file de copie, puis seuillés
  (`vt.feedback.counter_threshold`) en demandes. Ils comptent des défauts de cache, pas des pixels
  (étude `002` §2.1). Le banc `prep-retroaction` décide de leur emploi ; défaut `shader` tant que le
  banc ne montre pas mieux.
- Ailleurs : `shader` seul ; la capacité absente est dite par `vt.status`.

#### 3.10.4 Rayons et passes sans pixel

Voir §3.8.3. Les ombres à pages de 025 n'écrivent aucune demande : elles lisent le niveau résident.

**Géométrie de 021.** Une passe de 021 qui lit une texture virtuelle (déplacement de surface, découpe
du feuillage) lit le niveau résident par défaut. `vt.feedback.from_dense_geometry` (défaut faux, comme
`vt.feedback.from_rays`) lui permet d'écrire des demandes, avec le niveau tiré de l'erreur projetée de
la grappe. Ses demandes sont comptées à part (`vt.stats`).

#### 3.10.5 Saturation : jamais silencieuse (EX-5, CL-3)

- **Capacité** du tampon de demandes : `pixels de la vue ÷ s² × vt.feedback.capacity_fraction`
  (défaut 1/8), relue quand la taille de vue change, bornée par `vt.feedback.capacity_max_mib`.
- **Débordement** : l'ajout compte les demandes perdues dans un second compteur. Au point de service
  suivant : événement `vt.feedback_saturated` (perdues, capacité) ; capacité doublée, jusqu'à la borne
  (réserve faite au départ jusqu'à la borne, aucune allocation) ; `s` augmenté d'un pas pour l'image
  suivante. Les pages ratées reviennent à l'image suivante, puisque le shader les redemande.
- **Anneau de lecture** : `vt.readback.depth` cases (défaut 3). Si toutes sont pleines, la copie de
  l'image saute et compte `vt.stats.readback_skipped` ; aucune case n'est écrasée (fin de CL-3).
- **Table de pages en vol** pleine (§3.11.2) : la demande attend, comptée `vt.stats.inflight_full`.
- Chaque compteur se lit par `vt.stats` et se trace (365).

### 3.11 Le traitement des demandes

#### 3.11.1 Côté carte : les pages des producteurs de la carte (D7, `VTX-F6`)

La passe `vt_compact` de l'image N−1 a laissé la liste **carte**, dédoublonnée par une table de
hachage sur la carte (sondage linéaire borné par `vt.feedback.hash_probes`, défaut 16 ; une clé non
placée reste pour l'image suivante, comptée). À l'image N, la passe `vt_produce` :

1. calcule la priorité de chaque demande (§3.11.3) ;
2. garde les `k` meilleures, `k` donné par le budget en temps (§3.11.3), par la sélection de 333 ;
3. tire une page physique libre par demande dans la **liste libre** de la carte (§3.14) ; liste
   vide : la demande reste, comptée `late` ;
4. trie les demandes par producteur et écrit un argument de dispatch ou de dessin indirect par
   producteur ;
5. lance chaque producteur (§3.12.2 à §3.12.4) dans des cibles de travail transitoires (012) :
   **phase de rendu**, qui peut lire d'autres textures virtuelles dans la réserve ;
6. encode (§3.13) et écrit la réserve : **phase d'écriture**, qui n'écrit que des pages tirées de la
   liste libre, jamais lues dans l'image ;
7. ajoute les liaisons à la liste des changements lue par `vt_table_update`.

**Aucun aller-retour par le processeur.** Une page demandée à l'image N−1 est servie à l'image N : la
passe de matière de N la lit nette. Unreal attend au moins trois images (CL-2).

#### 3.11.2 Côté processeur : les pages du disque (EX-2, D13)

1. **Lecture** : au point de service, sondage de la clôture de la plus ancienne case de l'anneau. Si
   plusieurs cases sont prêtes, toutes se lisent et se fusionnent. Aucune attente ; aucun verrou d'un
   tampon dont la clôture n'est pas franchie (`VTX-F13`, 010 §3.13).
2. **Tranches** : la liste se coupe en tranches par hachage de la clé ; chaque worker traite sa
   tranche sans verrou (§5).
3. **Filtre** : une demande dont la génération ne correspond plus à la texture est jetée et comptée
   (`vt.stats.stale_requests` ; CL-7, comme INV-7).
4. **Table des pages en vol** : chaque page demandée prend une case (`UnitId` de 017 = case et
   génération ; une clé de page sur 64 bits n'entre pas dans un index de 32 bits) ; capacité
   `vt.requests.inflight_max` (défaut 4 096, réservée au départ).
5. **Rendu à 017** : par `ResidencyClient::gpu_requests`, puis `evaluate` rend un `LevelWish` (priorité
   du §3.11.3, classe `Visible`, octets, étendues du paquet). 017 lit, décode, et appelle `apply`.
6. **`apply`** (nœud exclusif du service, 017) : la tuile arrivée part par la file de copie vers sa
   page (tuile éparse liée dans la même soumission, ou page d'atlas) ; la liaison entre dans la liste
   des changements de `vt_table_update`.

#### 3.11.3 Priorité et budgets en temps (EX-6, Q-6, `VTX-F7`)

**Priorité d'une demande**, dans cet ordre de classes :

| Classe | Qui | Budget |
|---|---|---|
| racine | niveaux de la zone racine d'une texture non publiée | hors budget (EX-7) |
| invalidation prioritaire | pages périmées d'une région invalidée avec priorité | budget de la carte |
| visible | poids = pixels (somme de la vague) × 2^(niveau) × poids de la classe de la texture (`vt.priority`) | budget selon la famille |
| intermédiaire | niveau intermédiaire du §3.10.2 | idem |
| préchargement | `vt.prefetch`, traces | idem, après les autres |

**Budgets**, en part de la période d'image visée (même forme que 017 §3.26) :

| Budget | Réglage | Défaut | Ce qu'il borne |
|---|---|---|---|
| production par la carte | `vt.produce.gpu_budget_fraction` | 1/32 en jeu ; `vt.produce.gpu_loading_fraction` 1/2 en chargement | temps de `vt_produce` + `vt_table_update`, mesuré par les horodatages de 010 |
| lectures du disque | ceux de 017 (`stream.gpu.budget_fraction`, `stream.install.budget_fraction`) | ceux de 017 | copies et installation |
| traitement du processeur | `stream.residency.budget_fraction` (017) | 1/64 | tranches du §3.11.2 |

**Coût par page, mesuré.** Chaque producteur garde la moyenne glissante de son coût par page
(horodatages de la carte ; lissage `vt.produce.cost_smoothing`, défaut 0,1). `k` = budget ÷ coût.
La baisse par charge mesurée de 017 (`stream.budget.overrun_frames`) s'applique aussi à ce budget.

#### 3.11.4 Ordre et cohérence (EX-8, INV-6)

Dans le graphe de rendu (012) : `vt_produce` (rendu, puis écriture) → `vt_table_update` → passe de
matière (014) → `vt_compact`. La réserve n'est écrite qu'en phase d'écriture, sur des pages libres.
La table et la carte de niveau sont à jour avant toute lecture de l'image. Une liaison éparse se
soumet avant la carte de niveau qui la promet (§3.7.2).

#### 3.11.5 Traces : enregistrer et rejouer

- `vt.trace.record` enregistre, par image et par coupure de caméra, les clés demandées (asset de la
  texture, niveau, page) ; `vt.trace.stop` les écrit dans un fichier de traces.
- La cuisson range une trace dans le paquet de démarrage d'un niveau ou d'une cinématique, avec les
  traces de 017 (même format de liste, client « texture virtuelle »).
- `vt.trace.replay` (ou la lecture d'une trace au démarrage d'une cinématique) précharge ses pages en
  classe `préchargement`, avant la coupure.

#### 3.11.6 Hors temps réel : attendre hors de l'image (`VTX-F5`, CL-8)

Aucune production forcée sur un fil de rendu, éditeur compris. Un rendu hors temps réel (film de 367,
capture, cuisson de 372) appelle `vt.settle` : la boucle de rendu hors ligne refait l'image tant que
des demandes restent, jusqu'à `vt.settle.max_frames` (défaut 64), sans attente active. Appelée dans
une boucle de jeu en temps réel, la commande répond `not_offline`.

### 3.12 Les producteurs (EX-14)

Un producteur est un **trait objet** (`PageProducer`, §4). Il décrit ses couches, ses formats, sa
taille de page, sa bordure, ses niveaux, sa priorité, sa couleur de repli. Pour une page, il rend un
**état** : `Absent` (aucune donnée : jamais produite, comptée), `Busy` (saturé : réessayer plus tard),
`Pending` (en cours), `Ready`.

| Famille | Source | Côté | Section |
|---|---|---|---|
| disque | tuiles cuites | processeur (lecture), carte (copie) | §3.12.1 |
| composition en calcul | un programme par page (sol de 030, graphe de matière) | carte | §3.12.2 |
| dessin | des objets dessinés vus de dessus | carte | §3.12.3 |
| procédural | un graphe de matière cuit (015), évalué par texel | carte | §3.12.4 |
| couche écrite | pages peintes, gardées dans un asset | disque après enregistrement | §3.12.5 |
| redirection par niveau | un producteur par plage de niveaux | selon la plage | §3.12.6 |
| emprise et matière (fondre les objets dans le sol) | ce que la scène dessine dans une emprise | carte | §3.12.7 |

Un module de cartes de lumière 2D, s'il s'ouvre (370, Q-LI-1), sera un producteur « disque » de plus :
aucune ligne de ce design ne change. De même, une compression neuronale « décodée au retour »
(transcodée en BC ou ASTC à l'arrivée de la page) serait un producteur « disque » de plus, sans
refonte ; DEC-334 l'exclut aujourd'hui et DEC-167 la soumet d'abord à la lecture des brevets.

#### 3.12.1 Disque (EX-12, Q-14)

- **Cuisson (018)** : une recette `cook.texture.virtual = true` se cuit ainsi :
  - profil avec `[sparse]` : les mips en **tuiles éparses** de 018 §3.43.1, sans bordure ; c'est déjà
    le format du chemin éparse ;
  - profil sans `[sparse]` (web, appareils sans éparse) : la section `vt_pages` reçoit les pages avec
    bordure, une étendue par groupe de `cook.texture.tiles_per_extent` pages.
  - **Pages uniformes** : une page d'une seule couleur (noir, blanc, normale plate, ou autre) porte
    un bit et sa couleur dans l'index ; aucune lecture, un remplissage sur la carte.
  - **Taille** : une recette virtuelle n'est pas bornée par `cook.texture.max_size` ; elle l'est par
    `cook.texture.vt_max_size` (défaut 2²⁰ texels de côté).
  Ces trois points sont des précisions demandées à 018 (`R-VT-2`, partie 008 §13.3).
- **Lecture (017)** : étendues lues par l'interface de lecture ; une étendue sans codec se lit **droit
  dans la tuile** (file d'E/S de Metal, DirectStorage) ; sinon décodage dans l'anneau d'envoi puis
  copie par la file de copie. Aucun tampon persistant n'est requis sous Metal (`VTX-F13`).
- **Erreur de décodage** : la page se remplit de la couleur d'erreur (`vt.debug.decode_error_color`,
  défaut magenta) ; événement `vt.produce_failed` ; compteur.

#### 3.12.2 Composition en calcul (`R-TV-17`, Q-10)

- **Contrat avec 030** (repris de 030 §3.26) : ce design demande une page (niveau de mip, tuile du
  monde) ; le sol la compose en un calcul (ses étapes 1 à 5) dans les canaux de 015 ; ce design la
  range. Une retouche du sol marque les pages de la région (§3.16).
- **Forme** : un programme Slang du producteur, point d'entrée de signature fixe
  `compose_page(PageRequest, RWTexture2D<…> layers[])`, un pipeline par producteur, créé au
  chargement (C-3).
- **Gain promis par 030** (DEC-264) : deux à trois lectures par pixel de sol au lieu de douze. Le sol
  se range dans la **forme tassée à deux couches** (§3.6). Le compte par chemin et par niveau est au
  §3.8.5 : promesse tenue partout, sauf dans la bande de transition du mode `trilinear` au chemin à
  table (écart écrit, question Q-VT-6). Banc : `prep-terrain-matiere` (030).
- Le **lointain de 372** et sa carte réduite emploient le rendu hors ligne de 014 ; une carte réduite
  plus grande qu'une texture se range dans une texture virtuelle adaptative de ce design (§3.17).

#### 3.12.3 Dessin : les objets qui écrivent dans une texture virtuelle

- Une primitive porte la liste des textures virtuelles où elle écrit et ses options (§3.12.7)
  (décalques, routes, traces sur le sol ; étude des effets de 026, point 5).
- Pour un lot de pages, `vt_produce` bâtit sur la carte une **vue orthographique par page**, vue de
  dessus, couvrant la page et sa bordure. Le tri de 014 (paquets, boîtes) choisit sur la carte les
  primitives qui touchent chaque page ; les dessins sont indirects, en vues multiples.
- Sortie : les attributs de la matière (couleur, normale, rugosité, masque, hauteur) dans les cibles
  de travail, puis encodage (§3.13).

#### 3.12.4 Procédural

Un graphe de matière cuit (015) évalué par texel dans un calcul : bruit, motifs, mélanges. Même forme
que §3.12.2. Une graine fixe donne les mêmes octets sur deux machines (Philox).

#### 3.12.5 Couche écrite

- Une couche dont les pages naissent d'une écriture : trait de pinceau de l'outil de peinture (P8),
  ou commande `vt.paint`.
- Seules les pages touchées existent. Elles s'enregistrent dans un asset (une recette « couche
  écrite » de 018), avec annulation par les transactions de l'éditeur.
- En jeu, la couche se lit comme une texture du disque.

#### 3.12.6 Redirection par niveau

Une texture peut nommer un producteur par plage de niveaux : par exemple, les niveaux grossiers
cuits sur disque, les niveaux fins composés sur la carte. `vt.bake_low_levels` cuit la plage grossière
par une tâche de 018. Une invalidation ne touche que les niveaux produits à l'exécution.

#### 3.12.7 Emprise, écriture et lecture par la matière : fondre les objets dans le sol

**Le besoin.** Une route, un décalque, un rocher ou une flaque se fond dans le sol. Ils écrivent leur
apparence dans la texture virtuelle du sol ; le sol et les objets posés dessus la relisent à la
position du monde. Unreal fait cela par un volume placé, une sortie de matière, un nœud de lecture et
des options par composant (documentation publique « Runtime Virtual Texturing », lue le 2026-12-19).

**L'emprise.**
- Une **emprise** est un composant de l'ECS (déclaré par ce module) : une boîte orientée du monde
  (position en `f64`, rotation, demi-tailles) et la texture virtuelle qu'elle porte. Elle traduit une
  position du monde en coordonnées de la texture : (x, y) de la boîte → (u, v) ; z → plage de hauteur
  écrite.
- **Poser** : `vt.footprint.add` crée l'emprise et sa texture produite (taille, page, couches).
- **Caler** : `vt.footprint.fit` ajuste la boîte à une entité source (le terrain de 030, ou une
  sélection) : position, rotation et taille de la source ; puis elle grandit pour couvrir toutes les
  primitives qui écrivent dans sa texture.
- Une emprise plus grande qu'une texture prend des zones (§3.4) ou la forme adaptative (§3.17).
- Plusieurs emprises coexistent ; une primitive hors de toutes ses emprises n'écrit rien, compté
  (`vt.stats.writer_outside`).

**La sortie de matière (demande `R-VT-8` à 015).** Nœuds du graphe de matière :

| Nœud | Rôle |
|---|---|
| « écrire dans la texture virtuelle » | sortie : couleur de base, normale **en espace monde**, rugosité, spéculaire ou métal, masque, hauteur, opacité de mélange. La normale en espace monde rend les mélanges de plusieurs écrivains justes. |
| « remplacer à l'écriture » | rend une valeur pour l'écriture dans la texture, une autre pour la passe principale |
| « niveau écrit », « taille d'un texel écrit », « nombre de niveaux » | lus pendant l'écriture d'une page, pour adapter le détail |
| « lire la texture virtuelle » | entrée : position du monde (défaut : celle du pixel) ; l'emprise donne (zone, u, v) ; appelle `vt_sample_footprint` (§4), qui passe par l'emprise puis par `vt_sample_world` |

Une matière qui écrit dans une texture virtuelle peut **lire d'autres textures virtuelles** : la phase
de rendu de `vt_produce` lit la réserve, la phase d'écriture l'écrit (§3.11.1). Unreal ne le permet
pas dans les matières qui remplissent ses pages (même documentation).

**Options par primitive** (composant de l'ECS, commande `vt.primitive.set`, demande `R-VT-5` à 014) :

| Option | Valeurs | Défaut | Effet |
|---|---|---|---|
| `writes_to` | liste de textures virtuelles | vide | où la primitive écrit ; plusieurs permises |
| `main_pass` | `always`, `never`, `when_texture_absent` | `always` | se dessine ou non dans la passe principale ; `when_texture_absent` : seulement si la texture visée n'est pas là (module éteint, export réduit) |
| `skip_coarse_levels` | entier | 0 | n'écrit pas dans les `n` niveaux les plus grossiers |
| `min_texels` | réel, en texels de la page | 0 (désactivé) | n'écrit pas dans un niveau où sa taille projetée est plus petite ; remplace `skip_coarse_levels` quand il est posé |
| `write_order` | entier | 0 | ordre d'écriture entre primitives d'une même page |

**Objets mobiles.** Unreal attend des écrivains immobiles. Ici, une primitive qui écrit et qui bouge
marque sale sa boîte ancienne et sa boîte neuve (§3.16) : seules les pages vues se refont. Le coût se
publie par `prep-vt-production` ; `vt.writer.max_moving` (défaut 64) borne les écrivains mobiles par
image, au-delà ils attendent l'image suivante, comptés.

**Essai** `vt_writer_blends_into_ground` : une route écrite dans le sol ; le sol la montre ; une
primitive `main_pass = never` n'est pas dessinée dans la passe principale ; une primitive qui bouge
refait seulement les pages vues de ses deux boîtes.

### 3.13 La compression des pages sur la carte (DEC-334)

- **Encodeur à nous**, en Slang : sous-ensemble rapide de chaque format (BC7 mode 6, BC5, BC4,
  ASTC 4×4 à une partition) ; qualité par niveau de rendu (`vt.encode.quality`). Aucun code tiers
  repris (étude `002` §5.2).
- **Sortie** : là où l'API permet une vue compatible du format à blocs, écriture directe dans la page ;
  sinon (Metal) écriture dans un tampon de travail, puis copie tampon vers page par la file de copie,
  dans la même soumission.
- **Couches non compressées** (`RGBA8`, `R16F`) : écriture directe.
- **Mesure** : `prep-vt-compression` compare l'erreur (FLIP) et le temps à un encodeur hors ligne de
  référence ; le coût entre dans la moyenne du producteur (§3.11.3).

### 3.14 Résidence et éviction (Q-8, EX-9, INV-5)

- **Client de 017.** Le client « texture virtuelle » rend à 017 les octets voulus de chaque réserve
  (pages résidentes + liste libre visée + pages en vol). 017 donne la cible ; ce design rend des blocs
  au-delà de la cible (017 §3.26, pression et hystérésis de 017).
- **Âge sur la carte.** Un tampon de marques, un `u32` par page physique (chemin à table) ou par tuile
  virtuelle de zone (chemin éparse). Seuls les pixels du jeu échantillonné (§3.10.2) lisent la
  marque ; un seul écrivain par vague et par page écrit l'époque courante, seulement si `feedback_on`
  et si la marque diffère : une écriture par page et par époque, au plus. Coût compté au §3.8.4.
- **Compte d'enfants.** Chaque page physique tient le nombre de ses enfants résidents, mis à jour à
  chaque liaison et à chaque retrait. Un parent dont le compte n'est pas nul ne part pas.
- **Liste libre sur la carte.** Elle doit garder `vt.pool.free_reserve` pages par réserve (défaut
  1/64 de la réserve). Quand elle descend dessous, la passe `vt_evict_select` (calcul) choisit les
  pages à rendre : marque plus vieille que `vt.evict.min_age_ms` (défaut 250 ms), compte d'enfants nul,
  pas une racine ; clé (âge, niveau fin d'abord) ; sélection des `k` plus vieilles par 333. Les pages
  choisies entrent dans la liste libre et dans la liste des retraits de `vt_table_update`.
- **Le processeur n'apprend que les retraits du disque** : la liste des pages rendues qui viennent du
  disque se copie dans l'anneau, pour `drop_level` de 017. Aucune mise à jour LRU par page sur le
  processeur (`VTX-F1`, `VTX-F9`).
- **Étage froid** (017 §3.35) : une page produite par la carte est éligible (`cold_eligible`), avec
  son coût de recalcul mesuré ; une page du disque ne l'est pas.

### 3.15 Pression et biais par classe (EX-10, CL-5, `VTX-F2`)

- **Compteurs tenus**, jamais un parcours : pages résidentes, pages vues à l'époque, racines, par
  réserve et par classe, mis à jour à chaque liaison, retrait et marque.
- **Classes** : `vt.priority` d'une texture (0 à 3, défaut 1 ; le sol de 030 et les textures de
  personnages principaux à 2 par leur recette).
- **Montée** : si les pages vues dépassent `vt.bias.raise_at` (défaut 0,95) de la cible et que des
  demandes sont en retard, le biais de la classe la plus basse monte d'un pas
  (`vt.bias.step_levels`, défaut 0,25), jusqu'à `vt.bias.max_levels` (défaut 4) ; puis la classe
  suivante.
- **Descente** : sous `vt.bias.lower_at` (défaut 0,80) pendant `vt.bias.hold_ms` (défaut 1 000 ms),
  d'un pas, classe la plus haute d'abord.
- **Garde** : si les racines dépassent `vt.bias.roots_guard` (défaut 0,65) de la réserve, aucun biais
  n'aide ; événement `vt.pool_pressure` avec la cause `roots`.
- Une texture ne perd de netteté qu'à cause de sa classe ou d'une classe plus basse (fin de CL-5).
  Essai `vt_bias_is_per_class`.

### 3.16 Invalidation par versions (EX-11, Q-12, `VTX-F3`)

- **Entrées** : `vt.invalidate(texture, rectangle, priorité)` ; un producteur appelle
  `mark_dirty(rectangle)` (retouche du sol de 030, objet qui écrit déplacé).
- **Marquage sur la carte** : chaque rectangle devient, à chaque niveau produit jusqu'à
  `vt.invalidate.max_levels` (défaut : tous les niveaux produits), un ensemble de pages ; leurs entrées
  reçoivent le drapeau « version périmée ». Aucun rectangle englobant forcé : `vt.invalidate.max_rects`
  rectangles par image (défaut 64, réservés), au-delà fusion des plus proches, comptée.
- **Seules les pages vues se refont** : le shader redemande une page périmée comme une page qui
  manque (§3.10.2). Une page périmée non vue ne coûte rien ; non vue depuis
  `vt.invalidate.evict_unseen_ms` (défaut 500 ms), elle part dans la liste libre au lieu d'être
  refaite.
- **L'ancien contenu reste visible** : la page neuve se produit dans une page libre ; l'entrée bascule
  quand elle est prête. Aucun clignotement.
- **Producteur animé** : il déclare `refresh_period_ms` ; ses pages vues deviennent périmées à cette
  période. Rien n'est tiré au hasard ; le résultat ne dépend que des entrées (essai
  `vt_unchanged_page_not_reproduced`).

### 3.17 Texture adaptative (Q-13, `VTX-F12`)

- **Forme** : une texture `adaptive = true` démarre chaque zone à une résolution basse ; la zone
  racine couvre toute la surface.
- **Croissance** : une demande plus fine que la résolution de sa zone porte le drapeau « au-delà ». Au
  point de service, la zone gagne `vt.adaptive.step_levels` niveaux (défaut 2). **Plusieurs zones par
  image**, sous le budget de la carte (§3.11.3), pas une seule.
- **Remappage sur la carte** : la table neuve de la zone reçoit, par un calcul, les entrées de
  l'ancienne avec le décalage de niveau. Aucune page n'est reproduite.
- **Libération sans va-et-vient** : une zone recule d'un pas seulement si aucune demande ne l'a visée
  au-delà de (résolution − 1 pas) pendant `vt.adaptive.release_hold_ms` (défaut 5 000 ms), et si la
  réserve dépasse `vt.adaptive.release_at` (défaut 0,85). Deux seuils et un temps de maintien : pas de
  bascule près d'un seuil unique.
- **Usages** : le sol de 030 sur un très grand monde ; la carte réduite de 372.

### 3.18 Racines : la couleur de repli jamais visible (EX-7, Q-11, CL-1, `VTX-F10`)

- **Texture du disque** : les niveaux de la zone racine qui tiennent dans une page sont dans la charge
  en ligne du paquet (017 §3.27). Ils se lient à l'installation.
- **Texture produite** : ses pages racines sont demandées en classe « racine » à son enregistrement,
  et produites au `vt_produce` suivant.
- **Publication** : l'installation de la texture virtuelle (017 `RuntimeKind::install`) rend `Again`
  tant que sa racine n'est pas résidente et ses tables créées. Une matière qui la nomme s'installe
  après elle (dépendance de 017). Aucun échantillon ne lit donc une adresse invalide ni la couleur de
  repli (essai `vt_new_texture_never_samples_garbage`).
- La couleur de repli ne sert qu'aux erreurs (décodage, producteur `Absent`), toujours comptées.

### 3.19 Rien quand rien ne change (D16, EX-3, Q-2)

**Les époques** (forme de 017 §3.28) :

| Époque | Bouge quand |
|---|---|
| vues | une vue s'est déplacée ou tournée au-delà des seuils de 017 (`stream.view.move_epsilon_m`, `stream.view.turn_epsilon_deg`), ou son champ, sa taille, son biais de détail (032) ont changé |
| visibles | `VisibleSetVersion` a changé (014) |
| transformées et déformations | une primitive **visible** dont une matière lit une texture virtuelle a bougé, s'est déformée (peau, formes mêlées, déplacement de sommets) ou anime ses sommets. Source : le journal des changements de la scène que 014 publie pour le rendu, filtré par un bit « lit une texture virtuelle » posé sur la primitive à l'installation de sa matière. `VisibleSetVersion` ne suffit pas : un objet qui approche d'une caméra fixe reste dans la même liste et demande pourtant des pages plus fines. |
| matières | la table des matières (015) a changé, ou une matière visible déclare des coordonnées animées |
| pages | une page est arrivée, partie, ou devenue périmée ; une texture est publiée ou retirée |
| réglages | un réglage `vt.*` a changé |

**La règle.** Si aucune époque n'a bougé depuis l'image précédente **et** si l'image précédente n'a
écrit aucune demande, alors : `feedback_on = false` (aucune écriture, aucune marque) ; `vt_compact`,
`vt_produce`, `vt_table_update` et `vt_evict_select` ne sont pas déclarées au graphe ; aucune copie
vers le processeur ; aucune tâche. Le coût restant est une comparaison d'époques.

**À la reprise**, une époque bouge : l'écriture reprend dans l'image même.

**La gigue de l'image temporelle** (032) ne fait pas bouger les époques : le décalage d'un
sous-pixel ne change aucune page.

**Essai** `vt_idle_costs_nothing` : 1 000 images immobiles, textures virtuelles visibles, toutes
résidentes : zéro passe déclarée par ce module (`render_graph.stats`), zéro octet copié, zéro tâche ;
puis une caméra qui tourne : les passes reviennent, puis s'éteignent quand tout est résident.

**Essai** `vt_moving_object_fixed_camera_sharpens` : caméra fixe ; un objet à texture virtuelle
approche de 50 m à 1 m. À chaque image où il bouge, l'époque « transformées et déformations » bouge ;
les pages plus fines sont demandées ; l'objet est net au plus `vt.request.max_jump` + 1 images après
son arrêt. Puis l'objet s'arrête : les passes s'éteignent.
