# frame — 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136) … 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant (partie 1/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

### 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136)

**La règle, et ce qu'elle donne pour la boucle.** Tout est pensé pour le multijoueur dès P1 ; un
jeu solo peut retirer les modules du réseau et du serveur et ne paie rien pour eux (DEC-136 et
sa précision du 2026-11-18). Pour ce design :

| Cas | Pistes, et leur rôle | Ce qui tourne en plus d'aujourd'hui |
|-----|----------------------|-------------------------------------|
| **jeu solo livré** (sans module réseau ni serveur) | une seule, `authority` | rien : ni seconde piste, ni copie, ni sérialisation, ni prédiction, ni anneau de retour en arrière ; les actions de jeu passent par la même porte, estampillées (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) |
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
| enveloppes des commandes (réponses aux appelants) | rendues | **aucune** : les actions rejouées viennent du journal des actions (`PlayLog`, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) et n'ont pas d'appelant |
| sujets d'événements (`command.applied`, `entity.created`…) | émis s'ils ont un abonné | **aucun** ; un seul `frame.resimulated {track, from, to, steps}` à la fin de la rafale |
| publication des transformations (nœud 9) | à chaque pas | **au dernier pas de la rafale seulement** : l'image n'a besoin que de l'état final |
| **effets datés** (son, particules, vibrations : P3, P6b) | rien de plus qu'une valeur : le pas est déjà celui du segment de publication (§3.6) ; **un jeu solo ne paie aucune clé** | sous l'option `rollback` seulement, chaque effet porte une **clé** stable (identité de l'entité, sorte, rang) et la marque `resimulated` ; l'étage de sortie tient, sur la fenêtre, le **registre des effets émis** (`EffectLedger`) : même clé, rien ; clé neuve, émise en retard si elle a moins de `frame.effects.late_max_ms`, sinon jetée et comptée ; clé émise puis disparue, un enregistrement d'annulation, que le consommateur traite (un son s'éteint en fondu, P6b). Un son rejoué douze fois est un défaut classique : il n'arrive pas ici |

Le relevé des appels n'est écrit qu'à la première application ; le bilan d'un pas rejoué ne
décide pas du sommeil ; aucune entrée-sortie n'a lieu dans un pas, rejoué ou non (D13). Le code
d'un effet est écrit une fois : `EffectOutbox::emit(key, value)` ; sans l'option, la clé n'est
ni gardée ni envoyée (le paramètre est ignoré par la fonction en ligne).

**Les actions de jeu à la frontière** (accord avec `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16 : l'enveloppe et la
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
  solo (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12) — et lui adjoint, au nœud S2 de la frontière de cette piste, un miroir
  neuf : un monde neuf qui reçoit la `WorldSeed` de l'autorité (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17 ; l'autorité
  garde la sienne, celle de son rang de création, donc la même qu'un monde solo), les réglages
  `simulation` de l'autorité **imposés** (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.17), le joueur 0. Le miroir devient
  la **piste principale** (celle que visent par défaut les commandes, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.15),
  comme chez un joueur qui héberge.
- **Les actions de jeu** du joueur local vont au miroir (sa liaison par défaut) ; son nœud 1
  réserve une place dans la `PairQueue` de l'autorité, applique l'action, puis la copie **avec
  son estampille entière** (même joueur, même source, même numéro, même pas visé ; l'origine
  devient `pair_copy`) : c'est un raccourci intérieur au processus, jamais une porte d'entrée
  (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16). L'autorité refait les contrôles de l'étape (a′).
- **Ce qui change une paire hors des actions de jeu** suit une seule règle : **au même pas dans
  les deux mondes**. Les joueurs (`play.player.add`, `play.player.remove`, envoyées à l'une
  ou l'autre piste) : la couche de paire les date au premier pas qu'aucune des deux n'a
  commencé et les dépose dans la file datée de chacune, comme les valeurs imposées des réglages
  (test `pair_player_changes_apply_same_step`). Les liaisons ne sont pas dans le monde : rien à
  apparier. Les réglages `simulation` : imposés au même pas (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.17).
- **Un niveau se charge dans une paire en pause** (DEC-169). `scene.open {into: <piste>}` dans chacune
  (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.18) ; mêmes document, mêmes identités, mêmes handles. Les deux chargements
  finissent quand ils finissent ; l'ordre n'importe pas **parce que la paire est en pause** :
  `frame.resume` sur une piste de la paire ne reprend la paire que si les empreintes par
  composant des deux mondes sont égales (`fingerprint_components`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17), sinon il
  rend `frame.pairing_out_of_step` avec les types qui diffèrent (la pause d'un groupe arrête
  ses pistes au même pas : un écart est un chargement pas fini dans l'une, qu'on attend, ou une
  vraie divergence). Ce contrôle tourne au nœud S0 du lot de service de la première piste du groupe (A17.153), les deux
  pistes en pause, donc sans lot en vol : les deux mondes lui sont prêtés en lecture, jamais
  sur le thread du conducteur ; il coûte un parcours des types des deux mondes, proportionnel à
  leur taille, une fois par reprise `[à mesurer : bench/session-solo, partie « accord »]` ; le
  niveau entre
  donc au pas 0 des deux mondes (test `pair_resumes_only_when_worlds_match`). Sur une paire en
  marche, `scene.open` vers l'une de ses pistes est refusé, et de même une édition dont le
  document est projeté vers elle (`scene.pair_running`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.18 ; tests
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
  réglages `simulation` (`impose`, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.17, posé par le crochet de réglages du nœud
  S1 quand une version du miroir est déposée) : les écrire sur l'autorité rend
  `setting.imposed_by_authority`, avec le miroir pour piste qui impose, au lieu de les brider en
  silence (REG-14) ; la cadence `frame.sim.rate_hz`, réglage
  `simulation`, est celle de l'autorité, imposée au miroir (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.17). Notons M le dernier pas fini du miroir, A celui de
  l'autorité, et l'avance M − A. Le crochet de piste de la paire (`TrackHook`, lot `frame-L2`)
  décide, avant chaque **lot de pas** de chacune des deux pistes (un lot de service n'est pas
  concerné, et un lot n'a jamais zéro pas) :
  - **(a) l'autorité** ne lance un lot que de pas que le miroir a déjà finis : au plus
    min(J, M − A, pas dus) pas ; si M = A, elle répond « pas encore » ;
  - **(b) le miroir** ne lance un lot que si l'avance reste bornée : au plus min(J, 2J − (M − A),
    pas dus) pas ; si M − A = 2J, il répond « pas encore ». L'avance ne dépasse donc jamais 2J
    pas, rattrapage compris, et c'est ce qui borne la `PairQueue` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 : 2J + 1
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
- **Pause, pas à pas, reprise** (DEC-136 ; règle générale des groupes, lot `frame-L6b`). En marche
  liée, le miroir est en avance. `frame.pause` sur une piste d'un groupe fixe un **pas d'arrêt
  commun** S : le plus grand, sur les pistes du groupe, du premier pas que chacune n'a pas encore
  planifié (en général la fin du plan du lot du miroir ; A17.151). Chaque piste reçoit la tenue
  `Stopping { at: S }` : un lot du miroir en cours n'est pas coupé ; l'autorité joue jusqu'à S par la
  règle (a), qui ne la bloque pas puisque le miroir finit S ; puis chacune s'arrête ; la réponse
  attend que toutes soient arrêtées (`pending`), et le sujet `frame.paused` porte le pas commun.
  `frame.step {steps}` sur une piste d'un groupe en pause avance **tout le groupe** de `steps`
  pas, dans l'ordre de la marche liée, après le contrôle du groupe (A17.152), et rend le pas commun
  atteint ; il n'existe pas de pas à pas d'une seule piste d'un groupe. `frame.resume` reprend tout
  le groupe depuis le pas commun, après son contrôle (A17.153). Les pistes d'un groupe mises en
  pause par une commande sont au même pas. Après une fin en échec, un calage, ou une pause sur
  faute hors de toute tenue, elles peuvent ne pas l'être : `frame.status` le dit (`aligned: false`,
  et le pas de chaque piste), et le prochain pas à pas ou la prochaine reprise du groupe commence
  par les réaligner (A19.177). Si leurs empreintes diffèrent, c'est qu'un chargement n'est pas fini
  dans l'une (on peut réessayer quand il le sera) ou que les mondes ont divergé (les types qui
  diffèrent le disent). Test `pair_pause_step_resume_stays_matched` (§12).
- **Fin.** `frame.pairing.destroy` retire le miroir et rend la piste principale à l'autorité ;
  ce que le miroir avait de propre (rien, si la paire est restée égale) est perdu : commande
  destructrice (classe `destroy`, essai à blanc, confirmation, PIL-9) ; sans retour par nature
  quand la paire a divergé : elle porte la marque « ne peut pas être annulée » de DEC-270
  (A23.1 et `004-monde-entites-et-composants` 24.1 ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)).
- **Ce que P9 y branche, sans second chemin** : à la place de la copie typée, le format du fil et
  le simulateur de conditions (latence, pertes, gigue, à graine fixe), passés par la porte ; à la
  place du miroir en marche liée, une piste `predicting` qui se corrige par resimulation, et
  autant de clients que voulu. DEC-168 en fixe l'exigence : deux ordinateurs jouent ensemble
  sans serveur externe, en réseau local ou en connexion directe — l'un héberge (rôle `host`,
  `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12 : l'autorité de cette paire, et son transport ouvert à l'autre). La boucle locale passera par la même
  sérialisation que le réseau : ce format est celui de P9 ; P1 n'en écrit pas un second (D12).

