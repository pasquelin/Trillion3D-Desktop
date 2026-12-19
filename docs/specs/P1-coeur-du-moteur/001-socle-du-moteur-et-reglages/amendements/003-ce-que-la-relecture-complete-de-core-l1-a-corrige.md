# Ce que la relecture complète de `core-L1` a corrigé dans l'interface

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 3 de cette spec.

**Précision (2026-11-20, validé par DEC-229)** : ce que la relecture complète de `core-L1` a
corrigé et qui touche l'interface. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | un `StableId` passé en valeur de message s'écrivait sans son tiret, et sa forme écrite ne se relisait pas ; un `f32` s'affichait comme un `f64` (`0.1_f32` donnait `0.10000000149011612`) | deux sortes de plus, `StableId` (13) et `Float32` (14), et leurs écrivains `stable_id` et `float32` ; `Wide` s'écrit sous la forme d'un `AssetId` ; 15 sortes sur 16 possibles avec 4 bits | §3.3, §4 |
| 2 | le contrat d'`EncodeArg` n'était pas écrit : un encodage qui écrivait zéro ou deux valeurs décalait toutes les suivantes sous le mauvais nom | une valeur par appel, écrit dans le trait ; `ArgWriter::write_all`, seul écrivain des valeurs d'un message (la macro `message!` s'en sert), retire une valeur mal encodée ; après une valeur retirée, plus rien ne s'écrit ; un texte laisse une place à chaque valeur qui le suit ; un gabarit qui nomme deux fois la même valeur, ou plus de 6 valeurs, est refusé à la compilation | §3.3, §4 |
| 3 | la graine de session n'avait pas de forme texte, alors que `id.session_seed` se donne en texte et que l'état d'une source se sauve ; une graine au bit de poids fort à 1 (réservé aux identités non tirées) passait | `SessionSeed::write_text` et `parse`, 16 chiffres hexadécimaux (`SESSION_SEED_TEXT_BYTES`) ; `IdSource::new` rend `Result` et refuse cette graine (`base.session_seed_not_drawn`) | §3.3, §4 |
| 4 | le tampon d'un code temporel avait 16 octets, un de moins que son plus long texte (`255:255:255;65535`) | `TIMECODE_TEXT_BYTES` = 17 ; une cadence de code temporel au-delà de 65 535 est refusée par un message qui dit la limite | §3.13, §4 |
| 5 | les listes de valeurs d'un mot-clé (refus « attendu : … ») étaient tenues à la main | `ALL` pour `ExtensionTrust`, `TimeScale` et `WallSource`, tenues par un test qui passe par un `match` sans joker | §4, §12 |

Tests ajoutés (§12, L1) : `dropped_value_never_shifts_the_next_under_its_name`,
`text_leaves_a_slot_to_each_value_after_it`, `built_message_fills_its_hint_from_its_details`,
`encoding_of_more_or_less_than_one_value_is_dropped`, deux tests de compilation (plus de 6 noms,
un nom en double), `timecode_text_holds_its_largest_fields`,
`timecode_rate_past_16_bits_names_the_limit`, `rational_time_fast_paths_match_wide`,
`session_seed_text_roundtrip`. Aucun `unsafe`, aucune dépendance nouvelle ; tailles inchangées
(`EngineError` 120 octets, `ErrorMessage` 64).
