# frame — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié
Index : [frame.md](../frame.md)

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures préparatoires (DEC-223, qui remplace l'ordre
de DEC-107). Chaque point qui attendait une mesure porte ici **le défaut que le code prend en
attendant** (l'option la plus probable d'après les mesures et essais déjà faits, sur la seule machine
de mesure, DEC-148), **le banc qui tranchera** et **la règle qui choisira** : sauf mention, DEC-103 et
DEC-130, l'option plus rapide au-delà du bruit de la règle commune l'emporte, sans seuil relatif, et
dans le bruit le défaut reste. Chaque défaut est un réglage déclaré, ou une forme cachée derrière une
interface de ce design (DEC-105) : changer d'option plus tard est un changement de valeur, par
amendement, jamais une réécriture. Aucun nouveau banc n'est lancé avant la validation ; les parties A et
D de `prep-frame-attente` sont dans la série de nuit déjà prête.

**Points à trancher par la mesure**

| # | Point | Défaut pris en attendant | Banc qui tranche | Règle |
|---|-------|--------------------------|------------------|-------|
| TM-F1 | attente du conducteur avec sa classe posée (Q-W1, Q-W2) | `frame.wait.method = park` hors de Windows et de Xbox (`helper_sleep` là, §3.16), `frame.wait.spin_margin_us = 0` ; le retard mesuré (environ un quart de l'attente, jusqu'à environ 5 ms, macOS) publié comme **défaut ouvert**, pas comme limite (§3.5, amendement 22) | `prep-frame-attente`, partie A rejouée avec la classe du conducteur posée, et les voies de l'amendement 22 (lot `frame-attente-mesure`) | budgets absolus de Q-W1 (p99 ≤ 250 µs, p99,9 ≤ 1 ms, sans dérive), pour au plus 2 % d'un cœur à 120 Hz ; la voie qui les tient au moindre coût devient le défaut (lot `frame-attente-precise`) ; aucune : question au mainteneur, chiffres à l'appui ; entre méthodes qui tiennent, DEC-130 |
| TM-F2 | colonnes à double tampon (Q-W7) | **pas de double tampon** : copie des seules entités qui ont bougé, sur `frame.publish.threads = auto` (§3.9) | `prep-frame-attente`, partie D au calme (série de nuit) | budget absolu de Q-W7 : 10⁶ entités publiées sous 1,5 ms au meilleur nombre de threads ; manqué au calme, l'amendement « colonnes à double tampon » est proposé (il touche aussi `ecs.md`) ; la publication ne lit les colonnes que par les marques et le placement d'`ecs.md`, et les voies ne changent pas |
| TM-F3 | le cycle image par image (DEC-181) | le cycle `lockstep` écrit au §3.16 point 2, codé par `frame-L2` sans attendre le banc | `prep-image-par-image` (fiche écrite, banc pas écrit) | une vérification : identité au bit près, aucune image sautée, aucun temps abandonné ; un écart est un défaut corrigé par amendement ; délai et mémoire publiés sans seuil |
| TM-F4 | durée de rattrapage (`frame.sim.catchup_span_ms`) | 67 ms, par la règle écrite au §3.6 (borne basse des défauts publiés, latence la plus basse) | `bench/frame-pipeline` (`frame-L8`), rattrapage à 60, 120, 240 Hz | **ne peut que monter** : 67 reste s'il n'abandonne aucun temps sur les retards ordinaires mesurés (p99,9, sans accroc provoqué) ; sinon la plus petite durée au-dessus qui les couvre, le retard total (deux lots) sous 333 ms, soit au plus 166 ms par lot |
| TM-F5 | valeur des fondus (`frame.interpolation.blend_span_ms`, `frame.late.blend_span_ms`) ; leur unité, la durée, est tranchée par DEC-224 (question 5 (a) ci-dessous) | 67 et 33 ms, soit `blend_ticks = auto` : 8 et 4 pas à 120 pas par seconde, 4 et 2 à 60, 16 et 8 à 240 | `bench/frame-pipeline` (aucun saut de τ à 60, 120, 144, 240 Hz) ; `bench/latence` (P2) | le plus court qui ne montre aucun saut de τ ; la latence d'entrée la plus basse au-delà du bruit (DEC-130) |
| TM-F6 | les budgets et valeurs marqués `to_measure:` ou `[à mesurer : …]` des bancs annoncés de P1 : cycle du conducteur ≤ 2 µs (§3.5), pas vide ≤ 25 µs (§3.7, §3.10), coût des barrières (risque ci-dessous, `bench/ordonnanceur`, « pas vide »), fenêtre et marges de D (§9), budget du service (§9), historique (§9), rafales et session solo (§3.15) | les valeurs écrites aux lignes de §9 et aux sections nommées | `bench/frame-pipeline`, `bench/scene-immobile-cpu` (`frame-L8`) ; `bench/resimulation`, `bench/session-solo` (`frame-L10`) ; `bench/ordonnanceur` (`ordonnanceur-L6`) | DEC-130 entre deux valeurs ; les budgets absolus restent des budgets, et un budget manqué est un défaut corrigé avant de rendre (DEC-080) |
| TM-F7 | ce qui se mesure dans un chantier suivant : seuil de la voie « processeur » de l'interpolation (P3), retard d'un son en P6b, cadence et pas des effets (P6b) | les valeurs écrites (§3.9, §3.16 point 11, §3.17 point 3) | les bancs de P3 et de P6b | celle de chaque ligne ; hors de P1 |

**Défauts corrigés le même jour** :

| Défaut | Où | Correction |
|--------|----|------------|
| la durée de rattrapage reprise de Trillion3D sans raison à elle (origine non établie, DEC-073) | §3.6, §9 | une règle écrite (borne basse des moteurs publiés : Godot, Bevy, Unity, sources lues le 2026-11-19), et la mesure qui la confirmera (TM-F4) ; la question n'est plus posée au mainteneur |
| « avant la porte » : la partie A rejouée, Q-W7, la question du double tampon, les réponses de `prep-image-par-image` attendues par `frame-L2` | §3.5, §3.9, §3.16, §10, §14 | points à trancher par la mesure, chacun avec son défaut ; `frame-L2` n'attend plus `prep-image-par-image` |

**Ce que les lots en attendent** : rien de neuf à coder. `frame-L2` code `park`, la limite publiée et
le cycle `lockstep` ; `frame-L4` la publication sans double tampon ; `frame-L6` déclare les défauts
ci-dessus, les deux réglages de durée des fondus (`frame.interpolation.blend_span_ms`,
`frame.late.blend_span_ms`) et la règle `auto` des deux fondus (question 5 tranchée en (a) par
DEC-224) ; `frame-L4` ne change pas.

### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où

