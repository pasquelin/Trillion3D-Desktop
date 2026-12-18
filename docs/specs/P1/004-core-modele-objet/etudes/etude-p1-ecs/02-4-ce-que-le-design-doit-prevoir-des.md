# Étude — les données du monde (ECS) : l'état de l'art face au design `ecs.md` — partie 2/2
Index : [etude-p1-ecs.md](../etude-p1-ecs.md)

## 4. Ce que le design doit prévoir dès maintenant, lot par lot

Note : le plan n'a pas de lot `ecs-L0` ; la crate naît dans `core-L0` et `ecs-L3` (coquilles) [source :
`docs/specs/P1/00-tableaux-des-lots.md` §1.4]. Les lots sont donc `ecs-L1` à `ecs-L11`. Pour chaque lot : ce qu'il fait, ce que
l'état de l'art ferait mieux, le changement proposé, sa preuve. « Déjà au niveau » quand rien ne manque.

### ecs-L1 — réflexion (`t3dd_reflect`)

- **Ce que le lot fait.** Descriptions statiques de types, lecteur à événements, écrivain, adaptateurs `serde` [source : design §3.14].
- **Ce que l'état de l'art ferait mieux.** Rien aujourd'hui (2.8) : la nôtre est la plus rapide à compiler et la seule à porter les versions
  de type et la réplication. Un seul risque : être collée à la macro.
- **Changement proposé (R10).** Écrire au design que `TypeDesc` est un **contrat de données** (versions, forme, genres) dont
  la source peut être la macro, **ou plus tard** la réflexion du compilateur ; interdire que `ReflectReader` ou l'écrivain lisent autre chose que `TypeDesc`.
- **Preuve.** Test : un `TypeDesc` écrit à la main (sans dérivation) passe les tests du lecteur et de l'écrivain ; bancs `bench/reflect` et `bench/macros-expansion`
  [source : design §12]. Suivi de l'objectif de projet de Rust (2.8) à chaque fin de chantier [source : page des objectifs].

### ecs-L2 — `#[derive(Reflect)]`

- **Ce que le lot fait.** La dérivation (syn 3, quote, proc-macro2).
- **État de l'art.** `syn` 3 est déjà dans l'arbre par `serde_derive` [source : design §10 ; versions lues sur le registre le 2026-11-17, non relues].
  **Déjà au niveau.**
- **Changement proposé.** Aucun. Garder le budget de 11,1 ms par type (celui de `serde`, banc, machine chargée) et le refaire sur machine
  au repos avant de l'écrire comme seuil.
- **Preuve.** `bench/macros-expansion`.

### ecs-L3 — monde, entités, stockage, identités, empreintes

- **Ce que le lot fait.** Table des entités, entités en attente, archétypes, magasins par type, magasin par clé, commutateurs, colonnes
  détachées, empreintes, `WorldCells`, manifeste complet [source : design §14, L3].
- **Ce que l'état de l'art ferait mieux.**
  1. La lecture par handle : `hecs` ne fait que deux niveaux d'accès là où le témoin en fait plus (2,37 fois à 1 000 000, [source : design §12 ;
     témoin du banc, M2 Max, pas au repos]). Piste (R9) : une « vue préparée » par requête (table archétype → bloc, résolue une
     fois par exécution) ; mettre dans l'entrée de la table des entités, **à la place de** `archetype`, un index d'archétype dense
     et rendre la table archétype → colonne contiguë par type ; c'est ce que le second tour prévoit déjà [source : design §12, « second tour »].
  2. Les relations (R2) : prévoir dès L3 le magasin « par clé » qui porte l'index inverse et un genre de réflexion `relation`
     (comme `entity_ref`), pour que L5 et L7 n'aient pas à rouvrir le registre.
  3. Les entités entre mondes (R8) : dire que `CreationBatch` et les colonnes détachées sont aussi la forme de **sortie** d'un
     monde (extraction).
