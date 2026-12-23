# Les trois critères de DEC-102 : notre ECS, ou une bibliothèque … Frontières non Rust
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### Les trois critères de DEC-102 : notre ECS, ou une bibliothèque

**Capable.** Les besoins, chantiers à venir compris, et ce que chaque candidate offre **sans
`unsafe` de notre côté** (lu dans leur source et leur documentation aux versions citées, le
2026-11-17 ; Flecs seulement par sa page de publication).

| Besoin du moteur (et le chantier où il arrive) | `bevy_ecs` 0.20.1 | `hecs` 0.11.2 | `flecs_ecs` 0.2.2 (Flecs, C) | Le nôtre | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|---------------|------------------------------|----------|-----------------------------------------------|
| archétypes, colonnes contiguës par type (P1, T-CPU-1) | offert | offert | offert | offert | — |
| colonnes qui grandissent sans déplacer toutes leurs lignes (P1, D15) | absent : réallocation (`blob_array.rs`) | absent : copie de toute la colonne (`grow_exact`) | non vérifié | offert (blocs) | réécrire le stockage de la bibliothèque : autant écrire le nôtre |
| deux systèmes sur le même monde en même temps, **sur notre ordonnanceur** (P1, D2, C-4) | absent sans `unsafe` : son exécutant utilise son propre réservoir de threads ; l'accès concurrent passe par `UnsafeWorldCell` (fonctions `unsafe`) | offert, avec vérification à l'exécution (emprunts atomiques : un conflit fait paniquer, pendant le jeu) | non vérifié | offert : conflits refusés à la construction du graphe, emprunts contrôlés sans attente (forme B) ; vérifiés à la compilation si l'ordonnanceur offre une portée (forme A) | `bevy_ecs` : une crate-frontière qui envelopperait `UnsafeWorldCell` (DEC-083 : on peut faire autrement, donc refusée) |
| parcours parallèle d'une requête sur nos workers (P1, C-4) | absent : `par_iter` exige son `ComputeTaskPool` | offert (`iter_batched`) | non vérifié | offert | — |
| détection de changement par ligne et par colonne, sans passe sur tout le monde (P1, D16 ; P9) | offert par ligne et par colonne (0.20), **avec** une passe périodique de rebouclage | absent : `ChangeTracker` compare des copies et exige `&mut World` | non vérifié | offert (trois niveaux, rebasage par bloc) | `hecs` : un suivi à écrire au-dessus, qui ne verrait pas les écritures par tranche |
| changements différés dans un ordre fixé sans clé fournie, appliqués sans allocation et en parallèle (P1, PIL-8, P9) | partiel : files par système ; ordre des files de threads non fixé (`ParallelCommands`) ; application en série | partiel : `CommandBuffer` appliqué en série | non vérifié | offert | à écrire au-dessus de la bibliothèque, sans accès à ses colonnes |
| description unique pour commandes, réglages, scène, éditeur, réseau ; bornes, unités ; versions de type (P1 à P9) | `bevy_reflect` : registre rempli au démarrage, pas de versions de type ni de réplication ; `syn` 2 en plus dans l'arbre | absent | `meta` de Flecs (C) | offert (`t3dd_reflect`) | voir la table de la réflexion ci-dessous |
| modèle de données de la réplication : drapeaux, autorité, identité réseau, groupes (P9) | absent | absent | absent | offert (§3.13) | à écrire dans tous les cas |
| positions `f64` et propagation des seuls sous-arbres modifiés (P1, P6) | hiérarchie offerte ; placement en `f32` seulement | absent | hiérarchie offerte ; placement à écrire | offert | `bevy_ecs` : refaire le placement |
| ordre de parcours et d'application déterministe et indépendant de la machine ; types désignés par des noms stables hors du processus (P8b, P9) | clés par ordre d'inscription à l'exécution | clés par `TypeId` (pas stable entre compilations) | non vérifié | offert (§3.4) | — |
| WebAssembly sans threads (DEC-041, P8b) | offert | offert | à construire par une chaîne C pour le web | offert (Rust sûr) | Flecs : chaîne de compilation C pour WebAssembly |
| un module éteint ne coûte rien ; types déclarés par module (DEC-101) | à construire au-dessus | à construire | à construire | offert (§3.2) | — |
| pas de C à compiler, pas de script de build (DEC-094, D14) | offert | offert | absent (C par `cc`) | offert | — |
| stabilité de l'interface (réversibilité, ci-dessous) | chaque version 0.x a son guide de migration (0.20 publiée le 2026-10-08 ; https://bevy.org/learn/migration-guides/0-19-to-0-20/) | stable, petite | 0.2.2, dernière publication le 2025-11-17 | à nous | — |

