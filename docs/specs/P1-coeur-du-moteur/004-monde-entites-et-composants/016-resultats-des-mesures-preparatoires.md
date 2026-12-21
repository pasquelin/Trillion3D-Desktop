# 12. Plan de tests et de mesures … Questions ouvertes de la fiche de `prep-monde-cle` : réponses (troisième passe) (partie 2/2)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### Résultats de `prep-ecs`, et les décisions qu'ils donnent

**La mesure.** `bench/resultats/P1/prep-ecs.json` (fiche : `bench/prep-ecs/README.md`), partie le
2026-11-18 à 01 h 56 UTC, commit mesuré `4979a19`, Rust 1.100.0 (DEC-118 ; `rustc` du 2026-11-09,
LLVM 23.1.5), MacBook Pro M2 Max (8 cœurs performance, 4 efficacité, 96 Gio), macOS 27.0, sur
secteur, sans alerte thermique (pression thermique nulle à chaque relevé). Profil `release` redit,
niveau `apple-m2`. 21 échantillons par cas sur trois tours (dix processus neufs par forme en A8,
cinq builds par option en D) ; médiane et écart interquartile (EIQ) ; le verdict de bruit de
chaque comparaison est celui que publie le banc (DEC-103 : un écart ne compte que s'il dépasse
deux fois le plus grand EIQ des deux séries). 18 min 12 s de mesure, plus 3 min 23 s de builds et
de pause. Cache L1 de données lu : 128 Kio ; page : 16 Kio ; 8 cœurs rapides.

