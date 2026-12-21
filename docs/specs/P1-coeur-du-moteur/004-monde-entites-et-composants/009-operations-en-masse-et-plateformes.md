# 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136) … 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148) (partie 2/2)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### 3.19 Opérations en masse, groupes par clé, passage d'un monde à l'autre (DEC-151)

**Opérations en masse, au niveau du bloc** (T-ECS-3, `etude-p1-ecs.md` R3). Le `DeferredWriter`
gagne `destroy_matching(filtre)`, `insert_matching::<T>(filtre, valeur)` (la même valeur pour
toutes), `remove_matching(filtre, type)` et `create_n(modèle, n)`. Chacune est **un seul
enregistrement** ; le filtre est une requête déclarée par le système à sa construction (statique :
aucune allocation à l'enregistrement). Au nœud de plan, l'enregistrement se déplie dans l'ordre où
la requête parcourrait ses lignes (archétypes dans leur ordre de création, lignes dans l'ordre) :
le monde obtenu est **le même** qu'avec les opérations une par une (test `bulk_matches_per_entity`,
qui compare les empreintes `layout`). Ce que la masse fait gagner :

| Opération | Chemin rapide | Sinon |
|-----------|---------------|-------|
| détruire tout un archétype | ses blocs vont à la réserve (ou à `trim`), **sans échange ligne par ligne** ; la table des entités avance les générations | échanges par magasin, comme aujourd'hui |
| ajouter ou retirer un **marqueur** (type sans taille) à tout un archétype | si l'archétype d'arrivée est vide, la colonne de chaque magasin **change d'archétype** (une entrée de `column_of_archetype`), sans copier une ligne | lignes ajoutées par tranches de bloc |
| créer N depuis un modèle | lignes posées par tranches de bloc (le modèle recopié par tranche, une fois par type) ; handles pris dans l'ordre | — |

Un pas porte ce qu'on lui donne : une masse n'est pas coupée en plusieurs pas (son monde doit être
le même que par entité) ; celui qui veut étaler une vague passe par un `CreationBatch` d'origine
`World` (§3.8). Banc `prep-ecs-masse` (B2 de l'étude : 10⁵ et 10⁶ entités, trois formes
d'archétype, marqueur et composant de 16 octets ; temps du pire pas publié). Les commandes prennent
la même forme par filtre (§9) : `entity.destroy {with, without}`, `component.add {with, without}`,
`component.remove {with, without}`. Tests `bulk_matches_per_entity`,
`bulk_destroy_whole_archetype_moves_no_row`, `bulk_marker_relabels_columns`, `bulk_allocates_nothing`
(L5).

**Regrouper par clé, parcourir un seul groupe** (T-ECS-4, `etude-p1-ecs.md` R4 ; Flecs `group_by`).
Un composant déclaré `#[component(group_key)]` (un entier non signé de 32 bits au plus, ou une
`CellKey` depuis la troisième passe, §3.22.1 ; dense, `Copy`) range les lignes de chaque archétype qui le porte en **une suite de blocs par valeur de la
clé** (un groupe : toutes les colonnes de l'archétype découpées pareil). `Query::groups()` rend
les groupes dans l'ordre croissant des clés, `Query::group(k)` ne parcourt **que** les blocs du
groupe `k` (une recherche dans une petite table triée par archétype, puis des blocs contigus) ; un
groupe se parcourt donc linéairement, comme un archétype. La clé ne s'écrit pas pendant un
parcours : changer de groupe déplace la ligne, c'est un changement de structure
(`DeferredWriter::regroup::<K>(entité, valeur)`), appliqué par les nœuds de magasin comme un
déplacement entre deux colonnes du même archétype. **L'ordre reste indépendant de la machine** :
le rang d'une ligne dans son archétype devient (clé du groupe, rang dans le groupe), le plan range
ses blocs par (archétype, groupe, bloc), et chaque groupe commence à un bloc entier — la somme par
paires de `ReduceInOrder` reste alignée, et la taille des blocs ne change toujours rien (§3.8).
Ce qu'il coûte : le dernier bloc de chaque groupe est partiel (la place perdue compte dans
`ecs.archetype.warn_tail_fraction`, qui nomme le type de clé) ; un jeu sans composant `group_key`
ne paie rien (test `groups_cost_nothing_when_unused`). Qui s'en sert : la propagation par niveaux
(la profondeur comme clé, §3.12), seulement si le banc le justifie ; les cellules du monde (P6) ;
les classes de détail (P3). Banc `prep-ecs-groupes` (B4 : 10⁶ entités en 1 000 cellules ;
profondeur 1 à 6) : le parcours d'un groupe contre le parcours filtré ; `group_by` est gardé s'il
gagne au-delà du bruit, sinon retiré par précision (DEC-130). Tests
`group_iteration_matches_filter`, `regroup_same_any_machine` (L4, L5).

**Un seul index de cases dans le monde** (seconde passe, `etude-pnj-navigation.md` §8). La
perception et l'évitement des PNJ (P6d), la pertinence du réseau (P9), la recherche de voisins de la
physique (P5) ont besoin de savoir « qui est dans cette case ». Ils lisent **le même** index : les
groupes d'un composant de case que P6 (`docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`) déclare `group_key` et tient à jour à partir du
placement global ; aucun ne bâtit sa grille. P1 fournit le mécanisme ; le type de case, sa taille
et sa mise à jour sont à P6. Le document de scène, lui, n'a pas d'index de cases (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`
§3.10) : les tranches de ses fichiers suivent les identités, pas les positions.

**Passer des entités d'un monde à un autre** (T-ECS-8, `etude-p1-ecs.md` R8 : canaux d'un serveur,
P9b ; hôte apparié ; zones). `World::extract(sélection, mode, sortie: &mut CreationBatch)`, dans un
nœud exclusif, sort des lignes sous la **forme d'entrée** du chargement : des sections par
archétype en colonnes détachées (§3.8), et la table des handles d'origine. La sélection est une
liste d'entités ou un filtre, **fermée par la hiérarchie** (une entité part avec son sous-arbre,
groupe jamais coupé) et, sur demande, par des types de lien (`follow`). Mode `Move` (les lignes
quittent le monde : destruction au même point, avec son nettoyage et ses générations avancées) ou
`Copy`. Les références d'entité (`entity_ref`, `ParentLink`, liens) **vers une entité de la
sélection** deviennent des références locales au lot, remplacées à l'application dans le monde
d'arrivée par les handles qu'il réserve ; une référence **vers l'extérieur** devient
`EntityHandle::DANGLING`, comptée (`dangling_refs`). `StableIdentity` et `NetIdentity` partent avec
la ligne : **les identités sont conservées** (le monde d'arrivée refuse une identité déjà présente,
§3.3, et le compte). Un type que le monde d'arrivée n'a pas (son module y est absent) est retiré du
lot et nommé dans le rapport (`types_absent`), jamais en silence. Le monde d'arrivée applique le
lot par `apply_creation_batch` avec l'origine `Service { owner }` du module qui déplace : une
arrivée d'ailleurs fait monter le plancher du retour (§3.17.2), on ne rembobine pas avant elle.
Coût : une copie de tranche par type et par section, O(lignes choisies). Commande `entity.move`
(§9 ; verbe `move` ajouté à `commandes.md` §9.3), de portée `global`, exécutée au nœud S2 du lot
de service, les deux mondes prêtés ; refusée vers ou depuis une piste d'un groupe apparié en marche
(`world.pair_running`). Tests `extract_apply_roundtrip` (deux mondes : mêmes empreintes `content`
pour les entités déplacées, identités gardées, références remplacées), `extract_dangling_counted`,
`extract_absent_type_reported` (L5) ; `bench/ecs-structure` y ajoute l'extraction de 10⁵ entités.

### 3.20 Ce que P1 prévoit pour les autres usages, sans le coder

Chaque ligne est une **place réservée** ou une **règle**, prise maintenant parce que la changer plus
tard coûterait une migration de données ou une réécriture de l'API ; le code vient avec son
chantier.

**Deux classes d'état d'animation** (DEC-180, `etude-animation.md` §3.12). Dans un jeu de tir ou de
combat, l'animation décide (où est le bras quand le coup part, quelle fenêtre d'attaque est
ouverte) : deux machines doivent voir la même chose.

| Classe | Contenu (détail à `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md`, P6b) | Forme dans le monde | Photo, réseau |
|--------|-----------------------------------------|---------------------|---------------|
| **A, autorité** | clip, temps de lecture, état de la machine d'état, paramètres qui la pilotent, événements de jeu, mouvement venu de l'animation, os des boîtes de combat | une **colonne d'état compacte** : un composant `predicted` (et `replicated`), dense, `Copy`, de largeur fixe ; le temps en **entiers** (pas ou ticks à une `Rate`, jamais un flottant qui dérive) ; le clip par `AssetRef` ; les boîtes de combat échantillonnées sur le CPU avec les maths de `t3dd_math` (T-ECS-6) | dans la photo du pas et le retour ; répliquée ; **aucune pose complète dans la photo** |
| **B, cosmétique** | cinématique inverse des pieds et du regard, visage, cheveux, vêtements, foule sur GPU, ragdoll visuel, réseaux appris | composants `#[component(cosmetic)]` (rôle `runtime`, jamais `predicted`, `replicated` ni `authored`), écrits par des systèmes `#[system(cosmetic)]` | locale à chaque machine, hors de la photo, recalculée |

Ce que le monde vérifie, à la compilation du graphe (L6), sans coût par ligne : un système
`predicted` ne lit **aucun** type `cosmetic`, ni un événement émis par un système `cosmetic`
(`ecs.cosmetic_read_by_predicted`, avec les deux noms) ; un système `cosmetic` n'écrit que des types
`cosmetic` ; la classe B lit la classe A, jamais l'inverse, sinon par les événements de classe A.
Tests `cosmetic_never_reaches_predicted` (L6) et, en CI, l'identité de la classe A entre x86-64 et
arm64 par le test de B5 (`prep-ecs-xarch`, T-ECS-6). Le domaine `anim` et ses réglages sont
réservés au module d'animation (`commandes.md` §9.3, `reglages.md` §3.3) ; P1 n'en déclare aucun.

**Les PNJ** (DEC-172, T-IA-8, `etude-pnj-navigation.md` §3.11, §8). L'IA des PNJ est un **système
d'autorité** : elle écrit l'état directement ; les **ordres** (donner un ordre à un groupe, un
scénario, un test d'IA de DEC-132) sont des commandes. Son aléa vient de `t3dd_math::draw` (par `Random` : clé de
l'entité, pas, rang ; §3.17.1), jamais d'un tirage partagé. Son état est fait de **colonnes de
largeur fixe par famille d'IA**, `Copy`, donc photographiables par bloc (§3.17.2) ; la foule
ambiante des niveaux 2 et 3 n'est **pas** `predicted` (elle se refait par graine et par zone) : ce
qui n'est pas prédit est déclaré tel. Un PNJ de foule n'a pas d'entités attachées (§3.12). Banc
`bench/pnj-photo` (P6d : 10 000 et 100 000 PNJ, avec et sans niveaux 2 et 3), dont
`bench/ecs-instantane` mesure dès P1 la mécanique.

**La physique** (DEC-174, DEC-176, `etude-physique.md` §6). L'état d'un corps **actif** est un
composant `predicted` ; un corps endormi ne change pas, donc ne coûte rien à la photo (marques de
ligne) ; un pas où tout bouge passe par les entrées de bloc (§3.17.2) ; un retour plus loin que la
fenêtre passe par la photo complète. La physique calcule en `f32` dans l'origine de sa cellule et
réécrit la position canonique en `f64` (`docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` EX-24, §2). Ses systèmes qui écrivent les
placements sont `predicted` (règle 1 de la portée `all`, §3.17.2).

**Un monde ne contient pas tout un document** (DEC-181, `etude-usages-hors-jeu.md` §3.2, §9.2). Une
maquette de bâtiment ou d'usine passe 10⁷ pièces ; une entité placée pèse au moins 120 octets
(`Placement` 56, `GlobalPlacement` 64, §3.12), soit 1,2 Go **rien que pour les positions**. Règle :
le monde ne tient que ce qui est **projeté** ; un sous-arbre non projeté n'a pas d'entité, et
`find_stable` ou `ObjectLink` disent « non chargé » ; la projection partielle est une propriété du
document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.11, charge différée), pas une astuce d'un chantier. Banc
`prep-grande-maquette` (B3 de l'étude : 10⁶ et 10⁷ entités en projection partielle ; mémoire, temps
de propagation, erreur d'une position `f32` relative à la caméra à 10 km, 100 km et 6 400 km de
l'origine, contre `f64`). Un levier reste derrière ce banc, décidé par précision s'il le faut : ne
pas garder de `GlobalPlacement` à part pour une racine immobile.

**Plusieurs vues à la fois** (DEC-181, `etude-usages-hors-jeu.md` §9.2). Le contrat de
l'extraction : le monde est lu **une fois par pas** pour la publication, quel que soit le nombre de
vues (deux yeux, les tuiles d'un mur d'écrans, des aperçus) ; les positions `f32` relatives à
chaque caméra se calculent **sur la copie publiée**, par vue (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9, P2, P3), jamais en
relisant le monde par vue ; le monde ne garde rien par vue. Ce contrat tient le test
`publish_reads_world_once_for_n_views` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`frame-L4`, §3.16, point 4) : la
publication lit les lignes de placement marquées (`publish_copies_only_moved`) par les requêtes de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, une fois par pas ; aucune API du monde ne prend une vue en argument, si bien qu'une vue
de plus ne peut pas ajouter de lecture du monde. Ce que le test compte vient du monde : les blocs
que rend le plan des nœuds de publication d'un pas (§3.9) et le nombre de ces nœuds, égaux pour
1, 2 et 8 vues ; aucun compteur nouveau n'est demandé au monde.

**Les métadonnées libres** (BIM, `etude-usages-hors-jeu.md` §3.3) : rien n'interdit un composant
`keyed` dont la valeur est une table de clés et de valeurs ; il ne vit jamais dans une colonne dense
et n'est projeté qu'à la demande (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20).

### 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

Rien ici ne suppose la machine de mesure du moment : chaque ligne dit ce qui se lit au démarrage, le
chemin pris, le repli écrit, et si le chemin est mesuré ou conçu sans être mesuré.

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| ligne de cache (fait `memory.cache_line_bytes`) ; chemin commun : alignement `CacheAligned`, une constante de 128 octets sur `aarch64` et `x86_64` (le préchargeur des x86 récents tire les lignes par paires, documentation de `crossbeam-utils`), lue seulement pour signaler un écart (`memory.cache_line_larger`) | 128, lue | 128, non vérifié | 128, lue | 128, lue | 128, lue | 128, lue | 128, non vérifié | 128, rien à lire | — | lue sur le M2 Max (128) ; le reste conçu sans être mesuré |
| cache L1 de données des workers de frame (`cpu.levels`) ; taille de bloc par la règle de §3.5 | lu | non vérifié | lu | lu | lu | lu | non vérifié | non lu | `L1D_UNKNOWN_BYTES` (32 Kio), dit au journal | mesuré sur le M2 Max seulement ; **le banc des blocs est à refaire sur un PC** (48 Kio sur Zen 5 ou Golden Cove : des blocs de 16 Kio, que le M2 Max ne dit pas) |
| taille de page (`memory.page_bytes`) : pages du magasin par clé, du magasin de paires et de l'index inverse | lue (4 Kio) | lue | lue (4, 16 ou 64 Kio sur ARM) | lue (4 ou 16 Kio) | lue (16 Kio) | lue (16 Kio) | lue | 64 Kio, la page de la mémoire de WebAssembly | — (le fait est toujours lu) | 16 Kio mesurés ; 4 et 64 Kio testés en CI (T-CPU-16) |
| largeur des instructions vectorielles, sans `unsafe` ni `target_feature` dans ce design | x86-64 : SSE2 au niveau de base, **x86-64-v3 (AVX2)** par un niveau de build livré à côté et choisi au lancement (T-ECS-7, T-BUILD-2 : `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; ARM : NEON | x86-64-v3, non vérifié | comme Windows | NEON | NEON | NEON | x86-64-v3, non vérifié | SIMD de 128 bits de WebAssembly, à l'export (P8b) | le niveau de base | NEON constaté dans le code machine ; x86-64-v3 : constat du code machine en CI (`prep-ecs-simd`, B6), vitesse « conçue sans être mesurée » faute de PC |
| nombre de cœurs, et de nœuds mémoire : participants de l'ordonnanceur (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) ; version de type lue avant d'être écrite, emprunt du magasin une fois par nœud (T-ECS-1, §3.6, §3.9) | lus | lus par le kit | lus | lus | lus | lus | lus par le kit | un seul participant (dernière ligne) | — | 12 fils mesurés ; **64 cœurs et plus conçus sans être mesurés** (DEC-154 : `prep-ecs-contention`, B1, publié avec le nombre de fils atteint) ; NUMA : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (T-CPU-19) |
| opérations atomiques en une instruction ; le même code partout | `lock` (x86-64), LSE (ARM) | `lock` | `lock`, LSE, ou une boucle LL/SC sur ARMv8.0 | LSE, ou LL/SC sur ARMv8.0 | LSE | LSE | `lock` | atomiques de WebAssembly, avec les fils du navigateur | la boucle LL/SC d'ARMv8.0 : plus chère sous contention, que T-ECS-1 réduit | LSE mesuré sur le M2 Max ; le reste conçu |
| ordre de la mémoire ; aucun ordre supposé au-delà de ce que les emprunts et les barrières donnent | fort (x86-64), faible (ARM) | fort | fort ou faible | faible | faible | faible | fort | séquentiel | — | les tests de concurrence tournent en CI sur arm64 **et** x86-64 : l'ordre faible révèle ce que x86-64 cache |
| flottants IEEE 754 : positions `f64` ordinaires ; dans les systèmes `predicted` et `replicated`, seules les fonctions de `t3dd_math` (pas de multiplication-addition fusionnée choisie par la machine, un seul chemin pour `sin`, `cos`, `exp`…, T-CPU-13, T-ECS-6) ; la dérivation de `#[system(predicted)]` refuse les appels de la liste fermée (`sin`, `cos`, `tan`, `exp`, `ln`, `powf`, `mul_add`…), avec le nom de la fonction de `t3dd_math` à prendre | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | — | test de CI B5 `prep-ecs-xarch` : empreintes par composant égales sur arm64, x86-64 et WebAssembly après 100 pas ; un bit d'écart bloque |
| un seul fil : les tâches tournent l'une après l'autre ; le monde est le même (invariance, §3.8) | possible (un cœur) | — | possible | possible | possible | possible | — | le cas de l'export web sans fils | — | test d'invariance à 1 participant |

