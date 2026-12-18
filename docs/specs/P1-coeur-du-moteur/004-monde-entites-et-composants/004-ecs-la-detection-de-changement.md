# ecs — 3. Architecture … 3.7 Les requêtes (partie 2/2)
Index : [ecs.md](001-ecs-sommaire-et-validation.md)

### 3.6 La détection de changement

**Les versions.** Une `WorldVersion(u64)` est donnée à chaque **nœud** du graphe d'un pas
(système, barrière, nœud d'application) : rang du nœud dans l'ordre du graphe, à partir de la
base du pas. Elle ne vient ni d'une horloge ni d'un compteur atomique : la même suite de pas
donne les mêmes versions, à 1 comme à 64 workers. Deux nœuds dont les accès se contredisent
sont ordonnés par le graphe : celui qui passe après a une version plus grande. Sur 64 bits,
les versions ne rebouclent pas (2⁶⁴ à un million par seconde : plus de 500 000 ans).
Le rang est le `NodeRank` que donne `TaskContext` (`ordonnanceur.md` §3.7, accepté) ; il change
avec la version du graphe, quand le graphe est recompilé ; comme la base de chaque pas avance
du nombre de nœuds du graphe qui vient de tourner, les versions restent croissantes même quand
le graphe change. La base par pas appartient à la piste, dans l'entrée du lot (`frame.md` §13, accepté).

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
l'ordonnanceur fait de toute façon (budget **proposé** par `ordonnanceur.md` §3.8 : de l'ordre de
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
- tout type déclaré `tracking = rows` par son auteur ; c'est ce que `frame.md` doit déclarer pour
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
`bevy_ecs` 0.20.1 garde des marques de 32 bits et repasse sur **toutes** à intervalle
(`check_change_ticks`, `CHECK_TICK_THRESHOLD` = 518 400 000, lu dans son source) : ce coût
proportionnel au monde n'existe pas ici. Essai à l'appui (§10).

**L'activation des systèmes** (accord avec `frame.md` §3.10). Chaque système a une activation,
déduite de ce qu'il déclare :

| Activation | Comment elle est obtenue | Ce que fait « plan » |
|------------|--------------------------|----------------------|
| **sur changement** (défaut) | le système ne lit que des données dont le monde suit les versions | zéro plage si aucun type lu n'a bougé depuis sa dernière exécution |
| **à chaque pas** | le système lit une ressource déclarée `changes_every_step` — l'horloge du pas de `frame.md` (`SimClock`) l'est ; le monde ne connaît que la propriété, pas la crate qui la définit | ses plages, à chaque pas |
| **à une échéance** | le système reçoit le paramètre `WakeAt`, où il pose le pas où il veut être rappelé ; la plus proche échéance de tous les systèmes est réduite en fin de pas pour `frame.md` | zéro plage avant l'échéance, sauf si un type lu a bougé |
| `always` (déclaré) | un système sans entrée qui doit tourner à chaque passage | ses plages, toujours ; il garde la piste éveillée |

**« Le pas a-t-il écrit ? » sans compteur partagé** (`frame.md` §3.10). La première passe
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

**Les réactions** (ce qui remplace les observateurs de Mass et les rappels de création de
l'objet géré) sont des systèmes ordinaires qui lisent le journal de structure filtré par
type (`RowsAdded<K>`, `RowsRemoved<K>`, `Created`, `Destroyed`). Elles tournent après le point
d'application, dans l'ordre du graphe, en parallèle si leurs accès le permettent. Aucun rappel
n'est appelé au milieu de l'application : rien ne peut y voir un état partiel (CL-9, CL-17).

**Les observateurs de débogage ne changent jamais la simulation** (seconde passe, DEC-144,
`etude-debug.md` §4, point 5). Un inspecteur, un abonnement `component.changed`, une vue de
débogage lisent les changements **sans devenir des lecteurs du jeu** : un observateur garde son
propre curseur (une version), lit les marques de ligne et le journal de structure au nœud de
lecture de la frontière (par la part du stockage, §3.16 et amendement 26 point 1), en partagé, et n'écrit **rien** — ni marque, ni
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
  réglages (`task.min_blocks_per_batch`, `task.batches_per_participant`, `ordonnanceur.md`
  §3.7), et l'étape « run » reçoit une plage de blocs. Le monde n'a plus de réglage de
  découpage : `ecs.parallel.min_rows_per_task` et `ecs.parallel.max_tasks_per_worker` de la
  première passe sont retirés. Un bloc de petit archétype compte comme un bloc même s'il est
  partiel ; le plan peut dire, en plus, le nombre de lignes occupées (§3.9). La partie E de
  `prep-ecs` (transmise à `ordonnanceur.md`, §12) n'a lu aucun écart hors du bruit entre lots
  de 1 à 16 blocs ni entre plages contiguës et blocs entrelacés : rien ne change ici.
- **Lecture par handle** (`get(entity)`, `get_mut(entity)`) : la table des entités, la table
  archétype → colonne du magasin, le bloc, la ligne (§3.11). Une écriture par handle exige
  un accès en écriture déclaré au type ; elle emprunte le bloc de la ligne, sans attente.
- **Ordre de parcours** : archétypes dans leur ordre de création, blocs dans l'ordre, lignes
  dans l'ordre. Il ne dépend que de la suite des changements appliqués (§3.8, invariance).

