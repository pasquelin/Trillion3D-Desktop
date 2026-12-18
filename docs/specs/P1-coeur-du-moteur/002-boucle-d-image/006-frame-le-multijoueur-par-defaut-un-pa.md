# frame — 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136) … 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant (partie 1/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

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
  sérialisation que le réseau (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`, « Le serveur : le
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

