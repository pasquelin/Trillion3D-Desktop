# commandes — 3.12 Les trois surfaces … 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210) (partie 2/3)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### 3.16 Les commandes de jeu : une estampille, une porte, toutes les origines (DEC-136)

**Ce que le mainteneur a décidé.** Tout est multijoueur par défaut : une partie solo est une
partie en réseau dont le réseau est éteint, avec un monde qui fait foi (DEC-136). Il l'a
précisé le 2026-11-18 : « qui peut le plus peut le moins » — tout est pensé pour le
multijoueur dès P1, et un jeu solo peut retirer les modules du réseau et du serveur
(DEC-101) sans rien payer pour eux. Pour ce registre, cela veut dire une chose : **toute
action de jeu est une commande** (DEC-132, déjà) **et elle porte, dès P1, ce qu'il faudra au
réseau** — pour qui, pour quel pas, dans quel ordre, d'où. En solo, c'est le même chemin et
le même code ; seule l'origine change.

**Ce que porte une commande de jeu** (`play = input`, §3.3). L'estampille (`PlayStamp`) :

| Champ | Sens | Qui le pose | En solo |
|-------|------|-------------|---------|
| `player` | le joueur pour qui l'action est faite (`PlayerId`, 32 bits, `t3dd_base`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12 ; un numéro de joueur n'est jamais réutilisé dans un monde) | **la porte**, d'après la liaison de la source (ci-dessous) ; **jamais l'appelant** : ni le fil `t3dd.link.v1` ni l'appel interne n'ont de champ « joueur ». Un argument peut nommer un autre joueur comme **cible** (donner un objet au joueur 3) ; l'auteur de l'action reste celui de l'estampille | le joueur local 0 |
| `source` | d'où vient la suite des numéros : la source de l'appel (`InvocationId::source`, §3.15 : une connexion, l'interface), la connexion pour une origine `network`, et pour un rejeu une source **dérivée** `(rejeu, source relevée)` (ci-dessous). **Une copie appariée garde la source d'origine** : le couple `(source, seq)` est le même de bout en bout | la porte | la source de l'appel |
| `seq` | numéro de l'action **dans sa source**, croissant, toujours présent : avec `source`, il rend chaque action unique, donc l'ordre total et le doublon sûr | à l'**acceptation**, par le thread qui possède la source (un compteur par source, un seul écrivain) pour une source locale ou `link` ; l'émetteur pour une source qui peut renvoyer (un client distant, P9 ; une ligne de script, qui porte le numéro relevé) ; pour un système, son rang dans l'ordre de la clé d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`. Une copie appariée le garde tel quel | posé à l'acceptation |
| `target_tick` (seconde passe : `target`, une date sur le pas, le temps d'une séquence, un échantillon audio ou un code temporel ; « Dater sur une autre base », plus bas ; la forme `Tick` garde ce sens) | le pas que l'action vise | l'émetteur s'il le donne (un client qui prédit ou qui retarde ses entrées, P9 ; une ligne de script) ; sinon le premier pas que la piste n'a pas commencé | le pas suivant |
| `origin` | `local` (interface, appel interne), `link` (outil `t3dd`, agent), `script` (rejeu), `system` (envoyée par un système), `pair_copy` (copie d'une piste appariée du même processus, option `paired-tracks`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15), `network` (**réservée** à P9 : aucune source ne la produit en P1). Un joueur factice de P9b arrive par `network` ou par `link` : il n'a pas d'origine à lui | la porte, d'après le transport | `local`, `link` ou `script` |
| `sub_step` | fraction du pas, sur 16 bits, pour ordonner deux actions d'un même pas à l'instant près (une option) | **réservé** : 0 en P1 ; P9 dira s'il le remplit | 0 |

**Chaque contrôle a une place, et une seule** (§3.5.1) :

| Où | Quoi | Sur quel thread |
|----|------|-----------------|
| porte, étape 2 (portée) | une origine `network` n'est admise que pour une commande `input` : toute autre rend `command.not_from_remote` (ce qu'une origine distante pourra lire est à P9, qui le filtre par pertinence) | celui qui lit l'appel, hors de la frame |
| porte, fin de l'étape 4 (après la validation des arguments) | l'estampille : `player` lu dans la table des liaisons, `source`, `seq` (le compteur de la source, s'il ne vient pas de l'émetteur), `origin`, `target_tick` par défaut ; rien d'autre | idem |
| nœud 1 du pas, étape (a′) (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, §3.15), après les commandes des systèmes et avant celles des surfaces, **hors du budget** de la frontière (différer une action de jeu selon l'heure ferait dépendre la partie de l'heure, comme pour les commandes des systèmes, §5) | dans l'ordre `(target_tick, player, source, seq)`, **total** (le couple `(source, seq)` est unique ; les numéros d'une source qui repartent à 0 passent après ses derniers, `(at, call)` des changements de joueurs compris : après le tri, une passe sur place, faite seulement quand deux numéros du pas sont à 2³¹ ou plus l'un de l'autre) et qui ne dépend que des estampilles, donc le même dans le monde qui fait foi et dans ses copies : joueur connu (`play.unknown_player`), doublon pour une origine qui peut renvoyer — `network`, `script` — (`unchanged`, avertissement `play.duplicate`), quota du joueur pour ce pas (`play.rate_limited`, compté), sauf la relâche d'un appui déjà joué (ci-dessous) ; puis l'exécution | le worker du nœud 1, monde en exclusif |

Une action dont le `target_tick` est futur n'entre pas dans le pas : elle attend dans la **table
des actions datées** de la piste, réservée à la création de la piste
(`command.play.pending_capacity`), au plus `command.play.max_lead_ms` en avance
(`play.too_early` au-delà) ; table pleine, `play.too_many_pending` (`retryable`), qui dit aussi
quand le pas attend la fin d'une pause (la table ne se vide alors qu'à la reprise). Une action
dont le pas est passé suit `command.play.late_policy` :

