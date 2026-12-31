# 3. Architecture … 3.7 Les requêtes (partie 2/2)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### 3.6 La détection de changement

**Les versions.** Une `WorldVersion(u64)` est donnée à chaque **nœud** du graphe d'un pas
(système, barrière, nœud d'application) : rang du nœud dans l'ordre du graphe, à partir de la
base du pas. Elle ne vient ni d'une horloge ni d'un compteur atomique : la même suite de pas
donne les mêmes versions, à 1 comme à 64 workers. Deux nœuds dont les accès se contredisent
sont ordonnés par le graphe : celui qui passe après a une version plus grande. Sur 64 bits,
les versions ne rebouclent pas (2⁶⁴ à un million par seconde : plus de 500 000 ans).
Le rang est le `NodeRank` que donne `TaskContext` (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.7, accepté) ; il change
avec la version du graphe, quand le graphe est recompilé ; comme la base de chaque pas avance
du nombre de nœuds du graphe qui vient de tourner, les versions restent croissantes même quand
le graphe change. La base par pas appartient à la piste, dans l'entrée du lot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §13, accepté).

**Quatre niveaux, un seul mécanisme.** Le premier niveau répond à la contestation B3 : une
décision ne doit pas coûter en proportion du nombre d'archétypes quand rien n'a changé.

| Niveau | Ce qui est gardé | Qui l'écrit | Qui le lit |
|--------|------------------|-------------|-----------|
| **type** | version du dernier changement d'un type de composant ou d'une ressource, dans tout le monde (une valeur atomique de 64 bits par magasin, **sur la ligne de cache de son compteur d'emprunt**, que toute tâche qui touche ce type prend déjà) | toute écriture d'une colonne de ce type **qui a vraiment changé au moins une ligne**, au rendu de l'emprunt du magasin (une écriture par tâche et par type, pas par ligne ; une tranche suivie qui n'a rien changé n'écrit rien) ; **seconde passe (T-ECS-1)** : la tâche **lit d'abord** la version et ne l'écrit que si elle diffère de celle du nœud — toutes les tâches d'un nœud écrivent la même valeur, si bien que la ligne de cache n'est invalidée qu'une fois par nœud et par type, et non une fois par tâche (192 fils sur une même ligne la feraient voyager 192 fois) | l'étape « plan » d'un système, **en premier** : si aucun type lu n'a bougé depuis sa dernière exécution, il ne tourne pas, sans lire une seule colonne |
| colonne | version du dernier changement d'une colonne (un archétype, un type) | idem | la même étape, **seulement** pour les types qui ont bougé ; une requête, pour sauter la colonne |
| bloc | `changed` (dernier changement d'une ligne du bloc), `bulk_changed` (toutes les lignes écrites d'un coup) | la première écriture d'une ligne dans le bloc ; l'écriture d'une tranche entière | une requête filtrée par changement, pour sauter le bloc ; l'extraction, pour sauter un bloc où rien n'a bougé |
| ligne (types suivis par ligne : répliqués, spatiaux, `authored`, déclarés `rows`, ci-dessous) | décalage de 32 bits depuis l'**époque** du bloc (`u64`) | l'écriture d'une ligne, **quand elle la change vraiment** (ci-dessous) | une requête filtrée par changement ; la réplication ; la scène ; l'extraction |

Une ligne a changé depuis `v` si `bulk_changed > v` ou si `époque + décalage > v`. Une **ligne
ajoutée** reçoit une marque d'ajout dans une seconde colonne de décalages, seulement pour les
types qui déclarent qu'on peut filtrer leurs ajouts ; sinon l'ajout se lit au journal de
structure.

**Ce que coûte un pas immobile, maintenant.** Un système réactif compare, à chaque pas, une
version par **type** qu'il lit — pas par colonne. Un pas où rien ne change coûte donc, pour le
monde, `Σ (types lus par chaque système)` lectures atomiques, plus l'appel de « plan » que
l'ordonnanceur fait de toute façon (budget **proposé** par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.8 : de l'ordre de
10 ns par nœud, non mesuré) :
200 systèmes qui lisent chacun trois types font 600 lectures, **indépendamment du nombre
d'archétypes, de blocs et d'entités** (D16). On ne descend aux colonnes que pour un type qui a
bougé, et aux blocs que pour une colonne qui a bougé.

**Écrire, sans rendre tout « changé » à ceux qui suivent** (contestation B2). La boucle par
tranches est la forme des systèmes les plus chauds ; si elle marquait tout le bloc, un bloc où
une ligne sur cent bouge paraîtrait entièrement changé à la propagation, à l'extraction, à la
réplication et à la scène. Trois formes d'écriture, et la règle qui choisit :

| Forme | Ce qu'elle marque | Coût à l'écriture | Quand |
|-------|-------------------|-------------------|-------|
| **tranche suivie** (`write_tracked`, la forme par défaut des tranches) | pour un type suivi ligne par ligne, chaque ligne **dont la valeur a changé** : la boucle compare l'ancienne et la nouvelle valeur et pose la marque par une sélection sans branche (`marque = si différent { version } sinon { marque }`), qui se vectorise (constaté dans le code machine du banc préparatoire pour `Position` et pour une pose `f64` avec quaternion, à condition de comparer les champs sans court-circuit et les motifs de bits) ; pour un type suivi par bloc, le bloc, et seulement si une ligne a changé | une comparaison et une sélection par ligne, 4 octets de marques lus et écrits (type suivi par ligne) ; une écriture du compteur du bloc. Mesuré (Q-ECS3, 1 000 000 de lignes, blocs de 64 Kio) : 0,89 à 0,93 ns par ligne, 1,16 à 1,27 fois la tranche brute, dans le bruit | toute boucle par tranches, sauf déclaration contraire |
| **suites allumées** (sous un filtre de commutateur, `Enabled<T>`) | seulement les lignes des suites allumées, chacune en tranche suivie | idem, sur les seules suites ; le parcours des bits saute les mots à zéro. Mesuré (Q-ECS3, dans son meilleur cas : bits allumés exactement sur les lignes mobiles) : à 1 % de lignes mobiles, 0,157 ns par ligne du monde, 0,17 fois la tranche suivie, au-delà du bruit | une population où mobiles et immobiles partagent un bloc (le cas ordinaire) |
| tranche brute (`write_all`, déclarée) | tout le bloc, en une écriture (`bulk_changed`) | une écriture par bloc | quand l'auteur sait que toutes les lignes changent (un compteur qui s'incrémente partout) ; jamais par défaut |

**Ce que rend `slices_mut` sous `Enabled<T>`.** Une tranche est contiguë ; des lignes éteintes ne
le sont pas. Sous un filtre de commutateur, la requête ne rend donc **pas** une tranche par
bloc, mais une tranche **par suite de lignes allumées consécutives** (`for_each_run`) : le mot
de bits du bloc est lu 64 lignes à la fois, une suite commence au premier bit allumé et finit
au premier bit éteint (deux instructions de comptage de zéros par suite). Un bloc entièrement
allumé est une seule suite ; un bloc éteint n'est pas lu. Ligne par ligne (`for_each`), les
lignes éteintes sont sautées.

