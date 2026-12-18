# physique — 3.8 Les requêtes : la porte unique et l'index mixte
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.8 Les requêtes et l'index

Décision du mainteneur : index à nous à deux niveaux, arbres fixes par cellule et arbre des corps
actifs, instantané lu sans verrou ; l'arbre du solveur en repli si le banc le montre aussi bon
(DEC-334, sur l'étude `007-…` §5.1). Requêtes des personnages en lots parallèles (DEC-330).

**Ce que ce design en garde, et pourquoi la forme change.** La lettre « un arbre fixe et un arbre des
corps actifs, séparés » tombe dans le brevet US 7,940,265 (IBM, actif jusqu'au 2028-06-18, revendications
1, 7, 12, 16 et 18 : un index fixe et un index mobile séparés, une descente dans chacun, le plus proche
gagne ; analyse élément par élément au §3.8.2). DEC-332 interdit de l'employer. L'index est donc **un
seul arbre mixte par région**, où corps fixes et mobiles partagent les mêmes nœuds et la même descente.
Il garde ce que DEC-334 veut obtenir : construction par cellule hors de l'image, mise à jour par les
seuls corps actifs, coût nul au repos, instantané lu sans verrou, ordre canonique. Le repli par les
arbres de Jolt est **bloqué** jusqu'à l'échéance du brevet (§3.8.8). L'écart est écrit au §13.1.

#### 3.8.1 Une seule porte

Toute requête de scène passe par **une seule porte**, `QueryGate`, de `t3dd_physics_query`
(T-PHY-10). Ses appelants : personnages, roues des véhicules, sol de l'animation, poupées, perception
des PNJ, caméra, son (occlusion, T-AUD-8), tissu (lecture des collisionneurs), code de jeu, commandes
et éditeur. Aucun ne voit la structure derrière.

| Sorte (`QueryKind`) | Ce qu'elle cherche | Forme |
|---------------------|--------------------|-------|
| `Ray` | premier contact, tous les contacts, ou un seul quelconque le long d'un segment | point ; ou « rayon épais » : sphère de rayon donné (CL-17) |
| `Sweep` | balayage d'une forme d'un point à un autre | sphère, capsule, boîte, enveloppe convexe |
| `Overlap` | formes qui recouvrent une forme posée | idem |
| `Point` | formes qui contiennent un point | — |
| `Bounds` | corps dont la boîte recouvre une boîte (phase large seule) | boîte |

| Mode (`QueryMode`) | Résultat |
|--------------------|----------|
| `Closest` | le premier contact (plus petite distance), un seul |
| `All { max }` | tous les contacts, triés, au plus `max` |
| `Any` | oui ou non, et le premier corps trouvé dans l'ordre canonique |

**Le filtre d'une requête.** Un mot de filtre (canal de la requête et réponse voulue par canal :
`block`, `report`, `ignore`, §3.10), une **liste d'ignorance** de corps (jusqu'à
`QUERY_IGNORE_MAX` corps par requête, constante de format : 8 identifiants de 8 octets font une
ligne de cache de 64 octets ; une liste plus longue passe par le post-filtre), et des drapeaux :
catégories voulues (fixe, mobile, débris, capteur : le masque que la descente compare à celui de
chaque nœud, §3.8.2), face arrière vue ou non, matériau demandé, indice de face demandé (si les tables sont cuites, Q-22).
C'est le **pré-filtre**. Le **post-filtre** est un prédicat pur sur le résultat (`fn(&Hit) -> Keep`),
appelé dans la tâche, sans accès au monde ; il remplace les rappels de filtre d'Unreal (spec flux C).

**Le résultat** (`Hit`), en colonnes : `BodyKey`, entité, sous-forme, point (position `f64`), normale,
distance ou fraction, matériau, indice de face d'origine (si demandé et cuit), drapeaux (départ en
pénétration, CL-15 ; touche un capteur ; touche une face arrière).

#### 3.8.2 L'index mixte : un seul arbre, fixes et mobiles dans les mêmes nœuds