- `apply_now` (le défaut) l'applique au pas courant, `late_by` dans l'enveloppe ;
- `drop` la refuse (`play.too_late`) et la compte (`late_dropped` dans `play.player.list`). La même
  règle vaut pour une date sur une autre base, passée avant le début du pas.
- Dans les deux cas, la relâche d'une commande tenue joue : une relâche n'est jamais refusée.
- Une action arrivée à l'heure qui a attendu une place d'un pas n'est pas en retard : elle joue. Son
  rejeu par un script joue aussi. Une action refusée pour son retard n'entre pas dans un script
  (`a_late_action_refused_is_not_exported`).
- Essais : `play_late_applied_now`, `play_late_refused_when_the_policy_drops`,
  `a_replay_keeps_the_order_of_an_action_that_waited`.

**Ce que coûte le nœud 1, borné.** Au plus `command.play.max_per_tick` actions par joueur et par
pas, et au plus `command.play.max_players` joueurs par monde : le travail de l'étape (a′) est
borné par leur produit, quel que soit ce que les sources envoient (au-delà, refus comptés). Si
plus d'actions sont dues que ce produit, le pas prend les premières dans l'ordre de jeu. Les autres
attendent le pas suivant : une action ne joue jamais après une action suivante de sa source. Les
actions d'un pas sont rangées dans un tampon du monde de la piste, à capacité gardée
(`FrameBuffer`, réservé pour ce produit à la création de la piste), puis triées **sur place**
par la clé de l'ordre (`sort_unstable_by_key`, qui n'alloue pas ; la clé étant unique, un tri
instable donne le même ordre qu'un tri stable) : test `play_order_allocates_nothing`. Les bornes
du nœud 1 (`command.play.*`, de portée `track`) sont celles **de sa piste** : le nœud 1 de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` les lit dans la version de réglages appliquée au monde, comme le budget de la
frontière, et les passe dans `BoundaryInput::play_limits` (`frame-L3`) ; `Registry::apply_settings`
ne porte que les réglages globaux (test `play_limits_follow_track_settings`, deux pistes à quotas
différents).

**Une relâche n'est jamais refusée (choix du mainteneur, 2026-12-27 : « Jamais refuser la
relâche », demande 224).** Un bouton ne reste jamais enfoncé parce que le quota est atteint.

- La table des joueurs garde, par joueur, les commandes tenues : un appui admis dont la relâche
  n'est pas encore venue. Chaque appui prend une place, que sa relâche rend :
  deux touches d'une même commande permettent deux relâches.
- La relâche d'une commande tenue joue même quand le quota du pas est atteint. Elle compte dans le
  quota des actions suivantes.
- Un appui refusé n'est pas tenu : sa relâche suit le quota, comme toute action. Une relâche en trop
  aussi. Un client ne peut donc pas contourner le quota par des relâches.
- La relâche qu'un script rejoue passe sans appui connu : le script peut commencer après l'appui. Le
  joueur en passe au plus `command.play.held_per_player` par pas au-delà du quota : c'est tout ce
  qu'il pouvait tenir. Un script écrit à la main ne contourne donc pas le quota.
- La table a `command.play.held_per_player` places par joueur. Table pleine, le nouvel appui est
  refusé (`play.too_many_held`), de la même commande ou d'une autre : aucun appui tenu ne perd sa
  place à cause d'une source présente, donc aucune relâche due n'est refusée. L'erreur nomme le réglage et dit de relâcher d'abord.
  L'appui refusé ne compte pas dans le quota.
- Une place appartient au joueur, pas à la source. Une source qui part sans relâcher laisse donc le
  bouton tenu ; toute source de ce joueur peut le relâcher.
- La relâche d'une autre source passe une fois hors quota. La source présente qui tient le bouton garde
  sa place : sa propre relâche passe encore. Table pleine, un appui sans autre place prend celle d'un
  bouton relâché ainsi : un petit `held_per_player` ne bloque donc jamais un joueur.
- Les places d'une source partie se rendent. Un appui qui ne trouve aucune place libre prend l'une
  d'elles. Tant qu'aucun appui ne l'a prise, la relâche du bouton joue encore hors quota. Un joueur
  ne reste donc jamais bloqué par une source qui n'est plus là.
- Une source part quand sa connexion se ferme, quand son rejeu finit, quand son appareil s'en va, ou
  quand elle joue pour un autre joueur (`play.binding.set`). La piste rend ses places dès qu'elle lit
  la marque du départ. Un appui de cette source qui attend encore son pas joue sans source
  (`PlayStamp::source_left`).
- Une connexion coupée n'est pas encore un départ : son client peut reprendre sa source. Le lien
  attend son retour `link.greeting_timeout_ms`, puis pose la marque. Une reprise dans ce délai garde
  les places des boutons tenus et ne prend aucune place dans la file de la piste. Après ce délai, ou
  quand le lien oublie la source, c'est un départ (`Registry::cut_source`, `Registry::leave_tracks`).
- La marque d'un départ prend une place de la file de la piste, une par source et par piste, jusqu'au
  pas suivant. File pleine, elle attend hors de la file : elle n'en chasse aucune action.
- Une source qui revient garde les places qu'elle prend après. La marque porte le premier numéro
  d'après le départ : lue en retard, quand la file de la piste était pleine, elle vise seulement les
  actions d'avant. La source locale qui reprend un numéro continue donc la suite de ses actions.
- Limite dite : un relevé n'écrit pas le départ d'une source. Au rejeu, un appui qui avait pris la
  place d'une source partie peut donc être refusé (`play.too_many_held`).
- La réserve du puits et la table des actions datées ont autant de places de plus, que seule une
  relâche prend. Elles ne manquent donc pas à une relâche quand les autres actions les remplissent.
- Le travail du nœud 1 garde sa borne : au plus le produit ci-dessus par pas. Une relâche au-delà
  attend le pas suivant, elle n'est pas refusée. `pair_queue_capacity` et `log_capacity` gardent
  donc leur formule.
- Un retour en arrière copie les commandes tenues avec la table ; les appuis et relâches rejoués
  du journal y sont notés de nouveau. Le journal garde aussi le départ des sources
  (`PlayLog::record_left`, que `BoundaryHook::source_left` annonce) : le rejeu rend les places au
  même endroit. Plein, il perd le plus ancien départ : son plancher (`floor`) passe après ce pas.
- Essais : `a_release_owed_passes_the_quota`, `the_release_of_a_press_played_is_never_refused`,
  `a_press_past_the_buttons_held_is_refused_never_a_release`,
  `a_press_played_again_from_the_journal_owes_its_release`,
  `a_source_gone_without_its_releases_never_blocks_its_player`,
  `a_source_bound_to_another_player_never_blocks_the_first`, `a_device_gone_never_blocks_its_player`,
  `a_local_source_let_go_never_blocks_its_player`, `a_source_gone_is_let_go_again_from_the_journal`,
  `a_source_back_in_the_same_step_keeps_its_new_place`, `a_device_plugged_again_keeps_its_new_place`,
  `a_local_number_taken_again_keeps_its_new_place`,
  `a_late_mark_lets_go_the_places_taken_before_it_alone`, `the_sources_that_leave_are_bounded`,
  `a_release_by_another_source_leaves_the_owner_its_own`,
  `presses_released_by_another_source_take_one_place`,
  `a_press_takes_the_place_of_a_button_released_by_another_source`,
  `a_source_taken_back_after_a_cut_keeps_its_place`,
  `a_client_gone_leaves_its_tracks_once_its_time_to_come_back_passed` (`t3dd_link`),
  `a_press_of_a_source_gone_plays_again_from_the_journal_without_it`,
  `a_leaving_lost_by_the_journal_raises_its_floor`.

**La fenêtre des doublons**, pour les seules origines qui peuvent renvoyer : un mot de 64 bits par
couple (joueur, source), dans une table de `command.play.seq_sources_per_player` places par
joueur. Un numéro déjà vu, ou plus ancien que la fenêtre, est un doublon : refusé, compté à part
quand il est plus ancien (`stale` dans `play.player.list`) ; P9 ne renvoie qu'à l'intérieur de la
fenêtre. **Une place se libère quand sa source finit** — une connexion fermée, un rejeu terminé :
le propriétaire de la source dépose une marque de fin dans la file de la piste, et le nœud 1 rend
la place au pas où il la lit. Une place de plus que la table n'en a, sources vivantes toutes,
rend `play.too_many_sources`. Les numéros d'une source repartent à 0 après le dernier de 32 bits :
la fenêtre mesure la distance au plus récent, jamais la valeur (RFC 1982). Un numéro en avance de
moins de 2³¹ est neuf ; les autres sont derrière.

**Les joueurs, et qui écrit quoi, sans verrou.**

| Donnée | Un seul écrivain | Ce qu'il en fait |
|--------|------------------|------------------|
| la table des joueurs d'un monde (`PlayerTable`, dans la ressource `PlayersResource` du monde, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) | le **nœud 1** de la piste (commandes `play.player.add`, `play.player.remove`, et l'étape (a′)) | ajoute un joueur (le numéro suivant, jamais réutilisé dans ce monde, donc le même au rejeu), en retire un, tient fenêtres et compteurs ; publie la liste des joueurs dans un `SequencedRing` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) à chaque changement |
| la table des liaisons (source, piste) → joueur | le **thread qui possède la source** (point d'entrée, interface, lecteur de script), par `play.binding.set` | pose la liaison ; il lit la liste publiée pour refuser tout de suite un joueur inconnu ou retiré (elle peut dater d'un pas : c'est un premier tri, pas la vérité) |

Les liaisons ne sont pas dans le monde : l'autorité d'une paire ne les lit pas, elle prend le
joueur de l'estampille copiée. Ce qui change les joueurs d'un monde apparié (`play.player.add`,
`play.player.remove`) s'applique **au même pas dans tous les mondes de la paire** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
§3.15). Un joueur retiré ne touche pas aux liaisons (elles ont un autre écrivain) : une liaison
vers lui devient inerte, et chaque action qu'elle porte est refusée au nœud 1 (`play.unknown_player`) ;
`play.binding.get` le dit (« joueur retiré »). Par défaut, chaque source est liée au joueur
local 0 de la piste visée. **Qui crée le joueur 0** : le nœud S2 qui fait naître un monde où
l'on joue sur cette machine (rôles `solo`, `host`, `local_pair`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12) l'insère dans
sa table avant le pas 0 ; un monde du rôle `server` naît sans joueur.

**Une porte, toutes les origines.** Une action venue d'une autre machine (`network`, P9) passe
par `Registry::call` et **toutes** ses étapes : ses octets sont lus et validés comme ceux d'une
source non sûre, ses droits et ses quotas contrôlés, comme pour un agent par `link` ; il n'y a
pas de seconde entrée pour le réseau (D12). La **copie appariée** (option `paired-tracks`,
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) est autre chose : un **raccourci à l'intérieur du processus**, jamais une
porte d'entrée. Le nœud 1 du miroir **réserve** d'abord une place dans la **file appariée** de
son autorité (`PairQueue` : une voie `SpscRing` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` par commande `input`, un seul
producteur — le nœud 1 du miroir — et un seul consommateur — le nœud 1 de l'autorité —, plus un
anneau de l'ordre, capacités `command.play.pair_queue_capacity`) ; s'il n'y en a pas, l'action
est refusée **avant** d'être appliquée (`play.pair_queue_full`, `retryable`, comptée) : elle
n'est appliquée nulle part, et les deux mondes restent égaux. Sinon il l'applique, puis écrit
dans la place ses arguments, déjà validés dans ce processus par ce binaire, et **son estampille
entière, sans rien y changer** (même `player`, même `source`, même `seq`, même `target_tick` ;
seule l'origine devient `pair_copy`) ; rien n'y est désérialisé ni revalidé, puisque rien n'a
quitté le processus. L'autorité refait les contrôles de l'étape (a′) (joueur, quota, retard) et
applique dans le même ordre `(target_tick, player, source, seq)`. Le miroir ne réserve
qu'après ses propres contrôles de l'étape (a′) (joueur, quota, retard) ; si le gestionnaire échoue
ensuite (une commande s'applique entière ou pas du tout, l'enveloppe dit `failed`), la place est
**rendue** : `PairQueue::reserve` donne une `PairSlot`, une à la fois, qui rend sa place quand elle
est lâchée sans `commit`, au même nœud, avant la place suivante ; une place refusée à l'écriture
(les arguments d'une autre commande) est rendue aussi, et le refus est dit ; une place n'est jamais
écrite à moitié (test `pair_slot_returned_on_failure`). Ainsi : un joueur nourri à la fois par
un script et par l'interface arrive à l'autorité sous ses deux sources, sans numéro qui se heurte
(test `script_and_ui_same_player_in_pair`). Seules les commandes `input` ont une voie (les voies
sont bâties à l'inscription, à partir des déclarations `play = input`) ; `PairQueue::push`
cherche la voie de la commande et refuse une commande qui n'en a pas (`play.not_an_input`, test
`pair_queue_refuses_non_input`). Le trait `PlayInput` ne peut pas être scellé : la macro écrit
son implémentation dans la crate du jeu ; c'est donc la table des voies, tirée des déclarations,
qui garde le raccourci. Aucune donnée venue de l'extérieur du processus n'emprunte ce
raccourci.

**Les commandes des systèmes.** Une commande `input` envoyée par un système
(`DeferredWriter::send`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8) porte le joueur réservé `PlayerId::WORLD`, l'origine
`system`, la source réservée `SourceId::SYSTEM`, pour `seq` son rang dans l'ordre de la clé, le
pas k+1 (celui où elle s'applique) ; elle n'est pas soumise au quota, et son ordre
reste celui de la clé d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`. Elle n'est **ni copiée vers l'autorité, ni gardée dans le
journal des actions** (`PlayLog`) : chaque monde la recalcule, puisque ses systèmes la renvoient ;
dans une resimulation, elle revient par l'étape (a) du nœud 1, que la rafale rejoue
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15).

**Le relevé et les scripts.** L'enregistrement fixe du relevé (§3.8.3) garde l'estampille entière
d'une commande `input`, `source` et `seq` compris ; une ligne de `t3dd.script.v1` porte `player`,
`source`, `seq` et `target_tick` ; `script.run` les **réimpose** (origine `script`) : c'est la
porte qui rejoue ce qu'elle a posé, pas un appelant qui choisit un joueur. La source d'une ligne
rejouée est **dérivée** : `(rejeu, source relevée)`, où le rejeu est un identifiant tiré de la
source d'identifiants de la session (`IdSource`, donc le même au rejeu) ; un relevé à plusieurs
sources garde ainsi ses sources distinctes et leur ordre relatif, et deux rejeux du même script
ne se prennent jamais pour des doublons l'un de l'autre. Un script peut ainsi jouer une partie à
plusieurs joueurs, en solo, et la rejouer à l'identique, dans un monde seul comme dans une paire.

**Défaire une action prédite n'est pas `history.undo`.** `history.undo` défait une édition de
document (§3.8.2). Une action prédite chez un client, puis corrigée par le monde qui fait foi,
est défaite par le **retour en arrière du monde** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) suivi d'une resimulation qui
rejoue les actions gardées (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15). Les deux mécanismes ne se mêlent pas : une
commande `input` est `undo = none`.

**Le gestionnaire** d'une commande `input` reçoit un `PlayCtx` : le monde de la piste (comme
`ControlCtx`) et l'estampille, en lecture. Il ne reçoit ni l'horloge réelle, ni la source
d'identifiants de la session, ni la surface : ce qu'il fait ne dépend que du monde, des
arguments et de l'estampille, donc il se rejoue et se resimule tel quel.

**Un serveur reste pilotable.** Le module `link` nomme l'hôte `server` (§3.2) : un serveur dédié
se pilote par commande, sans fenêtre (PIL-5). Son exploitation à distance (une console en ligne,
des droits d'exploitation) reste à P9b et au module `console` (DEC-144).

**Ce que le solo paie, et rien de plus.** Dans un jeu sans module réseau ni serveur, une
commande de jeu fait le chemin d'aujourd'hui (porte, file de la piste, nœud 1), plus
l'estampille : six champs écrits à l'acceptation (dont un compteur par source), **48 octets** depuis la
seconde passe (`player` 4, `seq` 4, `source` 8, `target` 24 sous sa forme rangée `StampTarget` ci-dessous,
`origin` 1, `sub_step` 2, le reste en remplissage pour un alignement de 8 ; 32 octets avant, quand
`target_tick` valait 8), puis, au nœud 1, une comparaison de l'étiquette de la date (la forme `Tick`
dans un jeu solo), une comparaison de pas, un compteur de quota, une place dans le tampon trié. Les
dates sur une autre base (séquence, échantillon, code temporel) ne coûtent rien à un jeu qui ne prend
ni séquenceur, ni audio daté, ni source de code temporel : aucune base n'est inscrite, la table des
actions datées par base reste vide (DEC-101). Ni sérialisation, ni copie vers une autre
piste, ni doublon cherché (une source locale ne renvoie jamais), ni journal de
resimulation (ce journal et la file appariée n'existent qu'avec leurs options). Que cela ne se
mesure pas est vérifié par `bench/session-solo` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12) : `[à mesurer :
bench/session-solo, partie « porte »]`.

**Dater sur une autre base que le pas** (seconde passe, DEC-181). Un séquenceur déclenche une action à un instant de
**sa** ligne de temps ; un son doit partir à l'**échantillon** près ; une régie déclenche sur un
**code temporel**. Le champ `target_tick` de l'estampille devient `target`, une date à quatre
formes, toutes à valeurs entières, dont les types viennent de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-L1`) :

| Forme | Valeur | Qui la convertit en pas | En P1 |
|-------|--------|-------------------------|-------|
| `Tick(TickIndex)` | le pas visé : la forme d'aujourd'hui | — | oui |
| `SequenceTime { sequence: StableId, at: RationalTime }` | un instant de la séquence en ticks entiers à sa cadence rationnelle (`RationalTime` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | la base de temps de la séquence (un `TimeBase` inscrit par son module, P6e) | forme et chemin écrits ; aucune base inscrite, sauf celle de l'hôte de test |
| `AudioSample { clock: AudioClockId, at: RationalTime }` | un échantillon de l'horloge d'un périphérique audio (DEC-185 : chaque commande sonore se date à l'échantillon ou sur le temps de séquence, l'horloge du périphérique fait foi ; la commande passe au fil audio par la file sans attente `rtrb` du socle, `SpscRing` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : un `RationalTime` dont la cadence est celle de l'appareil (`48000/1`), nom arrêté avec `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13, qui n'ajoute aucun type ; jamais un `u64` nu ; la comparaison exacte à un pas vient du produit croisé de `RationalTime` ; une cadence qui n'est pas celle de l'horloge nommée est refusée (`command.sample_rate_mismatch`) | la base de temps du module audio (P6b), qui garde la correspondance entre son horloge et les pas | idem |
| `Timecode { source: TimeBaseName, at: Timecode, format: Option<TimecodeFormat> }` | un code temporel, images sautées comprises. `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` sépare la valeur (`Timecode` : heures, minutes, secondes, images) de son **format** (`TimecodeFormat { rate, drop_frame }`) : sans format, un code temporel ne désigne aucun instant. Le format vient de la **source nommée** (`source`), comme `SequenceTime` nomme sa séquence et `AudioSample` son horloge : chaque source de codes temporels inscrite (une régie, un générateur de synchronisation, l'horloge d'une séquence) déclare son format en s'inscrivant, et `command.time_base.list` le montre. S'il y a plusieurs sources, la commande en nomme toujours une : il n'y a pas de source par défaut implicite, une date sans source inscrite rend `command.no_time_base`. Le champ `format`, facultatif, sert de vérification : s'il est donné et diffère de celui de la source, la date est refusée (`command.timecode_format_mismatch`), jamais convertie en silence. Un code temporel revient à zéro chaque jour : la source garde le jour qu'elle sert et y place le code (`Timecode::from_index` rend le nombre de jours, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §4) | la base de temps de la source nommée (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 : une source d'horloge extérieure inscrite comme `TimeBase`, P9c) | idem |

Le trait `TimeBase` (dans `t3dd_command`, sans dépendance vers la frame) rend, pour un pas qui
commence, l'intervalle `[début, fin)` de sa base que ce pas couvre ; le nœud 1, à l'étape (a′),
range une action datée sur une autre base dans la table des actions datées **par sa base**, et
l'applique au premier pas dont l'intervalle la contient, dans l'ordre `(date, player, source,
seq)` : la même règle d'ordre total, et la même table, bornée par `command.play.pending_capacity`.
Une date dont la base n'est pas inscrite rend `command.no_time_base` ; une date passée suit
`command.play.late_policy`. Ce qui part **dans** le pas à l'instant exact (un son à l'échantillon
d'une image, une clé de séquence entre deux pas) n'est pas l'affaire du registre : le pas donne
l'instant visé au module qui sert la base (l'audio commence son son à l'échantillon dit, sans
rééchantillonner). Les lignes de script (`t3dd.script.v1`) portent la date
dans la même forme. Une commande d'outil (`play = none`) se date de même par l'enveloppe
(`at`), avec les mêmes règles, pour les pistes d'appels d'un séquenceur. Tests
`sequence_dated_command_applied_at_its_step`, `sample_dated_command_applied_at_its_step`,
`undeclared_time_base_refused`, `sample_rate_mismatch_refused`, `timecode_format_mismatch_refused` (L1,
avec des bases de test).

L'estampille ne garde pas les noms : la porte, à l'étape 4, résout le nom d'une base en son rang
(`TimeBaseIndex`) et un code temporel en un numéro d'image par le format de sa source
(`Timecode::to_index`), après la vérification du format ; l'estampille range la forme compacte
`StampTarget` (24 octets, §4), que le relevé et `t3dd.script.v1` écrivent sous la forme nommée,
relisible sur une autre machine. Esquisse (noms des bases ; `NameKey` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) :

```rust
pub struct TimeBaseName(pub NameKey);   // the name a time base registered under: an audio clock, a timecode source
pub type AudioClockId = TimeBaseName;   // same registry, same listing (command.time_base.list)
pub enum DateTarget {
    Tick(TickIndex),
    SequenceTime { sequence: StableId, at: RationalTime },
    AudioSample { clock: AudioClockId, at: RationalTime },             // device rate, e.g. 48000/1
    Timecode { source: TimeBaseName, at: Timecode, format: Option<TimecodeFormat> },  // format comes from the source; a given one is only checked
}
pub trait TimeBase: Send + Sync {
    fn name(&self) -> TimeBaseName;
    fn timecode_format(&self) -> Option<TimecodeFormat>;               // Some for a timecode source
    fn span_of_step(&self, step: TickIndex) -> Option<(RationalTime, RationalTime)>;   // [start, end) covered by the step
}
```

**Jouer un son passe par un événement nommé, jamais par un chemin** (DEC-185 pour le mélangeur qui les sert). Une commande ou un système qui fait entendre quelque chose nomme un **événement
sonore** déclaré par le projet (un nom stable, `ui.click`, `weapon.rifle.fire`), que le module
audio (P6b) relie à ses sons ; aucune commande n'accepte un chemin de fichier audio comme argument
de jeu (le registre le refuse à l'inscription d'une commande `play = input` dont un argument est de
genre chemin, `command.path_in_play_input`). Le nom de l'événement voyage dans le relevé, se rejoue
et se réplique ; le fichier peut changer de place sans toucher au jeu (DEC-145). Le domaine `audio`
est réservé au module d'audio (§9.3).

**Ce qui reste à P9 et P9b** (et pourquoi pas ici) : produire l'origine `network` (le
transport, l'authentification de la connexion, d'où vient la liaison joueur → connexion) ;
l'accusé de réception des `seq` et l'envoi redondant des dernières actions ; la politique
« trop tard » `drop` ; le délai d'entrée qu'un client choisit (un `target_tick` en avance,
que la table des actions datées sert déjà) ; le remplissage de `sub_step` ; l'état `predicted`
puis `confirmed` de l'enveloppe ; les quotas par connexion contre la saturation et les jetons de
connexion (P9b). Tous se branchent sur l'estampille et la porte de cette section, sans second
chemin (D12) : ils demandent un transport et des connexions, qui n'existent pas en P1.

- `replay_logged_inputs(registry, log: &mut PlayLog, tick, world)` : le journal tient une place de résultat par voie, réservée d'avance. Aucune allocation par action rejouée.
- La règle « envoyable par un système » vit une seule fois : `SystemSendable::TRACK_ONLY`, assertion constante de `run_sent`.

- Les limites de jeu se bâtissent à un seul endroit : `PlayLimits::from_values` prend les valeurs des réglages `command.play.*` et la cadence de simulation, rationnelle (`Rate`, DEC-181), et applique les règles `auto`. `PlayLimits::with_rules` l'appelle avec les défauts ; le lecteur de frontière de la façade l'appelle aussi, au lieu de récrire les règles.

**Le crochet de frontière et les joueurs.**
- Le crochet d'un changement de joueurs peut prendre tout le budget de la frontière : l'appel passe alors entier à la frontière suivante, où le crochet est demandé à nouveau.
- `BoundaryHook` (`before_input`, `after_input`, `player_change`) et `ChangeRoute` (`Here`, `DatedForGroup`) vivent dans `play.rs`. `BoundaryInput` porte `hook: Option<&mut dyn BoundaryHook>` ; sans crochet, le coût est un test d'`Option` par action.
- `play_actions` appelle `before_input` avant chaque action admise, dans l'ordre des estampilles (son refus échoue l'appel avec son erreur), puis `after_input`. Une action refusée par `before_input` a déjà consommé le quota du joueur et sa place dans la fenêtre des doublons.
- Avant `play.player.add` et `play.player.remove`, la frontière appelle `player_change(&mut self, call: InvocationId, change: &PlayerChange) -> ChangeRoute`. `Here` applique. `DatedForGroup` n'applique pas et laisse le changement au crochet : l'appel est répondu `pending`, jamais `done` ; le monde n'est pas touché ; l'appel attend sous son invocation. La couche de paire dépose le changement daté sous cette invocation dans la file datée de chaque piste. Son application au pas daté finit l'appel : `done` avec l'identifiant du joueur pour un ajout, `done` pour un retrait, une seule fois pour le groupe, par la voie qui finit déjà un appel en attente. Un appelant qui attend (`wait_ms`) entend `pending`, puis la réponse finale ; aucune attente de plus n'est inscrite. Le registre expose trois entrées pour cela : déposer le changement daté (place réservée), l'appliquer au nœud 1 au pas daté dans chaque monde du groupe, finir l'appel.
- Un `play.player.remove` dont le joueur ne se lit pas échoue l'appel, sans rien appliquer et sans contourner le crochet. Le joueur se lit par le type des arguments, jamais par le nom d'un champ. Les numéros des deux commandes de joueurs se trouvent une fois, au gel du registre.
- `play.player.add` et `play.player.remove` ne sont pas des pas d'un `command.run_batch`, atomique ou non : le contrôle des pas les refuse, et le message dit qu'un changement de joueurs passe seul, à la frontière. Un lot atomique qui en porte un reçoit ce message-là. Les descriptions du catalogue le disent.
- **Puits des commandes envoyées par les systèmes** : `TrackCommands::sent_calls<'a>(&'a mut self, registry: &'a Registry, tick, track, steps: &'a mut dyn StepSink) -> SentCalls<'a>` implémente `SentCommandSink` sur la source d'identités, le rang et le relevé de la piste. Il ouvre la frontière : le rang repart de zéro. `apply_surface_writes` ne le remet à zéro que si aucun puits n'a ouvert cette frontière (drapeau : le numéro du pas ouvert, `opened_at`). Les appels se suivent ainsi dans un seul ordre `(piste, pas, rang)`. Un second puits ouvert pour le même pas continue les rangs.

- `PlayLimits::from_values` reçoit les valeurs de `command.play.*` dans une structure à champs nommés (`PlayValues` : un champ par réglage, les deux `auto` en `Option`), suivie de la cadence. Une règle `auto` rend toujours une valeur de la plage de son réglage. `command.play.max_per_second` ne sert qu'à la règle `auto` de `command.play.max_per_tick` ; un `max_per_tick` donné la remplace. La valeur `auto` calculée est ramenée sous la borne haute de `max_per_tick`, et le quota appliqué est le plus strict des deux ; les descriptions des deux réglages le disent.
- **Puits typé des actions de jeu** : `pub trait PlayActionSink { fn push(&mut self, command: CommandId, source: SourceId, args: &dyn PlayArgs) -> Result<(), PlayRefusal>; }`. Le nœud 1 le tend à l'échantillonneur des entrées. Chaque action est une commande `play = input` déjà déclarée, avec l'un des quatre genres de valeur (`InputPress`, `InputScalar`, `InputPlanar`, `InputMotion`). L'estampille est posée comme à la porte (joueur de la source, source de l'appareil, numéro par source, origine `local`, pas courant) ; les contrôles de l'étape (a′) s'appliquent tels quels. Aucune lecture de JSON, aucune allocation. `input.command.list` lit le catalogue des commandes `play = input`, gelé au démarrage. Le défaut `auto` de `command.play.max_per_tick` doit couvrir les fronts d'un pas (un appui et une relâche par élément et par pas, par joueur, plus les gestes à durée échus).
  - Précision du lot `commandes-puits-actions` (`crates/t3dd_command/src/play_sink.rs`) : les quatre genres de valeur vivent dans `t3dd_command`, car le puits copie leur valeur. `t3dd_input` les prend de là.
  - `PlayRefusal` a quatre cas : `NotAnInput`, `WrongValue`, `TooManySources`, `Full`.
  - `TrackCommands::reserve_actions` bâtit la réserve hors de l'image : autant d'enveloppes que d'actions admises par pas, plus `command.play.held_per_player` places que seule une relâche prend. `TrackCommands::action_sink` rend le puits d'un pas.
  - `ActionSources` garde le joueur et le numéro suivant de chaque source. Une source non liée joue pour le premier joueur local. La table a `command.play.seq_sources_per_player` places par joueur.
  - Personne n'attend la réponse d'une action échantillonnée : aucune ne sort, et son enveloppe revient à la réserve. Le relevé de la session garde l'action et son estampille.
  - **Le relevé garde aussi la valeur d'une action échantillonnée** (demande 225). Cette valeur tient dans un mot : l'enregistrement fixe la porte, sans journal ni allocation (`CallRecordEntry::sampled`). Un script exporté écrit chaque action échantillonnée du joueur de l'appelant, avec son estampille, et celles des autres joueurs seulement avec `other_players` (§3.9.2, demande 407). Son rejeu la rejoue à son pas, pour son joueur. Une action échantillonnée puis refusée (quota, joueur inconnu) reste au relevé, mais n'entre pas au script : elle n'a rien joué, et son refus arrêterait le rejeu.
  - **Le rejeu d'une action échantillonnée est exact** (demande 406). La ligne porte `"sampled": true` quand l'action vient des entrées. Son appareil ne la renvoie jamais : la porte n'y cherche pas de doublon, et sa source ne prend aucune place de `command.play.seq_sources_per_player`. Un joueur qui tient plus d'appareils que ces places se rejoue donc en entier (essai `a_replay_plays_more_sources_sampled_than_those_that_may_resend`).
  - **Une action qui a attendu un pas garde son rang** (demande 406). Le relevé garde le nombre de pas d'attente d'une action de jeu (`CallRecordEntry::late`). La ligne le porte (`"late": n`, absent quand il est nul). Le rejeu donne la ligne à son pas, et la date au pas qu'elle visait. Elle joue donc avant les actions du pas où elle a joué, comme la première fois (essai `a_replay_keeps_the_order_of_an_action_that_waited`).
  - Une valeur qui n'est pas un nombre fini est refusée (`WrongValue`), comme à la porte.
