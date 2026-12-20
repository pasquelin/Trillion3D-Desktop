# scene — 3.11 La projection … 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit (partie 2/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

### 3.14 Les éditions et l'annulation

**Une édition est une fonction pure.** Chaque commande `scene.*` de classe `edit` décrit son
effet par une **édition** (`Edit`, une valeur), que la fonction pure `plan(&DocumentView, &Edit)`
transforme en **ensemble de changements** (`ChangeSet`) sans rien modifier. C'est ce qui sert :

- l'**essai à blanc** (`commandes.md` §3.6) : le plan est le `ChangeSet`, plus les entités que la
  projection créerait, retirerait ou toucherait ;
- l'**application** : le `ChangeSet` est appliqué au document, son **inverse** est calculé au même
  moment (anciennes valeurs, objets retirés avec tout leur contenu), la projection suit (§3.11) ;
- la **validation** : une édition qui laisserait le document invalide (cycle, valeur hors bornes,
  parent inexistant) est refusée par `plan`, avant toute modification.

**Un pas d'annulation** (`UndoEntry`) = le `ChangeSet` appliqué et son inverse, avec les clés qu'il
touche (objet, type, champ). Il garde des valeurs **encodées** (un encodage binaire compact piloté
par la réflexion), dans l'arène de l'historique du document : un champ changé coûte son ancienne
et sa nouvelle valeur, pas une copie de l'objet (contraire de `OBJ-F36`).

| Opération | Ce que garde le pas |
|-----------|---------------------|
| changer un champ | (objet, type, chemin de champ), ancienne valeur, nouvelle valeur |
| ajouter, retirer un composant | la valeur ajoutée, ou la valeur retirée |
| créer des objets | leurs enregistrements et valeurs, **et les identifiants tirés** (refaire les réutilise) |
| retirer des objets | leur contenu entier : composants, blocs inconnus, surcharges, commentaires, sous-arbre |
| changer de parent, d'ordre, de nom | anciennes et nouvelles valeurs |
| poser, retirer une surcharge ; choisir une variante | la surcharge avant et après |
| réglage de scène | la valeur avant et après |

**L'historique est par document**, une pile de pas, chacun avec un numéro (`StepNumber`, croissant
dans le document, le même au rejeu), le nom de la commande la plus extérieure, sa révision. Les
règles de `commandes.md` §3.8.1 s'appliquent : un appel produit au plus un pas par document
touché ; deux appels sont deux pas (`two_calls_same_objects_two_steps`) ; un lot atomique est un
pas par document ; une commande sans effet rend `unchanged` et ne pousse rien.

**Les éditions longues : découpées, jamais d'un bloc dans la frontière** (D13, D15). Une édition
peut toucher un million d'objets : `scene.object.destroy` d'une racine, `scene.identity.set
{scope: "document"}`, `scene.instance.set {detach}` d'une grosse instance, `scene.world.import`,
`history.undo {cascade}`. Aucune n'est faite en entier dans la frontière :

