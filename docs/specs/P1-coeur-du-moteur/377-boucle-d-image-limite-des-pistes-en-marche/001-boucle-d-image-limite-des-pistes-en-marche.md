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
- Le port d'avant reste inscrit tant qu'un lot revient par lui. Rien n'est réservé ni rendu sur le fil du conducteur.
- Une limite baissée ne retire aucune piste. Aucune piste ne naît tant qu'il en vit autant que la limite. Le port garde une place par piste vivante.
- La façade prend la limite (`ServiceSource::tracks_limit`). Les naissances qui attendent suivent la limite en vigueur ; leurs files doublent, faites par l'appel qui en a besoin. Les places qu'une fermeture peut nommer ne baissent jamais.
- Page d'aide : `docs/help/en/frame/frame.md`, « Changing the most tracks while running ».

### Essais

| Essai | Ce qu'il prouve |
|---|---|
| `a_limit_raised_then_lowered_runs_once_its_port_is_reserved` | limite relevée puis baissée ; la piste au-delà joue encore ; ajout refusé, puis permis après une hausse ; aucun lot perdu |
| `a_reload_of_the_limit_allocates_nothing_on_the_conductor_thread` | aucune allocation sur le fil du conducteur pendant le rechargement, ni après |
| `the_facade_is_told_the_limit_reloaded` | la façade reçoit la limite une fois |
| `a_port_replaced_with_lots_in_flight_is_dropped_off_the_conductor_thread` | deux pistes jouent ; le port d'avant, remplacé avec un lot en vol, est libéré par le nœud S6 ; le fil du conducteur n'alloue et ne libère rien |
| `a_reserve_of_a_slot_per_track_that_lives_is_taken_past_a_limit_lowered` | cinq pistes, limite 4 : un consommateur d'une place par piste vivante est inscrit |
| `a_limit_lowered_keeps_the_tracks_past_it` (table) | la table garde les pistes au-delà d'une limite baissée |
| `a_limit_raised_lets_as_many_births_wait_in_their_order`, `a_limit_lowered_keeps_the_births_waiting_and_the_places` (façade) | les naissances attendent selon la limite, dans leur ordre |

Essais vus en échec : sans `set_limit`, le premier essai échoue (256 au lieu de 300) ; un port fait sur le fil du conducteur fait échouer l'essai d'allocation (2 allocations). Un port d'avant libéré sur le fil du conducteur fait échouer l'essai des deux pistes (2 libérations). Une réserve jugée contre la seule limite est refusée (`frame.consumers_full`).

### Contrôles

`fmt`, `clippy` et `conformity` passent. Les essais de `t3dd_frame` et `t3dd_engine` passent (1 340).

### État de l'art (DEC-313)

Mise à jour par copie (RCU) : préparer hors du chemin, publier d'un coup, rendre l'ancien après le dernier lecteur. Sources : Wikipédia « Read-copy-update » ; LWN, « The rhashtable documentation I wanted to read » (2018) ; documentation de `arc-swap` ; documentation de `crossbeam_queue::SegQueue` (file à segments).
