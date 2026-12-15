# frame — 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136) … 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant
Index : [frame.md](../frame.md)

### 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136)

**La règle, et ce qu'elle donne pour la boucle.** Tout est pensé pour le multijoueur dès P1 ; un
jeu solo peut retirer les modules du réseau et du serveur et ne paie rien pour eux (DEC-136 et
sa précision du 2026-11-18). Pour ce design :

| Cas | Pistes, et leur rôle | Ce qui tourne en plus d'aujourd'hui |
|-----|----------------------|-------------------------------------|
| **jeu solo livré** (sans module réseau ni serveur) | une seule, `authority` | rien : ni seconde piste, ni copie, ni sérialisation, ni prédiction, ni anneau de retour en arrière ; les actions de jeu passent par la même porte, estampillées (`commandes.md` §3.16) |
| **serveur** (P9b) | une piste `authority` par canal, sans étage de sortie | rien de plus ici (une piste par monde, déjà) ; le transport et la réplication sont à P9 |
| **pistes appariées** (option `paired-tracks`) : hébergement par un joueur (P9 y ajoute le transport ; l'option est donc aussi celle d'un jeu livré qui héberge), test local, tests qui prouvent que solo et multijoueur s'accordent | une piste `authority` et **une** piste `mirror`, dans le même processus | le lien entre elles, ci-dessous |
| **client distant** (P9) | une piste `predicting` | la resimulation (option `rollback`), ci-dessous ; l'état reçu est à P9 |

