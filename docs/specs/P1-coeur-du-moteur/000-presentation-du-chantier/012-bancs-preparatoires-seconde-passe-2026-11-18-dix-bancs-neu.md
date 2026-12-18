# ecs — Seconde passe (2026-11-18) : dix bancs neufs … Questions ouvertes de la seconde passe (`ecs.md`)
Index : [ecs.md](010-bancs-preparatoires-ecs.md)

## Seconde passe (2026-11-18) : dix bancs neufs

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6, §3.9, §3.12, §3.17.2, §3.18 à §3.21,
§8, §9, §12 et §14 (seconde passe, DEC-151, T-ECS-1 à T-ECS-9, DEC-181), sur l'étude
`docs/specs/000-etudes/004-core-modele-objet/etudes/etude-p1-ecs.md` §7 (B1 à B9) et sur `etude-usages-hors-jeu.md` §3.2 et §12 (B3).
**Ce qui précède ne change pas** : `prep-ecs` et son second tour gardent leurs questions et leurs
règles. Aucun chiffre ci-dessous n'est une mesure. Le design se retouche peut-être en ce moment : la
fiche suit le texte lu le 2026-11-18 ; un écart avec une version plus récente se signale à
l'architecte, il ne se corrige pas ici.

### Contraintes propres à ces bancs

- **Celles de la seconde passe** de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md` (« Contraintes
  communes de la seconde passe »), et celles du premier tour de cette page : toolchain 1.100.0,
  `apple-m2`, `criterion` ou `divan`, projet Cargo autonome hors du workspace, `#![forbid(unsafe_code)]`.
- **Machine au repos** (`ecs.md` §14 : « un à la fois, machine au repos ») ; pour B8, **aucun chiffre
  n'est retenu sans machine au repos** (étude, §7) : un lancement sous charge se publie comme
  indicatif et se refait.
- **Aucune logique du moteur.** Comme le témoin T1 du premier tour, chaque mécanisme du design que ces
  bancs comparent (version de type, emprunt de magasin, magasin de paires, groupes, photo par bloc,
  opérations en masse) s'écrit en **maquette la plus courte**, en Rust sûr, d'après les phrases du
  design qui le décrivent ; jamais le code d'une crate. La maquette T1 corrigée du second tour de
  `prep-ecs` peut servir de base (le partage de code passe par un dossier commun sous `bench/`, comme
  `bench/shared`), sans que ces bancs deviennent une partie de `prep-ecs`.