- **Changement proposé.** (a) R9 ; (b) un genre `relation` dans `TypeDesc` ; (c) `World::extract` en plus de `apply_creation_batch`.
- **Preuve.** Second tour de `prep-ecs` (lecture par handle, A3) ; test `extract_apply_roundtrip` (deux mondes, mêmes empreintes) ;
  banc `bench/ecs-structure` (extraction de 10⁵ entités).

### ecs-L4 — changements et requêtes

- **Ce que le lot fait.** Versions à quatre niveaux, tranches suivies, rebasage, activations, `written_in`, journal, requêtes à
  correspondance incrémentale [source : design §14, L4].
- **Ce que l'état de l'art ferait mieux.**
  1. **R1 — contention.** La version de type est « écrite par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur
     d'emprunt » (§3.6). Avec 96 ou 192 fils qui écrivent la même ligne, chaque écriture invalide la ligne chez tous les autres. Toutes les
     tâches d'un même nœud écrivent **la même valeur** (le rang du nœud) : on peut lire d'abord, et écrire seulement si la valeur diffère —
     une seule invalidation par nœud et par type au lieu d'une par tâche [inférence, fondée sur le fait que les écritures sont identiques ;
     la contention sur beaucoup de cœurs est un phénomène connu, non mesuré ici].
  2. **R4 — groupement.** Requête avec `group_by(clé)` : les tables sont rangées par numéro de groupe, l'itération peut viser un seul groupe
     (source : Flecs, 2.3). Sert la propagation par niveaux (§3.12), les cellules (P6), les classes de détail.
  3. Marque par colonne : Bevy 0.20 en fait une option par composant parce qu'elle coûte à l'écriture ; notre type, colonne, bloc, ligne
     est déjà plus fin, avec le niveau « type » qui évite de lire les colonnes. **Déjà au niveau.**
- **Changement proposé.** R1 (lecture avant écriture sur la version de type) ; R4 (`group_by`).
- **Preuve.** B1 (contention) et B4 (groupes) de la partie 7 ; `written_in_allocates_nothing` et les tests de marquage existants restent.

### ecs-L5 — différé, `CreationBatch`, ressources, événements, commandes envoyées, aléa

- **Ce que le lot fait.** Voies par participant, clé par rang de bloc, entités en attente, trois nœuds d'application, `ReduceInOrder`,
  `WorldSeed` et `Random` [source : design §14, L5].
- **Ce que l'état de l'art ferait mieux.**
  1. **R3 — masse.** Unity : requête au niveau du bloc ; Bevy 0.20 : `despawn_all` (1,3 à 1,7 fois sur Ryzen 9 9950X3D) (2.5).
     Ajouter : `destroy_matching(query)`, `add_tag_matching`, `remove_matching`, et `spawn_n_from(template, n)`. Destruction d'un
     archétype entier : rendre les blocs sans échange par ligne ; ajout ou retrait d'un composant **de taille zéro** (marqueur) :
     déplacer des blocs entiers, sans copier, quand les colonnes sont les mêmes (inférence : la taille d'un bloc dépend de l'archétype
     dans notre design, donc le déplacement de blocs ne marche que pour les marqueurs et les destructions).
  2. **R2 — nettoyage.** L'application d'une destruction doit appliquer la règle de nettoyage de chaque relation qui vise l'entité,
     **dans l'ordre fixé** (par clé), au même point d'application, sans rappel au milieu.
  3. **R8 — déplacement entre mondes.**
  4. **R6 — mathématiques de l'aléa et des sommes.** `Random` est une fonction à compteur : indépendante de l'architecture si elle
     n'emploie que des entiers (à vérifier dans `t3dd_math`, §3.8 de `core.md`).
- **Changement proposé.** R2, R3, R8 ajoutés à la liste des contenus ; un test `bulk_matches_per_entity` (même empreinte par masse et
  par entité).
