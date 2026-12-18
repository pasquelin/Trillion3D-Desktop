# frame — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 1/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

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
`docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md` (« Un seul serveur, trois tailles »),
l'étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`. Le design reste `SOUMIS`.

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
| lots | `frame-L0`, `L1`, `L2`, `L3`, `L6` complétés (sans code d'option) ; **deux lots neufs** : `frame-L9` (tout le code des options) et `frame-L10` (deux bancs) | §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Le design reste `SOUMIS` : il sera représenté avec les résultats de ses bancs préparatoires
(DEC-107). Les `[à mesurer : …]` sont inchangés ; aucune mesure n'est faite ici.

| Réponse | Sections touchées |
|---------|-------------------|
| Q1, DEC-116 : **120 pas par seconde** par défaut (le conseil disait 60), toujours réglable | en-tête ; §3.3 (durées exactes d'un pas) ; §3.5 (précision de l'attente rapportée au pas) ; §3.6 (rattrapage en durée : `frame.sim.catchup_span_ms`, `max_ticks_per_job = auto`) ; §3.8 (budgets de service et de projection en ms à 120) ; §3.9 (coût de la publication à 120, cas du mode `auto`, tolérance de verrouillage, histogramme de D) ; §3.10 (coût d'un pas éveillé, `WakeAt::after_duration`) ; §3.12 (chaîne de latence refaite à 120, remèdes, ce que P1 fige) ; §3.13 ; §3.14 (règle de forme des défauts, la cadence jamais baissée par le moteur) ; §4 ; §5 (frise) ; §6 ; §8 (notions, export web) ; §9 (défaut de `frame.sim.rate_hz`, source « plateforme », nouveaux défauts de rattrapage, textes à 120) ; §12 (tests `catchup_follows_rate`, `wake_after_duration_is_cadence_independent`, bancs à 120) ; §13 (exigence pour `export-web.md`, risques) ; §14 (`frame-L1`, `L5`, `L6`, `L8`) |
| Découpage en lots revu avec `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` (décisions de l'agent qui conduit le chantier, points 5, 8, 11, 13, 17, 18, 21 et 22 de son §4, et `core.md` amendé) : identifiants de lots de sa table ; `frame-L3` dépend de `ecs-L6` et `commandes-L1`, `frame-L4` de `ecs-L7` ; `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` pris par `core-L6`, dans `t3dd_module` ; dépendances nommées par lot ; réglages de projet de l'exemple demandés à `reglages-L6` ; fichiers de `frame-L7` dans l'exemple, dont `src/output_stage.rs` créé vide par `core-L7` ; tests rangés en `crates/t3dd_frame/tests/l<n>_*.rs` ; « réveil armé » attendu de `core-L5` ; aucune écriture de `[workspace.dependencies]` | §12 (renvois de lots, deux tests déplacés) ; §13 (réponses à `ecs.md` : fabrique des nœuds d'application à `ecs-L5`) ; §14 |
| Complément de `commandes.md` : le nœud 1 remplit `BoundaryInput::budget` (budget de la frontière, délai de `busy`) depuis la version de réglages appliquée au monde de la piste | §3.7 (nœud 1) ; §12 (`boundary_budget_follows_settings_version`) ; §13 (réponse à `commandes.md`) ; §14 (`frame-L3`) |
| `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` points 26 et 31 : `frame-L0` attend `core-L5` (son manifeste nomme `t3dd_journal`) ; les demandes de branchement du registre de `reglages.md` §14 reprises dans `frame-L1`, `L3`, `L4`, `L6`, qui dépendent de `reglages-L1` ; `track_born(track, scene)` | §3.8 ; §14 |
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