- **Un projet par nom** (les noms sont ceux du design et de l'étude), chacun sa commande et son JSON
  dans `bench/resultats/P1/` ; ils se construisent et se mesurent l'un après l'autre, et chaque dossier
  de build s'efface après sa mesure versée (DEC-131).
- **Nombres de threads** : de 1 au nombre de processeurs logiques **lu** (DEC-148) ; le résultat écrit
  le plus grand nombre atteint (12 sur la machine de mesure, « ce qui ne dit rien de 96 », étude, §7).

### B1 — `bench/prep-ecs-contention/` (T-ECS-1)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.6, §3.9 (« L'emprunt du magasin, une fois par nœud »), §9 (`ecs.borrow.per_task`), §12 ; étude B1 (R1) |
| **Informe** | `ecs-L4` (version de type lue avant d'être écrite) ; `ecs-L6` (emprunt par nœud, option de build `borrow-per-task` en repli) |

**Question tranchée.** Quand toutes les tâches d'un nœud écrivent le même type, que coûte la ligne de
cache que chacune écrit, et les deux remèdes du design gagnent-ils : lire la version de type avant de
l'écrire (l'écrire seulement si elle diffère), et prendre l'emprunt partagé du magasin **une fois par
nœud** au lieu d'une fois par tâche ?

**Formes.** Version de type : (a) écrite par chaque tâche ; (b) lue puis écrite seulement si elle
diffère ; (c) une case par participant, fusionnée à la barrière. Emprunt du magasin : (d) pris et
rendu par chaque tâche (deux écritures atomiques sur le compteur du magasin, la forme B du premier
tour) ; (e) pris une fois au plan du nœud, rendu à sa fin, les tâches n'empruntant que leurs blocs.

**Charges.** Un nœud de 64 tâches qui écrivent un même type (valeur du design, §12) ; tâches d'un bloc
et de 64 blocs (étude) ; threads persistants (comme T1-B), de 1 à tous les processeurs logiques ; la
taille de bloc par défaut du design (½ du cache L1 de données lu).

**Mesures.** Temps d'un nœud (p50, p99) et d'une tâche ; part du temps passée hors du travail utile ;
versions écrites par nœud et par type (compteur, attendu : une en (b) et en (e)).

**Règle de décision, écrite avant la mesure** (étude, lue avec DEC-130) : une forme est retenue si elle
est la plus rapide **au-delà du bruit à tous les nombres de threads** ; si aucune ne l'est partout,
les formes en place du design restent ((b) et (e) : choisies pour les machines de beaucoup de cœurs,
que celle-ci ne montre pas) et se remesurent ; si (d) bat (e) au-delà du bruit à certains nombres de
threads seulement, l'architecte cherche la combinaison (DEC-130). Le résultat publie le nombre de
threads atteint.

**Conçu, non mesurable ici.** 64 cœurs et plus ; plusieurs domaines de cache ou nœuds mémoire ;
x86-64 (ligne de cache et cohérence d'un autre fabricant).

### B2 — `bench/prep-ecs-masse/` (T-ECS-3)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.19 (« Opérations en masse, au niveau du bloc ») ; étude B2 (R3) |
| **Informe** | `ecs-L5` (opérations en masse et leurs chemins par bloc) |

**Question tranchée.** Détruire, ajouter ou retirer un marqueur ou un composant, créer N entités : la
forme « en masse par requête », avec les chemins rapides du design (blocs d'un archétype entier
rendus à la réserve sans échange ; colonne qui change d'archétype pour un marqueur quand l'archétype
d'arrivée est vide ; création par tranches de bloc), bat-elle les mêmes opérations entité par entité ?

**Charges.** 10⁵ et 10⁶ entités ; trois formes d'archétype (étude ; **question ouverte n° 1**) ; un
marqueur (type sans taille) et un composant de 16 octets ; chaque opération en un seul pas.

**Mesures.** ns par entité touchée ; **temps du pire pas** (toute la masse dans un pas, publié) ;
allocations par passe en régime établi (attendu : 0, comme le test `bulk_allocates_nothing`) ;
empreinte du monde obtenu, comparée à celle de la forme par entité (contrôle hors chronométrage).

**Règle de décision, écrite avant la mesure** (étude, DEC-130) : la masse est retenue si elle est plus
rapide au-delà du bruit ; dans le bruit, elle reste (c'est la forme du design) et se remesure ; si la
forme par entité gagne au-delà du bruit sur un cas, l'architecte combine (le chemin par entité pour ce
cas). Le temps du pire pas est publié sans seuil.

### B3 — `bench/prep-ecs-photo-grain/` (T-ECS-5)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.17.2 (« La ligne ou le bloc, choisi par une part étalonnée »), §9 (`ecs.rollback.block_copy_margin`), §12 ; étude B3 (R5) |
| **Informe** | `ecs-L10` (photo par bloc ou par ligne, étalonnage, photo complète) ; le défaut 1 de `ecs.rollback.block_copy_margin` |

**Question tranchée.** Pour la photo d'un pas, laquelle coûte le moins selon la part de lignes
changées : ranger ligne par ligne, copier le bloc, choisir par bloc (l'hybride : une entrée de bloc si
`part × c_ligne > marge × c_bloc`, `c_ligne` et `c_bloc` étalonnés au démarrage sur un bloc
synthétique), ou copier tout ?

**Charges.** Lignes changées à 0,1, 1, 10, 50 et 100 % (valeurs du design, §12), réparties dans tous
les blocs ; blocs de 16, 64 et 256 Kio (valeurs du design ; ce sont, sur la machine de mesure, ⅛, ½ et
2 fois le cache L1 de données lu — **question ouverte n° 2**) ; dix pas de suite à 100 % ; un nombre
de lignes que le design ne donne pas (**question ouverte n° 2**, proposé : 10⁶, comme A6).

**Mesures.** Temps de la photo et du retour (p50, p99) ; octets rangés par pas ; temps de
l'étalonnage ; résultat du retour identique au bit près quelle que soit la forme (contrôle hors
chronométrage, comme `photo_forms_agree`) ; pour information, l'hybride aux marges 0,25, 0,5, 2 et 4
(bornes du réglage).

**Règle de décision, écrite avant la mesure** (`ecs.md` §3.17.2, DEC-130) : l'hybride (marge 1) reste
s'il n'est battu **nulle part** au-delà du bruit ; si une forme gagne partout, elle reste seule, par
amendement ; si chacune gagne quelque part sans que l'hybride suive, l'architecte cherche la
combinaison (une autre marge ne change de défaut que par amendement). Le cas à 100 % doit marcher
(toutes les entrées sont des entrées de bloc).

### B4 — `bench/prep-ecs-groupes/` (T-ECS-4)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.19 (« Regrouper par clé, parcourir un seul groupe »), la phase d'une famille (« B4 dit laquelle coûte le moins »), §14 (L7) ; étude B4 (R4) |
| **Informe** | `ecs-L3`, `ecs-L4` (groupes, `Query::groups`, `Query::group`) ; `ecs-L7` (la profondeur comme clé de groupe, **seulement si** ce banc le justifie) |

**Question tranchée.** Parcourir un seul groupe d'une clé coûte-t-il moins que parcourir tout
l'archétype en filtrant ? La profondeur dans la hiérarchie vaut-elle une clé de groupe pour la
propagation ? La phase d'une famille (« un pas sur n ») se range-t-elle mieux par une clé de groupe
ou par une colonne dense d'un octet comparée ligne par ligne ?

**Charges.** 10⁶ entités en 1 000 cellules (la cellule est la clé) : un groupe, quelques groupes, tous
les groupes un à un, face au parcours filtré ; une hiérarchie de profondeur 1 à 6, propagée niveau par
niveau avec la profondeur en clé, face au parcours filtré par profondeur ; une phase « un pas sur n »
(n : **question ouverte n° 3**) sous les deux formes.

**Mesures.** ns par entité visitée et par passe ; coût d'un changement de groupe (une ligne déplacée) ;
place perdue dans le dernier bloc de chaque groupe.

**Règle de décision, écrite avant la mesure** (`ecs.md` §3.19, DEC-130) : `group_by` est gardé s'il
gagne au-delà du bruit, sinon retiré par amendement ; la profondeur devient la clé de la propagation
seulement si elle gagne au-delà du bruit (`ecs-L7`), sinon rien ne change ; pour la phase, les deux
formes restent offertes au choix du module, et le banc dit laquelle coûte le moins (publié, pour la
documentation).

### B5 — `bench/prep-ecs-xarch/` (T-ECS-6) : un test de CI, pas un banc de vitesse

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.20, §3.21, §8, §12 (« identité entre architectures ») ; étude B5 (R6) |
| **Informe** | tout type `predicted` ou `replicated` : un échec est **bloquant** |

**Question tranchée.** Après 100 pas du script d'invariance, avec les seules fonctions de `t3dd_math`,
les empreintes par composant sont-elles égales au bit près sur arm64, x86-64 et WebAssembly ?

**Ce qui ne peut pas être préparatoire.** Le test demande `t3dd_math` et le script d'invariance du
monde : du code du moteur, qui n'existe qu'après les lots (`core-L2`, lots de `ecs.md`). Il vit donc en
CI, après eux (question ouverte n° 4). Ce qui peut se faire avant la porte, sans code du moteur : une
**maquette** en bibliothèque standard qui intègre des positions `f64` avec les seules opérations que
la norme IEEE 754 arrondit exactement (addition, soustraction, multiplication, division, racine carrée,
sans multiplication-addition fusionnée), puis les mêmes avec les fonctions de la bibliothèque standard
(`sin`, `cos`, `exp`, `ln`, `powf`, `mul_add`) ; empreintes comparées entre les trois cibles. Elle
montre que la première famille est identique et dit lesquelles de la seconde diffèrent : c'est ce qui
justifie la liste fermée que la dérivation refuse (§3.21).

**Règle de décision, écrite avant la mesure** (étude, design) : un bit d'écart sur le test réel bloque
tout type `predicted`. Maquette : la première famille doit être identique au bit près sur les trois
cibles (sinon, défaut de la prémisse, revu avant la porte) ; les écarts de la seconde famille sont
publiés.

**Conçu, non mesurable ici.** x86-64 : seulement en CI ou sur une machine x86-64 (une traduction
d'instructions sur la machine de mesure ne vaut pas preuve, DEC-148) ; WebAssembly : par un moteur
d'exécution WebAssembly, en CI de préférence (question ouverte n° 4).

### B6 — `bench/prep-ecs-simd/` (T-ECS-7) : un constat du code machine

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.21, §8 (« largeur des instructions vectorielles ») ; étude B6 (R7) |
| **Informe** | la ligne T-ECS-7 du design (constat) ; aucune forme du code ne dépend de ce banc |

**Question tranchée.** Les boucles de bloc — tranche brute, tranche suivie, pose de positions `f64`,
somme par paires — se vectorisent-elles pour x86-64 au niveau de base (SSE2) et au niveau x86-64-v3
(AVX2), sans `unsafe` ni `target_feature` dans le code ?

**Méthode.** Les mêmes boucles en Rust sûr (celles du premier tour, B2 et F), compilées sans
exécution pour une cible x86-64 aux deux niveaux (`-C target-cpu=x86-64` et `x86-64-v3`) et pour
aarch64 (`apple-m2`), code machine émis (`--emit asm`) ; par boucle, le compte des instructions
larges (registres de 128 et de 256 bits sur x86-64, NEON sur aarch64, addition de voisins par paires).
La compilation croisée se fait sur la machine de mesure ; elle demande la cible x86-64 du compilateur
(de la place sur le disque, retirée après, DEC-131).

**Règle de décision** (étude) : un constat, publié par boucle et par niveau ; une boucle sans
instruction large est signalée à l'architecte, avec le code machine en cause (extrait dans le
résultat, le reste effacé). Aucune vitesse n'est publiée pour x86-64.

**Conçu, non mesurable ici.** La vitesse sur un PC (aucune machine x86-64).

### B7 — `bench/prep-ecs-relations/` (T-ECS-2)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.18 (liens entre entités) ; étude B7 (R2) |
| **Informe** | `ecs-L3` (magasin de paires et ses index), `ecs-L5` (`relate`, `unrelate`, nettoyage au nœud de plan) |

**Question tranchée.** Le magasin de paires hors archétype, avec son index inverse et le nettoyage au
point d'application, coûte-t-il moins qu'un lien qui fragmente (une paire, un archétype), pour poser
les liens, trouver les sources d'une cible et nettoyer quand la cible meurt ?

**Charges.** 10⁵ entités qui visent la même cible, puis la cible détruite (étude), sous les règles
`remove` et `destroy_source` de `ecs.relation.on_target_destroyed` (§9 ; `keep_dangling` ne nettoie
rien, publiée pour information).

**Mesures.** Temps de pose des 10⁵ liens, de la liste des sources, du nettoyage ; nombre d'archétypes
créés ; mémoire ; allocations par passe.

**Règle de décision, écrite avant la mesure** (`ecs.md` §3.18, DEC-130) : le magasin de paires est
gardé s'il gagne au-delà du bruit ; s'il perd sur un point, on combine ; dans le bruit, il reste (forme
du design, qui ne fragmente pas les archétypes) et se remesure.

### B8 — `bench/prep-ecs-positions/` (suite de Q-ECS7)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.12, §8 (ligne « Cellules entières plus décalage `f32` »), §12 ; étude B8 |
| **Informe** | `ecs-L2` (une disposition « champs séparés » offerte par la dérivation, ou non) ; `ecs-L7` (propagation) |

**Question tranchée.** Les positions du monde en `f64` : une colonne (`[f64; 3]` par ligne, la forme
en place), trois colonnes, ou une cellule entière (`i64` × 3) plus un décalage `f32` — laquelle est la
plus rapide, boucle par boucle ?

**Charges.** Intégration, distance à un point avec comptage sous un seuil, propagation (parent ×
local), publication (positions `f32` relatives à la caméra écrites dans un tampon contigu, comme M9
de `prep-maths` et C3 du premier tour) ; 65 536 et 1 048 576 positions ; un thread. Exactitude de la
forme cellule face à `f64` (écart maximal, en mètres et en ULP), publiée.

**Règle de décision, écrite avant la mesure** (étude, DEC-130 ; Q-ECS7 relue) : sur **chaque boucle**,
la forme la plus rapide au-delà du bruit ; si elles se partagent les boucles, la dérivation offre deux
formes au choix du composant, avec un défaut mesuré ; dans le bruit, une colonne. La forme cellule est
**comparée, pas une forme du design** : **question ouverte n° 5**.

### B9 — `bench/prep-ecs-classique/` (T-ECS-9)

| | |
|---|---|
| **Demandé par** | `ecs.md` §8 (T-ECS-9), §12 ; étude B9 |
| **Informe** | rien n'est décidé : un point de référence avec la littérature |

**Question tranchée.** Où se placent nos mesures face aux charges classiques des bancs d'ECS publiés ?

**Charges.** Les charges de `ecs_bench_suite` (l'étude en nomme six : insertion de 10 000 entités,
parcours simple, parcours fragmenté, ordonnancement, calcul lourd, ajout et retrait ; la septième et
les paramètres de chacune se relèvent dans son dépôt à l'écriture du banc, avec sa licence : on
reprend ses charges, pas son code, sauf licence admise) ; candidates : `bevy_ecs` 0.20.1, `hecs`
0.11.2, la maquette T1 corrigée du second tour de `prep-ecs`, et le témoin « `hecs` + nos marques »
(T-ECS-9).

**Règle** : **aucun seuil** ; le tableau est publié (étude, §7).

### `bench/prep-grande-maquette/` (DEC-181 ; B3 de l'étude des usages hors jeu)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.20 (« Un monde ne contient pas tout un document »), §12 ; `scene.md` §3.20 (charge différée), §12 ; étude `etude-usages-hors-jeu.md` §3.2, §12 |
| **Informe** | `ecs.md` §14 : un levier décidé par amendement s'il le faut (ne pas garder de `GlobalPlacement` à part pour une racine immobile) ; la règle de projection partielle de `scene.md` |

**Question tranchée.** Un monde tient-il 10⁶ et 10⁷ entités placées quand seule une part du document
est projetée — quelle mémoire, quel temps de propagation ? Et quelle erreur fait une position `f32`
relative à la caméra, loin de l'origine, face à `f64` ?

**G1 — mémoire et propagation.** Maquette en colonnes, aux tailles du design : `Placement` (56
octets) et `GlobalPlacement` (64 octets) par entité placée (§3.12) ; un document de D objets,
D ∈ {10⁶, 10⁷} ; une part projetée et une forme de hiérarchie que le design ne donne pas (**question
ouverte n° 6** ; proposé : 1, 10 et 100 % projetés ; des racines et trois niveaux). Mesures : octets
résidents par entité et au total ; temps d'une passe de propagation quand 0, 1 et 100 % des entités
bougent ; avec et sans le levier (racine immobile sans `GlobalPlacement` à part). **Garde-fou
(DEC-148)** : le banc lit la mémoire physique et refuse une taille dont l'estimation passe une part
d'elle (proposé : un quart), et le dit ; il ne suppose jamais la mémoire de la machine de mesure.

**G2 — précision.** Positions à 10 km, 100 km et 6 400 km de l'origine (valeurs du design) ; caméra à
1 m, 100 m et 10 km de l'objet (proposé) ; formes : (a) différence en `f64` puis conversion en `f32`
(la forme du design) ; (b) différence de deux `f32` absolus (le témoin naïf). Erreur face à la
différence exacte : maximum et p99, en mètres et en ULP de la distance relative. L'ordre de grandeur
que l'étude calcule (environ 1 mm de pas à 10 km en `f32` absolu) est un calcul ; le banc le mesure.

**Règle de décision.** Le design n'en donne aucune, au-delà de « un levier, décidé par amendement s'il
le faut » : **question ouverte n° 6**. Lecture proposée, à confirmer par l'architecte avant la mesure :
G1 publié ; le levier est proposé à l'amendement s'il réduit la mémoire par entité (un compte, pas une
durée) sans ralentir la propagation au-delà du bruit. G2 : la forme (a) doit rester sous une ULP de la
distance relative (sinon, défaut, revu avant la porte) ; la forme (b) est publiée.

**Conçu, non mesurable ici.** Ce qui dépasse la mémoire de la machine (10⁸ entités) ; x86-64.

**Sorties et nettoyage.** `bench/resultats/P1/prep-grande-maquette.json` ; aucun jeu de données gardé.

### `bench/prep-monde-cle/` (troisième passe : T-MON-1, DEC-217)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` au commit `920ae5c` : §3.19 (« Regrouper par
clé », « Un seul index de cases »), §3.22.1, §4 (`CellKey`), §8 (ligne T-MON-1), §12 (ligne « clé de
cellule ») et §14 (L3) ; sur T-MON-1 (`docs/regles/03-techniques-de-pointe.md`), DEC-217 et DEC-130
(`docs/specs/000-suivi/052-decisions.md`), et sur `docs/specs/000-etudes/006-monde/etudes/etude-monde-ouvert.md` §8. Aucun chiffre
ci-dessous n'est une mesure.

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.22.1 (« le banc `prep-monde-cle` confirme ou fait changer par amendement »), §8 (T-MON-1), §12 ; DEC-217 |
| **Informe** | `ecs-L3` (« réponses de `prep-monde-cle` » : la forme de `CellKey`, ses deux largeurs, son ordre) ; l'index de cases du monde (§3.19), que les groupes d'un composant de case rangent par `CellKey` |
| **Commande proposée** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-monde-cle/Cargo.toml --target-dir target/bench/prep-monde-cle --` ; parties choisies par `T3DD_PREP_MONDE_CLE_PARTS` (défaut : toutes) |
| **Sortie** | `bench/resultats/P1/prep-monde-cle.json` |

**Ce qui est en place, avant la mesure.** La clé tient en **64 bits** par défaut, découpés **6/20/18/20**
(niveau, x, y, z) ; l'option de compilation `cell-key-128` la passe à **128 bits**, découpés
**8/40/40/40** (DEC-217, `ecs.md` §3.22.1). L'index rangé par clé est une **table triée** (§3.19 :
« une recherche dans une petite table triée ») ; les groupes se rangent dans l'ordre du mot (niveau
d'abord, puis x, y, z) ; un ordre en courbe de Morton n'entre que si ce banc le justifie (§3.22.1). Ce
banc ne change rien de lui-même : il confirme ce défaut ou le rouvre, et un changement passe par un
amendement de `ecs.md` (DEC-217).

**Questions tranchées.** Q-MC1 : la clé de 128 bits coûte-t-elle plus que celle de 64 bits, et où ?
Q-MC2 : la table triée ou une table de hachage, pour trouver une cellule et parcourir les cellules
dans l'ordre ? Q-MC3 : l'ordre de Morton range-t-il mieux la table triée que l'ordre du mot ?

**Ce qu'il ne mesure pas.** Le parcours des entités d'un groupe (`prep-ecs-groupes`, B4) ; la précision
des positions loin de l'origine (`prep-grande-maquette`, G2 ; `prep-monde-precision` en P6) ; le
chargement des cellules (P6) ; des lectures de l'index par plusieurs threads à la fois.

#### Maquettes et candidates

Aucune logique du moteur (contraintes de la seconde passe, plus haut) : la clé s'écrit en
**maquette la plus courte**, en Rust sûr, d'après les phrases du design (§3.22.1, §4) : un mot `u64`
ou `u128` ; une construction `new(niveau, x, y, z)` qui refuse une coordonnée hors des bits ; des
lectures par champ ; l'ordre du mot comme ordre de la clé. Les coordonnées signées sont rangées
**décalées** (la valeur plus la moitié de la plage du champ), pour que l'ordre du mot soit celui des
coordonnées (question n° 1, **tranchée** par `ecs.md` §3.22.1 : décalées).

| Forme | Ce qui la porte dans ce banc | Rôle |
|-------|------------------------------|------|
| clé de 64 bits, 6/20/18/20 | maquette, `u64` | en place (DEC-217) |
| clé de 128 bits, 8/40/40/40 | maquette, `u128` | l'option `cell-key-128` |
| table triée | deux colonnes : les clés triées, puis les valeurs, dans le même ordre ; recherche par `binary_search` de la bibliothèque standard | en place (§3.19) |
| table triée, recherche par plage | la même table ; pour une rangée de cellules voisines, une seule recherche, puis une lecture en suite tant que la clé reste dans la rangée | la meilleure forme de la table en streaming : la table de hachage n'a pas d'équivalent |
| table de hachage | `hashbrown` 0.17.1 (options de `core.md` §10), hachage `rustc-hash` 2.1.3 : la `FastMap` de `core.md` §3.4, aucun paquet de plus pour le moteur | candidate |
| table de hachage, `foldhash` | `hashbrown` avec `foldhash` 0.2.0 à graine fixe (la `SeededMap` de `core.md`) | **pour information** : les clés de cellule sont choisies par le moteur, la `FastMap` est la forme qui s'appliquerait |
| témoin T0, sans recherche | la même boucle qui fabrique les clés demandées et les additionne, sans rien chercher | le plancher : le coût de la boucle elle-même, publié à côté de chaque ligne |
| témoin dense | une grille indexée directement par (x, y, z) dans la boîte du jeu de clés | **pour information**, borne haute de la recherche ; seulement pour les jeux de clés qui sont des boîtes (S et V ci-dessous) |

Valeur rangée avec chaque clé : **une plage de blocs, deux `u32` (premier bloc, nombre de blocs), 8 octets**
(question n° 2, **tranchée** par `ecs.md` §3.22.1 ; la case de la table compte ces 8 octets en K1 et K2).
Versions de `hashbrown`, `foldhash` et `rustc-hash` : celles de `core.md` §10 ; l'auteur du banc refait
`cargo deny check licenses bans sources` avec le `deny.toml` du dépôt et l'écrit dans la fiche.

#### Jeux de clés (10⁶ cellules ; question n° 3 tranchée par `ecs.md` §12 : retenus tels quels)

| Jeu | Contenu | Pourquoi |
|-----|---------|----------|
| S « surface » | 1 000 × 1 000 cellules au niveau 0, y = 0, x et z de −500 à 499 | un monde ouvert à plat ; les coordonnées négatives et positives se côtoient |
| V « volume » | 100 × 100 × 100 cellules au niveau 0, de −50 à 49 sur chaque axe | un monde en volume (espace, sous-sol) |
| H « hiérarchie » | quatre niveaux sur la même surface, cellules deux fois plus grandes à chaque niveau : côtés 866, 433, 217 et 109, soit 996 415 cellules | des cases emboîtées, comme le veut la clé (niveau, x, y, z) |

Les trois jeux sont les mêmes pour les deux largeurs et toutes les formes ; les requêtes et la
trajectoire sont tirées d'une **graine fixe**, écrite dans le résultat. Une seconde copie de chaque jeu,
décalée près du bord de la plage de 64 bits, sert aux contrôles d'exactitude seulement (pas au
chronométrage).

#### Partie K1 — recherche d'une cellule (Q-MC1, Q-MC2)

Un thread. Trois formes d'accès :

| Forme | Ce qu'elle fait |
|-------|-----------------|
| streaming | un point suit une trajectoire fixe (graine), à 0,1 et à 2 cellules par pas ; à chaque pas, il cherche toutes les cellules à moins de r = 8 cellules de lui (17 × 17 en S et à chaque niveau de H, 17 × 17 × 17 en V), dans l'ordre x, puis y, puis z ; 10 000 pas |
| aléatoire | 10⁶ requêtes tirées uniformément parmi les cellules présentes, en ordre mélangé |
| aléatoire, mi-absentes | 10⁶ requêtes, une sur deux vers une cellule absente (dans la boîte élargie d'un quart) |

**Mesures.** ns par recherche et recherches par seconde (l'inverse), pour chaque largeur, chaque
forme de table, chaque forme d'accès et chaque jeu de clés ; le témoin T0 à côté de chaque ligne.
Contrôle hors chronométrage : toutes les formes rendent les mêmes valeurs pour les mêmes requêtes.

#### Partie K2 — mémoire (Q-MC1, Q-MC2, publiée)

Pour chaque largeur et chaque forme, les 10⁶ cellules rangées : (a) le compte exact, en octets par
cellule (capacité × taille d'une case pour la table triée ; taille de l'allocation rendue par
`hashbrown` pour la table de hachage, cases de contrôle comprises) ; (b) la mémoire résidente avant et
après la construction (`memory-stats` 1.2.0, comme A8 de `prep-ecs`). La taille d'une case de chaque
table est publiée : une clé de 128 bits est alignée sur 16 octets, ce qui fait grandir aussi la case
de la valeur qui l'accompagne. Une table construite pour 10⁶ cellules d'un coup, et la même construite
par les entrées du streaming de K5.

#### Partie K3 — tri et parcours dans l'ordre (Q-MC1, Q-MC2)

(a) Trier 10⁶ clés par `sort_unstable` de la bibliothèque standard, partant d'un ordre mélangé, puis de
l'ordre d'arrivée du streaming (presque trié) ; 64 contre 128 bits. (b) **Parcourir toutes les clés dans
l'ordre** (ce que fait `Query::groups()`, qui rend les groupes dans l'ordre des clés, §3.19) : la table
triée se lit en suite ; la table de hachage rassemble ses clés, les trie, puis les lit. Mesures : ns par
clé. Contrôle hors chronométrage : l'ordre obtenu est celui des quadruplets (niveau, x, y, z) comparés
champ par champ, coordonnées négatives comprises.

#### Partie K4 — ordre de Morton (Q-MC3)

La table triée rangée dans l'ordre de Morton (les bits de x, y et z entrelacés, niveau d'abord), en Rust
sûr, sans instruction propre à un processeur. Mesures : (a) ns par clé pour fabriquer la clé de Morton,
64 et 128 bits ; (b) K1, formes streaming et aléatoire, sur la table triée en ordre de Morton contre la
même en ordre du mot, la fabrication de la clé demandée **comprise** dans le temps de chaque recherche ;
(c) K3 (b) dans les deux ordres. La table de hachage n'est pas concernée (son ordre ne compte pas).

#### Partie K5 — cellules qui entrent et qui sortent (Q-MC2, structure)

Le point de K1 garde chargées toutes les cellules à moins de R cellules de lui, R choisi pour que
l'ensemble chargé fasse environ 10⁶ cellules (R = 500 sur une surface : 1 001² ≈ 1,0 × 10⁶, proposé). À chaque
pas, les cellules qui entrent sont ajoutées, celles qui sortent retirées : dans la table triée, par
**une fusion par pas** (les entrées triées, les sorties marquées, une passe) ; dans la table de hachage,
par ajouts et retraits. Aux deux vitesses de K1, 10 000 pas. Mesures : ns par cellule entrée ou sortie ;
temps d'un pas (p50, p99) ; allocations par pas en régime établi. Ajouté par cette fiche : le design ne le
nomme pas (question n° 4, **tranchée** par `ecs.md` §12 : mesurée et publiée, combinaison si la table de hachage gagne sur K5 seul).

#### Protocole

- Contraintes de la seconde passe de cette page et de `core.md` : Rust 1.100.0, profil `release` du
  workspace recopié (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`), `apple-m2`, sans
  instrumentation, projet Cargo autonome hors du workspace, `#![forbid(unsafe_code)]`.