**La forme.** Chaque région a **un seul arbre de boîtes englobantes** (BVH). Chaque corps indexé, fixe
ou mobile, en est une feuille. Un nœud peut avoir sous lui des feuilles fixes et des feuilles mobiles
mêlées : aucune partie de l'arbre n'est réservée à une sorte de corps. Une requête fait **une** descente
dans cet arbre et rend **une** suite triée. Les nœuds portent des boîtes qui peuvent se chevaucher,
jamais des plans de coupe. Chaque nœud porte aussi un **masque de catégories** (fixe, mobile, débris,
capteur), union des masques de ses enfants (§3.10.3).

**Cette forme existe et marche.** Box2D 2.4 range tous ses corps, fixes et mobiles, dans **un seul**
arbre dynamique de boîtes « grasses », avec insertion gloutonne, rotations d'équilibre et lancer de
rayons sur ce seul arbre (`b2BroadPhase` tient un seul `b2DynamicTree`,
dépôt `erincatto/box2d` sur GitHub, étiquette v2.4.1, en-tête de la phase large, MIT, lu le
2026-12-18).
Box2D 3.x l'a ensuite séparé en trois arbres par sorte de corps (étude `007-…` §5.1) : nous ne prenons
pas cette séparation.

**Analyse élément par élément contre US 7,940,265** (revendications indépendantes lues sur Google Patents
le 2026-12-18 ; ce n'est pas un avis juridique).

| Élément des revendications | Rev. | Dans notre index ? | Pourquoi |
|----------------------------|------|:---:|----------|
| un index spatial **statique**, bâti à partir des objets statiques | 1, 7, 12, 16, 18 | non | aucun nœud n'est jamais bâti à partir des seules feuilles fixes : toute construction (première, à l'entrée d'une cellule, en fond) se fait sur **toutes** les feuilles de la région, fixes et mobiles ensemble |
| un index **dynamique séparé** de l'index statique | 1, 7, 12, 16, 18 | non | un seul arbre ; une feuille mobile s'insère par la même descente que toute feuille, et peut se loger sous un nœud qui couvre des feuilles fixes |
| plans de coupe parallèles à un axe | 1, 7 | non | boîtes englobantes qui se chevauchent |
| descendre l'index dynamique jusqu'à une feuille, puis l'index statique | 1, 7, 12, 16, 18 | non | une seule descente, dans l'ordre de proximité des boîtes, sans distinguer la sorte des feuilles |
| si un primitif est touché dans les deux index, garder le premier | 1, 7, 12, 16, 18 | non | il n'y a pas deux index ; la suite unique est triée par distance |
| mémoire tenant un index statique et un index dynamique | 12 | non | une seule structure par région |

**Contre US 8,004,518** : aucune boîte mobile n'est « tracée dans un index statique », aucune branche ne
part d'une feuille fixe vers un autre index : il n'existe qu'un arbre.

**Construire par cellule, hors de l'image.**
- La sorte `physics` de la cuisson de P4 range les feuilles fixes d'une cellule **triées sur une courbe
  de Morton** (une suite de feuilles, sans nœuds) (§3.19).
- À l'entrée d'une cellule, une tâche de la bande `Deferred` construit un **arbre neuf de la région** sur
  toutes ses feuilles (celles déjà là, fixes et mobiles, et celles de la cellule), par boîtes de tri selon
  la surface (SAH « binned »), en parallèle ; la suite de Morton cuite sert de tri initial. L'arbre neuf
  est échangé au premier pas où il est prêt, après avoir rejoué les déplacements survenus depuis la copie.
  D'ici là, les corps fixes de la cellule sont dans le moteur physique, mais pas encore dans l'index :
  une requête qui touche la cellule rend `cell_pending` (§3.8.14).
- Une cellule qui sort retire ses feuilles ; l'arbre se refait en fond de la même façon.
- La méthode de construction (SAH « binned » ou PLOC ; H-PLOC jusqu'à 4,4 fois plus rapide que PLOC++ sur
  GPU, étude `007-…` §5.1) se choisit au banc `prep-physique-statique`.

**Mettre à jour par les seuls corps actifs.**
- À chaque pas, `physics.index_publish` reprend les boîtes des corps écrits par `physics.collect`.
- **Boîtes élargies** : la boîte d'une feuille mobile est élargie de la distance parcourue en un pas
  (vitesse × dt) plus une marge (idée de Box2D, boîtes « grasses »). Tant que la boîte exacte reste dans la
  boîte élargie, rien ne change. Sinon, la feuille est retirée et réinsérée par une descente gloutonne
  selon la surface, suivie des rotations d'équilibre sur son chemin (comme `b2DynamicTree` de Box2D 2.4).
- Un corps qui dort ne bouge pas : sa feuille n'est jamais touchée. **Un monde au repos ne change aucun
  nœud.** Le travail par pas est proportionnel aux corps actifs dont la boîte sort de sa boîte élargie.
- **Reconstruction en fond** quand le coût de surface de l'arbre dépasse
  `physics.index.rebuild_cost_ratio` fois celui d'un arbre neuf (estimé à chaque insertion) : même tâche
  `Deferred` qu'à l'entrée d'une cellule. Idée publiée par Jolt (arbre serré reconstruit en fond, spec flux F
  point 8) et par PhysX (reconstruction étalée, étude `007-…`).

