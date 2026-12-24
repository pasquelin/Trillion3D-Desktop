# 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136) … 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148) (partie 1/2)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136)

**La règle.** Le mainteneur veut que tout soit pensé pour le multijoueur dès P1, et qu'un jeu
solo puisse retirer les modules du réseau et du serveur sans rien payer pour eux (DEC-136 et sa
précision du 2026-11-18). D'où deux étages, que ce design tient séparés :

| Étage | Ce qu'il contient | Ce qu'il coûte à un jeu solo sans module réseau |
|-------|-------------------|-------------------------------------------------|
| **la forme**, toujours là (socle) | drapeau `predicted` par type, commutateur `Predicted` par entité, systèmes et ressources `predicted`, empreintes par composant, `WorldSeed` et `Random`, `PlayersResource`, refus des écritures hors de l'autorité, plusieurs mondes sans rien de global, et trois points d'accroche génériques (fenêtre minimale du journal de structure, puits des lignes retirées, contrôle des enregistrements) | des descripteurs statiques, une ressource de 16 octets, la table des joueurs par monde ; aucune marque de plus, aucun nœud, aucune copie ; le refus de l'autorité, éteint, coûte une lecture de booléen par point d'application |
| **la mécanique**, sous l'option `rollback` (photo du pas, retour en arrière, cimetière) et l'option `replication` (marques imposées par `replicated`), toutes deux dans le seul lot `ecs-L10` pour la première, et réduites à une constante lue à l'inscription des types pour la seconde | §3.17.2 | **rien** : un jeu qui ne prend pas le module réseau n'active pas ces options, leur code n'est pas compilé (DEC-101) ; preuve par la marque de construction de `core.md` §3.6 |

Un jeu solo est donc **un seul monde qui fait foi** : ni seconde piste, ni copie, ni
sérialisation, ni prédiction, ni anneau de retour en arrière (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15). Sa logique
est la même que celle d'un serveur : les mêmes systèmes, les mêmes commandes estampillées
(`commandes.md` §3.16).

#### 3.17.1 La forme, toujours là

**Ce qui se prédit, déclaré par type.** `#[component(predicted)]` dit qu'un client garde de ce
composant une copie qu'il fait avancer seul puis corrige. La dérivation exige `Copy` (une
photo est une copie de lignes) et le stockage dense (le magasin par clé n'a pas de colonnes à
ombrer en P1 : une précision l'ouvrira si un besoin le montre), et refuse `tracking = "chunks"`.
`#[resource(predicted)]` fait de même pour une ressource, qui est soit `Copy`, soit d'une
**capacité fixée à sa création** et copiable sans allocation (trait `RollbackCopy` :
`copy_into(&self, dst: &mut Self)`, la réserve de la photo étant prise à la création, de même
capacité) : c'est le cas de `PlayersResource`, dont la table a la capacité
`command.play.max_players` (`commandes.md` §3.16), et de `WorldSeed`, qui est `Copy`. Un
composant non prédit n'est jamais photographié : ce qui fait foi est reçu du serveur (P9), ce
qui est local (rendu, interface) ne se rejoue pas — la règle que l'étude dégage
(`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`, « Ce qui doit être exclu du retour en arrière ») ; son,
effets, interface, caméra restent hors de la photo, et leurs effets sortent datés par pas
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15).

**Ce qui se prédit, choisi par entité.** Le commutateur `Predicted` (un bit par ligne, §3.5)
marque les entités qu'un client prédit — son personnage, ce qu'il tient, ce qu'il touche ; P9
le pose et le retire selon la distance ou l'intérêt (la « prédiction coupée » de Photon
Quantum 3, §8). Les autres entités suivent l'état reçu. Basculer le bit ne déplace rien.

**Ce qui tourne dans un monde qui prédit.** `#[system(predicted)]` inscrit un système dans le
**graphe de resimulation** d'une piste qui prédit (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15). En portée `marked` (un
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
rembobiner (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) — le graphe du pas est celui d'aujourd'hui, et rendre une piste
`predicting` ne change rien à ce que fait le jeu (test `resim_enable_changes_nothing`,
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12).

**Ce qui s'écrit hors de l'autorité est refusé** (DEC-136, point 4). Le monde a un mode
d'autorité, `ecs.authority.check` (§9), par monde : `off` (le monde qui fait foi, et la piste
miroir de P1, qui rejoue tout en marche liée, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) ou `remote` (un monde qui prédit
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
du multijoueur, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12). `World::fingerprint_components(filter, keys, out)` rend, pour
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
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, P9). Le paramètre `Random` ne tient **aucun état** et n'a pas de générateur à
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
plusieurs mondes (P9b) ; un hôte apparié en tient deux (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15). Le monde est déjà une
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
`frame.resim.enable` appelle, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) dit quelles entités sont suivies :

- **`all`** (la portée d'un monde dont l'autorité est locale : rembobiner une partie, DEC-132) :
  toute entité qui porte au moins un type `predicted` est suivie, celles qui naîtront comprises,
  sans aucun bit par entité (c'est son archétype qui le dit, une fois par bloc), et toute entité
  née d'un système `predicted`, même sans type `predicted` (le journal de structure garde le
  système qui l'a fait naître). Elle tient sous une règle sur les descripteurs, vérifiée par
  `frame.resim.enable` et à chaque compilation d'un graphe du monde (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) : un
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
  publication, dans le gabarit que L10 remet à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) : si la version du type n'a pas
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
resimulation, ou `frame.rollback.restore`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15). Du pas le plus récent jusqu'à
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
l'étude). L'horloge et la file datée de la piste ne sont pas au monde : c'est `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15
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
éditions de la scène qu'applique l'étape (e) du nœud 1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7) sont des lots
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
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), pas une règle de jeu. Rendre transactionnelles toutes les écritures de tous les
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
sinon la forme qui gagne partout reste seule, par précision (DEC-130). Il tient aussi **le cas à
100 % de lignes changées** que la physique demande (`etude-physique.md` §6) : toutes les entrées
sont alors des entrées de bloc, et rien ne casse.

