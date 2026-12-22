# 377 — `frame-limite-des-pistes-en-marche`

- **Famille** : P1
- **État** : FAIT (fusionné le 2026-12-21)
- **Ce que c'est** : Boucle d'image : limite des pistes changée en marche

## Contenu

`frame-limite-des-pistes-en-marche` (inscrit le 2026-12-20, promesse sans code) — la spec de la boucle d'image dit que `frame.tracks.limit` se recharge en marche : écrire ce rechargement, et donner la limite aux tables de la façade. Après la fusion de `frame-bugs-vus`.

## Rapport

Rapport de l'implémenteur, avant la relecture complète et la conformité.

### Ce qui est fait

- `frame.tracks.limit` se recharge en marche, par la cible `completion_port`. La précision est écrite dans la spec de la boucle d'image (`010-reglages.md`, « précision de la limite en marche » ; ligne du port de fin du sommaire).
- Le nœud S2 de la piste principale rend au conducteur la valeur qui attend. Le nœud S6 du lot suivant réserve le port de fin neuf sur un ouvrier. Le conducteur le met en place, donne la limite à la table et à la façade, puis dit le port rechargé.
- Le port d'avant reste inscrit tant qu'un lot revient par lui. Avec une piste principale, rien n'est réservé ni rendu sur le fil du conducteur : le nœud S6 d'un lot de service réserve le port neuf et libère le port d'avant. Sans piste principale, aucun lot ne peut emporter un port remplacé : le conducteur le libère à son retour, sur son fil, hors du régime. Seul l'ajout d'un étage remplace alors un port.
- Une limite baissée ne retire aucune piste. Aucune piste ne naît tant qu'il en vit autant que la limite. Le port garde une place par piste vivante.
- La façade prend la limite (`ServiceSource::tracks_limit`). Les naissances qui attendent suivent la limite en vigueur ; leurs files doublent, faites par l'appel qui en a besoin. Les places qu'une piste née peut avoir ne baissent jamais ; une fermeture peut nommer toute piste vivante, même au-delà (issue #62).
- L'ordre des naissances vaut pour des appels qui se suivent. Deux appels qui se chevauchent n'ont pas d'ordre entre eux : un ordre strict prendrait un verrou sur le chemin de l'image.
- Les libérations d'une mesure des allocations sont écrites une fois, dans `t3dd_base::test_support` (`frees_counted`, prise par `allocations_and_frees_of!`). Les essais de `t3dd_settings` et de `t3dd_scene` emploient cette macro.
- Page d'aide : `docs/help/en/frame/frame.md`, « Changing the most tracks while running ».

### Essais

| Essai | Ce qu'il prouve |
|---|---|
| `a_limit_raised_then_lowered_runs_once_its_port_is_reserved` | limite relevée puis baissée ; la piste au-delà joue encore ; ajout refusé, puis permis après une hausse ; aucun lot perdu |
| `a_reload_of_the_limit_allocates_nothing_on_the_conductor_thread` | aucune allocation ni libération sur le fil du conducteur pendant le rechargement, ni après : `(0, 0)` |
| `a_port_too_small_for_a_track_born_since_its_order_is_ordered_again` | une piste naît entre la commande et le retour du port : le port trop petit n'est pas pris, un autre est commandé, puis pris |
| `a_port_refused_by_the_scheduler_leaves_the_limit_before` | l'ordonnanceur refuse le port (une seule place de port) : la limite d'avant reste, le journal le dit une fois, la valeur reste en attente, aucun port n'est commandé de nouveau ; le fichier du projet relu pareil ne commande rien ; la même valeur récrite (son attente redite) commande un port, refusé et dit de nouveau |
| `a_value_that_waits_written_again_the_same_is_said_again` (`t3dd_settings`, service) | une valeur qui attend, récrite pareille dans la session, redit son attente, pour une piste et pour la valeur commune ; l'entrée commune d'un réglage par piste redit l'attente de chaque piste qui la suit ; une valeur en vigueur récrite ne dit rien ; la réponse reste `Unchanged` |
| `a_value_that_waits_written_again_to_the_project_is_said_again` (`t3dd_settings`, `setting.project.set`) | une valeur du projet qui attend, récrite pareille : le fichier n'est ni écrit ni relu, le lot de l'écriture redit l'attente ; en vigueur, la même écriture ne dit rien |
| `a_value_that_waits_in_a_track_written_again_to_the_project_is_said_again` (`t3dd_settings`, `setting.project.set`) | un réglage par piste, dont la piste suit l'entrée du projet et attend : récrit pareil, l'attente de la piste est redite ; en vigueur, la même écriture ne dit rien (issue #79) |
| `a_value_that_waits_written_again_to_a_platform_is_said_again`, `a_value_that_waits_written_again_to_a_profile_is_said_again` (`t3dd_settings`) | une valeur d'une plateforme qui s'applique, ou d'un profil choisi, qui attend : récrite pareille par `setting.platform.set` ou `setting.profile.set`, son attente est redite ; en vigueur, la même écriture ne dit rien (issue #84) |
| `a_profile_written_again_under_a_session_value_says_nothing` (`t3dd_settings`) | la valeur qui attend vient de la session : le profil récrit pareil dessous ne redit rien (issue #84) |
| `a_value_that_waits_saved_the_same_is_said_again` (`t3dd_settings`, `setting.save`) | une valeur de la session qui attend, enregistrée dans le projet ou chez le joueur, gardée ou non dans la session, le fichier pareil ou non : son attente est redite ; en vigueur, rien (issue #84) |
| `a_choice_written_again_says_the_waits_of_its_profile_again`, `a_choice_written_again_under_that_of_the_session_says_nothing` (`t3dd_settings`) | le même choix d'un sélecteur récrit dans le projet, chez le joueur ou dans la session : l'attente de la valeur que son profil donne est redite, aussi quand ce profil règle un autre sélecteur ; un choix masqué par celui de la session ne redit rien (issue #99) |
| `a_limit_written_again_says_the_wait_of_the_value_it_bounds_again` (`t3dd_settings`) | la même limite d'une plateforme récrite : l'attente de la valeur qu'elle borne est redite ; une limite qui ne borne rien ne redit rien (issue #99) |
| `a_name_addressed_to_a_track_is_refused_before_the_project` (`t3dd_settings`, `setting.project.set`) | un nom adressé à une piste (`room.shelves@0`) est refusé, aucun fichier n'est écrit ; le nom commun est admis (issue #79) |
| `a_port_replaced_without_a_main_track_is_let_go_at_its_return` (`tests/l2_cases/allocation.rs`) | sans piste principale, le port remplacé à l'ajout d'un étage est libéré au retour de son image |
| `the_counter_sees_a_free` (`t3dd_base`) | l'aide des allocations et des libérations voit une libération : un compte nul dit quelque chose |
| `the_facade_is_told_the_limit_reloaded` | la façade reçoit la limite une fois |
| `a_port_replaced_with_lots_in_flight_is_dropped_off_the_conductor_thread` | deux pistes jouent ; le port d'avant, remplacé avec un lot en vol, est libéré par le nœud S6 ; le fil du conducteur n'alloue et ne libère rien |
| `a_reserve_of_a_slot_per_track_that_lives_is_taken_past_a_limit_lowered` | cinq pistes, limite 4 : un consommateur d'une place par piste vivante est inscrit |
| `a_limit_lowered_keeps_the_tracks_past_it` (table) | la table garde les pistes au-delà d'une limite baissée |
| `a_limit_raised_lets_as_many_births_wait_in_their_order`, `a_limit_lowered_keeps_the_births_waiting_and_the_places` (façade) | les naissances attendent selon la limite, dans leur ordre |

Essais vus en échec : sans `set_limit`, le premier essai échoue (256 au lieu de 300) ; un port fait sur le fil du conducteur fait échouer l'essai d'allocation (2 allocations). Un port d'avant libéré sur le fil du conducteur fait échouer l'essai des deux pistes (2 libérations). Une réserve jugée contre la seule limite est refusée (`frame.consumers_full`). Un port d'avant libéré sur le fil du conducteur fait aussi échouer l'essai du rechargement : `(0, 2)` au lieu de `(0, 0)`. Sans le contrôle de la taille du port, l'essai du port trop petit échoue (6 au lieu de 7). Une limite prise malgré le refus fait échouer l'essai du refus (300 au lieu de 256). Une commande non annulée après le refus le fait aussi échouer : les lots ne reviennent jamais. Issue #71 : récrire la même valeur après un refus ne réessayait pas. Sans la correction, l'essai du refus attend une seconde ligne au journal et en voit une seule ; les deux essais de `t3dd_settings` voient une liste d'attentes vide au lieu de la valeur.

### Contrôles

`fmt`, `clippy` et `conformity` passent. Les essais de `t3dd_frame` et `t3dd_engine` passent (1 340).

### État de l'art (DEC-313)

Mise à jour par copie (RCU) : préparer hors du chemin, publier d'un coup, rendre l'ancien après le dernier lecteur. Sources, vérifiées sur internet :

- Wikipédia, « Read-copy-update » : https://en.wikipedia.org/wiki/Read-copy-update
- LWN, « The rhashtable documentation I wanted to read » (2018) : https://lwn.net/Articles/751374/
- documentation d'`arc-swap` : https://docs.rs/arc-swap/latest/arc_swap/
- documentation de `crossbeam_queue::SegQueue` (file à segments) : https://docs.rs/crossbeam-queue/latest/crossbeam_queue/struct.SegQueue.html

### Choix faits en l'absence du mainteneur

| Point de la précision | Choix | Raison |
|---|---|---|
| (b) | « Quand aucun lot n'est en vol » se lit pour le port d'avant : le port neuf sert dès son retour, le port d'avant reste inscrit jusqu'au retour de son dernier lot. | Sous charge, un instant sans aucun lot en vol peut ne jamais venir : la valeur n'entrerait jamais en vigueur. |
| (d) | Après un refus du port, récrire la même valeur réessaie (choix du conducteur, issue #71). Le registre redit l'attente d'une valeur récrite pareille qui attend encore son rechargement ; le conducteur commande alors un port. Une valeur en vigueur récrite ne relance rien ; un port déjà commandé pour la même valeur n'est pas commandé deux fois ; le fichier du projet relu sans changement ne relance rien. La réponse reste `Unchanged`, au contraire du texte de l'issue. Le graphe des étapes, qui attend lui aussi des valeurs, se reconstruit une fois de plus pour une valeur récrite pendant sa reconstruction, hors de l'image. | `Unchanged` dit que la valeur n'a pas changé : aucun fichier écrit, aucune version neuve. Un appelant qui lit ce statut reste juste. Le réessai passe par l'attente redite, pas par le statut. Le graphe ne garde pas la valeur de sa recette en vol : il ne peut pas reconnaître une valeur redite. Le coût est une compilation de plus, hors de l'image ; elle réessaie aussi un graphe refusé. Une écriture pareille à chaque lot retarde le nouveau graphe tant qu'elle dure. Dans l'app de référence, réécrire une variable de console à la même valeur relance son effet : la variable ne compare pas la valeur et appelle de nouveau ses rappels de changement. La personne réessaie donc en récrivant la valeur. Trillion3D Desktop garde ce geste, sans relancer ce qui est déjà en vigueur. Un réessai seul, sans écriture, commanderait un port refusé à chaque lot. |
| (e) | Une limite baissée sous les pistes vivantes n'en retire aucune. Aucune piste ne naît tant qu'il en vit autant que la limite. | Les autres moteurs font ainsi : une limite borne les créations, elle ne détruit rien. |

### À la fusion (2026-12-21)

Relecture complète et conformité faites. Contrôle complet des lots réunis du 2026-12-21 (nuit) : toutes les étapes passent ; quatre essais ou listes corrigés à la réunion, puis relancés.