**Lecture.** `hecs` couvre le parallélisme sur nos workers, avec une vérification à
l'exécution au lieu de la compilation ; il lui manque les blocs, la détection de changement,
l'ordre fixé des changements différés, la réflexion et la réplication : ce qui manque est
l'essentiel de ce design, et ne s'écrit pas au-dessus de lui sans accéder à ses colonnes.
`bevy_ecs` couvre le plus, mais ses deux formes de parallélisme passent par ses propres
threads ou par `unsafe` chez nous. Flecs est le plus riche, mais c'est une bibliothèque C,
lue ici seulement par sa page de publication.
**Aucune ne gagne sur la capacité** : la règle de DEC-102 retient la nôtre, sous réserve de
la vitesse.

**Rapide.** Notre forme de stockage (le témoin T1, en Rust sûr, écrit dans le banc) face à
`bevy_ecs` et `hecs` : **mesuré** (Q-ECS1, `bench/resultats/P1/prep-ecs.json`, commit `4979a19`,
machine pas au repos ; table complète au §12). **T1 est plus lent que `hecs` au-delà du bruit
sur 10 des 22 lignes courantes, et plus rapide sur aucune** : le parcours d'un archétype (A1) aux
quatre tailles (1,10, 1,16, 1,42 et 1,64 fois), celui de 64 archétypes (A2) à 4 000 000 (1,78
fois), la lecture par handle (A3) à 100 000, 1 000 000 et 4 000 000 d'entités (1,85, 2,37 et 2,30
fois), et le parcours de A7 sur un thread à 1 000 000 et 4 000 000 (1,31 et 1,65 fois) ; les 12
autres lignes sont dans le bruit. Sous l'ancienne lecture à 10 % près (avant DEC-130), 6 de ces
lignes comptaient. Sur les changements de structure, l'ajout et le retrait (A4) sont dans le bruit
face aux bibliothèques aux quatre tailles ; la création et la destruction (A5) sont 1,7 à 3,3 fois
plus lentes que les meilleures, au-delà du bruit sur 2 des 8 lignes. Ce que
le banc dit de la cause, sans le prouver : un simple `Vec` par type (T0) parcourt aussi vite que
`hecs` à 4 000 000 (0,503 contre 0,490 ns par entité), donc l'écart des parcours tient aux blocs
du témoin ; la lecture par handle du témoin fait plus d'accès dépendants que la vue préparée de
`hecs` ; et ses créations et destructions ne suivent pas le design (une par une, blocs vidés rendus
tout de suite, §12).