- **Machine au repos demandée** ; sinon, la levée du refus est décidée par l'agent qui conduit le
  chantier (DEC-103), et le résultat le dit, charge avant et après.
- `divan` 0.1.21 ou `criterion` 0.8.2 ; **au moins 10 échantillons** par cas, chaque échantillon une
  passe complète de la charge ; échauffement exclu (une passe au moins, durée écrite dans la fiche du
  banc) ; **cas joués en alternance** (64 et 128 bits, table triée et table de hachage), pour qu'une
  dérive de la machine ne tombe pas sur une seule forme ; les tables sont construites hors du
  chronométrage, sauf en K5.
- **Statistique** : médiane, écart interquartile publié ; un écart ne se lit que s'il dépasse **deux fois
  le plus grand écart interquartile** des deux séries comparées (DEC-103). Le résultat publie, pour
  chaque comparaison, le rapport des médianes, les deux écarts interquartiles et le verdict « au-delà du
  bruit » ou « dans le bruit ».
- **Une chose à la fois** : chaque comparaison ne change qu'une variable ; Q-MC1 compare les deux
  largeurs à forme de table, forme d'accès et jeu de clés égaux ; Q-MC2 les deux tables à largeur égale ;
  Q-MC3 les deux ordres sur la seule table triée.
- Le cache de données de premier niveau, la ligne de cache, la taille de page et la mémoire physique
  sont **lus** au départ et écrits dans le résultat (DEC-148) ; aucun paramètre n'en dépend ici.
