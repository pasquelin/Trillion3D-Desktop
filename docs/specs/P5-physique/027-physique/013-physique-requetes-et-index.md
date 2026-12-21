# physique — 3.8 Les requêtes : une porte à nous, l'index de Jolt dans la bibliothèque
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.8 Les requêtes et l'index

Décision du mainteneur : index à nous à deux niveaux, instantané lu sans verrou ; l'arbre du solveur en
repli si le banc le montre aussi bon (DEC-334). Requêtes des personnages en lots parallèles (DEC-330).
Demande du mainteneur du 2026-12-18 : ne pas payer deux index.

**Ce que ce design garde de DEC-334, et ce qu'il quitte.** Il garde l'esprit : coût nul au repos,
aucune attente d'un demandeur, ordre canonique, résultat lu dans la tâche, requêtes prédites au même
état au rejeu. Il quitte la lettre « un index à nous » : la bibliothèque tient déjà l'arbre de Jolt
pour la simulation (§3.1.1), et un second arbre coûterait sa mémoire et sa mise à jour à chaque pas.
**Aucun index à nous.** Les requêtes passent par la bibliothèque (`jolt_cast`, `jolt_overlap`), entre
deux pas. Le repli de DEC-334 devient la voie unique ; l'écart est écrit au §13.1 (partie 018).

#### 3.8.1 Une seule porte

Toute requête de scène passe par **une seule porte**, `QueryGate`, de `t3dd_physics_query`
(T-PHY-10). Ses appelants : personnages, sol de l'animation, poupées, perception des PNJ, caméra, son
(occlusion, T-AUD-8), tissu, code de jeu, commandes et éditeur. Aucun ne voit la bibliothèque.

| Sorte (`QueryKind`) | Ce qu'elle cherche | Dans la bibliothèque |
|---------------------|--------------------|----------------------|
| `Ray` | premier contact, tous les contacts, ou un seul quelconque le long d'un segment | `jolt_cast` (sorte rayon) ; « tous » : demande D-4 |
| `Sweep` | balayage d'une forme d'un point à un autre (sphère, capsule, boîte) | `jolt_cast` (sorte forme) |
| `Overlap` | corps qui recouvrent une forme posée | `jolt_overlap`, un à la fois aujourd'hui ; par lots : D-4 |
| `Point` | corps qui contiennent un point | D-4 (`CollidePoint` de Jolt) |
| `Bounds` | corps dont la boîte recouvre une boîte (phase large seule) | D-4 (`CollideAABox` de la phase large) |

| Mode (`QueryMode`) | Résultat |
|--------------------|----------|
| `Closest` | le premier contact (plus petite distance), un seul |
| `All { max }` | tous les contacts, triés, au plus `max` |
| `Any` | oui ou non, et le premier corps trouvé dans l'ordre canonique |

**Le filtre d'une requête** est celui de la bibliothèque (le module des filtres) : soit un canal et ses
réponses (`Stop`, `Sense`, `Ignore` : nos `block`, `report`, `ignore`), soit des **canaux cherchés**
(`CAST_STOP_SOUGHT`, un masque de 64 bits). S'y ajoutent un corps ignoré, ou un **ensemble
d'ignorance** (`jolt_ignore_set`, trié). Le pont traduit le profil de la requête (§3.10.1) en ces mots.
Le **post-filtre** est un prédicat Rust pur sur le résultat (`fn(&Hit) -> Keep`), sans accès au monde ;
il remplace les rappels de filtre d'Unreal (spec flux C).

**Le résultat** (`Hit`), en colonnes : `BodyKey`, entité, sous-forme, point (position `f64`), normale,
fraction, drapeaux. La bibliothèque rend aujourd'hui le corps, la fraction, le point et la normale
(`HIT_WORDS` = 8) ; la sous-forme, le matériau et le drapeau « départ en pénétration » (CL-15) sont
la demande D-4.

#### 3.8.2 L'index : la phase large de Jolt, en une seule couche