**La resimulation par rafales** (option `rollback`, lot `frame-L9`, pour une piste `predicting`).

**Une piste devient `predicting`** par `frame.resim.enable {track, scope?, window_ms?, dry_run?}`,
exécutée au lot de service de la piste : la session donne à la piste une fenêtre
(`ecs.rollback.window_ticks@<piste>`, par défaut celle que dérive `command.play.max_lead_ms`),
la piste prend le rôle `predicting`, et son journal des actions (le `PlayLog` de `commandes-L1`,
tenu par `frame-L9`) commence à ce pas, qui est le premier plancher. `frame.resim.disable`
rend la piste à son rôle d'avant et libère sa fenêtre. **Rendre une piste `predicting` ne change
rien à ce que fait le jeu** : le graphe du pas reste le même (le filtre des entités `Predicted`
ne s'y ajoute que dans un monde dont l'autorité est sur une autre machine, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1) ;
seuls s'ajoutent la photo de chaque pas et le journal. `frame.resim.enable` est **refusée sur une
piste d'un groupe** (`frame.resim_in_group`) : un miroir qui prédit et se corrige est la forme
de P9, et une autorité qui reviendrait en arrière désaccorderait son miroir. En P1, c'est ainsi qu'un agent, un test
ou `bench/resimulation` obtient une piste qui prédit ; en P9, la connexion d'un client fait de
même. **La règle du journal** est la même pour tous : une piste `predicting` tient un journal sur
sa fenêtre, une piste d'un autre rôle n'en tient aucun ; `frame.resim.run` et
`frame.rollback.restore` ne valent que pour une piste `predicting` (`frame.no_rollback_window`
sinon). Ce qui revient en arrière est ce que le monde photographie, et c'est exactement ce que
la rafale rejoue ; **la portée** se choisit à `frame.resim.enable` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2) :