- **Durée, estimée, pas mesurée** : de l'ordre de 5 à 10 minutes de mesure, plus la construction ;
  l'auteur du banc la remplace par la durée relevée.

#### Règles de décision, écrites avant la mesure (DEC-130)

Partout : l'option plus rapide au-delà du bruit est prise, **quelle que soit la taille du gain**, sans
seuil de 10 % ; dans le bruit, l'option en place reste et se remesure ; quand chacune gagne sur des
lignes différentes, on cherche à combiner avant de choisir. Un compte (octets, allocations) n'a pas de
bruit : il se compare tel quel.

| Question | Lignes lues | Règle |
|----------|-------------|-------|
| Q-MC1, largeur | K1 (toutes les lignes : table, accès, jeu), K3 | (1) si la clé de 128 bits n'est plus rapide au-delà du bruit sur **aucune** ligne, le défaut de 64 bits est **confirmé** ; ce que coûte l'option `cell-key-128` (rapport des médianes, octets par cellule) est publié, sans seuil, pour sa documentation ; (2) si elle est plus rapide au-delà du bruit sur **au moins une** ligne et la clé de 64 bits sur **aucune**, le défaut est **rouvert** : l'architecte écrit l'amendement, avec la mémoire de K2, et le design revient au mainteneur (DEC-107, DEC-217) ; (3) si chacune gagne sur des lignes différentes, l'architecte cherche la combinaison ; d'ici là, 64 bits reste |
| Q-MC2, structure | K1 et K3 (b) : les opérations courantes ; K5 : la structure | à largeur de 64 bits (le défaut ; les lignes de 128 bits sont publiées) : la table triée est lue dans sa meilleure forme (point par point ou par plage). (1) Si la table de hachage est plus rapide au-delà du bruit sur **au moins une** ligne courante et la table triée sur **aucune**, la table de hachage (la `FastMap` de `core.md`) entre par amendement ; (2) si la table triée gagne ou si tout est dans le bruit, elle reste ; (3) si chacune gagne sur des lignes différentes (par exemple la table de hachage en accès aléatoire, la table triée en streaming ou dans le parcours ordonné), **combinaison d'abord** : l'architecte la conçoit dans `ecs.md` ; (4) K5 est publié ; un gain de la table de hachage sur K5 seul ne change pas la structure, il se traite par combinaison (même lecture que la règle de structure du second tour de `prep-ecs`) ; (5) K2 est publiée et ne décide rien seule (question n° 5, **tranchée** par `ecs.md` §12) |
| Q-MC3, ordre de Morton | K4 (b) et (c), table triée, 64 bits | l'ordre de Morton entre par amendement s'il est plus rapide au-delà du bruit en streaming sur S **et** sur H, et plus lent au-delà du bruit sur **aucune** autre ligne de K4 ; s'il gagne le streaming et perd ailleurs, l'architecte cherche la combinaison ; sinon, l'ordre du mot reste. Si Q-MC2 retient la table de hachage, Q-MC3 ne se lit que sur le parcours ordonné |