**La photo complète** (seconde passe ; `etude-physique.md` §6 « photo qui supporte la restauration
complète », `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/002-etude-debug-ce-que-le-mainteneur-a-decide-et-l.md` §3.4 « des photos espacées pour le retour dans le temps »). La photo
par pas ne garde que la fenêtre ; aller à un pas plus ancien demande un **point d'ancrage** : une
copie entière de ce que le retour remet — toutes les lignes des types `predicted` des entités
suivies, leur structure (table des entités suivies, archétypes de leurs lignes), les ressources
`predicted` — prise **bloc par bloc**, sans comparaison, dans une réserve à capacité gardée.
`World::capture_full(&self, out: &mut FullPhoto)` (nœud exclusif ou nœud de lecture de la frontière :
il ne fait que lire) et `World::restore_full(&mut self, &FullPhoto)` (nœud exclusif) ; une
restauration remet **les mêmes handles** (les index des entités suivies sont ceux de la photo ; une
entité née depuis et absente de la photo voit sa génération avancer, comme au retour) et marque
toutes les lignes remises. Le nombre de photos complètes gardées et leur cadence ne sont pas au
monde : c'est le module qui s'en sert qui les demande (le retour dans le temps de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, P8,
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

### Précisions de cette partie

Ces précisions complètent le texte de cette partie. Quand l'une contredit un passage plus haut, la précision l'emporte ; entre deux précisions, celle au numéro le plus haut l'emporte.

#### Précision 82 : État des nœuds de photo ; réserve ; réglages de la mémoire de retour

- **82.1** **L'état que les nœuds de photo atteignent vit dans les cellules du monde.** La précision 75 point 12 met l'état du retour dans un champ `rollback` de `World`. Or les nœuds de photo sont parallèles (§3.17.2, un par magasin prédit) et un nœud parallèle n'atteint le monde que par sa part du stockage (`StorageShare`, les cellules `WorldCells`), jamais `World`. **Accord proposé** : deux champs sous `#[cfg(feature = "rollback")]` ; dans `WorldCells`, `rollback: RollbackCells` (l'ombre et les segments de chaque type prédit, un `AtomicRefCell` par magasin que seul son nœud emprunte en écriture ; l'ensemble des entités suivies de la portée `marked` ; les nombres que `world.rollback.status` lit sur une part, au nœud 2) ; dans `World`, `rollback: RollbackState` comme le dit le point 12 (fenêtre, portée, plancher et sa raison, enregistrements de structure, cimetière, photo des ressources, compteurs), que seuls les nœuds exclusifs touchent. Les deux déclarations et leurs valeurs à la création sont dans `src/entity/world.rs`, déjà permis par le point 12. *(§4 ; précision 75 point 12)*
- **82.2** **Le nœud qui ferme la photo d'un pas, et la photo sans ordonnanceur.** Le §4 esquisse `capture_nodes(world: WorldId) -> CaptureNodes`. **Accord proposé** : `capture_nodes(world: WorldId, types: &FrozenTypes, scope: RollbackScope) -> CaptureNodes`, comme `apply_nodes` et `trim_nodes` (les nœuds se compilent sans le monde, pour les types de son gel, refusés à la liaison pour d'autres, `ecs.types_changed`) ; `CaptureNodes { stores, close }` : un nœud parallèle par magasin prédit (`ecs.rollback.photo.store`, accès en lecture de son magasin, et de `Predicted` en portée `marked` seulement, dont il lit l'interrupteur — d'où la portée en argument, relecture tour 2 ; un nœud lancé sur un monde qui suit une autre portée que la sienne refuse, `EcsError::RollbackScopeChanged`, code neuf `ecs.rollback_scope_changed`, relecture tour 3), puis **un nœud exclusif qui ferme le pas** (`ecs.rollback.photo.close`) : les interrupteurs de la portée `marked`, les ressources prédites, la fermeture des enregistrements et du cimetière sous l'étiquette du pas, le plancher (fenêtre, part de la borne, lot d'un service, ce qui est sorti du monde entier) et ce qui passe dessous. `append_to(spec)` les place dans cet ordre. Sans ordonnanceur (un essai, un outil, et le retour lui-même, qui photographie d'abord ce qui ne l'est pas encore), `World::capture_now()` joue les mêmes nœuds l'un après l'autre, comme `write_queued_now` pour l'application. Le marqueur de l'option est lu par `capture_nodes` (`core::hint::black_box`, comme celui de `replication`). *(§4, §3.17.2)*
- **82.3** **L'étiquette d'un pas, et une écriture à la version de la photo.** Une photo garde comme « depuis » la version juste sous la sienne (`version − 1`, ou toutes les lignes à la version 0) : une écriture faite à la version même de la photo (une écriture à la frontière, hors d'un pas, qui ne fait pas avancer la version) est relue par la photo suivante, sa valeur ancienne alors égale à la nouvelle, jamais perdue. L'étiquette d'un pas est le pas de la piste ; un pas photographié de nouveau sans retour entre (un système joué seul garde le pas de sa piste) s'ajoute au plus récent. Ce que la photo du pas suivant ferme comprend ce qui s'est fait à la frontière entre deux pas. Avant de revenir, `rollback_to` photographie ce qui ne l'est pas encore sous l'étiquette « plus récent + 1 », sans faire avancer la fenêtre ni le plancher, puis le défait avec le reste. *(§3.17.2)*
- **82.4** **La réserve d'une ressource prédite.** La précision 75 point 13 donne à `ResourceOps` « la copie dans la réserve et la remise ». La réserve doit être faite une fois, de la capacité de la ressource, quand la fenêtre s'ouvre : une copie seule (`copy_into`) ne la fait pas. **Accord proposé** : une seule fonction par type, `ResourceCopy = fn(src: &dyn Any, dst: Option<&mut dyn Any>) -> Option<Box<dyn Any + Send + Sync>>` (avec une place, la copie sans allocation ; sans place, une réserve neuve) ; `ResourceDecl::predicted_with(copy)` remplace `predicted()` dans tous les builds (point 20 (4)) ; pour une déclaration écrite à la main, `copy_of_copy::<T>` (un type `Copy`) et `copy_of_rollback_copy::<T>` (un type `RollbackCopy`) ; la dérivation passe une fermeture sans capture qui demande la sonde (`PredictedProbe::probe().copy(src, dst)`). **Une ressource `RollbackCopy` prédite est aussi `Clone`** : sa réserve est un clone, de même capacité, pris une fois (`PlayerTable` l'est déjà) ; la sonde le demande (`PredictedResourceCopy`). *(§3.17.1 ; précision 75 point 13)*
- **82.5** **Trois réglages de la règle de `ecs.rollback.max_bytes`.** Le §9 dit « 1/256 de la mémoire permise au processus, bornée entre 1 Mio et 1 Gio » sans nommer ces trois valeurs. Rien en dur (règle 4) : comme pour `ecs.log.max_bytes`, ils sont des réglages de l'ensemble `ecs.rollback` : `ecs.rollback.memory_fraction` (1/256), `ecs.rollback.derived_floor_bytes` (1 Mio), `ecs.rollback.derived_cap_bytes` (1 Gio, refusé sous le plancher, REG-6) ; la règle est celle de `ecs.log.max_bytes`, écrite une fois (`log_max_bytes_rule`). Aucun réglage retiré. *(§9 ; précision 75 point 6)*
- **82.6** **`ecs.rollback.window_ticks` : `auto` vaut 0 pour le monde, et la piste écrit la sienne.** Le §9 donne `auto` = ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ pour un monde qui prédit. Ces deux réglages sont d'autres domaines (`command`, `frame`), que le monde ne lit pas. **Accord proposé** : le réglage est `Option<u32>` ; le monde prend `auto` pour 0 (il ne garde rien) ; la piste qui devient `predicting` écrit la fenêtre calculée en session (`frame.resim.enable`, « fenêtre posée en session », `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9), ce que le §9 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` dit déjà. Le monde lit la fenêtre de sa copie publiée de l'ensemble à `World::set_rollback_scope` (la porte que la piste appelle au lot de service : « reload(resource(\"rollback_ring\")) »). *(§9 ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9)*
- **82.7** **Le cimetière tient tout index détruit, et note l'archétype quitté.** Un puits ne lit pas le monde ; il ne sait pas, quand une ligne lui arrive, si l'entité est suivie (portée `marked` : son interrupteur part avec la ligne). **Accord proposé** : le puits du cimetière (le cimetière même, `SlotSink::Grave`, un par magasin de colonnes ou à clé, point 21) garde toute ligne et tient tout index ; la décision « suivie ou non » se prend à l'observateur, juste après l'application, qui rend aussitôt l'index d'une entité non suivie et lâche ses valeurs. Pour ramener une entité dans son archétype, marqueurs sans colonne compris, le sort de l'index (écrit une fois, `SinkTarget::fate`, que le nœud de plan et les changements faits tout de suite appellent, point 4 (2)) note, sous l'option, l'entité et l'archétype qu'elle quitte quand un puits la tient. Le cimetière garde chaque valeur typée (une fonction par type, `grave_for::<T>`, dans `ComponentOps` sous l'option, pour tout type) et la remet par `Change::push_detached` ou `insert_detached`. *(§3.17.2 ; précision 75 points 4 et 5)*
- **82.8** **Le retrait tout de suite d'un type à colonnes passe sa valeur au puits, typée.** Le point 4 (2) dit « par le paramètre de destination de ligne qui existe déjà (`RowTarget`) » : c'est vrai pour `destroy_now` et sa cascade (`swap_remove` le prend), pas pour `remove_now` et `remove_all_now`, dont le déplacement d'archétype jetait la valeur. **Accord proposé** (repris au premier tour de la relecture complète, qui refusait la copie par la réflexion : un type sans valeur de départ était refusé, et chaque retrait passait par la réflexion) : `Change::move_held_row` (`src/storage/mod.rs`, une fonction, **hors de la liste du point 17**) prend une destination facultative pour les colonnes que l'archétype d'arrivée n'a pas, comme `swap_remove` ; la valeur y est déplacée typée (`take_detached`), puis donnée au puits une fois le retrait fait. Sans puits, rien ne change (`None`). *(précision 75 point 4 (2))*
- **82.9** **`world.rolled_back` dit par la piste.** Le monde n'a pas de registre de commandes ; comme `World::tell_structure` à la fin du nœud 1, `World::tell_rolled_back(registry, track, tick)` dit le dernier retour pas encore dit, `{from, to, changes}`, quand le sujet a un lecteur ; la piste l'appelle après le nœud qui revient (`frame-L9`). *(§9 ; précision 75 point 7)*
- **82.10** **L'empreinte « complète » de l'essai `fingerprint_ignores_sibling_order_and_node_number` est celle du contenu.** La forme `layout` de l'empreinte complète lit le rang de chaque ligne dans son archétype ; l'ordre d'arrivée des frères dans le groupe de leur profondeur (`HierarchyDepth`, clé de groupe) change ces rangs. L'essai compare donc l'empreinte `content` (par identité) et les empreintes par composant (par identité), qui ne dépendent ni de l'ordre des frères ni des numéros de nœud ; la forme `layout` reste ce qu'elle est (elle sert à rejouer un même script). *(précision 75 point 21 (b))*
- **82.11** **Ce qui reste dû par `ecs-L10a` part au lot nommé `ecs-L10b`, « le contrôle des enregistrements de la portée all et du monde remote », qui touche `src/stage/**`** (décision de l'agent qui conduit, à la conformité d'`ecs-L10a` ; rien n'est retiré, les trois points y sont donnés) : (a) **le contrôle des enregistrements** branché en portée `all` et dans tout monde `remote` (précision 24 points 36, 39 (a), 42 (e)) : la porte `RecordCheck` ne reçoit que le rang du système (`SystemId`) et ne lit pas le monde, et le monde ne garde pas, par rang, ce que chaque système déclare (`touches`, `destroys_with`) : il faut que la préparation des graphes (`prepare_systems`, `src/stage/**`, hors du lot) laisse au monde cette table par nom, que le contrôle relise à chaque application ; (b) **une entité née d'un système `predicted` sans type `predicted`** (portée `all`) : les enregistrements de structure ne portent pas le système qui l'a fait naître ; elle n'est pas suivie par `ecs-L10a` ; `ecs-L10b` la suit (point 25) ; (c) **la comparaison des types d'un lot `World` à la déclaration du système** (portée `all`) : même table que (a). `check_rollback_all_scope(types, systems)` (la règle sur les descripteurs) est codée. *(précision 75 points 15 et 16)*
- **82.12** **Les essais d'`ecs-L10a`** sont un seul programme, `tests/l10a_rollback.rs`, ses modules dans `tests/l10a_rollback/` (`support.rs`, `hierarchy.rs`, `commands.rs`), comme `l8_commands`. Trois essais de l'ancienne règle mis à jour hors de la liste du point 17 : `tests/l3_world/fingerprints.rs` (le compte des empreintes par composant ne compte plus `spatial.hierarchy_links`), `tests/l5_world/hooks.rs` (`destroy_now` donne sa ligne au puits et tient l'index ; l'identité stable prend un puits), `crates/t3dd_ecs_macros/src/attribute_tests.rs` (la dérivation écrit `.predicted::<T>()` et `.predicted_with(…)`). La photo des types prédits (`ComponentOps::photo`) est sous `rollback`, non `full-photo`, jusqu'à `ecs-L10c`, qui compile `src/rollback/` sous `full-photo` (point 8). *(précision 75 points 8 et 17)*
- **82.13** **Ce qu'un observateur change pendant qu'il est appelé est suivi aussi.** Le gardien de la hiérarchie détache les enfants d'un parent détruit en retirant leur `ParentLink` pendant l'application ; `World::notify` ne dit à aucun observateur ce qu'un observateur change (la liste des observateurs est sortie pendant l'appel). Sans rien de plus, un retour ramenait le parent mais laissait ses enfants sans lui (essai `rollback_brings_back_a_destroyed_part_of_a_tree`). **Accord proposé** : sous l'option, `notify` donne au retour ces enregistrements-là aussi (`follow_application`, `src/entity/world.rs`, déjà permis par le point 4) ; et le retour ne garde ni ne défait l'ajout ou le retrait d'un type `derived` non prédit (`HierarchyLinks`, `HierarchyDepth`) : son gardien le refait à partir de ce que le retour rend (`ParentLink`), si bien qu'aucune valeur périmée (un numéro de nœud) ne revient par un enregistrement. *(précision 75 points 4 et 10)*
- **82.14** **Un rechargement des types attend que la fenêtre se ferme.** Les photos, le cimetière et les enregistrements tiennent les clés des types de maintenant ; les refaire aux clés neuves demanderait une table par photo. **Accord proposé** : `World::apply_rekey` (donc `rekey`) refuse tant que la fenêtre est ouverte, `ecs.rekey_refused` avec la raison `RekeyRefusal::RollbackWindowOpen` (« fermez la fenêtre, rechargez, rouvrez-la ») ; le monde reste tel qu'il était ; fenêtre fermée, le rechargement refait les photos des types prédits pour les clés neuves (`RollbackCells::new`, préparé avant l'échange), puis republie l'état (`rollback_status` dit aussitôt la portée et les retours), si bien que la fenêtre se rouvre juste (essai `the_window_opens_again_after_a_reload_of_the_types`, relecture tour 2). Rouvrir la fenêtre autour du rechargement perdrait en silence ce qu'elle tenait. *(§3.22.6 ; précision 75 point 12)*
- **82.15** **La fenêtre ne s'ouvre pas sur le puits d'un hôte ; ses puits branchés en dernier.** Ouvrir remplaçait le puits qu'un hôte avait branché sur un magasin, et le fermer le perdait. **Accord proposé** : `set_rollback_scope` refuse d'ouvrir quand un puits est branché, `EcsError::RollbackSinkTaken` (code neuf `ecs.rollback_sink_taken`), la fenêtre restant fermée ; à l'ouverture, les puits du cimetière se branchent après tout le reste, et une ouverture refusée referme la fenêtre en les débranchant tous. Fenêtre ouverte, `set_removed_row_sink` est refusé, avec ou sans puits, par une erreur à lui (`EcsError::RollbackSinkWindowOpen`, code neuf `ecs.rollback_sink_window_open`, dont le conseil est de fermer la fenêtre, relecture tour 3) : le cimetière branche et débranche les siens par une porte de la crate (`plug_sink`), qui jette aussi un emplacement resté dans la place des crochets pour ce magasin. Les morts ne sont notées dans les crochets que tant que le cimetière les prend (`Hooks::keep_deaths`) : un puits d'hôte qui tient un index ne les fait pas grandir. *(précision 75 point 4)*
- **82.16** **Les interrupteurs reviennent avec leurs valeurs.** Une ligne remise par le cimetière prenait l'interrupteur d'une naissance ; la photo ne gardait pas les bascules d'un type prédit commutable (`Placement`). **Accord proposé** (repris au tour 2 de la relecture complète : lu au plan, l'interrupteur venait d'une autre ligne quand le plan avait déplacé la disposition avant le rejeu des colonnes) : la photo garde, avec chaque valeur de l'ombre et des segments, l'interrupteur de la ligne, et le rend (`ChunkMeta::flip_switch`) ; le cimetière garde l'interrupteur avec chaque valeur : le trait `RemovedRowSink` gagne `take_switch(entity, on)` (vide par défaut), dit juste après `take_row` ; le nœud d'un magasin le lit au rejeu du `Take`, là où la ligne est vraiment (`src/storage/replay.rs`, **hors de la liste du point 17**), un changement fait tout de suite juste avant que la ligne parte (`SinkTarget::keep_switches`) ; l'interrupteur revient avec l'entité (`revive`) et avec un composant retiré rendu ; en portée `marked`, une entité revenue `Predicted` est de nouveau suivie. Le sort de l'index est demandé aux puits avant toute modification, si bien qu'un puits emprunté ailleurs (`Busy`) refuse la destruction entière ; la mort n'est notée qu'une fois la ligne partie (`note_death`), jamais pour une destruction refusée en chemin ; un emplacement de puits sorti de sa cellule n'est jamais jeté. `ReplaySource::sink` rend `Result` : un puits emprunté ailleurs au rejeu refuse au lieu de laisser partir la ligne. *(précision 75 points 4 et 5)*
- **82.17** **Une naissance défaite part seule.** Défaire une naissance passait par la cascade de destruction, qui détruisait une entité plus ancienne liée au nouveau-né par un lien `destroy_source` noué dans la fenêtre. **Accord proposé** : `retract_birth` ne détruit que le nouveau-né (ses liens défaits, jamais leurs sources) ; et un lien `destroy_source` posé dans la fenêtre sur une entité suivie fait monter le plancher à son pas (les liens ne sont pas photographiés dans ce lot), comme un lien défait par la destruction d'une entité suivie. *(précision 75 points 4 (5) et 5)*
- **82.18** **La règle de la portée `all` sur les systèmes, complétée.** `check_rollback_all_scope` refuse aussi un système non prédit qui écrit une ressource prédite (`UnpredictedWriter`). `ecs-L10a` refusait aussi un système prédit qui change la structure avec `touches()` et `destroys_with()` vides (`PredictedBirthUnfollowed`) : `ecs-L10b` suit les entités qu'il fait naître, et ce refus est retiré (point 25). Aucun code du moteur ne l'appelle encore : la règle n'est pas appliquée quand une piste devient `predicting` (point 11, page `rewind.md`). *(§3.17.2)*
- **82.19** **La photo d'un autre type est refusée au gel.** `predicted::<T>()` garde l'identité de `T` (`ComponentOps::photo_type`, sous l'option) ; le gel la compare à la description de la déclaration (`ecs.declaration_refused`, comme `check_identity`). *(précision 75 point 3)*
- **82.20** **Dans une application, les enregistrements d'une entité suivie qui y meurt sont suivis.** Les morts suivies d'une application sont notées par index (un jeu de bits vidé à la photo) ; une naissance, un ajout ou un retrait de la même entité avant sa mort sont gardés ; en portée `all`, le retrait du dernier type prédit l'est aussi (la clé retirée est prédite). *(précision 75 point 4)*
- **82.21** **Le cimetière n'est pas partagé ; ses octets sont comptés à mesure** (conformité d'`ecs-L10a`, DEC-115, D16). Chaque cimetière est le puits même de son magasin, possédé par la place du puits (`SlotSink::Grave`, `src/storage/replay.rs` et `src/storage/mod.rs`, **hors de la liste du point 17**), sans `Arc` : `GraveRows` étend `RemovedRowSink` ; le retour le lit là où il est (`WorldCells::grave`, `grave_mut` ; `World::revive` passe les cellules à sa source), et ne l'en sort que le temps qu'un composant retiré revienne (`take_grave`, `put_grave`), quand aucun puits ne reçoit de ligne (`rollback_to` les éteint pour tout le retour, vérifié par une assertion de débogage). Les valeurs d'une entité qu'une application ne suit pas ne sont plus cherchées dans tous les cimetières à chaque mort ou retrait : leurs index vont dans un jeu de bits (`drop_here`) ; à la fin de chaque changement, une fois ses observateurs passés et ce qu'ils ont changé (un changement fait par un observateur, comme le gardien de la hiérarchie qui détache les enfants d'un parent détruit, ne fait que remplir le jeu), seuls les cimetières qui ont pris des valeurs dans le changement (les colonnes des morts, les magasins à clé, le type de chaque retrait) jugent une fois celles prises depuis leur dernier jugement (`World::judge_graves`, `GraveRows::judge`) ; rien quand aucun n'en a pris ; un cimetière emprunté ailleurs est jugé au changement suivant. La valeur d'un type que son gardien refait (les liens et la profondeur de la hiérarchie), retirée d'une entité suivie ou non, n'est jamais rendue : elle part au même jugement (`drop_rebuilt`). La photo du pas retire vraiment les valeurs jugées (`settle`) ; les octets gardés ne comptent que les valeurs gardées. Les octets des cimetières (`Graves::kept`, `room`) et des photos (`PhotoBytes`, mis à jour à la fin de chaque emprunt `PhotoMut`) sont tenus à mesure : la borne de la mémoire et l'état ne les additionnent plus. Essais `unfollowed_deaths_leave_the_floor_where_it_is`, `structure_rollback_allocates_nothing`, `an_unfollowed_parent_destroyed_with_a_child_leaves_nothing`, `lost_links_of_the_hierarchy_leave_the_graveyard` (`test_support::grave_values`, sous l'option, lit les valeurs gardées sous un pas). *(précision 75 points 4, 9 et 14)*
- **82.22** **L'éditeur laisse de côté les réglages du retour.** Avec l'option `rollback`, allumée pour tout l'espace de travail par `tools/check.sh test-all-features`, le jeu `ecs.rollback_settings` entre dans `inscribed_sets()`, que l'éditeur ne prend pas : il est laissé de côté avec sa raison (`ROLLBACK_LEFT_OUT`, `crates/t3dd_editor/src/engine_settings.rs`), filtré comme la fédération par la liste des noms épinglés (`engine_settings/declared_names_tests.rs`) et par la garde (`guard.rs`, `asks_rollback_of_the_world`), **hors de la liste du point 17**. Le jour où le manifeste de l'éditeur demande l'option, la ligne est « laissée de côté pour rien » et s'en va. *(précision 75 point 6)*
- **82.23** **La clé d'un événement de présentation, telle qu'`ecs-L10b` la range** (précise 24.28). Le rang vient d'une table du prochain rang par source, une par anneau de présentation. Elle est vidée, sa place gardée, quand un autre pas s'ouvre. Le tableau d'indices du 24.28 (c) demandait un tri ou un parcours des événements du pas ; la table coûte une lecture par événement et n'alloue plus en régime. Vider une table vide de `hashbrown` est gratuit ([journal de `hashbrown` 0.14.5](https://docs.rs/crate/hashbrown/0.14.5/source/CHANGELOG.md)). Une source et un instant ne suffisent pas à distinguer deux sons du même pas : d'où le rang ([Slow Rush, le son d'un jeu à retour](https://slowrush-com.pages.dev/news/sound-for-rollback-networking), [`bevy_roll_safe`, module audio](https://docs.rs/crate/bevy_roll_safe/0.7.0/source/src/audio.rs)). Un événement émis sans source (`send`, `emit`, `world.event.add`) a la clé `source: None` : son rang se compte parmi ceux de son type sans source. Un événement rangé à la frontière (une commande du nœud 1, jouée avant l'ouverture du pas) est du pas qui s'ouvre ensuite : sa clé est refaite à cette ouverture, avant celles des systèmes ; la commande rejouée lui redonne la même. Lu avant cette ouverture, il suit les rangs du pas d'avant. Un système joué seul garde le pas et les rangs du dernier pas de la piste. Un pas abandonné puis rouvert reprend ses rangs à zéro, comme un pas rejoué. `for_each_keyed` rend `Result<u32, EcsError>` : `WrongType` pour un type qui n'est pas de présentation, rien n'étant lu. *(précision 24 point 28)*
- **82.24** **Le contrôle des enregistrements est au moteur, pas à la porte `RecordCheck`** (précise 24.36, 24.39 (a) et 82.11 (a)). `prepare_systems` donne à chaque rédacteur la déclaration de son système (`Reach`, `src/deferred/reach.rs`) ; le nœud de plan la lit sans la chercher par nom. `RecordCheck` reste libre pour l'hôte et passe après. Le contrôle vaut dans tout monde `remote`, option `rollback` ou non, et en portée `all` fenêtre ouverte. Ailleurs, il coûte une lecture par application. (a) Un ajout, un lien, une référence posée (`set_ref`) et un changement de groupe sont jugés comme un ajout. (b) Une destruction est jugée une fois par archétype ; les types gardés par entité (`keyed`) et les liens dont l'entité est la source sont lus dans leurs magasins ; une source qu'une cascade détruirait est jugée aussi, et reste si elle est refusée. (c) « Ceux que le moteur pose lui-même » sont l'identité stable, le placement dans le monde, les liens et la profondeur de la hiérarchie, et le compagnon d'un type nommé. Ceux du réseau (`Authority`, `ReplicationGroup`, `Predicted`) sont admis aussi, sauf pour un système `cosmetic` ou `derived`, qui ne détruit pas une entité de la simulation. (d) Un rédacteur ajouté à la main (`World::add_writer`) sans préparation n'a pas de déclaration : rien n'est jugé. (e) Une déclaration suit un rechargement des types ; des changements en attente gardent celle du système qui les a écrits. (f) Ce qu'un système exclusif change tout de suite (`create_now`, `insert_now`, `destroy_now`) n'est pas jugé : ce n'est pas un enregistrement. *(précision 24 points 36 et 39)*
- **82.25** **Les naissances d'un système `predicted` sont suivies en portée `all`** (donne 82.11 (b)). Le monde note la génération de l'entité par index, quand le nœud de plan applique la création d'un rédacteur prédit, ou quand un système exclusif prédit crée tout de suite ou par lot. Un index réemployé a une autre génération : rien n'est à nettoyer. La naissance se défait ; la mort aussi, l'index étant tenu même sans colonne. Limite : une entité née d'un système prédit **avant** l'ouverture de la fenêtre, sans type `predicted`, n'est pas connue. `PredictedBirthUnfollowed` est retiré. *(point 11 (b), point 18)*
- **82.26** **Les types d'un lot `World` sont comparés à la déclaration** (donne 82.11 (c)). La comparaison se fait à l'application, une fois par type de chaque section et de chaque lien du lot. Le lot est refusé entier, avant toute ligne : `ecs.batch_outside_touches`, compté dans `authority_refused`. Elle vaut aussi dans un monde `remote`, par la même règle qu'au point 24. Un lot appliqué hors d'un système n'a pas de déclaration et n'est pas jugé. *(point 11 (c))*
- **82.27** **Deux systèmes de même nom stable dans un graphe** (donne 24.42 (e)) sont refusés par `GraphSystems::add` : `ecs.system_name_taken`. Deux systèmes sont différents quand leurs déclarations (`&'static SystemDecl`) ne sont pas la même ; les passes d'un système partagent la sienne. Un système laissé de côté compte aussi. *(précision 24 point 42)*

#### Précision 83 : Démonstration de l'exemple : ce que demande ecs-L8c

- **83.1** **Ce qui est écrit** (précision 44 point 9 ; `core.md` amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) point 4 et 56). Le module du jeu de l'exemple, nommé `demo`, déclaré par la table `[package.metadata.t3dd.module]` du manifeste (`hosts = ["game"]`, `requires = []`, allumé au lancement dans toutes les sorties, `definition = "world_demo::MODULE"`), écrit dans `examples/p1-simulation/src/world_demo/mod.rs` : **un essaim** de corps nés à chaque pas, déplacés par leur vitesse, finis au bout de leur durée. Les réglages `demo.*` (`DemoSettings`, classe `simulation`, portée `track`, prise d'effet `next_boundary`) : `demo.spawn_per_step` (défaut 16, 0 à 1024), `demo.lifespan_steps` (défaut 240, 1 à 3600 pas, une demi-minute à 120 pas par seconde ; au plus 1024 × 3600 ≈ 3,7 millions de corps à la fois, quelque 500 Mo de lignes, borne choisie au premier tour de la relecture complète), `demo.speed_m_per_s` (défaut 2, 0 à 1000 m/s) ; les types prédits `demo.velocity` (`Velocity`) et `demo.lifespan` (`Lifespan`, le pas où le corps finit, écrit une fois à sa naissance) ; la ressource prédite `demo.rules` (`DemoRules`) ; quatre systèmes prédits : `demo.take_rules` (point 2), `demo.spawn` (naissances, `touches(Placement, GlobalPlacement, Velocity, Lifespan)`, `destroys_with()`), `demo.advance` (la position en `f64` avancée de la vitesse sur la durée du pas, lue dans `SimClock`, par blocs) et `demo.expire` (`touches()`, `destroys_with(Placement, GlobalPlacement, Velocity, Lifespan)`) ; l'action de jeu **`demo.move`** (`play = input`, `alloc_free` ; arguments `entity`, `metres_per_second` ; écrite par `PlayWorld::insert`, si bien qu'un monde en `remote` refuse la vitesse d'un corps d'une autre machine non prédit ici). Les tirages des naissances sont ceux du générateur du monde (`Random::draw`, clé `demospwn`, le pas, le rang) : un pas rejoué tire les mêmes corps. `world_demo::enter` disparaît avec son appel dans `main.rs` (précision 49 point 4) *(§3.17, §9, §14)*
- **83.2** **Déviation : un système d'un module ne lit pas encore la copie d'un ensemble de réglages.** §3.10 dit que chaque ensemble de réglages qu'un système lit est une ressource du monde, sa copie publiée. Dans le code, la copie vit dans `WorldCells::settings`, lue par `World::with_settings` et `World::settings_version`, et **aucun paramètre de système** (`SystemNeed`) ne la donne ; seules les règles du socle (`ecs.spatial.*`, `ecs.relation.*`) sont prises au nœud 1c (`SOCLE_SETTINGS`). **Fait ici** : le système exclusif et prédit `demo.take_rules` lit à chaque pas, d'une lecture atomique, la version de toutes les copies (`World::settings_changed_at`) et la compare à celle de son dernier regard (`RulesLook::looked_at`, ressource **non prédite** depuis le second tour de la relecture complète : un mouvement d'un autre ensemble de réglages ne change pas l'état prédit, `DemoRules` ne change qu'avec `demo.*`) : tant qu'elle ne bouge pas, il n'emprunte aucune copie ; sinon il compare la version de la copie de `demo.*` à celle qu'il a prise (`DemoRules::taken_at`), et ne relit la copie qu'après un changement de celle-ci (premier tour de la relecture complète ; essai `the_rules_are_not_read_again_when_another_set_moved` : un autre ensemble bouge, le regard le suit, `demo.*` n'est pas relu) ; il passe au pas même où la version est appliquée, avant `demo.spawn` (`after`). Exact au rejeu et dans une paire, mais **un nœud exclusif de plus par pas** (une barrière). **Écarté** : recopier les valeurs dans `RunningModule::settings_changed` (nœud S3) : ce sont les valeurs communes du registre, pas la copie de la piste, et elles arrivent hors du pas où la version s'applique. **Demande** (à ce design, lot à nommer) : un paramètre de système qui lit la copie d'un ensemble de réglages et réveille ses lecteurs à sa version (§3.10, « ce qui réveille, et seulement eux, les systèmes réactifs qui la lisent ») ; `demo.take_rules` et `DemoRules` disparaissent alors *(§3.10)*
- **83.3** **Fichiers hors de la ligne du plan** (`ecs-L8c` : `world_demo/mod.rs`, le manifeste pour la table du module, `engine_modules.rs` régénérée, `main.rs`). (a) **`examples/p1-simulation/src/lib.rs`** (neuf) : la bibliothèque de l'exemple, qui déclare `world_demo` ; sans elle, les essais de l'exemple (`tests/*.rs`) ne voient pas le module (frame précision 70 point 2 la demande aussi). `main.rs` l'importe (`use p1_simulation::world_demo;`) : la liste générée le nomme `crate::world_demo::MODULE`, chemin que l'import résout. (b) **Le manifeste**, au-delà de la table : `t3dd_math` (les positions et les vitesses) ; en essais seulement, `t3dd_command` et `t3dd_settings` avec `test-support` (le registre et le puits de l'action de jeu, les copies des réglages d'un monde). (c) **`examples/p1-simulation/tests/world_demo.rs`** (neuf, point 4) ; le journal (`t3dd_journal`) passe des dépendances des essais à celles du programme (l'avertissement de l'arrêt, point 8). (d) **`crates/t3dd_project/src/generate.rs`** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : le prédicat de présence d'une seule variante s'écrit sans `any(…)` ; le module du jeu, construit avec les options du jeu, fait un groupe par construction (six pour l'exemple), et `cfg(any(all(…)))` est refusé par l'analyse du compilateur (`clippy::non_minimal_cfg`), qui refusait la liste générée. (e) **`crates/t3dd_ecs/src/commands/play.rs`** : `PlayWorld::holds` (point 8 (b)), accepté au second tour. Générique par le type, `holds::<T>(world, entity)`, comme `World::has` par sa clé et `PlayWorld::insert::<T>` : la même forme que l'API du monde qu'une action de jeu emploie déjà, la clé lue dans les types du monde qui la reçoit ; elle cherche d'abord l'entité (une référence morte est `command.stale_reference`), puis rend `false` pour un type que le monde ne déclare pas (troisième tour). Elle refait, sur les cellules que partagent le monde et une part, ce que fait `World::has` : **la mise en commun** (une seule lecture sur `WorldCells`, que `World::has` et `holds` appellent) touche `crates/t3dd_ecs/src/entity/world.rs`, où écrit `ecs-L10a` ; **lot à nommer, après la fusion d'`ecs-L10a`**. *(§14 ; `core.md` §14)*
- **83.4** **L'essai de zéro allocation des systèmes du jeu, et le défaut qu'il a montré.** `TestWorld::run` alloue à chaque appel (la préparation du graphe d'essai) : il ne prouve rien d'un système. La preuve passe donc par l'hôte de l'exemple : `tests/world_demo.rs` lance le moteur avec le module du jeu et le module des essais, `demo.lifespan_steps` à 30 pour que l'essaim ait sa taille avant le premier pas compté, `task.frame_workers` à 1, et donne l'allocateur de comptage à la sonde par tâche après 120 images : **aucune tâche `demo.*` n'alloue** sur 120 images (vérifié aussi en sens inverse : une allocation glissée dans `demo.spawn` est nommée) ; `command.describe` de `demo.move` répond dans le registre de l'hôte. **Défaut relevé, hors de ce lot** : avec le module du jeu dans `tests/alloc_frame.rs` et `tests/alloc_per_task.rs` (des naissances et des fins à chaque pas, ce que C-2 demande, §12), une à deux images sur 120 allouent, par intermittence, même après 900 images de chauffe : la sonde nomme **`frame.step.close`** (1 à 34 Kio) et **`frame.step.publish`** (32 Kio), sans ligne au journal ; sans le module du jeu, les deux essais passent à chaque fois. Les deux essais de C-2 restent donc ici sans le module du jeu ; **le lot qui corrige** (à nommer, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, la publication sous naissances et fins) y ajoute l'entrée du module du jeu (`PresentModule::new(world_demo::MODULE_NAME, &[], HostSet::of(&[HostKind::Game]), &world_demo::MODULE)`) et `--set=demo.lifespan_steps=30` *(§12 (C-2) ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`)*
- **83.5** **Ce qui reste à `frame-L7`** (frame précision 70 point 2). Le module du jeu et la bibliothèque existent : l'étage de sortie d'essai s'écrit dans la bibliothèque (`output_stage` y passe de `main.rs`, avec `scene_demo` quand `scene-L7` le prend), et le module `demo` le sert : sa préparation demande son service (`ModuleOpener::request_service`), son `RunningModule` gagne `serve` (dépôt de l'étage une fois, `OutputBoard::add_stage`, garde du bail). `common::started` des essais prend le module du jeu de la bibliothèque. Le monde bouge (point 1) : `replay_is_exact_across_rates` a des empreintes de corps en mouvement, et `demo.move` est l'appel de jeu daté de `scripts/frame-replay.jsonl` *(`002-boucle-d-image/001-frame-sommaire-et-validation.md` A70)*
- **83.6** **État de l'art (DEC-313), vérifié sur internet le 2026-12-17.** (a) **Tirages** : générateur à compteur, sans état, fonction de la clé et d'un compteur (clé du flux, pas, rang), donc le même quel que soit l'ordre des tâches et au rejeu (J. Salmon et al., « Parallel Random Numbers: As Easy as 1, 2, 3 », SC 2011, https://www.thesalmons.org/john/random123/papers/random123sc11.pdf) : c'est `Random::draw`, réutilisé tel quel. (b) **Pas fixe** : intégrer sur la durée du pas de la simulation, jamais sur le temps de l'image, pour un résultat reproductible (G. Fiedler, « Fix Your Timestep! », https://gafferongames.com/post/fix_your_timestep/) : la durée vient de `SimClock`. (c) **Durée de vie** : une échéance absolue écrite une fois, plutôt qu'un compteur décrémenté à chaque pas (le premier schéma de G. Varghese et T. Lauck, « Hashing and Hierarchical Timing Wheels », SOSP 1987, http://www.cs.columbia.edu/~nahum/w6998/papers/sosp87-timing-wheels.pdf) : `demo.expire` ne fait que lire une colonne dense de `u64`, sans écriture ni marque de changement ; une roue n'apporterait rien ici, chaque pas ayant des fins *(§3.17)*
- **83.7** **Les défauts D1 à D16** : rien ne change dans le monde ; le point 2 ajoute une barrière par pas à l'exemple seul, que la demande du point 2 retire *(§7)*
- **83.8** **Corrigé au premier tour de la relecture complète.** (a) **L'arrêt du module** finit les corps (`end_swarm` : les corps qui portent `Lifespan`, rassemblés dans une liste faite une fois à la taille de l'essaim, puis détruits un à un par `World::destroy_now`, à l'arrêt ; une destruction par filtre, `DeferredWriter::destroy_matching`, demande l'écrivain d'un nœud préparé, que l'arrêt n'a pas) : un module éteint ne laisse aucun essaim figé. Second tour : un corps déjà emporté (un lien qui détruit sa source) est sauté, non une sortie (essai `the_end_of_the_swarm_skips_a_mover_already_gone`) ; un refus est dit au journal, canal `demo` (déclaré par le module, niveau `info` par défaut), avec son code ; l'essai de l'hôte éteint le module (`module.disable`) et voit zéro corps après son arrêt (`tests/world_demo.rs`). (b) **`demo.move` refuse une entité qui n'est pas un corps de l'essaim** (sans `Lifespan`), code neuf **`demo.not_a_mover`** (`world_demo::codes`, déclaré par le module, `errors(NOT_A_MOVER)`) ; second tour : le contrôle passe par **`PlayWorld::holds::<T>(world, entity)`** (neuf, `crates/t3dd_ecs/src/commands/play.rs`, exception de fichier), la seule porte du contrôle d'une action de jeu et de son plan, sur le monde ou la part que lit un plan, ses refus traduits comme ceux d'`insert` (`command.stale_reference`, `command.busy` à retenter ; essai `demo_move_says_a_mover_gone_as_the_commands_of_the_world_do`) : la vitesse d'une entité de la scène n'est jamais posée, et l'action remplace une `Velocity` en place, sans changer l'archétype (essai `demo_move_refuses_an_entity_that_is_no_mover`). (c) **Chaque axe de `metres_per_second`** est borné à `-1000..=1000` m/s (`VELOCITY_AXIS_LEAST`, `SPEED_MOST`), vérifié par la porte (essai `demo_move_refuses_a_velocity_out_of_bounds`). (d) **Le plan de `demo.move`** refait d'abord le contrôle de l'appel sur le monde que lit `ObserveCtx` (un plan ne dit jamais un changement que l'appel refuse), puis nomme le corps et sa vitesse neuve (essai `the_plan_of_demo_move_names_the_mover_and_its_velocity`). (e) **`GlobalPlacement` reste** dans `touches` de `demo.spawn` et `destroys_with` de `demo.expire` : un corps né avec `Placement` reçoit `GlobalPlacement`, son compagnon, dans le même mouvement (précision 27 point 15), même racine sans arbre ; l'enregistrement de la naissance le porte, et `destroys_with` dit tous les types que porte une entité détruite (essai `a_mover_carries_its_global_placement`). (f) `tests/world_demo.rs` prouve que l'essaim tourne : un module des essais compte les corps du monde à chaque service, `demo.spawn_per_step × 30` à la fin (`demo.lifespan_steps` à 30) *(§3.17, §9)*
- **83.9** **À garder pour `ecs-L10a` et `ecs-L10c` (le retour en arrière).** `DemoRules` est prédite : après un retour, ses règles et `taken_at` reviennent à leur valeur du pas visé ; `RulesLook` ne l'est pas et garde le dernier regard, avec le `taken_at` des règles qu'il a vu (troisième tour) : des règles ramenées à une ancienne valeur ne portent plus ce `taken_at`, et `demo.take_rules` relit la copie (essai `rules_brought_back_by_a_return_are_read_again`). Si les copies des réglages ne reviennent pas avec le monde, leur version reste celle d'après : `demo.take_rules` relit la copie **actuelle**, et les pas rejoués **après** un changement de `demo.*` survenu entre le pas visé et le retour prennent les règles d'après ce changement dès le pas visé (le rejeu diverge). Le retour doit donc ramener les copies des réglages de classe `simulation` avec le monde (et leur version), ou rejouer les versions de réglages à leurs pas ; le paramètre de système demandé au point 2 doit lire la copie du pas joué *(§3.17.2, §3.10)*
- **83.10** **Demande (lot du design `ecs` à nommer) : une destruction d'une liste d'entités hors d'un nœud, en un seul changement du monde.** `end_swarm` détruit les corps un à un (`World::destroy_now`, un changement complet du monde par corps) ; à la borne des réglages (≈ 3,7 millions de corps), l'arrêt du module coûte autant de changements au service de l'hôte. Le monde a déjà le retrait groupé (`take_out_all`, `pub(crate)`) : une fonction publique qui détruit une liste (ou un filtre statique) d'un coup, hors d'un pas, rendrait l'arrêt proportionnel aux blocs. **Tant qu'elle manque, le coût est dit ici** ; la liste des corps, elle, est réservée une fois à la taille de l'essaim *(§3.19)*
- **83.11** **À préciser par le design** : ce que fait l'arrêt local du module dans un monde en `remote`, où l'autorité garde les corps qu'elle a fait naître : `end_swarm` les détruit ici sans demander, et rien ne dit encore si l'arrêt d'un module d'une machine doit défaire des entités que l'autorité tient (P9) *(§3.17)*
