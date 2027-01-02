# 122 — `scene-L10`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : seconde passe (DEC-143) : fusion à trois voies champ par champ (scene.merge), son algorith

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Lot** : `scene-L10` (seconde passe)
- **Lots qui en dépendent, directement ou non** : 9
- **Directement** : 2
- **Pourquoi il compte** : la fusion des scènes ; précède `scene-L7` et `commandes-L6` (`t3dd merge-driver`) ; attend `commandes-L1` et `L2`, fusionnés bien avant

## Rapport

Le code est écrit et relu en entier. La conformité reste à passer. Les choix sont dans `006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md`, A30.1 à A30.3.

### Point par point

| Point | État | Essais |
|---|---|---|
| Fusion par identité, composant et champ | fait | `merge3_disjoint_fields_clean`, `merge3_same_field_conflict_listed`, `merge3_moved_and_changed_clean`, `merge3_removed_and_changed_listed`, `track_merged_by_target`, `overrides_and_metadata_are_leaves` |
| Aucune fusion fausse | fait | `merge3_random_against_oracle` (10 000 fusions au hasard, contre un modèle écrit à part) ; `a_merge_loses_nothing_and_invents_nothing` (3 000 fusions avec en-tête, pistes, métadonnées et commentaires : rien de perdu, mêmes valeurs dans les deux sens, second passage sans effet, fins de ligne de Windows) |
| Inclusion ou variante retirée des deux côtés : les autres restent, une fois chacune | fait | `what_both_sides_took_away_moves_nothing_else` |
| Deux versions d'un type dans une surcharge ou une piste | fait | `one_field_overridden_at_two_versions_is_listed` |
| Surcharge qui retire, changement caché dessous | fait | `a_change_hidden_by_an_override_that_removes_is_listed`, `a_removal_of_a_delta_that_hides_a_change_is_listed_then_settled` |
| Deux variantes de même nom : chacune garde ses surcharges | fait | `two_variants_of_one_name_keep_their_overrides` |
| Version coupée | fait | `a_version_cut_to_nothing_is_refused` |
| Résultat canonique, toujours relisible | fait | `merge3_output_is_canonical`, `merge3_random_against_oracle` |
| Objets qui reviennent, boucles de parents, identités doubles | fait | `an_object_removed_comes_back_when_the_other_side_needs_it`, `two_moves_that_close_a_loop_keep_our_parents`, `a_loop_of_a_version_broken_already_is_undone_and_listed`, `two_new_objects_of_one_identity_are_listed` |
| Tranches | fait | `the_files_of_shards_are_merged_one_by_one`, `a_change_of_shards_is_listed_file_by_file_and_merged_whole`, `a_document_in_shards_is_merged_whole_and_laid_out_again` |
| Blocs à deux versions, `migrate` | fait | `a_block_at_two_versions_is_taken_or_listed`, `merge3_version_split_migrated_in_host` |
| Fonction du pilote, repli sur la fusion de texte de git | fait | `the_driver_writes_the_merge_in_our_file`, `merge_driver_falls_back_to_git_text` |
| `scene.merge` | fait, non inscrit | `the_command_merges_documents`, `a_file_changed_meanwhile_is_never_overwritten` |
| `scene.conflict.list`, `scene.conflict.set` | fait, non inscrits | `a_conflict_is_listed_then_settled`, `each_sort_of_place_takes_either_side`, `a_value_that_is_not_one_is_refused`, `a_conflict_of_an_object_gone_goes_with_it`, `a_conflict_of_an_unknown_component_is_settled` |
| Sans le moteur (l'option `engine`) | fait | l'étape `settings-no-default` de `tools/check.sh` joue `tests/merge.rs` ainsi |
| Réglage `scene.merge.max_conflicts` | fait | `the_most_conflicts_follow_the_project`, `too_many_conflicts_give_the_merge_up` |

### Essais vus rouges

Les fautes sont posées dans une branche d'essai, lue puis supprimée. Chaque essai du tableau a échoué avec sa faute. Les essais de `tests/merge.rs` passent avec l'option `engine` et sans elle.

| Faute posée | Essais rouges |
|---|---|
| un composant changé des deux côtés ne lit plus sa base | `merge3_disjoint_fields_clean` |
| le parent changé d'un seul côté devient un conflit | `merge3_moved_and_changed_clean` |
| un conflit de champ porte une autre sorte | `merge3_same_field_conflict_listed` |
| le retrait l'emporte sur le changement | `merge3_removed_and_changed_listed` |
| les blocs ne montent plus à la version du code | `merge3_version_split_migrated_in_host` |
| le texte s'ajoute à celui d'avant | `merge3_output_is_canonical` |
| le repli garde notre texte tel quel | `merge_driver_falls_back_to_git_text` |
| les pistes ne sont plus séparées par leur cible | `track_merged_by_target` |
| toutes les fautes du premier passage | `merge3_random_against_oracle` |
| le défaut du réglage diffère de celui du pilote | `the_most_conflicts_follow_the_project` |
| la version coupée est acceptée | `a_version_cut_to_nothing_is_refused` |
| deux versions d'un type sont deux places | `one_field_overridden_at_two_versions_is_listed` |
| une surcharge qui retire ne dit rien | `a_change_hidden_by_an_override_that_removes_is_listed` |
| les objets d'une identité double retirée ne reviennent pas | `two_new_objects_of_one_identity_are_listed` |
| une surcharge d'objet entier est prise pour l'objet | `each_sort_of_place_takes_either_side` |
| un conflit dont la place a disparu est refusé | `a_conflict_of_an_object_gone_goes_with_it` |
| un composant inconnu est relu comme un seul bloc | `a_conflict_of_an_unknown_component_is_settled` |
| ce que les deux côtés retirent manque à l'ordre | `a_merge_loses_nothing_and_invents_nothing`, `what_both_sides_took_away_moves_nothing_else` |
| un objet retiré par `[[removed]]` ne dit rien | `a_removal_of_a_delta_that_hides_a_change_is_listed_then_settled` |
| les surcharges de deux variantes de même nom se mélangent | `two_variants_of_one_name_keep_their_overrides` |
| une courbe est prise pour l'objet | `each_sort_of_place_takes_either_side` |

Le modèle écrit à part a trouvé trois défauts du code ou du modèle avant la livraison : une référence déjà dans la base ramenait un objet ; une boucle venue d'une version déjà cassée restait sans conflit ; une même référence écrite des deux côtés ne ramenait pas l'objet.

### Ce qui reste à d'autres lots

- `scene-L7` (spec 119, qui liste ces points) inscrit `merge::commands::SET`, publie `merge::MergeHost`, émet `scene.changed`, et prend un document ouvert comme version.
- `commandes-L6` écrit l'outil `t3dd merge-driver`, qui appelle `merge::merge_files`.
- Le banc `prep-scene-fusion` mesure la durée d'une fusion : aucun chiffre n'est publié ici.
