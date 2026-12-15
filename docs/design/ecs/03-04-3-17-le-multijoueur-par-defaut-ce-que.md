# ecs — 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136) … 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)
Index : [ecs.md](../ecs.md)

### 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136)

**La règle.** Le mainteneur veut que tout soit pensé pour le multijoueur dès P1, et qu'un jeu
solo puisse retirer les modules du réseau et du serveur sans rien payer pour eux (DEC-136 et sa
précision du 2026-11-18). D'où deux étages, que ce design tient séparés :

| Étage | Ce qu'il contient | Ce qu'il coûte à un jeu solo sans module réseau |
|-------|-------------------|-------------------------------------------------|
| **la forme**, toujours là (socle) | drapeau `predicted` par type, commutateur `Predicted` par entité, systèmes et ressources `predicted`, empreintes par composant, `WorldSeed` et `Random`, `PlayersResource`, refus des écritures hors de l'autorité, plusieurs mondes sans rien de global, et trois points d'accroche génériques (fenêtre minimale du journal de structure, puits des lignes retirées, contrôle des enregistrements) | des descripteurs statiques, une ressource de 16 octets, la table des joueurs par monde ; aucune marque de plus, aucun nœud, aucune copie ; le refus de l'autorité, éteint, coûte une lecture de booléen par point d'application |
| **la mécanique**, sous l'option `rollback` (photo du pas, retour en arrière, cimetière) et l'option `replication` (marques imposées par `replicated`), toutes deux dans le seul lot `ecs-L10` pour la première, et réduites à une constante lue à l'inscription des types pour la seconde | §3.17.2 | **rien** : un jeu qui ne prend pas le module réseau n'active pas ces options, leur code n'est pas compilé (DEC-101) ; preuve par la marque de construction de `core.md` §3.6 |

Un jeu solo est donc **un seul monde qui fait foi** : ni seconde piste, ni copie, ni
sérialisation, ni prédiction, ni anneau de retour en arrière (`frame.md` §3.15). Sa logique
est la même que celle d'un serveur : les mêmes systèmes, les mêmes commandes estampillées
(`commandes.md` §3.16).

#### 3.17.1 La forme, toujours là

**Ce qui se prédit, déclaré par type.** `#[component(predicted)]` dit qu'un client garde de ce
composant une copie qu'il fait avancer seul puis corrige. La dérivation exige `Copy` (une
photo est une copie de lignes) et le stockage dense (le magasin par clé n'a pas de colonnes à
ombrer en P1 : un amendement l'ouvrira si un besoin le montre), et refuse `tracking = "chunks"`.
`#[resource(predicted)]` fait de même pour une ressource, qui est soit `Copy`, soit d'une
**capacité fixée à sa création** et copiable sans allocation (trait `RollbackCopy` :
`copy_into(&self, dst: &mut Self)`, la réserve de la photo étant prise à la création, de même
capacité) : c'est le cas de `PlayersResource`, dont la table a la capacité
`command.play.max_players` (`commandes.md` §3.16), et de `WorldSeed`, qui est `Copy`. Un
composant non prédit n'est jamais photographié : ce qui fait foi est reçu du serveur (P9), ce
qui est local (rendu, interface) ne se rejoue pas — la règle que l'étude dégage
(`docs/references/etude-multijoueur.md`, « Ce qui doit être exclu du retour en arrière ») ; son,
effets, interface, caméra restent hors de la photo, et leurs effets sortent datés par pas
(`frame.md` §3.15).

**Ce qui se prédit, choisi par entité.** Le commutateur `Predicted` (un bit par ligne, §3.5)
marque les entités qu'un client prédit — son personnage, ce qu'il tient, ce qu'il touche ; P9
le pose et le retire selon la distance ou l'intérêt (la « prédiction coupée » de Photon
Quantum 3, §8). Les autres entités suivent l'état reçu. Basculer le bit ne déplace rien.

**Ce qui tourne dans un monde qui prédit.** `#[system(predicted)]` inscrit un système dans le
**graphe de resimulation** d'une piste qui prédit (`frame.md` §3.15). En portée `marked` (un
client de P9, §3.17.2), ses requêtes y reçoivent le filtre `Enabled<Predicted>` en plus du leur :
une resimulation ne rejoue que l'ensemble prédit,
ce qui est la condition pour qu'elle tienne dans une image à 120 pas par seconde (12 pas à
rejouer pour 100 ms d'aller-retour, 24 pour 200 ms ; même étude, « Coût d'une mauvaise
prédiction »).

**Les systèmes dérivés** (`#[system(predicted, derived)]`). Un système qui n'écrit que des types
**déduits** d'autres types (`#[component(predicted, derived)]`) et qui donne le même résultat
quand il tourne deux fois (la propagation des placements, qui ne calcule `GlobalPlacement` qu'à
partir de `Placement` et de la hiérarchie) garde le comportement `predicted` — il est dans le
graphe de resimulation, ses types sont photographiés — mais **ne reçoit jamais le filtre
d'entités** : ni dans le graphe de resimulation, ni dans le graphe du pas d'un monde en `remote`.
Chez un client de P9, il recalcule donc la position monde des entités reçues du serveur comme de
celles qu'il prédit (test `derived_system_ignores_entity_filter`). La dérivation refuse
`derived` sur un système qui écrit un type non déduit.