**Ce que gagne celui qui lit ensuite.** Avec 1 % de lignes mobiles réparties dans tous les blocs,
la tranche suivie marque 1 % des lignes ; la propagation, l'extraction et la réplication ne
voient que celles-là (leur coût est en `O(blocs changés + lignes marquées)`). Un corps au repos
dont la boucle récrit la même valeur n'est pas marqué. Ce que coûte la comparaison à l'écriture
et ce qu'elle fait gagner en aval, à 1 %, 10 % et 100 % de lignes modifiées, est **mesuré**
(Q-ECS3, §12, machine pas au repos). La règle d'origine de la demande (écrite avant DEC-130, qui la
remplace : voir la fin de ce paragraphe) disait : la tranche suivie est la forme
par défaut si son écrivain coûte au plus 10 % de plus que la tranche brute, ou si écrivain et
lecteur aval coûtent moins ensemble à 1 % et à 10 % ; **« sinon, la tranche brute reste la forme
par défaut »**. Mesuré : son écrivain coûte 1,16 et 1,21 fois la tranche brute, la somme 1,21 et
1,66 fois ; les médianes manquent les deux conditions, mais **tout est dans le bruit**. Lue à la
lettre, sur les médianes, la règle donnerait donc la tranche brute par défaut. **Ce design la
renverse** et garde la tranche suivie par défaut, lecture de l'architecte soumise au mainteneur
(question 7 ; DEC-128 l'a retenu, et DEC-130 donne la même lecture : un écart dans le bruit garde
l'option en place et se remesure ; au second tour, la forme dont écrivain plus lecteur aval coûte
le moins au-delà du bruit sera le défaut, sans le seuil de 10 % : **c'est la règle qui décide** ;
**à trancher par la mesure, TM-E3 du §13** : défaut la tranche suivie, second tour de `prep-ecs`, B2) : DEC-103 interdit de trancher sur un écart dans le bruit, et la tranche brute par
défaut marquerait tout bloc touché comme changé, ce qui ferait payer les objets immobiles à tous
les lecteurs en aval (§11, alternative rejetée) ; or le lecteur aval du banc copiait les lignes
dans un tampon, ce qui coûte moins que de lire les marques (à 1 %, 0,38 ns par ligne pour la
tranche brute qui copie tout, 0,48 pour la tranche suivie) : le banc ne mesurait pas ce que la
tranche suivie fait gagner ; la propagation, l'extraction et la
réplication font bien plus par ligne qu'une copie, et c'est leur coût que la tranche suivie évite :
`bench/ecs-changement` le mesurera. À 100 % de lignes changées, la tranche suivie coûte 0,195 ns
de plus par ligne à l'écriture (1,27 fois, dans le bruit), et écrivain plus lecteur 2,69 fois la
tranche brute, au-delà du bruit : c'est le cas où l'auteur déclare `write_all`.

**Ce qui est suivi ligne par ligne, et ce qui l'est par bloc** (Q-ECS3, partie 2, et question 3
du mainteneur, DEC-108). La marque par ligne n'est le défaut que si elle coûte au plus 10 % de plus
que l'écriture sans marques (lue avec DEC-130 : que si l'écriture sans marques ne la bat pas
au-delà du bruit ; même conclusion ici). Mesuré : l'écriture ligne par ligne coûte 1,74, **3,11** et 2,04 fois
l'écriture sans marques à 1 %, 10 % et 100 % de lignes changées (au-delà du bruit à 10 % : une
branche par ligne, imprévisible quand une ligne sur dix change), et la tranche suivie, qui pose
aussi les marques de ligne, 1,20 à 1,25 fois (dans le bruit). La condition du mainteneur n'est pas
tenue : **`ecs.change.default_tracking` vaut `chunks`** (réponse (b) de sa question 3). Sont suivis
**ligne par ligne d'office** :

- tout type déclaré `replicated` (§3.13 : la réplication compare chaque ligne à la version
  acquittée), **dans un build qui a l'option `replication`** (que le module réseau active,
  §3.17) ; sans elle, un jeu solo ne paie pas ces marques, et le drapeau reste une donnée
  statique ;
- tout type déclaré `predicted`, dans un build qui a l'option `rollback` (§3.17 : la photo du
  pas ne copie que les lignes marquées) ;
- les types spatiaux du monde (`Placement`, `GlobalPlacement`, `ParentLink`, §3.12), que la
  propagation et l'extraction suivent ligne par ligne ;
- tout type de rôle `authored` (§3.2) : ce que la scène écrit dans ses documents (§3.15). Ainsi
  la sauvegarde et la mise à jour du document en jeu dans l'éditeur ne s'occupent toujours que de
  l'objet qui a changé, comme la question 3 l'a promis au mainteneur. Ce que cela coûte : 4 octets
  par ligne et par composant `authored` (pour 1 000 000 d'objets à quatre composants `authored`,
  16 Mo) ; à l'écriture, rien de plus pour une commande ou l'éditeur, qui écrivent ligne par ligne
  et peu ; pour un système qui écrit un type `authored` par tranche, le prix de la tranche suivie,
  1,20 à 1,25 fois l'écriture sans marques (Q-ECS3, dans le bruit). Les données que les systèmes
  récrivent à chaque pas sont d'ordinaire `runtime` ou `derived`, suivies par bloc ;
- tout type déclaré `tracking = rows` par son auteur ; c'est ce que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` doit déclarer pour
  les types qu'il filtre par `AnyRowsChanged` (§13, « Demandes nées de `prep-ecs` »).

La dérivation **refuse** `tracking = "chunks"` sur un type `replicated`, `predicted`, spatial ou `authored`,
avec un message qui dit pourquoi (test de compilation refusée, L6). Les autres types n'ont que des
marques de bloc : 4 octets de moins par ligne, et une écriture qui ne paie aucune marque de ligne ;
un lecteur filtré voit le bloc changé en entier, ce qui ne coûte qu'à un lecteur qui aurait voulu la
ligne, et celui-là la déclare.

**Ligne par ligne** (`TrackedMut<T>`), la marque n'est posée que si l'accès en écriture est
réellement pris (déréférencement mutable) ; `set_if_changed(value)` compare avant d'écrire. Un
type déclaré `tracking = chunks` (le défaut) n'a pas de colonne de marques (4 octets de moins par
ligne) : l'accès ligne par ligne ne pose que la marque du bloc, ses lecteurs filtrés voient tout
le bloc comme changé, ce qui ne convient qu'à des données que personne ne suit ligne par ligne en
aval.

**Pas de passe périodique (D15, D16).** Quand une écriture tombe à plus de 2³² versions de
l'époque de son bloc, le bloc **se rebase**, une fois, au moment de cette écriture : la nouvelle
époque est `version − 2³¹` ; les décalages des lignes changées dans les 2³¹ dernières versions
sont recalculés exactement, les plus anciens sont ramenés à zéro. Coût : une passe sur les
lignes **de ce bloc**, au plus une fois par 2³¹ versions et par bloc écrit ; un bloc jamais
écrit n'est jamais touché. Aucun changement n'est perdu (pas de faux négatif) ; un lecteur qui
n'a pas tourné depuis plus de 2³¹ versions voit le bloc comme changé (faux positif admis).
Sans ce rebasage, une marque de 32 bits obligerait à repasser sur **toutes** les marques à
intervalle : ce coût proportionnel au monde n'existe pas ici. Essai à l'appui (§10).

**L'activation des systèmes** (accord avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10). Chaque système a une activation,
déduite de ce qu'il déclare :

| Activation | Comment elle est obtenue | Ce que fait « plan » |
|------------|--------------------------|----------------------|
| **sur changement** (défaut) | le système ne lit que des données dont le monde suit les versions | zéro plage si aucun type lu n'a bougé depuis sa dernière exécution |
| **à chaque pas** | le système lit une ressource déclarée `changes_every_step` — l'horloge du pas de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`SimClock`) l'est ; le monde ne connaît que la propriété, pas la crate qui la définit | ses plages, à chaque pas |
| **à une échéance** | le système reçoit le paramètre `WakeAt`, où il pose le pas où il veut être rappelé, et où il lit l'instant de début du pas (`start`) sans rester actif à chaque pas ; la plus proche échéance de tous les systèmes est réduite en fin de pas pour `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | zéro plage avant l'échéance, sauf si un type lu a bougé |
| `always` (déclaré) | un système sans entrée qui doit tourner à chaque passage | ses plages, toujours ; il garde la piste éveillée |