**La machine n'était pas au repos** (`machine_at_rest: false`), et de beaucoup : la charge des
autres programmes était de 629 % à la lecture qui a lancé la mesure (la raison publiée,
`not_at_rest_because` ; limite du banc : 400 %) et de 549 % au relevé des conditions d'avant
(`conditions.before`), entre 376 % et 1 127 % aux relevés faits après chacun des 69 premiers
lancements, de 882 % juste avant la partie D, de 166 % juste après elle (le 70ᵉ relevé), de 167 % à
la fin ; la moyenne de charge sur une minute est montée à 41,8 pour 12 cœurs (après le lancement A7
à 4 threads du deuxième tour). La mesure a été lancée avec
`T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, comme DEC-103 le permet ; selon
l'agent qui l'a lancée, la compilation d'un autre projet tournait au départ (le relevé du banc n'y
nomme aucun compilateur Rust, mais trois processus `node` et un `tar` entre 95 et 130 % chacun).
Ce que cela change, dit à côté de chaque chiffre de ce design : les EIQ sont grands (souvent 10 à
50 % de la médiane dès 1 000 000 d'entités), beaucoup de comparaisons sont « dans le bruit », et ce
qui se lit sur plusieurs cœurs (A7, E, F à 8 threads) est le plus touché : **l'efficacité à
8 threads ne dépasse 0,39 pour aucune candidate** (T1 : 0,17 à 1 000 000 d'entités, 0,32 à
4 000 000), ce qui ne dit rien de C-4. Ne dépendent pas de la charge : les comptes d'allocations,
la mémoire résidente, l'égalité au bit près, et le code machine.

| Question | Chiffres lus (médiane, EIQ entre parenthèses ; ns par entité sauf mention) | Décision |
|----------|-----------------------------------------------------------------------------|----------|
| Q-ECS1, opérations chaudes | 22 lignes (A1, A2, A3 à quatre tailles, A7 à deux tailles et cinq nombres de threads) ; la meilleure bibliothèque est `hecs` sur chacune. **Hors des 10 % au-delà du bruit, 6 lignes** : A3 à 100 000, T1 3,04 (0,28) contre `hecs` 1,65 (0,22), 1,85 fois ; A3 à 1 000 000, 10,26 (2,05) contre 4,33 (1,54), 2,37 fois ; A3 à 4 000 000, 29,8 (6,0) contre 12,9 (3,9), 2,30 fois ; A1 à 4 000 000, 0,805 (0,094) contre 0,490 (0,080), 1,64 fois ; A2 à 4 000 000, 0,893 (0,067) contre 0,503 (0,105), 1,78 fois ; A7 à 4 000 000 sur un thread, 0,811 (0,025) contre 0,491 (0,021), 1,65 fois. Hors des 10 % dans le bruit, 8 lignes (A1 à 100 000 et 1 000 000, A2 à 1 000 000, A3 à 10 000, A7 à 1 000 000 sur 1, 4 et 8 threads, à 4 000 000 sur 2) ; à 10 % près, 8 lignes (A1 et A2 à 10 000, A2 à 100 000, A7 à 1 000 000 sur 2 et 6, à 4 000 000 sur 4, 6 et 8). Pour comparaison : T0, un simple `Vec` par type, 0,503 (0,125) sur A1 à 4 000 000 ; la forme B du design (T1-B, workers persistants) 0,448 (0,372) contre 0,384 (0,108) pour `hecs` à 1 000 000 sur 8 threads, 0,297 contre 0,296 à 4 000 000 | **DEC-114 s'applique** : T1, tel qu'il est, est plus lent de plus de 10 % sur une opération chaude. **Lu avec DEC-130** (sans seuil) : T1 est derrière `hecs` au-delà du bruit sur **10 lignes** (les 6 ci-contre, plus A1 à 10 000, 100 000 et 1 000 000, ×1,10, ×1,16, ×1,42, et A7 à 1 000 000 sur un thread, ×1,31), devant sur aucune : aucune combinaison n'est à chercher sur ces chiffres. La candidate admissible est `hecs` (§10, lecture (c) appliquée). Décidé (question 6 (a), DEC-128) : un tour d'optimisation du témoin et une seconde mesure d'abord, lus avec DEC-130 |
| Q-ECS1, changements de structure (lecture (a), 25 %) | A4, ajouter puis retirer `Mass` à 10 % des entités : à 25 % près aux quatre tailles (57,3 (4,9) ns par changement contre 48,5 (24,2) pour la meilleure, `bevy_ecs` par lot, à 10 000 ; T1 plus rapide à 1 000 000, 83,5 (35,9) contre 130,1 (29,5), au-delà du bruit). A5, créer puis détruire 100 000 entités : hors des 25 % aux quatre tailles ; au-delà du bruit pour la création à 4 000 000 (33,6 (3,6) contre 20,0 (1,7) pour la création par lot de `bevy_ecs`, 1,68 fois) et la destruction à 10 000 (64,2 (13,3) contre 24,5 (2,6) pour `hecs`, 2,62 fois). Le témoin crée une entité à la fois (le design crée par lots, §3.8) et rend tout bloc vidé au-delà du premier (le design les garde jusqu'à `trim`, §3.5) : 235 à 240 allocations par passe en A5, 0 à 2 340 en A4, contre 0 pour `hecs` en A5. En A4, à l'inverse, le tampon de commandes de `hecs` alloue en régime établi : 4 000, 40 000, 400 000 et 1 600 000 allocations par passe aux quatre tailles, plus 1 000 à 400 000 réallocations, soit **4 allocations et 1 réallocation par entité changée** ; `bevy_ecs`, aucune allocation et une réallocation tous les trois passages | lu avec DEC-130 (le seuil de 25 % disparaît) : sur la structure, les bibliothèques gagnent au-delà du bruit sur 2 lignes de A5, T1 sur aucune ; ces gains se traitent d'abord par combinaison (création par lots et blocs gardés, déjà au second tour ; application de nos changements par les `insert` et `remove` de `hecs` en cas de bascule) ; le second tour mesure un témoin qui suit le design sur ces deux points |
| Q-ECS1, A7 : la pose de la classe dans les threads de scope (question de la fiche à l'auteur de la demande) | les formes `scope` créent k − 1 threads et y posent la classe « interactive » à chaque passe ; les formes à réservoir, une fois. La pose seule (`scope-empty` moins `scope-empty-unposed`) est **dans le bruit aux dix points** : aux huit où des threads sont créés (k de 2 à 8), −1,5 à +15 µs par passe, pour des EIQ de 19 à 81 µs ; à k = 1, aucun thread n'est créé. La création des k − 1 threads, elle, coûte 31 à 115 µs par passe | **le verdict garde la pose**, comme le veut la demande (« chaque thread qui calcule ») ; tranché par l'auteur de la demande : la retirer ne change aucune ligne, puisque les lignes A7 où T1 est derrière au-delà du bruit (hors des 10 % comme sans seuil, DEC-130) sont à un thread, où aucun thread n'est créé ni posé, et que les autres restent dans le bruit. Le coût de création, que l'ordonnanceur du design ne paie pas (workers créés une fois), est publié à côté (`scope_threads_per_pass`) ; la forme B mesurée sur workers persistants l'est aussi (ligne ci-dessus) |
| Q-ECS2 | B1, 1 000 000 d'entités, blocs de 1/8, 1/4, 1/2, 1 et 2 fois le cache lu (16 à 256 Kio), puis sans blocs. A1 : 0,495 ; 0,585 ; 0,647 ; 0,570 ; 0,501 ; 0,488. A2 : 0,935 ; 0,841 ; 0,696 ; 0,623 ; 0,555 ; 0,527. A3 : 9,7 ; 10,1 ; 9,8 ; 8,2 ; 8,1 ; 8,6. A4 (ns par changement) : 71,0 ; 70,6 ; 71,1 ; 69,1 ; 73,2 ; 91,5. Lue sur les médianes, la règle donnerait la fraction 2 ; **toutes ses comparaisons sont dans le bruit** | **repli : 0,5** (64 Kio sur la machine de mesure), le défaut écrit (lecture de l'architecte, question 7) ; à remesurer avec le second tour de Q-ECS1 (DEC-128), lu avec DEC-130 : la fraction qu'aucune autre ne bat au-delà du bruit. B2 a été mesuré à cette taille |
| Q-ECS3 | B2, 1 000 000 de lignes, blocs de 64 Kio, à 1 %, 10 % et 100 % de lignes réellement changées, écrivain en ns par ligne : sans marques 0,736 ; 0,742 ; 0,753 ; tranche brute 0,798 ; 0,733 ; 0,733 ; tranche suivie 0,922 ; 0,889 ; 0,928 ; ligne par ligne 1,285 ; 2,306 ; 1,535. (1) tranche suivie ÷ tranche brute, écrivain : 1,16 ; 1,21 (dans le bruit) ; écrivain + lecteur : 1,21 ; 1,66 (dans le bruit). (2) ligne par ligne ÷ sans marques : 1,74 (bruit) ; **3,11 (au-delà du bruit)** ; 2,04 (bruit). (3) à 100 % : la tranche suivie coûte 0,195 ns de plus par ligne (1,27 fois, bruit) ; écrivain + lecteur 2,69 fois la tranche brute, au-delà du bruit. Pose `f64` avec quaternion : tranche suivie 1,04 à 1,12 fois la tranche brute (bruit) ; suites allumées à 1 % : 0,157 ns, 0,17 fois la tranche suivie | (1) la lettre de la règle (« sinon, la tranche brute reste la forme par défaut ») donnerait, sur les médianes, la tranche brute ; tout étant dans le bruit, **le design la renverse et garde la tranche suivie par défaut** (question 7, raison au §3.6) ; (2) **`ecs.change.default_tracking = chunks`**, au-delà du bruit, comme la question 3 du mainteneur le prévoyait (DEC-108) ; marques de ligne d'office pour les composants répliqués, spatiaux et `authored` (§3.6 ; 4 octets par ligne et par composant `authored`) ; (3) publié ici et au §3.6 |
| Q-ECS4 | A6, 1 000 000 d'entités. À 0 % : lecteur de T1 net de l'écrivain vide **0,77 ns par passe** (EIQ 0,49), au-delà du bruit sous 1 µs (bloc avec l'écrivain vide : 4,5 ns ; résumé par colonne de `bevy_ecs` : 6,3 ns ; `Changed<Health>` et `ChangeTracker` : 617 µs). À 1 % : T1 0,525 (0,282) contre le résumé de `bevy_ecs` 0,472 (0,055), 1,11 fois, **dans le bruit** ; `Changed<Health>` 0,733, `ChangeTracker` 0,754 | 0 % : tenu. 1 % : « au moins aussi bien » n'est pas démenti hors du bruit : **repli, la forme des marques reste** (question 7) |
| Q-ECS5 (information pour `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | E, 1 000 000 d'entités, 8 workers persistants, plages contiguës, référence commune (le même ordonnanceur sur un worker au plus grand lot minimal) : à 16 Kio, 8 blocs atteignent 95 % de l'efficacité de 16 blocs (1 : 84 %, 2 : 81 %, 4 : 86 %) ; à 256 Kio, 1 bloc dépasse déjà le plus grand (122 %) ; **tout dans le bruit** | la règle donne 8 blocs à 16 Kio et 1 bloc à 256 Kio, sans écart lisible : `task.min_blocks_per_batch` garde son défaut (1). **Référence commune** (question de la fiche à l'auteur de la demande) : retenue, c'est la lecture voulue (le coût propre des petits lots doit compter) ; l'autre lecture, une référence par lot, donne les mêmes nombres (8 et 1) |
| Q-ECS6 (information pour `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | blocs entrelacés ÷ plages contiguës : 0,87 à 1,15 selon le lot et la taille de bloc, dans le bruit partout | **plages contiguës** (la règle : sauf entrelacement plus rapide de 5 % hors du bruit ; lue avec DEC-130, sauf entrelacement plus rapide au-delà du bruit, quel que soit le gain : même réponse ici, tout est dans le bruit) |
| Q-ECS7 | C, un thread, à 1 048 576 positions, trois colonnes ÷ une colonne `DVec3` : intégration 1,10 fois plus rapide, distance 1,16, copie 0,98 ; aucune boucle à 1,3 fois. Surcoût `f64` ÷ `f32` (une colonne) : 1,67 ; 1,53 ; 1,30 (à 65 536 : 2,38 ; 1,42 ; 1,15) | **une colonne** (`[f64; 3]` par ligne), pas de disposition « champs séparés » (§3.5) ; surcoût publié (§3.12). **Lu avec DEC-130** : à 1 048 576, tout est dans le bruit, la colonne reste en place ; mais à 65 536, trois colonnes gagnent la distance au-delà du bruit (1,31 fois) : C est **remesuré au second tour**, et si chaque disposition gagne sur une boucle, la dérivation offrira les deux |
| Q-ECS8 | D, 200 types, profil dev, médiane de 5 builds. Incrémental : sans dérivation 0,093 s ; `serde` 2,31 s (0,22) ; `facet` 2,54 s (0,19) ; `bevy_reflect` 11,68 s (2,43). À froid : 0,218 ; 8,54 ; 9,53 ; 30,2 s. Par type au-dessus du témoin, incrémental : **11,1 ms** (`serde`), 12,2 (`facet`), 58,0 (`bevy_reflect`). `syn` : une version (3) avec `serde`, deux (2 et 3) et `unsynn` avec `bevy_reflect`, aucune et `unsynn` avec `facet`. Charge : 882 % juste avant la partie D, 166 % juste après | **budget : celui de `serde`**, 11,1 ms par type en incrémental sur cette machine ce jour-là ; vérifié par `bench/macros-expansion` en rapport à `serde` mesuré dans le même lancement (§6.6) |
| Q-ECS9 | A8, octets résidents par entité de `Position`, `Velocity`, `Health`, 1 000 000 d'entités, liste des handles du banc comprise (8 octets) sauf T0 : T0 28,1 ; T1 66,1 ; T1-B 66,3 ; `hecs` 52,2 ; `bevy_ecs` 111,3 (EIQ sous 0,05) | publié (§6.1) |
| Q-ECS10 | forme B ÷ T1 sans cellules, A1 sur un thread : 1,04 ; 1,02 ; 0,97 ; 1,03 (10 000 à 4 000 000) ; B1 à 64 Kio : 1,025 ; emprunts seuls ÷ boucle, nets de l'envoi, A7 : au plus 0,6 % à 4 000 000 (1 à 8 threads), −2,3 à +2,1 % à 1 000 000 ; E, nets de l'ordonnancement : 5,0 à 9,8 % à 16 Kio, −7,1 à +3,3 % à 256 Kio. **Tout dans le bruit**, et le bruit dépasse de loin le seuil de 1 % | **repli : la forme B reste** (question 7, DEC-128) ; lu avec DEC-130, le seuil de 1 % disparaît : la prise du magasin passe au nœud dès que le coût de la forme B est lisible au-delà du bruit, au second tour ou sur le banc « emprunts » de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, sur une machine calme |
| Q-ECS11 | F, 1 000 000 et 4 000 000 de lignes : (b) **identique au bit près** dans les quatre configurations et les deux écritures ; un thread, ns par ligne : (a) en suite 0,90 à 0,94 ; (b) niveau par niveau 0,115 à 0,137, **0,13 à 0,15 fois (a)**, au-delà du bruit ; (b) par moitiés récursives 5,0, 5,4 à 5,6 fois (a). Erreur relative à la somme exacte : (a) 2,9·10⁻⁸ et 1,7·10⁻⁷ (1 000 000, deux tailles de bloc), 9,0·10⁻⁶ et 1,0·10⁻⁵ (4 000 000) ; (b) 2,3·10⁻⁷ et 7,5·10⁻⁷. `faddp` n'apparaît pas : `ld2.4s` puis `fadd.4s` (code machine relevé sur `c07be57` en Rust 1.99.1) | **`ReduceInOrder` = (b) niveau par niveau** ; l'écriture par moitiés récursives est écartée (§11) ; erreurs publiées |

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites, au mainteneur
de les confirmer ; §13, questions 6 et 7, confirmées par le mainteneur, DEC-128) :

- **« Dans le bruit ».** Les règles de Q-ECS2, Q-ECS4 (à 1 %) et Q-ECS10 n'ont pas de repli écrit
  pour des comparaisons toutes dans le bruit ; celle de Q-ECS3 (1) en a un, « sinon, la tranche
  brute reste la forme par défaut », qui, appliqué aux médianes, donnerait la tranche brute. DEC-103
  demande d'appliquer une règle de repli au lieu de trancher sur le chiffre ; ce design lit : **le
  défaut qu'il écrit déjà reste**, faute d'écart lisible (½ du cache, tranche suivie par défaut,
  forme des marques, forme B), et chacun de ces points se remesure au second tour. Pour Q-ECS3 (1),
  c'est **prendre le contre-pied de la lettre** de la règle : le design le fait parce que la tranche
  brute par défaut ferait payer les objets immobiles en aval (§3.6), et le soumet tel quel au
  mainteneur (question 7 ; réponse (a), DEC-128 : défauts gardés, remesurés au second tour). Lus sur les seules médianes, les quatre basculeraient (fraction 2,
  tranche brute par défaut, forme des marques revue, prise du magasin au nœud).
- **Q-ECS1, lecture (c).** DEC-114 ne dit pas si le témoin s'optimise avant la bascule ; ce design
  le proposait, une fois (question 6) ; le mainteneur l'a retenu (DEC-128). Le banc donne une raison de le faire : trois des causes
  probables tiennent au témoin plutôt qu'au design (ci-dessous).
- **Q-ECS3 (2)** compare l'écriture ligne par ligne, scalaire, avec une branche par ligne, à
  l'écriture sans marques, vectorisée : une part de l'écart tient à la branche, pas à la marque.
  La conclusion ne change pas si on la lit sur la tranche suivie, qui pose aussi les marques de
  ligne et se vectorise : 1,20 à 1,25 fois l'écriture sans marques (dans le bruit). Elle est donc
  appliquée ; lue avec DEC-130, elle tient sur la seule ligne au-delà du bruit (3,11 fois à 10 %),
  sans seuil.
- **Q-ECS10, « à la taille retenue »** : E n'a mesuré que 16 et 256 Kio ; la règle se lit sur B1 à
  64 Kio et sur A7, à la taille par défaut.

**Le second tour de `prep-ecs` (DEC-128).** Consigne détaillée pour l'agent de mesures : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Second tour (DEC-128) ». Un agent de mesures optimise le témoin
T1 dans `bench/prep-ecs/` (code du banc, aucun `unsafe`), sur les pistes que la mesure désigne, qui
sont des hypothèses : (1) **lecture par handle** : préparer une fois par exécution, pour la requête,
la table archétype → blocs de la colonne, comme la vue préparée de `hecs`, pour retirer des accès
dépendants ; (2) **parcours de très grands archétypes** : des blocs plus grands (B1 le suggère, dans
le bruit), ou les blocs d'une colonne rangés côte à côte dans des allocations de plusieurs blocs,
découpées en tranches par la bibliothèque standard, pour que la lecture anticipée du processeur ne
reparte pas à chaque bloc ; (3) **création et destruction** : créer par lots comme le design
(`CreationBatch`, application groupée par magasin, §3.8) et garder les blocs vidés jusqu'à `trim`
(§3.5). Puis il remesure A1 à A5, A7 et B1 (et B2, E, Q-ECS10 si la fraction change), et compte
les allocations de `hecs` appliqué par ses `insert` et `remove` directs, la forme qu'aurait la
bascule (A4, A5), sur une
machine aussi calme que possible ; il remesure aussi Q-ECS2, Q-ECS3 (1), Q-ECS4 à 1 % et Q-ECS10
(question 7, DEC-128), et C (Q-ECS7, rouvert par DEC-130). Ce qui en sort s'applique sans revenir
au mainteneur (DEC-128, lu avec DEC-130) : si `hecs` est plus rapide que notre témoin au-delà du
bruit (DEC-103) sur une opération courante (A1, A2, A3, A7), quelle que soit la taille du gain, le
seul stockage est `hecs`, **sauf si une combinaison garde les gains des deux** (si notre témoin
gagne lui aussi, au-delà du bruit, sur d'autres lignes) : l'architecte la conçoit alors dans ce
design, et elle est représentée avec lui ; si rien n'est lisible au-delà du bruit en faveur de
`hecs`, le nôtre reste. Les gains de `hecs` sur la seule structure (A4, A5) se traitent par
combinaison. Le banc publie, pour chaque ligne, le rapport, les deux écarts interquartiles et le
verdict « au-delà du bruit » ou non. **Depuis DEC-223, ce design n'attend plus ce second tour** :
il est validé avec les défauts écrits au §13 (« Points à trancher par la mesure », TM-E1 à TM-E6) ;
les résultats du second tour s'y reportent par précision, et le code part dès la validation.

Tests unitaires : table des entités (entités en attente, blocs, générations),
archétypes et arêtes, colonnes par blocs (croissance sans déplacement, retrait par échange à
travers les blocs, blocs de réserve), magasin par clé, commutateurs (saut des blocs éteints),
versions et rebasage, requêtes (correspondance incrémentale), plan d'application (alignement
des lignes entre magasins après une suite aléatoire de changements, comparé à un modèle
naïf), journal de structure (trou signalé), table de hiérarchie (segments reconstruits après
rattachement et détachement), propagation (comparée à un calcul récursif naïf), réflexion (chaque attribut, chaque genre, empreinte de forme).

**Les tests nommés, et leur lot** (fichiers `crates/t3dd_ecs/tests/l<n>_*.rs` ; les tests de
compilation refusée sont des exemples de documentation `compile_fail` du module du lot) :

| Test | Ce qu'il tient | Lot |
|------|----------------|:---:|
| `storage_share_is_not_clone`, `storage_binding_is_not_clone` | la part de stockage et la liaison ne se copient pas (§3.9, D1) | L3 |
| `storage_binding_refused_in_step`, `step_refused_while_binding_open` | une `StorageBinding` demandée dans un pas est refusée (`ShareInStep`) ; un pas ne s'ouvre pas tant qu'une liaison vit : le monde sait qu'il est dans un pas avec `written_in` | L4 |
| `abandoned_step_leaves_step_state` | après `abandon_step` sur un pas ouvert, `storage_binding()` réussit, les enregistrements différés et les commandes envoyées du pas sont jetés, les voies gardent leur capacité ; hors d'un pas, l'appel ne change rien (précision du 2026-11-19) | L4 |
| `one_share_per_bound_node`, `bind_wrong_value_refuses_graph`, `storage_shares_released_with_graph` | une part par nœud lié qui atteint le stockage ; une valeur de liaison fausse refuse le graphe entier ; retirer le graphe rend toutes les parts : il faut des nœuds et un graphe | L6 |
| `newborn_track_graphs_bind_to_reserved_world`, `graph_for_other_world_refused` | les deux graphes d'une piste qui naît, compilés pour une identité réservée avant le monde, se lient au monde créé par `with_reserved_id` ; un graphe compilé pour une autre identité est refusé (`ecs.bind_wrong_value`) | L6 |
| `identity_taken_refused`, `dangling_is_always_stale`, `reserve_is_deterministic` | identités, sentinelle, réservation en bloc (§3.3) | L3 |
| `layout_fingerprint_ignores_machine`, `content_fingerprint_ignores_modules` | empreintes (§3.16) | L3 |
| `written_in_cases`, `written_in_allocates_nothing` | « le pas a-t-il écrit ? » (§3.6) | L4 |
| `rebase_loses_nothing`, `tracked_write_marks_only_changes` | rebasage, marquage | L4 |
| `same_world_any_machine` | invariance : deux tailles de bloc, 1, 2, 3, 8, 64 participants, dix graines de mélange (§3.8) | L5 |
| `same_world_one_and_eight` | la version courte de la précédente, lancée par `tools/check.sh` à chaque lot (1 et 8 participants, une taille de bloc) | L5 |
| `apply_plan_allocates_nothing`, `store_replay_allocates_nothing`, `drain_sent_commands_allocates_nothing` | zéro allocation des nœuds chauds d'application, en régime établi | L5 |
| `sent_commands_keep_key_order`, `log_overflow_keeps_step_readers_exact`, `creation_batch_never_cuts_groups` | commandes des systèmes, journal, chargement en masse | L5 |
| `event_commands_round_trip` | `world.event.list`, `read`, `add` (B1 de la relecture) | L8 |
| `run_system_alone_matches_graph` | un système seul, sans ordonnanceur (§3.9) | L6 |
| `propagation_forms_agree`, `propagation_allocates_nothing` | les deux formes de propagation, au bit près ; zéro allocation | L7 |

Exemple : `examples/p1-simulation`, partagé par les designs de P1 ; ce design y apporte le
monde, quelques composants et systèmes témoins (mouvement, hiérarchie, créations et
destructions), et les commandes `entity.*`, `component.*`, `world.*`, `system.*`.

### Tests et bancs de la troisième passe

| Point | Cas | Test ou banc (lot) | Attendu |
|-------|-----|--------------------|---------|
| éditeur (§3.22.7) | un champ `entity_ref` sans attribut ; un type avec `category` et trois champs ordonnés ; le catalogue exporté relu ; trois mondes d'aperçu | `editor_attributes_in_descriptor`, `exported_catalog_round_trips`, `exported_catalog_ignores_keys` (L2), `preview_worlds_share_nothing` (L3) | `multi_edit = false` d'office ; ordre et sections relus ; même empreinte, aucune clé ; aucune lecture croisée |
| export web, les deux chemins (§3.22.8) | le script d'invariance à 0 worker ; un fait synthétique « la mémoire ne se rend pas » et un `World::trim` | `same_world_zero_workers` (L5), `trim_keeps_reserve_when_memory_never_shrinks` (L3) | même empreinte qu'à 1 à 64 participants ; réserve gardée, dépassement du budget seul vidé |
| objets générés (§3.22.4) | 10⁴ identités tirées à valeurs publiées, sur arm64, x86-64 et WebAssembly | `generated_id_same_any_machine` (L3) | mêmes 128 bits partout |
| clé de cellule (§3.22.1) | conversions entre largeurs et depuis un entier ; texte de 10⁶ clés tirées ; tri sur arm64 et x86-64 | `cell_key_no_implicit_conversion` (compilation refusée), `cell_key_text_roundtrip`, `cell_key_orders_same_any_machine` (L3) ; `prep-monde-cle` | aucune conversion implicite ; aller-retour exact ; même ordre partout |
| origine « cellule » (§3.22.2) | un faux service de cellules ; un lot de 1 000 entités coupé à 100 lignes par pas ; un retour avant son entrée ; la cellule retirée du service | `cell_batch_origin_reaches_observer`, `cell_batch_cut_by_counts_same_any_machine` (L5) ; `cell_batch_does_not_raise_floor`, `cell_batch_rewound_and_replayed`, `rollback_refused_when_cell_unavailable` (L10, avec `frame-L9`) | l'observateur reçoit la cellule et la version ; mêmes coupes à 1 et N participants ; plancher inchangé ; même empreinte après la rafale ; refus nommé |
| interface (§3.22.3) | 1 000 enfants posés dans le désordre ; 10 000 lignes dont aucune puis 1 % changées ; un type d'interface déclaré `predicted` ; un arbre de 10 000 éléments fermé par sa racine | `ordered_relation_keeps_sibling_order` (L5), `changed_rows_reads_nothing_when_unchanged` (L4), compilation refusée `ecs.ui_type_predicted` (L6) ; cas « arbre » de `prep-ecs-masse` | frères dans l'ordre de la clé ; zéro ligne lue sans changement, 100 lues à 1 % ; refus nommé ; une destruction, tout l'arbre parti au même point |
| effets (§3.22.5) | un système prédit émet une naissance d'effet au pas 50 ; retour au pas 45 et rafale | `presentation_event_same_key_after_resim` (L10) | la même clé est émise de nouveau ; aucune particule dans le monde ni dans la photo |
| code de jeu (§3.22.6) | regel avec les mêmes types sous de nouvelles clés, 10⁵ entités ; photo complète sans l'option `rollback` | `reload_same_layout_loses_no_entity` (L6) ; `full_photo_without_rollback_option` (L10, crate construite avec `full-photo` seul) ; `bench/ecs-instantane` à 10³, 10⁵, 10⁶ entités | mêmes empreintes `content` et `layout`, aucune requête vide ; la photo complète compile et remet sans le code du retour |

### Questions ouvertes des fiches de bancs : réponses (seconde passe)

Les fiches de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (commit `5ba746a`) posent six questions à ce
design. Les réponses, à reporter dans les fiches par l'agent qui conduit le chantier :

| Question de la fiche | Réponse | Pourquoi |
|----------------------|---------|----------|
| 1. B2 `prep-ecs-masse` : les « trois formes d'archétype » | **la lecture de la fiche est retenue** : (a) un archétype entier visé par le filtre ; (b) une part d'un archétype (la moitié des lignes, par un composant de filtre) ; (c) plusieurs archétypes (quatre, chacun en partie) | ce sont les trois chemins de §3.19 : le chemin par bloc d'un archétype entier, le chemin ligne par ligne, et le dépliage sur plusieurs archétypes dans l'ordre de la requête |
| 2. B3 `prep-ecs-photo-grain` : blocs fixes ou fractions du cache ; nombre de lignes | **fractions du cache L1 de données lu** : ⅛, ½ et 2 fois (sur la machine de mesure du moment : 16, 64 et 256 Kio) ; **10⁶ lignes**, comme A6 (proposition de la fiche retenue) | la taille de bloc suit la règle de §3.5, lue au démarrage (DEC-105, DEC-148) : un nombre fixe ne dirait rien d'une machine à 48 Kio de cache |
| 3. B4 `prep-ecs-groupes` : n de la phase ; forme de la hiérarchie | **n = 4 et n = 16** : 4 est le cas du test `family_cadence_spreads_by_phase` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (une décision à 30 Hz pour un pas à 120), 16 une perception lente (7,5 Hz) ; hiérarchie : des arbres complets à **quatre enfants par nœud**, de profondeur d = 1 à 6, autant d'arbres qu'il faut pour 10⁶ entités | deux cadences que les études des PNJ et de l'animation citent ; une forme régulière rend la mesure par niveau lisible |
| 4. B5 `prep-ecs-xarch` : test de CI et maquette ; qui ajoute le travail de CI ; quel moteur WebAssembly | **les deux, comme recommandé** : la maquette en bibliothèque standard part avant la porte ; le test réel est un test de CI, écrit à `ecs-L5` (maths de `t3dd_math`, `core-L2`) et complété à `ecs-L10` (empreintes après retour). Le travail de CI (arm64, x86-64, `wasm32-wasip1`) est ajouté par le lot qui tient la CI, `core-LT` (demande à l'autre architecte) ; moteur d'exécution **`wasmtime`**, lancé comme exécuteur de la cible par Cargo (`CARGO_TARGET_WASM32_WASIP1_RUNNER`), outil de CI, jamais lié au moteur | le test demande `t3dd_math` et le monde ; `wasmtime` est le moteur de référence de la Bytecode Alliance, sous Apache-2.0 avec l'exception LLVM, dans la liste blanche |
| 5. B8 `prep-ecs-positions` : si la cellule entière plus décalage gagne | **rouverte par précision, jamais d'office** (recommandation retenue) : le gain au-delà du bruit (DEC-130) ouvre une précision de ce design, qui pèse aussi l'exactitude et la forme du document | changer la forme canonique des positions touche la scène, le réseau et la physique : une décision, pas un effet de banc |
| 6. `prep-grande-maquette` : règle, part projetée, hiérarchie, distances | **la lecture de la fiche est retenue** : part projetée 1, 10 et 100 % ; des racines et trois niveaux ; caméra à 1 m, 100 m et 10 km de l'objet ; règle : G1 publié, le levier (« pas de `GlobalPlacement` à part pour une racine immobile ») proposé à la précision s'il réduit la mémoire par entité sans ralentir la propagation au-delà du bruit ; G2 : la forme (a), différence en `f64` puis `f32`, sous une ULP de la distance relative, sinon défaut revu avant la porte ; garde-fou : une taille dont l'estimation passe le quart de la mémoire physique lue est refusée et dite | la règle compte des octets, pas une durée ; aucune mémoire de machine supposée (DEC-148) |

### Questions ouvertes de la fiche de `prep-monde-cle` : réponses (troisième passe)

La fiche (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, section `bench/prep-monde-cle/`) pose six
questions à ce design :

| Question de la fiche | Réponse | Pourquoi |
|----------------------|---------|----------|
| 1. Rangement des coordonnées signées | **décalé**, comme la maquette (§3.22.1) : chaque champ range sa valeur plus la moitié de sa plage ; jamais le complément à deux | l'ordre du mot devient celui des coordonnées, si bien que des cellules voisines dans le monde le sont dans la table ; le parcours par plage de voisins en dépend |
| 2. La valeur rangée avec la clé | **une plage de blocs, deux `u32` (premier bloc, nombre de blocs), 8 octets**, pas un seul `u32` (§3.22.1) | l'index de §3.19 sert à parcourir un groupe : une plage suffit, sans seconde lecture ; la fiche mesure K1 et K2 avec cette case de 8 octets |
| 3. Jeux de clés et forme d'accès | **la proposition de la fiche est retenue** : jeux S (surface), V (volume), H (hiérarchie), rayon r = 8 cellules, vitesses 0,1 et 2 cellules par pas | à 64 m de côté, r = 8 couvre environ 500 m autour du joueur, la portée de la simulation d'un monde ouvert ; les deux vitesses encadrent la marche et un véhicule rapide |
| 4. K5, les cellules qui entrent et qui sortent | **mesurée et publiée**, comme la fiche le propose ; si la table de hachage gagne sur K5 seul, ce design cherche une combinaison (par exemple une fusion par lot de pas), il ne change pas de structure pour K5 seul | la mise à jour se fait hors du pas (le service des cellules de P6), et l'index se lit bien plus souvent qu'il ne change |
| 5. La mémoire décide-t-elle de Q-MC2 ? | **non** : K2 est publiée ; DEC-130 tranche sur la vitesse ; si la table de hachage gagne la vitesse au prix de plusieurs fois la mémoire, la précision le dit et la question va au mainteneur | l'index n'a pas de budget à lui ; ses octets comptent dans `memory.budget_bytes` comme toute réserve du monde (§3.22.8) |
| 6. « Tableau » | **la table triée de §3.19** ; la grille dense reste un **témoin pour information**, pas une candidate | l'index sert tout le monde chargé, creux et sur plusieurs niveaux ; une fenêtre dense qui suit le joueur est une affaire du streaming de P6, qui la bâtira au-dessus de l'index si son propre banc le justifie |

