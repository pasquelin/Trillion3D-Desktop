# frame — amendement 38, suite 5
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 38, les scénarios.** Pour chacun, ce que faisait le code d'avant et pourquoi la règle du point 2 le tient. « B » est une vue placée avant « C » dans l'anneau ; les pistes jouent 120 pas par seconde.

| Scénario | Avant | Avec la règle | Pourquoi | Essai |
|----------|-------|---------------|----------|-------|
| Tour 1 : une vue à 15 images par seconde, huit lots par image (point 2 (d) d'avant) | Reprise unique : jamais reçue | La vue saute 7 emplacements par image, doit depuis sa `held` ; ses lots portent la dette ; son image suivante prend le plus récent, qui la continue | S3, S4 ; point 2 (l) | `a_skipping_stage_gets_what_it_skipped` |
| Tour 1 : emplacement repris par un lot | Corrigé au tour 1 | La perte est notée au lancement du lot qui reprend, qui la porte lui-même | S4 | `a_taken_back_slot_is_published_again` |
| Tour 1, 10 (a) : image refusée | Corrigé | Ses lectures ne s'appliquent pas, ses libérations si | point 2 (c), (d) | `a_refused_image_moves_no_run` |
| Tour 1, 10 (b) : piste immobile | Corrigé | Aucun `through` neuf : `lost_past` faux, rien n'est dû | S2 | `a_still_track_owes_nothing` |
| Tour 1, 10 (c) : vue lente | Corrigé | Montrée à chaque image lancée ; deux de ses périodes au moins | point 2 (i) | `a_slow_view_is_never_hidden` |
| Tour 1, 10 (d) : piste qui doit, endormie | Corrigé | `carry` plein : pas de sommeil, réveil quand l'image part | point 2 (j) | `a_track_that_owes_is_woken_and_paid` |
| Tour 1, 10 (e) : lot sans pas puis faute | Corrigé | La reprise reste dans le lot tant que le nœud 1 ne l'a pas donnée, rendue par l'emplacement sur faute | points 7 et 15 | `a_resume_kept_by_a_lot_without_a_step_is_sent_again_after_a_fault` |
| Tour 1, 10 (f) : vue ajoutée en marche | Une complète, par la prise de tout | Une complète, gardée jusqu'à elle | S5, S6 | `a_stage_added_while_the_track_plays_costs_one_complete_publication` |
| Tour 1, 10 (g) : reprise avant l'ouverture | Corrigé | Une vue en attente ne perd rien de partiel ; la complète est gardée | point 2 (d), (g) | `a_slot_taken_back_before_a_run_opens_owes_nothing` |
| Tour 1, 10 (j) : piste jamais publiée | Corrigé | Aucune reprise posée ; la première publication est complète et gardée | point 4 | `an_ordinary_lot_carries_no_resume` |
| Tour 2, 11 (a) : B libère la complète qui va à C | Une complète par lot pendant une image de B | B ne libère pas un emplacement gardé : il le lit et le passe à C | S5 | `a_stage_waits_no_more_for_a_complete_publication_another_skipped` |
| Tour 2, 11 (b) : reprises partielles | Corrigé | Une perte partielle ne demande jamais « jamais » | S6 | `partial_slots_taken_back_ask_no_complete_publication` |
| Tour 2, 11 (c) : vue sur nouvelle immobile | Corrigé | Rien perdu : elle reste ouverte et ne redemande rien | S9 | `a_view_with_nothing_to_draw_is_not_given_the_whole_scene_again` |
| Tour 2, 11 (d) : la place laissée | Corrigé | Inchangée ; la garde ne retire aucun emplacement aux reprises | S7 | `a_view_added_never_holds_the_slots_of_the_master`, `taking_every_slot_still_spares_the_last` |
| G1 : B 4 devant C 15, seize emplacements ; B 15 devant C 4, cinq emplacements | 1 200 complètes sur 1 200 lots | Les lots reprennent d'abord les emplacements que B sauterait ; la dette de chaque vue ne se remet jamais à zéro ; aucune complète n'est portée par chaque lot | S2, S6 ; point 2 (h) | `a_view_robbed_at_each_lot_is_paid_when_it_reads`, `a_new_loss_keeps_the_debt` |
| G2 : B 15 devant C 4 ; B 30 devant C 10, seize emplacements, puis immobile | C jamais juste | La dette de C ne tombe que par une image de C ; chaque lot jusque-là porte sa `held` ; son image suivante prend un emplacement qui la continue | S2, S3 | `a_slow_view_behind_a_fast_one_pays_its_own_debt` |
| G3 : vue à 4, 15, 120 ajoutée derrière B à 15 | 41, 25, 17 complètes ; la vue à 4 jamais juste | Une complète, gardée : B la lit et la passe | S5, S6 | `a_view_added_behind_another_costs_one_complete_publication` |
| G4 : vue ajoutée, encore en attente, puis cachée | Plus rien ne redemande : fausse pour toujours ; avec la règle sans R1, la boucle : revenue, sa première image ne prend aucun emplacement, elle reste cachée, la reprise suivante la referme et la repasse (vide après trois images de retour, deux emplacements) | R1 : son image de retour la montre, elle n'est plus refermée ; la complète l'attend, gardée | S5, S9 ; R1 | `a_view_hidden_before_its_run_opens_gets_the_scene_back` |
| F5 : vue sur nouvelle immobile plus de 500 ms, puis le mouvement, anneau plein | Comptée cachée, une complète de trop | Au repos, jamais cachée ; sortie du repos, montrée | point 2 (i) | `a_view_at_rest_is_not_hidden` |
| F10 : `hidden_after_periods` à 1 | Vue lente jugée cachée à l'échéance de son image | Comparaison stricte, borne basse 2 | point 9 | `a_view_a_hair_late_is_not_hidden` |
| Constat neuf : B cachée devant C | C affamée | B fermée et passée à la première reprise | S8 | `a_hidden_view_does_not_starve_the_view_behind_it` |
| S8 : vue cachée en attente depuis son ajout, devant C, deux emplacements | Avec l'exemption de R2 à la reprise ordinaire : jamais fermée ni passée (aucune reprise forcée), C affamée pour toujours | R2' : la reprise ordinaire la ferme et la passe | S8 ; R2' | `a_hidden_view_does_not_starve_the_view_behind_it` |
| Coût admis : une vue qu'un anneau trop petit affame (B à 15 images par seconde, deux emplacements, une vue C ajoutée derrière) | — | B, privée d'emplacements à certaines images, compte comme cachée, se ferme et redemande la scène : trois publications complètes gardées pour C mesurées (pas 16, 49 et 73), coût que borne le point 2 (i) | point 2 (i), (k) | `a_view_hidden_before_its_run_opens_gets_the_scene_back` |
| Dû né juste avant une pause | Attend le pas suivant | Inchangé : remis | point 14 (a) | — |