- **Changement de joueurs daté pour un groupe** : un dépôt dans chaque piste, une application au pas daté dans chaque monde, une seule fin d'appel.
  - Dépôt : `Registry::date_player_change(&self, received_by: TrackId, group: &[TrackId], dated: DatedPlayerChange) -> Result<DepositedChange, CommandError>`, appelé par le crochet de la couche de paire dans `player_change`. `DatedPlayerChange { call: InvocationId, change: PlayerChange, at: TickIndex, answered_by: TrackId }` tient en 32 octets, `Copy`. Tout ou rien : une place est prise dans la table des changements datés de chaque piste du groupe (compte atomique) ; une piste qui refuse fait rendre les places déjà prises, et rien n'est déposé. Refus : piste inconnue ou fermée (`command.not_found`) ; `answered_by` hors du groupe, une piste deux fois, ou `answered_by` autre que `received_by`, la piste dont la frontière a reçu l'appel (`command.invalid_arguments`, avant tout dépôt : un appel n'est jamais répondu `command.internal` après un dépôt fait ; le crochet d'un groupe passe sa propre piste, essai `the_group_hook_passes_its_own_track` de `frame-L9`) ; `at` avant le pas encore à ouvrir d'une piste du groupe (`command.invalid_state`) ; table pleine (`play.too_many_pending`, `retryable`). Un changement déposé ne se retire pas. Coût par piste : deux lectures atomiques, un échange, un dépôt dans une file bornée ; ni allocation ni verrou.
  - Crochet : `BoundaryHook::player_change(&mut self, call, change) -> Result<ChangeRoute, CommandError>` ; un refus échoue l'appel avec son erreur. `ChangeRoute::DatedForGroup(DepositedChange)` ne se dit qu'avec un reçu, que la frontière vérifie (même appel, même piste ; sinon `command.internal`). Sur cette route, `Envelope::hand_over` donne une enveloppe neuve qui attend dans la table des appels gardés de la piste ; l'enveloppe d'origine part `pending` avec `answer_follows`. C'est la seule allocation du chemin : une enveloppe par changement routé vers un groupe, jamais sur un pas sans changement, jamais en solo.
  - Application, par le nœud 1 dans `apply_surface_writes` : à l'étape 2, quand le compte n'est pas nul, la frontière vide la file dans sa table privée ; à l'étape 3, seulement dans un lot qui ouvre le pas, avant les actions de jeu du pas et hors du budget, elle applique chaque changement dont le pas est venu, dans l'ordre total `(at, call)`, trié sur place sans allocation. Un joueur ajouté au pas k joue ses actions datées de k ; un joueur retiré au pas k voit les siennes refusées (`play.unknown_player`). Un changement venu après son pas s'applique au premier pas ouvert, et `late_by` le dit. Un changement passe par une seule fonction de la crate, que les gestionnaires de `play.player.add` et `play.player.remove` appellent aussi : même joueur, même erreur, même événement (`play.player.added`, `play.player.removed`, sous l'invocation de l'appel) qu'en solo. Le crochet de chaque monde l'apprend : `player_changed(&mut self, dated, step, outcome: &Result<PlayerChangeOutcome, CommandError>)` (`PlayerChangeOutcome` : `Added(PlayerId)`, `Removed(PlayerId)`, `NotPlaying(PlayerId)`).
  - Fin : seule la valeur déposée dans la piste `answered_by` finit l'appel. La frontière y reprend l'enveloppe gardée, y écrit l'issue (`done` et `player` pour un ajout, `done` pour un retrait, `unchanged`, ou `failed` avec l'erreur, `play.too_many_players` pour une table pleine), `applied_at_tick` et `late_by`, la relève à son rang (après les commandes des systèmes, avant les actions de jeu) et la met en sortie ; les autres mondes appliquent sans rien mettre en sortie. Un monde qui refuse ce qu'un autre accepte ne revient pas en arrière : c'est un écart du groupe, que la couche de paire dit.
  - Places : la file et le compte vivent dans la place de la piste, faites à la première ouverture avec `command.play.max_players` places ; aucun réglage neuf. La table privée et la table des appels gardés sont réservées de ces places à chaque ouverture, et la table d'attente de sortie en reçoit autant de plus. Le dépôt, la file, le compte, les deux tables, l'étape 2 et l'application sont sous l'option `paired-tracks` de la crate ; sans elle, `DatedForGroup` ne peut pas être rendu. Une frontière sans changement daté ne paie qu'une lecture atomique.
  - Types publics, ré-exportés à la racine : `DatedPlayerChange` (`Copy`), `DepositedChange` (`Copy`, champs `pub(crate)`), `PlayerChangeOutcome` (`Copy`, `player()`), `ChangeRoute::DatedForGroup`, `BoundaryHook::player_change` et `player_changed` (corps vide par défaut). Le pas « encore à ouvrir » d'une piste est `TrackInbound::next_tick` ; comme la frontière l'écrit avant d'appeler le crochet, un dépôt fait par le crochet d'une frontière du pas `k` vise au plus tôt `k + 1`. Sans l'option, un reçu reçu quand même fait échouer l'appel (`command.internal`).
  - Réouverture d'une piste : elle vide sa file, remet son `next_tick` et ses places à zéro dans la génération qu'elle ouvre (`forget`, dans `Registry::open_inbound`, avant l'échange qui ouvre la place) ; un dépôt fait dès la place ouverte est de la génération neuve. **Une ouverture attend les dépôts et les prises en vol** : un dépôt se compte en vol dans chaque piste du groupe (`TrackInbound::enter_deposit`, dans le compte `answering`) avant de lire le drapeau `opening` ; la frontière se compte de même pendant qu'elle prend (`enter_take`). Une ouverture en cours refuse le dépôt (`command.not_found`). Aucun changement d'une génération remplacée n'est donc poussé après `forget` ni pris par une autre génération. Les places se prennent et se rendent dans un mot qui garde leur génération (`taken_word`). « Tout ou rien » reste un invariant : une poussée ratée est une erreur de compte, rendue en `command.internal`, jamais en reçu `Ok`.
  - Coût par piste du groupe : deux recherches de la place, un `fetch_add` et un `fetch_sub` sur `answering`, les lectures de `opening`, de l'état et de `next_tick`, un échange du mot des places, le compte de la file et une poussée dans la file bornée ; ni allocation, ni verrou, ni récursion. L'étape 2 lit le compte de la file sans ordre et ne touche pas la file quand rien n'y attend.
  - Les appels gardés d'une table remplacée reçoivent `command.cancelled` (`close_track_for_good`). Une table pleine compte les appels gardés d'un changement daté (`TrackInbound::table_full`).
  - Une seule fonction fait un changement de joueurs, `change_players(table, change) -> Result<PlayerChangeOutcome, CommandError>` : `play.player.add`, `play.player.remove` et l'application datée l'appellent ; un seul émetteur de `play.player.added` et `play.player.removed`. Un retrait nomme aussi son joueur. Un groupe ne termine l'appel qu'une fois.
  - La marge de date et la borne haute de `at` sont des réglages de `frame-L9`, non de `t3dd_command` ; un changement daté au pas encore à ouvrir s'applique à ce pas, sans retard (essai `a_change_dated_at_the_step_to_open_applies_on_time`).

### 3.17 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| prise locale (`link`), dans le dossier privé | socket de domaine Unix depuis Windows 10 build 17063 (`uds_windows`) | pas de point d'entrée `link` dans un jeu livré ; en développement, la boucle locale TCP du kit, derrière le même fil `t3dd.link.v1` | socket de domaine Unix | pas dans un jeu livré ; en développement, la boucle locale TCP du téléphone relié | socket de domaine Unix | comme Android | comme Xbox | chemin 1 (Trillion3D) : rien de ce module ; chemin 2 (notre moteur dans la page, DEC-215) : pas de socket d'écoute, MCP et UTCP par un pont de l'hôte sur le fil `t3dd.link.v1` (§3.18.8, P8b) ; WebMCP hors de P1 | Windows : boucle locale TCP avec jeton ; un dossier trop long : `/tmp/t3dd-<uid>` (macOS, Linux) | macOS mesuré (`prep-commandes-socket`) ; Linux conçu ; Windows : `prep-commandes-socket-windows` (T-PIL-9 : le défaut est le domaine Unix, DEC-189 ; TCP ne le remplace que s'il est plus rapide au-delà du bruit, lu sur les médianes, et que le contrôle du pair reste impossible, DEC-130 ; il reste le repli quand la prise AF_UNIX manque), « conçu sans être mesuré » tant qu'aucun Windows n'existe ; consoles sous l'accord du constructeur, dans un dépôt à part (DEC-148) |
| identité du pair | aucune (dossier de l'utilisateur et jeton) | — | `SO_PEERCRED` | — | `getpeereid` | — | — | — | le jeton | macOS mesuré ; le reste conçu |
| dossier privé de l'utilisateur | `%LOCALAPPDATA%` | — | `$XDG_RUNTIME_DIR` | dossier de l'application | `$TMPDIR` | dossier de l'application | — | — | `/tmp/t3dd-<uid>` en 0700 ; Windows : refus (`link.no_private_dir`) | macOS relevé ; le reste conçu (§3.9.1) |
| dossier de données (réserve de copies, points de reprise des travaux) | `%LOCALAPPDATA%` | l'interface du kit | `$XDG_DATA_HOME` | dossier de l'application | `~/Library/Application Support` | dossier de l'application | l'interface du kit | chemin 1 : le stockage de Trillion3D ; chemin 2 : `WebStorage`, OPFS et IndexedDB (P8b, §3.18.7) | — | §3.4.1 ; derrière `StorageBackend` partout |
| entiers de 64 bits (§3.3.1) | même règle | même règle | même règle | même règle | même règle | même règle | même règle | même règle | — | indépendant de la plateforme : test `u64_roundtrip_on_all_surfaces` |