**Dans le graphe du pas**, le filtre ne s'ajoute que dans un monde en `remote`
(ci-dessous), dont l'autorité est sur une autre machine et qui reçoit l'état des autres
entités ; ailleurs — un monde qui fait foi, ou une piste solo rendue `predicting` pour pouvoir
rembobiner (`frame.md` §3.15) — le graphe du pas est celui d'aujourd'hui, et rendre une piste
`predicting` ne change rien à ce que fait le jeu (test `resim_enable_changes_nothing`,
`frame.md` §12).

**Ce qui s'écrit hors de l'autorité est refusé** (DEC-136, point 4). Le monde a un mode
d'autorité, `ecs.authority.check` (§9), par monde : `off` (le monde qui fait foi, et la piste
miroir de P1, qui rejoue tout en marche liée, `frame.md` §3.15) ou `remote` (un monde qui prédit
et dont l'autorité est ailleurs, P9). En `remote`, trois règles, sans coût par ligne :

- **un système d'autorité ne tourne pas** : un système qui n'est pas `predicted` et qui écrit un
  type `replicated` est un système du monde qui fait foi ; à la compilation du graphe d'une piste
  en `remote`, il n'y est pas placé, et la liste de ces systèmes se lit (`system.list`, champ
  `authority_only`). Ce qu'il aurait écrit arrive par la réplication (P9). Un système non prédit
  qui n'écrit que des types locaux (un effet, une interface) tourne ;
- **la structure d'une entité dont on n'a pas l'autorité ne change pas** : au nœud de plan, qui
  lit déjà chaque enregistrement (§3.8), une destruction, un ajout ou un retrait visant une
  entité dont `Authority.owner` n'est pas la machine du monde (`World::local_machine`) et qui ne
  porte pas `Predicted` est retiré, compté (`authority_refused` dans `world.status`) et signalé
  (`world.authority_refused`) ;
- **ses valeurs non plus**, par les deux chemins qui restent hors des systèmes : une écriture
  différée (`DeferredWriter` qui vise un handle) est refusée au même nœud de plan ; une écriture
  d'un gestionnaire de commande de jeu (`PlayCtx`, au nœud 1, hors du chemin chaud des systèmes)
  passe par un accès au monde qui, dans un monde en `remote`, lit `Authority` et `Predicted`
  de l'entité visée avant d'écrire et refuse de même. Un système prédit n'écrit que des entités
  `Predicted` (son filtre), un système d'autorité n'est pas dans le graphe : il ne reste aucun
  chemin d'écriture non contrôlé, hors des commandes d'outil (ci-dessous).

