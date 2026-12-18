# ecs — Second tour (DEC-128) … Ce qui revient à l'architecte
Index : [ecs.md](010-bancs-preparatoires-ecs.md)

## Second tour (DEC-128)

Consigne pour l'agent de mesures (rôle `mesures`, modèle `opus` : il modifie le banc). Décision :
DEC-128 (questions 6 et 7 de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, réponses (a)). Le banc reste celui de la
première mesure, `bench/prep-ecs/`, avec ses contraintes (aucun `unsafe`, aucune logique du moteur,
aucun nom venu du moteur de référence, Rust 1.100.0, profil `release`, `apple-m2`, alternance des
cas, contrôles hors chronométrage) ; il passe par la relecture complète et la conformité avant la
mesure (DEC-078), comme la première fois. L'architecte n'écrit rien dans `bench/`.

### Les trois corrections de la maquette T1

Ce sont trois écarts de la maquette au design (`ecs.md` §3.5, §3.7, §3.8), pas des changements du
design. La forme actuelle de chaque charge **reste mesurée**, sous son nom, à côté de la forme
corrigée : la fiche publie les deux, et la règle lit la meilleure forme de T1, comme au premier tour.

1. **Lecture par handle (A3).** Aujourd'hui, `t1/get` fait : table des entités (génération,
   archétype, ligne) → table archétype → colonne du magasin (`column_of`) → liste des blocs de la
   colonne → bloc → ligne. Correction : la **requête préparée** du design. Une fois par passe (par
   exécution du système, hors de la boucle), la requête construit, pour le type lu, une table
   indexée par archétype qui donne directement la liste des blocs de sa colonne (ou « absent ») ;
   chaque lecture fait alors : table des entités → table préparée → bloc → ligne, génération
   toujours comparée. Nouvelle forme `t1/get-prepared` (et `t1b/get-prepared` : un emprunt partagé
   par bloc, comme aujourd'hui). La construction de la table est chronométrée avec la passe.
2. **Rangement des paquets (A1, A2, A7, B1).** Aujourd'hui, chaque bloc est un `Vec<T>` alloué à
   part. Correction : les blocs d'une colonne sont rangés **côte à côte, par segments** de
   `T3DD_PREP_ECS_SEGMENT_BLOCKS` blocs (réglage du banc, défaut 16, une puissance de deux ; 1
   redonne la forme actuelle) : un segment est un seul `Vec<T>` de capacité fixe, jamais
   réalloué ; un bloc est une plage de lignes de son segment, atteinte par découpage de tranche
   (`split_at_mut`, `chunks_mut`), en Rust sûr ; la colonne grandit d'un segment, jamais par
   réallocation de toute la colonne (D15 tenu) ; les marques, versions et époques restent par bloc.
   Nouvelles formes `t1/slices-raw-segmented` (A1, A2, A7, B1 à chaque fraction) et la même en
   A7. Pour T1-B, seulement si c'est faisable sans `unsafe` avec un emprunt par bloc ; sinon T1-B
   garde ses blocs séparés, et la fiche dit pourquoi (la règle de Q-ECS10 se lit alors sur la forme
   actuelle).
3. **Créations, destructions, ajouts et retraits (A4, A5).** Aujourd'hui, T1 crée une entité à la
   fois et rend tout bloc vidé au-delà du premier (`spare_per_column` = 1). Corrections, comme le
   design : (a) **création par lots** (`ecs.md` §3.8, `CreationBatch`) : les handles sont pris dans
   l'ordre en une passe sur la table des entités, puis chaque magasin pousse ses lignes d'un coup
   (remplissage du dernier bloc, puis blocs neufs ou de réserve) ; (b) **destruction groupée par
   magasin** : le plan (séquentiel) range les lignes à retirer, puis chaque magasin les retire par
   échange dans un ordre qui ne déplace jamais une ligne déjà retirée ; (c) **mémoire rendue
   seulement à `trim`** : un bloc vidé reste dans la réserve de sa colonne, sans plafond, jusqu'à
   un appel explicite de `trim`, que le banc ne fait qu'entre deux groupes, hors chronométrage ;
   s'applique aussi à la file différée de A4. Nouvelles formes `t1/batch` (A5) et la file de A4
   corrigée sous son nom actuel plus `-kept-blocks`. Attendu, et contrôlé : **0 allocation par
   passe** en régime établi pour T1 en A4 et A5 (build `count-allocations`).

### Le compte des allocations de `hecs` dans la forme de la bascule

La bascule appliquerait nos changements par les `insert` et `remove` directs de `hecs`, pas par son
tampon de commandes (qui alloue 4 fois et réalloue une fois par entité changée en A4 au premier
tour). Le banc ajoute en A4 la forme `hecs/insert-remove` (`World::insert_one`, `World::remove_one`
sur `&mut World`, dans l'ordre de la liste des entités changées) et compte, pour elle et pour
`hecs/one-by-one` et `hecs/batch` en A5, les allocations, réallocations et octets par passe après
échauffement (build `count-allocations`, mêmes réglages qu'au premier tour). Chronométrée aussi :
elle entre dans la règle de structure comme meilleure forme possible de `hecs`.

### Ce qui se remesure

| Question | Parties | Ce qui change par rapport au premier tour |
|----------|---------|-------------------------------------------|
| Q-ECS1, opérations courantes | A1, A2, A3 aux quatre tailles ; A7 à 1 000 000 et 4 000 000, sur 1, 2, 4, 6, 8 threads | formes corrigées (1) et (2) en plus des actuelles |
| Q-ECS1, structure | A4, A5 aux quatre tailles ; allocations | formes corrigées (3), `hecs/insert-remove` |
| Q-ECS2 | B1 (A1, A2, A3, A4 à chaque fraction et sans blocs) | formes corrigées (1), (2), (3) dans B1 aussi |
| Q-ECS3 (1) | B2, à la fraction que donne Q-ECS2 au second tour (½ si rien ne sort du bruit) | aucune |
| Q-ECS4 à 1 % | A6 | aucune (les chiffres à 0 % sortent avec, et sont republiés) |
| Q-ECS10 | A1 sur un thread (T1-B contre T1), B1 (T1-B), A7 (`workers-borrows-only`), E | E mesuré aussi **à la taille par défaut** (½, 64 Kio sur la machine de mesure) en plus des deux tailles extrêmes, pour que la règle se lise à la taille retenue |
| Q-ECS7 (rouvert par DEC-130) | C, aux deux tailles | aucune ; au premier tour, trois colonnes gagnaient la distance à 65 536 au-delà du bruit (1,31 fois), tout le reste dans le bruit : sans le seuil de 1,3 fois, la question n'est plus tranchée |

Les chiffres de Q-ECS5 et Q-ECS6 sortent de E avec Q-ECS10 : publiés comme information, ils ne
changent rien à `ordonnanceur.md` sauf écart au-delà du bruit, que la fiche signale.

### Ce qui ne se remesure pas

A8 (Q-ECS9 : des comptes de mémoire, que la charge ne change pas), D (Q-ECS8, budget fixé en
rapport à `serde`), F (Q-ECS11, tranché au-delà du bruit),
Q-ECS3 (2) (tranché au-delà du bruit : `ecs.change.default_tracking = chunks`) et Q-ECS4 à 0 %
(tenu au-delà du bruit). Commande : `T3DD_PREP_ECS_PARTS=A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E`. La partie
B2 se lance après B1 si Q-ECS2 change de fraction (`T3DD_PREP_ECS_CHUNK_FRACTION`, « Pièges
connus » de la fiche).

### La règle de décision (DEC-128, lue avec DEC-130)

DEC-128 disait : « si l'écart dépasse encore 10 % sur une opération courante (25 % sur les
créations, destructions, ajouts et retraits), le stockage est pris à `hecs` sans revenir au
mainteneur (DEC-114), sinon le nôtre reste ». **DEC-130 retire ces seuils** ; la règle du second
tour est donc :

1. **Opérations courantes** (A1, A2, A3 aux quatre tailles ; A7 aux deux tailles et cinq nombres de
   threads). Pour chaque ligne, la meilleure forme de T1 (corrigée ou non) contre la meilleure
   bibliothèque admissible (`hecs`, toutes formes) : le banc publie le rapport des médianes, les
   deux écarts interquartiles et le verdict « au-delà du bruit » ou non (DEC-103 : l'écart dépasse
   deux fois le plus grand des deux), **sans seuil relatif**.
2. Si `hecs` est plus rapide au-delà du bruit sur **au moins une** ligne courante, quelle que soit
   la taille du gain, et que T1 ne l'est sur **aucune** : le stockage est pris à `hecs`, sans
   revenir au mainteneur.
3. Si chacun gagne au-delà du bruit sur des lignes différentes : **combinaison d'abord**
   (DEC-130) ; l'agent de mesures le signale, l'architecte conçoit dans `ecs.md` la combinaison qui
   garde les deux gains (notre stockage reprenant l'idée de `hecs`, ou `hecs` sous nos couches),
   et elle est représentée au mainteneur avec le design (DEC-107).
4. Si aucune ligne n'est lisible au-delà du bruit en faveur de `hecs` : notre stockage reste.
5. **Structure** (A4, A5) : publiée de même, ligne par ligne, sans seuil ; un gain lisible de
   `hecs` (ou de `bevy_ecs`) se traite par combinaison (reprendre son idée dans notre application
   des changements, ou, en cas de bascule, appliquer nos changements par `hecs/insert-remove`) ; il
   ne fait pas basculer le stockage à lui seul (DEC-130 fait trancher le stockage par les
   opérations courantes).

### Les autres règles de cette demande, lues avec DEC-130

Partout, l'option plus rapide au-delà du bruit est prise, quelle que soit la taille du gain ; un
écart dans le bruit garde l'option en place (le défaut écrit du design, DEC-128 question 7) et se
remesure ; quand chacune gagne sur un point différent, on cherche à combiner avant de choisir ; les
budgets absolus restent. Le banc publie pour chaque comparaison le rapport, les deux écarts
interquartiles et le verdict de bruit ; ses constantes de seuil relatif (`Q_ECS1_HOT_MARGIN`,
`Q_ECS1_STRUCTURE_MARGIN`, `Q_ECS2_TRAVERSAL_FACTOR`, `Q_ECS2_CHANGES_FACTOR`,
`Q_ECS3_WRITER_FACTOR`, `Q_ECS5_SHARE_OF_THE_LARGEST`, `Q_ECS6_INTERLEAVED_FACTOR`,
`Q_ECS7_THREE_COLUMNS_SPEEDUP`, `Q_ECS10_BORROWS_SHARE`, `Q_ECS11_PAIRWISE_FACTOR`) ne décident
plus rien : le verdict se lit sans elles (elles peuvent rester publiées, pour comparaison avec le
premier tour, marquées comme telles).

| Question | Seuil retiré | Lecture |
|----------|--------------|---------|
| Q-ECS2 | 5 % sur A1 et A2, 10 % sur A4 | la fraction qu'aucune autre ne bat au-delà du bruit sur A1, A2, A3 et A4 ; dans le bruit, ½ ; si une fraction gagne le parcours et une autre A4, combinaison cherchée, sinon le parcours l'emporte (lecture de l'architecte) |
| Q-ECS3 (1) | 10 % sur l'écrivain | la forme dont écrivain plus lecteur aval coûte le moins au-delà du bruit à 1 % et à 10 % devient le défaut ; dans le bruit, la tranche suivie |
| Q-ECS3 (2) | 10 % | non remesuré (tranché au-delà du bruit, même conclusion sans seuil) |
| Q-ECS4 | aucun ; 1 µs à 0 % est un budget absolu, gardé | à 1 %, si le résumé par colonne de `bevy_ecs` gagne au-delà du bruit, son idée est reprise dans nos marques |
| Q-ECS5 | 90 % de l'efficacité du plus grand lot | le plus petit lot minimal qu'aucun autre ne bat au-delà du bruit, à chaque taille de bloc ; dans le bruit, 1 (le défaut de `ordonnanceur.md`) |
| Q-ECS6 | 5 % | l'entrelacement est pris s'il gagne au-delà du bruit, quel que soit le gain |
| Q-ECS7 | 1,3 fois sur deux boucles | trois colonnes si elles gagnent au-delà du bruit ; si chaque disposition gagne une boucle différente, la dérivation offre les deux (combinaison), avec un défaut mesuré ; dans le bruit, une colonne |
| Q-ECS10 | 1 % du temps de la boucle | la forme B reste si son coût (T1-B contre T1 ; emprunts nets de l'envoi en A7 et de l'ordonnancement en E) n'est pas lisible au-delà du bruit ; dès qu'il l'est, la prise du magasin passe au nœud |
| Q-ECS11 | 1,5 fois | non remesuré : (b) est déjà la plus rapide au-delà du bruit |

### Conditions et durée

**À un moment calme si possible** (DEC-128) : lancer d'abord **sans** lever le refus et l'attente
(réglages par défaut de `bench/shared` : la mesure part quand la charge des autres programmes passe
sous 400 %, et attend au plus `T3DD_BENCH_WAIT_LIMIT_SECONDS`, 600 s par défaut) ; si la machine ne
se calme pas, l'agent qui conduit le chantier décide de lancer avec
`T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` (DEC-103), et le résultat le dit.
Un seul banc à la fois ; aucun commit pendant la mesure (DEC-124). Sortie dans un fichier à part,
le premier résultat restant tel quel : `--output bench/resultats/P1/prep-ecs-tour2.json`.

**Durée, estimée, pas mesurée** : le premier tour a pris 18 min 12 s de mesure (toutes les
parties) et 3 min 23 s de builds et de pause. Sans A8, D et F (dont D, à elle seule, environ
5 minutes de builds), avec C (18 cas, rouvert par DEC-130), avec environ 70 cas de plus (formes corrigées, `hecs/insert-remove`, et les 26 cas de
E à une troisième taille), soit à peu près autant de cas qu'au premier tour dans le lancement
principal, le second tour devrait prendre **environ 12 à 16 minutes de mesure,
plus 3 à 4 minutes de builds et de pause, soit 15 à 20 minutes**, plus l'attente d'une machine
calme. L'écriture des formes, leurs tests et la relecture complète ne sont pas comptés.

### Ce qui revient à l'architecte

Le résultat et la fiche à jour ; l'architecte applique la règle ci-dessus et reporte dans
`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : le stockage retenu (§10, §11, §14, licence de `hecs`), les quatre points de
la question 7, et toute forme corrigée qui serait retenue (par exemple les segments de blocs, qui
deviendraient un réglage du design, avec son défaut et sa provenance) ; puis le design est
représenté au mainteneur (DEC-107).

---