- **Preuve.** `same_world_any_machine` étendu aux opérations en masse et aux relations ; B2 et B7 de la partie 7.

### ecs-L6 — systèmes, accès, nœuds, macros

- **Ce que le lot fait.** `SystemDecl`, accès, `conflicts`, nœuds, macros, attributs `predicted` [source : design §14, L6].
- **Ce que l'état de l'art ferait mieux.**
  1. **R1 — emprunt par nœud.** Le design a déjà prévu la variante « la prise du magasin passe au nœud, une fois par exécution » (Q-ECS10,
     DEC-130). Sur beaucoup de cœurs, c'est la bonne : chaque tâche qui prend l'emprunt partagé fait une écriture atomique sur la
     même ligne [inférence]. Je recommande de l'écrire comme **défaut** et de garder la forme actuelle comme repli mesuré.
  2. **Ordre faible.** Bevy 0.20 offre `before_weak`/`after_weak` : l'ordre ne vaut que si les deux systèmes ont des accès en conflit
     [source : bevy.org/news/bevy-0-20]. Notre ordonnanceur ordonne déjà selon les conflits ; ajouter un `order` « faible » évite de
     sérialiser sans raison deux systèmes indépendants que l'auteur a ordonnés « pour être sûr ».
  3. Mélange aléatoire de l'ordre : **déjà présent** (`tasks.test.shuffle_seed`) [source : design §8].
- **Changement proposé.** R1 (prise au nœud par défaut) ; `order = weak` en option.
- **Preuve.** B1 ; test `weak_order_keeps_independent_systems_parallel` ; `bench/ecs-scaling` (C-4).

### ecs-L7 — placement, hiérarchie, propagation

- **Ce que le lot fait.** `Placement`, `GlobalPlacement` affine, table de hiérarchie, deux formes de propagation étalonnées [source : design §3.12].
- **État de l'art.** Plus avancé que Bevy 0.19 (2.7). **Déjà au niveau.**
- **Ce que l'état de l'art ferait mieux.** (1) `group_by` pour la forme « par niveaux » : la profondeur devient la clé de groupe (R4), au lieu d'un
  parcours à écrire à la main. (2) Pour le SIMD sur x86-64, voir R7 : la multiplication de matrices 3×3 en `f32` est la boucle chaude de
  la propagation. (3) Un point de comparaison honnête : la forme de Bevy (bit sale remontant) comme **troisième forme témoin** dans le banc
  `ecs-hierarchie`.
- **Changement proposé.** R4 et R7 ; un témoin « bit sale » dans le banc.
- **Preuve.** `propagation_forms_agree` (existant) ; `bench/ecs-hierarchie` avec la forme de Bevy en témoin ; B8 pour la forme des positions.

### ecs-L8 — commandes, réglages, démonstration

- **Ce que le lot fait.** Commandes `entity.*`, `component.*`, `world.*`, `system.*` ; `WorldRead`, `WorldAccess` [source : design §3.16].
- **État de l'art.** Sans objet côté moteurs ECS.
- **Changement proposé.** Les ajouts de R2, R3 et R8 sont des actions du moteur : règle 3 (tout est pilotable) exige leur commande
  (`entity.relate`, `entity.unrelate`, `world.destroy_matching`, `world.extract`) et leur réglage (règle de nettoyage par type de
  relation, règle 4).
- **Preuve.** Test de parité (C-8) et de couverture (C-9) [source : design §12].

### ecs-L9 — six bancs

- **Ce que le lot fait.** `ecs-scaling`, `ecs-structure`, `ecs-changement`, `ecs-hierarchie`, `reflect`, `macros-expansion` [source : P1-lots].
- **Ce que l'état de l'art ferait mieux.** Les bancs publics sont périmés (2.1). Il faut **publier une table complète** avec matériel, versions et
  commande, et le dire.