Contrôles qui arrêtent la lecture s'ils échouent (défaut de la maquette, corrigé avant toute
conclusion) : les mêmes valeurs rendues par toutes les formes ; l'ordre de K3 égal à celui des
quadruplets ; aucune clé hors de ses bits acceptée par `new`.

#### Machine et plateformes (DEC-148)

Le banc tourne sur **arm64**, sur la machine de mesure du moment : ses chiffres ne valent que pour elle.
**Conçu, non mesurable ici** : la vitesse sur **x86-64** (une autre mémoire cache, un autre coût du
hachage et des mots de 128 bits), à mesurer sur une machine x86-64 ; **WebAssembly**, où un mot de
128 bits n'a pas d'instruction à lui et se calcule en deux mots de 64 bits ; les consoles et les
téléphones. Ce que la CI couvre déjà, et seulement cela : l'**ordre** de la clé identique sur arm64 et
x86-64 (`cell_key_orders_same_any_machine`, L3, joué sur les trois systèmes de la CI, et l'étape
`ecs-options` de `core-LT7`, qui construit et teste la crate avec `cell-key-128`) ; ce test dit que
l'ordre est le même, pas ce qu'il coûte.

**Sorties et nettoyage (DEC-131).** Le résultat JSON seul ; les jeux de clés sont fabriqués en mémoire
à chaque lancement, aucun n'est gardé ; le dossier de build du banc s'efface après la mesure versée.