| Portée (`scope`) | Pour qui | Ce qui revient et se rejoue |
|------------------|----------|-----------------------------|
| `all` (défaut d'une piste dont l'autorité est locale, `Predicting { authority: None }` : rembobiner une partie, DEC-132) | une partie solo, un agent, un test | **toute entité qui porte un type `predicted`**, celles qui naîtront comprises, sans aucun bit par entité : ses types `predicted`, sa structure (naissances et destructions défaites), et les ressources `predicted` ; le graphe de resimulation fait tourner tous les systèmes `predicted`, sans filtre, sur toutes ces entités |
| `marked` (celle d'un client de P9, `Predicting { authority: Some(..) }` ; admise en P1 pour les tests et les agents qui la demandent) | un client qui prédit | les seules entités qui portent `Predicted` (commutateur basculé par `component.enable` et `component.disable`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9), leurs types `predicted` et leur structure ; la rafale ne voit qu'elles ; une entité non marquée n'est ni remise ni rejouée (test `resim_on_unmarked_track_is_identity`) |

En portée `all`, un retour est exact pour tout ce qui est `predicted` ; les types non prédits (le
rendu, l'interface, ce qui est local) ne reviennent pas et leurs systèmes ne sont pas rejoués,
puisque les rejouer sur un état non remis appliquerait deux fois leur effet. D'où **la règle de
la portée `all`**, qui sépare exactement ce qui est remis et rejoué de ce qui ne l'est pas
(`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2), lue sur les descripteurs des systèmes, sans rien coûter à un pas :

1. un système non `predicted` n'écrit aucun type `predicted`, ni en valeur ni en structure : un
   écrivain structurel (`DeferredWriter`) dit les types qu'il crée, ajoute ou retire et les
   entités qu'il peut détruire (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8) ; celui qui ne les dit pas compte comme les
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
branche (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1). Un jeu qui veut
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
position monde revient avec le reste (`GlobalPlacement` est `predicted`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §14, L7) :
après un retour sur une piste en pause, `entity.get` montre un `GlobalPlacement` qui découle du
`Placement` remis (test `rewind_keeps_world_position_coherent`). **On ne revient jamais avant un
chargement** : le plancher monte au pas de la dernière application d'un lot d'origine `Service`
(`BatchOrigin`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8 : ce qu'applique le nœud S4 d'un chargement de scène), parce que
l'état du service de scène, qui n'est pas dans le monde, ne reviendrait pas avec lui ; un retour
plus ancien rend `ecs.rollback_before_load`, avec le pas du chargement et le service (test
`rewind_before_load_refused`). Un lot du jeu (origine `World` : un préfabriqué, une vague
d'ennemis) ne fait rien monter : un retour le défait, la rafale le refait. Le
chargement daté de P9 (DEC-169) pourra revoir cette règle. La page
`docs/manual/rewind.md` (lot `frame-L9`) dit qu'un jeu se rembobine par ce qu'il déclare
`predicted`, que tout système qui écrit un type `predicted` doit l'être aussi (la physique de
P5 comprise, puisqu'elle écrit `Placement`), qu'on ne revient pas avant un chargement, et
qu'une partie éditée en direct ne se rembobine pas avant sa dernière édition (chaque paquet de
projection ou édition de la scène fait monter le plancher, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2).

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
  en portée `all` toutes les entités (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) ; **la phase `react` et son point
  d'application**, comme dans le graphe du pas : la propagation des placements y tourne
  (`#[system(predicted)]`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §14, L7), si bien qu'au pas k + 1 rejoué les systèmes lisent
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
  (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.22).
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
actions appliquées après passent dans une branche abandonnée, A24.1) ; les actions encore datées dans la table d'attente sont
gardées et s'appliqueront à leur pas. Ce que la piste a joué après `tick` n'est pas perdu : ses
actions sont gardées en une branche abandonnée, que `frame.rollback.replay` rejoue à l'identique
tant que le pas du rembobinage est dans la fenêtre de retour (A24.1, DEC-270) ; la
commande reste **destructrice** (classe `destroy`, essai à blanc, relevée ; un agent l'obtient par
`--grant`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2). Dans un jeu solo, elle n'existe que dans un build qui a
l'option `rollback` (un build de développement), sur la piste principale rendue `predicting`
par `frame.resim.enable` ; un jeu solo livré ne l'a pas.

**Ce qui n'est pas ici, et où il ira.** Le **lissage des corrections** : l'état affiché est déjà
séparé de l'état simulé (l'image ne lit que la publication, §3.9) ; P9 y ajoutera un canal de
publication du décalage de correction, résorbé à l'étage de sortie par le même fondu que la
présentation tardive (`frame.late.blend_ticks`, §3.12). Le **délai d'entrée** qu'un client
choisit : un `target_tick` en avance, que la table des actions datées de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16
sert déjà. L'**ajustement de l'horloge** du client par rapport au serveur : P9, par l'échelle de
temps (`frame.time_scale`, qui ne règle que l'heure de départ des pas, §3.3).

**La cadence de simulation n'est pas la cadence d'envoi.** Le gabarit du pas réserve une phase
`send`, après la publication : vide en P1, elle n'a aucun nœud (un module absent n'a pas de
nœud, §3.2) et ne coûte rien. P9 y placera son nœud d'envoi, qui ne joue que tous les k pas
(`net.send.rate_hz`, son réglage) en lisant les marques de ligne depuis son dernier envoi
(`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13) : un serveur peut simuler à 120 et envoyer à 30, sans rien changer ici.

**Tout le code des options vit dans `frame-L9`** (pour qu'aucun lot n'appelle ce qui naît après
lui). Les lots du socle de la boucle ne posent que des **points d'accroche génériques**, qui ne
savent rien des options et ne coûtent rien quand rien ne s'y branche :

| Lot | Point d'accroche | Coût sans rien de branché |
|-----|------------------|---------------------------|
| `frame-L1` | le rôle de la piste (`TrackRole`) ; le **groupe** d'une piste (`TrackGroup` : des pistes mises en pause et reprises ensemble, avec un contrôle facultatif avant la reprise) | un champ, vide |
| `frame-L2` | un **crochet de piste** (`TrackHook`) : avant de lancer un lot de pas, le conducteur lui demande quel graphe de la piste jouer et combien de pas au plus (`LotChoice::Run`), ou « pas encore » (`LotChoice::NotYet { wake_on }`), auquel cas il ne lance rien et redemande à la fin de chaque lot de pas de `wake_on` ; à chaque compilation d'un graphe de la piste, hors de la frame, `frame-L3` lui soumet les descripteurs du graphe (`validate_graph`), et un graphe refusé n'est pas installé ; une piste peut avoir plus de deux graphes | une comparaison à un pointeur nul par lot |
| `frame-L3` | des **variantes du gabarit**, choisies à la compilation du graphe (`StepVariant`) : une source des actions du nœud 1 (les surfaces, ou une source fournie), des nœuds parallèles placés à côté de la publication, un bilan qui ne décide pas du sommeil, une publication au seul dernier pas d'un lot ; un **crochet de frontière** (`BoundaryHook`) que le nœud 1 appelle avant d'appliquer une action de jeu (il peut la refuser : c'est là que la `PairQueue` réserve sa place), après l'avoir appliquée (copie vers l'autorité, journal des actions), et pour une commande qui change les joueurs d'un monde (la paire la date dans les deux files) ; un **crochet de réglages** au nœud S1 (`SettingsFanout`), appelé quand S1 dépose une version pour la piste (la paire y impose les mêmes valeurs au miroir, au même pas, par `impose` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) | rien dans un pas : le graphe ordinaire est celui d'aujourd'hui ; une lecture d'un `Option` par action et par version déposée |
| `frame-L6b` | `frame.pause` fixe un pas d'arrêt commun au groupe (le premier pas non planifié de la plus avancée), chaque piste joue jusqu'à lui ; `frame.step` avance tout le groupe ; `frame.resume` reprend tout le groupe depuis le pas commun, après son contrôle (`frame.pairing_out_of_step` s'il refuse) ; `frame.status` dit le rôle et le groupe | un groupe d'une piste : aujourd'hui |

`frame-L9` y branche, sans toucher les fichiers de ces lots, la marche liée (un `TrackHook`), la
copie des actions et le journal (un `BoundaryHook`), les joueurs au même pas (le même), les
valeurs imposées (un `SettingsFanout`), la reprise de la paire et son contrôle d'empreintes (un
`TrackGroup`), les rafales (un `TrackHook` et une `StepVariant`), les nœuds de photo d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
et le registre des effets ; il possède aussi `EffectOutbox` et ses deux formes, et il **tient le
`PlayLog` de `commandes-L1`** (le type est à `commandes-L1`, ses instances à `frame-L9`).

**Ce que cela coûte, et à qui.** Le jeu solo : rien (ni l'option `paired-tracks`, ni l'option
`rollback`, ni clé d'effet) ; une comparaison de pas par action à la frontière, comptée avec la
porte (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) ; `bench/session-solo` le vérifie `[à mesurer]`. Le serveur : rien de
plus qu'une piste par canal. L'hôte apparié : le miroir, la copie des actions, la marche
liée. Le client : la photo de chaque pas (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) et les rafales.

**Ce qui reste à P9 et P9b.** Le transport, le format du fil, le simulateur de réseau, la
correction des clients distants, l'ajustement de l'horloge du client, le lissage des
corrections, le nœud d'envoi, les identités provisoires (P9) ; le programme serveur sans fenêtre,
les canaux comme pistes d'un même processus et leur cycle de vie, le test local à N joueurs
(P9b). Tous se branchent sur les rôles, la phase `send`, le graphe de resimulation et la porte
unique de cette section.

#### Précisions de conception

- (A11.41) `SettingsMailbox::new` ne ramène plus rien : la valeur arrive contrôlée (bornes 2 à 1 024 de `frame.settings.mailbox_slots`) ; un conducteur créé sans registre contrôle ses `FrameSettings` par la déclaration et refuse avec la plage. Lot : `levee-frame`

- (A11.48) **la clé des événements de présentation, un seul mécanisme** : le monde reçoit le pas simulé à `World::open_step` (la piste le tient ; une rafale de resimulation ouvre le pas rejoué avec le sien) ; le registre des effets (`frame-L9`) reçoit la clé d'un événement de présentation que le monde a posée (source en identité stable, type, pas, rang), ou une empreinte stable de 64 bits de (source, type, rang) que le monde fournit, avec son pas, au lieu d'en calculer une seconde ; la clé n'existe que sous l'option `rollback` (§3.15 : un jeu solo ne paie aucune clé). Lots : `ecs-L10` (la clé, et l'appel d'`open_step` changé dans `frame` avec sa signature), `frame-L9` (le registre des effets)

- (A12.57) `BoundaryHook` et `ChangeRoute` sont des types de `t3dd_command` (`008-commandes-les-commandes-de-jeu-une-estamp.md` §3.16 ; le nœud 1 passe le crochet de la piste (`TrackBoundary::hook`) dans `BoundaryInput::hook` ; `frame-L9` les implémente sans changer. Lot : `frame-L3b`

- (A13.82) **`SettingsFanout` est écrit par `frame-L3b`**, avec son champ dans `MainServiceLoad` et son appel en fin de S2 (`002-architecture-conducteur-et-lots.md` A12.55) ; `frame-L3` ne le livre pas (`src/step/hooks.rs` et son export retirés) : un trait public que rien ne tient ni n'appelle est du code mort (DEC-131). Test `fanout_gets_the_dated_step` à `frame-L3b`. Lots : `frame-L3` (le retrait), `frame-L3b` (l'écriture)

- (A17.151) **La pause d'un groupe : le gestionnaire pose, le conducteur tranche.** Sur une piste T d'un groupe, `frame.pause`, `frame.step`, `frame.resume` et `frame.idle.check` font la même chose au gestionnaire : il garde sa réponse (`hold_answer`, A17.156 ; table pleine : `frame.control_in_progress`) et pose l'ordre avec son reçu ; il ne répond jamais tout de suite, pas même `unchanged`, puisque seul le conducteur voit le groupe. Le nœud 1 coupe le lot de T (A17.150). Au retour de T, le conducteur juge l'ordre contre l'état du moment par la table de A17.154. **Le pas d'arrêt commun S**, quand une pause ouvre une tenue : le plus grand, sur les pistes du groupe, du premier pas que chacune n'a pas encore planifié (pour T, k ; pour une piste chez elle, son prochain pas, après sa sortie de sommeil par la règle de `SimTrack::pause`, ses pas dormis comptés ; pour une piste dont le lot est en vol, la fin de son plan : **ce lot n'est pas coupé**, car le couper demanderait une cellule partagée lue au nœud 1 de chaque pas de chaque piste d'un groupe, pour gagner au plus un lot, 8 pas au défaut ; et l'appel vise par défaut la piste principale, le miroir d'une paire, la plus avancée, dont le lot est justement coupé). **Convention, partout dans le design** : une piste « en pause au pas p » a joué jusqu'à p − 1 et n'a pas ouvert p ; `paused_at` rend p. Chaque piste reçoit la **tenue** `Stopping { at: S }`, gardée par le conducteur à côté de sa `SimTrack` : une piste dont le prochain pas est S passe en pause ; une autre joue ses pas jusqu'à S, à leur heure, par lots plafonnés à S moins son prochain pas (le crochet de piste garde l'ordre de la marche liée, comme d'habitude) ; une piste coupée plus tôt par un ordre croisé rejoue depuis son pas de coupe ; **une piste qui a une tenue ne s'endort pas** (le verdict de sommeil d'un lot n'est pris que sans tenue : une comparaison, au seul retour dont le verdict dit « sommeil »). Quand toutes les pistes du groupe sont en pause au pas S, le conducteur pose dans la cellule de chaque piste qui tient un reçu de la tenue sa fin (`done`, `{track, paused_at: S, group, members}`) et lui lance un lot sans pas ; son nœud 1 la rend (`003-graphe-d-un-pas.md` A17.156). Une tenue qui ne peut pas finir finit par A17.155. **Les pistes d'un groupe mises en pause par une commande sont au même pas S**, le premier pas non planifié de la plus avancée, sauf une fin en échec (A17.155) ou un calage, qui le disent (A19.177). Coût : rien sans groupe ; avec un groupe, au retour d'un lot d'une piste tenue, une comparaison au pas d'arrêt, l'instant du dernier progrès, et au lancement le plafond du plan (un minimum de plus : sans tenue il vaut l'infini) ; aucune allocation chez le conducteur (les reçus d'une tenue tiennent dans une table fixe de `LOOP_HELD_PLACES × GROUP_TRACKS` places).

- (A17.152) **Le pas à pas, et ce qui l'arrête.** `frame.step {steps}` exige la pause (`frame.not_paused`, lu dans `view`, exacte pour une piste seule) ; `steps` est contrôlé contre `frame.command.step_max` lu dans la valeur en force du registre des réglages au moment de l'appel (`command.invalid_arguments`, champ `/steps`, la plage citée). Le gestionnaire garde sa réponse et pose l'ordre « pas à pas de `n` » ; le lot (sans pas, la piste est en pause) revient ; le conducteur donne à chaque piste du groupe (à la piste seule, sans groupe) la tenue `Stepping { until: at + n }` et la reprend (`SimTrack::resume(now)`, nouvelle ancre). Le pas à pas d'un groupe qui a un contrôle **passe le contrôle**, comme une reprise (A17.153 : un pas à pas fait jouer le groupe) ; refusé, la réponse est l'erreur du contrôle et le groupe reste en pause. **Les pas joués suivent le mode d'horloge de la piste** : en `realtime` à leur heure, en `as_fast_as_possible` dès que le précédent a fini, en `lockstep` avec les images, en `external` avec les battements ; les lots sont plafonnés à `until` moins le prochain pas, et la contre-pression (`max_pending_ticks`) vaut comme toujours. Au pas `until`, la piste repasse en pause ; quand toutes y sont, la réponse part (`done`, `{steps_played, last_tick, cut_short: false}`). Le raisonnement de `frame.command.step_max` reste juste (en `realtime`, 100 000 pas tiennent la piste près d'un quart d'heure à 120 Hz). **Écarté** : jouer les pas à pas toujours au plus vite, un second rythme à côté du mode d'horloge ; un agent qui veut aller vite pose `frame.clock_mode = as_fast_as_possible`, ce que fait déjà `script.run`. **Une pause pendant un pas à pas** : piste seule, le gestionnaire répond tout de suite `done` (`paused_at = k`) et, au retour, le conducteur rend la réponse du pas à pas (`done`, `{steps_played, last_tick: k − 1, cut_short: true}`) par la cellule ; groupe, l'ordre change la tenue `Stepping` en `Stopping { at: S }` (S comme en A17.151) ; quand toutes y sont, la fin du pas à pas (`cut_short: true`, `last_tick: S − 1`, `steps_played: S − at`) puis celle de la pause (`paused_at: S`) sont posées, dans cet ordre, et rendues au même rang. **Une reprise pendant un pas à pas** : la tenue est retirée et chaque piste continue en marche depuis son pas (aucune n'est arrêtée ; aucune nouvelle ancre : elles jouaient déjà, à leur heure) ; la fin du pas à pas (`cut_short: true`, les pas planifiés par la piste qui l'a reçu depuis le départ) puis celle de la reprise (`done`, `resumed_at`, le prochain pas de la piste qui l'a reçue) ; le contrôle n'est pas repassé (il l'a été au départ). Une piste seule : la reprise répond tout de suite. Précision : `cut_short` est vrai seulement si moins de pas que demandé sont joués ; une pause ou une reprise venue quand le dernier pas est déjà planifié ne coupe rien. La réponse garde `realigned_from` (A19.177) quand une pause finit les pas (essai `a_pause_at_the_last_step_of_a_group_cuts_nothing`). **Deux places gardées par piste** (`003-graphe-d-un-pas.md` A17.156) : une pour le contrôle en cours, une pour celui qui l'arrête ; c'est ce qui permet à une pause ou une reprise d'arriver sur la piste même qui tient le pas à pas. `frame.idle.check` suit les mêmes règles (c'est un pas à pas).

- (A17.153) **La reprise d'un groupe, et son contrôle au seul lot qui en a besoin.** Piste seule : `done` tout de suite (`resumed_at: at`), ou `unchanged` ; au retour, le conducteur reprend la piste (`SimTrack::resume(now)` : nouvelle ancre, aucune rafale). Groupe : gardée, jugée par le conducteur (A17.154) ; sans contrôle, le conducteur reprend chaque piste au même instant du cycle et rend `done`. **Groupe qui a un contrôle** (`TrackGroup::check`, la paire de `frame-L9`) : le conducteur pose la tenue `Checking` et lance le lot de service de la première piste du groupe (`group.tracks[0]`) avec, dans son entrée, les porteurs des lots des autres pistes (`ServiceLoad::group_lots`, au plus `GROUP_TRACKS − 1` boîtes, une table fixe, sans allocation) et la boîte du contrôle elle-même (`ServiceLoad::group_check: Option<Box<dyn GroupCheck>>` ; `GroupCheck` est `Send`, et la boîte ne sert qu'à un fil à la fois : prise dans la table des groupes au lancement, lue sur le worker par S0, rendue à la table au retour ; aucun `Sync` n'est demandé), et la raison `ServiceDemand::GroupCheck`. Le nœud S0, présent dans la seule variante de service de cette première piste (§3.8), appelle `GroupCheck::may_resume(&[&World])` sur les mondes, en lecture, et range le verdict dans l'entrée. Au retour : les porteurs rendus à leurs pistes, la boîte au groupe ; puis le groupe reprend, ou reste en pause et l'erreur du contrôle part telle quelle (`frame.pairing_out_of_step` et les types qui diffèrent, pour une paire) ; la réponse part par la cellule de la piste qui a reçu l'appel. Coût : un jeu sans groupe, ou un groupe sans contrôle, ne paie rien ; la première piste d'un groupe qui a un contrôle paie un test de la raison par lot de service.

- (A17.154) **Un contrôle à la fois par groupe, tenu par le conducteur ; la table des décisions.** Une frontière applique au plus un ordre : un second appel de contrôle à la même frontière trouve `order` pris et est refusé, `frame.control_in_progress`. **Piste seule**, le gestionnaire juge sur `view`, exacte : pause : en pause, `unchanged` (`paused_at`) ; en marche ou en pas à pas, `done` tout de suite ; reprise : pas en pause ni en pas à pas, `unchanged` ; sinon `done` tout de suite ; pas à pas et vérification : pas en pause, `frame.not_paused` ; pendant un pas à pas, `frame.control_in_progress`. **Groupe**, au retour de la piste X qui porte l'ordre, le conducteur juge contre la tenue H du groupe à cet instant et rend sa décision par la cellule de X. **Sans tenue** : pause : groupe déjà en pause, `unchanged` ; sinon tenue `Stopping` (A17.151) ; pas à pas et vérification : groupe pas tout en pause, `frame.not_paused` ; sinon contrôle (A17.153), puis tenue `Stepping` ; reprise : pas en pause, `unchanged` ; sinon reprise (A17.153). **H = `Stopping`** : pause : rejoint la tenue (son reçu ajouté, la même réponse au pas S ; X, coupée plus tôt, rejoue jusqu'à S) ; autre ordre : `frame.control_in_progress`. **H = `Stepping`** : pause ou reprise : arrête le pas à pas (A17.152) ; pas à pas, vérification : `frame.control_in_progress`. **H = `Checking`** (une reprise ou un pas à pas déjà accepté, dont le contrôle tourne dans le lot de service) : une pause gagne (A19.174) ; autre ordre : `frame.control_in_progress`. **H = `Failing`** (A17.155) : tout ordre : `frame.control_in_progress`. `frame.control_in_progress` est `retryable`, avec `details.retry_after_ms` (de `command.busy_retry_permille`) et `details.hold` (le genre de la tenue, son pas, le nombre de ses reçus) : un agent sait s'il doit d'abord mettre en pause. **Aucune réponse perdue ni rendue deux fois** : chaque reçu est dans une seule cellule, celle de la piste qui a reçu l'appel ; il sort de la tenue quand sa fin est posée ; `answer_held` le rend une fois (un reçu déjà rendu échoue, `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1. Une piste tient au plus deux reçus à la fois (le contrôle et ce qui l'arrête, ou deux pauses jointes) ; un troisième appel trouve la table pleine (`command.busy` de `hold_answer`), que le gestionnaire rend `frame.control_in_progress`. **Un appel envoyé par un système** (un menu de pause du jeu) suit les mêmes règles ; il n'a pas d'appelant, sa fin est relevée et ne part nulle part. **L'essai à blanc** dit ce que ferait l'appel : piste seule, la réponse ; groupe, « jugé par le conducteur au retour du lot », avec la tenue lue dans `view`, sans promesse ; il ne pose rien. **Codes** de ces commandes : `frame.not_paused`, `frame.unknown_track`, `frame.control_in_progress`, `frame.control_lot_failed`, `frame.control_stalled`, `frame.control_group_changed`, `frame.control_superseded` (A17.155, A19.174), `command.unavailable`, `command.invalid_arguments`, `command.cancelled` (table fermée), et l'erreur du contrôle d'un groupe.

- (A19.174) **Une pause pendant le contrôle d'un groupe gagne.** Quand H = `Checking`, une pause n'est pas répondue `unchanged`. La tenue note « pause demandée » et garde son reçu s'il vient d'un appel. Au retour du lot du contrôle, le groupe reste en pause, quel que soit le verdict. Le reçu de la reprise ou du pas à pas reçoit `failed`, `frame.control_superseded` (non `retryable`, `details` : l'invocation de la pause, nulle pour l'hôte). Le reçu de la pause reçoit `unchanged`, `{paused_at, members}`. Une pause de l'hôte pendant `Checking` fait de même, sans reçu. Pendant `Failing`, une pause d'un appel reste refusée `frame.control_in_progress` ; une pause de l'hôte n'y fait rien, puisque toutes les pistes vont s'arrêter. Code `frame.control_superseded` (une pause arrivée pendant le contrôle d'un groupe a gardé le groupe arrêté ; `details` : l'invocation de la pause). Essai : une case de plus à `crossed_controls_on_a_group_answer_once_each` (reprise d'une paire, pause pendant son contrôle : la paire reste en pause, deux réponses, une chacune).

- (A17.155) **Toute tenue finit, et chaque fin a son code.** (a) **Un lot d'une piste tenue échoue** (pause sur faute au pas f, pendant `Stopping`, `Stepping` ou une vérification), ou une piste est déjà en pause sur faute quand la tenue commence : la tenue passe en `Failing` ; les autres pistes ne visent plus S ni `until` : chacune s'arrête à son premier pas non planifié (un lot en vol finit, aucun n'est coupé) ; quand toutes sont en pause, chaque reçu reçoit `failed`, `frame.control_lot_failed` (non `retryable`), `details` : la piste et le pas de la faute, le code de la faute, le pas de pause de chaque piste ; pour un pas à pas, les pas joués. Une pause de l'hôte sur une piste d'un groupe passe par la même règle qu'un ordre de pause (elle ouvre ou rejoint `Stopping`). (b) **Une piste sort du groupe, le groupe est défait, ou une piste est retirée**, pendant la tenue : elle sort du compte (« toutes les pistes du groupe » compte les membres du moment). Piste retirée : sa table de commandes, fermée, a rendu ses reçus (`command.cancelled`, `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1 ; le conducteur les retire de la tenue sans rien poser. Piste vivante sortie du groupe : ses reçus reçoivent `failed`, `frame.control_group_changed` (non `retryable`) ; elle s'arrête à son premier pas non planifié. La tenue continue pour les autres pistes ; sans piste ni reçu, elle est retirée. (c) **Ne cale que ce qui n'avance plus, quel que soit le rythme.** Une piste tenue, sans lot de pas en vol, attend toujours une chose ; une piste déjà en pause attend les autres (`paused` dans `details`), et un lot en vol qui ne joue aucun pas (service, appels) n'y change rien. **Son heure** (`Due::At`, en `realtime`, à toute échelle de temps) ne cale jamais : l'horloge la fera venir. **Une image** (`lockstep`, pas variable) cale seulement si aucun étage n'a d'image à venir : pas de maître, ou un maître sans passe prévue (arrêté, ou fenêtre cachée sans cadence de fond). **Un battement** (`external`) cale seulement si la source est dite perdue. **Une place de son anneau** ou la contre-pression calent seulement si aucune image n'est en vol ni à venir pour la libérer. **Son graphe de pas**, l'emplacement vide pendant un changement du mode d'autorité (`004-point-de-service-et-publication.md` A13.103), cale toujours, un lot de service en vol ou non : ce lot ne joue aucun pas. Le délai `frame.command.hold_stall_ms` court à partir de l'instant où **toutes** les pistes de la tenue sont dans un cas qui cale ; il repart de zéro dès qu'une seule ne l'est plus (une image prévue de nouveau, une source retrouvée, un lot de pas lancé) ; un lot qui ne joue aucun pas ne le remet pas à zéro, quoi que la piste attende (essais `a_group_whose_tracks_both_wait_for_a_mode_stalls`, `a_lot_of_service_out_does_not_put_off_a_stall`). Au bout du délai, la tenue finit : chaque piste en pause à son premier pas non planifié ; chaque reçu : `failed`, `frame.control_stalled` (non `retryable`), `details` : par piste, son pas de pause et ce qu'elle attendait (une image, un battement, une place, son graphe de pas, ou les autres pistes quand elle est déjà en pause : `image`, `beat`, `place`, `graph`, `paused`) ; pour un pas à pas, les pas joués ; puis le réalignement de A19.177. Cette échéance entre dans le calcul du sommeil du conducteur (un minimum de plus) seulement tant qu'une tenue existe et qu'aucun de ses lots de pas n'est en vol ; un lot de service ou un lot sans pas n'empêche pas l'échéance. Une tenue au ralenti (`frame.time_scale` 0,001 : un pas toutes les 8,3 s à 120 Hz) ne cale donc jamais. Coût : seulement tant qu'une tenue existe, un test par piste tenue chez elle à chaque cycle, sur ce que `launch_steps` a déjà calculé (sa cause d'attente) ; rien sans tenue. Essai : `a_slow_control_does_not_stall` (`frame.time_scale` 0,001, `hold_stall_ms` 100 : un pas à pas de deux pas finit à `until`, sans calage). (d) **Un très long pas à pas** (100 000 pas en `realtime`) avance : ce n'est pas un calage ; il finit à `until`, par une pause ou une reprise (toujours admises, A17.152), ou par (a) à (c). L'appelant qui l'attend par MCP reçoit `pending` à l'échéance de son hôte (`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1 ; l'action continue, sa fin est relevée et dite par `frame.stepped`, et `frame.status` montre la tenue. (e) **La table de commandes d'une piste fermée ou rouverte** (fin de la boucle, piste rouverte) rend ses reçus `command.cancelled` ; le conducteur retire d'abord de toute tenue les reçus de cette piste et ne pose plus rien pour eux. (f) **L'annulation d'un appel par son client** ne défait pas une commande appliquée à sa frontière (`007-commandes-les-trois-surfaces.md` §3.12.2 : la place de l'hôte est rendue tout de suite (`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1, la tenue continue, sa fin ne trouve personne et reste relevée ; arrêter l'action, c'est `frame.pause` ou `frame.resume`. **Écarté** : arrêter la tenue quand le client annule (un drapeau partagé, lu par le conducteur à chaque retour d'un lot tenu, et une annulation qui défait une action déjà appliquée, contraire à la règle des frontières). Réglage : `frame.command.hold_stall_ms` (§9).

- (A19.177) **Un groupe arrêté à des pas différents se réaligne avant de rejouer.** Les pistes d'un groupe mises en pause par une commande sont au même pas. Après une fin en échec, un calage, ou une pause sur faute hors de toute tenue, elles peuvent ne pas l'être. `frame.status` le dit (`aligned: false`, et le pas de chaque piste), et le prochain pas à pas ou la prochaine reprise du groupe commence par les réaligner. **La règle** : un `frame.step`, un `frame.idle.check` ou un `frame.resume` sur un groupe dont les pistes en pause ne sont pas au même pas pose d'abord la tenue `Stopping { at: S }`, S étant le plus grand des pas de pause. Les pistes en retard jouent jusqu'à S, à leur heure, y compris une piste en pause sur faute, qui repart. Ensuite seulement viennent le contrôle du groupe (pour une paire, `may_resume` compare des mondes au même pas) puis l'ordre : `until = S + n` pour un pas à pas, la reprise au pas S. Si le réalignement échoue (nouvelle faute, calage), l'ordre finit par ce code (`frame.control_lot_failed`, `frame.control_stalled`), et le groupe reste désaligné. Le suivant réessaie, et rien ne bloque une fois la cause partie. **Cases de la table de A17.154**, groupe désaligné et sans tenue : pause : `unchanged`, `{members: [{track, paused_at}], aligned: false}` ; pas à pas, vérification, reprise : réalignement, puis l'ordre ; la réponse dit `realigned_from` (les pas de départ). Coût : rien sans groupe ; rien pour un groupe aligné (le test « alignés ? » n'est fait qu'au jugement d'un ordre). Essai : `misaligned_group_is_realigned_before_it_resumes` (une paire calée en marche liée, fenêtre cachée : désalignée ; la fenêtre revient ; `frame.resume` réaligne, passe le contrôle, reprend, une réponse).

- (A23.1) **`frame.pairing.destroy` et `frame.rollback.restore` se déclarent `destroy` avec la confirmation de leur classe.** `frame.pairing.destroy` porte `undo = none` et la marque `no_way_back`, admise parce qu'elle est nommée à l'écart daté du §13 de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (précision 15.42 (archive), point 63) ; son essai à blanc et son résultat disent « ne se défait pas ». Elle ne perd rien quand la paire est restée égale (les empreintes de `frame.pairing.status` le disent) : seul le monde d'un miroir qui a divergé est perdu. `frame.rollback.restore` garde ce qu'il abandonne (A24.1) : `undo = recoverable`, `undone_by = "frame.rollback.replay"`. Lot : `frame-L9` (après `commandes-destruction-annulable`). Essai : `pairing_destroy_equal_loses_nothing` (une paire égale : l'essai à blanc dit « rien de propre au miroir »).

- (A23.2) **La colonne « Destructrice ? » dit le retour de chaque commande qui retire ou remplace** (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)), sous la définition de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (une seule, celle de l'indice MCP) ; `frame.resim.run`, `frame.resim.disable` et `frame.output.activity.clear` se lisent comme dit en `009-surface-de-commande.md` A24.2 ; `frame.output.activity.list` est `observe`, non destructrice.

- (A24.1) (DEC-270 : quand garder de quoi revenir coûte peu, le moteur le garde) **Rembobiner une partie de test garde ce qu'il abandonne, et le rejoue à l'identique.** (a) **Ce qui est gardé** : à `frame.rollback.restore {track, tick}`, les actions de jeu que le journal des actions (`PlayLog`) tenait **après** `tick` ne sont plus effacées : elles passent, avec le pas où la piste les a quittées, dans une **branche abandonnée** de la piste, une seule (la plus récente). (b) **Le retour** : `frame.rollback.replay {track, dry_run?}` (option `rollback`) ramène la piste au pas du rembobinage (le monde, l'horloge et le journal, comme `restore`), puis rejoue les actions de la branche jusqu'au pas où elle avait été quittée, en une rafale (le même chemin que `frame.resim.run`) : le moteur étant déterministe, le monde est celui d'avant le rembobinage (`resim_without_change_is_identity`, §12, le prouve déjà pour un rejeu sans changement). Ce que la piste a joué entre le rembobinage et le rejeu devient à son tour la branche gardée : `replay` de nouveau échange les deux branches. (c) **La borne** : un rejeu n'est possible que si le pas du rembobinage est encore dans la fenêtre de retour (`ecs.rollback.window_ticks@<piste>`, dérivée de `command.play.max_lead_ms`) : au-delà, la branche est rendue, et `replay` est refusé par son nom (`frame.rollback_branch_expired`, avec le plancher de la fenêtre ; sans branche du tout, `frame.rollback_no_branch`) ; le résultat de `restore` le dit alors (`way_back` `{kind: "none", reason}`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.2). **Chiffré** : une action garde au plus `PLAY_ARGS_MAX_BYTES` (64) octets d'arguments et son estampille (de l'ordre de 32 octets) ; la branche tient au plus les actions de la fenêtre, `command.play.max_per_tick` × joueurs × pas de la fenêtre : pour un essai solo à 120 pas par seconde, 250 ms de fenêtre (30 pas) et 5 actions par pas au plus, **150 actions, environ 14 Kio** ; au défaut de P1 (64 joueurs), 9 600 actions, environ 900 Kio ; la capacité suit celle du journal (`command.play.pending_capacity`, jusqu'à 1 048 576 actions, environ 100 Mio à sa borne) ; la taille de l'estampille est `[à vérifier au départ de frame-L9]`. (d) **Le réglage** : `frame.rollback.keep_abandoned` (booléen, défaut vrai ; `reasoning` : DEC-270 ; portée projet et session ; pris à `frame.resim.enable`) ; faux, aucune branche, aucune mémoire, et `restore` porte la marque. La place de la branche est réservée avec le journal, à `frame.resim.enable` (la même capacité que le `PlayLog` de la fenêtre) : **aucune allocation** au rembobinage ni au rejeu. (e) **Déclarations** : `frame.rollback.restore` : `destroy`, `undo = recoverable`, `undone_by = "frame.rollback.replay"` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)) ; `frame.rollback.replay` : `destroy` (il remplace la branche jouée depuis), `undo = recoverable`, `undone_by = "frame.rollback.replay"` ; tous deux sous la confirmation de leur classe (une partie de test : pas d'accord de plus, DEC-270). Essais (`frame-L9`) : voir §12.

- (A62.1) **La part de `ecs.rollback.max_bytes`.** `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9 dit la borne « pour tout le processus, partagée à parts égales entre les mondes qui prédisent », recalculée « au lot de service de chaque piste qui prédit » ; le monde n'a aucune donnée globale (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1) et ne connaît pas les autres pistes. **`frame-L9` appelle `World::set_rollback_share(bytes)`** (`004-monde-entites-et-composants` 75.9 ; hors d'un pas) : au lot de service de chaque piste qui prédit, quand le nombre de pistes qui prédisent change (`frame.resim.enable`, `frame.resim.disable`, une piste qui naît ou s'arrête) ou quand `ecs.rollback.max_bytes` change, il donne à chaque monde qui prédit `max_bytes / n` ; une piste qui ne prédit pas ne reçoit rien. **Deux lectures par lot** quand rien ne change : le compte des pistes qui prédisent, et la version du réglage `ecs.rollback.max_bytes`. Essai (`frame-L9`) : `rollback_share_split_between_predicting_tracks` — deux pistes qui prédisent reçoivent chacune la moitié ; une troisième qui commence à prédire fait passer chacune au tiers au lot de service suivant ; celle qui s'arrête rend sa part. **Fichiers** : `src/resim/**`

- (A62.2) **L'étalonnage de la photo.** `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 choisit, par bloc, la forme ligne ou bloc par une part `p*` étalonnée « au démarrage, à côté de celui de la propagation », sur les workers de frame. Le monde écrit la fonction (`ecs-L10c`, dans `t3dd_ecs::rollback`) ; **la piste l'appelle au même endroit que `t3dd_ecs::spatial::calibrate_propagation`** (`src/conductor/cycle.rs`, hors de l'image, sur les workers de frame), sous l'option `rollback`, et en pose le résultat sur chaque monde qui prédit. Tant que l'appel n'est pas fait, le monde prend la forme ligne partout : le résultat est le même au bit près (`photo_forms_agree`), seul le coût change.

- (A62.5) **L'ordre des frères n'est pas un état simulé** (`004-monde-entites-et-composants` 75.21) : `ecs-L10a` retire `HierarchyLinks` (ordre des frères et numéro de nœud) des empreintes complète et par composant ; **la reprise d'une paire (§3.15) compare donc des empreintes par composant qui ne dépendent plus de l'ordre des frères** : deux mondes qui ne diffèrent que par cet ordre reprennent. `frame-L9` n'a rien à écrire pour cela ; son essai `pair_resumes_only_when_worlds_match` le couvre une fois `ecs-L10a` fusionné.
