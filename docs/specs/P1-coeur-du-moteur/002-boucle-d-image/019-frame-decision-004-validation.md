# frame — amendement 4
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 4 (2026-11-23, validé par DEC-233)** : ce que le lot L1 (temps et pistes) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `FrameError` est `t3dd_base::EngineError` ; les codes de L1 vivent dans `t3dd_frame::track::codes` : `frame.unknown_track`, `frame.track_limit`, et `frame.group_invalid` (groupe vide, piste nommée deux fois ou déjà groupée) | §4, §9 |
| 2 | `SimSpeed` garde `frame.time_scale` en virgule fixe (2⁻³²) : l'heure où un pas est dû et le pas dû à une heure sont des inverses exacts | §3.3 |
| 3 | `TrackClock::plan_lot(now, pending) -> LotPlan`, `complete_lot(plan, completed)`, `next_due() -> Due` ; `LotPlan` (premier pas, nombre, ancre, `SimStep`, durée variable, abandon) part avec le lot, le nœud 1 en tire `SimClock` ; `TrackClock` reste au conducteur | §3.3, §4 |
| 4 | abandon : au-delà de `max_backlog_ticks` pas dus, tout le retard est abandonné sauf le pas dû maintenant (nouvelle ancre au pas courant) ; cause « sortie en retard » si l'anneau n'a plus de place, « simulation en retard » sinon | §3.4 |
| 5 | pas variable : `SimStep` est la durée de ce pas ; le temps réel n'est lu qu'en `realtime`, sinon la durée nominale ; avant l'ancre, `tick_start` et `tick_at` rendent l'ancre ; au-delà de 2⁶⁴ ns, l'instant reste à cette borne ; `SimStep` nominal arrondi au plus proche | §3.3 |
| 6 | `external` : le pas dû au battement b se déduit de b et de la cadence de la source (aucune dérive) ; délai de perte et repli en `realtime` à L2. `lockstep` : `lockstep_substeps(projet, sortie)`, `lockstep_rate(sortie, n) -> Option<Rate>`, plan `min(substeps, place libre)` ; en `lockstep`, `max_pending_ticks >= substeps` (L2 le vérifie au chargement) | §3.3, §9 |
| 7 | les règles `auto` sont des calculs purs (`ticks_per_job_for_span`, `backlog_for_job`, `CatchupLimits::derived`) ; leurs enveloppes `fn(&FactView)` et la déclaration des réglages et des cibles `track_clock`, `frame_slots` reviennent à L6 (`settings.rs`) | §9, §14 |
| 8 | `DatedItem` n'a que `Settings(TrackDelta)` ; le lot qui apporte un genre d'entrée (suites des commandes en L3, joueurs d'une paire en L9, cellules en P6) y ajoute sa variante, une ligne dans `src/track/dated.rs`, raccordée à la fusion (DEC-234) | §3.6, §14 |
| 9 | `SimTrack` ne porte que les champs de L1 (nom, rôle, état, horloge, file, groupe) ; monde, emplacements et graphes sont gardés à côté par L2 et L3 ; l'identifiant d'une piste est sa place dans la table, réemployée ; les groupes vivent dans la table (`form_group`, `dissolve_group`, `group_of`) ; `GROUP_TRACKS = 2` est une constante de format | §3.5, §4 |