#### Questions (`prep-monde-cle`), tranchées par `ecs.md` (§3.22.1 et §12, troisième passe)

Réponses : (1) rangement **décalé** ; (2) une **plage de blocs**, deux `u32`, 8 octets ; (3) jeux S, V,
H, r = 8, vitesses 0,1 et 2 **retenus** ; (4) K5 **mesurée et publiée**, combinaison si la table de
hachage gagne sur K5 seul ; (5) la mémoire est **publiée**, elle ne décide pas ; (6) « tableau » est la
**table triée** de §3.19, la grille dense reste un témoin pour information. Les questions telles que la
fiche les posait :

1. **Rangement des coordonnées signées.** Le design dit « entiers signés, rangés dans un seul mot » et
   « l'ordre total de la clé : le mot rangé ». Rangées telles quelles (complément à deux), les
   coordonnées négatives se classent après les positives : l'ordre reste total et le même partout,
   mais x = −1 et x = 0 ne sont plus voisins dans la table. Recommandé : le rangement décalé de la
   maquette, où l'ordre du mot est celui des coordonnées, ce qui garde voisines dans la table les
   cellules voisines dans le monde. À confirmer dans `ecs.md` §3.22.1.
2. **La valeur rangée avec la clé** : un `u32` (le rang d'un groupe) est-il la bonne taille, ou l'index
   range-t-il autre chose (une liste de blocs, une plage) ? Elle change la taille d'une case, donc K2
   et un peu K1.
3. **Les jeux de clés et la forme d'accès** : les trois jeux (surface, volume, hiérarchie), le rayon
   r = 8 et les deux vitesses sont proposés par cette fiche ; le design et l'étude ne donnent que
   « 10⁶ cellules ».
4. **K5, les cellules qui entrent et qui sortent** : le design nomme recherche, mémoire et tri, pas la
   mise à jour ; or une table triée paie chaque entrée par une fusion, une table de hachage non.
   Recommandé : la mesurer, et la lire comme ci-dessus (publiée ; combinaison si elle s'oppose aux
   recherches).
5. **La mémoire entre-t-elle dans Q-MC2 ?** Le design n'a pas de budget de mémoire pour l'index.
   Lecture proposée : publiée seulement ; DEC-130 tranche sur la vitesse. Si la table de hachage gagne
   la vitesse au prix de plusieurs fois la mémoire, l'architecte le dit dans l'amendement.
6. **« Tableau »** : la fiche lit « tableau » comme la table triée du design (§3.19). Si le design
   voulait dire une grille dense indexée directement (une fenêtre qui suit le point, sans recherche),
   le témoin dense devient une candidate, et ses règles se relisent.

### Questions ouvertes de la seconde passe (`ecs.md`)

1. **B2** : quelles sont les « trois formes d'archétype » de l'étude ? Le design ne les nomme pas.
   Lecture proposée : un archétype entier visé ; une part d'un archétype ; plusieurs archétypes.
2. **B3** : les blocs de 16, 64 et 256 Kio sont-ils des tailles fixes, ou des fractions du cache lu
   (⅛, ½, 2), comme le veut la règle de taille de bloc (DEC-105, DEC-148) ? Et combien de lignes ?
3. **B4** : quelle valeur de n pour la phase « un pas sur n », et quelle forme de hiérarchie pour la
   profondeur de 1 à 6 ?
4. **B5** : le test réel est-il un test de CI après `core-L2` et les lots de `ecs.md` (seul possible :
   il demande `t3dd_math`), et la maquette en bibliothèque standard part-elle avant la porte ?
   Recommandé : les deux. Qui ajoute le travail de CI (x86-64 et WebAssembly), et sur quel moteur
   d'exécution WebAssembly ?
5. **B8** : si la cellule entière plus décalage gagne au-delà du bruit, la forme est-elle rouverte
   (DEC-130), ou reste-t-elle « comparée, non retenue » (§8) ? Recommandé : rouverte par amendement,
   jamais d'office.
6. **`prep-grande-maquette`** : la règle de décision (lecture proposée ci-dessus), la part projetée, la
   forme de la hiérarchie et les distances de la caméra.
