# frame — amendement 8
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 8 (2026-11-24, validé par DEC-233)** : ce que l'écriture de `frame-L2` a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | l'ordonnanceur est passé aux méthodes du conducteur qui en ont besoin (`new(settings, waiter, attached, scheduler, drive)`, `add_track(scheduler, spec, world, graphs)`, `add_output_stage(scheduler, name, stage)`, `run(scheduler, services)`, `cycle(scheduler, services, now)`, `run_one_image(scheduler, services, host_time, display_at)`) : l'installation des graphes, l'inscription du port et la période visée sont sur `Scheduler` ; `add_track` reçoit ses graphes liés (`TrackGraphs`) : une piste n'existe jamais sans eux ; seul `add_output_stage` existe | §4 |
| 2 | `OutputStage` gagne `next_due()`, `rate()` et `image_done(report, copies)` ; `image_due` prend `&mut self` ; après `image_due(now)`, `next_due()` est après `now` ou vide | §4 |
| 3 | le port a, en plus du drapeau par lot, un drapeau « tout lot qui rentre réveille », posé avant de dormir quand un lot en vol changerait ce que fait le conducteur avant son échéance ; le port dépose puis lit, le conducteur pose puis relit la file : aucun réveil perdu ; le conducteur désinscrit son port à sa fermeture (`close`) | §3.5 |
| 4 | avec plusieurs étages de sortie, un emplacement publié passe d'étage en étage dans leur ordre, puis redevient libre ; ses pas comptent dans la contre-pression jusqu'au dernier étage | §3.6 |
| 5 | l'anneau (L2) ne porte que l'index des segments ; `frame-L4` ajoute ses champs (voies, canaux) à `FrameSlot` dans `src/ring/mod.rs` (exception écrite) | §3.6, §14 |
| 6 | `TrackHook::validate_graph` prend `&GraphSpec` (le type `GraphDescriptors` n'existe pas) ; `frame-L9` y lira les attributs des systèmes quand `ecs-L6` les déclare | §4 |
| 7 | `ServiceBundle` porte la charge de la façade sans nommer son type (`Box<dyn Any + Send>`, `t3dd_module` est au-dessus de `t3dd_frame`) ; `ServiceDemand` est un petit ensemble de raisons (modules, vidage, graphes, redimensionnement, faits, scène) ; la source reçoit le `DedicatedContext` de l'ordonnanceur tel quel (amendement 20 point 191) ; `FrameSettings` vit dans `src/conductor/config.rs` jusqu'à `frame-L6` | §4 |
| 8 | réglage neuf `frame.wait.precision_window` (entier, défaut 1 024 réveils, bornes 64 à 65 536 ; la fenêtre glissante de la précision de l'attente, §3.16 point 7), déclaré par `frame-L6` ; la capacité de l'anneau de la source d'horloge suit une règle (deux fois les battements de `frame.clock.external_timeout_periods`), sans réglage | §3.16, §9 |
| 9 | en `lockstep`, `max_pending_ticks` est relevé au nombre de pas par image quand il est plus bas (au lieu d'être vérifié au chargement), et le journal le dit ; un pas variable fait un pas par image du maître de phase (un par cycle sans étage) | §3.16 |
| 10 | un lot de pas ou de service qui échoue met la piste en pause (`stage_failed`) ; une image qui échoue est comptée ; un graphe de service refusé à l'installation est compté (`service_graphs_refused`) ; codes neufs `frame.wrong_drive`, `frame.unknown_output`, `frame.scheduler_refused` | §3.5, §9 |
| 11 | `FutexDeadlineWaiter` (Linux, Android) attend une échéance absolue sur l'horloge monotone : la clé `rustix` du workspace gagne l'option `time` (même crate, même licence), `frame-L2` l'écrit ; les instants du moteur sont convertis une fois par attente vers l'horloge du système | §3.5, §10 |
| 12 | renvoyés à d'autres lots : le réveil anticipé des workers avant un lot de pas (`prewake`) à `frame-L8`, avec ses mesures ; le saut des pas vides d'une piste endormie jusqu'à un pas à `frame-L5` ; la naissance et le retrait d'une piste au nœud S2 à `frame-L3` ; les 2 µs du cycle au banc `bench/frame-pipeline` | §14 |