**« Le pas a-t-il écrit ? » sans compteur partagé** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10). La première passe
proposait une version « dernière écriture » par monde, posée par toute tâche qui écrit : une
ligne de cache que toutes les tâches de tous les systèmes se seraient disputée. Elle est retirée.
À la place, `World::written_in(pas, nœuds exécutés) -> bool`, appelée par le nœud de bilan
(exclusif) :

- `pas` est la plage de versions du pas (de sa base à la base plus le nombre de nœuds du graphe) ;
  `nœuds exécutés` est l'ensemble de bits que rend le bilan de l'ordonnanceur (`RunReport`) ;
- pour chaque nœud exécuté, la liste de ses **types écrits** (tirée de ses accès à la compilation
  du graphe, rangée dans un tableau plat) ; pour chacun, une lecture de la version de type :
  est-elle dans la plage du pas ? Le premier « oui » arrête la recherche ;
- plus la tête du journal de structure (un point d'application a-t-il appliqué quelque chose ?)
  et les versions des ressources écrites par les nœuds exclusifs (horloge exclue : `SimClock`
  change à chaque pas et ne compte pas comme une écriture du jeu).

Coût : O(types écrits par les nœuds exécutés), au pire quelques centaines de lectures, à une
barrière ; **aucune écriture partagée de plus pendant les tâches** : la version de type est
écrite par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur
d'emprunt de ce magasin qu'elle vient de prendre. Un système qui récrit les mêmes valeurs par
une tranche suivie n'écrit pas la version : le pas reste « sans écriture », et la piste peut
s'endormir. `World::change_counter` de la première passe disparaît.

**Le journal de structure.** Chaque point d'application ajoute, pour chaque changement de
structure, un enregistrement de 16 octets `{ entity: EntityHandle (8), key: u16 (type ajouté ou
retiré ; aucun pour une création ou une destruction), kind: u8, réserve: u8, node: u32 (rang du
nœud qui l'a appliqué) }` ; sa version est la base du pas plus `node`, sans la stocker.

**Un segment par pas, jamais coupé à l'intérieur d'un pas** (correction de la relecture de
conformité : un anneau fixe de 65 536 enregistrements débordait dans un seul pas du banc
`bench/ecs-structure`, qui en produit au moins 200 000). Le journal est une suite de segments,
un par pas, chacun un `FrameBuffer` à capacité gardée :

- **dans un pas**, le segment grandit autant qu'il faut ; il ne perd jamais rien. Les lecteurs
  du même pas — les réactions de la phase `react`, `RowsAdded`/`Created`, le nœud de bilan — lisent
  donc toujours tout, quel que soit le débit ; en régime établi, la capacité gardée suffit et
  rien n'est alloué (C-2 compte la croissance au-delà du plus haut niveau) ;
- **d'un pas à l'autre**, on garde les `ecs.log.retained_ticks` derniers segments, et au plus
  `ecs.log.max_bytes` octets en tout : au-delà, les segments **les plus anciens** sont rendus
  (le segment du pas en cours, jamais). Un lecteur hors du pas (la scène au lot de service, la
  réplication, `world.change.list`) qui demande une version plus ancienne que le plus vieux
  segment reçoit un **trou** (première et dernière version perdues), jamais un silence, refait
  un parcours complet, et le trou est compté (`log_gaps` dans `world.status`) ;
- un pas qui, à lui seul, dépasse `ecs.log.max_bytes` est gardé quand même jusqu'à la fin de
  ses lecteurs du pas, et compté ; il est rendu dès le pas suivant.

Test : `log_overflow_keeps_step_readers_exact` (100 000 créations et destructions par pas avec
une borne de mémoire minuscule : les réactions du pas voient chaque enregistrement ; un lecteur
d'un pas plus ancien reçoit un trou compté). Lecteurs : la scène, la réplication, les
réactions, l'extraction, les commandes `world.change.list`.

**Les réactions** (ce qui remplace les rappels appelés à la création d'une entité) sont des systèmes ordinaires qui lisent le journal de structure filtré par
type (`RowsAdded<K>`, `RowsRemoved<K>`, `Created`, `Destroyed`). Elles tournent après le point
d'application, dans l'ordre du graphe, en parallèle si leurs accès le permettent. Aucun rappel
n'est appelé au milieu de l'application : rien ne peut y voir un état partiel (CL-9, CL-17).

**Les observateurs de débogage ne changent jamais la simulation** (seconde passe, DEC-144). Un inspecteur, un abonnement `component.changed`, une vue de
débogage lisent les changements **sans devenir des lecteurs du jeu** : un observateur garde son
propre curseur (une version), lit les marques de ligne et le journal de structure au nœud de
lecture de la frontière (par la part du stockage, §3.16 et précision 26 point 1), en partagé, et n'écrit **rien** — ni marque, ni
version de type, ni curseur d'un système. Il ne réveille aucun système, n'en endort aucun, et ne
change ni l'ordre ni le découpage ; il ne force pas non plus le suivi par ligne d'un type suivi par
bloc (il voit alors les blocs changés, ce que `component.describe` dit). Test
`observer_changes_nothing` (L4) : la même partie de 200 pas, avec et sans trois observateurs sur
tous les types, donne la même empreinte `layout` à chaque pas et les mêmes comptes d'exécution par
système ; ce qu'un outil de débogage **écrit** passe par une commande, donc par le relevé, et se
rejoue.

### 3.7 Les requêtes

Une requête déclare ce qu'elle lit (`&T`), écrit (`&mut T`), demande en option
(`Option<&T>`), exige (`With<T>`) ou exclut (`Without<T>`), filtre par changement
(`RowsChanged<T>`, `RowsAdded<T>`, et `AnyRowsChanged<(A, B, …)>` quand une seule des marques
suffit) ou par commutateur (`Enabled<T>`). C'est un vrai type,
`Query<'w, D, F>` (§3.9) : ses accès se lisent par un trait, au moment où le système est
construit.

- **Correspondance.** La requête garde la liste des archétypes qui correspondent, mise à jour
  par le **numéro d'archétype** : à chaque parcours, seuls les archétypes créés depuis le
  dernier sont testés (une opération sur les ensembles de bits). Aucune recherche par nom.
- **Parcours séquentiel**, par bloc : `for_each_chunk` rend, pour chaque bloc, les tranches des
  colonnes demandées, de même longueur, et une écriture **suivie** (§3.6) ; sous `Enabled<T>`,
  `for_each_run` rend une tranche par suite de lignes allumées ; `for_each` va ligne par ligne
  (`TrackedMut<T>`) ; `for_each_changed` ne voit que les lignes marquées depuis la dernière exécution,
  en sautant types, colonnes et blocs.
- **Parcours parallèle : c'est l'ordonnanceur qui découpe** (point A5). L'étape « plan » du
  système rend le nombre de **blocs** de la requête, dans l'ordre de la requête (archétype,
  puis bloc). L'ordonnanceur en fait une plage qu'il coupe à la demande selon ses propres
  réglages (`task.min_blocks_per_batch`, `task.batches_per_participant`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
  §3.7), et l'étape « run » reçoit une plage de blocs. Le monde n'a plus de réglage de
  découpage : `ecs.parallel.min_rows_per_task` et `ecs.parallel.max_tasks_per_worker` de la
  première passe sont retirés. Un bloc de petit archétype compte comme un bloc même s'il est
  partiel ; le plan peut dire, en plus, le nombre de lignes occupées (§3.9). La partie E de
  `prep-ecs` (transmise à `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, §12) n'a lu aucun écart hors du bruit entre lots
  de 1 à 16 blocs ni entre plages contiguës et blocs entrelacés : rien ne change ici.
- **Lecture par handle** (`get(entity)`, `get_mut(entity)`) : la table des entités, la table
  archétype → colonne du magasin, le bloc, la ligne (§3.11). Une écriture par handle exige
  un accès en écriture déclaré au type ; elle emprunte le bloc de la ligne, sans attente.
- **Ordre de parcours** : archétypes dans leur ordre de création, blocs dans l'ordre, lignes
  dans l'ordre. Il ne dépend que de la suite des changements appliqués (§3.8, invariance).

### Précisions de cette partie

Ces précisions complètent le texte de cette partie. Quand l'une contredit un passage plus haut, la précision l'emporte ; entre deux précisions, celle au numéro le plus haut l'emporte.

#### Précision 17 : Demandes de scene-L1 à la réflexion

- **17.1** le lecteur de valeurs de la réflexion accepte `inf` et `-inf` pour un champ flottant (`nan` reste refusé) : une scène garde et relit un infini (`006-scenes-et-sauvegarde/003-architecture-format-et-migration.md` A5.4) *(§3.7)*
- **17.2** le lecteur de valeurs est réutilisable : ses piles se gardent d'une valeur à l'autre (`clear` sans rendre la mémoire) ; un chargement n'alloue plus par composant (DEC-080) *(§3.7, §4)*
- **17.3** les deux points sont écrits par `ecs-L2b`, qui part dès la fusion de `commandes-L1` *(§14)*

#### Précision 31, suite 4 : Seconde relecture d'ecs-L7 : résultat faux, à-coups, coûts

- **31.44** (signalé par l'arrêt 2 du troisième auteur de `frame-L4`, 2026-11-29 ; **précise** le §3.6 et le §3.7) **Une lecture qui n'a jamais lu voit toutes les lignes.** Un monde qui n'a jamais joué de pas marque tout à la version 0 (`World::version`) ; un lecteur filtré par changement dont la version vue est 0 (la première passe d'un système : `since` vaut 0 quand `seen.last` est vide) ne gardait que les marques après 0, et ne voyait jamais une entité née avant le premier pas et jamais changée. Règle : un passage de requête dont `since` vaut 0 ne filtre pas par changement ; le filtre est sauté une fois pour le passage, jamais testé par bloc ni par ligne ; les accès à commutateur gardent leur `marked_since`. C'est ce qu'attend une première passe : tout lui est neuf. Coût : une comparaison par passage ; rien sur un passage ordinaire. La publication de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` n'en dépend pas (`002-boucle-d-image/004-point-de-service-et-publication.md` A21.1). Essai : `a_first_pass_sees_rows_born_at_version_zero`. Lot neuf **`ecs-premiere-lecture`** : `crates/t3dd_ecs/src/query/walk.rs` (et `filter.rs` si le saut du filtre s'y pose), son essai ; hors du chemin de la première fenêtre *(§3.6, §3.7)*
- **31.45** (demandé par `002-boucle-d-image` A21.13 : conformité de la précision 21, majeur B ; **précise** le §3.6, « Le journal de structure ») **Le journal range aussi ses sorties à part.** Chaque enregistrement d'une destruction ou du retrait d'un composant s'écrit en plus dans une seconde suite du journal. Elle a le même format de 16 octets, se segmente par pas comme la première et se garde sur la même fenêtre (`ecs.log.retained_ticks` ; `ecs.log.max_bytes` compte les deux suites), avec la même règle du trou. Le nœud d'application qui écrit une sortie pose aussi, dans un atomique du stockage, la version de la dernière sortie. `StorageShare::removals_since(since, f) -> Result<LogRead, EcsError>` (et `World::removals_since`) lit d'abord cet atomique. Sans sortie après `since`, il rend tout de suite, sans emprunter le journal ; sinon, il n'appelle `f` que pour les sorties. Un emprunt refusé rend `Busy`, comme `log_since`. Coût : à l'application, 16 octets de plus par sortie, rien pour une création, un ajout ou un lien ; à la lecture, une lecture atomique, puis une passe sur les seules sorties. Une naissance de masse ne coûte rien à un lecteur des sorties. Lecteurs : la publication de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, et les modules qui rendent une ressource liée à une entité détruite (Q-3). Essais : `removals_since_skips_births`, `removals_since_reads_one_word_without_removal`, `removals_since_reports_a_gap`, `removals_allocate_nothing_once_warm`. Lot neuf **`ecs-journal-sorties`** : `crates/t3dd_ecs/src/change/log.rs`, `crates/t3dd_ecs/src/change/step.rs` (les deux fonctions), `tests/journal_sorties_*.rs`, une ligne de `docs/help/` sur les sorties ; aucun lot en vol connu sur ces fichiers, à vérifier au lancement *(§3.6, §4, §6)*
- **31.46** (2026-11-30 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, relecture complète du lot `reflect-motifs-a-la-compilation` ; **précise** les points 36 et 41) **(a) La borne haute 4 096 est un accord de défaut, pas un retrait.** Le point 41 l'a décidée pour le travail et la mémoire de compiler un motif (un motif écrit pour grossir : environ 2 Go et des secondes à 65 536, vers 0,2 Go à 4 096). 65 536 venait d'un rang d'instruction sur 16 bits, qui n'existe plus. Le défaut reste 256 ; le plus long motif du dépôt fait 42 instructions ; seul un build qui posait le réglage entre 4 097 et 65 536 s'arrête, sur le message qui dit les bornes. Accordés en place : le tableau des réglages (§9), la précision 25 point 13, les points 36 (e), (g) et (l), 39 (e) et 40 (a). **(b) Le refus d'une boucle trop longue est retiré** : un saut va d'une instruction à une autre du même programme, sa portée ne dépasse donc jamais la taille du programme, au plus 4 096, sous les 32 767 qu'atteint un saut relatif sur 16 bits ; aucun build ne l'atteint. Une assertion à la compilation de `t3dd_reflect_macros` tient `PATTERN_PROGRAM_CAPACITY_MAX <= i16::MAX` : monter la borne au-delà arrête la compilation de la dérivation au lieu de rouvrir un refus caché. La conversion du saut reste faillible (aucune panique) et rend le refus de la place du programme (`Program`). Retirés : la variante `PatternError::Span`, son texte de refus, la constante `PATTERN_LOOP_MOST`, la part « boucle » de `each_refusal_says_what_to_write`, qui prend la capacité à la borne haute au lieu de `usize::MAX`. **(c) Un seul refus pour un rang de 32 bits** : le passage d'un rang à un index et le rang d'un nouveau nœud d'un arbre d'octets ne peuvent échouer sur aucun hôte de macro ; si l'un échouait, ce serait par la taille des classes (les nœuds suivent les intervalles ; un rang d'instruction, au plus 4 096, tient dans tout `usize`) : les deux rendent `Intervals`, et le commentaire du passage le dit. Coût : rien à l'exécution, rien de mesurable à la compilation. Lot : `reflect-motifs-a-la-compilation` *(§3.14, §9)*

#### Précision 45 : Première lecture : tout voir à since égal 0

(a) **`for_each_changed(since)` à `since` = 0 ne filtre pas non plus par changement** : un lecteur qui n'a jamais lu voit toutes les lignes que la requête garde, celles nées à la version 0 comprises, comme le passage dont le `since` vaut 0 (précision 31 point 44) ; le test du suivi est sauté une fois pour l'appel (`Walk::data_since` laissé vide), jamais par bloc ni par ligne. (b) **Où le saut se pose** : dans `src/query/walk.rs` et `src/query/state.rs` (`filter.rs` ne change que par sa documentation) ; une première passe se reconnaît à son `since` nul ; `QueryState` garde, faite une fois à sa construction, la liste des groupes qu'une première passe lit (ceux qui testent plus que des changements) et si l'un d'eux lit un magasin propre au filtre ; à l'ouverture de chaque marche, une seule comparaison (`QueryState::groups_read`) choisit cette liste ou celle de tous les groupes, que la marche lit ensuite telle quelle, par type, par archétype, par bloc et par mot ; à une première passe, les groupes de tests faits seulement de changements ne sont lus ni par type, ni par archétype, ni par bloc, ni par mot ; les groupes de commutateurs (`Enabled`) sont lus comme avant ; quand aucun groupe lu ne lit un magasin propre au filtre, les blocs de ces magasins ne sont pas empruntés. `RowsAdded`, qui lit le journal de structure et non les marques des lignes, garde sa règle : il ne fait pas partie de ce point. Sur un passage ordinaire, rien de plus qu'avant le lot : la boucle des groupes est celle d'avant, sans test par groupe ; une comparaison par marche, aucune allocation. (c) **Quatre essais d'avant vérifiaient l'ancienne règle et sont mis à jour** (hors de la liste du lot, sur l'accord du mainteneur) : `tracked_slice_compares_bits` (`tests/l6a_world/bits.rs`) et `get_mut_marks_only_its_row` (`tests/l6a_world/handles.rs`) jouent d'abord un pas vide, pour que leurs lectures partent de sa frontière et non de 0 ; `a_query_of_eight_filters_is_walked_with_the_filter_of_the_engine` (`tests/l6b_world/prediction.rs`) attend que la première passe fasse bouger une fois les deux corps prédits ici, puis les mêmes pas qu'avant, chaque attente montée d'un ; dans `t3dd_frame`, `failed_step_gives_systems_back_their_state` (`crates/t3dd_frame/tests/l3_cases/step.rs`) attend que le lecteur de changements compte les trois lignes dès sa première passe (`[3, 3, 3]` au lieu de `[0, 3, 3]`), le retour de son état après le pas raté se lisant toujours dans les deux comptes qui suivent. Essais du lot : `a_first_pass_sees_rows_born_at_version_zero` et `a_first_pass_and_an_ordinary_pass_allocate_nothing` (`tests/first_read_walk.rs`, nommé en anglais comme tout identifiant), vus tomber sur le code d'avant (0 et 86 lignes vues au lieu de 600) ; le premier vérifie aussi qu'un archétype sans aucun type d'un `AnyRowsChanged` ne donne aucune ligne à une première passe. 

#### Précision 47 : Sorties du journal de structure précisées



- **47.(a)** **Le mot de la dernière sortie vit dans `WorldCells`, hors du journal** : `crates/t3dd_ecs/src/entity/world.rs` entre dans le lot (accepté par l'agent qui conduit, DEC-233), avec `crates/t3dd_ecs/src/test_support.rs` (l'aide d'essai `log_held`, les octets que tient le journal d'un monde, écrite une fois) et `crates/t3dd_ecs/src/stage/tests.rs` (qui en avait une copie, retirée : il emploie l'aide). Le journal est dans une cellule d'emprunt ; un mot lu « sans emprunter le journal » ne peut donc pas y être. Le champ `last_removal` est posé par `notify` pendant l'emprunt exclusif du journal, quand `append` dit que ses enregistrements tenaient une sortie, ou, si le journal était lu ailleurs, quand une sortie est dans les enregistrements que le journal n'a pas pris : le lecteur emprunte alors le journal et reçoit le trou, jamais un silence. Il ne fait que monter *(§3.6, §4)*
- **47.(b)** **`reserve_log(n)` réserve dans les deux suites** : une série de destructions ou de retraits n'alloue plus rien en écrivant. La première suite est promise jusqu'à la place libre sous `ecs.log.max_bytes`, la seconde jusqu'à ce qui reste ; les deux promesses ensemble ne dépassent jamais la borne, et une promesse de sorties ne reste jamais au-dessus de celle de la première suite. **`reserve_rows` ne réserve que la première suite** (une création n'écrit pas de sortie) et retire de sa place ce que les sorties ont déjà promis *(§3.6, §3.10, §4)*
- **47.(c)** **Hors d'un pas, la borne tient la place des deux suites ensemble, et chacune grandit en doublant.** Aucune place ne passe sous ce qui entre et ce qui est promis ; les plus anciens partent pour le reste. Ce qui est promis à une suite est ce qu'un chargeur lui a réservé au-delà de ce qui entre (`promised`, `promised_removals`). Quand ce qui entre et ces promesses passeraient ensemble la borne, ce qui entre gagne et le reste de la promesse est retiré, d'abord dans la suite des sorties, comme le fait `bound_promises` : ni une réserve ni une écriture ne fait jamais grandir une suite au-delà de la borne. Une suite qui manque de place double (`RING_GROWTH`), jusqu'à la borne moins ce que l'autre doit prendre, jamais d'un seul enregistrement. Elle ne prend la place que l'autre tient au-delà de ses besoins que si cette place suffit à un doublement entier : il n'y a jamais de rendu d'un enregistrement à la fois. Quand elle ne peut même pas prendre ce qui entre, l'autre ne garde que ce qui entre chez elle et sa promesse. Une longue série d'une sorte de changement finit par couper les enregistrements de l'autre sorte : le journal garde alors à peu près toute la borne en enregistrements. Encore au-delà de la borne (un pas trop gros, une borne baissée), la suite qui ne grandit pas rend sa place jusqu'à ses besoins, ou jusqu'à ce que l'autre lui laisse. Puis les plus anciens enregistrements partent jusqu'à ce que chaque suite tienne les siens dans sa place : la somme des places ne passe jamais la borne, et une longue suite de changements à la frontière déplace les suites un nombre logarithmique de fois. La coupe sait qu'un enregistrement coupé libère au plus deux enregistrements, un de chaque suite : les premiers qu'elle doit couper, quoi qu'ils soient, ne sont lus qu'une fois, d'une passe serrée, pour compter leurs sorties ; le reste est lu un à un jusqu'à ce que la coupe libère assez. Essais : `the_two_rings_hold_no_more_than_the_bound_out_of_a_step` ; `a_long_run_at_the_bound_moves_the_rings_a_logarithmic_count_of_times` (100 000 destructions d'un enregistrement, puis 100 000 créations seules, à la borne : au plus 4 × log₂ de la borne de déplacements, puis au moins sept huitièmes de la borne en enregistrements gardés) ; `what_comes_wins_over_a_promise_at_the_bound` (une réserve de la moitié de la borne, puis trois quarts de la borne en créations : la place reste sous la borne) *(§3.6, §6)*
- **47.(d)** **Ce qui reste pour une création** : `append` écrit les deux suites en une seule passe sur les enregistrements : chacun dans la première, une sortie aussi dans la seconde. Une création ne coûte donc qu'un `match` sur sa sorte, sans écriture de plus, et ne déplace jamais la suite des sorties. Hors d'un pas, les sorties sont comptées avant d'entrer, pour la borne *(§3.6, §6)*
- **47.(e)** **Quatre essais existants recalés sur le coût de 16 octets de plus par sortie** (accord du mainteneur : un ancien essai qui ne vérifie que l'ancienne règle d'un changement voulu peut être recalé) : `entity::world::tests::a_destruction_after_a_rekey_that_adds_types_allocates_nothing` réserve le journal (`reserve_log(64)`) avant la mesure, comme un chargeur ; `l3_world` `storage` `log_room` compte un enregistrement réservé dans les deux suites (`records * 2 * 16 + 256`) ; `l3_world` `storage::trim_gives_back_the_spare_chunks_past_the_reserve` compare la mémoire du monde hors du journal (`test_support::log_held`) avant et après le rendu, puis vérifie que le journal reste borné (au plus la place de 2 048 enregistrements dans chaque suite) ; `l4_world` `step::a_step_past_the_bound_is_counted_and_read_at_the_boundary` attend plus de 40 000 enregistrements lus au lieu de 60 000, environ deux tiers de la borne, puisque les deux suites partagent `ecs.log.max_bytes`. Ces deux fichiers d'essai entrent dans le lot : `crates/t3dd_ecs/tests/l3_world/storage.rs` et `crates/t3dd_ecs/tests/l4_world/step.rs` *(§12)*
- **47.(f)** **La lecture des sorties par une part du stockage a son essai** : `a_share_reads_the_removals_in_a_step` (`crates/t3dd_ecs/tests/journal_sorties_world.rs`). Une part gardée d'un pas à l'autre, comme un nœud la garde, lit les sorties par `StorageShare::removals_since` pendant un pas, au nœud qui suit celui des destructions : elle rend les seize destructions du pas, n'alloue rien une fois la fenêtre du journal pleine, et dit le trou à un lecteur plus ancien que la fenêtre *(§4, §12)*

#### Précision 55 : Valeur neuve d'un réglage du graphe de pas : recompilation



- **55.1** **Les deux défauts, constatés.** (a) Une valeur neuve de `ecs.spatial.depth_passes` (portée `global`) ou de `ecs.authority.check` (portée `track`), tous deux à cible `step_graph`, attend son rechargement ; la valeur qui tourne ne change pas, aucun ensemble n'est changé, et le nœud S3 ne la voyait ni par `take_changed_sets` (où il appelle `check_passes`) ni par `pending_reloads` (qu'il ne lisait pas, et qui ne suivait pas l'ensemble commun, `001-socle-du-moteur-et-reglages/218-reglages-decision-039-les-attentes-des-valeurs-communes-lues-par-ci.md`) : aucun graphe n'était recompilé, et personne ne disait `Reloaded` ; la valeur attendait pour toujours. (b) **Même recompilée, une recette du même ensemble de modules était jetée** : le nœud S3 la bâtit à la génération en vigueur (l'ensemble ne change pas), et la façade jette les graphes « pas au-dessus de la génération en vigueur » (`out_of_date`, `crates/t3dd_engine/src/run/source.rs`), sauf ceux d'un mode d'autorité attendu ; une recette due pour un compte de passes (`check_passes`) ou pour les types du monde principal (`ModuleHost::types_changed`) ne venait donc jamais en vigueur dans le moteur (les essais de `t3dd_module` ne compilent que la recette postée, sans la façade, et ne le voyaient pas) *(§3.9 ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6)*
- **55.2** **Le nœud S3 lit les attentes du graphe de pas** (`ModuleHost::serve`, `crates/t3dd_module/src/host/graph_reload.rs`, neuf) : à chaque passage où le service des réglages lui est prêté, `pending_reloads(STEP_GRAPH_RELOAD)` pour le monde principal (`ServiceContext::track`) et `pending_common_reloads(STEP_GRAPH_RELOAD)` ; une attente qui commence, change ou finit rend une recette due (`recipe_due`), marquée « portée » (la prochaine recette la tient), et retire un `Reloaded` dû pour des graphes qui ne la tiennent pas. La recette lit les comptes par `common_count`, la valeur effective (celle qui attend) : rien à ajouter au remplissage (`fill`). Pour `ecs.authority.check` du monde principal nommé parmi elles, l'hôte demande le mode de sa valeur effective (`ModuleBoard::authority_waits`, le chemin du mode d'autorité de la précision 25 point 31, inchangé) : la recette est bâtie pour lui, ses graphes le portent, la liaison le pose sur le monde (`bind_graphs`). La cible a son nom une fois : `t3dd_ecs::STEP_GRAPH_RELOAD` (`src/stage/decl.rs`), que le refus des passes (`recompiles_the_graph`), un essai des règles et l'hôte lisent *(§3.9 ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6)*
- **55.3** **`Reloaded`, une fois, après la mise en vigueur de la bonne recette.** L'identité de la recette qui tient les attentes est gardée (`RecipeId`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent` (archive)) ; une recette bâtie ensuite les tient aussi (elle lit les mêmes valeurs effectives) et prend sa place ; quand la façade dit en vigueur les graphes de **cette** recette (`ModuleHost::recipe_in_force(generation, recipe)`) et qu'aucune attente n'a bougé depuis, `Reloaded { target: STEP_GRAPH_RELOAD, module: None, track: Some(<monde principal>) }` est dû ; le passage suivant du nœud S3 prêté au service le pousse (`SettingsService::push`), et le nœud S1 du lot suivant l'applique : les valeurs du monde principal et les valeurs communes qui attendaient deviennent celles qui tournent, **jamais avant** que les graphes qui les tiennent tournent. File du service pleine : il reste dû, essayé au lot suivant. Graphes de cette recette refusés (`ModuleHost::recipe_refused`) : les attentes restent, la prochaine recette bâtie les porte ; aucune n'est rendue due pour elles (une compilation refusée le serait encore). Les fins d'attente que fait ce `Reloaded`, dites par le lot qui l'applique, ne demandent rien (sans quoi chaque `Reloaded` ferait bâtir une recette de plus et en dire un second) ; une attente qui commence ou change dans ce lot compte toujours. Les mondes autres que le principal : l'hôte ne bâtit que les graphes du monde principal ; leurs attentes de `step_graph` restent ce qu'elles sont aujourd'hui, écart dit, non tenu par ce lot. **Une valeur commune** (`ecs.spatial.depth_passes`) **dans un monde non principal déjà compilé** : ce monde garde l'ancien nombre de passes, alors que le `Reloaded` du monde principal dit la valeur en vigueur (le registre la tient pour courante dans l'ensemble commun). **Porteur : le lot `mondes-graphe-de-pas`**, inscrit au plan par l'agent qui conduit (`005-table-des-lots.md`), qui fera recompiler le graphe de pas des mondes non principaux et fermera cet écart (aucun lot d'avant ne le faisait : `frame-mondes-pretes` prête des mondes à un passage, `frame-regel` regèle les types) ; la page `docs/help/en/world/placement.md` le dit *(§3.9, §3.10)*
- **55.4** **Une recette renouvelée vient en vigueur à sa génération** : `GraphRecipe::renews_graphs_in_force()` (public) dit qu'une recette vient en vigueur même à la génération en vigueur : bâtie pour un mode d'autorité attendu (comme avant), **ou bâtie parce qu'une recette était due pour ce que les graphes tiennent** (`recipe_due` : un compte de passes, des attentes du graphe de pas, les types du monde principal) ; la façade le lit à la place du seul mode (`out_of_date(generation, renews, in_force)` ; champs `renews` de `Compiled` et `CompileHold`). **Un défaut corrigé, pas un changement de promesse** (accepté par l'agent qui conduit le 2026-12-10) : la recette due pour des types changés (`types_changed`) était jetée à tort par la façade ; elle vient désormais en vigueur, comme ce chemin le promettait déjà *(`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 ; `crates/t3dd_engine/src/run/source.rs`)*
- **55.5** **Un lot sans l'hôte** (`ModuleBoard::take_missed`, une faute de la façade) : les attentes du graphe de pas qu'il a dites, celles du monde principal et des valeurs communes, le comptent comme un lot manqué (`settings_missed`) ; le premier lot qui prête l'hôte les tient pour bougées (recette due ; mode d'autorité relu dans le registre par le nom de sa déclaration, `DeclIndex::lookup`, sans allocation, et demandé seulement si sa valeur effective n'est pas celle qui tourne). Une fin d'attente faite par le `Reloaded` de l'hôte, dite par un lot manqué, fait alors bâtir une recette de plus et dire un second `Reloaded` sans effet : sur ce seul chemin de faute *(`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6)*
- **55.6** **Coût** : au repos, deux lectures de listes vides par passage du nœud S3 prêté au service, et un booléen ; aucune horloge, aucune allocation, aucun verrou. Le `Reloaded` poussé entre dans la file du service, dont la place est gardée d'un lot à l'autre. Rien sur le chemin d'une image *(§4)*
- **55.7** **Deux recettes d'une génération se distinguent** (décidé par l'agent qui conduit le 2026-12-10 : un `Reloaded` dit avant la mise en vigueur est un résultat faux) : les graphes recompilés gardent la génération de l'ensemble en vigueur, si bien que la génération seule ne dit pas quelle recette vient en vigueur ; une recette plus ancienne de la même génération, déjà en compilation quand les attentes bougent, aurait fait dire `Reloaded` avant que les graphes qui tiennent la valeur tournent. La façade rend donc l'identité de la recette avec sa génération, à sa mise en vigueur comme à son refus, et seule la mise en vigueur de la recette qui tient les attentes fait dire `Reloaded` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent` (archive)). L'identité est aussi la clé du vol de la recette, du mode d'autorité atteint et du refus dit sans module ; l'ensemble en vigueur et l'échec des allumages d'une génération plus basse restent jugés par la génération ; une recette jetée comme périmée est dite à l'hôte, qui en rend une autre due si elle tenait les attentes (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent` (archive) point 3b, relecture complète tour 1) *(`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6)*
- **55.8** **Les fichiers du lot** : `crates/t3dd_settings/src/commands/service.rs` et `src/commands/mod.rs` (`001-socle-du-moteur-et-reglages/218-reglages-decision-039-les-attentes-des-valeurs-communes-lues-par-ci.md`) ; `crates/t3dd_ecs/src/stage/decl.rs`, `src/stage/mod.rs`, `src/lib.rs` (`STEP_GRAPH_RELOAD`), `src/registry/rules.rs` (un essai le lit) ; `crates/t3dd_module/src/host/graph_reload.rs` (neuf), `src/host/serve.rs` (trois ajouts délimités : la lecture dans `serve`, `had_work`, `fill` qui donne l'identité), `src/host/mod.rs` (les champs), `src/host/recipe.rs` (`renewed`, `renews_graphs_in_force`, `RecipeId`, `GraphRecipe::id`), `src/lib.rs` (`RecipeId` exporté), `src/host/board.rs` (`take_missed`), `src/service.rs` (la piste principale donnée à `take_missed`), `tests/cases/passes.rs`, `tests/cases/commands.rs` (`module_status_reads_the_host`, la génération voulue d'après `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent` (archive) point 3b (d)) ; `crates/t3dd_engine/src/run/source.rs` (points 4 et 7, son essai) ; `docs/help/en/world/placement.md`, `docs/help/en/world/systems.md` (une phrase chacun) *(§14)*
- **55.9** **Essais** : `a_count_of_passes_written_on_a_running_host_compiles_the_graph_again` (`t3dd_module`, `tests/cases/passes.rs`) : `ecs.spatial.depth_passes` écrit sur un hôte en marche (le fichier du projet relu) ; la recette suivante compile la propagation en le nouveau nombre de nœuds, elle se renouvelle à sa génération, la valeur attend tant que ses graphes ne sont pas en vigueur, puis un seul `Reloaded` (une valeur rendue courante), aucune recette de plus, rien de dû ensuite ; `a_mode_of_authority_written_on_a_running_host_compiles_the_graph_again` : de même pour `ecs.authority.check@<monde principal>` = `remote`, la recette et ses graphes portent le mode ; `a_renewed_recipe_of_the_generation_in_force_is_compiled` (`t3dd_engine`, `run/source.rs`) : une recette due à la génération en vigueur est compilée et portée, non jetée. **Vérifié en échec sur le code d'avant** : sans la lecture des attentes, les deux premiers échouent (aucune recette) ; sans le filtre des fins dites par son propre `Reloaded`, ils échouent (une recette de plus) ; avec l'ancienne règle de la façade, le troisième échoue (graphes jetés). `only_the_graphs_of_the_recipe_that_holds_the_waits_say_them_reloaded` (`t3dd_module`) : une recette plus ancienne de la même génération (due pour les types) est prise par la façade, puis le compte est écrit et une recette plus neuve le tient ; la mise en vigueur des graphes anciens ne dit rien pendant trois lots, la valeur attend ; celle des graphes neufs dit un seul `Reloaded` ; **vérifié en échec** quand la mise en vigueur ne regarde pas l'identité (le `Reloaded` est dit dès les graphes anciens) *(§12)*

#### Précision 77 : Échéance d'une porte de cadence : pas de réouverture

- **77.1** **Précise la précision 24 point 37 (b) et la phrase du §3.6** « une échéance qu'un système hors de sa cadence retient n'est pas dans `World::next_deadline` », **sans rien en retirer** : (i) une porte fermée ne laisse jamais dans la case une échéance passée : le plan du nœud l'en sort et la garde (`NodeState::held`), et `World::next_deadline` ne donne jamais un pas passé ; (ii) le plan ne compare plus cette échéance à chaque pas ; (iii) la fin du pas ne réveille pas le graphe à chaque pas pour un système hors de sa cadence. **Ce qui s'ajoute** : quand la porte est fermée par une cadence seule, le paramètre dit quand elle se rouvre (`SystemNeed::reopens_at`, point 6), et la case reçoit **le pas où elle se rouvre** — le premier pas qui finit à cet instant ou après, à pas fixe ; l'instant, comparé, à pas variable — : `next_deadline` et `next_deadlines` le donnent, la piste dort jusque-là et le système est rappelé à ce pas, comme sur une piste qui ne dort jamais ; plus aucune échéance manquée, et aucun réveil à chaque pas. Une porte fermée sans pas de réouverture (un quota de zéro, un module éteint, un canal fermé) ne donne rien : l'échéance attend dans le nœud que la porte s'ouvre. **Invariant, dont dépend la promesse 24 point 37 (b)** : une famille garde sa piste éveillée tant que sa porte peut se rouvrir sans réveil (`StepQuota` déclare un accès qui change à chaque pas) ; sans lui, l'échéance gardée dans le nœud ne serait jamais servie sans un réveil. Essai `a_family_keeps_its_track_awake_while_a_gate_shut_without_reopening_holds_a_deadline` (`t3dd_frame`, `tests/l3_cases/family.rs` : la seconde passe d'une famille fermée par son réglage, sans pas de réouverture ; la piste reste éveillée à chaque pas), qui casse si une telle porte laisse un jour sa piste dormir. *(§3.6, §3.9)*
- **77.2** **La case d'échéance porte deux drapeaux** (`DeadlineCell`, à côté de ses trois mots, dans ses 32 octets alignés : la règle « jamais à cheval sur deux lignes de cache » tient). **« Retenue »** : posé seulement quand une porte de cadence donne son instant de réouverture dans un monde qu'aucune piste n'a encore fait avancer, qui n'a pas d'ancre pour en faire un pas ; `next_deadline` y donne alors le pas suivant. **« Réouverture »** : ses mots sont le pas de réouverture, trouvé sous l'ancre et le mode du monde à ce moment ; quand l'un d'eux change pendant que la piste dort (`World::open_step`, `DeadlineCell::settle`), la case est ramenée au pas suivant : le nœud la trouve atteinte, sa porte fermée, et redemande le pas de réouverture sous la nouvelle ancre (le pas gardé, en numéro à pas fixe ou en instant comparé au début du pas à pas variable, ne suit plus la règle « le premier pas qui finit à cet instant ou après », et le rappel arrivait une période trop tard). Un pas abandonné rend le drapeau avec les mots. Les deux levés par le plan qui joue le nœud ; le plan du nœud les écrit, et le retour d'un pas abandonné (`NodeRewind::give_back`) réécrit « réouverture », sans verrou ni allocation ; `World::next_deadline` lit le premier, une lecture de plus par système rappelé. *(§3.6)*
- **77.3** **`World::next_deadlines(graph) -> (Option<TickIndex>, Option<SimInstant>)`** (neuf, public) : les échéances des systèmes du graphe par sorte, le plus petit pas demandé (`at`, `after`, ou le pas suivant tant qu'une porte fermée en retient une) et le plus petit instant de temps simulé demandé (`after_duration`). Ce que lit la fin du pas d'une piste à pas variable (`002-boucle-d-image/005-scene-immobile-et-latence.md` A63.10) : un pas ne s'atteint qu'en jouant ceux d'avant, un instant par un pas qui couvre le temps jusqu'à lui. Trois lectures par système rappelé, aucune pour les autres, rien d'alloué. *(§4)*
- **77.4** **Essais** : `a_shut_gate_leaves_no_past_deadline` devient `a_gate_shut_without_a_reopening_keeps_its_deadline_in_its_node` (la porte tenue par une ressource du monde, fermée sans pas de réouverture) : `next_deadline` donne l'échéance tant qu'elle n'est pas passée, puis plus rien, jamais un pas passé ; la porte rouverte, le système joue sans que rien de ce qu'il lit n'ait bougé, et redemande ; pas encore dû, rien. `a_gate_shut_by_a_cadence_gives_the_step_it_reopens_at` (une cadence de période 4) : après l'échéance, `next_deadline` donne le pas de réouverture, le système joue à ce pas ; vu échouer quand le pas de réouverture est ignoré. `a_reopening_follows_a_change_of_rate_while_its_track_sleeps` : la piste passe de 120 à 60 pas par seconde pendant le sommeil ; au premier pas sous la nouvelle ancre, `next_deadline` donne le pas où la famille s'ouvre, et le système y joue, ni avant ni après ; vu échouer sans le drapeau « réouverture ». *(§12)*
- **77.5** **Fichiers** : `crates/t3dd_ecs/src/stage/{need,node,support,attribute_tests}.rs`, `crates/t3dd_ecs/src/change/step.rs`, `crates/t3dd_ecs_macros/src/{system,needs}.rs` (point 6) (exception du lot `frame-L5b`, `002-boucle-d-image/001-frame-sommaire-et-validation.md` A63). **Coût** : au pas où une porte fermée sort une échéance de sa case, un mot gardé dans le nœud, cinq écritures pour vider la case (`DeadlineCell::clear`) et au plus quatre pour le pas de réouverture ; au plan d'un nœud rappelé qui joue, une lecture de « réouverture » et deux écritures (sa remise au retour en arrière et à la case) ; à un changement d'ancre ou de mode, `settle` fait jusqu'à trois lectures par échéance (le drapeau, l'instant, le pas demandé) ; une lecture de plus par système rappelé à la fin d'un pas ; `reopens_at`, une fois, au pas où une porte fermée sort une échéance passée de sa case, avec, à pas fixe, une division pour le pas de réouverture. *(§6)*
- **77.6** **`SystemNeed::reopens_at(state, plan) -> Option<SimInstant>`** (neuf, public, `None` par défaut) : quand la porte du paramètre est fermée par une cadence seule, l'instant de temps simulé à partir duquel la fin d'un pas la rouvre. Le corps d'un système (`SystemBody::reopens_at`, que `#[system]` et la dérivation des paramètres composés écrivent) en prend le plus tardif parmi ses paramètres fermés (`__support::latest_reopening`), et `None` dès que l'un d'eux n'en dit rien ; un corps écrit à la main garde `None`. Lu une fois, au pas où la porte fermée sort une échéance passée de sa case ; le nœud en fait le pas où la porte se rouvre (`DeadlineCell::ask_reopen` : à pas fixe, le pas qui tient la nanoseconde d'avant cet instant, jamais avant le pas suivant, une division ; à pas variable, l'instant comparé). Un instant, non un pas : la cadence d'une famille est un débit de temps simulé (`FamilyCadence::Rate`), que seul le monde, qui tient l'ancre de son débit, sait changer en pas. `StepQuota` le donne : le prochain instant du débit de sa famille (`RateOpening`), quand sa passe et sa part du quota l'ouvriraient ; quelques lectures, rien d'alloué. **État de l'art (DEC-313), vérifié sur internet le 2026-12-16** : un pas fixe avance d'un pas entier chaque fois que le temps accumulé atteint le pas (https://gafferongames.com/post/fix_your_timestep/, la boucle `while ( accumulator >= dt )`) ; un pas fixe tourne autant de fois que le temps accumulé contient de pas ; la division entière arrondie vers le haut est `u64::div_ceil` (https://doc.rust-lang.org/std/primitive.u64.html). Retenu : le pas de réouverture est le pas qui tient la nanoseconde d'avant l'instant (une division entière, l'inverse exact de `tick_start`), soit la division arrondie vers le haut du temps écoulé ; aucune boucle sur les pas, aucun flottant. *(§3.6, §4)*
- **77.7** **`World::unnamed_writes_in(step) -> UnnamedWrites`** (neuf, public, avec `UnnamedWrites { structure, event, exclusive_resource }`, exporté par `change`) : ce qui a écrit dans un pas sans nommer de nœud, par cause, les lectures de `written_in` au-delà des nœuds faites une à une : un enregistrement du journal de structure (ou le journal tenu ailleurs, par un nœud exclusif), un événement rangé, une ressource écrite hors des nœuds qui la déclarent (`World::resource_written_out_in`, lu aussi par `resources_written_in`). Ce que `frame.idle.verify` dit quand `writers_in` ne nomme aucun système (`002-boucle-d-image/005-scene-immobile-et-latence.md` A13.92 (d), précision 63 point 12). Quatre lectures, rien d'alloué, rien de changé ; lu avant `written_in`, sous `verify` seulement. **Fichiers** : `crates/t3dd_ecs/src/change/{step,mod}.rs`, `crates/t3dd_ecs/src/resource/mod.rs`. Essai `unnamed_writes_in_tells_each_cause` (`tests/track_step_world.rs` : un pas sans écriture, puis une entité créée, un événement rangé, une ressource écrite hors de ses nœuds, chacun seul). *(§4)*
- **77.8** **Un passage quitté par une panique rend son échéance** (issue 113). Le plan prend l'échéance avant le passage ; la panique coupe le système avant qu'il redemande la suivante, et le pas continue. À la sortie du passage, `SystemNode` rend à sa case l'échéance d'avant, ou garde la plus proche si le système en avait déjà redemandé une. À son plan suivant, le système compare avec ce qu'il comparait avant ce passage : un premier passage qui panique reste un premier passage. Ce que le système a déjà écrit reste écrit, et une lecture d'événements menée à sa fin n'est pas refaite ; une lecture que la panique coupe est refaite en entier, comme avant cette précision (le curseur avance à la fin de la lecture). Repris par `task.system.resume`, il tourne donc dès le premier pas si son échéance est passée. Essais : `a_run_that_panics_keeps_its_deadline`, `a_first_run_that_panics_is_a_first_run_again` (`crates/t3dd_ecs/tests/l6a_world/rewind.rs`) ; sur la piste du moteur, endormie puis réveillée par la reprise : `the_deadline_of_a_system_suspended_wakes_nothing` (`crates/t3dd_frame/tests/systems.rs`). Le pas de la reprise n'alloue rien.