**Les feuilles, en colonnes** (une ligne de 64 octets alignée, deux colonnes) :

| Colonne | Contenu | Octets |
|---------|---------|-------:|
| boîte | `Aabb` de `t3dd_math`, relative à l'origine de la région, `f32` | 24 |
| clé | `BodyKey` | 8 |
| forme | identifiant de forme du solveur (pour la phase fine) | 8 |
| pose | position `f32` relative à la région (12), rotation compressée en 3 × 16 bits (6) | 18 |
| filtre | profil (16 bits), drapeaux (16 bits) | 4 |
| réserve | alignement | 2 |

**Les nœuds** : boîtes en `f32`, largeur 2 ou 4 enfants (choisie au banc ; 4 convient au calcul en
quatre voies, comme l'arbre de Jolt, étude `004-…` §2.3), dans des tableaux contigus, alignés sur la
ligne de cache lue au démarrage.

#### 3.8.3 Instantanés versionnés, lus sans verrou

- L'index publie, par région, un **instantané** : une vue immuable sur son arbre mixte, avec un
  **numéro de version** (le pas qui l'a produit).
- Les nœuds et les feuilles vivent dans des **pages** de taille fixe. Un instantané est une table de
  pages. Une mise à jour écrit une **nouvelle version** des seules pages qu'elle touche (copie sur
  écriture) ; les pages non touchées restent partagées entre instantanés.
- Les instantanés vivent dans un anneau de `physics.query.snapshots_kept` emplacements (3 par défaut :
  un en écriture, un publié, un lu en retard). Une page partagée ne se copie
  jamais.
- **Lire** : un demandeur prend un **bail** sur l'emplacement publié (un compteur atomique par
  emplacement) et le rend à la fin de son lot. Aucun verrou, aucune attente.
- **Publier** : `physics.index_publish` écrit dans un emplacement sans bail, puis échange l'indice
  « publié » (une écriture atomique). La publication n'attend jamais un lecteur.
- **Un bail ne dure qu'un pas.** Un lot de requêtes est une tâche ; il finit avant la fin du pas qui
  suit sa prise. Un bail plus long est une faute comptée (`physics.query.status`), et l'emplacement
  reste tenu ; si aucun emplacement n'est libre, la publication garde l'emplacement d'écriture du pas
  précédent et le dit (`stale_publications`). Test : `publication_never_waits_readers`.
- **Mémoire** : au plus `physics.query.snapshots_kept` versions des pages touchées dans les derniers
  pas ; au repos, aucune page neuve. Les pages libres reviennent dans une réserve à capacité gardée.

**Unreal fait** une recopie de la partie dynamique de son arbre à chaque cycle, même au repos, puis
l'installe sous verrou en écriture ; chaque requête prend un verrou de lecture (PHY-F5, PHY-F7).
**Nous faisons** un instantané par échange, mis à jour par les seuls corps actifs. **Gain attendu** :
µs par pas à zéro corps actif : zéro ; aucune attente de requête. La présentation de Jolt à la GDC 2022
mesure le prix d'un verrou partagé : 500 µs perdues par fil, contre 10 µs avec 32 verrous (PS5,
13 fils de travail ; étude `007-…` §5.1). **Banc** : `prep-physique-requetes`.

#### 3.8.4 Une requête de bout en bout

1. Le demandeur remplit un **lot** (`QueryBatch`), en colonnes : sortes, formes, origines `f64`,
   directions, distances, filtres, modes, capacité de résultats. Le lot est à capacité gardée,
   réutilisé de pas en pas (zéro allocation).