- **Décidé (DEC-114, lu avec DEC-130)** : DEC-114 retenait notre stockage à 10 % près de la
  meilleure sur chaque opération chaude ; **DEC-130 retire ce seuil** : une bibliothèque plus
  rapide au-delà du bruit (DEC-103) sur une opération courante (parcours, lecture par handle,
  parcours parallèle), quelle que soit la taille du gain, fait prendre **le seul stockage** à
  cette bibliothèque (ci-dessous), **sauf si une combinaison garde les gains des deux** (notre
  stockage reprenant l'idée qui gagne chez elle, ou la bibliothèque sous nos couches qui gagnent).
  Aucun `unsafe` chez nous pour combler l'écart (DEC-086). **C'est le cas mesuré** : la candidate
  admissible est `hecs` (ci-dessous). **Décidé ensuite (DEC-128, question 6 (a))** : un tour
  d'optimisation du témoin — qui reprend justement les idées de `hecs`, une combinaison — et une
  seconde mesure d'abord ; si `hecs` reste plus rapide au-delà du bruit sur une opération
  courante, sans combinaison qui garde les deux gains, le stockage est pris à `hecs` sans revenir
  au mainteneur ; sinon le nôtre reste `[à mesurer : second tour de prep-ecs, Q-ECS1, DEC-128, DEC-130]`.
  **À trancher par la mesure (TM-E1, §13)** : *défaut pris en attendant* : **notre stockage**, codé
  par L3 ; *banc* : le second tour de `prep-ecs` (fusionné, `cf32d12`, dans la série de nuit) ;
  *règle* : DEC-128 lue avec DEC-130, ci-dessus. Le premier tour penchait vers `hecs` (dix lignes au-delà
  du bruit) : la bascule est donc possible, et la porte interne décrite plus bas borne ce qu'elle
  toucherait.
- **Lectures de l'architecte, confirmées par le mainteneur (DEC-128), relues avec DEC-130** :
  (a) les changements de structure **n'ont plus de seuil de 25 %** : un gain lisible de la
  bibliothèque sur une création, une destruction, un ajout ou un retrait se traite d'abord par
  combinaison (reprendre son idée dans notre application des changements, ou appliquer nos
  changements par ses `insert` et `remove`), puisque DEC-130 fait trancher le stockage par les
  opérations courantes ; (c) avant la bascule, le témoin est optimisé et remesuré une fois. La
  règle de choix de la candidate (lecture (c) aussi) et le cas où aucune ne fait mieux (lecture
  (b)) sont ci-dessous.

**Si le seul stockage bascule (DEC-114).** Ce qui change de main, c'est le rangement des
données : archétypes, colonnes, place d'une entité, déplacement d'une ligne d'un archétype à
un autre. L'interface, les noms, la détection de changement, les changements différés et leur
ordre, les systèmes et leurs accès, la réflexion, les identités, les empreintes, la hiérarchie,
la réplication et les commandes restent les nôtres, écrits au-dessus de nos types.

| Candidate pour le seul stockage | Ce qu'elle offre ici | Ce qui la borne |
|---------------------------------|----------------------|-----------------|
| `hecs` 0.11.2 (MIT OR Apache-2.0, chaîne déjà contrôlée pour le banc) | archétypes et colonnes contiguës ; accès concurrent par `&World` avec emprunts vérifiés à l'exécution, sans `unsafe` chez nous ; parcours par paquets (`iter_batched`) sur nos workers | pas de blocs : une colonne qui grandit est recopiée entière (`grow_exact`), donc D15 n'est tenu que par une capacité réservée au chargement ; marques de changement tenues par nous dans des colonnes parallèles, rangées comme les siennes ; ordre des changements différés gardé par nos voies (§3.8), appliqué par ses insertions et retraits |
| le stockage de `bevy_ecs` 0.20.1 | colonnes et tables les plus complètes ; marques par ligne et par colonne | son accès concurrent sur nos workers passe par `UnsafeWorldCell`, donc par `unsafe` chez nous (table ci-dessus) : **non admissible** tant que cela tient ; par sa seule interface sûre, les systèmes d'un monde tourneraient l'un après l'autre (C-4 perdu) |
| `shipyard` 0.11.5 | stockage par type, emprunts vérifiés | ensembles épars, pas de parcours linéaire en mémoire (EX-5, §11) : **écartée** |

**Lecture de l'architecte, confirmée par DEC-128** (c) : la bascule prend la candidate
admissible la plus rapide sur l'opération en cause, d'après `prep-ecs` ; lue avec DEC-130, elle
ne doit être plus lente que notre témoin **au-delà du bruit** sur aucune autre opération courante
(le « plus de 10 % » de la lecture d'origine disparaît) ; si elle l'est, on cherche d'abord la
combinaison qui garde les deux gains. **Appliquée à la mesure** : `hecs` est la plus rapide des
bibliothèques sur chacune des dix lignes où T1 est derrière au-delà du bruit, dans
la forme de la bascule (`&World` partagé : `rows-shared`, `view-shared`, `iter-batched-pool`) ou
sur `&mut World` (`rows`, `view`) ; dans sa seule forme partagée, ses médianes gardent l'avance sur
chacune, mais pas toujours hors du bruit (A1 à 4 000 000 : 0,518 ns par entité en tranches
partagées, EIQ 0,311, et 0,573 par lignes partagées, EIQ 0,296, contre 0,805 pour T1, **dans le
bruit** ; A3 à 1 000 000 : 4,49 contre 10,26, au-delà) ; sur les autres lignes chaudes, sa forme
partagée est au plus 5 % plus lente que T1 (A2 à 10 000 : 0,516 contre 0,492 ; A2 à 100 000 :
3 %), **jamais au-delà du bruit** : aucune combinaison n'est à chercher sur ces chiffres. La
conclusion ne change pas : c'est elle que prendrait la bascule, et DEC-128 la nomme. **Lecture de l'architecte, confirmée par DEC-128** (b) : si aucune
candidate admissible ne fait mieux que notre témoin optimisé, notre stockage reste ; l'écart est
publié au rapport de P1 et remesuré à chaque chantier. Mesuré : `hecs` fait mieux que le témoin
tel qu'il est ; (b) ne se lira qu'après le second tour.
Depuis DEC-223, ce design est validé **avant** le second tour : une bascule, si la mesure la
demande, est un **précision après validation** (§10, §12, §14 et la table des réglages :
`ecs.chunk.*` ne réglerait plus que les blocs logiques et nos marques), limité aux modules nommés
ci-dessous. En pratique, L3 ne part qu'après L1, `core-L3`, `core-L5` et `core-L0b` : si la série de
nuit a tourné d'ici là, L3 code le stockage que le second tour a tranché, et la précision précède le
code.

**Réversible.** Le jeu et les autres crates du moteur ne voient que nos types : `World`,
`EntityHandle`, `Query`, `TrackedMut`, `DeferredWriter`, `SystemDecl`, la réflexion. Dans
`t3dd_ecs`, **tout le code hors de `src/storage/**` est écrit contre la porte interne décrite
ci-dessous**, dont aucune signature ne nomme un type d'une bibliothèque : la table des entités, le
graphe des archétypes, les marques et les versions (`change`), les requêtes (`query`), les
changements différés (`deferred`), les systèmes et leurs emprunts (`stage`), le placement
(`spatial`) et le code que génère `t3dd_ecs_macros`. **Changer le stockage (le nôtre, ou `hecs`
dessous si DEC-114 et DEC-128 l'imposent) ne touche que `src/storage/**`** et ses tests ; ni le code
des systèmes, ni les formats (les clés de type et les empreintes ne dépendent pas du stockage), ni
les autres crates. Ce qui le contrôle : `public_api_names_no_storage_type` (aucune signature
publique de `t3dd_ecs` ne nomme un type du rangement) ; la visibilité de Rust pour la porte (les
types du rangement sont privés à `src/storage/**`, seule la porte est `pub(crate)`) ; et les tests
d'invariance et d'empreinte (§12), qui passent à l'identique avant et après le changement.

**La porte interne du stockage, pour que le code parte avant le second tour (DEC-223).** L3 écrit
notre stockage derrière elle ; la relecture de chaque lot de L3 à L8 vérifie que rien ne la
contourne.

**De quel côté vit chaque chose.**

| Au-dessus de la porte : à nous, quel que soit le rangement | Sous la porte : `src/storage/**`, seul à changer |
|-------------------------------------------------------------|-------------------------------------------------|
| la **table des entités** (`src/entity/**`) : handle → génération, `ArchetypeId`, `Row` ; entités en attente, réserve en bloc. Elle est la seule vérité de la place d'une entité pour le reste de la crate | la mémoire des colonnes de chaque couple (archétype, type dense), rangée en blocs chez nous ; les blocs de réserve ; ce qui se rend à `trim` |
| le **graphe des archétypes et ses arêtes** (`src/registry/**`) : signature (l'ensemble des types denses) → `ArchetypeId`, arête « ajouter ou retirer tel type » → archétype d'arrivée, tous créés hors d'un pas | les compteurs d'emprunt des magasins et des blocs (forme B, `atomic_refcell`) |
| les clés de type, les magasins par clé, les commutateurs, les liens (hors archétype, §3.18), les marques et les versions (`src/change/**`), l'ordre des changements différés (`src/deferred/**`) | **sous `hecs`** : son monde, ses entités et ses archétypes, **privés et doublés par les nôtres** : une table privée `ArchetypeId` → son archétype (un pour un, puisque les deux suivent le même ensemble de types denses) et une colonne privée de ses `Entity` par ligne, qui sert à ses insertions et retraits. Coût : 8 octets par entité et une seconde tenue des lignes, comptés par A8 au second tour |

**Les opérations de la porte** (esquisses `pub(crate)` ; `ArchetypeId`, `Row`, `BlockIndex`,
`TypeKey`, `RowMove`, `MoveLog`, `AccessConflict` et les vues sont nos types). Les opérations
génériques en `T` sont appelées par les pointeurs de fonction par type que le registre crée à
l'inscription (`src/registry/**`) ; aucune n'expose de mémoire du rangement autrement que par des
tranches.

```text
create_archetype(&mut self, ArchetypeId, &[TypeKey])          // hors d'un pas
rows(&self, ArchetypeId) -> u32
column_runs<T>(&self, ArchetypeId) -> ColumnRuns<'_, T>        // suite de &[T], une par bloc logique
borrow_store(&self, TypeKey, Mode) -> Result<StoreGuard<'_>, AccessConflict>
borrow_block<T>(&self, ArchetypeId, BlockIndex, Mode) -> Result<BlockView<'_, T>, AccessConflict>
push<T>(&mut self, ArchetypeId, T) -> Row
move_row(&mut self, ArchetypeId, Row, ArchetypeId, &mut MoveLog) -> Row   // vers l'archétype d'arrivée
swap_remove(&mut self, ArchetypeId, Row, &mut MoveLog)
reserve(&mut self, ArchetypeId, rows: u32)
trim(&mut self, spare_blocks_per_column: u32)
resident_bytes(&self) -> u64
```

`MoveLog` reçoit chaque ligne déplacée (de, vers) ; la table des entités, les marques et le plan
d'application le relisent, si bien qu'aucun d'eux ne suppose la façon dont le rangement déplace
ses lignes.

**Le bloc est logique.** Le bloc qui porte les marques (L4), qui découpe le travail des tâches
(`BlockOutput`, plages de l'ordonnanceur) et qui fait la clé des changements différés (L5) est une
**plage de lignes** dont la taille vient de la règle `ecs.chunk.*`. Notre rangement aligne ses
allocations sur elle (un bloc logique, un bloc alloué) ; `hecs` aurait une colonne contiguë, coupée
en blocs logiques de la même taille. Les marques, l'invariance au découpage et les tests de L4 à L7
ne dépendent donc pas du rangement.

**Ce qui changerait sous `hecs`, sans changer aucune signature :**
- `move_row` et `swap_remove` passent par ses insertions et retraits sur l'`Entity` privée de la
  ligne ; `MoveLog` est rempli en relisant l'`Entity` posée à la place libérée ;
- une colonne qui grandit est recopiée entière : D15 n'est tenu que par `reserve` au chargement ;
- **`borrow_block` en écriture perd sa granularité** : `hecs` ne connaît que des emprunts par colonne
  entière, et nos tâches sont `'static` (§3.9) ; sans `unsafe`, deux tâches ne peuvent pas écrire
  deux blocs d'une même colonne en même temps. Sous `hecs`, `borrow_block` rend donc
  `AccessConflict` à une seconde écrivaine de la même colonne, et le plan d'un nœud donne une colonne
  écrite à une seule tâche à la fois. **La règle de TM-E1 compare `hecs` dans cette forme**, celle
  qu'aurait la bascule ; si le second tour ne la mesure pas ainsi, la perte de parallélisme des
  écritures s'ajoute à la décision, par précision.

Une bascule touche donc `src/storage/**` (L3) seul, et ses tests de croissance des colonnes, qui
deviennent ceux de la capacité réservée. Test à L3, écrit dès maintenant sur notre rangement :
`public_api_names_no_storage_type`.

### Les trois critères pour la réflexion

| Besoin (et le chantier) | `bevy_reflect` 0.20.1 | `facet` 0.46.5 | `serde` + `schemars` | La nôtre |
|-------------------------|-----------------------|----------------|----------------------|----------|
| descripteurs statiques, aucune inscription au démarrage (P1, D5) | absent : registre de types rempli au démarrage (ou inscription automatique, par l'éditeur de liens) | offert (constante par type) | sans objet (pas de descripteur) | offert |
| documentation, bornes, unités, motifs des champs (P1 : commandes, réglages) | documentation (option) et attributs personnalisés | documentation et attributs | `schemars` : schéma JSON seulement | offert, au niveau « exécution » sauf les textes |
| lecture et écriture par chemin (P3b inspecteur) | offert | offert (« peek », « poke ») | absent | offert |
| sérialisation vers nos formats (P1 scène, P4) | offert par `serde` | offert, beaucoup de formats | offert | par visiteur ; nos formats écrits chez nous (scène : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) |
| versions de type, alias, empreinte de forme (P1 scène) | absent | absent | absent | offert |
| drapeaux de réplication, réglage de quantification (P9) | attributs libres possibles, non lus par rien | idem | absent | offert |
| genres « référence d'entité », « position du monde » pour remapper et vérifier les repères (P1, P6) | absent | absent | absent | offert |
| aucun `unsafe` chez nous | offert | offert | offert | offert, et aucun chez elle : accès par `match` généré |
| coût de compilation (D14, C-1), mesuré (Q-ECS8 : 200 types, profil dev, incrémental par type ; machine chargée) | 58,0 ms ; `syn` 2 en plus de `syn` 3, et `unsynn` ; 39 crates | 12,2 ms ; `unsynn`, aucun `syn` ; 16 crates | `serde` : 11,1 ms ; `syn` 3 ; 8 crates | linéaire ; budget = `serde`, en rapport dans le même lancement (§6.6) |
| stabilité (réversibilité) | suit les versions du moteur Bevy | 0.x, version candidate 0.50 en cours | stable | à nous |

**Lecture.** Aucune ne porte les versions de type, la réplication, ni les genres dont la scène
et le monde ont besoin ; `facet` est la plus proche par ses descripteurs constants, mais
change souvent et accède aux valeurs par pointeurs effacés. **Retenue : la nôtre.** Mesure :
le coût de compilation des trois, qui fixe le budget de la nôtre (Q-ECS8, §6.6 et §12) : celui de
`serde`, 11,1 ms par type en incrémental. Réversible : les descripteurs sont nos types ; aucune autre
crate ne dépend d'une bibliothèque de réflexion.

### Les trois critères pour l'analyse des macros

`syn` 3.0.10 est **déjà** dans l'arbre de compilation du moteur par `serde_derive` 1.0.229,
`rkyv_derive` 0.8.18 et `clap_derive` 4.6.8 (dépendances lues sur le registre le
2026-11-17) : il couvre tout (attributs, génériques, diagnostics situés), et son coût à froid
est déjà payé. `unsynn` 0.3.0 et `venial` 0.6.1, plus légers, ajouteraient une seconde
bibliothèque d'analyse au lieu d'en retirer une. **Retenu : `syn` 3**, options minimales
(ci-dessous). Réversible : l'analyse vit dans les deux crates de macros, rien d'autre ne la voit.

### Licences, sur toute la chaîne

Résolu le 2026-11-17 dans un projet d'essai hors du dépôt (toolchain 1.99.1), contrôlé par
`cargo-deny` 0.21.0 avec le `deny.toml` du dépôt (`--all-features`) : **licenses ok**.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `syn` (macros seulement) | 3.0.10 | `default-features = false`, `derive`, `full` (nécessaire pour que `#[system]` analyse une fonction entière, `ItemFn`), `parsing`, `printing`, `proc-macro`, `clone-impls` ; `full` n'active aucune dépendance de plus (page des options de `syn` 3.0.10, https://docs.rs/crate/syn/latest/features, lue le 2026-11-17), la chaîne de licences est donc inchangée | MIT OR Apache-2.0 | `proc-macro2` 1.0.107 (MIT OR Apache-2.0), `quote` 1.0.47 (idem), `unicode-ident` 1.0.27 ((MIT OR Apache-2.0) AND Unicode-3.0) : liste blanche | admise |
| `quote` | 1.0.47 | défaut | MIT OR Apache-2.0 | `proc-macro2` | admise |
| `proc-macro2` | 1.0.107 | défaut | MIT OR Apache-2.0 | `unicode-ident` | admise |
| `atomic_refcell` (`t3dd_ecs`, forme B) | 0.1.14 | défaut | Apache-2.0 OR MIT | aucune | admise ; proposée par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, qui la pèse sur les trois critères de DEC-102 (son §10) |
| `hecs` (`t3dd_ecs`, `src/storage/**` seulement, **si la bascule de DEC-114 a lieu**, question 6) | 0.11.2 | `default-features = false`, `std` | MIT OR Apache-2.0 | `hashbrown` 0.17.1 (MIT OR Apache-2.0), `foldhash` 0.2.0 (Zlib), `spin` 0.12.3 (MIT), lus dans le `Cargo.lock` du banc et leurs manifestes ; chaîne contrôlée avec ces options par le banc `prep-ecs` (`cargo-deny` 0.21.0, `deny.toml` du dépôt, `--all-features`, 2026-11-18) : `bans ok, licenses ok, sources ok` | admise ; `unsafe` interne (237 occurrences dans son source, §10, « Frontières non Rust ») : bibliothèque éprouvée, aucun `unsafe` chez nous |
| `serde` (`t3dd_reflect`, feature `serde`, sans dérivation) | 1.0.229 | `default-features = false`, `std` | MIT OR Apache-2.0 | `serde_core` 1.0.229 (idem) | admise ; déjà dans la stack (`04-stack-imposee.md`) |

Ces dépendances, résolues ensemble le 2026-11-17 (`syn`, `quote`, `proc-macro2`, `serde` sans
dérivation, `atomic_refcell`) : **licenses ok**. `t3dd_reflect` n'a qu'une dépendance tierce,
optionnelle (`serde`) ; `t3dd_ecs` n'en a qu'une, `atomic_refcell` (forme B du §3.9), et deux si la bascule de DEC-114 a lieu (`hecs`, ligne ci-dessus) : tout le reste vient du socle (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) et de la bibliothèque standard. Les candidates du banc
(`bevy_ecs` 0.20.1 avec `std` et `multi_threaded`, `hecs` 0.11.2, `glam` 0.34) ont été résolues
ensemble et contrôlées de même : licenses ok ; elles n'entrent que dans le projet du banc,
exclu du workspace.

Aucun écart à la stack imposée.

### Frontières non Rust

**Aucune crate-frontière demandée par ce design.**

Le stockage des composants est l'endroit où un ECS écrit d'ordinaire du `unsafe` (colonnes
sans type, mémoire non initialisée, emprunts concurrents de colonnes d'une même table). Le
dossier de DEC-083 est fait, pour montrer qu'on peut s'en passer :

1. **Recherche sur le web**, le 2026-11-17 : des ECS sans `unsafe` publiés (recherche « Rust
   ECS forbid unsafe archetype ») — `secs` 0.1.0 (https://github.com/wick3dr0se/secs, source lu :
   ensembles épars, `RefCell`, un seul thread), `stecs`, `safe_ecs`, `toucan_ecs` (essais
   sans parallélisme documenté) ; les fonctions du langage qui retirent le besoin d'`unsafe`
   (https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/ : conversion d'un objet de trait vers
   `dyn Any`, `get_disjoint_mut` sur les tranches) ; ce que font les bibliothèques établies
   (source de `bevy_ecs` 0.20.1 : 2 604 occurrences du mot `unsafe` ; `hecs` 0.11.2 : 237,
   dont `unsafe impl Sync for World`).
2. **Pourquoi aucune n'est reprise, et pourquoi le Rust sûr suffit** : les ECS sûrs trouvés
   renoncent au parallélisme ; les établis le paient en `unsafe` chez eux, ce qui est admis
   pour une bibliothèque éprouvée, mais leurs capacités ne couvrent pas les besoins (table
   ci-dessus). Le magasin par type (§3.5), avec des emprunts sans attente (forme B) ou un
   partage statique par étape (forme A, §3.9), rend le parallélisme exprimable sans `unsafe`
   chez nous.
3. **Quatre essais compilés**, hors du dépôt, le 2026-11-17 : toolchain 1.99.1, édition 2024,
   `unsafe_code = "forbid"` ; essai A sans dépendance, essai B avec `atomic_refcell` 0.1.14,
   essai C sans dépendance (paramètres de système), essai D avec `serde` et `serde_json`
   (formats pilotés par la réflexion). Résultats :

| Essai | Résultat |
|-------|----------|
| magasins par type rangés derrière `Box<dyn ErasedStore>` (`Any` en super-trait), retrouvés par conversion vers `dyn Any` puis vers le type concret | **compile et tourne** |
| partage du monde pour une étape : un magasin écrit donné en `&mut` à son seul écrivain, un magasin lu donné en `&` à deux lecteurs ; les deux systèmes tournent en même temps (`std::thread::scope`) | **compile et tourne** ; deux écrivains d'un même magasin sont refusés par le partage (erreur rendue) |
| dans un système, blocs d'une colonne écrite (`&mut`) appariés aux blocs d'une colonne lue (`&`), répartis sur plusieurs threads | **compile et tourne** |
| déplacer une ligne d'une colonne à une autre du même magasin (`get_disjoint_mut`) ; retrait par échange à travers les blocs | **compile et tourne** ; les colonnes restent denses |
| marquage par ligne seulement sur écriture réelle (`TrackedMut<T>` et `Cell<bool>` par bloc) ; rebasage d'un bloc qui ne perd aucun changement | **compile et tourne** |
| application de changements différés dans l'ordre du rang de bloc, indépendant de l'ordre des threads ; tampons qui gardent leur capacité | **compile et tourne** |
| réflexion : écriture d'un champ par son nom, bornes vérifiées, type faux refusé, par `match` généré et conversion vers `dyn Any` | **compile et tourne** |
| réservation d'entités depuis 8 threads par une opération atomique : 8 000 handles distincts | **compile et tourne** — forme retirée à la seconde passe : l'ordre des réservations suivait celui des threads (§3.3) |
| découper le monde pour deux étapes en même temps | **refusé** (E0499) |
| garder une colonne obtenue d'une étape au-delà de la vie du monde | **refusé** (E0597) |
| une tâche qui garde son bloc au-delà de la portée | **refusé** (E0597) |
| code machine de la boucle `p += v * dt` sur les tranches d'un bloc (`--release`, `apple-m1`) | **vectorisée** (`fmul.4s`, `fadd.4s`, chargements `ldp q`), **aucun contrôle de bornes** ni appel de panique dans la boucle |
| **essai B** : le même stockage partagé par une seule possession partagée ; quatre workers **persistants** qui ne reçoivent que des tâches `'static` ; chaque tâche prend les magasins en partagé et ses blocs en exclusif (écrits) ou en partagé (lus) par `atomic_refcell`, conversion vers le type concret par `AtomicRef::filter_map` | **compile et tourne** ; résultat juste sur les 16 blocs |
| essai B : un bloc déjà emprunté en exclusif ; un changement de structure pendant qu'un magasin est lu | **refusés à l'exécution, sans attente** (erreur rendue) |
| essai B : changement de structure à la frontière, magasin pris en exclusif, blocs atteints par `get_mut` (sans opération atomique) | **compile et tourne** |
| **essai C** : paramètres de système en vrais types ; accès rassemblés par les traits `RowAccess` et `SystemNeed` (n-uplets jusqu'à 4 dans l'essai) ; un alias de type et une fonction auxiliaire qui reçoit une requête | **compile et tourne** ; les accès sont ceux attendus, dans l'ordre |
| essai C : un paramètre qui n'en est pas un (`u32`), un type qui n'est pas un composant | **refusés** (E0277) ; le premier avec le message et la note écrits par `#[diagnostic::on_unimplemented]` ; le second par le trait `Component` (le message propre à `Component` est à ajouter : constaté) |
| **essai D** : `Serialize` et `DeserializeSeed` écrits une fois pour une valeur réfléchie, sans dérivation `serde` ; aller-retour par `serde_json` | **compile et tourne** ; aller-retour exact ; valeur hors bornes et champ inconnu refusés avec le nom du champ |

Ce que le Rust sûr **coûte**, dit franchement : (a) une conversion de type vérifiée par
magasin et par exécution de système (pas par ligne) ; (b) un accès de plus pour une lecture
par handle (la table archétype → colonne du magasin) ; (c) un appel de méthode par magasin
pour déplacer une entité, au lieu d'une copie d'octets par colonne dans une même table —
regroupé par lot au point d'application ; (d) aucune mémoire non initialisée : une colonne ne
contient que des lignes vivantes, ce qui ne coûte rien ici ; (e) dans la forme retenue (B),
deux opérations atomiques par magasin et par tâche, et deux par bloc et par colonne touchés,
et un monde partagé par une possession partagée — le prix de tâches `'static` sur des
workers persistants ; dans la forme A, aucune, mais il faudrait une portée que l'ordonnanceur
n'offre pas ; (f) un conflit d'accès se règle par le graphe avant l'étape, ce qui est de
toute façon la règle (`07-conventions-rust.md`, « Concurrence ») ; le contrôle à l'exécution
n'est qu'un filet. La mesure (Q-ECS1, Q-ECS10, §12) dit ce qui pèse : (e), les emprunts de la
forme B, ne se distinguent pas du bruit (1,025 fois le témoin sans cellules, à 64 Kio) ; (b), la
lecture par handle, pèse (2,37 fois `hecs` à 1 000 000 d'entités) ; (c), le déplacement par
magasin, ne pèse pas sur l'ajout et le retrait (A4 dans le bruit face aux bibliothèques) mais la
création et la destruction du témoin sont lentes ; et le parcours de très grands archétypes pèse
aussi, par les blocs. L'issue est celle de DEC-114 : le seul stockage pris à une bibliothèque
éprouvée, enfermée derrière nos types (ci-dessus, « Rapide »), après le tour d'optimisation si la
question 6 l'a décidé (DEC-128) ; jamais un `unsafe` glissé dans `t3dd_ecs`.

Bibliothèques tierces à `unsafe` interne : à l'exécution, `atomic_refcell` 0.1.14 (15
occurrences du mot `unsafe` dans son source, une cellule à emprunt dynamique dont le compteur
est atomique ; dépôt de Mozilla, 16,7 millions de téléchargements selon `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §10) :
c'est elle qui offre l'interface sûre de la forme B ; sans elle, il faudrait la forme A et une
portée. À l'exécution aussi, **sous l'option `serde` de `t3dd_reflect` seulement** (les
adaptateurs JSON de `t3dd_command`) : `serde` 1.0.229 et `serde_core`, dont le code de
désérialisation contient de l'`unsafe` interne ; ils tournent sur le thread du point d'entrée,
jamais dans une frame ; c'est la bibliothèque de sérialisation de référence de l'écosystème, et
`serde_json` la tire de toute façon. À la compilation seulement : `syn`, `quote` et
`proc-macro2` ne tournent qu'à la compilation ; ce sont les bibliothèques d'analyse de macros
les plus utilisées de l'écosystème (`syn` : plus de 900 millions de téléchargements sur les 90
derniers jours selon le registre, lu le 2026-11-17).