Source : la relecture de cohérence des designs soumis de P1, vérifiée dans le texte et, pour les
chiffres, dans `bench/resultats/P1/prep-frame-attente.json`. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| cinq nœuds exclusifs par pas ; nœud 8 « exclusif puis parallèle » | §3.7, §5, §13 | au moins six (1, 4, 6, 8a, 8b, 10), plus les systèmes `exclusive` ; le seuil de 25 µs est un budget absolu tiré de C-5, inchangé |
| un pas jamais refermé sur une pause ou une faute | §3.7 | la pause se décide **avant** l'étape (f) du nœud 1, le pas n'est pas ouvert ; sur `Failed`, `FrameCompletionPort::finish` appelle `World::abandon_step()` sur le worker, jamais chez le conducteur ; le monde revient toujours hors d'un pas ; tests `paused_run_never_opens_step`, `failed_step_closed_before_world_returns` (`frame-L3`) |
| « plan nul » d'un nœud exclusif | §3.7, §3.8 | un nœud exclusif n'a pas de plan : sans travail, il rend `Continue` ; tout nœud d'un module absent finit sur place |
| budget de `install` égal au lot entier dans `core.md` | §3.8, §9 | les budgets des nœuds sont des parts du budget du lot ; `module.install_budget_fraction` est une part du lot, comme `core.md` le définit |
| troisième graphe sans lieur ni installeur | §3.8, §3.15 | lié et installé par S6, lié par S2 pour une piste qui naît `predicting` ; `frame.resim.enable` attend le point de service suivant |
| nom du budget du lot | §3.6 | `frame.service.budget_fraction` |
| commit de la mesure de `prep-frame-attente` | §10, §12, §13 | « commit mesuré `51bdf39`, versé en `838186d` » |
| coût du réveil éveillé | §3.5 | 68 à 119 ns (67,9 ns réveilleur qui calcule, 119,5 ns au repos) ; raccord avec le budget de `unpark` de `ordonnanceur.md` (≤ 5 µs au p99) |
| marques `[à mesurer]` et `[à vérifier]` déjà tranchées | §2, §3.5, §3.9, §3.10, §10, §13 | retirées, avec le renvoi à la mesure ou à la source ; « 68 à 119 ns » aussi au §6 |
| contre-relecture : l'appel d'`abandon_step` dans le port de `frame-L2`, qui ne dépend pas d'`ecs-L4` | §3.7, §4, §14 | crochet de fin d'exécution `RunEndHook` : l'emplacement et l'appel à `frame-L2`, le crochet du lot de pas à `frame-L3` ; tests répartis entre les deux |
| contre-relecture : S5 « plan nul » d'un module arrêté | §12 | le nœud exclusif de S5 saute le module |
| contre-relecture : corrections de `core.md` annoncées, déjà faites (`11d31d1`) | §3.8, §13 | annonces retirées |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels, du code de jeu et de l'éditeur (DEC-185 à DEC-210). P1 prévoit, il ne code pas les chantiers
suivants. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-MON-5, DEC-169, DEC-195 : une cellule entre au pas N comme une commande | §3.17 point 1 ; L9 | rien de neuf dans la boucle : la file datée, l'étape (a′), l'origine `BatchOrigin::Cell` d'`ecs.md` | `dated_cell_entry_replays_under_rewind` |
| T-UI-2 : étape « interface » à budget | §3.17 point 2, §4, §9 ; L4 | `InterfaceStage`, `frame.ui.budget_permille`, `frame.ui_over_budget` | `ui_stage_absent_without_module`, `ui_stage_never_waits_over_budget` |
| T-EFX-25 : horloge des effets | §3.17 point 3, §4, §9 ; L4 | `EffectClock`, `frame.effects.rate_hz`, `max_steps_per_image`, `follow_game_pause` | `effect_clock_has_no_drift`, `effect_clock_lockstep_is_a_function_of_image_number` |
| T-AUD-4, T-AUD-14 : horloge du son, son annulé | §3.16 points 3 et 11, §3.17 point 4 | rien de plus | tests de la seconde passe |
| T-JEU-5, T-JEU-6 : échange du code dans le lot de service | §3.17 point 5, §4, §9 ; L3 | `ServiceHook::CodeSwap`, `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille`, `frame.reload_overran` | `code_swap_hook_runs_between_steps` |
| étude du code de jeu : visée relue au dernier instant, intention datée | §3.17 point 6 ; L6 | la lecture tardive (§3.12) envoyée en commande datée | `aim_intent_dated_to_the_shown_step` |
| T-JEU-25 : un seul format de test de jeu | §3.17 point 7 | rien de neuf : relevé et empreintes | — |
| étude de l'éditeur (DEC-207) : un rythme par fenêtre, redessin à la demande, rien en dur | §3.17 point 8, §9 ; `presentation-L2` (amendement 21 point 28, amendement 22) | `frame.output.redraw`, `frame.output.background_rate_hz`, `frame.output.activity_holders_max` (portée `output`) | `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output` et ceux de l'amendement 22 point 5 |
| DEC-211, DEC-215, T-WEB-4 (les deux chemins de l'export web) : une image à l'heure de l'hôte, la page ou la boucle de Trillion3D | §3.17 point 9, §4 ; L2 | `ConductorDrive::Host`, `run_one_image` : une façon de conduire la boucle, pas une source d'horloge | `host_driven_image_never_waits` |
| demandes d'`ecs.md` (troisième passe) : `BatchOrigin::Cell` coupé par des comptes ; un seul plafond de pause, photo complète comprise ; âge d'un effet déduit ; interface dans un monde hors de la photo | §3.17 points 1, 2, 3, 5 | rédaction alignée | — |
| mesures de `prep-frame-attente` (commit mesuré `51bdf39`, versé en `838186d`, machine de mesure seulement, DEC-148) | §3.5, §3.9, §3.10, §5, §9, §12 | Q-W1 : retard d'un quart de l'attente, `park` reste le défaut, défaut ouvert (et non plus « limite écrite » : amendement 22 point 6), `frame.wait.spin_margin_us` à 0 ; Q-W2 : classe `critical` demandée, partie A à rejouer avant la porte ; Q-W3 : coût du réveil écrit, réveil sur demande ; Q-W5 : C-5 tenable ; Q-W7 : `frame.publish.threads`, défaut tiré du fait `memory.copy_saturation_threads` (mesuré en fond, publié par la façade, rangé par machine dans `os.user_cache_dir`), repli sur le niveau de cœurs le plus rapide borné par les workers tant qu'il est absent | `publish_threads_default_read_at_start` ; remesures A et D |
| **question ouverte** : le double tampon de colonnes (§11) (depuis : point à trancher par la mesure TM-F2, 2026-11-19) | §3.9 | ne se décide qu'après la remesure de la partie D de `prep-frame-attente` au calme | partie D au calme |
| T-JEU-5 : plafonds par rapport au pas | §3.17 point 5, §9 | `frame.reload.max_pause_steps` (en pas, remplace `frame.reload.max_pause_ms`) et `frame.reload.snapshot_max_permille` (fraction du pas, pour la photo) | `code_swap_hook_runs_between_steps` |
| remarques de la contre-relecture : Xbox sur une seule ligne de la table d'attente ; `rustix` nouveau sous Android | §3.16 point 7, §10 | table et ligne de dépendance corrigées | — |

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : DEC-181 et l'étude `etude-usages-hors-jeu.md` §9.3 ; l'étude verrouillée
`etude-p1-ordonnanceur-frame.md` (§4, lots de la boucle) et DEC-154 ; l'étude
`etude-affichage-latence.md` §7 ; DEC-173 ; DEC-142, DEC-148 ; les études du son, des PNJ, de la
physique, de l'animation et du débogage. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : `frame.sim.rate_hz` et `frame.output.rate_hz` en cadence rationnelle | §3.3, §3.16 point 1, §4, §9 ; `frame-L1`, `L6` | `Rate` dans `TrackSpec` et l'ancre ; formule en `den/num` | `rational_rate_never_drifts` ; `prep-temps-rationnel` |
| relecture de conformité de la seconde passe | §3.16 points 2, 3, 7, 9 ; §4 ; §9 ; §12 ; §14 | `frame.output.rate_hz` facultatif (vide = aucune sortie) ; le format du code temporel vient de la source ; `FamilyCadence::SubSteps` (T-PHY-2) ; un seul nom de budget par famille et la grammaire du nom (avec `ecs.md`) ; `frame.wait.method` d'une seule règle ; `frame.wait.helper_threads` ; `FutexDeadlineWaiter` sous Linux si B1 le demande ; délai de `lockstep` publié sans budget ; sources de Rust 1.100.0 ; tests déplacés (`timecode_source_is_a_time_base` et `family_quota_is_recorded_and_replayed` à L6, `debug_tools_change_nothing` à L9) ; propriété de `src/pacing/**`, `src/clock_source/**` (L2), `src/family/**` (L3) | `family_substeps_run_n_times`, `family_duplicate_refused` |
| DEC-181 : mode image par image | §3.3, §3.16 point 2, §9 ; L1, L2, L7 | `lockstep`, N pas par image, fin de l'étage attendue, rien sauté ni deviné | `lockstep_output_is_a_function_of_image_number` ; `prep-image-par-image` |
| DEC-181, étude du son : horloge dirigée de l'extérieur, dont l'horloge du son ; dérive corrigée au début des sons, jamais par rééchantillonnage | §3.16 point 3, §4, §9 ; L2 | `external`, `ExternalClockSource` sur un fil « périphérique », repli visible | `external_clock_drives_steps`, `clock_source_loss_falls_back_visibly` |
| DEC-181 : extraction à un instant arbitraire, plusieurs instants par image | §3.16 point 4, §4 ; L4 | `sample_at`, `sample_many` ; refus hors des états gardés | `sample_at_instant_is_exact_between_steps`, `shutter_instants_use_kept_steps` |
| DEC-181 : plusieurs étages de sortie | §3.16 point 5, §4, §9 ; L2 | `add_output_stage`, cadence à clé par étage, maître de phase | `two_output_stages_keep_their_rates` |
| T-LAT-8, DEC-154 : horloge de présentation et marqueurs, crochets seuls ; heure d'affichage visée ; entrée datée par le système | §3.9, §3.12, §3.13, §3.16 point 6, §4, §9 ; L2, L4 | `PresentationClock`, `PacingMarkers`, `LatePresentation` reçoit l'heure visée | `hooks_cost_nothing_when_empty` |
| T-CPU-21, DEC-154 : `follow_sim` ajouté à `auto` ; défaut en P2 | §3.9, §9 ; L4 | cinquième cas, actif seulement si l'horloge le permet | `interpolation_follow_sim_when_allowed` ; B7 |
| T-CPU-17, DEC-154 : attente précise par plateforme ; dossier d'`unsafe` de Windows préparé | §3.13, §3.16 point 7, §10 ; L2 | précision rendue ; `HelperSleepWaiter` écrit ; dossier du minuteur réveillable ; marge de minuterie sous Linux | `waiter_precision_is_reported`, `helper_sleep_waiter_wakes_early_and_on_time` ; B1 |
| écrans de 240 à 480 Hz | §3.14, §12 ; L8 | cadence lue, cas de banc à 480 Hz | `bench/frame-pipeline` |
| T-CPU-22 : bancs d'allure élargis ; cadence de 120 partout jusqu'au banc d'énergie | §12 ; L7 (repos puis reprise), L8 | erreur d'animation, premier pas après repos, énergie par image, profils | B6, B7, B8 |
| DEC-173 : le budget lit le temps du GPU | §3.16 point 8, §4 ; L2 | `FrameLoad` par étage et par image | `frame_load_reports_gpu_when_given` |
| études des PNJ, de la physique, de l'animation : famille de systèmes à cadence et à budget ; IA des PNJ système d'autorité | §3.16 point 9, §4, §9 ; L3 | `SystemFamily`, porte de cadence, quota relevé | `family_*` (trois tests) |
| DEC-144, étude du débogage : le débogage ne change rien ; contenu d'un enregistrement ; empreinte tous les M pas ; tampons de débogage par la publication | §3.11, §3.16 point 10, §9 ; L6, L7, L9 | `frame.fingerprint.every_ticks` (L6) ; contenu écrit (L6, L7) | `debug_tools_change_nothing` (`frame-L9`) |
| étude du son : `frame.effects.late_max_ms` à mesurer en P6b ; fondu de correction | §3.16 point 11, §9 ; L9 | `frame.effects.cancel_fade_ms` | P6b |
| DEC-142, DEC-148 : rien supposé de la mémoire ni de l'écran ; chemins par plateforme | §3.9, §3.16 point 12 | deux chemins (mémoire partagée, carte séparée) ; table par plateforme | tests de CI ; P2 |

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux ; les deux pistes appariées servent l'hébergement local, le test local à
plusieurs et la preuve que solo et multijoueur s'accordent, pas le jeu solo livré. Sources :
`docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md` (« Un seul serveur, trois tailles »),
l'étude `docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| rôles des pistes | `authority`, `mirror`, `predicting`, `view` (lot `frame-L1`) ; le jeu solo livré a une seule piste `authority` | §1, §3.4, §3.15, §4 |
| pas rejouable | ce qui sort d'un pas (enveloppes, sujets, publication, effets) et ce qu'il en fait quand il est rejoué ; clés et registre des effets sous l'option `rollback` seulement : le solo ne paie pas de clé | §3.15, §4 |
| actions de jeu à la frontière | étape (a′) du nœud 1, ordre des estampilles, hors budget ; accordée avec `commandes.md` §3.16 ; les entrées de P2 deviennent des actions de jeu, l'entrée brute reste à l'affichage | §3.7, §3.15 |
| pistes appariées | option `paired-tracks` (le test, et l'hébergement d'un jeu livré) : **un** miroir par autorité en P1, avec la raison ; naissance d'un miroir à côté de la piste principale (même graine de rang) ; copie des actions par la `PairQueue` avec l'estampille entière ; joueurs et réglages changés au même pas dans les deux mondes ; niveau chargé la paire en pause, reprise refusée si les mondes diffèrent ; `frame.pairing.destroy` destructrice ; `frame.pairing.max_mirrors` retiré | §3.15, §9 |
| resimulation | option `rollback` : `frame.resim.enable` et `disable` rendent une piste `predicting` en P1 ; journal des actions tenu par toute piste `predicting` et par elle seule ; troisième graphe, lot de rafale `Urgent`, budget en fraction du pas, étalement nommé et testé, déclenchement par `frame.resim.run` en P1 ; effets bornés par pas (`frame.effects.max_per_step`, `ledger_capacity`) | §3.15, §9 |
| rembobiner | `frame.rollback.restore` : monde, horloge et journal ramenés ensemble ; destructrice ; ce qu'elle devient pour un jeu solo | §3.15, §9 |
| lissage, délai d'entrée, horloge du client | renvoyés à P9, avec le mécanisme de P1 qu'ils reprennent | §3.15 |
| envoi | phase `send` réservée, sans nœud en P1 | §3.15, §4 |
| points d'accroche génériques | `TrackRole` et `TrackGroup` (L1), `TrackHook` (L2), `StepVariant`, `BoundaryHook`, `SettingsFanout` et `BoundaryInput::play_limits` (L3), reprise et pause par groupe (L6) ; tout le code des options à `frame-L9`, sans toucher les fichiers de ces lots : aucune boucle entre lots | §3.15, §4, §14 |
| exactitude | périmètre écrit : même binaire, même plateforme ; au-delà, `math.deterministic` | §3.11 |
| réglages | `frame.resim.max_latency_ms` retiré : la profondeur de retour dérive de `command.play.max_lead_ms` (un seul réglage, REG-6) ; `frame.pairing.max_mirrors` retiré (un miroir) ; `frame.effects.max_per_step`, `frame.effects.ledger_capacity` | §9 |
| preuves | accord solo contre paire, rôle `local_pair` et un joueur à deux sources (tests de l'exemple, `examples/p1-simulation/tests/pairing.rs`), joueurs au même pas, reprise d'une paire, accord entre deux builds, coût nul en solo (binaire : marqueurs des options lus par leur propre code, donc présents si et seulement si ce code l'est, vérifiés présents dans le build multijoueur ; symboles sur un build qui les garde), resimulation, effets, étalement, rembobinage, cinq tests d'allocation ou de borne ; bancs annoncés `bench/resimulation` et `bench/session-solo` | §7 (D12, D16), §12 |
| techniques, export, alternatives | `T-NET-1` (préparé) ; pistes appariées et resimulation à l'export ; huit alternatives rejetées | §8, §11 |
| pause, pas à pas, reprise d'un groupe | pas d'arrêt commun, `frame.step` sur tout le groupe, reprise depuis le pas commun ; la marche liée borne l'avance du miroir à deux lots ; contrôle de reprise au nœud S2, mondes prêtés | §3.15, §9, §12 |
| `frame.resim.enable` | ne change rien au graphe du pas ; refusée sur une piste d'un groupe | §3.15, §9, §12 |
| portée du retour et horloge d'une paire (cinquième relecture) | `frame.resim.enable {scope: all \| marked}`, `all` par défaut d'une autorité locale : rembobiner sans rien marquer, naissances et morts comprises ; condition `frame.resim_unpredicted_writer` ; J de l'autorité, file réservée à la naissance ; une seule horloge, celle du miroir, ses valeurs imposées à l'autorité (`setting.imposed_by_authority`) | §3.15, §9, §12 |
| éditions et projections (onzième relecture) | une partie éditée en direct ne se rembobine pas avant sa dernière édition (limite de P1, `ecs.rollback_before_load` nomme `scene`) ; éditions et projections vers une paire en marche refusées par la scène (`scene.pair_running`), acceptées en pause ; bornes des lots du jeu en lignes et en octets (`ecs.md` §3.8) | §3.15 |
| coupe des lots du jeu (dixième relecture) | un lot `World` se coupe par un compte, imposé au miroir, mêmes coupes en solo, en paire et en rafale | §12 |
| origine des lots (neuvième relecture) | seul un lot d'origine `Service` fait monter le plancher ; un lot `World` se défait et se rejoue ; limite pour P6 (`ecs.md` §3.17.2) | §3.15, §12 |
| position monde, téléportation, chargements (huitième relecture) | la phase `react` dans le graphe de resimulation ; `GlobalPlacement` `predicted` ; publication après un retour marquée téléportation ; jamais de retour avant un chargement (`ecs.rollback_before_load`) | §3.15, §9, §12 |
| `frame.rewind.from_start` au lancement seulement (septième relecture) | `script.run {rewindable}` retiré ; `to_measure` du réglage ; le contrôle des enregistrements nommé (`ecs-L5`, branché par `ecs-L10`) | §3.15, §9, §12 |
| règle de la portée `all` et rembobinage en une commande (sixième relecture) | trois règles sur les descripteurs (écrivains structurels déclarés, systèmes prédits n'écrivant que du prédit ou des sorties dédoublonnées, naissances d'un système prédit suivies), vérifiées à l'activation et à chaque compilation (`TrackHook::validate_graph`) ; `frame.rewind.from_start`, posé au lancement seulement ; `frame.resim_nothing_to_track` ; `frame.rollback.restore` rend ce qu'il a remis ; page `docs/manual/rewind.md` | §3.15, §4, §9, §12, §14 |
| marche liée sans blocage (quatrième relecture) | règles (a) et (b) en pas, « pas encore » (`LotChoice::NotYet { wake_on }`) redemandé à la fin de chaque lot de pas de l'autre piste, preuve écrite ; la pause coupe le lot du miroir à la frontière qui suit le pas commun ; une rafale ne rejoue et le monde ne remet que les entités `Predicted` | §3.15, §4, §12, §14 (L2, L9) |
| marqueurs des options | lus par le code de leur option (présents si et seulement si ce code l'est), un lot chacun ; `#[used]` écarté, l'éditeur de liens pouvant le retirer | §12, §14 |
| questions tranchées par le mainteneur | un miroir par paire en P1, et le jeu entre deux ordinateurs sans serveur externe en P9 (DEC-168) ; chargement dans une paire en pause en P1, chargement daté en P9 (DEC-169) | §3.15 |
| lots | `frame-L0`, `L1`, `L2`, `L3`, `L6` complétés (sans code d'option) ; **deux lots neufs** : `frame-L9` (tout le code des options) et `frame-L10` (deux bancs) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Le design reste `SOUMIS` : il sera représenté avec les résultats de ses bancs préparatoires
(DEC-107). Les `[à mesurer : …]` sont inchangés ; aucune mesure n'est faite ici.

| Réponse | Sections touchées |
|---------|-------------------|
| Q1, DEC-116 : **120 pas par seconde** par défaut (le conseil disait 60), toujours réglable | en-tête ; §3.3 (durées exactes d'un pas) ; §3.5 (précision de l'attente rapportée au pas) ; §3.6 (rattrapage en durée : `frame.sim.catchup_span_ms`, `max_ticks_per_job = auto`) ; §3.8 (budgets de service et de projection en ms à 120) ; §3.9 (coût de la publication à 120, cas du mode `auto`, tolérance de verrouillage, histogramme de D) ; §3.10 (coût d'un pas éveillé, `WakeAt::after_duration`) ; §3.12 (chaîne de latence refaite à 120, remèdes, ce que P1 fige) ; §3.13 ; §3.14 (règle de forme des défauts, la cadence jamais baissée par le moteur) ; §4 ; §5 (frise) ; §6 ; §8 (notions, export web) ; §9 (défaut de `frame.sim.rate_hz`, source « plateforme », nouveaux défauts de rattrapage, textes à 120) ; §12 (tests `catchup_follows_rate`, `wake_after_duration_is_cadence_independent`, bancs à 120) ; §13 (exigence pour `export-web.md`, risques) ; §14 (`frame-L1`, `L5`, `L6`, `L8`) |
| Découpage en lots revu avec `docs/plan/P1-lots.md` (décisions de l'agent qui conduit le chantier, points 5, 8, 11, 13, 17, 18, 21 et 22 de son §4, et `core.md` amendé) : identifiants de lots de sa table ; `frame-L3` dépend de `ecs-L6` et `commandes-L1`, `frame-L4` de `ecs-L7` ; `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` pris par `core-L6`, dans `t3dd_module` ; dépendances nommées par lot ; réglages de projet de l'exemple demandés à `reglages-L6` ; fichiers de `frame-L7` dans l'exemple, dont `src/output_stage.rs` créé vide par `core-L7` ; tests rangés en `crates/t3dd_frame/tests/l<n>_*.rs` ; « réveil armé » attendu de `core-L5` ; aucune écriture de `[workspace.dependencies]` | §12 (renvois de lots, deux tests déplacés) ; §13 (réponses à `ecs.md` : fabrique des nœuds d'application à `ecs-L5`) ; §14 |
| Complément de `commandes.md` : le nœud 1 remplit `BoundaryInput::budget` (budget de la frontière, délai de `busy`) depuis la version de réglages appliquée au monde de la piste | §3.7 (nœud 1) ; §12 (`boundary_budget_follows_settings_version`) ; §13 (réponse à `commandes.md`) ; §14 (`frame-L3`) |
| `docs/plan/P1-lots.md` points 26 et 31 : `frame-L0` attend `core-L5` (son manifeste nomme `t3dd_journal`) ; les demandes de branchement du registre de `reglages.md` §14 reprises dans `frame-L1`, `L3`, `L4`, `L6`, qui dépendent de `reglages-L1` ; `track_born(track, scene)` | §3.8 ; §14 |
| Q1, DEC-116 : à l'export web, la cadence s'adapte au moteur web et au navigateur | §8 « Export web » ; §9 (`frame.sim.rate_hz` admet la source « plateforme ») ; §13, « Exigence pour `export-web.md` » ci-dessous |
| Q2, DEC-108 : le jeu s'endort de lui-même quand rien ne bouge, et dit ce qui le garde éveillé | aucune : c'est déjà le défaut (`frame.idle.sleep = vrai`, §3.10) |
| Q3, DEC-108 : le ralenti espace les pas sans changer leur taille | aucune : c'est déjà le design (§3.3, `time_scale_does_not_change_results`) |
| Q4, DEC-108 : la caméra par défaut, et tout ce que le jeu marque, s'affichent depuis le dernier geste | aucune : c'est déjà le design (`LatePresented`, §3.12 ; la caméra active le porte par défaut) |

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| « N+1 ‖ N ‖ N-1 » se lit en images ; la simulation compte des pas | aucun | §3.6 |
| `frame.set_fixed_step` n'existe pas | une ligne de `commandes.md` | un seul chemin |
| L'indice d'application d'une commande est le numéro de pas | deux champs de `commandes.md` | rejeu exact |
| Les arguments des commandes des systèmes vivent dans leurs tampons différés | une phrase de `core.md`, de `commandes.md`, de `ordonnanceur.md` | ordre déterministe sans tri |
| `start` d'un module coupé en `prepare` et `install` | `core.md` §3.7 | aucun travail lourd au point de service (B2) |
| C-5 en comptes sur toute machine, en temps CPU sur la machine de mesure | aucun | DEC-105 |

### Risques

- **Le coût de 120 pas par seconde** (DEC-116) : tout ce qui se paie par pas se paie deux fois
  plus par seconde qu'à 60 — systèmes de simulation, frontières, publication (7,7 Gio/s à 10⁶
  entités qui bougent à chaque pas), pas éveillés sans rien changer (3 ms par seconde à 25 µs le
  pas). Ce qui le limite : le sommeil (une piste immobile ne joue aucun pas), la publication
  bornée aux entités qui ont bougé, et le réglage, qu'un projet baisse. Aucun chiffre n'est
  mesuré ; `bench/frame-pipeline` et `bench/scene-immobile-cpu` mesurent à 120.
- **Un emplacement non pris porte deux fois plus de pas** pour une même durée de calage de la
  sortie : à 120 pas, `max_pending_ticks = auto` vaut 16 pas, et la mémoire d'un emplacement
  plein est bornée par 16 publications ; à 10⁶ entités qui bougent à chaque pas, jusqu'à 1 Gio
  pendant un calage, compté (voie qui grandit au-delà de son plus haut niveau, §6). Le cas est
  rare (la sortie n'attend jamais la simulation) ; s'il gêne, `frame.sim.catchup_span_ms` le
  borne.
- **Activation déclarée fausse** : révélée par `frame.idle.verify` et `frame.idle.check`.
- **Précision de l'attente** : levé par `prep-frame-attente` ; au pire, une crate-frontière (TN2169).
- **D trop optimiste sous charge** : images affamées comptées, D remonte ; le défaut de marge se fixe
  sur le banc.
- **Le coût des barrières** (ouvert) : au moins six nœuds exclusifs par pas (1, 4, 6, 8a, 8b, 10), à
  5 µs au p50 chacun si les workers s'endormaient entre eux, feraient 30 µs et dépasseraient le seuil
  d'un pas vide. L'enchaînement sur le
  même worker de `ordonnanceur.md` (§3.7) est fait pour l'éviter, mais aucun banc ne l'a encore
  mesuré : l'essai de l'ordonnanceur ne prouve que la faisabilité. La règle de §3.10 limite
  l'exposition : une piste dont les pas ne changent rien s'endort, le pas vide n'est payé que par
  une piste éveillée. `[à mesurer : bench/ordonnanceur, « pas vide », avec et sans
  task.chain_exclusive ; seuil 25 µs de CPU par pas]`.
- **Point ouvert, `commandes.md`** : il écrit que la table d'attente des enveloppes d'une piste est
  réservée à sa création, mais son API (§4) n'a pas de fonction pour réserver et rendre les files
  et la table d'une piste. **Repli appliqué par ce design en attendant** : S2 crée la piste, et la
  première frontière de cette piste fait réserver ses files et sa table par `t3dd_command`, hors
  régime, comptées par C-2 comme la croissance de la table des pistes ; au retrait, elles sont
  rendues avec le monde. À reprendre par amendement après la porte, pour que la réservation se
  fasse au nœud S2.
- **La boucle d'événements de macOS en P2** : une boucle modale du système pourrait priver le
  conducteur de réveils s'il restait sur le thread principal `[à vérifier en P2]`.
- Après le tour d'accord final, aucun point n'attend plus l'accord d'un autre design de P1 : les
  deux demandes faites à `ordonnanceur.md` (fin anticipée, enchaînement sans sommeil) sont
  acceptées (`13a337d`).

### Réponses aux sections « Attendu de `frame.md` »

**`ecs.md`** (tour d'accord, `5734fe3`) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | phases et points d'application | **accepté** : phases `boundary`, `simulate`, `react`, `publish` ; points d'application après `simulate` et après `react` (§3.7) |
| 2 | base des versions par frame, versions par frame | **accepté, en pas** : la base appartient à la piste et avance, à chaque pas, du nombre de nœuds et de points d'application du graphe du pas ; elle est dans l'entrée du lot. la rétention du journal de structure est `ecs.log.retained_ticks` = `auto` = 2 × `frame.sim.max_backlog_ticks` (`ecs.md` §9, `15dd586`), un segment par pas, jamais coupé dans un pas, sous le plafond `ecs.log.max_bytes`, dérivé de `memory.allowed_bytes` : pris acte. À 120 pas par seconde (DEC-116), `max_backlog_ticks = auto` vaut 16 pas, donc 32 segments retenus : la même durée qu'à 60, deux fois plus de segments ; ce que cela donne est écrit par `ecs.md` (§9) |
| 3 | propagation, extraction, qui garde le précédent | **accepté et fermé** : propagation en phase `react` par `set_if_changed`, extraction en `publish`, lecture des marques réelles ; personne ne garde le précédent dans le monde (§3.9) |
| 4 | ressource d'horloge ; placement affine (l'interpolateur reçoit les deux formes) | **accepté** : `SimClock` déclarée `changes_every_step` ; le placement affine se publie en position, rotation, échelle, et une ligne cisaillée par sa décomposition polaire avec le bit « cisaillé » ; la forme matrice exacte est à P3 (§3.9) — **fermé** |
| 5 | `DeferredWriter` porte les commandes ; « par voie » devient « par bloc, dans l'ordre des blocs » | **accepté et fermé** : §3.7 décrit les voies par participant et les cases par bloc rangées dans le monde, sans tri ni fusion, non touchées par le point d'application, lues par `World::drain_sent_commands` au nœud 1 du pas suivant |
| 6 | aucun temps réel pour les systèmes de simulation | accepté |
| 7 | `World::trim` au point de service | accepté : nœud S5 du lot de service (§3.8) |
| §3.4 | qui crée un monde et sa piste | **tranché** : la commande qui crée un monde (`scene.open {into: new_track}`, un outil de test) demande sa piste, créée au nœud S2 du lot de service ; ce design ne déclare ni `world.create` ni `frame.track.create` (§3.8) |

Ce que la passe précédente demandait à `ecs.md` est fermé : « le pas a-t-il écrit ? » est
`World::written_in(step, executed)`, en O(types écrits), sans compteur partagé, `SimClock` non
comptée (§3.10 ; `World::change_counter` n'existe plus) ; les sorties rangées par bloc remplacent
le compte par tranche ; `DeferredWriter` porte les commandes ; la propagation écrit par
`set_if_changed`. La fabrique des nœuds d'application reste à `ecs.md` (`ecs-L5`).

**`ordonnanceur.md`** (tour d'accord, `13a337d`, son §13) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | lot possédé ; la suite des barrières d'un pas | **accepté** ; la suite est **confirmée et complétée** en §3.7 (lecture partagée de la frontière, phase `react` et son point d'application, échange des sorties rangées au bilan). Forme du port : une référence `&'static` demande une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite (`07-conventions-rust.md`) ; le port est inscrit une fois comme possession partagée d'infrastructure, `Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId`, comme la part du stockage de `ecs.md` (tranché, point 9) |
| 2 | le conducteur n'est pas un worker | accepté |
| 3 | classe `Critical` | accepté |
| 4 | bilan par le nœud de bilan, en `&mut` | accepté : c'est le nœud 10 |
| 5 | panique : `Failed { node, code }`, entrée rendue | accepté : la piste passe en pause, `frame.stage_failed` est émis |
| 6 | qui possède quoi | accepté |
| 7 | point de service : tâches de service, graphe recompilé, topologie | accepté : les tâches de service sont les nœuds du lot de service (§3.8) ; tout graphe est compilé hors de la frame, lié dans le lot de service (S6, ou S2 à la naissance d'une piste), puis installé : le graphe de pas par S6, le graphe de service par le conducteur au retour du lot (une prise de cellule et un échange de pointeur) ; un graphe non lié n'est jamais installé ; la relecture de la topologie est postée par le conducteur, au plus toutes les `task.topology.reread_interval_ms`, à un cycle qui a lieu de toute façon (§3.8) |
| 8 | bandes : `Urgent` pour la préparation de l'image, `Frame` pour la simulation | accepté, avec une exception : un lot de pas part en `Urgent` quand la phase est verrouillée sur les images (§3.5) |
| 9 | `prewake`, délai = rotation étalonnée | accepté (§3.5) |
| 10 | plans des racines évalués chez le conducteur | **refusé pour les lots de pas et d'image** : leur racine est un nœud exclusif, qui a toujours du travail ; une piste dont les pas ne changent rien s'endort et ne lance aucun lot (§3.7) |
| 11 | la période d'image visée | accepté : définie et transmise par le conducteur (§3.5) |
| 12 | l'emplacement de frame et ses lecteurs parallèles | accepté sous cette forme : l'emplacement reste dans l'entrée possédée ; les tâches parallèles n'y touchent pas ; elles écrivent dans un `BlockOutput` tenu depuis la construction, que le nœud exclusif de bilan échange contre les voies (§3.6, §3.9) ; dans le lot d'image, un nœud exclusif prend les emplacements, les nœuds parallèles tiennent l'état de l'interpolateur depuis leur construction |
| §3.19 | déclaration d'occupation | le conducteur déclare `CoreOccupancy::Sleeping` (§3.5) |

**Demandes faites à `ordonnanceur.md`, toutes acceptées (`13a337d`)** : (a) la fin anticipée :
`ExclusiveOutcome::EndRun`, permis à tout nœud exclusif, entrée rendue avec
`RunOutcome::Ended { node, steps_completed }` (§3.7) ; (b) l'enchaînement sans sommeil par
l'emplacement de suite du worker, `task.chain_exclusive` (§3.7) ; (c) la table de graphes qui
grandit hors exécution, `task.graphs.initial` et la garde `task.graphs.limit` (§3.4) ; (d) la
base de versions : `run_graph_owned(slot, band, version_base, input, port)` et
`RunReport::version_base_end` (§3.6) ; (e) `set_target_frame_period`, base des fractions
`task.batch_budget_fraction` et `task.background_step_budget_fraction` (§3.5) ; (f)
`Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId` (point 9).

**`reglages.md`** (seconde passe, `89b2829`) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | « immédiat » : une version déjà résolue, appliquée à l'étape 1c du pas suivant de chaque piste ; en pause, frontière seule | accepté (nœud 1, lot à zéro pas) |
| 2 | copie des ensembles de réglages dont la marque a avancé, dans l'emplacement | **accepté et fermé** : un canal de publication à lui ; le nœud 9 copie les seuls ensembles dont la marque de version a avancé depuis la dernière publication de la piste (§3.9) |
| 3 | réglages de la frame déclarés ici, pas de `frame.set_fixed_step` | accepté ; table de §9 à la forme finale de §3.3 (`machine`, `scope`, `simulation`, `writer`, `origin`) |
| 4 | point de service pour `settings_changed` et le rechargement d'un module | accepté : nœud S3 du lot de service ; l'unique écrivain du registre est le nœud S1 (§3.8) |
| — | le pas où une nouvelle cadence prend effet | **tranché** (§3.3), dans la forme de `reglages.md` : `frame.sim.rate_hz` se déclare `reload(resource("track_clock"))` ; le nœud S6 du lot de service de la piste pose la nouvelle ancre, recharge l'anneau avec les défauts `auto` dérivés recalculés, et la nouvelle cadence vaut **à partir du premier pas qui suit ce lot**, relevé pour le rejeu. `frame.sim.step_mode` reste `next_boundary` (ancre posée par le bilan du pas k) |
| — | `nom@piste` n'est qu'une adresse ; `scope = track` | accepté : `frame.sim.rate_hz`, `frame.sim.step_mode`, `frame.time_scale` et les autres réglages par monde sont `scope = track` (§9) |

**`commandes.md`** (troisième passe, `1125d30`) : ses huit réponses sont prises. La frontière en
deux nœuds — **écriture exclusive, puis lecture partagée** — est retenue (§3.7, nœuds 1 et 2) ;
`applied_at_tick` et `track` dans l'enveloppe ; budget en millièmes du pas
(`command.boundary_budget_permille`, 30) pour les seules commandes des surfaces, passé avec
`command.busy_retry_permille` dans `BoundaryInput::budget`, que le nœud 1 remplit depuis la
version de réglages appliquée au monde de la piste (§3.7) ; `CommandSender` =
`DeferredWriter::send` de `ecs.md` ; script daté par numéro de pas ; `frame.set_fixed_step` retiré ;
commandes globales exécutées dans le lot de service, sur les workers (point 2, tranché).

**`core.md`** (troisième passe, `428e254`) : **confirmé par écrit** — `start`, `stop`, `trim` et
`settings_changed` acceptés à la frontière et exécutés au point de service suivant comme tâches de
service sur les workers, jamais sur le thread du conducteur, chacune avec un `ServiceContext` qui
prête le `&mut World` des pistes rentrées qu'elle touche ; la forme en est le lot de service de
§3.8. Tranchés par le tour d'accord : `start` coupé en `prepare` et `install` (point 3) ; le
réveil du journal conditionné à « la boucle est au repos » (point 4). Accepté : la pression relue
toutes les 10 s au repos.

**`scene.md`** (seconde passe, `35b7bf8`, « Attendu de `frame.md` » et sa réponse) :

| # | Attente | Réponse |
|---|---------|---------|
| 1 | un crochet de service `apply_pending(track, &mut World, budget)` | **accepté** : c'est le nœud S4 du lot de service, après les modules et avant le vidage des caches ; **aucune session prêtée**, l'état de la scène par piste vit dans le monde ; budget : `ecs.apply.batch_budget_fraction` du pas nominal, dans la limite de ce qui reste du budget du lot ; la réservation des handles (`World::reserve_entities`) s'y fait aussi ; mode `at_once` : budget illimité pour une piste en pause, sinon `progressive` avec `scene.reveal_downgraded` ; ce que voient les autres pistes et l'étage d'images est écrit en §3.8 |
| 2 | créer une piste à l'ouverture (`into: new_track`), la retirer à la fermeture | **accepté** : nœud S2, piste créée en pause, relancée par `scene.load.resume` (`at_end` ou `never`), jamais pour une piste d'édition ; retirée au retour de son monde (§3.8) |
| 3 | la frontière donne `&mut World` à `EditCtx` ; une édition au pas k est visible des systèmes du pas k | **confirmé** : le nœud 1 est exclusif et tient le monde ; les petites projections s'y font ; les systèmes du pas k viennent après lui (§3.7) |

**Un écrivain par donnée pour un document** (point 12) : réponse de `scene.md` prise (§3.8) — la
frontière de la piste d'édition ou son nœud S4, jamais S2 ; les paquets vers les autres mondes
comme suites internes dans leur file datée.

**`presentation.md`, `renderer.md`, `gpu.md` (P2, P3)** : cadence de l'écran, instant de
présentation prévu et événement de changement d'écran (§3.9) ; attente du conducteur sur un thread
dédié ; entrées datées au nœud 1 ; présentation tardive ; voies allouées visibles par la carte
graphique ; indice d'instance ; nuanceur qui interpole ; C-6, C-7 et leur banc ; le fait « fenêtre
cachée ou minimisée » lu par l'étage de sortie (EX-7) ; pour P3, la scène CMP-1
(`bench/cmp-objets-dynamiques`) relève aussi l'intervalle entre présentations des deux moteurs
(C-6 face à Unreal) et la part de la boucle dans le temps de frame (C-10).

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu. Les
quatre premières sont tranchées le 2026-11-17 : la réponse suit chaque question, telle qu'elle a été
posée. La question 5, posée à la préparation de la validation (2026-11-19, DEC-223), est **tranchée
le même jour par DEC-224, option (a)** (recommandation suivie) : aucune question ne reste ouverte. La
durée de rattrapage de 67 ms, qui était une lecture à confirmer, est tranchée par une règle écrite
(§3.6) : elle n'est plus posée. Le double tampon de colonnes se tranche par la mesure (TM-F2).

1. **À quelle cadence le monde d'un nouveau jeu avance-t-il ?**
   (a) **recommandé** : 60 fois par seconde, comme la version web ; l'image montre le monde avec le
   seul retard du calcul, et ce que le joueur pilote suit ses gestes à chaque image ; si la mesure
   de P2 montre que le jeu réagit moins vite qu'Unreal, le défaut passe à 120 ;
   (b) 120 fois par seconde dès maintenant ;
   (c) la cadence de l'écran.
   *Pour l'auteur d'un jeu* : avec (a), son jeu demande deux fois moins de calcul et se comporte
   pareil sur le web ; avec (b), il réagit un peu plus vite mais calcule deux fois plus ; avec (c),
   une partie ne se rejoue pas pareil sur deux écrans différents. Il peut toujours changer la
   valeur.

   **Réponse du mainteneur (2026-11-17, DEC-116)** : (b), le monde d'un nouveau jeu avance 120
   fois par seconde, et l'auteur peut toujours changer la valeur. À l'export web, la cadence
   s'adapte à ce que tiennent le moteur web et le navigateur : ni 120 ni 60 ne sont imposés.
2. **Quand plus rien ne bouge, le jeu s'endort-il de lui-même ?**
   (a) **recommandé** : oui, et il dit ce qui le garde éveillé ;
   (b) non par défaut.
   *Pour l'auteur d'un jeu* : avec (a), un menu ou une scène calme ne fait presque pas chauffer la
   machine ni ne vide la batterie, sans rien écrire ; avec (b), le jeu tourne à plein même quand
   rien ne se passe.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Le jeu s'endort de
   lui-même et dit ce qui le garde éveillé.
3. **Le ralenti change-t-il la simulation ?**
   (a) **recommandé** : non ; il espace les calculs sans changer leur taille, et le mouvement reste
   fluide ;
   (b) oui : il réduit la taille de chaque calcul.
   *Pour l'auteur d'un jeu* : avec (a), un saut ou une collision donnent le même résultat au ralenti
   et à vitesse normale ; avec (b), le ralenti peut changer l'issue d'une action.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Le ralenti espace les
   calculs sans changer leur taille : il ne change pas le résultat.
4. **Ce que le joueur pilote peut-il être affiché à partir de son dernier geste, avant que le monde
   l'ait calculé ?**
   (a) **recommandé** : oui pour la caméra par défaut, et pour tout ce que le jeu marque (son
   personnage, l'objet qu'il tient) ; l'écart avec le calcul se résorbe en quelques images ;
   (b) seulement la caméra ;
   (c) rien : tout attend le calcul.
   *Pour l'auteur d'un jeu* : avec (a), son personnage répond au doigt même si le monde avance
   60 fois par seconde, au prix d'une petite fonction d'affichage à écrire ; avec (b), le
   personnage peut paraître légèrement en retard sur la caméra ; avec (c), tout est en retard du
   temps d'un calcul.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. La caméra, et tout ce
   que le jeu marque, s'affichent depuis le dernier geste du joueur.
5. **Les fondus de l'image, quand on change de cadence : comptés en pas ou en millisecondes ?**
   (lecture de l'architecte depuis le report des réponses du 2026-11-17 ; **tranchée : (a), DEC-224**,
   réponse sous la question). Deux
   fondus adoucissent ce qui se voit : le passage d'une façon d'interpoler à une autre
   (`frame.interpolation.blend_ticks`, 8 pas) et la résorption de l'écart entre ce que le joueur
   pilote et le monde calculé (`frame.late.blend_ticks`, 4 pas). Comptés en pas, ils durent 67 et
   33 ms à 120 pas par seconde, le double à 60, la moitié à 240.
   (a) **recommandé** : **en millisecondes**, comme le rattrapage : les deux réglages acceptent `auto`,
   déduit d'une durée (`frame.interpolation.blend_span_ms` = 67, `frame.late.blend_span_ms` = 33) et de
   la cadence, arrondi vers le bas, au moins 1 pas — 8 et 4 pas à 120 (ce qui ne change rien à la
   cadence par défaut), 4 et 2 à 60, 16 et 8 à 240 ; l'auteur peut toujours poser un nombre de pas. Raison
   : un fondu est ce qu'une personne voit passer dans le temps, et la règle de §3.14 met déjà en durée
   ce qui se vit en temps réel ;
   (b) les garder **en pas** : un fondu couvre le même nombre de pas à toute cadence, donc plus court à
   l'écran quand la cadence monte.
   *Pour l'auteur d'un jeu* : avec (a), un fondu dure le même temps à l'écran quelle que soit la cadence
   qu'il choisit ; avec (b), monter la cadence rend ses passages plus secs, ce qui peut se voir. Dans les
   deux cas, le code de `frame-L4` ne change pas (il lit un nombre de pas) ; seule la règle du défaut, à
   `frame-L6`, diffère. Les valeurs elles-mêmes se tranchent par la mesure (TM-F5).

   **Réponse du mainteneur (2026-11-19, DEC-224)** : (a), conseil suivi. Les fondus se comptent en
   millisecondes et durent le même temps à toutes les cadences : les deux réglages valent `auto`,
   déduits de `frame.interpolation.blend_span_ms` (67) et `frame.late.blend_span_ms` (33) et de la
   cadence — 8 et 4 pas à 120 pas par seconde, 4 et 2 à 60, 16 et 8 à 240 (§3.14, §9, `frame-L6`).
   *Précision de l'architecte en reportant la réponse* : ces nombres de pas sont ceux d'un **arrondi à
   l'entier le plus proche** ; l'arrondi « vers le bas » écrit dans l'option (a) aurait donné 3, 1 et
   7 pas pour le fondu de la présentation tardive (33 × 120 ÷ 1 000 = 3,96). La règle retenue, au §9,
   est donc l'arrondi au plus proche, au moins 1 pas, qui rend exactement les valeurs décidées.

### Exigence pour `export-web.md` (P8b), DEC-116

Le mainteneur : la cadence du web « doit s'adapter à la puissance du moteur web et du
navigateur ». L'export web ne fixe donc ni 120 ni 60.

**Ce que `export-web.md` doit faire.**

1. Choisir la cadence des pas de la sortie web selon ce que tiennent le moteur web (Trillion3D,
   dont la physique avance aujourd'hui à 1/60 s, `trillion3d-export-web.md` §4.4) et le
   navigateur : par une mesure, au moment de l'export ou au lancement dans le navigateur ; ce
   design ne tranche pas laquelle.
2. Si elle se choisit au lancement, la choisir **une fois** par partie, avant le premier pas, et
   l'écrire dans ce que la partie relève : une cadence qui changerait en marche selon la charge
   du navigateur changerait le résultat de la partie selon la machine du joueur.
3. Dire à l'auteur, dans le rapport d'export, la cadence retenue, l'écart avec le natif, et ce
   qui, dans son jeu, compte en pas (ci-dessous).

**Ce que ce design offre pour cela.**

- `frame.sim.rate_hz` est un réglage `simulation`, par piste, qui admet la source
  **« plateforme »** : une sortie (le web, une console, un appareil mobile) y pose sa cadence
  sans toucher au projet ; le projet garde la sienne pour le natif (§9).
- La cadence change par commande (`setting.set`), par un rechargement
  (`reload(resource("track_clock"))`) au lot de service de la piste : la nouvelle vaut à partir
  du premier pas qui suit ce lot, et le relevé dit lequel (§3.3). Tout ce qui en dépend suit : durées exactes des pas,
  budgets en fractions du pas, rattrapage en durée (§3.6), mode d'interpolation (§3.9).
- Les échéances en durée simulée (`WakeAt::after_duration`, §3.10) ne changent pas de sens quand
  la cadence change ; les échéances en pas, si. `SimStep` donne la durée d'un pas à tout
  système qui intègre : un système qui suppose « 60 pas par seconde » est une erreur de jeu, que
  le manuel dit.
- `frame.status` et `frame.track.describe` lisent la cadence effective et sa source.

**Le déterminisme : ce que l'écart de cadence change.** Une même cadence donne le même monde,
sur toute machine (rejeu exact, `math.deterministic`, §3.11). **Deux cadences donnent deux mondes
différents** : la taille du pas change l'intégration (une trajectoire, un rebond, une collision
peuvent différer). Ce n'est pas un défaut, c'est le sens d'un réglage `simulation`. Pour le web, il
s'ajoute à un écart qui existe déjà sans lui : le moteur web n'est pas ce moteur (sa physique est
la sienne), donc une partie native ne se rejoue jamais au bit près sur le web, quelle que soit la
cadence. Comment l'export le traite :

- un relevé (rejeu, script daté) porte sa cadence ; rejoué à une autre cadence, il est refusé,
  ou rejoué à sa cadence d'origine en `as_fast_as_possible` si la cible le peut ; jamais
  converti en silence ;
- une partie en réseau entre natif et web se joue à **une** cadence, celle de la session, que tous
  les pairs prennent ; une sortie qui ne la tient pas le dit avant la partie (`export-web.md` et le
  design du réseau la tranchent) ;
- le rapport d'export liste le code de jeu qui compte en pas (`WakeAt::after`, compteurs de pas)
  et conseille la durée ;
- l'auteur peut voir en natif ce que donne la cadence du web : il pose la même cadence dans une
  session de test, et le moteur natif la joue exactement ; seule la part propre au moteur web
  reste à essayer sur le web.

### Ce qui n'a pas pu être vérifié

- La précision de `park_timeout`, le coût d'un réveil et le débit mémoire du processeur sont
  **mesurés** sous macOS par `prep-frame-attente` (machine de mesure seulement, commit mesuré
  `51bdf39`, versé en `838186d` ; §3.5, §3.9, §3.10) ; sur les autres plateformes, non mesurés.
  Reste à mesurer, après la validation (DEC-223) : la partie A rejouée avec la classe du conducteur
  posée (Q-W2), point TM-F1.
- Les seuils de §6 et de la publication : proposés, non mesurés en P1 (la publication de 10⁶
  entités l'est, par Q-W7, §3.9) ; le seuil de C-5 en temps est montré tenable par Q-W5 (§3.10),
  et se vérifie par `bench/scene-immobile-cpu`.
- La chaîne de latence de §3.12 : des sommes de termes ; aucune n'est mesurée ; la part d'Unreal
  vient de la lecture de la spec, non mesurée non plus.
- Ce que coûtent 120 pas par seconde (DEC-116) : les chiffres de ce design à 120 sont calculés
  à partir de ceux à 60 (doublés par seconde, ou ramenés au pas de 8,3 ms), pas mesurés.
- La durée de rattrapage par défaut (67 ms) : tranchée par une règle écrite (§3.6), pas encore
  mesurée (TM-F4).
- Les fondus (`frame.interpolation.blend_ticks`, `frame.late.blend_ticks`) se comptent en durée
  depuis DEC-224 (67 et 33 ms, convertis en pas à la cadence) ; leurs valeurs ne sont pas mesurées :
  TM-F5 (`bench/frame-pipeline`, aucun saut de τ à 60, 120, 144 et 240 Hz ; `bench/latence`,
  P2).
- Le nœud exclusif, le réarmement, la fin anticipée et l'enchaînement sans sommeil : leur faisabilité est montrée par les essais de `ordonnanceur.md` (`r1-essai`, `chain-essai`, `13a337d`), pas par un essai de ce design ; leurs coûts, dont celui d'un pas vide, ne sont mesurés par aucun banc.
- L'interpolation dans le nuanceur et la reconstruction des positions hautes et basses sur la carte
  graphique : conçues, non essayées (P3). Les parties haute et basse sont une technique publiée
  (§8), lue à travers sa copie archivée et des résumés, pas en entier ; l'interpolation par la
  carte graphique n'a pas de source lue.
- La boucle d'événements de macOS pendant un redimensionnement, la minuterie de Windows, les détails
  de `CAMetalDisplayLink` au-delà de sa disponibilité (macOS 14) : P2.

