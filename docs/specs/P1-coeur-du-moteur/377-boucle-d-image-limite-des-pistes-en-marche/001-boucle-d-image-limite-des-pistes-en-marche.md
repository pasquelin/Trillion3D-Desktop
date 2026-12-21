# 377 — `frame-limite-des-pistes-en-marche`

- **Famille** : P1
- **État** : PAS FAIT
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
- La façade prend la limite (`ServiceSource::tracks_limit`). Les naissances qui attendent suivent la limite en vigueur ; leurs files doublent, faites par l'appel qui en a besoin. Les places qu'une fermeture peut nommer ne baissent jamais.
- L'ordre des naissances vaut pour des appels qui se suivent. Deux appels qui se chevauchent n'ont pas d'ordre entre eux : un ordre strict prendrait un verrou sur le chemin de l'image.
- Les libérations d'une mesure des allocations sont écrites une fois, dans `t3dd_base::test_support` (`frees_counted`, prise par `allocations_and_frees_of!`). Les essais de `t3dd_settings` et de `t3dd_scene` emploient cette macro.
- Page d'aide : `docs/help/en/frame/frame.md`, « Changing the most tracks while running ».

### Essais

| Essai | Ce qu'il prouve |
|---|---|
| `a_limit_raised_then_lowered_runs_once_its_port_is_reserved` | limite relevée puis baissée ; la piste au-delà joue encore ; ajout refusé, puis permis après une hausse ; aucun lot perdu |
| `a_reload_of_the_limit_allocates_nothing_on_the_conductor_thread` | aucune allocation ni libération sur le fil du conducteur pendant le rechargement, ni après : `(0, 0)` |
| `a_port_too_small_for_a_track_born_since_its_order_is_ordered_again` | une piste naît entre la commande et le retour du port : le port trop petit n'est pas pris, un autre est commandé, puis pris |
| `a_port_refused_by_the_scheduler_leaves_the_limit_before` | l'ordonnanceur refuse le port (une seule place de port) : la limite d'avant reste, le journal le dit une fois, la valeur reste en attente, aucun port n'est commandé de nouveau ; la même valeur récrite ne commande rien ; la limite en vigueur puis la valeur récrites commandent un port, refusé et dit de nouveau |
| `a_port_replaced_without_a_main_track_is_let_go_at_its_return` (`tests/l2_cases/allocation.rs`) | sans piste principale, le port remplacé à l'ajout d'un étage est libéré au retour de son image |
| `the_counter_sees_a_free` (`t3dd_base`) | l'aide des allocations et des libérations voit une libération : un compte nul dit quelque chose |
| `the_facade_is_told_the_limit_reloaded` | la façade reçoit la limite une fois |
| `a_port_replaced_with_lots_in_flight_is_dropped_off_the_conductor_thread` | deux pistes jouent ; le port d'avant, remplacé avec un lot en vol, est libéré par le nœud S6 ; le fil du conducteur n'alloue et ne libère rien |
| `a_reserve_of_a_slot_per_track_that_lives_is_taken_past_a_limit_lowered` | cinq pistes, limite 4 : un consommateur d'une place par piste vivante est inscrit |
| `a_limit_lowered_keeps_the_tracks_past_it` (table) | la table garde les pistes au-delà d'une limite baissée |
| `a_limit_raised_lets_as_many_births_wait_in_their_order`, `a_limit_lowered_keeps_the_births_waiting_and_the_places` (façade) | les naissances attendent selon la limite, dans leur ordre |

Essais vus en échec : sans `set_limit`, le premier essai échoue (256 au lieu de 300) ; un port fait sur le fil du conducteur fait échouer l'essai d'allocation (2 allocations). Un port d'avant libéré sur le fil du conducteur fait échouer l'essai des deux pistes (2 libérations). Une réserve jugée contre la seule limite est refusée (`frame.consumers_full`). Un port d'avant libéré sur le fil du conducteur fait aussi échouer l'essai du rechargement : `(0, 2)` au lieu de `(0, 0)`. Sans le contrôle de la taille du port, l'essai du port trop petit échoue (6 au lieu de 7). Une limite prise malgré le refus fait échouer l'essai du refus (300 au lieu de 256). Une commande non annulée après le refus le fait aussi échouer : les lots ne reviennent jamais. L'aide disait « récris la valeur pour réessayer » : l'essai qui récrit la même valeur attend une seconde ligne au journal et en voit une seule ; l'aide, la spec et l'essai disent maintenant d'écrire d'abord la limite en vigueur.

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
| (d) | Après un refus du port, récrire la même valeur ne réessaie pas. Pour réessayer, on écrit la limite en vigueur, puis la valeur voulue. | Le registre dit un rechargement seulement quand la valeur qui gagne change. Un réessai seul commanderait un port refusé à chaque lot. |
| (e) | Une limite baissée sous les pistes vivantes n'en retire aucune. Aucune piste ne naît tant qu'il en vit autant que la limite. | Les autres moteurs font ainsi : une limite borne les créations, elle ne détruit rien. |