En `off`, le nœud de plan et l'accès du nœud 1 lisent un booléen et passent : rien n'est payé
quand il n'y a qu'une machine. Le mode se pose par `World::set_authority_check` (lot L5, l'API du
monde : les tests de L5 et L6 s'en servent) ; le réglage `ecs.authority.check` (lot L8) ne fait
qu'appeler cette fonction à son application. Une commande d'outil (`component.set`) sur un monde qui prédit reste permise (elle
sert au débogage), et l'état reçu l'écrasera.

**Empreintes par composant** (détecter une désynchronisation, P9 ; prouver l'accord du solo et
du multijoueur, `frame.md` §12). `World::fingerprint_components(filter, keys, out)` rend, pour
chaque type du filtre, `(nom stable, ContentHash)`, **rangés par nom stable**, jamais par clé de
type (une clé est locale à une construction, §3.4) ; les entités rangées par **identité** —
`NetIdentity` si elle existe, sinon `StableIdentity`, sinon (forme `layout`) l'index —, les
flottants par leurs bits, **chaque NaN ramené à un seul motif** et `-0.0` gardé : deux machines
qui ont le même état rendent la même empreinte, même si leurs mondes n'ont pas les mêmes modules
ni le même nombre de workers. Calculée à la demande (une commande, un test, une tâche de P9 dans
le nœud de lecture de la frontière) : rien quand personne ne la demande.

**L'aléa est dans le monde.** Le monde porte `WorldSeed` (128 bits, ressource `predicted`),
posée à sa création à partir de la graine de session (`id.session_seed`) et de son rang de
création, donc la même au rejeu, et imposée par le monde qui fait foi à ses clients
(`frame.md` §3.15, P9). Le paramètre `Random` ne tient **aucun état** et n'a pas de générateur à
lui : `random.draw(key, tick, index)` appelle **`t3dd_math::draw`**, le seul générateur du moteur
(Philox 4×32 à 10 tours, sans état, entiers seulement, `core.md` §3.16 point 2), avec pour clé
`t3dd_math::draw::key_from_seed(WorldSeed)` (la moitié haute de la graine en clé de Philox, la moitié
basse en compteur : les 128 bits comptent), **calculée une fois par monde, à sa création, et jamais
enregistrée** (elle se recalcule de `WorldSeed`, qui seule est gardée et photographiée), et pour
compteur (clé de l'entité, pas, rang) — la clé de l'entité
étant l'identité réseau ou stable d'une entité, ou une clé du jeu. Aucune écriture, donc aucun conflit entre systèmes, aucune dépendance au nombre de
workers, au découpage ou à l'ordre des tâches, et la même valeur en resimulation. Un générateur
à état partagé dépendrait de l'ordre des tirages : rejeté (§11).

**Plusieurs mondes par processus, rien de global.** Un serveur tient plusieurs canaux, donc
plusieurs mondes (P9b) ; un hôte apparié en tient deux (`frame.md` §3.15). Le monde est déjà une
valeur sans état global (§4 : aucune `static` mutable dans `t3dd_ecs`) ; le seul compteur du
processus est celui qui donne les `WorldId`, un identifiant, pas un état de jeu. Ce que ce design
ajoute : un test (`worlds_share_nothing`, §12) et une revue qui refuse toute `static` mutable
dans la crate.

**L'ordre ne dépend pas des workers.** C'est déjà le contrat (§3.7, §3.8,
`same_world_any_machine`) ; il vaut aussi dans le graphe de resimulation, qui est un graphe du
pas comme un autre.

**Les joueurs** (`commandes.md` §3.16). `PlayersResource` enveloppe la `PlayerTable` de
`t3dd_command`, comme `BoundaryReadsResource` (§3.16) : créée avec chaque monde (lot L5, avec les
autres ressources du socle), à la capacité `command.play.max_players`, déclarée `predicted`
(`RollbackCopy`), lue et écrite au seul nœud 1.

**Trois points d'accroche génériques**, posés par les lots du socle et dont la mécanique se sert
sans que le socle la connaisse :

- `World::require_log_window(reader, ticks)` (lot L4) : un lecteur du journal de structure
  demande une fenêtre minimale ; la fenêtre gardée est le plus grand de
  `ecs.log.retained_ticks` et des demandes, toujours sous `ecs.log.max_bytes`. La réplication
  (P9) et le retour en arrière s'en servent ;
- un **puits des lignes retirées** par magasin (lot L5) : au nœud de magasin, une ligne qu'un
  retrait ou une destruction jetterait est d'abord remise au puits inscrit, s'il y en a un
  (une lecture d'un `Option` par magasin et par application ; aucun sinon) ; pour une
  destruction, le puits dit aussi au nœud « entités et journal » si l'index part dans la liste
  libre ou s'il est **retenu**, jusqu'à ce que le puits le rende (`World::release_index`). Le
  cimetière de L10 en est un ;
- un **contrôle des enregistrements** au nœud de plan (lot L5, `RecordCheck`) : facultatif, lu
  **une fois par application** (un `Option`) ; sans rien de branché, le nœud de plan fait
  exactement ce qu'il faisait, aucun test par enregistrement (test
  `plan_node_without_check_costs_the_same`, L5). Branché, il reçoit chaque voie de changements
  différés avec **le système qui l'a écrite** — les voies sont déjà une par système `Structural`
  et par participant (§3.8), donc l'origine d'un enregistrement est celle de sa voie, sans champ
  de plus — et peut refuser un enregistrement (compté). L10 y branche, en portée `all`, la
  vérification qu'un enregistrement reste dans ce que son système a déclaré (`touches`,
  `destroys_with`, §3.8).

#### 3.17.2 La mécanique, sous l'option `rollback` (lot `ecs-L10`)

Elle n'existe que dans un build qui a l'option, et ne travaille que dans un monde dont la
fenêtre (`ecs.rollback.window_ticks`) n'est pas nulle — un monde qui prédit. Le monde qui fait
foi, en solo comme sur un serveur, a une fenêtre nulle : il ne paie rien.

**La portée du retour** (`RollbackScope`, posée par `World::set_rollback_scope`, que
`frame.resim.enable` appelle, `frame.md` §3.15) dit quelles entités sont suivies :

- **`all`** (la portée d'un monde dont l'autorité est locale : rembobiner une partie, DEC-132) :
  toute entité qui porte au moins un type `predicted` est suivie, celles qui naîtront comprises,
  sans aucun bit par entité (c'est son archétype qui le dit, une fois par bloc), et toute entité
  née d'un système `predicted`, même sans type `predicted` (le journal de structure garde le
  système qui l'a fait naître). Elle tient sous une règle sur les descripteurs, vérifiée par
  `frame.resim.enable` et à chaque compilation d'un graphe du monde (`frame.md` §3.15) : un
  système non `predicted` n'écrit aucun type `predicted`, ni en valeur ni en structure ; un
  système `predicted` n'écrit que des types et ressources `predicted`, ou des sorties datées et
  dédoublonnées (effets, sujets, commandes envoyées). La fonction qui la lit,
  `check_rollback_all_scope`, est à L10 ;
- **`marked`** (la portée d'un client de P9) : seules les entités qui portent `Predicted`.

Dans la suite, « entité suivie » veut dire l'une ou l'autre selon la portée. Le filtre
`Enabled<Predicted>` du graphe de resimulation (§3.17.1) ne s'ajoute qu'en portée `marked`.

**La photo d'un pas ne coûte que ce qui a changé** (et réutilise les marques de ligne, §3.6 :
un seul mécanisme, D12). Trois formes ont été pesées (§11) ; retenue, l'**ombre** :

- pour chaque type `predicted`, une **colonne d'ombre** par colonne de magasin, qui garde la
  valeur de chaque ligne à la fin du pas précédent ;
- à la fin de chaque pas, un **nœud de photo par magasin prédit** (parallèle, à côté de la
  publication, dans le gabarit que L10 remet à `frame.md` §3.15) : si la version du type n'a pas
  bougé pendant le pas (une lecture), rien ; sinon, pour chaque bloc changé, pour chaque ligne
  marquée pendant le pas, il met l'ombre à jour et, **si l'entité est suivie** (en portée `all`,
  toujours ; en portée `marked`, un bit du même bloc, §3.5), range d'abord `(entité, ancienne
  valeur prise dans l'ombre)` dans le **segment du pas** de ce magasin. Aucune écriture de plus sur le chemin chaud des systèmes.
  **Ce qui se photographie est donc exactement ce qu'une resimulation rejoue** : les lignes
  prédites des entités suivies, celles que voient les systèmes du graphe de resimulation. En
  portée `marked`, une entité sans `Predicted` n'est ni remise ni rejouée : un retour suivi d'une
  rafale la laisse telle qu'elle est (test `resim_on_unmarked_world_is_identity`) ;
- **le commutateur basculé dans la fenêtre** (portée `marked` ; P9 le fait sans cesse). Poser
  `Predicted` au pas k : le nœud de photo du pas k range aussi, pour cette entité, ses lignes
  prédites telles qu'elles étaient à la fin du pas k − 1 (l'ombre), et note le basculement ; un
  retour à N ≥ k − 1 est exact ; un retour plus ancien ramène l'entité à son état de la fin du
  pas k − 1 et retire le bit (son état d'avant n'était pas suivi : chez un client, c'est l'état
  reçu, que P9 réécrit), et le compte (`unmarked_before_floor` dans `world.rollback.status`).
  Retirer `Predicted` au pas k : l'entité **reste suivie jusqu'à ce que k passe sous le
  plancher**, si bien qu'un retour à N < k la remet exactement et repose le bit ; la rafale, elle,
  suit le bit courant ;
- les ressources `predicted` : leur ancienne valeur entière, copiée dans la réserve prise à leur
  création (`RollbackCopy`), si leur version a bougé ;
- la **structure** : le journal de structure garde déjà, par pas, créations, destructions, ajouts
  et retraits ; L10 demande une fenêtre au moins égale à celle du retour
  (`require_log_window`), et ne défait que ce qui touche une entité suivie. Une entité suivie
  détruite, ou dont un composant est retiré, pendant la fenêtre, n'est pas jetée : le puits du cimetière reçoit sa
  ligne (tous ses composants), rangée par pas, une colonne détachée par type (§3.8). **Son index
  est gelé** jusqu'à ce que son pas passe sous le plancher : la table des entités ne le remet pas
  dans la liste libre avant, si bien qu'aucune autre entité ne peut le prendre et que l'entité
  peut revenir avec son handle (test `destroyed_predicted_index_frozen_until_floor`).

Segments par pas, à capacité gardée (`FrameBuffer`) : zéro allocation en régime établi ; au plus
la part de `ecs.rollback.max_bytes` de ce monde (la borne est globale au processus et se partage
entre les mondes qui prédisent), les plus anciens rendus d'abord ; le pas le plus ancien qu'on
peut encore rejoindre est le **plancher**, lu par `world.rollback.status`.

**Revenir au pas N** (`World::rollback_to(N)`, nœud exclusif : le premier nœud d'un lot de
resimulation, ou `frame.rollback.restore`, `frame.md` §3.15). Du pas le plus récent jusqu'à
N + 1 : remettre les anciennes valeurs de chaque segment ; défaire la structure des entités
suivies dans l'ordre inverse — une entité suivie créée dans la fenêtre (en portée `all`, toute
entité née avec un type `predicted`) est retirée et **sa génération avance** (son handle ne
redevient jamais valable, EX-13 : un handle gardé hors du monde voit `Stale`, jamais une autre
entité ; la resimulation qui la recrée lui donne un handle neuf) ; une entité détruite revient du
cimetière **avec son handle** (c'est la même entité, et son index était gelé) ; un composant
retiré revient, un composant ajouté repart. **Une ligne remise est une écriture** : elle est
marquée à la version du nœud qui la remet, comme toute écriture (§3.6), et la base de versions
continue de croître (`ordonnanceur.md` §3.22) ; la propagation, la publication et la réplication
voient donc ce que le retour a changé, sans cas à part. Coût : O(changements des pas défaits),
sans allocation sous la capacité gardée. Un pas plus ancien que le plancher rend
`EcsError::RollbackTooOld { floor }` : P9 demande alors un état complet (le « saut direct » de
l'étude). L'horloge et la file datée de la piste ne sont pas au monde : c'est `frame.md` §3.15
qui les ramène avec lui.

**Entités créées par la prédiction.** Elles n'ont pas d'identité réseau du serveur ; P9 leur
donne une identité **provisoire** et la remplace à la confirmation. La clé qui permet de les
apparier, `(pas, rang dans l'application du pas)`, est déjà dans le journal de structure : rien
n'est ajouté ici, et la réservation d'un bit « provisoire » dans `NetIdentity` est à P9.

**On ne revient jamais avant un lot d'un service.** Un lot d'origine `Service` (§3.8 : le nœud S4
d'un chargement de scène) est appliqué par un service dont l'état n'est pas dans le monde (la
scène garde ses documents et les handles qu'elle a projetés) : un retour qui le défairait
laisserait la scène pointer vers des handles morts et un demi-niveau. À son application, **le
plancher monte à ce pas**, et `rollback_to` plus ancien rend `EcsError::RollbackBeforeLoad { at,
owner }` (code `ecs.rollback_before_load`, avec le service nommé). Test
`rollback_never_crosses_a_service_batch` (L10). **Un lot `World`** ne fait rien monter : c'est
une suite de naissances suivies, défaites par un retour et refaites par la rafale qui rejoue le
système qui l'a appliqué ; ce système, exclusif, tombe sous les règles de la portée `all`
(`predicted`, et `touches` pour les types qu'il fait naître ; dans un monde en portée `all`, les
types du lot sont comparés à cette déclaration à l'application, une comparaison par section).
Test `world_batch_rewound_and_replayed` (L10, avec `frame-L9` pour la rafale) : une vague de 1 000
entités appliquée au pas 50 par un système exclusif prédit, un retour au pas 40 accepté, la vague
disparue, puis refaite à l'identique par `frame.resim.run`. Le chargement daté de P9 (DEC-169)
pourra revoir la règle des lots de service. **Limite connue, en P1 : une partie éditée en
direct ne se rembobine jamais avant sa dernière édition.** Les paquets de projection et les
éditions de la scène qu'applique l'étape (e) du nœud 1 (`frame.md` §3.7) sont des lots
d'origine `Service { owner: scene }` : chacun fait monter le plancher, et un retour plus ancien
rend `ecs.rollback_before_load` en nommant `scene`. C'est accepté en P1 (l'édition en direct et
le rembobinage servent des moments différents) et écrit dans `docs/manual/rewind.md`. **Limite
connue, pour P6, levée par la troisième passe** : un monde ouvert qui chargerait ses cellules par le
nœud S4 ferait monter le plancher à chaque cellule chargée ; il les charge donc par l'origine
`BatchOrigin::Cell` (§3.22.2, DEC-195), le chargement daté de DEC-169, qui ne fait rien monter et
se rejoue ; la limite ne reste que pour un chargement par S4.

**Ce que la règle 1 demande aux autres modules.** `Placement` étant `predicted`, tout système non
prédit qui l'écrit — la physique de P5, un outil qui déplace des objets en jeu — viole la règle 1
de la portée `all`, et `frame.resim.enable` le refuse (`frame.resim_unpredicted_writer`). Un tel
système se déclare donc `predicted` : P5 le fera pour ses systèmes qui écrivent les placements, et
la page `docs/manual/rewind.md` le dit à l'auteur d'un jeu.

**Ce qui est photographié, et ce qui ne l'est pas.** Les types `predicted` des entités suivies,
leur structure, et les ressources `predicted`, rien d'autre : en portée `marked`, une entité sans
`Predicted` n'est pas remise (et la rafale ne la rejoue pas) ; un composant non prédit d'une
entité prédite n'est pas remis
(il fait foi, ou il est local). Le **pas entier ou rien** (DEC-136, point 4) se lit ainsi : la
structure d'un pas s'applique toute à son point d'application (§3.8), une commande s'applique
entière ou pas du tout (nœud exclusif), ce qui s'écrit hors de l'autorité est refusé (§3.17.1),
et, dans un monde qui prédit, tout ce qui est prédit revient à l'état d'un pas donné. Un pas qui
fait foi ne se « défait » pas ; une faute dans un système y est un défaut, qui arrête la piste
(`frame.md`), pas une règle de jeu. Rendre transactionnelles toutes les écritures de tous les
composants demanderait une ombre du monde entier : rejeté (§11).

**Le même mécanisme sert la compensation de latence** (P9, côté serveur : revenir à l'instant
que voyait un tireur pour valider son tir). Ce n'est pas fait ici, mais P9 n'aura pas de second
historique : un monde qui fait foi peut déclarer une fenêtre sur ses seuls types spatiaux et de
collision, que les mêmes nœuds de photo tiennent ; ce que P9 ajoute est une **vue en lecture « à
l'instant T »**, bâtie sur l'ombre et les segments sans toucher à l'état courant, et la fenêtre
maximale de rembobinage (son réglage).

**La ligne ou le bloc, choisi par une part étalonnée** (seconde passe, T-ECS-5, `etude-p1-ecs.md`
R5). Ranger ligne par ligne coûte une comparaison et une poussée par ligne marquée ; quand presque
tout un bloc a changé, copier le bloc entier dans le segment (une copie de tranche, linéaire) est
plus simple et plus régulier — c'est ce que Photon Quantum garde par défaut (copie `Full`, page
« Frames » de sa documentation, lue par l'étude). Le nœud de photo choisit **par bloc** : si la
part des lignes suivies marquées dans le bloc dépasse `p*`, il range une **entrée de bloc** (le
bloc entier, pris dans l'ombre avant mise à jour) ; sinon les lignes. `p*` ne s'écrit pas en dur :
il vient d'un **étalonnage au démarrage**, à côté de celui de la propagation (§3.12), qui mesure
sur la machine même le coût par ligne des deux formes (`c_ligne`, `c_bloc`) sur un bloc
synthétique, sur les workers de frame ; la forme est prise si
`part × c_ligne > ecs.rollback.block_copy_margin × c_bloc`. Le retour lit les deux sortes
d'entrées de la même façon (une entrée de bloc remet toutes ses lignes). Le choix ne change pas le
résultat au bit près (test `photo_forms_agree`, L10) : il n'entre pas dans l'invariance. Le banc
`prep-ecs-photo-grain` (B3, de 0,1 à 100 % de lignes changées, blocs de 16, 64 et 256 Kio, formes
ligne, bloc, hybride, copie complète) dit si l'hybride n'est battu nulle part au-delà du bruit ;
sinon la forme qui gagne partout reste seule, par amendement (DEC-130). Il tient aussi **le cas à
100 % de lignes changées** que la physique demande (`etude-physique.md` §6) : toutes les entrées
sont alors des entrées de bloc, et rien ne casse.

**La photo complète** (seconde passe ; `etude-physique.md` §6 « photo qui supporte la restauration
complète », `etude-debug.md` §3.4 « des photos espacées pour le retour dans le temps »). La photo
par pas ne garde que la fenêtre ; aller à un pas plus ancien demande un **point d'ancrage** : une
copie entière de ce que le retour remet — toutes les lignes des types `predicted` des entités
suivies, leur structure (table des entités suivies, archétypes de leurs lignes), les ressources
`predicted` — prise **bloc par bloc**, sans comparaison, dans une réserve à capacité gardée.
`World::capture_full(&self, out: &mut FullPhoto)` (nœud exclusif ou nœud de lecture de la frontière :
il ne fait que lire) et `World::restore_full(&mut self, &FullPhoto)` (nœud exclusif) ; une
restauration remet **les mêmes handles** (les index des entités suivies sont ceux de la photo ; une
entité née depuis et absente de la photo voit sa génération avancer, comme au retour) et marque
toutes les lignes remises. Le nombre de photos complètes gardées et leur cadence ne sont pas au
monde : c'est le module qui s'en sert qui les demande (le retour dans le temps de `frame.md`, P8,
P9 pour l'arrivée d'un joueur), dans la borne `ecs.rollback.max_bytes`. Depuis la troisième passe, la
photo complète vit sous l'option `full-photo` (que `rollback` active) : elle sert aussi de photo de
rechargement du code de jeu sans l'option `rollback` ; elle copie alors **tous** les types qui ont des
champs `saved`, pas seulement les types `predicted` (§3.22.6). Tests
`full_photo_restores_same_handles`, `full_photo_after_full_change` (100 % des lignes changées pendant
dix pas, retour exact) et `full_photo_allocates_nothing` (L10).

**Coûts visés, à mesurer** (cibles, pas des mesures), **pour chacune des deux portées** — en
`all`, toute ligne changée d'un type `predicted` est rangée ; en `marked`, celles des seules
entités `Predicted` : photo d'un pas où aucune ligne prédite
n'a changé, une lecture par type prédit ; photo par ligne changée, au plus 5 ns ; retour de 24
pas pour 2 000 entités prédites de 64 octets, au plus 100 µs ; mémoire : l'ombre (une fois la
taille des colonnes prédites) plus les segments, de l'ordre de 8 Mio pour 64 pas de 2 000
entités changées à chaque pas (estimation de l'étude, « Coût par pas à 120 Hz ») ;
0 allocation en régime établi `[à mesurer : bench/ecs-instantane]`.

**Ce qui reste à P9 et P9b**, et pourquoi : décider quand revenir en arrière (comparer l'état
reçu à la prédiction), écrire l'état reçu au pas N, poser et retirer `Predicted`, passer un monde
en `remote`, les identités provisoires, la vue « à l'instant T » de la compensation de latence,
l'envoi d'un état complet à un client qui arrive (P9b : arrivée en cours de partie,
reconnexion) — tous demandent l'état venu d'un serveur, qui n'existe qu'avec le transport.

### 3.18 Les liens entre entités (DEC-151, T-ECS-2)

**Le besoin.** « Ce personnage tient cette épée », « ce joint relie ces deux corps », « ce PNJ
vise ce joueur », « ce joueur est dans ce canal » : des liens d'une entité vers une autre. Écrits à
la main dans chaque module (un champ `entity_ref`), ils n'ont ni **index inverse** (qui me vise ?)
ni **règle de nettoyage** (que devient le lien quand la cible meurt ?) ; chaque module en invente
un, dans un ordre qui peut suivre les threads. Flecs (paires, `DontFragment`) et Bevy (relations
depuis la 0.16, liste inverse tenue par des crochets) en ont fait une donnée de première classe
(`etude-p1-ecs.md` §2.6). Ici, la même chose, dans l'ordre fixé du monde.

**Déclarer un lien.** Un type de lien est un composant déclaré
`#[component(relation(targets = "one" | "many", on_target_destroyed = "remove" | "destroy_source" | "keep_dangling"))]`,
sans taille ou avec une petite charge `Copy` par paire (la raideur d'un joint, par exemple). Sa
réflexion porte le genre `relation` (§3.14) : la scène, les commandes et le réseau savent qu'il
relie deux entités.

**Le stockage : un magasin de paires, hors archétype** — donc **sans fragmenter** les
archétypes : poser ou retirer un lien ne déplace aucune entité. Un tableau dense de paires
`{ source, cible, charge, suivante et précédente de la même source, suivante et précédente de la
même cible }` (rangs de 32 bits), et deux tables de pages indexées par l'index d'entité — la tête
de la liste des liens d'une **source**, la tête de la liste des liens vers une **cible** (l'index
inverse) —, une page mémoire lue au démarrage chacune, allouée au premier lien de la page, comme le
magasin par clé (§3.5). Poser ou retirer une paire coûte O(1) ; énumérer les cibles d'une source
ou les sources d'une cible coûte le nombre de paires. `targets = "one"` : une seconde paire pour la
même source remplace la première, dans l'ordre de la clé. Une paire pèse 32 octets plus sa charge.

**Lire et changer.** Un système lit ou écrit un type de lien comme un composant : l'accès est
déclaré, les conflits sont ceux de l'ordonnanceur (§3.9). Le paramètre `Related<R>` rend
`targets_of(source)` et `sources_of(target)` (deux itérateurs sans allocation). Poser et retirer se
font par le `DeferredWriter` (`relate::<R>(source, target, charge)`, `unrelate::<R>(source,
target)`), donc dans l'ordre de la clé, au point d'application, par le nœud de magasin du type de
lien (en parallèle avec les autres magasins) ; dans un nœud exclusif, `World::relate_now` et
`unrelate_now`. Le journal de structure garde chaque pose et chaque retrait en **deux
enregistrements consécutifs** de 16 octets (la source et le type, puis la cible) : sa forme ne
change pas.

**Le nettoyage, au même point d'application, dans un ordre qui ne dépend de rien d'autre que du
monde.** Au nœud de plan (exclusif), pour chaque destruction d'une entité E, dans l'ordre de la
clé : les paires dont E est la **source** sont retirées ; puis, pour chaque type de lien **dans
l'ordre de son nom stable** (jamais de sa clé, locale à une construction, §3.4 : un serveur et un
client qui n'ont pas les mêmes modules nettoient dans le même ordre), pour chaque paire qui vise E
dans l'ordre de la liste inverse (l'ordre où les paires ont été posées, lui-même fixé), la règle
du type s'applique : `remove` retire la paire ; `destroy_source` détruit la source, ajoutée à la
liste de travail du même nœud (une destruction en cascade, sans rappel, chaque entité au plus une
fois : un ensemble de bits dans l'arène du nœud) ; `keep_dangling` garde la paire, sa cible
devenue `EntityHandle::DANGLING` (une lecture rend `Stale`). Les enregistrements ainsi produits ont
pour clé celle de la destruction qui les cause, suivie de leur rang : l'ordre d'application reste
total et le même à 1 comme à 64 workers. La règle déclarée est le défaut du réglage à clé
`ecs.relation.on_target_destroyed` (un par type de lien, `simulation`, §9) : un jeu peut la changer
sans toucher au code.

**La hiérarchie reste à part.** `ParentLink` est un lien du socle, mais la propagation a besoin de
sa table en ordre de parcours (§3.12), que des listes chaînées ne donnent pas : elle garde sa forme.
`entity.relation.list` la montre en lecture comme le lien `spatial.parent` (L7), pour qu'un outil
n'ait qu'une façon de lire les liens.

**Avec le retour en arrière et la réplication.** Un type de lien peut être `predicted` (entre
entités suivies) : ses poses et retraits sont des changements de structure, que L10 défait comme
un ajout ou un retrait ; le cimetière garde les paires d'une entité suivie détruite. `replicated` :
P9 envoie les paires par identité réseau, comme les références d'entité.

**Ce que cela coûte quand rien ne s'en sert** : un type de lien déclaré mais sans paire n'a aucune
page ; un jeu sans type de lien ne paie rien au nœud de plan (une liste vide de types de lien).
Banc `prep-ecs-relations` (B7 de l'étude) : 10⁵ entités qui visent la même cible, puis la cible
détruite ; magasin de paires contre lien qui fragmente (une paire, un archétype) ; le magasin de
paires est gardé s'il gagne au-delà du bruit, sinon on combine (DEC-130). Tests
`relation_inverse_index_exact`, `relation_cleanup_same_any_machine` (1, 2, 3, 8, 64 participants,
deux jeux de modules : même empreinte), `relation_cascade_destroys_once` (A détruit B, B détruit
A), `relation_does_not_fragment_archetypes`, `relation_rollback_exact` (L10).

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
gagne au-delà du bruit, sinon retiré par amendement (DEC-130). Tests
`group_iteration_matches_filter`, `regroup_same_any_machine` (L4, L5).

**Un seul index de cases dans le monde** (seconde passe, `etude-pnj-navigation.md` §8). La
perception et l'évitement des PNJ (P6d), la pertinence du réseau (P9), la recherche de voisins de la
physique (P5) ont besoin de savoir « qui est dans cette case ». Ils lisent **le même** index : les
groupes d'un composant de case que P6 (`monde.md`) déclare `group_key` et tient à jour à partir du
placement global ; aucun ne bâtit sa grille. P1 fournit le mécanisme ; le type de case, sa taille
et sa mise à jour sont à P6. Le document de scène, lui, n'a pas d'index de cases (`scene.md`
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

| Classe | Contenu (détail à `animation.md`, P6b) | Forme dans le monde | Photo, réseau |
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
réécrit la position canonique en `f64` (`monde.md` EX-24, §2). Ses systèmes qui écrivent les
placements sont `predicted` (règle 1 de la portée `all`, §3.17.2).

**Un monde ne contient pas tout un document** (DEC-181, `etude-usages-hors-jeu.md` §3.2, §9.2). Une
maquette de bâtiment ou d'usine passe 10⁷ pièces ; une entité placée pèse au moins 120 octets
(`Placement` 56, `GlobalPlacement` 64, §3.12), soit 1,2 Go **rien que pour les positions**. Règle :
le monde ne tient que ce qui est **projeté** ; un sous-arbre non projeté n'a pas d'entité, et
`find_stable` ou `ObjectLink` disent « non chargé » ; la projection partielle est une propriété du
document (`scene.md` §3.11, charge différée), pas une astuce d'un chantier. Banc
`prep-grande-maquette` (B3 de l'étude : 10⁶ et 10⁷ entités en projection partielle ; mémoire, temps
de propagation, erreur d'une position `f32` relative à la caméra à 10 km, 100 km et 6 400 km de
l'origine, contre `f64`). Un levier reste derrière ce banc, décidé par amendement s'il le faut : ne
pas garder de `GlobalPlacement` à part pour une racine immobile.

**Plusieurs vues à la fois** (DEC-181, `etude-usages-hors-jeu.md` §9.2). Le contrat de
l'extraction : le monde est lu **une fois par pas** pour la publication, quel que soit le nombre de
vues (deux yeux, les tuiles d'un mur d'écrans, des aperçus) ; les positions `f32` relatives à
chaque caméra se calculent **sur la copie publiée**, par vue (`frame.md` §3.9, P2, P3), jamais en
relisant le monde par vue ; le monde ne garde rien par vue. Ce contrat tient le test
`publish_reads_world_once_for_n_views` de `frame.md` (`frame-L4`, §3.16, point 4) : la
publication lit les lignes de placement marquées (`publish_copies_only_moved`) par les requêtes de
`frame.md`, une fois par pas ; aucune API du monde ne prend une vue en argument, si bien qu'une vue
de plus ne peut pas ajouter de lecture du monde. Ce que le test compte vient du monde : les blocs
que rend le plan des nœuds de publication d'un pas (§3.9) et le nombre de ces nœuds, égaux pour
1, 2 et 8 vues ; aucun compteur nouveau n'est demandé au monde.

**Les métadonnées libres** (BIM, `etude-usages-hors-jeu.md` §3.3) : rien n'interdit un composant
`keyed` dont la valeur est une table de clés et de valeurs ; il ne vit jamais dans une colonne dense
et n'est projeté qu'à la demande (`scene.md` §3.20).

### 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

Rien ici ne suppose la machine de mesure du moment : chaque ligne dit ce qui se lit au démarrage, le
chemin pris, le repli écrit, et si le chemin est mesuré ou conçu sans être mesuré.

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| ligne de cache (fait `memory.cache_line_bytes`) ; chemin commun : alignement `CacheAligned`, une constante de 128 octets sur `aarch64` et `x86_64` (le préchargeur des x86 récents tire les lignes par paires, documentation de `crossbeam-utils`), lue seulement pour signaler un écart (`memory.cache_line_larger`) | 128, lue | 128, non vérifié | 128, lue | 128, lue | 128, lue | 128, lue | 128, non vérifié | 128, rien à lire | — | lue sur le M2 Max (128) ; le reste conçu sans être mesuré |
| cache L1 de données des workers de frame (`cpu.levels`) ; taille de bloc par la règle de §3.5 | lu | non vérifié | lu | lu | lu | lu | non vérifié | non lu | `L1D_UNKNOWN_BYTES` (32 Kio), dit au journal | mesuré sur le M2 Max seulement ; **le banc des blocs est à refaire sur un PC** (48 Kio sur Zen 5 ou Golden Cove : des blocs de 16 Kio, que le M2 Max ne dit pas) |
| taille de page (`memory.page_bytes`) : pages du magasin par clé, du magasin de paires et de l'index inverse | lue (4 Kio) | lue | lue (4, 16 ou 64 Kio sur ARM) | lue (4 ou 16 Kio) | lue (16 Kio) | lue (16 Kio) | lue | 64 Kio, la page de la mémoire de WebAssembly | — (le fait est toujours lu) | 16 Kio mesurés ; 4 et 64 Kio testés en CI (T-CPU-16) |
| largeur des instructions vectorielles, sans `unsafe` ni `target_feature` dans ce design | x86-64 : SSE2 au niveau de base, **x86-64-v3 (AVX2)** par un niveau de build livré à côté et choisi au lancement (T-ECS-7, T-BUILD-2 : `workspace.md`, `core.md`) ; ARM : NEON | x86-64-v3, non vérifié | comme Windows | NEON | NEON | NEON | x86-64-v3, non vérifié | SIMD de 128 bits de WebAssembly, à l'export (P8b) | le niveau de base | NEON constaté dans le code machine ; x86-64-v3 : constat du code machine en CI (`prep-ecs-simd`, B6), vitesse « conçue sans être mesurée » faute de PC |
| nombre de cœurs, et de nœuds mémoire : participants de l'ordonnanceur (`ordonnanceur.md`) ; version de type lue avant d'être écrite, emprunt du magasin une fois par nœud (T-ECS-1, §3.6, §3.9) | lus | lus par le kit | lus | lus | lus | lus | lus par le kit | un seul participant (dernière ligne) | — | 12 fils mesurés ; **64 cœurs et plus conçus sans être mesurés** (DEC-154 : `prep-ecs-contention`, B1, publié avec le nombre de fils atteint) ; NUMA : `ordonnanceur.md` (T-CPU-19) |
| opérations atomiques en une instruction ; le même code partout | `lock` (x86-64), LSE (ARM) | `lock` | `lock`, LSE, ou une boucle LL/SC sur ARMv8.0 | LSE, ou LL/SC sur ARMv8.0 | LSE | LSE | `lock` | atomiques de WebAssembly, avec les fils du navigateur | la boucle LL/SC d'ARMv8.0 : plus chère sous contention, que T-ECS-1 réduit | LSE mesuré sur le M2 Max ; le reste conçu |
| ordre de la mémoire ; aucun ordre supposé au-delà de ce que les emprunts et les barrières donnent | fort (x86-64), faible (ARM) | fort | fort ou faible | faible | faible | faible | fort | séquentiel | — | les tests de concurrence tournent en CI sur arm64 **et** x86-64 : l'ordre faible révèle ce que x86-64 cache |
| flottants IEEE 754 : positions `f64` ordinaires ; dans les systèmes `predicted` et `replicated`, seules les fonctions de `t3dd_math` (pas de multiplication-addition fusionnée choisie par la machine, un seul chemin pour `sin`, `cos`, `exp`…, T-CPU-13, T-ECS-6) ; la dérivation de `#[system(predicted)]` refuse les appels de la liste fermée (`sin`, `cos`, `tan`, `exp`, `ln`, `powf`, `mul_add`…), avec le nom de la fonction de `t3dd_math` à prendre | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | — | test de CI B5 `prep-ecs-xarch` : empreintes par composant égales sur arm64, x86-64 et WebAssembly après 100 pas ; un bit d'écart bloque |
| un seul fil : les tâches tournent l'une après l'autre ; le monde est le même (invariance, §3.8) | possible (un cœur) | — | possible | possible | possible | possible | — | le cas de l'export web sans fils | — | test d'invariance à 1 participant |