| Temps | Où | Borne |
|-------|----|-------|
| validation (existence, droits, cycles) sur les seuls objets **nommés** par la commande ; taille estimée sans parcours (chaque enregistrement d'objet garde le nombre de ses descendants, tenu à jour à chaque changement de parent en O(profondeur)) | frontière de la piste d'édition | O(objets nommés) |
| application au document, objet par objet, avec le pas d'annulation qui grandit en place | frontière, sous le budget des commandes (`command.boundary_budget_permille`), l'échéance vérifiée entre deux objets ; ce qui reste continue comme **suite interne** aux frontières suivantes de la même piste (`commandes.md` §3.7.1 : « une application longue se découpe en suites successives, une par frontière ; le pas d'annulation reste un seul pas ») | un objet au-delà du budget, au plus |
| projection | comme toute projection : la part qui tient dans le budget, puis le nœud S4 | un groupe au-delà du budget, au plus |

Pendant qu'une édition longue est en cours, le document est **en cours d'édition** : toute autre
commande qui le nomme (lectures comprises, pour ne jamais lire un état à moitié écrit) attend sa
fin dans la file de la piste, dans son ordre, et rend `pending` si l'appelant n'attend pas ;
`scene.status` la montre avec sa progression. Une édition longue ne peut pas être annulée au
milieu : elle va au bout, puis `history.undo` la défait, découpée de la même façon : le pas de
scène rend `UndoProgress::Continue` à `revert` et `reapply` tant qu'il n'a pas fini, et le même pas
continue comme suite interne à la frontière suivante (`commandes.md` §3.8.2, `b561a7d`). L'essai
à blanc d'une édition longue rend les comptes (tirés des nombres de descendants) et les
`scene.diff.max_entries` premiers changements, pas la liste entière. B6 mesure la latence de
frontière jusqu'à 10⁶ objets : aucune frontière ne dépasse son budget de plus d'un objet.

**Ce qui relit le disque** (`scene.changes.clear`, `scene.reload`) ne le fait jamais dans la
frontière : la relecture est un travail de fond, comme une ouverture ; le remplacement du document
par `scene.reload` se fait au nœud S4 (§3.13), et le pas de `scene.changes.clear` s'applique comme
une édition longue (`001-scene-sommaire-et-validation.md` A20).

**Regrouper un glisser.** Un geste (`gesture.open` … `gesture.close`) fait un seul pas de tous ses
appels sur un même document. Dans ce pas, deux écritures successives du même champ ne gardent que
la première ancienne valeur et la dernière nouvelle (remplacement en place, sans croissance) : un
glisser de dix secondes à 120 images par seconde reste un pas de quelques dizaines d'octets.

**Annuler, en P1 : linéaire.** `history.undo {document}` défait le dernier pas ; `history.undo
{document, step, cascade: true}` défait du plus récent jusqu'à ce pas compris, dans l'ordre.
`history.redo` refait le dernier pas défait ; une nouvelle édition vide la pile de ce qui peut être
refait. **Défaire un pas précis sans les suivants** (l'annulation sélective par clés : un agent qui
défait son pas sans défaire ce qu'une personne a fait après) est **bloqué** depuis la troisième passe
(T-NON-55, T-EDI-14) : le point d'accroche reste (les `keys` de chaque pas, l'argument `step` sans
`cascade`), mais le chemin n'est pas écrit et rend `history.selective_undo_blocked` avec sa raison,
jusqu'à la lecture des brevets d'édition collaborative par le conseil ; P8 le lève par amendement
(`commandes.md` §3.8.2). La scène n'a rien à changer pour cela : ses pas portent déjà leurs clés.

**Bornes, annoncées.** L'historique d'un document est borné en nombre de pas
(`history.max_steps`) et en octets (`history.max_bytes`). Au-delà, les pas les plus anciens sont
retirés ; la réponse de la commande qui l'a causé porte l'avertissement, et `history.trimmed`
part (EX-30 ; contraire de CL-32, où la perte est silencieuse). Un pas plus gros que la borne à lui
seul (retirer un million d'objets, de l'ordre de 150 Mio `[à mesurer : bench/scene-document, B5]`) est gardé seul, les autres partent, et c'est dit.

**Propre ou modifié.** Le document est propre quand le pas courant est celui de l'enregistrement
(par identité du pas, pas par compteur) : défaire jusqu'à l'état enregistré rend le document
propre.

**Ce qui n'est pas un pas d'édition, et comment on revient** (titre et lignes accordés par
A20, point 6 (e)).

| Action | Classe | Comment on revient |
|--------|--------|--------------------|
| `scene.save`, `scene.save_as`, `scene.migrate` | `persist` | elles écrivent hors du processus, par `replace_files`, qui garde la version précédente dans la réserve commune (`commandes.md` §3.4.1) ; `backup.restore` remet un fichier, `scene.reload {backup}` une copie dans le document ouvert : récupérables |
| `scene.changes.clear` (oublier les changements non enregistrés) | `destroy` | **annulable** (`001-scene-sommaire-et-validation.md` A20) : un pas, que `history.undo` défait, et une copie de ce qui est abandonné dans la réserve commune ; la seule commande `destroy` de ce design (ci-dessous) |
| `history.clear` | `control` (`commandes.md` §3.8.2) | il ne perd rien : les pas retirés vont dans la réserve du document, d'où `history.restore` les remet |
| `scene.open`, `scene.create`, `scene.projection.add` | `control` | état de session ; n'ajoutent que |
| `scene.close`, `scene.reload`, `scene.projection.remove` | `control`, marquées destructrices | refusées si le document a des changements non enregistrés ; le contenu d'un document propre est son fichier : `scene.open` le rouvre, `scene.projection.add` reprojette ; quand un autre outil a réécrit le fichier depuis l'ouverture, `scene.close` et `scene.reload` gardent d'abord la version en mémoire en copie (`scene.reload {backup}` la remet ; `005-projection-chargement-et-enregistrement.md` A22.2) ; l'historique d'un document propre part (exclusion écrite, `commandes.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)), et c'est dit |
| les lectures | `observe` | — |

Tout le reste (créer, retirer, changer, surcharger, instancier, inclure, réglages de scène,
identités) est `edit` : un pas par appel.

**`scene.changes.clear` : abandonner, et pouvoir revenir** (`001-scene-sommaire-et-validation.md` A20 ; `007-commandes-et-pilotage` : PIL-9 fait foi). C'est la seule commande `destroy` de ce design. Elle ne
vide plus l'historique et ne remplace plus le document d'un bloc : elle **pousse un pas**, calculé
en comparant **enregistrement par enregistrement**, sur tout ce que l'écrivain écrit (commentaires,
blocs gardés, champs inconnus, table des conflits, disposition et clés d'ordre compris), le document
ouvert et son fichier relu (`005-projection-chargement-et-enregistrement.md` A20.6 (a) : l'égalité au fichier tient par construction,
essai `changes_clear_matches_file`), jamais par les pas passés (ni la pile de ce qui peut être refait ni un pas déjà sorti sous la borne ne sont
nécessaires) ; ce pas s'applique comme une édition longue (découpé sous le budget, ci-dessus), son
inverse est calculé au même moment, et le document devient propre (le pas de l'enregistrement est ce
pas). Avant d'appliquer, son travail de fond garde le document abandonné en **copie dans la réserve
commune** (`commandes.md` §3.4.1, origine `discarded`) ; si la copie ne s'écrit pas, rien n'est
abandonné. `history.undo` remet les changements abandonnés, `history.redo` les abandonne de nouveau ;
après une fermeture, un rognage de l'historique ou un redémarrage, `scene.reload {backup}` remet la
copie. L'essai à blanc dit ce qui sera abandonné (comptes, premières entrées de la différence) et si
le fichier a changé depuis l'ouverture.

**Où vit l'historique.** Les règles ci-dessus ne sont pas propres aux scènes : les matières (P3),
les interfaces (P3b) et les autres documents à venir auront chacun leur historique (étude de
Trillion3D, §4.2). **La pile par document est donc générique et vit au socle**, dans
`t3dd_command`, avec `StepSink` et les commandes `history.*` (point 10 du tour d'accord) ;
`t3dd_scene` en fournit les pas (`UndoEntry` de scène, §4). Physiquement, la pile d'un document
de scène est rangée **avec lui**, dans le monde de sa piste d'édition (§3.15) : la frontière de
cette piste est son seul écrivain, comme le dit la ligne « historique d'annulation d'un
document » de `commandes.md` §3.15.

**Rejeu identique.** Les pas sont déterministes : même document de départ, mêmes commandes, mêmes
identifiants tirés, mêmes numéros de pas, mêmes octets enregistrés (test
`replay_gives_same_file`).

**Précision A13.1.** (B6, DEC-080) les enfants d'un objet sont chaînés dans les deux sens, dans leur ordre : décrocher un objet, l'insérer après un frère et trouver le frère suivant se font sans parcourir les frères ; `order_key_for(parent, after)` lit les voisins de `after` ; une copie marque ses objets dans une table à elle, sans toucher aux autres objets du document

**Précision A20.1.** (**remplace** le paragraphe « Pourquoi `scene.changes.clear` reste `destroy` » du §3.14, la ligne de la table « Ce qui n'est pas annulable » et la ligne du §9, accordés en place) **Abandonner les changements non enregistrés pousse un pas, et garde une copie.** Ce que faisait la commande : relire le fichier, remplacer le document au nœud S4, vider l'historique ; rien ne revenait. Ce qu'elle fait : (a) **dès son acceptation**, le document est « en cours d'édition » (§3.14) : toute autre commande qui le nomme attend dans la file de la piste, ou rend `pending` ; (b) **un travail de fond** relit et décode le fichier (comme une ouverture ; une écriture coupée est signalée, `commandes.md` §3.4.1), calcule l'**ensemble de changements qui ramène le document à son fichier, sur tout le document** (`005-projection-chargement-et-enregistrement.md` A20.6 (a) : pas seulement ce que montre `scene.diff`), sérialise par l'écrivain de `scene.save` (instantanés par page, tranches en tâches) **les seuls fichiers que les changements non enregistrés touchent** (les tranches sales, et l'en-tête s'il l'est ; le fichier entier pour la disposition `single`) et les garde en **copie dans la réserve commune**, en un seul lot, sous les chemins du document (`JobCtx::keep_copies` du travail de fond, origine `discarded`, un groupe ; la commande est un `Entry::Background { effect: Destroy }` avec sa fin appliquée à la frontière, `commandes.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md), amendement 22 point 1 ; `commandes.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md) : la copie de rang n d'un document en tranches se reconstruit par ses groupes, les tranches non copiées étant celles du fichier) ; si la copie ne s'écrit pas, la commande échoue et rien n'est abandonné ; un **document jamais enregistré** (`scene.create`, sans fichier) revient au document vide que `scene.create` a donné, et sa copie est gardée sous son `path` s'il en a un, sinon sous `.t3dd/local/unsaved/<identité du document>.scene.toml` (dossier local du projet, comme `.t3dd/local/play/` de `scene.snapshot.write`), chemin que `scene.reload {backup}` lit par la même règle ; (c) **à la frontière de la piste d'édition**, l'ensemble de changements, validé en entier dans le travail de fond, s'applique comme une **édition longue** (la fin appliquée reçoit un `EditCtx` : `record_step`, tranches sous `command.boundary_budget_permille`, suites internes `EditCtx::again()`, un seul pas, son inverse calculé au même moment ; le document reste tenu jusqu'à la dernière tranche : aucune commande ne le voit à moitié revenu, `commandes.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)), nommé `scene.changes.clear` ; la projection suit par ce même ensemble (O(changement)) ; (d) **le document devient propre** : le pas de l'enregistrement est ce pas, l'empreinte gardée des fichiers est celle qui vient d'être lue ; (e) **l'historique n'est plus vidé** : comme toute édition nouvelle, la pile de ce qui peut être refait se vide ; les pas d'avant restent sous ce pas. `history.undo` remet les changements abandonnés (le document redevient modifié), `history.redo` les abandonne de nouveau ; `scene.reload {backup}` remet la copie après une fermeture, un rognage ou un redémarrage

**Précision A20.3.** **Mémoire, et ce qui reste borné.** Le pas garde les valeurs des deux côtés de ce qui change (§3.14 : un champ changé coûte son ancienne et sa nouvelle valeur ; un objet retiré, tout son contenu) : sa taille est celle des changements abandonnés, pas celle du document. Un pas plus gros que `history.max_bytes` à lui seul est gardé seul et c'est dit (`history.trimmed`) ; s'il sort plus tard de l'historique sous les bornes, la copie de la réserve reste le chemin du retour (`commandes.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)). Chaque fichier copié compte dans `persist.backups_kept` de son propre chemin. La mémoire de la copie est celle d'un enregistrement des mêmes changements (les seules tranches sales), jamais le document entier en tranches. Le temps : celui d'un enregistrement (sérialisation, en tâches) et d'une ouverture (relecture), dans un travail de fond ; dans la frame, les seules tranches de l'édition longue, sous le budget (B6)

**Précision A22.1.** (**N1, juste**, vérifié au code de `t3dd_command` : une `Entry::Destroy` ne tourne qu'à la frontière ou seule dans un travail, `jobs.rs:1559` ; le chemin « travail de fond, puis fin à la frontière » est `Entry::Background { effect: Destroy }` avec `applied_at_boundary`, dont la fin reçoit un `EditCtx`, `decl.rs:311` ; **corrige en place** A20.1 (b), (c) et 5) **`scene.changes.clear` passe par le chemin que le registre a déjà.** Son travail de fond relit le fichier, compare et garde la copie par `JobCtx::keep_copies` (`commandes.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)) ; sa fin, à la frontière de la piste d'édition, pousse le pas par `EditCtx::record_step` et continue en tranches par `EditCtx::again()`. Le document est tenu par l'état « en cours d'édition » du module, de l'acceptation à la dernière tranche (§3.14 ; `commandes.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)). `scene-L5` n'attend plus `commandes-destruction-annulable` : `EditCtx::record_step` existe déjà

**Précision A22.4.** (**mineur 1, juste**) « C'est la seule commande `destroy` de P1 » (§3.14) et « la seule commande `destroy` de P1 » (en-tête `001-scene-sommaire-et-validation.md` A20) : `frame.md` (P1) a `frame.pairing.destroy` et `frame.rollback.restore` ; « de ce design », accordé en place

**Précision A29.1.** **Où vivent les valeurs d'un pas : dans sa boîte, pas dans une arène du document.** Le §3.14 et le §6 rangeaient les valeurs encodées d'un pas dans « l'arène de l'historique du document ». Le code de `t3dd_command` (fusionné) possède les pas et les jette lui-même — rognage sous la borne, `drop_redoable` à chaque pas nouveau, `history.clear`, `trim_to` du nœud S5 — sans rien dire au document : une arène du document ne saurait jamais quand libérer la place d'un pas (fuite, ou relecture d'une place réutilisée). **Règle** : un pas (`SceneStep`) garde dans sa boîte **l'état d'avant** de chaque changement : l'ancienne valeur d'un champ des sortes courantes (booléen, entiers, flottants, `StableId`, `AssetId`, `Vec3`, `Vec4`, `Quat`, `WorldPosition`, tableaux de 2 à 4 flottants) **par valeur, dans la boîte** ; toute autre valeur copiée entière par sa valeur de départ et la réflexion (une allocation de plus, hors du chemin d'un glisser) ; le composant, le nom, la place (parent, frère, clé d'ordre, clés des frères renouvelées) ou le sous-arbre retiré d'avant. Le budget d'allocation du §6 tient : **une** allocation pour un pas nouveau d'un champ (la boîte), essai `field_edit_allocates_one_step_box`

**Précision A29.2.** **L'état d'après se prend à l'annulation.** Un pas ne garde pas la nouvelle valeur : quand l'historique défait un pas, le document tient exactement ce que ce pas a laissé (annulation linéaire, §3.14), et `revert` range cet état dans la **pile de réfection du document** (`EditedDocument`) avant de remettre l'ancien ; `reapply` le reprend au sommet de la pile, marqué du numéro du pas (une entrée d'un autre pas : `scene.step_lost`, jamais une valeur inventée). C'est la technique de Figma : « une annulation modifie l'historique de réfection au moment de l'annulation » (source 1). La pile se vide à chaque pas nouveau (l'historique jette alors tout ce qui pouvait être refait) ; une entrée d'un pas jeté par `history.clear` reste sous celles des pas défaits après lui, jamais au-dessus, et part au pas nouveau suivant. **`scene.edit.step_arena_block_bytes` garde son sens** : le grain auquel la pile de réfection d'un document réserve sa place (par blocs, la première fois puis à chaque débordement), déclaré avec son lecteur dans `src/settings/edit.rs` (`EditedDocument::new`), essai `the_set_resolves_to_its_default_and_follows_the_project`. Gain : rien n'est copié de la nouvelle valeur tant que le pas n'est pas défait, et un geste ne réécrit jamais son pas (A29.3)

**Précision A29.3.** **Un geste, sans allocation.** Un geste qui réécrit les champs que son pas tient déjà ne garde rien : le pas tient la première ancienne valeur, et la dernière nouvelle est celle du document (A29.2). Il enregistre un **marqueur de taille nulle** (`GestureGoesOn`) : une boîte d'un type de taille nulle n'alloue rien (source 4), et le pas du geste l'absorbe en place (`absorb`), l'historique faisant le reste (document propre perdu, pas couverts). Essai `gesture_edit_allocates_nothing` (0 allocation : écriture du champ, pas, historique). Un champ **nouveau** dans le même geste rejoint le même pas : l'édition fait une boîte qui nomme le pas qu'elle rejoint, et `absorb` en copie les anciennes valeurs (`absorb` reçoit le pas suivant par référence, il ne peut que copier) — la compression des commandes de Qt (`QUndoCommand::mergeWith`, source 2). Essai `a_gesture_is_one_step_with_the_first_old_and_the_last_new_value`. Un marqueur enregistré seul (le pas du geste est sorti de l'historique sous sa borne pendant le geste, cas d'un autre auteur qui a fait plus de `history.max_steps` pas pendant un glisser) ne défait rien : le document tient déjà les valeurs

**Précision A29.5.** **Le plan est pur** : `plan(&Document, &FrozenTypes, &Edit, &mut ChangeSet)`, et `EditedDocument::plan` pour l'essai à blanc. Il ne lit que les objets nommés et, pour un nouveau parent, ses ancêtres (O(profondeur), refus `scene.hierarchy_cycle`) ; le nombre d'objets d'un retrait vient du compte de descendants, sans parcours (§3.14). Il refuse un objet en lecture seule, un composant absent, un champ que le composant n'a pas, une identité déjà prise, un frère qui n'est pas un enfant du parent, et **un bloc gardé en lecture seule** du type édité — plus récent que le code, ou plus ancien sans pas de migration — pour `SetField`, `SetComponent`, `RemoveComponent` (`003-architecture-format-et-migration.md` A21.12 ; essai `edit_refused_on_newer_block`). `ChangeSet` : les changements dans l'ordre, chacun avec sa clé, le type du composant et le nombre d'objets qu'il ajoute ou retire, et les comptes par sorte (`count`, `objects`), tampon gardé d'une édition à l'autre ; essai `the_plan_counts_without_changing`

**Précision A29.7.** **L'écriture d'un champ** passe par une copie du composant dans une colonne typée gardée par type (`DetachedColumn` du type, faite une fois), écrite au chemin du champ, puis donnée entière à `Document::set_component` (bornes vérifiées) : tout ou rien, et sans allocation une fois chaud pour un champ des sortes courantes. La clé d'un changement (`ChangeKey`) : l'objet, l'empreinte FNV-1a 64 bits repliée sur 32 (`t3dd_base::Fnv`, celle du moteur) du nom stable du type et des rangs du chemin ; zéro pour ce qui touche l'objet ou le composant entier

**Précision A29.9.** **Une édition sans effet** — la même valeur d'une sorte courante, le même nom, la même place — rend `Applied::Unchanged` et ne pousse aucun pas (§3.14) ; essai `an_edit_without_effect_pushes_nothing`

**Précision A29.10.** **Ce que la première partie ne faisait pas encore** (aucune promesse retirée ; état après la seconde partie : (c) est fait, A29.14, avec ce qui en reste ; la copie de (a) est faite, A29.16 ; (d) attend `commandes.md`, point 15 ; le reste est au point 19) : (a) les variantes `CreateObjects` (plusieurs, `copy_of`), `CreateInstance`, `SetInstance`, `SetOverride`, `RemoveOverride` (avec la surcharge `parent` `004-identites-compositions-et-documents.md` A21.1 à `014-decoupage-en-lots.md` A21.4 et ses dix-sept essais), `SetInclude`, `SetSetting`, `SetIdentity`, `ImportFromWorld`, `RevertTo` (`014-decoupage-en-lots.md` A20.5) ; (b) les éditions longues découpées (`UndoProgress::Continue`, suite interne, document « en cours d'édition », `long_edit_is_sliced`) ; (c) l'appel par `EditCtx` (§3.15 : `with_resource_mut`, tampon de projection sorti puis remis, `apply(world, …)` du §4), qui suppose de fixer où vit le document édité — la projection en garde une version figée partagée (`005-projection-chargement-et-enregistrement.md` A27.5) — avec `scene-L4b` ; (d) l'attente d'un autre appelant sur les objets d'un geste ouvert (`scene.edit.gesture_wait_ms`, déclaré avec ce lecteur) ; (e) un changement structurel dans un geste (création, retrait, déplacement, composant ajouté ou retiré) fait aujourd'hui un pas à lui, du même groupe (`history.undo {group}` les défait ensemble) : il rejoindra le pas du geste ; (f) les tampons d'un sous-arbre retiré rendus à la réserve du document quand l'historique jette le pas ; (g) les essais `edit_refused_on_block_without_migration`, `destroy_lists_read_only_blocks` (le plan d'un retrait nomme les blocs en lecture seule qui partent), `replay_gives_same_file` par des éditions, et les essais du groupe « annulation et clients » qui demandent les commandes (`scene-L7`)

**Précision A29.16.** **Les copies** (`Edit::CopyObjects { sources, parent, after }`, `scene.object.create {copy_of}`) : le plan compte les objets copiés (une source sous une autre source est copiée avec elle, une fois) ; l'appel tire **autant d'identités** de la source de l'appel (`IdSource::split`, la même suite au rejeu, §3.8) avant d'atteindre le document (les deux ne s'empruntent pas ensemble), et `EditedDocument::apply` reçoit la part (`ids: &mut IdSource`) ; une source qui n'en a plus assez refuse par le code neuf `scene.identities_used_up` (déclaré dans `edit::codes::ALL`), rien de copié. La copie est celle du document (`Document::copy_subtrees` : références internes vers la copie, blocs gardés, champs inconnus et commentaires copiés ; place faite d'abord par `order_key_for`). Le pas (`Before::Copied`) garde la tête de chaque copie et les clés des frères renouvelées ; l'annulation retire les copies, la dernière d'abord, et rend les clés ; la réfection les remet, la première d'abord, chacune après la précédente. La création de **plusieurs objets nouveaux** en un appel (`CreateObjects` avec ses valeurs) reste un `CreateObject` par objet (A29.19). Essais `a_copy_draws_one_identity_per_object_and_undoes_whole` et la copie dans `every_kind_of_edit_undoes_and_redoes`

**Précision A29.17.** **Le pas qui alloue en plus quand il retire des champs inconnus : admis, car rare.** Un retrait de composant (et l'écriture entière d'une valeur sur des champs inconnus imbriqués) emporte les champs inconnus, blocs gardés et commentaires du bloc dans le tampon `Replaced` du document ; le pas le garde pour l'annulation : le tampon passe dans le pas, et le changement suivant de cette sorte en refait un. Un fichier ne porte de champs inconnus qu'écrit par un outil plus récent ou autre : le cas est rare, et le chemin d'un glisser (un champ connu) n'en a jamais. Essai `a_step_that_takes_unknown_fields_away_allocates_their_buffers` (le même retrait, sans puis avec un champ inconnu : plus d'allocations avec, et l'annulation redonne les octets)

**Précision A29.19.** **Ce qui reste après la seconde partie** (aucune promesse retirée ; porteur : la suite de `scene-L5`, sauf mention) : les variantes `CreateObjects` à plusieurs objets nouveaux, `CreateInstance`, `SetInstance`, `SetOverride`, `RemoveOverride` (avec la surcharge `parent` `004-identites-compositions-et-documents.md` A21.1 à `014-decoupage-en-lots.md` A21.4, ses lignes de `compose/overrides.rs`, `resolve.rs`, `detach.rs` et ses dix-sept essais de `tests/compose.rs`), `SetInclude`, `SetSetting`, `SetIdentity`, `ImportFromWorld`, `RevertTo` (`014-decoupage-en-lots.md` A20.5) ; les éditions longues découpées sur plusieurs images (`UndoProgress::Continue`, suite interne par `again()`, document « en cours d'édition », `long_edit_is_sliced`) ; les A29.10 (e), (f), (g), 13 (a) et (b), 14 (a) à (c), 15. Sources de la seconde partie (DEC-313, vérifiées le 2026-12-16) : (5) Rust, `std::mem::take` (<https://doc.rust-lang.org/std/mem/fn.take.html>) : sortir un tampon en laissant sa valeur par défaut, puis le remettre, sa place gardée ; (6) Bevy, détection des changements (<https://docs.rs/bevy_ecs/latest/bevy_ecs/change_detection/index.html>) : marquer ce qui change plutôt que comparer les états ; ce que le lot fait mieux : la marque répétée est comptée une fois, et la valeur n'est copiée qu'une fois par projection, telle que le document la tient, quel que soit le nombre d'éditions marquées depuis

**Précision A29.22.** **Ce qui attend `commandes.md`** : (a) l'attente d'un geste ouvert (point 15) : proposée par le §3.7.1 de `005-commandes-la-porte-unique-et-l-enveloppe.md` (`EditCtx::gesture_open(GestureId)`) ; (b) les éditions longues découpées (§3.14, A29.19) : ni `EditCtx` ni `UndoCtx` ne donnent l'échéance de la frontière ; sans elle, couper à un nombre d'objets serait une valeur en dur, ce que la règle 10 refuse : proposées par le §3.7.1 de `005-commandes-la-porte-unique-et-l-enveloppe.md` (`EditCtx::past_deadline()`, `UndoCtx::past_deadline()`). Le code de `t3dd_command` attend la fusion de `commandes-L14` ; celui de la scène (le document « en cours d'édition », la reprise entre deux objets, `long_edit_is_sliced`) le suit

**Précision A29.32.** **Ce que la relecture des corrections de la conformité a demandé** (2026-12-17 ; aucune promesse retirée ; ce point remplace ce que dit `004-identites-compositions-et-documents.md` A29.31 là où il diffère). (a) **Un champ s'écrit en place dans le document** (`Document::set_field`, `document/change.rs`) : la description du champ lue le long de la valeur, `before` qui entend la valeur tenue (l'ancienne valeur du pas, ou l'état d'après d'une annulation), les bornes de ce seul champ vérifiées avant toute écriture, le champ écrit une fois, dans la ligne de l'objet, par `resolve_mut` ; pour un type qui peut tenir une référence, les références de la valeur neuve lues avant d'écrire, celles du composant comptées de nouveau après. Plus de copie du composant ni de recopie : la colonne de copie de `EditedDocument` (`Work::scratch`) et `copy_over` côté écriture disparaissent, avec le seuil de mémoire qu'elle aurait demandé. Un champ dont le type n'est pas écrit tout entier (`TypeDesc::assigns_whole`, amendement 80 de `ecs.md`), ou le composant entier (chemin vide), passe par une copie neuve donnée à `set_component`, tout ou rien comme avant. `Edit::SetField`, son annulation et sa réfection l'emploient ; un refus de la réflexion est `scene.value_refused`. `KeptValue::value` donne la valeur gardée telle quelle (`put` disparaît). (b) **Le tampon de projection rend ses lignes** : après chaque application (`apply`, `apply_nowhere`), chaque colonne garde deux fois les lignes que cette projection a employées, ou `scene.edit.projection_kept_rows` (déclaré dans `settings/edit.rs` : 64 par défaut, de 1 à 1 048 576, sans unité ; inscrit dans `declared-names.txt`, porté par l'éditeur avec son ensemble ; portée : le projet ; appliqué à chaud : un document ouvert le prend à sa prochaine édition, A29.35 (a)), le plus grand des deux ; les lignes au-delà partent (`DetachedColumn::truncate`, A80). Une grosse projection (un retour au fichier, un import) rend sa mémoire à la petite suivante ; un geste garde ses quelques lignes. Essai `a_large_projection_then_small_ones_give_their_rows_back` (`src/edit/projection.rs`). (c) **Les blocs en lecture seule qui partent ne sont nommés que pour un plan montré** (`plan`, `EditedDocument::plan`, l'essai à blanc) : `plan_as(…, Shown::No)`, le plan qu'une application fait pour elle (`apply`, `edit_in_track`), ne parcourt aucun sous-arbre ; le retour au fichier nomme de même ceux de chaque objet qui part (`revert_changes`). `ChangeSet::leaving_blocks` reste public pour **`scene-L7`**, le lot des commandes de la scène, qui le met dans la réponse et l'essai à blanc de `scene.object.destroy` et de `scene.changes.clear` / du retour au fichier. Essai `destroy_lists_read_only_blocks` étendu (le plan d'un retour au fichier, et rien dans le plan d'une application). (d) **Un changement de structure répété dans un geste garde un pas borné** : un composant posé ou retiré de nouveau, du même genre de changement (la clé gardée avec son genre, `gesture_keys`), qui n'a rien emporté, et un déplacement de nouveau qui n'a renouvelé aucune clé d'un frère, continuent sur leur clé sans rien garder (`goes_on_over_its_key`) ; les autres rejoignent le pas comme `004-identites-compositions-et-documents.md` A29.31 (d), sans copie de plus qu'avant. Essai `a_structural_change_repeated_in_a_gesture_keeps_a_bounded_step` (600 images d'un composant posé et d'un déplacement aller et retour : la taille du pas après 10 images est celle après 600 ; un `history.undo` rend le texte d'avant). (e) **`names_outside`** regarde chaque chaîne des autres portées une seule fois, par un ensemble gardé chaud dans le résolveur (`Resolver::outside_chains`) : 0 allocation à chaud (`a_warm_resolution_allocates_nothing`). (f) **Fichiers hors du lot en plus** (exception de l'agent qui conduit) : `crates/t3dd_reflect/src/desc.rs` (`TypeDesc::skips_fields`, `with_skipped_fields`, `assigns_whole`), `crates/t3dd_reflect_macros/src/expand.rs` (le drapeau posé par la dérivation), `crates/t3dd_ecs/src/registry/detached.rs` (`truncate`, et les essais des types qui ne s'écrivent pas en place), `src/document/change.rs` encore (`set_field`), et la ligne `setting scene.edit.projection_kept_rows` de `crates/t3dd_editor/tests/fixtures/declared-names.txt`. Sources (DEC-313, vérifiées le 2026-12-17) : celles `004-identites-compositions-et-documents.md` A29.31 et de l'amendement 80 de `ecs.md` (écrire en place en réutilisant la place de la cible, `clone_from` ; une écriture réfléchie en place, Bevy `ReflectComponent::apply`)

**Précision A29.33.** **Ce que le second tour de relecture des corrections a demandé** (2026-12-17 ; aucune promesse retirée ; ce point remplace ce que disent les `004-identites-compositions-et-documents.md` A29.31 et 32 là où ils diffèrent). (a) **Les bornes d'un champ par les pas d'un chemin** : `Document::set_field` lit la valeur et son champ par `t3dd_reflect::resolve_field` (amendement 80 de `ecs.md`, point 8 (a)) : à travers une valeur optionnelle (aucun pas) ou une énumération (deux pas), une valeur hors des bornes est refusée, rien d'écrit ; `field_desc_at` disparaît. Essai `a_field_through_an_option_or_an_enum_keeps_its_bounds`. (b) **La réfection d'un déplacement qui a continué dans un geste** retombe à la dernière place : l'annulation garde la place d'où elle reprend l'objet (`After::Place`), la réfection l'y remet. Essai `a_gesture_of_moves_redone_lands_at_its_last_place`. (c) **Les références d'un champ jugées à sa profondeur, avant l'écriture** (`t3dd_ecs::each_entity_reference_under`, dont `each_entity_reference` est le cas du chemin vide) : une référence que le composant ne pourrait pas nommer est refusée avant tout changement. Essai `a_field_too_deep_for_its_references_is_refused_whole`. (d) **Le retour au fichier nomme les blocs par les sommets de ce qui part** : un objet sous un autre qui part n'est pas nommé une seconde fois (`goes_with_an_ancestor`) ; essai `destroy_lists_read_only_blocks` (l'objet et la lampe sous lui : la lampe une fois). (e) **La copie de repli de `set_field` est gardée** : une par type de composant dans les tampons du document (`Work::scratch`, `document/store.rs`), et `column_for` / `copy_over` vivent dans `document/scratch.rs` (fichier neuf), partagés avec le tampon de projection. Essai `a_field_written_through_a_copy_allocates_nothing_once_warm` (un composant à champ sauté, 0 allocation une fois chaud). (f) **Un geste qui continue ne copie rien de l'état d'avant** : un composant posé de nouveau sans rien emporter (vérifié avant l'écriture : ni bloc gardé de son type, ni champ inconnu) est écrit sans copie de l'ancien ; un déplacement de nouveau lit son ancienne clé d'ordre dans un tampon gardé et ne la met en boîte que s'il renouvelle des clés de frères, et rejoint alors le pas. Essai `a_component_with_a_text_set_in_a_gesture_allocates_nothing` (ce que dit la page d'aide). (g) Le nom stable du type est lu avant l'écriture ; le tampon de projection sorti est remplacé par un tampon neuf du même réglage (`Projection::take_out`). (h) Fichiers hors du lot en plus : `t3dd_reflect/src/path.rs`, `t3dd_ecs/src/deferred/values.rs` et `src/lib.rs` (l'export), `src/document/scratch.rs` (neuf), `src/document/store.rs` (`Work::scratch`), `src/document/mod.rs` (le module). Sources : celles A80 ; pour la marche des types, la règle de `resolve` déjà écrite (un pas par champ, deux par variante, aucun par valeur optionnelle)

**Précision A29.34.** **Ce que le dernier tour de relecture a demandé** (2026-12-17 ; aucune promesse retirée ; ce point remplace ce que disent les A29.32 et 33 là où ils diffèrent). (a) **Un élément de liste écrit seul** respecte la plage et le motif du champ de la liste, sans sa longueur (`FieldReached`, `check_reached_bounds_keeping_infinities`, A80.9) ; une partie s'écrit en place quand le composant ou la valeur atteinte est écrit tout entier. Décision de l'agent qui conduit (2026-12-17) : écrire un seul champ en place sur la ligne d'un document dont la valeur est écrite tout entière est accepté ; un champ sauté n'est jamais gardé dans le document ; le chemin du monde remplace toujours un type qui a des champs sautés. (b) **`Document::clear`** vide aussi les copies gardées (`Work::scratch`) : lu de nouveau avec d'autres types, une écriture par copie prend une copie du nouveau type. Essai `a_clear_drops_the_copies_with_the_types`. (c) **Les copies gardées rendent leur place** : après une écriture par copie dont les textes et listes passent `scene.edit.copy_kept_bytes` (déclaré dans `settings/edit.rs` : 65 536 octets par défaut, de 0 à 64 Mio ; inscrit dans `declared-names.txt` ; portée : le projet ; appliqué à chaud : un document ouvert le prend à sa prochaine édition, A29.35 (a)), la copie part ; `set_field` reçoit ce réglage avec les types. Essai `a_large_copy_does_not_keep_its_room`. (d) **Un `HalfDone` d'un geste qui continue** marque ce qu'il a touché et vide la pile de réfection, comme une édition gardée. Il n'a pas pu être provoqué dans un essai (un champ, un nom ou un déplacement qui échoue au milieu puis à son retour). (e) **Un déplacement ne continue sur sa clé que s'il est le dernier changement du pas du geste** (`gesture_last`) : sinon il rejoint le pas après ce qui est venu entre, si bien que l'annulation lit sa place la première et que la réfection la rend la dernière, après les objets faits entre. Au lieu de mettre à jour la place gardée à chaque image (ce que l'historique ne laisse faire qu'en écrivant un marqueur de plus à chaque image), la place se lit à l'annulation, qui la trouve toujours juste. Essai `moves_around_an_object_made_in_a_gesture_redo_in_their_order` (un déplacement, un objet fait, un déplacement après lui : une annulation rend le texte d'avant, une réfection celui d'après, octet pour octet). (f) **Les références d'un champ** sont jugées en marchant le composant jusqu'au champ (`each_entity_reference_under`, A80.9 (b)). (g) **Les copies gardées sont rangées par le rang de leur clé** (`scratch_column`), comme celles des copies d'objets ; `column_for` ne sert plus qu'au tampon de projection. (h) Le facteur de place de `truncate` est une constante de structure justifiée (A80.9 (c)). (i) Fichiers hors du lot en plus : `t3dd_reflect/src/bounds.rs`, et `src/edit/mod.rs` (le module `kept` ouvert à la crate, pour `held_bytes`)

**Précision A29.35.** **Ce que la seconde conformité du lot a demandé** (2026-12-17 ; aucune promesse retirée ; ce point remplace ce que disent les points précédents là où ils diffèrent). (a) **Les trois réglages des éditions s'appliquent à chaud, comme promis** (`scene.edit.step_arena_block_bytes`, `scene.edit.projection_kept_rows`, `scene.edit.copy_kept_bytes` ; portée : le projet) : le module les donne au monde de la piste d'édition (`project::follow_edit_settings`, qui les range dans l'état de la scène du monde), et chaque document édité les prend à sa prochaine édition, à la frontière de la piste (`edit_in_track` → `EditedDocument::follow_settings`, une comparaison de trois nombres quand rien n'a changé) : le grain de la pile de réfection à sa prochaine croissance, les lignes gardées du tampon de projection à sa prochaine application, les octets d'une copie à la prochaine écriture. Le branchement aux valeurs du registre est celui du module, `scene-L7`. Essai `a_setting_changed_reaches_an_open_document` (`tests/edit/track.rs`). (b) **Porteurs** : **`scene-L5b`** (après `commandes-L14`) porte A29.15 — `scene.edit.gesture_wait_ms`, son lecteur, `EditCtx::gesture_open` du §3.7.1 de `005-commandes-la-porte-unique-et-l-enveloppe.md`, le refus `command.conflict` et son essai — et la part de la scène du §3.7.1 de `005-commandes-la-porte-unique-et-l-enveloppe.md` (`SceneStep::bytes` qui compte les entrées de réfection tant que le pas est annulé, et son essai), qui attend le même lot de `commandes.md` ; **`scene-L7`** seul porte les points 13 (a) et (b), et `ChangeSet::count`, `ChangeSet::objects` et `EditedDocument::apply`, publics pour ses commandes (les essais d'intégration les emploient déjà). (c) **`plan`, sans appelant, disparaît** : `plan_as` (`pub(crate)`) le remplace, et `EditedDocument::plan` reste le plan montré. (d) **Le `HalfDone` d'un geste qui continue** (A29.34 (d)) n'a pas d'essai : il demanderait un document qui refuse au milieu puis à son retour, or `Document` est un type concret, sans point où glisser un double d'essai, et les trois changements qui continuent (un champ, un nom, un déplacement) ne peuvent échouer au milieu qu'à travers ce que le document lui-même refuse ; ajouter un tel point au document pour un essai serait une aide d'essai dans le livré. (e) Fichiers hors du lot en plus : `t3dd_reflect/src/lib.rs` (les exports), `src/settings/mod.rs` (l'export de `SceneEditSettings`), `src/project/resource.rs` et `src/project/mod.rs` encore (`follow_edit_settings`, le module ouvert à la crate). (f) L'index de `scene.md` compte les lignes du fichier `amendements/README.md` (37).

### 3.15 Un document, un écrivain ; plusieurs clients, plusieurs pistes

**Le problème.** Un document a plusieurs mondes cibles, donc plusieurs pistes (édition, aperçu,
partie en cours) ; leurs lots tournent en parallèle, chacun avec sa frontière (`commandes.md`
§3.15, `frame.md` §3.4). Deux commandes sur le même document peuvent arriver au même instant sur
deux frontières. Aucun verrou n'est permis. La réponse suit celle du registre des réglages
(`reglages.md` §3.10 : un écrivain, des paquets déposés dans la file de chaque piste, le pas
d'application relevé pour le rejeu), dans le cadre de `commandes.md` §3.15.

**Où vit le document : dans le monde de sa piste d'édition.** Chaque document ouvert en édition a
**une** piste d'édition, choisie à l'ouverture (`into`) : son monde porte le document, son
historique, sa carte de projection et sa boîte de paquets sortants, dans une **ressource privée
du module** (`EditedDocuments` ; son type n'est pas exporté, aucun système ne peut la déclarer).
Le document voyage donc avec ce monde, comme entrée possédée de ses lots (R1, point 1 du tour
d'accord) : il est tenu en `&mut` par celui qui tient ce monde en exclusif, et par personne
d'autre. Son **seul écrivain** est, à chaque instant, soit le nœud de frontière de cette piste
(commandes), soit le nœud S4 « projection de scène » du lot de service de cette piste (`frame.md`
§3.8 : installation, projection en attente, suite d'un instantané d'enregistrement). Les deux ne
coexistent jamais : un monde est dans un lot à la fois.

**La ligne « document de scène » de `commandes.md` §3.15, définitive** (ce texte fait foi) :

| Donnée | Qui l'écrit | Comment c'est sans verrou |
|--------|-------------|---------------------------|
| document de scène ouvert en édition, son historique, ses révisions | la **frontière de sa piste d'édition** (toute commande qui nomme le document, `scope = track` sur cette piste), ou le **nœud S4 du lot de service de cette même piste** (installation, projection en attente, suite d'un instantané) ; **jamais** la tâche des commandes globales (S2) : une commande globale qui concerne un document ouvert (fermer les documents à la fermeture du projet ou à l'arrêt du module) dépose une demande que le S4 de la piste d'édition exécute | le document vit dans le monde de sa piste d'édition (ressource privée du module) : il a l'écrivain de ce monde, par possession (R1) |

**Comment les commandes atteignent la ressource.** `WorldAccess` ne rend pas de référence nue sur
une ressource : l'accès passe par une fermeture (`with_resource`, `with_resource_mut`, `ecs.md`
§3.16 ; `EditCtx` s'y aligne). Une édition se fait donc en trois temps, sans allocation : (1) dans
la fermeture sur `EditedDocuments`, `plan`, application au document, pas d'annulation, et les
opérations de projection écrites dans un **tampon de projection** que la ressource garde, qui est
**sorti** de la ressource à la fin de la fermeture (`std::mem::take` d'un `Vec` dont la capacité
est gardée) ; (2) hors de la fermeture, ces opérations sont appliquées au monde ; (3) une seconde
fermeture remet le tampon vidé à sa place. Le monde et le document ne sont jamais empruntés en
même temps, et aucun tampon n'est réalloué en régime établi.

| Donnée | Où elle vit | Son seul écrivain | Comment c'est sans verrou |
|--------|-------------|-------------------|---------------------------|
| document, historique, révisions | ressource privée du monde de la piste d'édition | la frontière de cette piste, ou le nœud S4 de son lot de service | possession du monde (R1) |
| carte de projection d'un monde cible, état de la scène chargée | ressource privée de **ce** monde | la frontière ou le nœud S4 de cette piste | idem |
| paquets de changements vers un autre monde | boîte sortante (dans le monde de la piste d'édition), puis **file d'entrée datée de la piste cible**, comme suite interne d'une commande (`commandes.md` §3.7.1) | produits par la frontière de la piste d'édition ; consommés par la frontière de la piste cible | la file d'entrée de `commandes.md` §3.15 : plusieurs producteurs, un consommateur |
| travail en attente d'une piste (chargement prêt, reste d'un paquet, suite d'un instantané) | ressource privée du monde de cette piste | posé par sa frontière (qui reçoit la suite interne de fin d'un travail de fond), consommé par son nœud S4 | possession du monde ; un drapeau atomique par piste dit au conducteur qu'un S4 est à demander |
| catalogue des documents ouverts (identité → piste d'édition, chemin, état) et index des documents | état du module, hors de tout monde, prêté au lot de service de la piste principale comme un module (`frame.md` §3.8) | le nœud S2 (commandes globales) du lot de service de la piste principale | un écrivain ; ses lecteurs sont les commandes globales, au même nœud ; capacité réservée à l'allumage du module (`scene.documents.max_open`) |
| fichiers | le disque | les travaux d'écriture de §3.13, un par tranche | un fichier par tâche |

**À quelle frontière une commande prend son rang.**

| Commande | Portée (`commandes.md` §3.15) | Où elle prend son rang | Où elle s'exécute |
|----------|-------------------------------|------------------------|-------------------|
| toute commande qui nomme un document ouvert en édition : `scene.*` d'édition et de lecture, `history.*` | `track`, la piste **d'édition du document** | la frontière de cette piste : `(piste d'édition, pas, rang)` ; toutes les commandes sur un même document, de tous les clients, passent par cette seule file : **ordre total par document** | la même frontière (écritures au nœud 1, lectures au nœud 2 de `frame.md` §3.7) |
| `scene.open`, `scene.create`, `scene.list`, `scene.document.*`, `scene.migrate`, `scene.validate` et `scene.diff` sur des chemins | `global` | la frontière de la piste principale | le lot de service qui suit (`commandes.md` §3.15) ; un travail de fond pour le lourd |
| `scene.close` d'une scène chargée en jeu, `scene.projection.*` | `track`, la piste du monde visé | sa frontière | sa frontière, puis son lot de service |

**Comment une commande arrive à la bonne piste.** Par l'enveloppe, comme toute commande
`scope = track` (`commandes.md` §3.15, « Nommer sa piste ») : elle porte `track`, la piste
principale par défaut. Trois règles suffisent, sans rien demander de plus au point d'entrée :

1. un document s'ouvre par défaut dans la **piste principale** (`into` absent) : le cas courant —
   un éditeur, un agent, un document — ne nomme jamais de piste ;
2. `scene.open` rend la piste d'édition du document, et `scene.list` la donne pour chaque document
   ouvert : un client qui a ouvert ailleurs sait où envoyer ;
3. une commande qui nomme un document dont la piste d'édition n'est pas celle de l'enveloppe rend
   `scene.wrong_track`, avec la bonne piste dans `hint_command` ; un document fermé, ou dont la
   piste d'édition a changé entre-temps, rend la même erreur : jamais une écriture au mauvais
   endroit, et le client renvoie sans rien perdre.

Un **routage automatique** (le point d'entrée lit la piste d'édition dans une table publiée par le
module) est écarté pour P1 (§11) : il ferait lire au point d'entrée un état propre à un module, et
ne retire qu'un renvoi dans le cas rare d'un document ouvert hors de la piste principale.

**Comment chaque monde cible reçoit sa projection, et à quel pas.**

| Monde | Quand | Comment |
|-------|-------|---------|
| celui de la **piste d'édition** | au pas où la commande est appliquée | dans la même frontière, après la commande, tant que le budget de la frontière (`command.boundary_budget_permille`) n'est pas dépassé, changement par changement, l'échéance vérifiée entre deux changements ; ce qui reste passe au lot de service qui suit ce pas. C'est ce que devient « la projection petite dans la même frontière » : une borne en durée, et non plus en nombre de changements |
| un **autre monde cible** (aperçu, partie en cours avec `scene.play.live_edit`) | au **premier pas que sa piste n'a pas encore commencé** quand le paquet est déposé | la frontière de la piste d'édition produit, pour chaque cible, un **paquet** : le `ChangeSet` de la révision, valeurs encodées, possédé, marqué `(document, révision)` ; elle le dépose dans la **file d'entrée datée de la piste cible** comme une **suite interne** (`commandes.md` §3.7.1 : un appel de `scene.projection.set`, qui n'est pas offert aux clients ; le tampon du paquet est une valeur possédée de taille fixe, déplacée dans l'entrée de la file, sans copie ni allocation) ; la frontière de la cible l'applique au nœud 1, sous le budget des commandes, et laisse le reste à son nœud S4 ; les paquets d'un document s'appliquent dans l'ordre des révisions (une seule piste les produit, une seule file les reçoit). File pleine : le paquet attend dans la boîte sortante, la cible prend du retard et le dit (`scene.projection.list`) ; au-delà de `scene.projection.outbox_max_bytes`, la cible est reprojetée depuis un instantané |
| un monde cible **ajouté** (`scene.projection.add`) | quand sa projection initiale est prête | le nœud S4 de la piste d'édition prend un instantané du document (comme §3.13), un travail de fond prépare les lots de création, le lot de service de la cible les applique ; les paquets de révision postérieure à l'instantané suivent |

**Ce que lit un `scene.*` venu d'une autre piste** : rien d'une autre piste. Toute lecture qui nomme
un document passe par sa piste d'édition, au nœud de lecture partagé de sa frontière ; elle voit le
document **après** les écritures de ce pas. Le monde d'une autre piste se lit, lui, par `entity.*`
et `component.*` sur cette piste (la projection, pas le document).

**Le rejeu redonne le même document et les mêmes mondes.**

1. Chaque commande sur un document est relevée par sa piste d'édition avec `(pas, rang)`
   (`commandes.md` §3.8.2) ; rejouées à leur pas, elles redonnent le même document, les mêmes
   identifiants tirés (§3.8), les mêmes numéros de pas d'annulation, donc les mêmes paquets.
2. Chaque paquet arrive dans la piste cible comme une **suite interne**, donc comme un appel : le
   relevé des appels de la cible l'inscrit avec `(piste, pas, rang)` (`commandes.md` §3.8.3), comme
   toute commande. Le rejeu remet chaque appel dans la file de sa piste, à son pas (`frame.md`
   §3.11) : le paquet est appliqué à ce pas, ni avant ni après ; si la piste d'édition rejouée ne
   l'a pas encore produit à cet instant, la cible l'attend à ce pas, comme elle attend un appel du
   script. Rien de propre à la scène n'est ajouté au rejeu ; ce que le nœud S4 applique ensuite
   suit l'ordre des groupes, le même à chaque partie, et son pas est relevé avec la tranche.
3. Les commandes globales (`scene.open`…) ont leur pas et leur rang dans l'ordre de la piste
   principale ; la fin d'un chargement arrive dans la piste cible comme une suite interne, relevée
   avec son pas comme un paquet ; l'installation du document au nœud S4 suit.

Test `replay_two_tracks_same_documents_and_worlds` : un document projeté dans deux mondes, des
commandes de deux clients, rejoué au plus vite sur un worker ; empreintes du document et des deux
mondes égales à chaque pas relevé.

**Plusieurs clients sur le même document.** Une personne dans l'éditeur, un ou plusieurs agents
par MCP : toutes leurs commandes sur un document passent par la file de sa piste d'édition et
sont appliquées dans **un ordre total**. Chaque commande voit l'état laissé par la précédente :
il n'y a jamais de lecture d'un état à moitié écrit.

**Une révision par document, une par objet.** Le document a une révision (`Revision`, entier
croissant à chaque pas, à chaque annulation et à chaque réfection) ; chaque objet garde la
révision de sa dernière modification. Toute commande d'édition accepte, au choix :

| Argument | Contrôle | Si le contrôle échoue |
|----------|----------|------------------------|
| aucun | — | appliquée sur l'état courant : la dernière écriture gagne, champ par champ |
| `expect_revision` | la révision du document vaut celle donnée | `conflict`, avec la révision courante et la liste des pas depuis (numéro, commande, objets touchés) pour relire ce qui a changé |
| `expect_objects {objet: révision}` | chaque objet nommé n'a pas changé depuis | `conflict`, avec les objets en cause et leur révision : deux agents qui travaillent sur des objets différents ne se gênent pas |

C'est la forme des requêtes conditionnelles de HTTP (§8). Les lectures rendent toujours la
révision du document et celle de chaque objet rendu.

**Une personne au milieu d'un geste.** Les gestes ouverts sont propres à la piste (`commandes.md`
§3.15) ; ceux d'un document sont donc tous dans sa piste d'édition. Une commande d'un autre
appelant qui touche des objets qu'un geste ouvert est en train de modifier attend la fin du geste,
au plus `scene.edit.gesture_wait_ms` (elle rend `pending` si l'appelant n'attend pas) ; au-delà,
elle rend `conflict` (« une modification en cours touche ces objets »). Une commande qui touche
d'autres objets passe tout de suite : son pas se range avant celui du geste, et les deux se défont
indépendamment (clés disjointes). La règle porte sur les objets, pas sur qui appelle.

**Ce que l'appelant reçoit**, en plus de l'enveloppe de `commandes.md` : la révision après la
commande, le numéro du pas, les identifiants créés, et les avertissements (historique coupé,
références devenues pendantes, surcharges devenues orphelines).

**Une piste naît avec son monde** (`frame.md` §3.4 et §3.8, `ecs.md` §13). C'est
`scene.open {into: "new_track"}` qui la demande : à la fin du travail de fond, une commande
globale « piste nouvelle pour ce document » passe au nœud S2 du lot de service de la piste
principale, qui crée un monde neuf (`World::new`) et la piste, **en pause** ; la projection
initiale arrive ensuite par S4 ; la scène la relance selon `scene.load.resume` (§3.12). Fermer le
document (`scene.close`) retire la piste s'il l'a créée et que rien d'autre ne s'y trouve : une
commande globale au nœud S2, au retour du monde (`frame.md` §3.8). Ni `world.create` ni
`frame.track.create` n'existent : une piste naît avec le monde que crée la commande qui en a
besoin.

**Précision A22.11.** (**ce que `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) points 271, 273 et 274 demandent** ; le point 274 né de la relecture de ce design : un document ouvert dans une autre piste d'édition se modifie pendant le nœud S3 de la piste principale, et `keep_unsaved(&self)` ne peut pas lire les pages d'un document d'une autre piste) **La scène dit son travail non enregistré, et ferme ses modifications sans course.** (a) **Le compte** : le module tient, hors de tout monde, un compte atomique des documents modifiés (`unsaved`) et un drapeau (`closed`). `RunningModule::unsaved_work(&self)` rend `Some("scene.save")` si le compte n'est pas nul, `None` sinon : une lecture, sans allocation. Le compte avance quand un document **propre devient modifié** et recule quand il redevient propre (un enregistrement, une annulation jusqu'au pas enregistré, `scene.changes.clear`, une fermeture). (b) **Fermer** : `RunningModule::close_edits(&self)` lève `closed`, passe une barrière `SeqCst`, puis lit le compte (`core.md` point 274 (c)) ; `stop_refused(&mut self)` baisse `closed`. **Côté commande**, au passage d'image de la piste d'édition du document (ou au nœud S4 de son lot) : une modification qui ferait passer un document de propre à modifié avance d'abord le compte, passe une barrière `SeqCst`, puis lit `closed` ; levé, elle recule le compte et rend `module.stop_underway` sans rien modifier. Une modification d'un document déjà modifié lit seulement `closed`. Au moins l'un des deux voit l'autre (la preuve est au point 274 (c)) : aucune modification, dans aucune piste, ne passe après une fermeture que l'hôte a crue propre. Les commandes refusées par leur nom, et celles qui restent permises, sont au §9 (« Fermées pendant un arrêt »). (c) **Le gardien de l'arrêt** : `keep_unsaved(&self)` ferme (b), puis dépose, pour **chaque piste d'édition qui tient un document ouvert, modifié ou non** (`005-projection-chargement-et-enregistrement.md` A22.12, M-A), une demande d'instantané dans la boîte du module du monde de cette piste, portant le numéro de l'arrêt, et lève la demande de service de cette piste par `TrackServiceHandle::request(track, ServiceDemand::MODULE_WORK)` (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A25 ; la scène garde la poignée depuis le premier nœud S4 qui installe un document) ; il rend un gardien (`Box<dyn UnsavedKeeper>`, `core.md` point 270) dont `step` dort jusqu'à ce que chaque instantané soit livré (une piste retirée avant d'avoir servi, dont les documents ont donc tous été fermés propres, compte comme servie pour le gardien), puis écrit les copies (`JobCtx::keep_copies`, origine `discarded`, un groupe par document). **L'instantané** est pris par le nœud S4 du lot de service de cette piste, qui tient son monde en exclusif : la copie des pages sales, comme l'étape 2 de `scene.save` (§3.13) ; une piste en pause ou endormie fait jouer un lot de service pour cela ; une piste qui ne sert pas dans la borne fait refuser l'arrêt (`engine.unsaved_not_kept`, avec ses documents), comme une copie qui échoue. Rien ne remplace ce qui était écrit aux `005-projection-chargement-et-enregistrement.md` A22.3 et 9 (b), qui se lisent avec ce point. (d) **Coût** : deux atomiques pour le module ; une barrière au seul passage propre → modifié d'un document ; une lecture `Relaxed` par commande qui modifie ; rien dans une image qui ne modifie rien, rien au repos ; à l'arrêt, un instantané par piste qui tient du travail. (e) **Essais** (`scene-L7`) : `scene_says_its_unsaved_work` (compte suivi par les passages propre ↔ modifié, dont un document jamais enregistré), `scene_edits_refused_while_its_keeper_is_taken` (chaque commande du §9 « Fermées pendant un arrêt » rend `module.stop_underway` ; `scene.save` passe ; après `stop_refused`, la même modification passe), `edit_on_another_track_never_slips_past_the_stop` (un document ouvert dans une seconde piste dont les lots tournent : une extinction de `scene` pendant des éditions répétées, dans chaque ordre forcé : soit l'extinction est refusée, soit l'édition rend `module.stop_underway`, jamais une édition faite puis le module arrêté), `keeper_snapshots_every_edit_track` (deux documents modifiés dans deux pistes, dont une en pause : les deux copies écrites, octet pour octet). **Lot `scene-L7`, complété** : le compte, le drapeau, `unsaved_work`, `close_edits`, `stop_refused`, `keep_unsaved` et ses demandes d'instantané servies au nœud S4, le refus `module.stop_underway` sur les commandes listées ; **dépendance en plus** : `arret-garde-travail` (le contrat `close_edits`, `core.md` point 274) ; critère de fin complété par les quatre essais

**Précision A29.8.** **Révisions et attentes.** La révision du document avance à chaque édition, à chaque annulation et à chaque réfection ; chaque objet touché prend la révision du document. `EditedDocument` est le côté document de l'historique (`DocumentAccess`) : `revision`, et `check_expectations` (`expect_revision`, `expect_objects`) refuse par `command.conflict` ; deux appelants sur des objets différents ne se gênent pas. Essai `conditional_edit_checks_revisions`

**Précision A29.13.** **Où vit le document édité : dans `OpenDocuments`, la ressource des documents ouverts du monde de sa piste d'édition.** Ni `scene-L4` ni le §3.15 ne tranchent l'emplacement exact : le §3.15 nomme une ressource privée `EditedDocuments`, `scene-L4` range une version **figée partagée** du document dans l'état de la scène du monde (`Projected.sources`, `005-projection-chargement-et-enregistrement.md` A27.5). Or l'historique générique de `t3dd_command` (fusionné) n'atteint un document que par `OpenDocuments` (`HistoryStore::undo`, `redo`, `rollback_scope` ; `EditCtx::record_step` y lit la révision) : le document édité y est donc rangé, sous la forme d'un `EditedDocument` (type de la scène, qu'aucun système ne déclare ; `OpenDocuments` est tenue par l'hôte de la piste, comme la session de l'éditeur la tient). **`EditedDocuments` du §3.15, ce sont ces entrées.** La version figée de `scene-L4` reste où elle est et **n'est pas copiée à chaque édition** : elle sert les projections partielles, qui refusent déjà un résultat d'une révision quittée (`PreparedProjection::revision`). **Ce qui en reste à faire** (porteur : `scene-L7`, qui ouvre les documents ; ou `scene-L4b`) : (a) à la fin d'une projection en mode édition, le document passe de la version figée à `OpenDocuments` sans copie quand la version n'est pas partagée (`Arc::get_mut`, une méthode de `ProjectionSources` qui rend son premier document) ; (b) la version figée refaite depuis le document édité seulement quand une projection la demande et que la révision a changé (une copie du document, que `Document` n'offre pas encore) ; d'ici là `with_document` lit la version de l'ouverture

**Précision A29.14.** **L'appel par la piste d'édition** : `edit_in_track(&mut EditCtx, DocumentId, &Edit, label) -> EditDone { revision, step, projected }`, en trois temps comme au §3.15 : (1) dans la fermeture sur `OpenDocuments`, le plan, le changement, et le **tampon de projection** du document sorti (`std::mem::take`, source 5) et rempli ; (2) hors d'elle, le tampon appliqué au monde (`WorldAccess::as_any_mut` vers `World` ; une piste sans monde d'entités ne montre rien) ; (3) une seconde fermeture rend le tampon vidé, sa place gardée ; le pas est ensuite enregistré (`record_step`) et dit dans l'enveloppe (`pushed`). **Ce que le monde suit** : le document **marque** ce qui change (`Mark` : composant, nom, parent, objet ajouté, objet retiré) à chaque édition, annulation et réfection, une marque répétée à la suite comptée une fois (un glisser marque son champ une fois) ; la projection copie alors la valeur **telle que le document la tient** dans une colonne typée du tampon, ses références renumérotées vers les entités de la carte de projection (une identité non projetée : la poignée pendante, comme la projection du document) ; seuls les types que la projection d'un document écrit (rédigés, avec une valeur de départ, pas de lien) ; le parent par `ParentLink` (un parent pas encore projeté : le lien attend, compté dans `Projected::waiting`). Un objet retiré part au nœud de scène de la piste (`TrackWork::Remove`, par tranches sous son budget). **Ce qui en reste à faire** : (a) un objet **ajouté** (création, copie, annulation d'un retrait) et un **nom** ne sont pas encore projetés à la frontière (la table des noms prend un verrou, ce qu'une image ne fait jamais : le nom passe au nœud de scène) : comptés dans `Projected::waiting`, ils attendent `TrackWork::Add` lisant le document édité (porteur `scene-L7`, avec A29.13 (b)) ; (b) une annulation ou une réfection par `history.*` est marquée, et le monde la suit **à l'édition suivante** par la piste : le suivi juste après `history.*` (le nœud S4 qui vide les marques, ou l'écoute de `history.changed`) est à `scene-L7`, où vivent le nœud et les commandes ; (c) l'échéance de la frontière entre deux changements (§3.15) n'est pas lue : `EditCtx` ne la donne pas (même porteur, avec `commandes.md` s'il faut l'exposer). Refus `scene.wrong_track` (`EditError::WrongTrack`) pour un document qui n'est pas ouvert dans ce monde. Essais `track::an_edit_through_its_track_reaches_the_world` (une commande d'édition déclarée, appelée à la frontière : l'enveloppe nomme son pas, l'entité prend la masse, l'annulation suivie à l'édition suivante) et `track::an_edit_of_a_document_edited_elsewhere_is_refused`

**Précision A29.15.** **`scene.edit.gesture_wait_ms` attend `commandes.md`** (proposition d'amendement, rien n'est retiré) : une commande d'un autre appelant qui touche les objets d'un geste ouvert doit attendre sa fin ; or `EditCtx` ne dit que le geste **de l'appel** (`gesture(document)`), et la table des gestes ouverts est privée à `t3dd_command` (`GestureTable`) : le document ne sait pas quand un geste se ferme. **Proposition** : `EditCtx::gesture_open(GestureId) -> bool`, lu dans la table du site d'appel, sans verrou. La scène fera alors : clés de l'édition qui rencontrent celles du geste ouvert d'un autre appel → `again()` jusqu'à sa fermeture, au plus `scene.edit.gesture_wait_ms` (pas × durée d'un pas), puis `command.conflict`. Le réglage n'est pas déclaré d'ici là (un réglage sans lecteur est refusé)

### 3.16 Les réglages de scène

La source « scène » de `reglages.md` (rang 4) est **par monde** : c'est la table `[settings]` du
**document racine de chaque monde** (celui qu'on a ouvert ou chargé dans la piste, pas ceux qu'il
inclut ou instancie) : `[settings.values]` (valeurs directes) et `[settings.select]` (choix de
profils), mêmes clés et même sens que les sections `[values]` et `[select]` du format
`t3dd.settings.v1`. Elle ne porte que des réglages `scope = track` (`reglages.md` §3.4).

| Règle | |
|-------|---|
| un réglage global dans la table d'une scène | `scene.setting.set` le refuse (`setting.source_not_allowed`, code de `reglages.md`) ; trouvé dans un fichier, il est **gardé** tel quel et signalé, jamais appliqué |
| un document inclus ou instancié qui porte des réglages | ses réglages ne sont pas appliqués ; `scene.settings_ignored` le dit une fois (REG-14 : rien sans effet en silence) ; ils redeviennent actifs s'il est ouvert comme racine d'un monde |
| au chargement | la table est lue par le **même lecteur de valeurs** que les fichiers de réglages (`ReflectReader`, §3.4), avec la position de chaque entrée (document, ligne, colonne), puis remise comme une source préparée (`reglages.md` §3.11) ; une valeur refusée est gardée telle quelle dans le document et signalée avec sa position, une erreur par entrée |
| un monde qui **naît** de son document (`into: new_track`, ou ouverture dans une piste vide) | la table, validée par le travail de fond du chargement, est donnée à la naissance de la piste par le nœud des réglages du lot de service qui l'installe : elle vaut **dès le pas 0** (`reglages.md` §3.11) |
| un document ouvert dans une piste qui joue déjà | la version qui en sort vaut à l'étape 1c du premier pas de cette piste pas encore commencé, relevé pour le rejeu |
| un réglage d'un module absent | gardé tel quel, signalé (`setting.module_absent_kept`, `reglages.md` §3.11), reprend effet si le module est ajouté (EX-18 de `pilotage`) |
| prise d'effet | au pas où la piste applique la version (`reglages.md` §3.10, étape 1c), relevé pour le rejeu |
| commandes | `scene.setting.set`, `scene.setting.clear`, `scene.setting.list` : classe `edit`, un pas par appel, à la frontière de la piste d'édition (§3.15) ; la nouvelle table part ensuite, comme une source préparée, vers la tâche de réglages |

### 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit

**Laissé à `assets.md` (P4)** : la disposition binaire, la lecture sans désérialisation, la
compression, le regroupement par cellule, les variantes par plateforme, le choix de garder ou non
les compositions très instanciées sous forme « cuite + surcharges ».

**Garanti** : tout document se réduit, par `resolve`, à une **forme résolue** que le cook consomme :

| Garantie | |
|----------|---|
| à plat | compositions, variantes, surcharges et inclusions appliquées ; identités finales (tirées ou dérivées) ; références d'entité en identités stables |
| à jour | toutes les valeurs à la version courante de leur type ; la version et l'empreinte de forme de chaque type utilisé sont listées, pour que le lecteur cuit vérifie qu'il a le même code (contraire de CL-24, le document « sans version ») |
| déterministe | même document et mêmes types : même forme, mêmes octets (cook adressé par contenu, `assets-registre-et-cook` EX-11, EX-13) |
| complet ou dit | ce qui n'est pas projetable (inconnu, invalide, trop récent) n'y est pas, et la liste en est rendue ; le cook décide d'échouer ou non |
| ses dépendances | documents inclus et instanciés ; types et modules utilisés ; table des réglages de scène |
| par objet | une empreinte de contenu (`ContentHash`) par objet résolu, pour un cook incrémental qui ne refait que ce qui a changé (`monde` Q-15) |

**Le format cuit se choisit par banc en P4** (seconde passe, DEC-154, T-DOC-7) : P1 ne garantit que
la forme résolue et son empreinte ; blocs bruts alignés, `rkyv`, `bitcode`, `wincode` et `postcard`
se départagent sur de vraies scènes résolues par `prep-cuisson-formats` (début de P4), et aucun
chiffre d'une autre machine ne ferme la porte avant.