**Ce qui existe.** La phase large de Jolt est un **arbre quaternaire de boîtes** (`QuadTree`), sans
plans de coupe, sans verrou pour lire, élargi en place quand un corps bouge et reconstruit en fond ;
une partie de l'arbre qui n'a pas changé est traitée comme un seul corps pendant la reconstruction
(l'arbre quaternaire de la phase large de Jolt, lignes 17-19 et 133). Un monde au repos ne
change aucun nœud. C'est ce que DEC-334 voulait de l'index à nous.

**Ce qui pose problème : deux couches.** La bibliothèque range les corps dans **deux couches de phase
large**, fixe et mobile (le module du monde, `BroadPhaseLayers`, `BP_STATIC`, `BP_MOVING`). Jolt tient un
arbre par couche. Un lancer de rayon parcourt les couches l'une après l'autre avec le même collecteur,
qui garde le plus proche (`BroadPhaseQuadTree::CastRay`, la phase large de Jolt, lignes 420-441).

**Analyse élément par élément contre US 7,940,265** (IBM, actif jusqu'au 2028-06-18 ; revendications
indépendantes 1, 7, 12, 16 et 18, lues sur Google Patents le 2026-12-18, §8 de la tête ; le site était
indisponible lors de cette relecture, l'analyse repose sur la lecture consignée). Ce n'est pas un avis
juridique.

| Élément des revendications | Rev. | Deux couches (la bibliothèque aujourd'hui) | Une seule couche (demande D-3) |
|----------------------------|------|:---:|:---:|
| un index spatial statique, bâti à partir des objets statiques | 1, 7, 12, 16, 18 | **oui** : l'arbre de `BP_STATIC` ne tient que des corps fixes | non : l'arbre tient tous les corps ; aucune construction ne part des seuls fixes |
| un index dynamique séparé de l'index statique | 1, 7, 12, 16, 18 | **oui** : l'arbre de `BP_MOVING` | non : un seul arbre ; un corps mobile s'insère sous n'importe quel nœud |
| plans de coupe parallèles à un axe | 1, 7 | non : boîtes | non : boîtes |
| descendre l'index dynamique jusqu'à une feuille, puis l'index statique | 1, 7, 12, 16, 18 | **oui** : un arbre puis l'autre (lignes 430-440) | non : une seule descente |
| si un primitif est touché dans les deux index, garder le premier | 1, 7, 12, 16, 18 | **oui** : le collecteur commun garde le plus proche | non : un seul index, une seule suite |
| mémoire tenant un index statique et un index dynamique | 12 | **oui** | non |

**Conclusion.** Avec deux couches, la phase large de la bibliothèque réunit tous les éléments des
revendications 16 et 18 (celles sans plans de coupe) ; DEC-332 interdit d'employer cette forme. Avec
**une seule couche**, les éléments « index statique », « index dynamique séparé », « deux descentes » et
« garder le premier des deux » manquent : même voie que l'arbre unique de Box2D 2.4 (§8 de la tête).
Contre US 8,004,518 (actif jusqu'au 2028-08-26) : aucune boîte mobile n'est tracée dans un index fixe,
aucune branche ne part d'une feuille fixe vers un autre index.

**Demande D-3** (partie 018, §13.3) : la bibliothèque passe à **une couche de phase large** ;
`ObjectVsBroadPhase` et la table de paires gardent la règle « deux corps fixes ne se rencontrent
jamais » (`layersCollide`, le module des filtres), qui ne dépend pas des couches. Cette demande vaut aussi
pour le module web, qui emploie la même forme. Elle change l'ordre des paires de la phase large, donc
peut-être les résultats du web : règle 1 de l'`AGENTS.md` de la bibliothèque. DEC-362 l'accepte : une
seule couche partout, changement de résultats mesuré. Jusqu'à D-3 servie, le lot du pont ne fusionne pas.

**Le coût d'une couche.** Les fixes entrent dans l'arbre que Jolt reconstruit en fond ; la
réutilisation des parties inchangées borne ce coût. `prep-physique-statique` mesure une et deux couches
sur 10⁵, 10⁶ et 2·10⁶ fixes ; le chiffre est publié, il ne change pas la décision (brevet).

#### 3.8.3 Deux fenêtres de lecture, sans instantané à nous

La bibliothèque répond **entre deux pas** (le module des formes restaurées et des lancers, « asked between steps »). Le moteur ouvre
donc des **fenêtres** dans le graphe du pas :

| Fenêtre | Où dans le pas | Qui y lit | État lu |
|---------|----------------|-----------|---------|
| W1 | après `physics.intake` du pas k, avant `physics.solve` | systèmes **prédits** du pas k (personnages, sol de l'animation, jeu prédit) | début du pas k : fin de k − 1, plus les entrées datées de k |
| W2 | après `physics.collect` du pas k | systèmes **non prédits** (IA de décision, son, caméra, effets, commandes, éditeur) et balayage des capteurs | fin du pas k |

- Une requête non prédite posée pendant `jolt_step` attend W2 du même pas : au plus un pas de retard,
  jamais un verrou, jamais une attente d'un fil. Un demandeur garde sa tâche ; la porte lui rend le
  résultat par une file de fin.
- Aucun instantané à nous, aucun anneau, aucun bail : la bibliothèque est l'unique état. Le verrou
  partagé interne de Jolt (`mQueryLocks`, contre la suppression de nœuds de `FrameSync`) n'est jamais
  disputé, puisque aucun pas ne tourne pendant une fenêtre.
- **Gain contre Unreal**, qui recopie la partie dynamique de son arbre à chaque cycle, même au repos,
  puis prend un verrou par requête (PHY-F5, PHY-F7) : aucune copie, aucun verrou côté jeu. **Coût**
  contre l'index à nous : une requête non prédite lit l'état au plus un pas plus tard. `prep-physique-requetes`
  le mesure (latence et débit).

#### 3.8.4 Une requête de bout en bout

1. Le demandeur remplit un **lot** (`QueryBatch`), en colonnes : sortes, formes, origines `f64`,
   directions, distances, filtres, modes, capacité de résultats. Le lot est à capacité gardée,
   réutilisé de pas en pas (zéro allocation).
2. La porte découpe le lot par région : une requête qui touche deux régions devient deux
   sous-requêtes, chacune en `f32` relative à sa région (sa bibliothèque, D-1).
3. Dans sa fenêtre, la porte écrit le lot dans le tampon de la bibliothèque (`jolt_cast_buffer`) et
   l'envoie en un appel. Aujourd'hui `jolt_cast` répond en série ; demande D-4 : il répond en tâches de
   notre ordonnanceur (D-2), réponses rangées dans l'ordre des requêtes.
4. Post-filtre, puis **tri canonique** en Rust : par fraction (bits du `f32`), puis `BodyKey`, puis
   sous-forme. Un tri n'est pas un double : la bibliothèque rend un plus proche ou une suite par corps
   (le module des recouvrements trie déjà par identifiant moteur et sous-forme).
5. Les résultats s'écrivent dans la sortie du lot, en colonnes, lus dans la tâche du demandeur.

#### 3.8.5 Deux moments de lecture

| Lecteur | Fenêtre | Budget | Pourquoi |
|---------|---------|--------|----------|
| systèmes **prédits** du pas k (personnages, sol de l'animation, jeu prédit) | W1 du pas k | aucun : un nombre fixe de requêtes par entité, déclaré | le résultat doit être le même au rejeu ; il ne dépend jamais de la vitesse de la machine |
| systèmes et tâches **non prédits** (IA de décision, son, caméra, effets, commandes, éditeur) | W2 du pas où la requête arrive | `frame.family.physics_queries.budget_permille` | réactivité ; aucun effet sur l'état qui fait foi |
| caméra (T-JEU-14) | W2, un lancer de forme par caméra et par pas | dans le budget non prédit | décision de l'étude du code de jeu |

#### 3.8.6 Budget des requêtes non prédites

- Les requêtes non prédites forment la famille `physics_queries` de P1, non prédite, avec son budget
  `frame.family.physics_queries.budget_permille` (défaut : 100 ‰, le défaut commun des familles de P1,
  `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` A20.197). Le régulateur de P1 le traduit en un quota de requêtes par pas, pondérées par
  sorte (un balayage compte plus qu'un rayon ; poids mesurés au banc). La physique ne déclare aucun
  budget à elle.
- Au-delà, une requête n'est **jamais jetée en silence** : elle passe au pas suivant, son résultat
  porte le drapeau `deferred`, et `physics.query.status` compte les reports. Un demandeur peut
  marquer une requête `must_run` : elle passe avant les autres et compte quand même.
- Les requêtes prédites ne sont pas dans ce budget : leur nombre est fixe et leur coût entre dans le
  budget de leur famille (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9).

#### 3.8.7 Ordre canonique, déterminisme

- Les résultats sont triés par une clé qui ne dépend ni du nombre de fils, ni de la forme de l'arbre
  de Jolt : la forme de l'arbre ne change que l'ordre de parcours, jamais le résultat trié.
- C'est la réponse à la leçon de Rapier (un état de l'arbre non sauvé a fait diverger deux clients au
  retour en arrière, issue Rapier #910, étude `004-…` §2.3) : le résultat trié ne dépend pas de l'état
  caché de l'arbre. Un « plus proche » à égalité de fraction suit le plus petit `BodyKey` : demande D-4
  (le collecteur de Jolt garde le premier trouvé).
- La phase fine est celle de Jolt, déterministe sous l'option de DEC-298 (demande D-6).

#### 3.8.8 Ce qui n'est pas ici : la grille de perception des foules

La perception des PNJ en foule cherche des voisins dans un rayon, en très grand nombre, avec des
tailles égales : une grille gagne là (étude `007-…` §5.1). Elle est le **module de perception de P6**
(DEC-334), bâti sur l'**index de cases unique du monde** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, seconde passe, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`), cases
triées par clé, jamais une table de hachage standard. Elle passe par notre porte pour ses rayons de
vue. Ce design n'écrit aucune grille.

#### 3.8.9 Cas particuliers

- **Rayon sur une arête commune** (CL-17) : la sorte `Sweep` d'une petite sphère (« rayon épais ») ; la
  documentation de Jolt la conseille pour les tirs de précision.
- **Faces arrière** : la bibliothèque passe par les deux faces d'un maillage et d'un champ de hauteur
  (`castRayPastHoles`, le module du terrain) ; un choix par requête est la demande D-4.
- **Trous du terrain** : jamais touchés par un rayon, un balayage, une roue ou le personnage (le module du terrain).
- **Personnages** : leur capsule intérieure cinématique est un corps de la bibliothèque
  (le module du personnage) ; ils sont vus des requêtes et des capteurs (CL-22).

#### 3.8.10 Le contrat de chaque appelant

| Appelant | Classe | Fenêtre | Requêtes par entité et par pas | Ce qu'il fait du résultat |
|----------|--------|---------|--------------------------------|---------------------------|
| personnage rapide (§3.13) | prédit | aucune : ses contacts sont résolus dans `jolt_step` par la bibliothèque | 0 par la porte | — |
| personnage simulé | prédit | W1 | une sonde de sol (`Sweep` d'une sphère) | appui au sol, plate-forme |
| roue de véhicule (§3.15) | prédit | aucune : dans `jolt_step` (contrainte de véhicule de Jolt) | 0 par la porte | — |
| sol de l'animation (animation `EX-46`) | prédit (classe A) ou cosmétique (classe B) | W1 ou W2 | deux rayons épais par pied | hauteur, normale, « au sol » |
| poupée (§3.14) | prédit | aucune : dans `jolt_step` | 0 | — |
| perception des PNJ (P6) | non prédit, à quota | W2 | selon le quota de P6 | visibilité |
| son : occlusion (T-AUD-8) | cosmétique | W2 | selon le budget de l'audio (P6) | occlusion |
| caméra (T-JEU-14) | non prédit | W2 | un lancer de forme | recul de la caméra |
| tissu, cheveux (P6) | cosmétique | lit la liste des collisionneurs d'effets | — | collision d'effets (§3.17) |
| éditeur, commande `physics.query.run` | non prédit | W2 | une | sélection, résultat structuré |

#### 3.8.11 Ce que la porte rend quand une requête ne peut pas être servie

| Cas | Réponse | Code ou drapeau |
|-----|---------|-----------------|
| physique coupée (`module.disable physics` ou `system.disable physics.solve`, P1) | aucun résultat, erreur dite | `physics.disabled` |
| entrée non finie (NaN, infini) ou direction nulle | requête refusée avant l'appel | `physics.query_invalid` |
| forme de requête que la bibliothèque refuse (sorte inconnue, `kind` hors de 1 à 3) | requête refusée | `physics.uncooked_shape` |
| plus de résultats que la capacité du lot | résultats tronqués dans l'ordre canonique, drapeau posé | `truncated` |
| budget non prédit dépassé | reportée au pas suivant | `deferred` |
| position hors de toute région | aucun résultat : la zone est vide de physique | `outside_regions` |
| pas passé hors de la fenêtre de P9 | refusée, dite | `physics.query_too_old` |

#### 3.8.12 Lire le passé : ce que la porte offre au réseau

La compensation de latence d'un serveur (P9, `028-…/014-…` §3.28) lit l'état que voyait le tireur, sans
rembobiner le monde. Sans index à nous, la porte offre `QueryGate::run_at_step(k)` :
1. **candidats** : une requête `Bounds` sur la bibliothèque, autour du segment, élargie de la plus
   grande distance qu'un corps a pu parcourir depuis k (vitesse maximale déclarée × durée) ;
2. **poses au pas k** : lues par la vue « au pas k » du monde (DEC-345), pour ces seuls candidats ;
3. **test fin** : la bibliothèque teste la forme de la requête contre chaque candidat **à la pose
   donnée** (demande D-4 : requête contre une liste de corps et de poses, sans toucher au monde) ;
4. tri canonique, comme toute requête.
Aucun second historique, aucun arbre temporaire. Ce chemin remplace `snapshots_kept` et
`run_on_leaves` que le réseau citait : demande au design `028-reseau` au §13.3 de la partie 018.

#### 3.8.13 Ce que la porte ne fait jamais

- Elle n'appelle jamais la bibliothèque pendant `jolt_step`.
- Elle ne prend jamais de verrou, n'attend jamais un autre fil, n'alloue jamais dans un lot réutilisé.
- Elle ne garde aucun état entre deux requêtes, hors des capacités de ses lots.
- Elle ne rend jamais un résultat dans un ordre qui dépend du nombre de fils.

#### 3.8.14 Mesures et tests

| Mesure ou test | Ce qu'il montre | Seuil |
|----------------|-----------------|-------|
| `prep-physique-requetes` | rayons et balayages par ms, 1 à N cœurs ; 0 %, 1 %, 100 % de corps actifs ; 10⁵ fixes ; une couche contre deux ; latence d'une requête non prédite | publié |
| `query_order_same_any_threads` | même suite triée à 1, 2, 8 et 64 participants | identique au bit près |
| `query_hash_same_on_x86_and_arm` | même suite triée sur deux architectures, option de déterminisme | identique |
| `query_never_during_step` | aucun appel de requête de la bibliothèque pendant `jolt_step` (sonde du pont) | zéro |
| `one_broad_phase_layer` | la bibliothèque liée n'a qu'une couche de phase large (`GetNumBroadPhaseLayers` = 1) | refus de démarrer sinon |
| `query_batch_allocates_nothing` | aucune allocation Rust dans un lot réutilisé | C-2 |
| `predicted_query_same_at_replay` | une requête prédite de W1 rend le même résultat au rejeu | identique |
| `query_across_regions_merged` | une requête à cheval sur deux régions rend la même suite qu'une région unique de même contenu | identique à 0,5 mm près |
| `deferred_query_never_dropped` | un dépassement du budget reporte, ne jette pas | compte exact |
| `thick_ray_hits_shared_edge` | un rayon épais touche l'arête commune de deux triangles | touche |
| `ignore_list_respected` | un corps de l'ensemble d'ignorance n'est jamais rendu | aucun |
| `post_filter_is_pure` | le post-filtre ne reçoit aucun accès au monde (contrôle à la compilation) | refus de compilation |
| `invalid_query_refused` | une entrée non finie est refusée avant l'appel | `physics.query_invalid` |
| `past_step_query` | `run_at_step(k)` rend le résultat d'une requête faite au pas k | identique |

**Unreal fait** une requête synchrone sous verrou, ou une trace asynchrone livrée à l'image suivante,
seulement depuis le fil du jeu (PHY-F5, PHY-F9). **Nous faisons** des lots dans deux fenêtres, de tout
fil, sans verrou côté jeu, avec un seul index. **Gain attendu** : débit multiplié par le nombre de
cœurs (D-4), aucune mémoire d'un second index. **Banc** : `prep-physique-requetes`.