Les quatre rôles d'une piste (`TrackRole`, lot `frame-L1`) : `authority` (le monde qui fait foi),
`mirror` (une copie qui rejoue tout en marche liée avec son autorité : la forme de P1),
`predicting` (un monde qui prédit et se corrige : la forme de P9), `view` (aperçu, éditeur : pas
d'actions de jeu). `frame.status` dit le rôle de chaque piste.

**Un pas est une unité qu'on peut rejouer, sans effet au-dehors.** Le graphe du pas (§3.7) part
du monde et des actions datées du pas k, et rend le monde du pas k+1. Ce qu'il fait hors du monde
passe par quatre portes, et chacune dit ce qu'elle fait quand le pas est **rejoué** dans une
rafale de resimulation :

| Ce qui sort d'un pas | Pas ordinaire | Pas rejoué (rafale) |
|----------------------|---------------|---------------------|
| enveloppes des commandes (réponses aux appelants) | rendues | **aucune** : les actions rejouées viennent du journal des actions (`PlayLog`, `commandes.md` §3.16) et n'ont pas d'appelant |
| sujets d'événements (`command.applied`, `entity.created`…) | émis s'ils ont un abonné | **aucun** ; un seul `frame.resimulated {track, from, to, steps}` à la fin de la rafale |
| publication des transformations (nœud 9) | à chaque pas | **au dernier pas de la rafale seulement** : l'image n'a besoin que de l'état final |
| **effets datés** (son, particules, vibrations : P3, P6b) | rien de plus qu'une valeur : le pas est déjà celui du segment de publication (§3.6) ; **un jeu solo ne paie aucune clé** | sous l'option `rollback` seulement, chaque effet porte une **clé** stable (identité de l'entité, sorte, rang) et la marque `resimulated` ; l'étage de sortie tient, sur la fenêtre, le **registre des effets émis** (`EffectLedger`) : même clé, rien ; clé neuve, émise en retard si elle a moins de `frame.effects.late_max_ms`, sinon jetée et comptée ; clé émise puis disparue, un enregistrement d'annulation, que le consommateur traite (un son s'éteint en fondu, P6b). Un son rejoué douze fois est le défaut classique que l'étude relève : il n'arrive pas ici |

Le relevé des appels n'est écrit qu'à la première application ; le bilan d'un pas rejoué ne
décide pas du sommeil ; aucune entrée-sortie n'a lieu dans un pas, rejoué ou non (D13). Le code
d'un effet est écrit une fois : `EffectOutbox::emit(key, value)` ; sans l'option, la clé n'est
ni gardée ni envoyée (le paramètre est ignoré par la fonction en ligne).

**Les actions de jeu à la frontière** (accord avec `commandes.md` §3.16 : l'enveloppe et la
frontière du pas disent la même chose). Au nœud 1, une étape (a′), après les commandes des
systèmes et avant celles des surfaces : les actions de jeu dont le `target_tick` est ce pas,
dans l'ordre `(target_tick, player, source, seq)`, avec les contrôles de la porte (joueur,
doublon, quota, retard), hors du budget de la frontière. **Les entrées de P2** (étape (d)) ne
sont pas un second chemin : une touche, un geste ou un manche devient une action de jeu
estampillée (la table d'association du jeu, P2 et P7), qui suit l'étape (a′) comme toute autre
(DEC-132) ; l'entrée brute ne reste qu'à l'affichage (la caméra et ce que le jeu présente en
retard, §3.12 ; l'interface) et n'entre jamais dans la simulation.

**Deux pistes appariées, en marche liée** (option `paired-tracks`, lot `frame-L9`). **Une** piste
`mirror` est appariée à une piste `authority` du même processus (DEC-168, choix du mainteneur du
2026-11-18 sur la question posée par ce design). Pourquoi une seule en P1 : un
miroir qui rejoue tout en marche liée doit avoir, avant son pas k, les actions de tous les
joueurs pour ce pas ; avec deux miroirs, chacun devrait recevoir celles de l'autre avant de jouer,
c'est-à-dire de la réplication, qui est à P9 ; et chaque miroir devrait garder ses propres
numéros de joueurs, alors que le miroir et son autorité ont la même table. Plusieurs joueurs
locaux passent donc par le seul miroir (écran partagé : les joueurs 0 et 1 dans le même monde) ;
le test local à N joueurs de P9b emploie N pistes `predicting` reliées par le transport de P9.
Ce « un » n'est pas un réglage : c'est la forme de la paire (une autorité, un miroir), une
constante de format ; P9 lèvera la limite avec les pistes `predicting`, pas avec un nombre.

- **Naissance.** `frame.pairing.create {authority?}` prend une piste qui n'a encore joué aucun pas
  et qui est en pause — par défaut la piste principale, que la façade crée au démarrage comme en
  solo (`core.md` §3.12) — et lui adjoint, au nœud S2 de la frontière de cette piste, un miroir
  neuf : un monde neuf qui reçoit la `WorldSeed` de l'autorité (`ecs.md` §3.17 ; l'autorité
  garde la sienne, celle de son rang de création, donc la même qu'un monde solo), les réglages
  `simulation` de l'autorité **imposés** (`reglages.md` §3.17), le joueur 0. Le miroir devient
  la **piste principale** (celle que visent par défaut les commandes, `commandes.md` §3.15),
  comme chez un joueur qui héberge.
- **Les actions de jeu** du joueur local vont au miroir (sa liaison par défaut) ; son nœud 1
  réserve une place dans la `PairQueue` de l'autorité, applique l'action, puis la copie **avec
  son estampille entière** (même joueur, même source, même numéro, même pas visé ; l'origine
  devient `pair_copy`) : c'est un raccourci intérieur au processus, jamais une porte d'entrée
  (`commandes.md` §3.16). L'autorité refait les contrôles de l'étape (a′).
- **Ce qui change une paire hors des actions de jeu** suit une seule règle : **au même pas dans
  les deux mondes**. Les joueurs (`play.player.add`, `play.player.remove`, envoyées à l'une
  ou l'autre piste) : la couche de paire les date au premier pas qu'aucune des deux n'a
  commencé et les dépose dans la file datée de chacune, comme les valeurs imposées des réglages
  (test `pair_player_changes_apply_same_step`). Les liaisons ne sont pas dans le monde : rien à
  apparier. Les réglages `simulation` : imposés au même pas (`reglages.md` §3.17).
- **Un niveau se charge dans une paire en pause** (DEC-169). `scene.open {into: <piste>}` dans chacune
  (`scene.md` §3.18) ; mêmes document, mêmes identités, mêmes handles. Les deux chargements
  finissent quand ils finissent ; l'ordre n'importe pas **parce que la paire est en pause** :
  `frame.resume` sur une piste de la paire ne reprend la paire que si les empreintes par
  composant des deux mondes sont égales (`fingerprint_components`, `ecs.md` §3.17), sinon il
  rend `frame.pairing_out_of_step` avec les types qui diffèrent (la pause d'un groupe arrête
  ses pistes au même pas : un écart est un chargement pas fini dans l'une, qu'on attend, ou une
  vraie divergence). Ce contrôle tourne au nœud S2 du lot de service de l'autorité, les deux
  pistes en pause, donc sans lot en vol : les deux mondes lui sont prêtés en lecture, jamais
  sur le thread du conducteur ; il coûte un parcours des types des deux mondes, proportionnel à
  leur taille, une fois par reprise `[à mesurer : bench/session-solo, partie « accord »]` ; le
  niveau entre
  donc au pas 0 des deux mondes (test `pair_resumes_only_when_worlds_match`). Sur une paire en
  marche, `scene.open` vers l'une de ses pistes est refusé, et de même une édition dont le
  document est projeté vers elle (`scene.pair_running`, `scene.md` §3.18 ; tests
  `pair_load_refused_while_running`, `pair_edit_refused_while_running`), puisque rien ne ferait
  entrer le niveau ou l'édition au même pas dans les deux mondes : chaque piste applique un
  paquet de projection à son propre pas, et le miroir est en avance ; la commande qui le permettrait est à P9 (chargement daté :
  DEC-169, choix du mainteneur du 2026-11-18, qui sert aussi au joueur qui rejoint une partie en
  cours).
- **Marche liée.** Un lot part entier (jusqu'à J pas) : la règle se dit donc par lots, et en
  **pas**. **J est celui de l'autorité** (`frame.sim.max_ticks_per_job@<autorité>`, lu par le
  crochet à chaque décision, pour les deux pistes) ; la `PairQueue` est réservée à la naissance
  du miroir avec ce J : si on le monte en cours de partie, la file ne grandit pas, et une action
  qui n'y trouve plus de place est refusée avant d'être appliquée (`play.pair_queue_full`) —
  jamais une divergence ; on le change sur une paire en pause pour que la file suive (elle est
  alors réservée de nouveau). **Une seule horloge** : les pas dus de la paire sont ceux du
  miroir, la piste principale, celle du joueur ; l'autorité n'a pas de pas dus à elle, elle joue
  ce que le miroir a fini (règle (a)). Les réglages d'horloge de l'autorité (`frame.time_scale`,
  `frame.clock_mode`) reçoivent les valeurs du miroir, **imposées** par le même mécanisme que les
  réglages `simulation` (`impose`, `reglages.md` §3.17, posé par le crochet de réglages du nœud
  S1 quand une version du miroir est déposée) : les écrire sur l'autorité rend
  `setting.imposed_by_authority`, avec le miroir pour piste qui impose, au lieu de les brider en
  silence (REG-14) ; la cadence `frame.sim.rate_hz`, réglage
  `simulation`, est celle de l'autorité, imposée au miroir (`reglages.md` §3.17). Notons M le dernier pas fini du miroir, A celui de
  l'autorité, et l'avance M − A. Le crochet de piste de la paire (`TrackHook`, lot `frame-L2`)
  décide, avant chaque **lot de pas** de chacune des deux pistes (un lot de service n'est pas
  concerné, et un lot n'a jamais zéro pas) :
  - **(a) l'autorité** ne lance un lot que de pas que le miroir a déjà finis : au plus
    min(J, M − A, pas dus) pas ; si M = A, elle répond « pas encore » ;
  - **(b) le miroir** ne lance un lot que si l'avance reste bornée : au plus min(J, 2J − (M − A),
    pas dus) pas ; si M − A = 2J, il répond « pas encore ». L'avance ne dépasse donc jamais 2J
    pas, rattrapage compris, et c'est ce qui borne la `PairQueue` (`commandes.md` §9.4 : 2J + 1
    pas d'actions par voie) ;
  - **(c) « pas encore »** (`LotChoice::NotYet { wake_on }`) n'est pas un lot : le conducteur ne
    lance rien pour cette piste et **redemande au crochet à la fin de chaque lot de pas de
    l'autre piste** (`wake_on`) ; aucune attente ne s'accroche à un lot qui n'est pas lancé, et
    `run_graph_after` n'est pas employé ici.

  **Pourquoi la paire ne peut pas se bloquer.** Si l'autorité attend, c'est que M − A = 0 ; alors
  2J − (M − A) = 2J ≥ 1 et le miroir peut jouer, dès que des pas sont dus. Si le miroir attend,
  c'est que M − A = 2J ≥ 1 ; alors l'autorité a au moins un pas fini à jouer. Les deux ne peuvent
  donc jamais attendre en même temps, et chacune est réveillée par la fin d'un lot de l'autre.
  Compter en pas, et non en lots, est nécessaire : avec la règle « le lot n + 1 du miroir attend
  la fin du lot n − 1 de l'autorité », des lots d'un pas chez le miroir et un seul gros lot de
  rattrapage chez l'autorité laissent l'autorité sans pas à jouer pendant que le miroir attend
  un lot de l'autorité qui ne viendra pas. En solo, rien de cela : le conducteur lit un pointeur
  de crochet nul, par lot. Test `pair_lockstep_never_deadlocks` (§12). L'autorité applique
  donc chaque action à son pas visé (`late_by` = 0), et les mondes, mêmes systèmes, mêmes
  actions dans le même ordre, même graine, restent égaux : c'est ce que vérifie l'accord solo
  contre pistes appariées (§12). La marche liée coûte le parallélisme entre les pistes, accepté :
  elle ne sert qu'à l'hébergement local, au test et à la preuve, jamais au jeu solo livré.
- **Pause, pas à pas, reprise** (DEC-136 ; règle générale des groupes, lot `frame-L6`). En marche
  liée, le miroir est en avance. `frame.pause` sur une piste d'un groupe fixe un **pas d'arrêt
  commun** k : le plus avancé des pas déjà commencés dans le groupe (en général le pas en cours
  du lot du miroir). L'arrêt a lieu à la frontière qui suit le pas k : un lot du miroir en cours
  y est coupé (son graphe n'est pas réarmé au-delà de k) ; l'autorité, elle, joue jusqu'à k par la
  règle (a), qui ne la bloque pas puisque le miroir finit k ; puis chacune s'arrête ; la réponse
  attend que toutes soient arrêtées (`pending`), et le sujet `frame.paused` porte le pas commun.
  `frame.step {steps}` sur une piste d'un groupe en pause avance **tout le groupe** de `steps`
  pas, dans l'ordre de la marche liée, et rend le pas commun atteint ; il n'existe pas de pas à
  pas d'une seule piste d'un groupe. `frame.resume` reprend tout le groupe depuis le pas commun.
  Les pistes d'un groupe en pause sont donc toujours au même pas : si leurs empreintes
  diffèrent, c'est qu'un chargement n'est pas fini dans l'une (on peut réessayer quand il le
  sera) ou que les mondes ont divergé (les types qui diffèrent le disent). Test
  `pair_pause_step_resume_stays_matched` (§12).
- **Fin.** `frame.pairing.destroy` retire le miroir et rend la piste principale à l'autorité ;
  ce que le miroir avait de propre (rien, si la paire est restée égale) est perdu : commande
  destructrice (classe `destroy`, essai à blanc, confirmation, PIL-9) ; sans retour par nature
  quand la paire a divergé : elle porte la marque « ne peut pas être annulée » de DEC-270
  (amendements 23 et 24 ; `commandes.md` amendement 43, point 67).
- **Ce que P9 y branche, sans second chemin** : à la place de la copie typée, le format du fil et
  le simulateur de conditions (latence, pertes, gigue, à graine fixe), passés par la porte ; à la
  place du miroir en marche liée, une piste `predicting` qui se corrige par resimulation, et
  autant de clients que voulu. DEC-168 en fixe l'exigence : deux ordinateurs jouent ensemble
  sans serveur externe, en réseau local ou en connexion directe — l'un héberge (rôle `host`,
  `core.md` §3.12 : l'autorité de cette paire, et son transport ouvert à l'autre). L'étude conseille que la boucle locale passe par la même
  sérialisation que le réseau (`docs/references/etude-multijoueur.md`, « Le serveur : le
  créer ») : ce format est celui de P9 ; P1 n'en écrit pas un second (D12).

**La resimulation par rafales** (option `rollback`, lot `frame-L9`, pour une piste `predicting`).

**Une piste devient `predicting`** par `frame.resim.enable {track, scope?, window_ms?, dry_run?}`,
exécutée au lot de service de la piste : la session donne à la piste une fenêtre
(`ecs.rollback.window_ticks@<piste>`, par défaut celle que dérive `command.play.max_lead_ms`),
la piste prend le rôle `predicting`, et son journal des actions (le `PlayLog` de `commandes-L1`,
tenu par `frame-L9`) commence à ce pas, qui est le premier plancher. `frame.resim.disable`
rend la piste à son rôle d'avant et libère sa fenêtre. **Rendre une piste `predicting` ne change
rien à ce que fait le jeu** : le graphe du pas reste le même (le filtre des entités `Predicted`
ne s'y ajoute que dans un monde dont l'autorité est sur une autre machine, `ecs.md` §3.17.1) ;
seuls s'ajoutent la photo de chaque pas et le journal. `frame.resim.enable` est **refusée sur une
piste d'un groupe** (`frame.resim_in_group`) : un miroir qui prédit et se corrige est la forme
de P9, et une autorité qui reviendrait en arrière désaccorderait son miroir. En P1, c'est ainsi qu'un agent, un test
ou `bench/resimulation` obtient une piste qui prédit ; en P9, la connexion d'un client fait de
même. **La règle du journal** est la même pour tous : une piste `predicting` tient un journal sur
sa fenêtre, une piste d'un autre rôle n'en tient aucun ; `frame.resim.run` et
`frame.rollback.restore` ne valent que pour une piste `predicting` (`frame.no_rollback_window`
sinon). Ce qui revient en arrière est ce que le monde photographie, et c'est exactement ce que
la rafale rejoue ; **la portée** se choisit à `frame.resim.enable` (`ecs.md` §3.17.2) :

| Portée (`scope`) | Pour qui | Ce qui revient et se rejoue |
|------------------|----------|-----------------------------|
| `all` (défaut d'une piste dont l'autorité est locale, `Predicting { authority: None }` : rembobiner une partie, DEC-132) | une partie solo, un agent, un test | **toute entité qui porte un type `predicted`**, celles qui naîtront comprises, sans aucun bit par entité : ses types `predicted`, sa structure (naissances et destructions défaites), et les ressources `predicted` ; le graphe de resimulation fait tourner tous les systèmes `predicted`, sans filtre, sur toutes ces entités |
| `marked` (celle d'un client de P9, `Predicting { authority: Some(..) }` ; admise en P1 pour les tests et les agents qui la demandent) | un client qui prédit | les seules entités qui portent `Predicted` (commutateur basculé par `component.enable` et `component.disable`, `ecs.md` §9), leurs types `predicted` et leur structure ; la rafale ne voit qu'elles ; une entité non marquée n'est ni remise ni rejouée (test `resim_on_unmarked_track_is_identity`) |

En portée `all`, un retour est exact pour tout ce qui est `predicted` ; les types non prédits (le
rendu, l'interface, ce qui est local) ne reviennent pas et leurs systèmes ne sont pas rejoués,
puisque les rejouer sur un état non remis appliquerait deux fois leur effet. D'où **la règle de
la portée `all`**, qui sépare exactement ce qui est remis et rejoué de ce qui ne l'est pas
(`ecs.md` §3.17.2), lue sur les descripteurs des systèmes, sans rien coûter à un pas :

1. un système non `predicted` n'écrit aucun type `predicted`, ni en valeur ni en structure : un
   écrivain structurel (`DeferredWriter`) dit les types qu'il crée, ajoute ou retire et les
   entités qu'il peut détruire (`ecs.md` §3.8) ; celui qui ne les dit pas compte comme les
   touchant tous ;
2. un système `predicted` n'écrit que des types et ressources `predicted`, ou des sorties datées
   et dédoublonnées : un effet (`EffectOutbox`, son registre le dédouble), un sujet (aucun n'est
   émis pendant une rafale), une commande envoyée (rejouée par l'étape (a)) ;
3. une entité née d'un système `predicted` est suivie même si elle ne porte aucun type
   `predicted` (le journal de structure sait quel système l'a fait naître) : un retour la retire,
   la rafale la refait naître une fois.

La règle est vérifiée à `frame.resim.enable` **et à chaque compilation d'un graphe de la piste
tant qu'elle prédit** (un module allumé, un système ajouté) : le crochet de piste la reçoit
(`TrackHook::validate_graph`, `frame-L2`, appelé par `frame-L3` à la compilation, hors de la
frame) ; un graphe qui la viole n'est pas installé, et le changement qui l'a demandé est refusé
avec `frame.resim_unpredicted_writer`, qui nomme les systèmes et ce qu'ils touchent (on rend
d'abord la piste ordinaire par `frame.resim.disable`, ou on déclare les systèmes). Au point
d'application, dans un monde en portée `all` seulement, un enregistrement différé qui sort de ce
que son système a déclaré est refusé et compté : c'est le contrôle des enregistrements du nœud de
plan (`RecordCheck`, point d'accroche d'`ecs-L5`, lu une fois par application), que `ecs-L10`
branche (`ecs.md` §3.17.1). Un jeu qui veut
rembobiner sa partie déclare donc `predicted` ses types et ses systèmes de jeu ; il n'a rien à
marquer. Le coût n'existe qu'avec l'option `rollback` et sur une piste rendue `predicting`
(tests `rewind_all_scope_restores_births_and_deaths`, `resim_rejects_unpredicted_structural_writer`,
`resim_rejects_predicted_writer_of_local_type`, `resim_spawn_by_predicted_system_not_duplicated`,
`resim_check_reruns_on_recompile`, §12).

**Rembobiner en une commande** (DEC-132, PIL-6). Dans un build qui a l'option `rollback`, le
réglage de session `frame.rewind.from_start` (faux par défaut ; posé au lancement de l'hôte, par
`--set` ou par le profil de lancement, puisqu'il agit à la naissance de la piste principale) fait
naître la piste principale `predicting`,
portée `all`, dès le pas 0 : `frame.rollback.restore {tick}` suffit alors seul, pour tout pas de
la fenêtre. `frame.resim.enable` est **refusée** sur un monde où aucun type `predicted` n'est
inscrit (`frame.resim_nothing_to_track`, avec la page du manuel) : rien n'y reviendrait.
`frame.rollback.restore` rend ce qu'il a remis : entités, lignes, naissances défaites,
destructions rendues, ressources ; un retour qui n'a rien remis le dit (`restored: 0`). La
position monde revient avec le reste (`GlobalPlacement` est `predicted`, `ecs.md` §14, L7) :
après un retour sur une piste en pause, `entity.get` montre un `GlobalPlacement` qui découle du
`Placement` remis (test `rewind_keeps_world_position_coherent`). **On ne revient jamais avant un
chargement** : le plancher monte au pas de la dernière application d'un lot d'origine `Service`
(`BatchOrigin`, `ecs.md` §3.8 : ce qu'applique le nœud S4 d'un chargement de scène), parce que
l'état du service de scène, qui n'est pas dans le monde, ne reviendrait pas avec lui ; un retour
plus ancien rend `ecs.rollback_before_load`, avec le pas du chargement et le service (test
`rewind_before_load_refused`). Un lot du jeu (origine `World` : un préfabriqué, une vague
d'ennemis) ne fait rien monter : un retour le défait, la rafale le refait. Le
chargement daté de P9 (DEC-169) pourra revoir cette règle. La page
`docs/manual/rewind.md` (lot `frame-L9`) dit qu'un jeu se rembobine par ce qu'il déclare
`predicted`, que tout système qui écrit un type `predicted` doit l'être aussi (la physique de
P5 comprise, puisqu'elle écrit `Placement`), qu'on ne revient pas avant un chargement, et
qu'une partie éditée en direct ne se rembobine pas avant sa dernière édition (chaque paquet de
projection ou édition de la scène fait monter le plancher, `ecs.md` §3.17.2).

- La piste a un **troisième graphe**, le **graphe de resimulation**, compilé hors de la frame
  comme les deux autres (§3.4), **lié et installé par S6** comme le graphe de pas (aucune rafale
  n'est en vol : le monde de la piste est dans l'entrée du lot de service), ou **lié par S2** pour
  une piste qui naît `predicting`, puis installé par le conducteur au retour du lot avec ses deux
  autres graphes ; un changement du jeu de modules le recompile et S6 le remplace au même point
  de service que le graphe de pas. `frame.resim.enable` rend `pending` et **attend le point de
  service suivant** la compilation de ce graphe : la piste ne devient `predicting` qu'une fois son
  troisième graphe installé ; `disable` le retire au point de service suivant (amendement du
  2026-11-19, qui donne au troisième graphe son lieur et son installeur) ; graphe : nœud 1 qui ne prend que les actions du journal de la piste
  (`replay_logged_inputs`) et rejoue l'étape (a) des commandes des systèmes ; les seuls systèmes
  `predicted`, dont les requêtes ne voient, en portée `marked`, que les entités `Predicted`, et
  en portée `all` toutes les entités (`ecs.md` §3.17) ; **la phase `react` et son point
  d'application**, comme dans le graphe du pas : la propagation des placements y tourne
  (`#[system(predicted)]`, `ecs.md` §14, L7), si bien qu'au pas k + 1 rejoué les systèmes lisent
  la position monde de la fin du pas k rejoué, exactement comme au premier passage ; les autres
  points d'application ; les nœuds de photo ; le bilan, qui réarme sans décider du sommeil ; pas
  de nœud de lecture ; la publication au dernier pas seulement.
- **Après un retour, la publication est une téléportation.** La première publication qui suit
  une rafale ou un `frame.rollback.restore` met le bit de téléportation sur chaque entité dont
  une ligne a été remise (§3.9) : l'image saute au nouvel état, sans interpoler entre l'ancienne
  valeur et la nouvelle (test `rewind_publishes_a_teleport`).
- Un **lot de rafale** : son entrée possède le monde et la demande `{depuis N}` ; son premier
  nœud exclusif appelle `World::rollback_to(N)` et ramène l'horloge de la piste à N ; puis le
  graphe se réarme jusqu'au pas courant, sans repasser par le conducteur ; bande `Urgent`
  (`ordonnanceur.md` §3.22).
- **Budget** : `frame.resim.budget_permille` du pas nominal par rafale. Une rafale estimée plus
  longue (pas à rejouer × coût d'un pas rejoué, appris sur cette machine) est **étalée** sur
  plusieurs lots, la piste montrant entre-temps sa dernière publication (test
  `resim_spreads_over_lots`) ; le retard est compté (`frame.resim.spread`) ; au-delà de la
  fenêtre, le retour est refusé par le monde (`RollbackTooOld`) et P9 prend l'état complet.
  Cible à 120 pas par seconde : une rafale de 24 pas d'un ensemble prédit de 2 000 entités tient
  dans la moitié d'un pas, 4,2 ms `[à mesurer : bench/resimulation]`.
- Qui la déclenche : P9, quand l'état reçu diffère de la prédiction ; en P1, la commande
  `frame.resim.run` (tests, agent), sur une piste rendue `predicting` — et le test de base :
  revenir en arrière puis rejouer les mêmes actions redonne le même monde
  (`resim_without_change_is_identity`, §12).

**Rembobiner une partie** (option `rollback`, DEC-132 : une IA qui teste un jeu veut revenir en
arrière pour essayer autre chose). `frame.rollback.restore {track, tick}` ramène, dans un lot de
service de la piste, le monde au pas `tick` (`World::rollback_to`), **l'horloge** de la piste au
même pas (nouvelle ancre, comme à une reprise), et **le journal des actions** à ce pas (les
actions appliquées après sont perdues) ; les actions encore datées dans la table d'attente sont
gardées et s'appliqueront à leur pas. Ce que la piste a joué après `tick` n'est pas perdu : ses
actions sont gardées en une branche abandonnée, que `frame.rollback.replay` rejoue à l'identique
tant que le pas du rembobinage est dans la fenêtre de retour (amendement 24 point 1, DEC-270) ; la
commande reste **destructrice** (classe `destroy`, essai à blanc, relevée ; un agent l'obtient par
`--grant`, `commandes.md` §3.9.2). Dans un jeu solo, elle n'existe que dans un build qui a
l'option `rollback` (un build de développement), sur la piste principale rendue `predicting`
par `frame.resim.enable` ; un jeu solo livré ne l'a pas.

**Ce qui n'est pas ici, et où il ira.** Le **lissage des corrections** : l'état affiché est déjà
séparé de l'état simulé (l'image ne lit que la publication, §3.9) ; P9 y ajoutera un canal de
publication du décalage de correction, résorbé à l'étage de sortie par le même fondu que la
présentation tardive (`frame.late.blend_ticks`, §3.12). Le **délai d'entrée** qu'un client
choisit : un `target_tick` en avance, que la table des actions datées de `commandes.md` §3.16
sert déjà. L'**ajustement de l'horloge** du client par rapport au serveur : P9, par l'échelle de
temps (`frame.time_scale`, qui ne règle que l'heure de départ des pas, §3.3).

**La cadence de simulation n'est pas la cadence d'envoi.** Le gabarit du pas réserve une phase
`send`, après la publication : vide en P1, elle n'a aucun nœud (un module absent n'a pas de
nœud, §3.2) et ne coûte rien. P9 y placera son nœud d'envoi, qui ne joue que tous les k pas
(`net.send.rate_hz`, son réglage) en lisant les marques de ligne depuis son dernier envoi
(`ecs.md` §3.13) : un serveur peut simuler à 120 et envoyer à 30, sans rien changer ici.

**Tout le code des options vit dans `frame-L9`** (pour qu'aucun lot n'appelle ce qui naît après
lui). Les lots du socle de la boucle ne posent que des **points d'accroche génériques**, qui ne
savent rien des options et ne coûtent rien quand rien ne s'y branche :

| Lot | Point d'accroche | Coût sans rien de branché |
|-----|------------------|---------------------------|
| `frame-L1` | le rôle de la piste (`TrackRole`) ; le **groupe** d'une piste (`TrackGroup` : des pistes mises en pause et reprises ensemble, avec un contrôle facultatif avant la reprise) | un champ, vide |
| `frame-L2` | un **crochet de piste** (`TrackHook`) : avant de lancer un lot de pas, le conducteur lui demande quel graphe de la piste jouer et combien de pas au plus (`LotChoice::Run`), ou « pas encore » (`LotChoice::NotYet { wake_on }`), auquel cas il ne lance rien et redemande à la fin de chaque lot de pas de `wake_on` ; à chaque compilation d'un graphe de la piste, hors de la frame, `frame-L3` lui soumet les descripteurs du graphe (`validate_graph`), et un graphe refusé n'est pas installé ; une piste peut avoir plus de deux graphes | une comparaison à un pointeur nul par lot |
| `frame-L3` | des **variantes du gabarit**, choisies à la compilation du graphe (`StepVariant`) : une source des actions du nœud 1 (les surfaces, ou une source fournie), des nœuds parallèles placés à côté de la publication, un bilan qui ne décide pas du sommeil, une publication au seul dernier pas d'un lot ; un **crochet de frontière** (`BoundaryHook`) que le nœud 1 appelle avant d'appliquer une action de jeu (il peut la refuser : c'est là que la `PairQueue` réserve sa place), après l'avoir appliquée (copie vers l'autorité, journal des actions), et pour une commande qui change les joueurs d'un monde (la paire la date dans les deux files) ; un **crochet de réglages** au nœud S1 (`SettingsFanout`), appelé quand S1 dépose une version pour la piste (la paire y impose les mêmes valeurs au miroir, au même pas, par `impose` de `reglages.md`) | rien dans un pas : le graphe ordinaire est celui d'aujourd'hui ; une lecture d'un `Option` par action et par version déposée |
| `frame-L6` | `frame.pause` fixe un pas d'arrêt commun au groupe (le plus avancé des pas commencés), chaque piste joue jusqu'à lui ; `frame.step` avance tout le groupe ; `frame.resume` reprend tout le groupe depuis le pas commun, après son contrôle (`frame.pairing_out_of_step` s'il refuse) ; `frame.status` dit le rôle et le groupe | un groupe d'une piste : aujourd'hui |

`frame-L9` y branche, sans toucher les fichiers de ces lots, la marche liée (un `TrackHook`), la
copie des actions et le journal (un `BoundaryHook`), les joueurs au même pas (le même), les
valeurs imposées (un `SettingsFanout`), la reprise de la paire et son contrôle d'empreintes (un
`TrackGroup`), les rafales (un `TrackHook` et une `StepVariant`), les nœuds de photo d'`ecs.md`
et le registre des effets ; il possède aussi `EffectOutbox` et ses deux formes, et il **tient le
`PlayLog` de `commandes-L1`** (le type est à `commandes-L1`, ses instances à `frame-L9`).

**Ce que cela coûte, et à qui.** Le jeu solo : rien (ni l'option `paired-tracks`, ni l'option
`rollback`, ni clé d'effet) ; une comparaison de pas par action à la frontière, comptée avec la
porte (`commandes.md` §3.16) ; `bench/session-solo` le vérifie `[à mesurer]`. Le serveur : rien de
plus qu'une piste par canal. L'hôte apparié : le miroir, la copie des actions, la marche
liée. Le client : la photo de chaque pas (`ecs.md` §3.17) et les rafales.

**Ce qui reste à P9 et P9b.** Le transport, le format du fil, le simulateur de réseau, la
correction des clients distants, l'ajustement de l'horloge du client, le lissage des
corrections, le nœud d'envoi, les identités provisoires (P9) ; le programme serveur sans fenêtre,
les canaux comme pistes d'un même processus et leur cycle de vie, le test local à N joueurs
(P9b). Tous se branchent sur les rôles, la phase `send`, le graphe de resimulation et la porte
unique de cette section.

### 3.16 Seconde passe : le temps du film, les horloges dirigées, plusieurs sorties, le rythme par plateforme, les familles à budget, le débogage

Ce que la seconde passe d'amendement (2026-11-18) ajoute à la boucle : DEC-181 et l'étude
`etude-usages-hors-jeu.md` §9.3 ; l'étude verrouillée `etude-p1-ordonnanceur-frame.md` (§4, lots
de la boucle) et DEC-154 ; l'étude `etude-affichage-latence.md` §7 ; DEC-173 ; les études des PNJ,
de la physique, de l'animation, du débogage et du son ; la règle d'or (DEC-142, DEC-148).

**1. La cadence rationnelle (DEC-181).** `frame.sim.rate_hz` et `frame.output.rate_hz` prennent
une `Rate` (`core.md` §3.13) : `120` comme avant, ou `24000/1001`, `30000/1001`, `60000/1001` pour la
télévision et le film. La formule de l'instant d'un pas (§3.3) reste exacte et de même coût ; la
seule différence est un `den` qui n'est plus toujours 1. Sans cela, une séquence à 30 images par
seconde jouée contre une vidéo à 29,97 dérive d'environ 108 images par heure. Le reste suit sans
changer de forme : `SimStep` se calcule depuis la `Rate` ; les défauts `auto` qui lisent la cadence
(`max_ticks_per_job`) prennent sa valeur exacte ; le relevé d'un rejeu écrit la `Rate`. Banc
préparatoire **`prep-temps-rationnel`** (avec `core.md`), test `rational_rate_never_drifts`.

**2. Le mode image par image, `lockstep` (DEC-181).** Pour rendre un film, une ferme de calcul ou
une capture, chaque image doit être la même à chaque lancement, quel que soit le temps qu'elle a mis
à se calculer. En `lockstep` : le conducteur joue **N pas par image** (`frame.lockstep.substeps`),
puis lance l'image, puis **attend la fin de l'étage de sortie** (en P1, l'étage d'essai ; en P2, la
fin GPU rapportée) avant de jouer les pas suivants. Rien n'est sauté, rien n'est rattrapé, aucun
temps n'est abandonné ; D n'est pas mesuré et l'instant de l'image k est **exact** : la fin du pas
N·k, α = 1. La sortie est une **fonction pure du numéro d'image** : ni l'horloge, ni le nombre de
workers, ni la durée d'une image n'y entrent. Pour que N soit entier, la cadence de la piste vaut
**N fois la cadence de la sortie** pendant ce mode (`auto` : l'entier le plus proche du rapport entre
la cadence du projet et celle de la sortie, au moins 1 ; une sortie à 24000/1001 avec un projet à
120 donne 5 pas par image, soit une piste à 120000/1001) ; la cadence imposée se lit dans
`frame.status` et s'écrit au relevé. Le mode exige un étage de sortie (`frame.lockstep_needs_output`
sinon). Une image qui demande plusieurs instants, pour le flou de mouvement d'un obturateur, les
prend aux fins des pas qu'elle couvre (point 4). **Le délai entre la fin de l'étage de sortie et le pas
suivant n'a pas de budget, il se publie** (`frame.status`, `prep-image-par-image`) : ce mode sert au
rendu hors temps réel, où l'exactitude passe avant la cadence (recommandation de la fiche, retenue).
Banc préparatoire **`prep-image-par-image`**
(étude, B2 ; fiche écrite, banc pas écrit), test `lockstep_output_is_a_function_of_image_number`.
**À trancher par la mesure (TM-F3, §13)** : *défaut* : le cycle `lockstep` tel qu'il est écrit ici,
codé par `frame-L2` sans attendre le banc (DEC-223) ; *banc* : `prep-image-par-image` ; *règle* : une
vérification, non une comparaison : empreintes identiques au bit près, aucune image sautée, aucun temps
abandonné, aucun instant d'obturateur sans ses deux états ; un seul écart est un défaut de la forme du
cycle, corrigé par amendement ; le délai et la mémoire gardée sont publiés sans seuil. Le test
`lockstep_output_is_a_function_of_image_number` (`frame-L7`) prouve déjà le conducteur réel.

**3. L'horloge dirigée de l'extérieur, `external` (DEC-181, étude du son).** Une carte de
synchronisation (genlock), un code temporel de diffusion, une horloge de réseau de précision, le
runtime d'un casque (qui donne l'heure d'affichage prévue de chaque image) ou l'**horloge du son**
peuvent dire quand une image ou un pas est dû. Une seule porte pour tous : le trait
`ExternalClockSource`, rempli par un module, qui tourne sur un **fil « périphérique »** de
l'ordonnanceur (`ordonnanceur.md` §3.23, point 6, classe `peripheral_clock`) et pousse chaque
battement (`ExternalTick` : l'instant monotone, et s'il les connaît, le numéro d'image, le code
temporel, une `WallTime`, l'heure d'affichage prévue) dans un anneau à un producteur, puis réveille
le conducteur. **Le format du code temporel vient de la source qui le porte** :
`ExternalClockSource::timecode_format` (la cadence et les images sautées, `TimecodeFormat` de
`core.md` §3.13) se lit une fois, à l'inscription, et s'écrit au relevé ; le `Timecode` d'un
`ExternalTick` se lit dans le format de l'`ExternalClockSource` qui l'émet. C'est la même règle que la
date de commande de `commandes.md` (`Timecode { source: TimeBaseName, at, format }`, le format venant de
la source nommée) : la source s'inscrit comme base de temps sous son nom (`TimeBase::name`), et son
`TimeBase::timecode_format` rend ce même format. Un signal qui change de format (un code audio passé de 25 à 30 images) est une
perte de la source puis une nouvelle inscription, jamais un changement en silence. En `external`, le conducteur ne lit plus l'heure pour décider : l'ancre réelle de la
piste suit les battements (§3.3), les pas dus jusqu'au battement partent, et l'image part au
battement. **Perdre la source n'arrête rien** : sans battement pendant `frame.clock.external_timeout`
(une durée dérivée de la cadence de la source), la piste repasse en `realtime`, `frame.clock_source_lost`
est émis et `frame.status` le dit ; elle reprend la source à son retour (`frame.clock_source_restored`).
En P1, seule une source d'essai existe, poussée par les tests ; les autres viennent avec leurs
appareils (P2, P9c), **bloquées et visibles là où le matériel manque** (DEC-142). **L'horloge du
son** (étude `etude-audio.md` §4) passe par la même porte : un jeu de rythme ou un montage peut faire
diriger la boucle par elle ; dans un jeu ordinaire, elle ne dirige rien, et le module du son (P6b)
**corrige la dérive entre l'horloge du son et celle des images sur le début des sons** (il avance ou
retarde le départ d'un son), **jamais en rééchantillonnant la sortie en jeu** (banc B-AUD-10 de
l'étude). Une source qui porte un code temporel **s'inscrit aussi comme base de temps** (`TimeBase`, le trait de
`commandes.md` §3.16) : une commande datée sur le code temporel d'une séquence ou d'un plateau est
appliquée au pas où ce code tombe, le dernier pas qui commence au plus à son instant (`tick_at`, par
`Rate::index_at_ns` de `core.md` §3.13 ; §3.3). Tests : `external_clock_drives_steps`,
`clock_source_loss_falls_back_visibly`, `timecode_source_is_a_time_base`.

**4. L'extraction à un instant donné, et plusieurs instants par image (DEC-181).** L'interpolation
(§3.9) prend un **instant** exact en entrée (`CpuInterpolation::sample_at`, un `SimInstant`, ou un
`RationalTime` d'une séquence converti exactement), pas seulement α et « le dernier état » ; et une
image peut en demander plusieurs (`sample_many`, pour l'obturateur d'une caméra de cinéma ou la
profondeur de champ par accumulation). L'instant doit tomber entre deux états publiés : en
`lockstep`, la publication de **chaque** pas d'une image est gardée (l'index des segments par pas,
§3.6), donc chaque instant de l'obturateur a ses deux états voisins ; ailleurs, un instant hors des
états gardés est refusé (`frame.instant_not_kept`), jamais deviné. P3 reçoit de même une liste
d'instants pour la carte graphique. **Plusieurs vues** (deux yeux d'un casque, les tuiles d'un mur
d'images) ne relisent pas le monde : l'extraction le lit **une fois par pas**, et chaque vue rend ses
positions relatives à sa caméra à partir de la même publication (le contrat de vue d'`ecs.md`). Test :
`publish_reads_world_once_for_n_views`. Tests : `sample_at_instant_is_exact_between_steps`,
`shutter_instants_use_kept_steps`.

**5. Plusieurs étages de sortie (DEC-181).** Un écran à 120 Hz, un mur d'images à 60, un casque à
90, un flux vidéo à 24 : `FrameConductor::add_output_stage(name, stage)` remplace l'étage unique ;
chaque étage a sa cadence, son D, son cas `auto`, son état. Ses réglages prennent la **portée
`output`** de `reglages.md` : l'adresse `nom@output:<étage>` (`frame.output.rate_hz@output:wall`), et
l'étage principal `main` se lit sans adresse ; un étage applique la version de réglages de sa
portée au début de chaque image. Le verrouillage de phase (§3.9) ne se fait
que sur un étage, le **maître de phase** (`frame.output.phase_master`, réglage de portée `global` qui
contient un nom d'étage, `main` par défaut ; un nom qui ne désigne aucun étage vivant fait prendre
`main`, et `frame.status` le dit avec le sujet `frame.phase_master_fallback`) ; les autres
interpolent. La période visée donnée à l'ordonnanceur est la plus courte des étages actifs. En P1,
l'étage d'essai peut être pris deux fois, à deux cadences. Test : `two_output_stages_keep_their_rates`.

**6. Le rythme des images, par plateforme (T-LAT-8, T-CPU-21, DEC-154 ; étude
`etude-affichage-latence.md`).** Trois crochets, sans code de plateforme en P1, pour que P2
n'amende pas ce design :
- **`PresentationClock`** (§3.9, §4) : cadence et plage, heure d'affichage visée, fin GPU de l'image
  précédente, heure réelle rapportée, génération d'images en marche ou non, image prête qui peut
  partir tout de suite (`may_follow_sim`). D se mesure sur elle en P2 ; en P1, l'étage d'essai en
  donne une simulée.
- **`PacingMarkers`** : des marqueurs posés **toujours**, même éteints (un test de pointeur nul),
  au début et à la fin de la simulation, de la préparation du rendu et à la présentation ; les outils
  de faible latence des fabricants (module `vendor_latency`, P2, par le pilote seulement, DEC-156)
  et notre propre pilote de rythme s'y branchent. Réglages `frame.pacing.markers` et
  `frame.pacing.vendor_sleep` (`off`, `auto`).
- **Le cas `follow_sim`** du mode `auto` (§3.9).
Les écrans de 240 à 480 Hz sont lus, sans plafond en dur (§3.14).

**7. L'attente précise, par plateforme (T-CPU-17, DEC-154).** `ConductorWaiter` rend en plus **sa
précision mesurée** (retard p99 et p99,9 de ses réveils sur une fenêtre glissante), que
`frame.status` donne (`waiter_precision_is_reported`). Les chemins :

| Plateforme | Attente du conducteur | Repli | État |
|------------|-----------------------|-------|------|
| macOS, iOS, iPadOS | `ParkWaiter` : sémaphore de libdispatch, délai relatif (§3.5) | — | mesuré par `prep-frame-attente` (Q-W1) |
| Linux, Android | `ParkWaiter` : futex ; la marge de minuterie du thread du conducteur se règle (`frame.wait.timer_slack_ns`, posée par l'ordonnanceur, `AttachedThread::set_timer_slack`, `rustix`, sûre) | marge du système | conçu ; partie Linux de `prep-frame-attente` (B1) écrite, jouée dès qu'une machine existe |
| Windows | **minuteur haute résolution réveillable** : un minuteur à haute résolution et un événement attendus ensemble ; appels `unsafe`, dans la crate-frontière de la plateforme de P2 (dossier ci-dessous, §10) | **`HelperSleepWaiter`**, écrit en P1, sûr : deux threads d'aide, créés par l'ordonnanceur (`spawn_dedicated`, déclarés `Sleeping`), dorment par `std::thread::sleep`, qui prend un minuteur à haute résolution depuis Windows 10 1803, et réveillent le conducteur par `unpark` ; le conducteur dort par `park()` sans délai. Deux threads par défaut (`frame.wait.helper_threads`), pour qu'une échéance avancée trouve toujours une aide libre ; un réveil de plus par échéance, mesuré | repli : conçu, compilé et testé par la CI de Windows ; minuteur réveillable : P2, B1 Windows |
| Web | la page rythme (P8b) | — | P8b |
| Xbox, PlayStation | celle du kit ; sous Xbox, à défaut, comme Windows (`helper_sleep`, puis le minuteur réveillable) | `ParkWaiter` | non vérifié |

Défaut : `frame.wait.method`, dérivé du système (une seule règle, celle du §9) : `helper_sleep` sous
Windows et Xbox tant que la crate-frontière n'existe pas, `park` partout ailleurs. Règle de B1 (étude, §6) : si le retard p99 reste sous 250 µs sans
dérive, l'attente seule suffit ; sinon l'attente propre à la plateforme est obligatoire. **Sous Linux
et Android, cette attente propre** est `FutexDeadlineWaiter` : une attente sur futex avec **échéance
absolue** sur l'horloge monotone (`FUTEX_WAIT_BITSET`, dont le délai est absolu et mesuré sur
`CLOCK_MONOTONIC`, https://man7.org/linux/man-pages/man2/futex.2.html), réveillable par un
`futex::wake`, par `rustix::thread::futex::wait_bitset` (fonction sûre, rustix 1.1.6, docs.rs lu le
2026-11-18), avec la marge de minuterie du thread du conducteur à sa plus petite valeur ; ni `unsafe`
ni thread de plus ; écrite en P1 à côté de `ParkWaiter`, prise seulement si B1 Linux le demande.
**La marge de minuterie se lit avec DEC-130** : la valeur de `frame.wait.timer_slack_ns` qui gagne
au-delà du bruit, sans coût d'énergie au-delà du bruit (B8), devient le défaut de la plateforme
(recommandation de la fiche, retenue). **Qui vérifie que les parties Windows et Linux se compilent
avant qu'une machine existe** : la CI, à chaque porte, compile et teste la crate sous `windows-latest`
et `ubuntu-latest` (`.github/workflows/ci.yml`, matrice des trois systèmes) ; entre deux portes,
l'implémenteur de `frame-L2` fait une vérification croisée sans édition de liens
(`cargo check --target` pour une cible Windows et une cible Linux, sur `t3dd_frame` et
`t3dd_tasks` seulement) et retire les cibles ensuite (DEC-131) : la recommandation de la fiche,
retenue.

**8. Le temps de la carte graphique dans le budget de la boucle (DEC-173 : la place en P1, le
répartiteur en P2).** La fin d'un lot d'image rapporte, quand elle la connaît, la durée GPU de
l'image (`ImageReport::gpu_ns`, `None` en P1). Le conducteur publie à chaque image une **charge**
(`FrameLoad { cpu_ns, gpu_ns, period_ns }`, une copie atomique par étage, lue sans verrou) ;
`frame.status` dit lequel des deux limite. Le répartiteur de P2 la lit pour déplacer le travail ; la
boucle elle-même ne change pas de règle : ses budgets restent des fractions du pas.

**9. Une famille de systèmes à cadence et à budget (études des PNJ, de la physique, de l'animation).**
Décision, perception et chemins des PNJ, recherche du « motion matching » rappelée 5 à 20 fois par
seconde, sous-pas de physique : des systèmes qui ne tournent pas à chaque pas, ou pas en entier. Ils
forment une **famille** (`SystemFamily`, déclarée par le module) qui a :
- un **nom** (`NameKey` de `core.md` §3.13). Un nom de famille est **un seul segment** en `snake_case`,
  sans point (`npc_decide`, jamais `npc.decide`) : il devient le segment `<famille>` de la seule clé de
  budget, `frame.family.<famille>.budget_permille` (§9) ; le nom est un `NameKey`, et la dérivation
  le vérifie **dès la compilation** : un nom qui contient un point ou une majuscule ne compile pas, avec un
  message qui cite `base.name_key_invalid` (`ecs.md` §3, attribut `family`, lot `ecs-L6`).
  Autres exemples : `npc_perceive`, `anim_match`, `physics_solve`. Un nom déjà pris par une autre famille
  refuse la déclaration du second module (`frame.family_duplicate`) ;
- une **cadence propre** (`FamilyCadence`) : à chaque pas (`EveryStep`), **plus lente** que le pas
  (« un pas sur n », `OneIn(n)`, ou une `Rate`), et une **phase** par entité tirée de sa graine pour
  étaler la charge, hors de sa cadence le nœud a un plan nul (une comparaison) ; ou **plus rapide**,
  **n sous-pas par pas** (`SubSteps(n)`, T-PHY-2 : les sous-pas de la physique, un par défaut) : le
  nœud de la famille joue n fois de suite dans le pas, chacun sur `dt / n`, dans le même ordre à chaque
  lancement ; `n` est un réglage du module (sa valeur, sa borne), lu à la frontière, et le relevé
  l'écrit quand il change ; les sous-pas par îlot de P5 sont l'affaire de la physique, à l'intérieur
  d'un sous-pas ;
- un **budget**, une fraction du pas, sous **un seul nom** de réglage : `frame.family.<famille>.budget_permille`
  (`<famille>` est le nom ci-dessus ; les réglages d'un domaine, `anim.*`, `npc.*`, `physics.*`, ne
  le redéclarent pas : le budget de l'IA est `frame.family.npc_decide.budget_permille`, jamais
  `npc.decide.budget`) ; son défaut est déclaré par le module avec la famille : de l'ordre d'une milliseconde par pas pour l'IA, DEC-171), traduit à chaque pas en un
  **quota d'unités de travail** (entités servies) par un petit régulateur qui lit la durée par unité des
  pas précédents. **Le quota d'un pas est relevé**, comme la durée d'un pas variable (§3.11) : le rejeu
  joue le même quota, donc le même monde, quelle que soit la vitesse de la machine. Une famille dont
  les systèmes sont prédits (la physique de jeu) ne mesure pas son quota chez le client : elle prend un
  compte fixe, ou celui que l'autorité a relevé (P9). Ce qui ne tient pas dans le quota est repris au
  pas suivant (un curseur dans le monde) ou passe à un niveau de détail plus simple (P6d) : **le pas ne
  ralentit jamais** (DEC-171).
- L'IA des PNJ est un **système d'autorité** qui écrit l'état ; ses ordres, eux, sont des commandes
  (DEC-136, DEC-172) : elle ne passe pas par la frontière des commandes, et un client ne la joue pas.
Les attributs de déclaration des systèmes sont à `ecs.md` ; le gabarit du pas (frame-L3) porte la porte
de cadence, les sous-pas et le quota. Tests : `family_cadence_spreads_by_phase`, `family_substeps_run_n_times`,
`family_never_slows_the_step`, `family_duplicate_refused` (`frame-L3`), `family_quota_is_recorded_and_replayed`
(`frame-L6`) ; le refus d'un nom hors grammaire, à la compilation, est testé à `ecs-L6`.

**10. Le débogage ne change jamais la simulation (DEC-144, étude `etude-debug.md` §4, point 6).**
- **Ce qu'un enregistrement contient**, écrit (§3.11) : la cadence et ses changements, la version du
  moteur, la graine et l'empreinte des réglages `simulation` de départ, chaque commande de jeu datée du
  pas et attribuée à un joueur, les commandes de débogage qui changent le monde, les quotas des
  familles (point 9), la durée des pas variables ; jamais l'image, ni les formes de débogage, ni le
  journal, qui se recalculent.
- **Une empreinte tous les M pas** au contrat du pas (`frame.fingerprint.every_ticks`), relevée,
  comparée au rejeu ; la photo du monde de DEC-136 a deux usages écrits : la prédiction et le retour
  dans le temps (P8).
- **Les tampons de débogage** (dessin, `core.md` §3.15) se publient par le même mécanisme qu'un canal
  de publication (§3.9) ; une forme porte son numéro de pas.
- **Le test** `debug_tools_change_nothing` : la même partie rejouée avec tous les outils de P1
  allumés (journal au niveau `trace`, durée par nœud, abonné à `frame.tick`, `frame.idle.verify`,
  `frame.pairing.compare`) donne les mêmes empreintes qu'éteints.

**11. Le son et les effets annulés (étude `etude-audio.md` §2.1 et §4).** `frame.effects.late_max_ms`
(100 ms) est **à mesurer en P6b** : d'après les seuils de la télévision que cite l'étude, un son en
retard sur l'image se remarque vers 125 ms (et 45 ms d'avance), une autre source dit 100 ms ; ces
seuils ne sont pas faits pour un tir de jeu, d'où une mesure d'écoute en P6b, qui baisse la valeur si
elle le demande. Un effet qu'une correction annule alors qu'il a commencé (un son lancé par la
prédiction) ne se coupe pas net, ce qui claque : il s'éteint sur `frame.effects.cancel_fade_ms`,
réglage de l'option `rollback`, que le module du son applique.

**12. Les chemins de la boucle, par plateforme (DEC-142, DEC-148).**

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-------------|-------------|-----|-------|------|
| attente précise du conducteur | point 7 : `helper_sleep`, puis le minuteur réveillable (P2) | comme Windows, non vérifié | point 7 : `park`, `futex_deadline` si B1 le demande | comme Linux | point 7 : `park` | comme macOS | celle du kit, non vérifié | la page rythme (P8b) | `ParkWaiter` | macOS mesuré ; le reste conçu |
| horloge de présentation | file d'images attendable de DXGI | par le kit, non vérifié | `present_timing`, sinon `present_wait` | chorégraphe et bibliothèque de rythme | lien d'affichage de Metal | lien d'affichage de Metal | celle du kit, non vérifié | horloge de la page | la cadence nominale de l'écran, sans heure visée | P2 ; en P1, simulée par l'étage d'essai |
| cadence variable, `follow_sim` | plage lue, présentation qui arrache permise | par le kit, non vérifié | plage par `present_timing` | plage par `present_timing` | intervalles minimal et maximal de l'écran | idem macOS | par le kit, non vérifié | — | interpolation avec D mesuré | P2 décide le défaut (B7) |
| outils de faible latence des fabricants | Reflex, Anti-Lag 2, XeLL par le pilote (P2) | celui du kit, non vérifié | extensions du pilote Vulkan | extensions du pilote Vulkan | — | — | celui du kit, non vérifié | — | notre pilote de rythme | crochets en P1 |
| voies de publication lues par la carte graphique | le fait lu : mémoire séparée, copie par pas ; partagée, écriture directe | le fait lu, non vérifié | idem Windows | idem Windows | le fait lu (partagée sur les puces d'Apple) | idem macOS | le fait lu, non vérifié | — | copie par pas | P2 lit le fait (§3.9) |
| horloge extérieure | carte de synchronisation, code temporel, PTP, casque (OpenXR) | non vérifié | idem Windows | casque (OpenXR) | code temporel ; casque d'Apple par sa propre interface | code temporel | casque du kit, non vérifié | — | `realtime`, dit | P1 : source d'essai ; le reste P2, P9c, bloqué sans matériel |
| conseil de performance | — | — | — | session de conseil (`ordonnanceur.md` §3.23) | — | — | celui du kit, non vérifié | — | aucun | conçu |
| écran de 240 à 480 Hz | lu | lu | lu | lu | lu | lu | lu | lu | — | banc à 480 Hz (§12) |

### 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant

Sources : les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels et du code de jeu (DEC-185 à DEC-206) ; T-MON-5, T-UI-2, T-AUD-4, T-AUD-14, T-EFX-25, T-JEU-5,
T-JEU-6, T-JEU-25. **P1 prévoit, il ne code pas les chantiers suivants** : chaque point dit le crochet
que la boucle offre, ce qui reste au chantier suivant, et ce qu'il coûte quand son module est absent.

**1. Une cellule entre au pas N, comme une commande (T-MON-5, DEC-169, DEC-195).** Le module du monde
(P6) annonce « la cellule X, à la version H, entre au pas N » par une **entrée datée** sur le pas
(`Tick(N)`), rangée dans la même file que les actions de jeu datées et appliquée au nœud 1, étape (a′)
(§3.7), dans l'ordre de sa clé. Le contenu d'autorité qu'elle fait naître est un lot d'origine
`BatchOrigin::Cell { cell, version }` (`ecs.md` §3.22.2 : fonction pure de l'empreinte de la cellule
et de son écart), appliqué au nœud 1 et **coupé par des comptes** (un nombre de lignes, jamais une
durée, donc la même coupe sur toute machine), qui **ne fait pas monter le plancher** du retour en arrière : un retour avant N défait la cellule, la
rafale la rejoue au pas N comme une commande datée. Le relevé du rejeu l'écrit comme toute entrée
datée. La présentation de la cellule (terrain visible, végétation, eau) n'entre pas dans le monde
simulé. P1 n'ajoute aucune étape : la file datée et l'étape (a′) existent ; ce que P6 apporte, ce sont
la commande, la clé de cellule et le contenu. Test `dated_cell_entry_replays_under_rewind`
(`frame-L9`, option `rollback`, avec un module témoin qui produit une cellule par une fonction pure) :
retour avant N, cellule défaite, rejouée à l'identique. Coût sans monde ouvert : aucun.

**2. L'étape « interface », après la simulation, à budget en temps (T-UI-2, T-UI-1).** Le graphe de
l'image gagne une étape **interface**, placée après la prise des emplacements publiés et avant la
préparation du rendu : elle fait tourner les systèmes du module `ui` sur l'arbre d'interface, qui vit
dans l'ECS **hors de la photo du monde** (`ecs.md`, T-UI-1 ; il n'est ni prédit, ni répliqué, ni
rembobiné : l'étape vit dans **un monde à part, hors de la photo**). Son budget est une fraction de la période de l'image (`frame.ui.budget_permille`) ; la mise
en forme du texte et la mise en page qui ne tiennent pas dans le budget partent en tâches de fond
(bande `Deferred`), leur résultat est pris à une image suivante, et l'image part avec l'interface
d'avant : **l'étape n'attend jamais**, elle le dit (`frame.ui_over_budget`, compté dans
`frame.status`). Ses arènes sont celles des workers, remises à zéro à la fin de l'étape (`core.md`
§3.16, point 3). Sans le module `ui`, l'étape n'a pas de nœud. Tests `ui_stage_absent_without_module`
et `ui_stage_never_waits_over_budget` (`frame-L4`).

**3. L'horloge des effets, un service de la boucle (T-EFX-25, DEC-201).** Les effets ont **leur
propre pas fixe**, séparé du pas de jeu et de l'image : `EffectClock`, un accumulateur exact (en
nanosecondes entières, rendu en `RationalTime` à 10⁹ par seconde, sans dérive, qui ne recule jamais quand la cadence change) avancé à chaque image de la durée affichée multipliée par son échelle,
qui rend le nombre de pas d'effets dus à la cadence `frame.effects.rate_hz`, et qui donne **l'âge d'un
effet** (le temps d'effet écoulé depuis sa naissance datée) : l'âge est **déduit**, jamais écrit dans le
monde ni dans une sauvegarde ; au plus
`frame.effects.max_steps_per_image` (au-delà, le temps est abandonné et dit). L'horloge offre la pause,
l'échelle, le saut d'une durée et le préchauffage (N secondes jouées avant la première image d'un
effet) ; la pause du jeu la suspend si `frame.effects.follow_game_pause` le dit. En `lockstep`, le
nombre de pas d'effets d'une image est une fonction exacte du numéro d'image (le rapport rationnel
entre les deux cadences) : le film garde des effets identiques à chaque lancement (DEC-201). La
simulation des effets elle-même, son nœud à deux versions et son budget de famille
(`frame.family.effects_sim.budget_permille`) sont à P6b (`ordonnanceur.md` §3.24, point 5). Un effet
annulé par une correction s'éteint sur `frame.effects.cancel_fade_ms` ; `frame.effects.late_max_ms`
reste à mesurer à l'écoute en P6b (§3.16, point 11 ; T-AUD-14). Tests `effect_clock_has_no_drift`,
`effect_clock_lockstep_is_a_function_of_image_number` (`frame-L4`). Sans le module `effects`, aucune
horloge n'existe.

**4. L'horloge du son, déjà une source extérieure (T-AUD-4).** C'est le point 3 du §3.16 : l'horloge du
périphérique fait foi, elle passe par `ExternalClockSource`, et la dérive avec l'horloge des images
se corrige sur le début des sons, jamais en rééchantillonnant en jeu. La durée d'un bloc en cadence
rationnelle (1602, 1601, 1602… à 30000/1001) se calcule par `Rate` (`core.md` §3.13). Rien de plus ici.

**5. L'échange du code de jeu, entre deux pas, dans le lot de service (T-JEU-5, T-JEU-6, DEC-203).** Le
rechargeur est à P7 et n'existe que sur le poste (module `code_reload`, jamais livré). La boucle lui
offre une **place** : un crochet du lot de service, `ServiceHook::CodeSwap`, pris entre deux pas,
quand aucun système ne tourne. Dans l'ordre : (a) la **photo de rechargement** des champs `saved`, par
le chemin « tout le bloc » d'`ecs.md` (même sans l'option `rollback`) ; (b) le remplacement du code par
le rechargeur ; (c) `stop` puis `declare`, `prepare` et `install` des modules touchés (`core.md` §3.16,
point 5) ; (d) la relecture des champs par le pas de migration de `scene.md` (le même que pour un
fichier) ; (e) la reprise. Les plafonds se disent **par rapport au pas** (T-JEU-5) : la pause entière, photo comprise, est plafonnée
par `frame.reload.max_pause_steps`, un nombre de pas nominaux, **le seul plafond** de la pause ; la photo
de rechargement (complète, option `full-photo` d'`ecs.md`, que `rollback` active) a en plus sa durée
maximale, une fraction du pas, `frame.reload.snapshot_max_permille`, que mesure `prep-etat-recharge`.
Au-delà de l'un ou de l'autre, le pas reprend en retard et le sujet `frame.reload_overran` le dit (avec
la partie qui a dépassé). Sans `code_reload`, le crochet est
vide : un test de pointeur nul par lot de service. Test `code_swap_hook_runs_between_steps` (`frame-L3`,
avec un rechargeur témoin qui arrête et réinstalle un module).

**6. La visée et la caméra relues au dernier instant (étude du code de jeu).** La caméra et la visée
se lisent sur la dernière entrée, juste avant la préparation du rendu, par le canal de présentation
tardive (§3.12, `LatePresented`) ; c'est ce que voit le joueur. La même lecture part vers la
simulation comme **intention de visée**, une commande datée sur le pas où tombe l'instant de l'image
affichée (le dernier pas qui commence au plus à cet instant, `tick_at`, §3.3) : le tir touche ce que le joueur visait, et le rejeu la retrouve. Test
`aim_intent_dated_to_the_shown_step` (`frame-L6`). Sans module d'entrées, rien n'est lu.

**7. Un seul format de test de jeu (T-JEU-25).** Le relevé du rejeu (§3.11) et les empreintes tous les
M pas (§3.16, point 10) **sont** ce format : un fichier de commandes datées et des empreintes d'état à
des points de contrôle. Ses quatre usages (non-régression d'une mécanique, preuve « solo = deux pistes
reliées », rejeu d'un bogue du terrain, fichier d'or d'une sauvegarde) n'ajoutent rien à la boucle ;
`code-de-jeu.md` (P7) en écrit l'outil.

**8. L'éditeur, un consommateur de la boucle (étude `etude-editeur.md` §5, DEC-207).** Chaque fenêtre de
l'éditeur est un **étage de sortie** à elle (§3.16, point 5), avec sa cadence, son verrouillage de phase
et ses réglages de portée `output` : **un rythme par fenêtre**. `frame.output.redraw = on_demand`, le
**défaut de tout hôte, jeu compris** (amendement 22), fait redessiner une fenêtre seulement quand quelque
chose a changé ou qu'on le demande, et **aucune image ne part au repos** (la règle du §3.10, étendue aux
étages) ; `frame.output.background_rate_hz` ralentit une
fenêtre qui n'est pas au premier plan, si l'auteur le règle. **Aucun rythme de l'éditeur n'est en
dur** : ce sont les mêmes réglages qu'un jeu, avec d'autres valeurs dans le projet de l'éditeur.
« Jouer » lance un processus enfant (DEC-207) : sa boucle est celle d'un jeu, image par image ou au
pas ; l'éditeur ne simule rien. Tests `on_demand_output_draws_nothing_at_rest` et
`background_rate_applies_per_output`, avec ceux du dessin à la demande (`presentation-L2`,
amendement 21 point 28 et amendement 22 point 5) ; ce qui compte comme du neuf, et
`OutputActivity` : amendement 22 points 2 et 3 ; le repos d'un étage et ce qui l'en sort, ce qu'un pas a
changé, l'heure d'une image datée : amendement 22 point 10.

**9. Une image, à l'heure que donne l'hôte (DEC-211, DEC-215, T-WEB-4 ; les deux chemins de l'export
web).** **Chemin 2**, notre moteur dans le navigateur : c'est la page qui cadence : `requestAnimationFrame` appelle le moteur une fois par image,
avec son heure ; le moteur ne possède pas de boucle et le fil principal n'attend jamais
(`ordonnanceur.md` §3.24, point 6). **C'est une façon de conduire la boucle, pas une source d'horloge de
plus** : aucun fil de périphérique ne pousse de battement, rien n'attend un battement, et l'horloge
reste `realtime`. Le conducteur gagne un mode « conduit par l'hôte »
(`FrameConductor::run_one_image(host_time, display_at)`) : il joue les pas dus jusqu'à `host_time`, lit
les entrées que l'hôte vient de remettre (avant la simulation, au nœud 1), lance l'image, et **rend la
main** ; l'instant pris pour l'ancre est l'heure de l'hôte au lieu d'une lecture de l'horloge monotone,
et `display_at`, s'il est connu, nourrit `PresentationClock`. Le mode se choisit à la création du
conducteur (`ConductorDrive::Owned` : la boucle et son attente, comme aujourd'hui ; `ConductorDrive::Host`).
Test `host_driven_image_never_waits` (`frame-L2` : un hôte d'essai qui appelle à 60 Hz une piste à
120 pas par seconde : deux pas par image, zéro attente, aucun pas perdu). **Coût pour un jeu natif** :
un choix fait une fois à la création ; le cycle natif ne change pas.

**Chemin 1**, l'export par Trillion3D : l'hôte est **la boucle de Trillion3D**, qui appelle la logique
de jeu compilée en WebAssembly ; c'est le même mode, avec un autre appelant. Ce que P1 prépare pour lui :
le même point d'entrée `run_one_image(host_time, display_at)` ; la boucle de la simulation sans fil à
elle (`NoThreads`, `ordonnanceur.md` §3.24 point 6) ; l'entrée lue avant la simulation ; aucun appel à
l'horloge du système dans les crates que le module de jeu emploie (étape `web-target`,
`workspace.md` §15.18). **Ce qui reste à lire de Trillion3D est renvoyé à `export-web.md` (P8b)** : de
quelle heure sa boucle dispose (heure de la page, heure d'affichage visée ou non), à quelle cadence elle
appelle la logique de jeu (une fois par image ou au pas fixe de son propre moteur), et par quel canal
passent les entrées. La raison : ce sont des faits de Trillion3D, qui se lisent dans son code et
s'accordent à l'export (DEC-060), et le point d'entrée de P1 n'en dépend pas, puisqu'il prend une heure
et rend la main quel que soit l'appelant. Le test `host_driven_image_never_waits` vaut pour les deux
chemins : son hôte d'essai ne connaît ni la page ni Trillion3D.

**10. Ce qui coûte, module absent.** Rien des points 1 à 9 ne pose de nœud, d'horloge ni de réservation
sans le module qui s'en sert : l'étape d'interface sans `ui`, l'horloge des effets sans `effects`, le
crochet d'échange sans `code_reload`, la lecture de la visée sans entrées. Un jeu solo livré sans ces
modules a le même graphe qu'avant la troisième passe.