2. La porte découpe le lot par région : une requête dont le segment ou la boîte touche deux régions
   devient deux sous-requêtes, chacune en `f32` relative à sa région.
3. Le lot part en **tâches** de l'ordonnanceur, par groupes de requêtes contigus (taille de groupe
   réglée au banc), dans la bande du demandeur.
4. Chaque tâche parcourt l'instantané : phase large dans l'arbre unique de la région, depuis sa
   racine ; pré-filtre par mot et liste d'ignorance ; puis
   **phase fine** par les tests purs de forme du solveur (`SolverBackend`, §3.3), qui ne prennent ni
   verrou de corps ni état du monde (Jolt : les tests sur une forme sont des fonctions constantes sur
   une forme comptée en références, spec flux F point 10).
5. Post-filtre, puis **tri canonique** : par distance (bits du `f32`), puis `BodyKey`, puis sous-forme.
6. Les résultats s'écrivent dans la sortie du lot, en colonnes, et sont lus **dans la tâche** du
   demandeur ou par une file de fin. Aucune image de retard (PHY-F9).

#### 3.8.5 Deux moments de lecture

| Lecteur | Instantané lu | Budget | Pourquoi |
|---------|---------------|--------|----------|
| systèmes **prédits** du pas k (personnages, roues, sol de l'animation, poupées, jeu prédit) | l'instantané **du début du pas k** (publié à la fin de k − 1) | aucun : un nombre fixe de requêtes par entité, déclaré | le résultat doit être le même au rejeu ; il ne dépend jamais de la vitesse de la machine |
| systèmes et tâches **non prédits** (IA de décision, son, caméra, effets, commandes, éditeur) | le **dernier instantané publié** | `frame.family.physics_queries.budget_permille` | réactivité ; aucun effet sur l'état qui fait foi |
| caméra (T-JEU-14) | l'instantané du pas précédent, un lancer de forme par caméra et par pas | dans le budget non prédit | décision de l'étude du code de jeu |

Unreal offre trois contextes (copie jeu interpolée, données de simulation avec ou sans retour, spec
flux C point 5). Nous en gardons deux : un instantané nommé par sa version suffit, et il n'existe
aucune lecture des données internes du solveur depuis le jeu.

#### 3.8.6 Budget des requêtes non prédites

- Les requêtes non prédites forment la famille `physics_queries` de P1, non prédite, avec son budget
  `frame.family.physics_queries.budget_permille` (défaut : 100 ‰, le défaut commun des familles de P1,
  `frame.md` A20.197). Le régulateur de P1 le traduit en un quota de requêtes par pas, pondérées par
  sorte (un balayage compte plus qu'un rayon ; poids mesurés au banc). La physique ne déclare aucun
  budget à elle.
- Au-delà, une requête n'est **jamais jetée en silence** : elle passe au pas suivant, son résultat
  porte le drapeau `deferred`, et `physics.query.status` compte les reports. Un demandeur peut
  marquer une requête `must_run` : elle passe avant les autres et compte quand même.
- Les requêtes prédites ne sont pas dans ce budget : leur nombre est fixe et leur coût entre dans le
  budget de leur famille (`physics_characters`, `frame.md` §3.16 point 9).

#### 3.8.7 Ordre canonique, déterminisme

- Les résultats sont triés par une clé qui ne dépend ni du nombre de fils, ni de la forme de l'arbre,
  ni de l'histoire de l'arbre : la forme de l'arbre ne change que l'ordre de parcours, jamais le
  résultat trié. Un arbre reconstruit ou non donne donc les mêmes résultats.
- C'est la réponse à la leçon de Rapier (un état de l'arbre non sauvé a fait diverger deux clients au
  retour en arrière, issue Rapier #910, étude `004-…` §2.3) : l'index est **une donnée dérivée**, hors
  de la photo, et ses résultats ne dépendent pas de son état caché.
- Chez Jolt, l'ordre des requêtes de phase large et des résultats de phase fine n'est pas garanti
  (spec flux F point 11, PHY-F26) : le tri le rend canonique.
- Les tests de l'index (boîtes, rayons) passent par `t3dd_math`, sous l'option `deterministic` dans
  les modules qui prédisent (DEC-154). La phase fine est celle du solveur, déterministe sous l'option
  de DEC-298.

#### 3.8.8 Le repli : l'arbre du solveur

**Le repli est bloqué.** La phase large de Jolt tient un arbre par couche de phase large ; l'usage
conseillé sépare fixes et mobiles (spec flux F point 4). Lancer nos rayons dans ces arbres séparés, puis
garder le plus proche, réunit les éléments des revendications 16 et 18 de US 7,940,265. Le repli n'est
donc pas écrit avant l'échéance affichée du brevet (2028-06-18) ; `physics.index.backend_tree` n'a
qu'une valeur, `ours`, jusque-là. À l'échéance, le repli s'ouvre si `prep-physique-requetes` montre qu'il
égale l'index à nous à 1 et à N cœurs, à 0 %, 1 % et 100 % de corps actifs, avec 10⁵ fixes (DEC-334).

**À l'intérieur de Jolt**, la même règle vaut : le pont range **tous** les corps d'une région dans **une
seule** couche de phase large (§3.10.2). Jolt ne tient donc pas d'arbre fixe séparé d'un arbre mobile.
Le coût de ce choix (l'arbre de Jolt se reconstruit avec les fixes dedans) se mesure par
`prep-physique-moteurs` et `prep-physique-statique`. Le banc publie les trois colonnes : arbre du solveur, arbre à
nous, grille.

#### 3.8.9 Ce qui n'est pas ici : la grille de perception des foules

La perception des PNJ en foule cherche des voisins dans un rayon, en très grand nombre, avec des
tailles égales : une grille gagne là (étude `007-…` §5.1). Elle est le **module de perception de P6**
(DEC-334), bâti sur l'**index de cases unique du monde** (`ecs.md`, seconde passe, `monde.md`), cases
triées par clé, jamais une table de hachage standard. Elle passe par notre porte pour ses rayons de
vue. Ce design n'écrit aucune grille.

#### 3.8.10 Cas particuliers

- **Rayon sur une arête commune** (CL-17) : le mode « rayon épais » (sphère de petit rayon) est offert
  par requête ; la documentation le conseille pour les tirs de précision.
- **Faces arrière** : choix par requête, séparé pour les maillages et les formes convexes (Jolt sépare
  ces deux modes depuis 5.2.0, notes de version).
- **Départ en pénétration** (CL-15) : le résultat le dit par un drapeau ; le personnage rapide s'en sert
  pour sortir (§3.13).
- **Requête dans une cellule pas encore publiée** : le résultat dit `cell_pending` pour la zone ;
  aucune attente.
- **Personnages** : leur corps cinématique intérieur est une feuille de l'arbre mixte ; ils sont donc vus des
  requêtes et des capteurs (CL-22).

#### 3.8.11 Le contrat de chaque appelant

| Appelant | Classe | Moment | Requêtes par entité et par pas | Sortes | Ce qu'il fait du résultat |
|----------|--------|--------|--------------------------------|--------|---------------------------|
| personnage rapide (§3.13) | prédit | système 4, instantané k | au plus `physics.character.max_iterations` balayages, un recouvrement, une sonde de sol | `Sweep`, `Overlap`, `Ray` | déplace la capsule par plans |
| personnage simulé | prédit | après la sortie, instantané k + 1 au pas suivant | une sonde de sol | `Ray` épais | appui au sol, plate-forme |
| roue de véhicule (§3.15) | prédit | système de `vehicle`, instantané k | un balayage par roue et par sous-pas de véhicule | `Sweep` (sphère ou cylindre) | suspension, matériau du sol |
| sol de l'animation (animation `EX-46`) | prédit (classe A) ou cosmétique (classe B) selon l'usage | avant l'évaluation de l'animation | deux rayons épais par pied | `Ray` épais | hauteur, normale, matériau, « au sol » |
| poupée (§3.14) | prédit | système 5 | aucune : la poupée est dans le solveur | — | — |
| perception des PNJ (P6) | non prédit (décision d'autorité, à quota) | famille `npc_perceive` | selon le quota de P6 | `Ray`, `Sweep` | visibilité |
| son : occlusion (T-AUD-8) | non prédit, cosmétique | hors du pas, sur l'instantané publié | selon le budget de l'audio (P6) | `Ray` groupés | occlusion et diffraction |
| caméra (T-JEU-14) | non prédit | instantané du pas précédent | un lancer de forme | `Sweep` | recul de la caméra |
| tissu, cheveux (P6) | cosmétique | lit la liste des collisionneurs d'effets, pas la porte | — | — | collision d'effets (§3.17) |
| éditeur (picking, outil de requête) | non prédit, hôte éditeur | à la demande | une | `Ray` | sélection |
| commande `physics.query.run` | non prédit | à la frontière | une | toutes | résultat structuré |

#### 3.8.12 Coût et mémoire de l'index

| Élément | Taille | Combien | Remarque |
|---------|-------:|---------|----------|
| feuille | 64 o | une par forme indexée (un corps composé peut indexer son seul englobant, au choix du banc) | deux colonnes de 32 o pour le parcours et la phase fine |
| nœud binaire | 32 o (deux boîtes `f32` compactes, deux indices) | feuilles − 1 | ou 4 enfants : 112 o pour 4 boîtes et 4 indices, feuilles / 3 |
| suite de Morton cuite d'une cellule | 64 o par feuille fixe | une par cellule | lue à l'entrée de la cellule, puis rendue |
| arbre mixte | feuilles + nœuds de tous les corps indexés de la région | un par région | en pages ; seules les pages touchées ont une nouvelle version |
| pages de versions | taille d'une page × pages touchées par pas | au plus `physics.query.snapshots_kept` pas | zéro au repos |
| bail | 8 o | un par emplacement | compteur atomique aligné sur la ligne de cache |

Exemple de la règle, sur 10⁵ corps fixes et 10⁴ corps mobiles, nœuds binaires : arbre mixte
≈ 1,1·10⁵ × (64 + 32) o ≈ 10,6 Mo ; versions de pages : au plus les pages sur les chemins des corps qui
sortent de leur boîte élargie, sur trois pas. Ces chiffres sont un calcul de taille, pas une mesure.

#### 3.8.13 Ce que le banc décide, et la règle de chaque choix

| Choix | Candidats | Règle |
|-------|-----------|-------|
| largeur des nœuds | 2, 4 | la plus rapide au-delà du bruit, à 1 et à N cœurs ; à égalité, 2 (moins de mémoire) |
| construction de l'arbre mixte (entrée de cellule, fond) | SAH « binned », PLOC | durée de construction à qualité de parcours égale |
| taille d'une page de l'arbre | 4 à 64 Kio | octets copiés par pas sur une scène de 10⁴ corps actifs |
| reconstruction de l'arbre mixte | `rebuild_cost_ratio` de 1,1 à 2 | coût moyen par pas sur une scène de 10⁴ corps qui bougent |
| taille des groupes de requêtes | 16 à 1 024 requêtes par tâche | débit à N cœurs sans perte à 1 cœur |
| poids des sortes dans le budget | rayon, balayage, recouvrement | durée moyenne mesurée de chaque sorte |
| index à nous ou arbre du solveur | les deux | DEC-334 : le nôtre par défaut ; le solveur seulement s'il l'égale partout |
| feuille d'un corps composé | englobant, ou une feuille par sous-forme | débit de requêtes sur la scène « grand monde figé » |

#### 3.8.14 Ce que la porte rend quand une requête ne peut pas être servie

| Cas | Réponse | Code ou drapeau |
|-----|---------|-----------------|
| physique coupée (`module.disable physics` ou `system.disable physics.solve`, P1) | aucun résultat, erreur dite | `physics.disabled` |
| entrée non finie (NaN, infini) ou direction nulle | requête refusée avant tout parcours | `physics.query_invalid` |
| forme de requête inconnue ou non cuite | requête refusée | `physics.uncooked_shape` |
| plus de résultats que la capacité du lot | résultats tronqués dans l'ordre canonique, drapeau posé | `truncated` |
| zone dans une cellule pas encore publiée | résultats des zones publiées, drapeau posé | `cell_pending` |
| budget non prédit dépassé | reportée au pas suivant | `deferred` |
| région inconnue (position hors de toute région) | aucun résultat, ce n'est pas une erreur : la zone est vide de physique | `outside_regions` |
| instantané demandé trop ancien | le plus ancien gardé, drapeau posé | `stale_snapshot` |

#### 3.8.15 Lire le passé : ce que la porte offre au réseau

La compensation de latence d'un serveur (valider un tir dans l'état que voyait le tireur) est à P9
(`ecs.md` §3.17 : une vue en lecture « à l'instant T »). La porte l'aide sans second historique :
- elle accepte, pour une requête, un **numéro d'instantané** encore gardé dans l'anneau
  (`physics.query.snapshots_kept` pas en arrière) ;
- au-delà, P9 reconstruit les feuilles mobiles de l'instant T depuis la vue de l'ECS, et la porte
  bâtit un **arbre mixte temporaire** sur toutes les feuilles de la zone à l'instant T (fixes et mobiles
  ensemble, comme l'index), et le parcourt avec les mêmes tests et le même tri.
Ce second chemin est écrit par le lot de P9 qui en a besoin, sur l'API publique de
`t3dd_physics_query` (`QueryGate::run_on_leaves`, §4).

#### 3.8.16 Ce que la porte ne fait jamais

- Elle ne lit jamais l'état interne du solveur : seulement les formes, par leurs tests purs.
- Elle ne prend jamais de verrou, n'attend jamais un autre fil, n'alloue jamais dans un lot réutilisé.
- Elle ne garde aucun état entre deux requêtes, hors des capacités de ses lots.
- Elle ne rend jamais un résultat dans un ordre qui dépend du nombre de fils.

#### 3.8.17 Mesures et tests

| Mesure ou test | Ce qu'il montre | Seuil |
|----------------|-----------------|-------|
| `prep-physique-requetes` | rayons et balayages par ms, 1 à N cœurs ; 0 %, 1 %, 100 % de corps actifs ; 10⁵ fixes ; trois colonnes (solveur, à nous, grille) | l'index à nous reste le défaut s'il n'est battu nulle part au-delà du bruit (DEC-103) |
| `query_order_same_any_threads` | même suite triée à 1, 2, 8 et 64 participants | identique au bit près |
| `query_hash_same_on_x86_and_arm` | même suite triée sur deux architectures, option de déterminisme | identique |
| `query_reads_take_no_lock` | aucune primitive de verrou sur le chemin d'une requête | revue et sonde |
| `query_batch_allocates_nothing` | aucun allocation dans un lot réutilisé | C-2 |
| `query_batch_same_step` | le résultat est lu dans la tâche, au pas de la demande | — |
| `index_publishes_nothing_at_rest` | aucune publication sans corps actif ni cellule changée | — |
| `sleeping_world_touches_no_page` | un monde endormi ne crée aucune version de page | zéro |
| `mixed_tree_has_no_fixed_only_build` | aucune construction ne part des seules feuilles fixes ; une feuille mobile peut se loger sous un nœud qui couvre des fixes | test de forme |
| `publication_never_waits_readers` | un lecteur lent ne retarde pas la publication | — |
| `index_rebuild_same_results` | un arbre reconstruit rend les mêmes résultats triés | identique |
| `query_across_regions_merged` | une requête à cheval sur deux régions rend la même suite qu'une région unique de même contenu | identique à 0,5 mm près (précision des régions) |
| `deferred_query_never_dropped` | un dépassement du budget reporte, ne jette pas | compte exact |
| `thick_ray_hits_shared_edge` | un rayon épais touche l'arête commune de deux triangles qu'un rayon fin peut manquer | touche |
| `ignore_list_respected` | un corps de la liste d'ignorance n'est jamais rendu | aucun |
| `post_filter_is_pure` | le post-filtre ne reçoit aucun accès au monde (contrôle à la compilation) | refus de compilation |
| `cell_publish_is_atomic` | une cellule entrante apparaît en entier ou pas du tout pour une requête | jamais à moitié |
| `invalid_query_refused` | une entrée non finie est refusée avant parcours | `physics.query_invalid` |
| `past_snapshot_query` | une requête sur un instantané gardé rend l'état de ce pas | identique à la requête faite à ce pas |
| `character_queries_fixed_count` | le nombre de requêtes d'un personnage ne dépend pas de la machine | constant |

**Unreal fait** une requête synchrone sous verrou, ou une trace asynchrone livrée à l'image suivante
et seulement depuis le fil du jeu (PHY-F5, PHY-F9). **Nous faisons** des lots parallèles, de tout fil,
résultat dans la tâche, sans verrou. **Gain attendu** : débit multiplié par le nombre de cœurs ;
latence d'une image retirée. **Banc** : `prep-physique-requetes`, puis `bench/physique-requetes` en P5.