- **Changement proposé.** Ajouter les charges de la partie 7 : contention (B1), opérations en masse (B2), groupes (B4), formes de positions
  (B8), comparateurs `hecs` et `bevy_ecs` sur les **mêmes charges** que `ecs_bench_suite` pour garder un lien avec la littérature
  (insertion, parcours simple, parcours fragmenté, ajout et retrait).
- **Preuve.** Le banc lui-même ; condition : **machine au repos** (la mesure du 2026-11-18 ne l'était pas).

### ecs-L10 — photo du pas et retour en arrière (option `rollback`)

- **Ce que le lot fait.** Ombre par colonne prédite, segments par pas, cimetière, `rollback_to`, plancher [source : design §3.17.2].
- **Ce que l'état de l'art ferait mieux.** Quantum garde la copie **complète** par défaut et offre la copie par blocs ; nous n'avons que la
  copie par ligne. À partir d'une certaine part de lignes marquées, copier le bloc entier est plus rapide (un `memcpy` linéaire) que de
  comparer et pousser ligne par ligne [inférence].
- **Changement proposé (R5).** Au nœud de photo, choisir par bloc : si la part de lignes marquées dépasse un seuil **étalonné au démarrage**
  (comme la propagation, §3.12), copier le bloc ; sinon copier les lignes. Écrire aussi **R6** : la photo ne sert qu'à la condition
  que la resimulation redonne le même résultat sur toutes les architectures.
- **Preuve.** `snapshot_restore_roundtrip` (existant) + `bench/ecs-instantane` avec les trois formes (L11) ; test inter-architectures (R6).

### ecs-L11 — banc de la photo

- **Ce que le lot fait.** `bench/ecs-instantane`, cibles de §3.17 [source : P1-lots].
- **Changement proposé.** Les axes : 0,1 %, 1 %, 10 %, 50 %, 100 % de lignes prédites changées ; formes : ligne (design), bloc, hybride,
  copie complète (Quantum `Full`) ; mesure de la bande passante mémoire de la machine comme plafond ; 2 000 à 20 000 entités prédites.
- **Preuve.** Rapport du banc, avec le point où chaque forme gagne (DEC-130 : combiner si chacune gagne ailleurs).

---

## 5. Par plateforme

| Sujet | Machine du mainteneur (exemple) | x86-64 (PC, Xbox, serveurs) | ARM serveur et mobile | Ce qu'il faut écrire |
|-------|---------------------------------|------------------------------|-----------------------|----------------------|
| **Ligne de cache** | `sysctl` rend 128 [source : cpufun et Go, 2.11] ; le L1 pourrait avoir 64 [non tranché] | 64 octets, mais le préchargeur tire des **paires** : alignement prudent de 128 [source : crossbeam] | 64 pour la plupart [non vérifié] ; 128 prudent | garder la constante de 128 ; **ne pas la prendre pour la taille d'un bloc** ; la valeur lue au démarrage sert seulement à signaler un écart (`memory.cache_line_larger`) |
| **Cache L1 de données** | 128 Kio par cœur performance (M4, [non vérifié] pour le M2 Max, le design dit 128 Kio lu) | 48 Kio sur Zen 5 et Golden Cove ; 32 Kio sur les cœurs plus anciens [source : hwcooling, 2.11] | non lu | la règle `ecs.chunk.l1_fraction` suffit ; **le banc doit être refait sur un PC** : les chiffres du M2 Max (blocs de 64 Kio) ne disent rien d'un bloc de 16 à 24 Kio |
| **SIMD** | NEON 128 bits, constaté | SSE2 par défaut ; AVX2 si le niveau de build le permet ; AVX-512 sur certains [non vérifié] | NEON ; SVE sur certains serveurs [non vérifié] | R7 : un niveau de build plus haut (x86-64-v3) **choisi au lancement**, sans `unsafe` chez nous ; la chaîne `target_feature` sûre demande `unsafe` à l'appel (1.86) ; bibliothèque de portabilité seulement après la recherche de DEC-083 |
| **Nombre de cœurs** | 8 + 4 | jusqu'à 96 cœurs (Threadripper PRO 9995WX) et 192 (EPYC 9965) [source : 2.11] | grappes de dizaines à centaines de cœurs [non vérifié] | R1 (contention) ; plages contiguës déjà conseillées ; `tasks.range_affinity` seulement sur Linux et Windows (le design le dit) |
| **Pages mémoire** | 16 Kio | 4 Kio (grandes pages en option) | 4 ou 16 Kio | le magasin par clé lit la page au démarrage (déjà) ; grandes pages pour la table des entités : [inférence] à mesurer sous Linux, non faisable sur macOS |
| **Atomiques** | rapides (extensions modernes) | `lock` : correct mais cher sous contention | **sans extension LSE, un `fetch_add` devient une boucle** [non vérifié] | R1 règle les deux ; à vérifier pour les cibles ARM sans LSE |
| **Ordre mémoire** | faible (ARM) | fort (x86-64) | faible | un test qui passe sur ARM **et** x86-64 ; l'ordre faible révèle des erreurs que x86-64 cache [inférence] |
| **Flottants** | IEEE 754 | IEEE 754, SSE2 | IEEE 754 | R6 : empreintes comparées sur x86-64 et arm64 |
| **Web (WebAssembly)** | — | — | un seul fil dans la page | déjà prévu (§8, export web) |

**Règle de lecture.** Cette table dit ce qui est écrit et ce qui est conçu sans être mesuré (DEC-148) : **la machine du
mainteneur ne mesure que la première colonne**. Tout le reste se dit « conçu, non mesuré » dans le rapport de chantier,
avec le test qui le mesurera quand un PC, un serveur ou un portable ARM sera disponible.

---

## 6. Où le reste se range dans le plan

| Recommandation | Chantier qui la porte | Remarque |
|----------------|-----------------------|----------|
| R1 | P1, `ecs-L4`, `ecs-L6` | doit être au design avant validation (écriture de la version) |
| R2 | P1 (forme), P5 (joints), P9 (groupes), P9b (canaux) | la forme dans P1 évite de rouvrir `TypeDesc` plus tard |
| R3 | P1, `ecs-L5` | utile à P3 (scènes denses), P6 (déchargement de cellules) |
| R4 | P1 (`group_by`), P6 (cellules), P3 (détail) | |
| R5 | P1, `ecs-L10`, `ecs-L11` | l'option `rollback` reste sans coût quand elle est éteinte |
| R6 | P1 (test), P9 (utilisation) | un test dans la CI, rien à coder dans le jeu |
| R7 | P1 (`t3dd_math`), P2 (rendu), P5 (physique) | la décision sur le niveau de build touche toute la livraison |
| R8 | P1 (`ecs-L5`), P9b (serveurs) | |
| R9 | P1, second tour de `prep-ecs` | décision DEC-128 déjà prise ; l'étude ne la change pas |
| R10 | P1 `ecs-L1` ; suivi à chaque chantier | |

---

## 7. Bancs de préparation à écrire avant de choisir

Chaque banc est à lancer **un seul à la fois**, sur machine au repos, avec le matériel, la commande et le commit au rapport. Je ne les
lance pas ; je ne publie aucun chiffre de moteur ici.

| Banc | Question | Charge | Règle de décision (DEC-103, DEC-130) |
|------|----------|--------|---------------------------------------|
| **B1 `prep-ecs-contention`** | R1 : lecture avant écriture de la version de type, et emprunt par nœud, gagnent-ils ? | de 1 au nombre de fils de la machine, tâches de 1 bloc et de 64 blocs ; trois formes : écriture directe, lecture puis écriture, case par participant fusionnée à la barrière | la forme la plus rapide au-delà du bruit à tous les nombres de fils ; **à publier avec le nombre de fils maximal atteint : 12 sur la machine de référence, ce qui ne dit rien de 96** |
| **B2 `prep-ecs-masse`** | R3 : destruction, ajout, retrait par requête contre par entité | 10⁵ et 10⁶ entités, 3 formes d'archétype, marqueur et composant de 16 octets | masse retenue si plus rapide au-delà du bruit ; temps du pire pas publié |
| **B3 `prep-ecs-photo-grain`** | R5 : ligne, bloc, hybride, complète | 0,1 à 100 % de lignes changées ; blocs de 16, 64, 256 Kio | seuil étalonné ; combinaison si chaque forme gagne quelque part |
| **B4 `prep-ecs-groupes`** | R4 : parcours d'un groupe contre parcours filtré | 10⁶ entités en 1 000 cellules ; profondeur de 1 à 6 | `group_by` retenu si plus rapide au-delà du bruit |
| **B5 `prep-ecs-xarch`** | R6 : empreintes identiques sur arm64, x86-64 et WebAssembly | le script du test d'invariance (100 pas) avec fonctions mathématiques de `t3dd_math` | test de CI, pas un banc de vitesse ; échec = bloquant pour tout type `predicted` |
| **B6 `prep-ecs-simd`** | R7 : code machine des boucles de bloc pour `x86-64` de base et `x86-64-v3` | tranches brute et suivie, pose `f64`, somme par paires | constat du code machine (instructions larges présentes) ; vitesse seulement sur un PC |
| **B7 `prep-ecs-relations`** | R2 : coût de l'index inverse et du nettoyage | 10⁵ entités visant la même cible puis détruite ; relation fragmentante (une paire = un archétype) contre magasin par clé | le magasin par clé retenu s'il bat la forme fragmentante au-delà du bruit ; sinon la combinaison |
| **B8 `prep-ecs-positions`** | suite de Q-ECS7 : `f64` en une colonne, trois colonnes, et « cellule `i64` + décalage `f32` » | intégration, distance, propagation, publication ; 65 536 et 1 048 576 positions ; **pas de chiffre retenu sans machine au repos** | la forme la plus rapide au-delà du bruit **sur chaque boucle** ; sinon deux formes au choix du composant |
| **B9 `prep-ecs-classique`** | lier nos mesures à la littérature | les sept charges de `ecs_bench_suite` (insertion de 10 000, parcours simple, fragmenté, ordonnancement, calcul lourd, ajout/retrait) avec `bevy_ecs`, `hecs`, le témoin | publier le tableau ; **aucun seuil**, c'est un point de référence |

---

## 8. Ce qui n'est pas vérifié

- **Flecs.** L'annonce de la 4.1 (page Medium) m'a répondu 403 ; la page des versions affiche « 04 Nov » **sans année** ; ce que j'ai lu
  de la 4.2 est une liste de changements sans chiffre ni matériel. Je n'ai pas lu le stockage `Parent` ni les enfants ordonnés de la 4.2 en
  détail. La licence de Flecs est écrite de mémoire.
- **Bevy.** L'annonce 0.20 ne parle pas des relations ; leur état en 0.20 est [non vérifié]. Les affirmations du design sur l'ordre des files de threads de
  Bevy et sur ses marques à 32 bits viennent de la lecture du source par l'architecte ; je ne les ai pas refaites. La date du 8 octobre 2026
  pour la 0.20 n'a pas été relue par moi (docs.rs donne le 28 octobre pour la 0.20.1).
- **Unity.** Les pages `ArchetypeChunk.DidChange` et du tampon de commandes (`ParallelWriter`) sont citées d'après le design, non relues. Le matériel du banc
  « Optimize structural changes » n'est pas donné ; la licence du paquet est de mémoire.
- **Photon Quantum.** Je n'ai pas lu la page du point fixe ni de la configuration « `CopyMode` » en dehors de la page « Frames » ; l'usage de la
  virgule fixe est [non vérifié] ; la licence est de mémoire.
- **EnTT.** La page du wiki n'a pas pu être lue (404 sur le fichier brut) ; je n'ai que l'article de 2019 sur les ensembles creux. Les groupes de la 3.16 sont [non vérifié].
- **Overwatch (GDC 2017).** Je n'ai pas pu lire la conférence (accès payant) ; je ne cite rien d'elle.
- **Cache et matériel.** Le L1 d'Apple M2 Max (128 Kio) est celui lu par le design ; les 128 Kio du M4 viennent de sources secondaires. La ligne de cache du L1 d'Apple est
  contestée. Les chiffres de cœurs de Threadripper et d'EPYC viennent de la presse spécialisée et d'une page de comparaison.
- **Rust et la fusion multiplication-addition** : je n'ai pas trouvé la page de référence qui dit que le langage ne fusionne jamais `a*b+c` ; c'est la
  pratique connue [non vérifié]. De même, le niveau de base de compilation x86-64 est de notoriété publique et n'a pas été relu.
- **SIMD.** L'état de `std::simd` (instable) vient de résumés de 2026, pas de la page officielle relue en entier. Le `unsafe` interne et les licences de `fearless_simd`,
  `wide`, `big_space`, `facet` ne sont pas vérifiés.
- **LSE sur ARM.** Que les atomiques deviennent des boucles sans extension est une connaissance générale, [non vérifié] ici.
- **Les contentions de beaucoup de cœurs** (R1) sont un raisonnement, pas une mesure ; elles ne se mesurent pas sur 12 fils, seulement leur tendance.
- **Mes recommandations R2 à R8** ne sont pas chiffrées pour notre moteur : aucune n'est une mesure.

---

## Questions pour le mainteneur

Chaque question a une recommandation, en premier.

### Q1 — Quatre ajouts au design avant validation : relations, opérations en masse, groupement par clé, déplacement entre mondes

Ils sont petits en code (formes déjà dans le design : magasin par clé, `CreationBatch`, colonnes détachées) mais gros en conséquences si on les
rajoute après : ils changent `TypeDesc` et le contenu de `ecs-L3`, `L4` et `L5`.

- **(a) Les ajouter tous les quatre dans P1 (recommandé).** Une relation minimale (cible unique ou liste, index inverse, nettoyage déclaré), les opérations
  en masse, `group_by`, `World::extract`. C'est ce que font Flecs et Bevy pour les relations, Unity et Bevy 0.20 pour la masse.
- (b) Seulement la masse et le groupement ; les relations et l'extraction attendent P5 et P9b. Moins de travail maintenant, mais `TypeDesc` s'ouvre plus tard.
- (c) Rien : le design reste tel quel.

### Q2 — Beaucoup de cœurs : comment prouver qu'on passe à 64 ou 192 cœurs, alors que la machine n'a que 12 ?

- **(a) Concevoir sans mesurer, avec le micro-banc B1 limité à 12 fils, la tendance publiée, et la mention « conçu, non mesuré » au rapport (recommandé).** C'est la règle de DEC-148.
- (b) Louer une machine à 64 cœurs ou plus pour une mesure ponctuelle de `bench/ecs-scaling` avant P1-fin ; un coût que le mainteneur décide.
- (c) Ne pas traiter le sujet avant P9b.

### Q3 — Déterminisme d'une architecture à l'autre pour ce qui est prédit ou répliqué

- **(a) Garder `f64` ordinaire, mais n'employer que les fonctions mathématiques de `t3dd_math` (jamais celles de la plateforme) dans les systèmes `predicted` et `replicated`, avec un
  test de CI qui compare les empreintes sur x86-64 et arm64 (recommandé).** Rapier fait ainsi.
- (b) Virgule fixe pour tout ce qui est prédit : même résultat par construction, mais un second type de position et une conversion.
- (c) Ne rien exiger : un serveur et ses clients ont la même architecture (faux dès qu'un joueur est sur console et un autre sur PC).

### Q4 — SIMD sur x86-64 : AVX2 et au-delà, sans `unsafe` chez nous

- **(a) Un niveau de build plus haut (x86-64-v3), livré à côté du niveau de base et choisi au lancement (recommandé).** Aucun `unsafe` ; coût : un second exécutable.
- (b) Une bibliothèque de portabilité enfermée dans `t3dd_math`, après la recherche écrite de DEC-083 ; plus souple, mais son `unsafe` interne et sa licence restent à vérifier.
- (c) Le niveau de base seulement : plus simple, et le moteur perd sur les PC récents ce qu'il gagne sur Apple.

---

## Sources principales (liste, avec ce qui a été lu)

- Bevy 0.20 : https://bevy.org/news/bevy-0-20/ (lue) ; `bevy_ecs` 0.20.1 : https://docs.rs/crate/bevy_ecs/latest (lue) ; `bevy_transform` : https://docs.rs/crate/bevy_transform/0.19.0/source/src/systems.rs (résumé).
- `hecs` 0.11.2 : https://docs.rs/crate/hecs/latest (lue).
- Flecs : https://github.com/SanderMertens/flecs/releases/latest, https://raw.githubusercontent.com/SanderMertens/flecs/master/docs/Queries.md, https://raw.githubusercontent.com/SanderMertens/flecs/master/docs/ComponentTraits.md (lues, partiellement) ; https://sourceforge.net/projects/flecs.mirror/files/v4.1.0 (résumé).
- Unity Entities 1.4 : https://docs.unity3d.com/Packages/com.unity.entities@1.4/manual/whats-new.html et https://docs.unity3d.com/Packages/com.unity.entities@1.4/manual/optimize-structural-changes.html (lues).
- EnTT : https://newreleases.io/project/github/skypjack/entt/release/v3.16.0 (résumé) ; https://skypjack.github.io/2019-03-21-ecs-baf-part-2-insights (lue, 2019).
- Photon Quantum : https://doc.photonengine.com/quantum/current/manual/frames (lue) ; https://blog.photonengine.com/the-evolution-of-deterministic-multiplayer-photon-quantum-now-a-unity-verified-solution/ (résumé).
- GGRS : https://docs.rs/ggrs/latest/ggrs/enum.GgrsRequest.html (lue).
- Articles : https://www.alphaxiv.org/abs/2606.14919.md (SAC '26, lu) ; https://arxiv.org/abs/2508.15264 (OOPSLA 2025, résumé seulement : les auteurs trouvent que les ECS réels laissent inexploité du parallélisme déterministe ; pas de chiffres).
- Bancs : https://github.com/rust-gamedev/ecs_bench_suite (archivé), https://github.com/flecs-hub/ecs_benchmark (lus).
- Rapier : https://rapier.rs/docs/user_guides/rust/determinism/ (lue). `big_space` : https://github.com/aevyrie/big_space (résumé).
- Rust : https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/ (lue) ; https://rust-lang.github.io/goals/2026/reflection-and-comptime.html (résumé) ; `CachePadded` : https://docs.rs/crossbeam-utils/latest/crossbeam_utils/struct.CachePadded.html (lue).
- Matériel : https://www.hwcooling.net/en/zen-5-amds-most-innovative-core-since-the-original-zen-analysis/5/ ; https://www.tomshardware.com/pc-components/cpus/amd-announces-threadripper-hedt-and-pro-9000-series-cpus-96-cores-and-192-threads-for-desktops-and-workstations (résumés).
- Hytale (cité comme exemple d'ECS en production, sans conclusion) : https://hytale.com/news/2024/6/summer-2024-technical-explainer-hytale-s-entity-component-system-oPwpCAMdI (résumé : sources divergentes sur le moteur réellement utilisé).
