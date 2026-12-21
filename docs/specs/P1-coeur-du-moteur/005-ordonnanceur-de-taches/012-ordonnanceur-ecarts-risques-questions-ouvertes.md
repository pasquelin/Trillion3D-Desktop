# ordonnanceur — 13. Écarts, risques, questions ouvertes … Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures préparatoires (DEC-223, qui remplace l'ordre
de DEC-107). Chaque point qui attendait une mesure porte donc ici **le défaut que le code prend en
attendant** (l'option la plus probable d'après les mesures et essais déjà faits, sur la seule machine
de mesure, DEC-148), **le banc qui tranchera** et **la règle qui choisira**. Sauf mention, la règle est
DEC-103 et DEC-130 : l'option plus rapide au-delà du bruit de la règle commune (`bench_runner`)
l'emporte, sans seuil relatif ; dans le bruit, le défaut reste. Chaque défaut est un réglage déclaré, ou
une forme cachée derrière une interface de ce design (DEC-105) : changer d'option plus tard est un
changement de valeur ou d'un module interne, par amendement, jamais une réécriture. Aucun nouveau banc
n'est lancé avant la validation ; la série de nuit déjà prête (`prep-ordonnanceur`, commandes 6, 7 et 8,
et sa seconde passe) se lance quand le mainteneur le veut.

**Points à trancher par la mesure**

| # | Point | Défaut pris en attendant | Banc qui tranche | Règle |
|---|-------|--------------------------|------------------|-------|
| TM-1 | classe des workers de service (Q-S2 ; l'ancienne question 7 ; la lecture de « quatre pas d'horloge » contre le cas « sous la résolution », moins de 1,5 pas, de la règle commune) | `task.service_class = auto` : **`idle` sous macOS** sur une machine à niveaux plus lents (ce que la règle commune lit dans la mesure faite) ; `prompt` sous Windows ; `economy` sur les autres systèmes à niveaux plus lents ; `standard` sur un seul niveau (§3.4, §3.25 point 1, §9) | `prep-ordonnanceur`, commande 6 (`calm`) : A à tranches de 2 000 µs, Aservice (`economy`, `idle`, la combinaison) | DEC-103, DEC-130 ; dans le bruit, `economy`, **exception écrite** à « le défaut reste » : l'option en place au sens de DEC-103 est `economy` (le défaut d'avant la mesure et le repli de la règle A), et l'avertissement d'Apple sur l'arrière-plan fait revenir à elle sans écart lisible (§3.25 point 1) ; Aservice ne compte que si sa part calculée au calme perd au plus une tranche par image (§3.25 point 1), sinon A seule décide ; la combinaison n'entre dans le choix fermé que si elle gagne, par amendement |
| TM-2 | durée de l'étalonnage du rapport entre niveaux | `task.throttle.level_calibration_ms` = 20 | commande 6, Aprobe : cinq mesures de 20 ms contre une de 10 s | seul un écart « apart » au-delà du bruit change le défaut |
| TM-3 | marge du facteur de la sonde, qui absorbe aussi la sous-estimation du rapport par la mesure saturée (environ 5 % ici, estimation) | `task.throttle.factor_margin` = 0,25 | commande 6 (Aprobe, sans et avec charge) ; commande 8 (E2 sur secteur) | **ne peut que monter** : 0,25 reste si les phases sans bridage ne donnent aucune fausse alerte (une suite de `confirmations` sondes au-dessus du facteur) ; sinon la plus petite marge au-dessus qui n'en donne aucune |
| TM-4 | `-b` posé après le départ, non détecté de façon sûre | `task.throttle.confined_probes` = 0 : troisième indice écrit et coupé, limite écrite et dite par `task.topology.get` (§3.25 point 3) | commandes 6 et 7 (Aprobe, A5 sous `-c utility` et `-b`), avec la plus longue suite de sondes au-dessus du seuil de retour publiée par phase (complément de la fiche du banc) | le plus petit N sans fausse alerte dans les phases sans bridage qui voit `-b` ; aucun : 0 reste |
| TM-5 | primitive de sommeil et de réveil (l'ancienne question 6) | `park`/`unpark` de la bibliothèque standard, derrière `src/sleep.rs` (L2) | partie B au calme (commande 6) ; puis `atomic-wait` contre `park` dans `bench/ordonnanceur` (L6) | budgets absolus de 5 µs (réveilleur) et 50 µs (latence) au p99 ; entre primitives sûres, DEC-130 ; un dossier d'`unsafe` seulement si aucune ne tient le budget (DEC-083, DEC-086), qui revient alors au mainteneur |
| TM-6 | étalonnage de la rotation (B4) | l'étalonnage actuel (allers et retours à chaud) | B4 au calme (commande 6) ; partie « étalonnage » de `bench/ordonnanceur` (L6) | la méthode la plus proche de B1 au-delà du bruit ; dans le bruit, l'actuelle ; borne absolue de 20 ms |
| TM-7 | file globale partagée par tous les producteurs (C3) | une file globale par bande (§3.6) | C au calme, série actuelle et série à threads au plus égaux aux processeurs (commande 6) | budget absolu de 20 µs au p99,9 ; manqué par la seconde série aussi : moins de producteurs par file |
| TM-8 | une bibliothèque de tâches ou notre boucle (l'ancienne question 5) | **notre boucle** (lots L2 à L4) ; l'API de §4 ne nomme aucun type d'une bibliothèque (DEC-102) | `bench/ordonnanceur` (L6) face à la barre de D (`rayon-core` `join`, `chili`, puis `forte` et `bevy_tasks`) | DEC-130 au p50 et au p99, sans allocation dans la frame ; dans le bruit, notre boucle ; seul l'intérieur de L2 changerait (§3.25 point 7) |
| TM-9 | mode basse consommation | les nombres de workers suivent les cœurs disponibles, inchangés par le mode ; la sonde ne le prend pas pour un bridage | E2 sur secteur (commande 8) | la règle de §3.3 suit déjà les faits ; une fausse alerte renvoie à TM-3 |
| TM-10 | files de la seconde passe (T-NON-11) | Chase–Lev à plage coupée, file fixe, file globale bornée à nous | seconde passe de `prep-ordonnanceur` (C4, C5, D2nd), série de nuit ; file à blocs au banc annoncé | DEC-130 ; dans le bruit, Chase–Lev reste |
| TM-11 | aide des workers de frame au travail de fond | `task.frame_helps_background = between_runs` (§3.13) | `bench/ordonnanceur`, « fond » (L6) | retard du début d'étape ≤ budget du pas + 20 µs au p99 (absolu), sinon `loading_only` ; chargement pas plus court au-delà du bruit, `never` (l'ancien seuil « 2 fois » est retiré, DEC-130) |
| TM-12 | panique attrapée par système (DEC-204) | `task.panic.on_system = suspend`, profil `game-release` en `panic = "unwind"` (§3.24) | `prep-panne-systeme` (fiche écrite, banc pas écrit) | DEC-204 lue avec DEC-130 : surcoût dans le bruit, gardé ; hors du bruit, le choix revient au mainteneur avec la mesure |
| TM-13 | les réglages marqués `[à mesurer : bench/ordonnanceur, …]` de §9 (équilibrage, pas vide, inversion, fond, compteurs, piles, queue, domaines, affinité, minuteurs) et les budgets de §5 et §12 (barrière, pas vide, canaux, repos, aide des cœurs lents) | la valeur de la colonne « Défaut » de §9 ; les budgets écrits | `bench/ordonnanceur` (L6), et les bancs nommés à chaque ligne | DEC-130 entre deux valeurs ; les budgets absolus restent des budgets ; la lecture de la table de §9 est dite en tête de cette table |
| TM-14 | classe des ouvriers de l'attente (amendement [`042-les-commandes-declarees-interactive-ont-leur-ouvrier`](amendements/042-les-commandes-declarees-interactive-ont-leur-ouvrier.md) point 11) | `task.waited_class = standard`, `prompt` sous Windows (§3.4) (amendement [`051-le-travail-du-moteur-qu-une-personne-attend-va-a-l-ouvrier`](amendements/051-le-travail-du-moteur-qu-une-personne-attend-va-a-l-ouvrier.md) point 6) | `bench/ordonnanceur`, partie « attente », charges (1) à (6), `standard` contre `prompt` | `standard` s'il tient la réponse sous 200 ms au p99 sous toutes les charges ; sinon `prompt` s'il la tient et garde le retard du début d'étape et le temps d'image dans le bruit ; sinon un amendement |
| TM-15 | budget du travail attendu (amendement [`042-les-commandes-declarees-interactive-ont-leur-ouvrier`](amendements/042-les-commandes-declarees-interactive-ont-leur-ouvrier.md) point 10) | `task.waited_job_budget_ms = 2000` (provisoire : 1,29 s mesurées une fois et demie, arrondies) | `bench/ordonnanceur`, partie « attente », charge (5) avec 500, 2 000 et 10 000 ms | la plus grande valeur qui garde les images dans le bruit et la réponse sous 200 ms au p99 (Q-SC6) ; à remesurer sur chaque machine (DEC-148) |

**Défauts corrigés le même jour** (sans attendre de mesure) :

| Défaut | Où | Correction |
|--------|----|------------|
| la mesure du rapport entre niveaux ne retirait pas les boucles interrompues avant la coupure, comme le fait le banc | §3.25 point 3, §9 | retrait par `task.throttle.level_interrupt_factor` (2) au-dessus de la plus grande médiane des participants qui ont gardé au moins `task.throttle.level_least_durations` (64) durées ; aucun participant au minimum : fait absent, raison `no_participant_at_least_durations` ; tests L1 |
| trois cas de matériel que la coupure en deux groupes ne couvrait pas (fiche du banc, DEC-148) | §3.25 point 3 | trois niveaux ou plus : autant de groupes que de niveaux lus ; fils matériels : un participant par cœur physique ; mesure saturée : sous-estimation absorbée par la marge, TM-3 |
| `-b` posé après le départ laissé « ouvert » | §3.25 point 3 | conduite du moteur écrite ; troisième indice écrit et coupé (`task.throttle.confined_probes`), TM-4 |
| textes périmés : rapport de la boucle « environ 1,4 » (essais : 1,31 à 1,36) ; « le banc lit aujourd'hui `PROBE_ASSUMED_LEVEL_RATIO` = 4 » (retiré par le lot `29bf5cf`) ; seuil de 5,14 (4,11 × 1,25) sous `-b` (aujourd'hui 1,63 à 1,71) ; seconde passe « pas dans le banc » (écrite depuis `74d5c95`) ; « avant la porte » (DEC-223) | §3.25 points 3, 9, 10 ; §12 | chiffres et états mis à jour |
| un seuil relatif entre deux options (« chargement divisé au moins par 2 ») | §3.13, §12 | règle DEC-130 |
| une ligne de §3.4 qui disait `Idle` jamais employé par défaut, contre le défaut lu par la règle commune | §3.4 | la classe du travail de fond suit `task.service_class` (TM-1) ; le risque d'Apple est borné par §3.13 pour les travaux de fond (bande `Deferred`, que les workers de frame prennent entre deux exécutions), **pas pour les tâches de la bande `Service`** que seuls les workers de service jouent, comme la pompe de la façade : ce qui ne doit pas attendre ne passe pas par elles (amendement [`059-le-reveil-de-l-hote-sur-une-panique-la-panique-d-un-ouvrier`](amendements/059-le-reveil-de-l-hote-sur-une-panique-la-panique-d-un-ouvrier.md)) |

**Ce que les lots en attendent** : `ordonnanceur-L1` code la coupure en k groupes, le retrait des boucles
interrompues et un participant par cœur ; `ordonnanceur-L2` le troisième indice, coupé ;
`ordonnanceur-L5` déclare les trois réglages neufs et les raisons `no_participant_at_least_durations`,
`level_ratio_hardware_threads_not_told` et `confined_to_slow_cores_not_told_apart` dans
`task.topology.get`. Les noms des deux réglages de la mesure sont ceux que `reglages.md` déclare à côté
de `cpu.level_ratio` (même passe, autre architecte).

### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où

Source : la relecture de cohérence des designs soumis de P1, vérifiée point par point dans le texte
et, pour les chiffres, dans `bench/resultats/P1/prep-ordonnanceur.json` et
`bench/resultats/P1/prep-frame-attente.json`. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| le lot de service écrit en bande `Service`, contre `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (bande `Frame`, il tient le monde et arrête les pas) | §2, §3.6, §3.12 | bande `Frame` ; le vidage des caches n'est plus une tâche de la bande `Service`, c'est le nœud S5 du lot |
| Q-S2 lue « dans le bruit » avec un écart interquartile pris au seul mélange | §3.25 point 1, §9, §12, §13 (question 7) | vrais chiffres (502 516 127 it/s, écart interquartile 2 510, contre 502 098 565, 0 ; écart 417 562, bruit 5 020) : hors du bruit, la règle commune donne `idle` ; question 7 : (b) appliquer la règle, recommandé ; (a) garder `economy`, un écart à DEC-130 ; tranchée sur la remesure au calme de cette nuit |
| cinq nœuds exclusifs par pas | §3.7, §3.8, §5, §12, §13 | au moins six (1, 4, 6, 8a, 8b, 10), plus les systèmes `exclusive` ; banc « pas vide » sur six, puis avec deux systèmes `exclusive` ; le seuil de 25 µs est un budget absolu de C-5, inchangé |
| un pas jamais refermé sur `Ended` ou `Failed` | §3.7, §3.8 | le propriétaire de l'entrée referme dans son port de fin, sur le worker ; pour un pas : pause décidée avant d'ouvrir le pas, `World::abandon_step` sur `Failed` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) |
| « steal si p50 gagne ≥ 5 % » ; « < 1 % du temps des systèmes » | §5, §12, §13 | règle du bruit sans seuil relatif (DEC-130) ; emprunt du magasin une fois par nœud par défaut |
| rapport entre niveaux fixé à 4 sous macOS et iOS (DEC-105, DEC-148) | §3.25 point 3, §9 | `task.throttle.level_ratio` dérivé, mesuré par la méthode saturée avec la boucle de la sonde, après l'étalonnage de la rotation et jamais avec lui, remesuré seulement quand rien n'est en vol ; **aucun repli** (décision de l'agent qui conduit, DEC-142, DEC-105, DEC-148) : non mesuré, la sonde est bloquée (`level_ratio_unmeasured`), ou l'auteur pose le rapport par plateforme ; ce que le banc change ; `-b` posé après le départ : ouvert jusqu'à la mesure de cette nuit |
| forme du nœud S5 (un nœud par module, point ouvert) | §3.7, §13 | un nœud parallèle par magasin, puis un nœud exclusif pour les modules ; point fermé |
| troisième graphe sans lieur ni installeur | §3.22 | lié et installé par S6, lié par S2 pour une piste qui naît `predicting` ; `frame.resim.enable` attend le point de service suivant |
| règle de B4 écrite deux fois | §3.9, §12, §13 | une seule règle, celle de §3.25 point 5 ; la condition de ± 30 % est manquée et remplacée |
| noms et renvois | §3.6, §3.7, §3.12, §4 | `frame.service.budget_fraction` ; 8 192 pistes à deux graphes, 5 461 à trois ; trois temps au lieu de « installé à la frontière » ; l'emplacement tient l'`Arc<GraphBody>` né à la compilation, que `bind` atteint par `Arc::get_mut` et que `install_graph` déplace sans allouer ; `scene.load.max_concurrent` n'est pas `auto` ; liste fermée des codes complétée |
| chiffres et marques | §3.6, §3.9, §3.15, §3.25 point 2, §5, §9 | « à égalité à N = 1 » devient « non lisible » ; raccord des deux budgets de `unpark` ; marques `[à confirmer]` et `[à mesurer]` déjà tranchées retirées |
| contre-relecture : le repli de 4 du rapport entre niveaux | §3.25 point 3, §9, §14 | `task.throttle.fallback_level_ratio` retiré (décision de l'agent qui conduit) : non mesuré, la sonde est bloquée (`level_ratio_unmeasured`), l'auteur peut poser le rapport par plateforme ; test `probe_blocked_when_level_ratio_unmeasured` ; 4,11 nommé (noyau `chain`, note d'essai non publiée) |
| contre-relecture : un `Arc` créé à l'installation, donc une allocation chez le conducteur | §3.7, §4 | l'`Arc<GraphBody>` naît à la compilation ; `bind` par `Arc::get_mut` ; l'installation déplace l'`Arc` |
| contre-relecture : remesure du rapport sur tous les cœurs à chaque relecture | §3.25 point 3, §9, §14 | après l'étalonnage de la rotation, jamais avec lui ; remesure seulement quand rien n'est en vol, coupée par un lot posé, donc au chargement suivant ; tests en L1 et L2 |
| contre-relecture : `economy` écrit comme défaut à §3.4 et à L5 | §3.4, §14 | valeur ouverte, question 7 |
| contre-relecture : « le nœud S5 d'un module arrêté a un plan nul » | §12 | le nœud exclusif de S5 saute le module |

**Hors de ce design** : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (vidage du journal et relecture de la topologie hors du lot ;
budget de `install` comme part du lot ; fournisseur du fait `cpu.level_ratio`), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
(`task.throttle.level_ratio` sans repli, fait `cpu.level_ratio`) et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`
(`scene.load.max_concurrent` en une seule forme) ont été alignés par leurs auteurs le même jour.

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : les études verrouillées de l'audio, des effets visuels et du code de jeu (DEC-185, DEC-202,
DEC-204), et l'étude de l'éditeur (DEC-207) ; T-AUD-3, T-EFX-1, T-EFX-29, T-JEU-8, T-JEU-17, T-BUILD-1 amendé ;
pour les mesures, la fiche `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Dépouillement de la
mesure ») et les fichiers `bench/resultats/P1/prep-ordonnanceur.json` et
`bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`). Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| `prep-panne-systeme` : les cinq questions de sa fiche tranchées avant la mesure (taille : lecture stricte, tout écart au mainteneur, sans seuil, toujours présenté de la même façon ; masse de code de `prep-ecs`, puis l'écart réel de `p1-simulation` publié par LT6 et porté au mainteneur ; récupération sans seuil ; frontière par nœud à deux conditions ; pile capturée sans résolution) ; aucun lot n'attend le banc | §3.24 point 1, §9 | `task.panic.capture_backtrace` | `prep-panne-systeme` |
| DEC-204, T-JEU-8 : panique attrapée par système | §3.24 point 1, §4, §9 ; L3, L5 | `catch_unwind` par lot de système ; nœud suspendu au pas suivant ; `task.system_suspended`, `task.system.resume`, `task.panic.on_system` ; panique d'un nœud du gabarit : arrêt dans l'ordre | `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order`, `suspended_system_listed_and_resumed` ; `prep-panne-systeme` |
| T-BUILD-1 amendé : `unwind` pour le jeu livré, `abort` pour les outils et les bancs | §3.24 point 1 ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 | profil `game-release` | `prep-panne-systeme` |
| T-AUD-3 : cœur du fil du son gardé | §3.23 point 7, §3.24 point 2 ; L1 | le cœur retiré du masque des workers de frame là où l'on place | `audio_core_kept_free_of_frame_workers` |
| T-JEU-17 : écriture de sauvegarde en fond ; la bande de fond `Deferred` sert `JobPriority::Background` (demande de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | §3.24 point 3 ; L2, L4 | rien de neuf : la règle des tâches bloquantes, nommée ; le lot de la bande de fond et du « zéro fil » est `ordonnanceur-L2` | `blocking_write_never_runs_on_a_frame_worker` |
| T-EFX-1, T-EFX-29 : deux versions d'une tâche d'effets, budget à elles | §3.24 point 5 | rien de neuf : `gpu_variant` et le budget de famille de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | `gpu_variant_declared_never_chosen_in_p1` |
| étude de l'éditeur (DEC-207) : une classe « éditeur / interface » | §3.24 point 4, §9 ; L5 | pas de bande de plus, ce n'est pas la bande de fond : processus à part ; `task.editor.class_while_playing` | `editor_lowers_its_class_while_child_plays` |
| mesures de `prep-ordonnanceur` (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère, DEC-148) | §3.25, §3.3, §3.4, §5, §9, §10, §12 | `task.service_class` : la règle commune donne `idle` sous macOS, valeur ouverte jusqu'à la question 7, tranchée sur la remesure au calme de cette nuit (combinaison candidate ; amendement du 2026-11-19) ; `frame_class` inchangé, gain du tourniquet publié avec sa réserve ; sonde de vitesse sur un worker au repos, avec hystérésis, extinction et table par plateforme ; budgets de réveil manqués et écrits ; 1/256, en chaîne, rotation du service à 0, relecture à 2 000 ms ; files confirmées ; barre de `rayon-core` chiffrée | tests de §3.25 point 3 ; remesures au calme |
| **classe du service et DEC-103, au mainteneur (question 7)** (corrigé le 2026-11-19 ; depuis : TM-1) : frame seule 502 516 127 it/s, écart interquartile 2 510 ; avec 4 utilitaires 502 098 565, écart interquartile 0 ; l'écart (417 562 it/s, 0,083 %) dépasse le bruit (5 020) : la règle commune (`bench/shared/src/noise.rs`) et celle du design (§12, ligne A) donnent **`idle`** ; garder `economy` serait un écart à DEC-130 et à la règle commune, que seul le mainteneur peut accorder ; l'ancienne lecture « dans le bruit » est retirée ; **la question se tranche sur la remesure au calme de cette nuit** (tranches de 2 000 µs pour A, 1 000 µs pour Aservice) | §3.25 point 1, §9, §12 | valeur de la règle sous macOS ouverte ; recommandé : `idle` | remesure de A et Aservice au calme |
| **candidate** : la classe du service par image (`idle` pendant qu'une image calcule, `economy` sinon ; drapeau « image en cours » publié par le conducteur, classe changée à la prise de tâche seulement si elle doit changer) | §3.25 point 1 | hors du choix fermé de P1 ; ne s'écrit pas à L5 ; entre au choix par amendement si le complément du banc la montre gagnante au-delà du bruit, avec le coût d'un changement de classe | complément de banc |
| **risque** : l'utilitaire n'oriente pas le service (7,3 % sur les cœurs efficacité à 4 threads, pour 90 % attendus ; l'arrière-plan les y envoie entièrement dans le mélange ; machine de mesure seulement) | §3.25 point 1 | la question 7 décide ; la combinaison est candidate | remesure de A au calme, trois séries |
| **question ouverte** (question 5 ci-dessous ; depuis : TM-8) : une bibliothèque de tâches ou notre boucle | §3.25 point 7, §10 | rien avant `bench/ordonnanceur` | `bench/ordonnanceur` |
| **question ouverte** (question 6 ci-dessous ; depuis : TM-5) : un dossier d'`unsafe` (DEC-083) pour une primitive de réveil, `park`/`unpark` manquant le budget de 5 µs au p99 (6,96 à 83,8 µs) | §3.25 point 4 | aucun dossier avant la remesure de B au calme ; pistes sans `unsafe` d'abord | remesure de B |
| **écart à la règle de ce design** : C3 manque le budget de 20 µs (278,5 µs au p99,9 à 12 producteurs, 20 threads pour 12 processeurs) ; la règle « moins de producteurs par file » est déclenchée et pas appliquée | §3.25 point 6 | candidate jusqu'à la remesure au calme, qui garde la série actuelle et en ajoute une à producteurs et consommateurs au plus égaux aux processeurs | remesure de C |
| B4 : un étalonnage qui mesure un réveil après un court sommeil | §3.25 point 5 ; L6 | amendement du banc, dans `ordonnanceur-L6` ; selon DEC-130, la méthode la plus proche de B1 au-delà du bruit l'emporte, repli sur l'étalonnage actuel ; seule la borne de 20 ms reste absolue | `bench/ordonnanceur`, partie « étalonnage » |
| T-NON-11 : seconde passe non mesurée (`forte`, `bevy_tasks`, file à blocs, C4, C5) (depuis : TM-10, écrite et à mesurer après la validation) | §3.25 point 10 | ni confirmé ni infirmé ; écrite, à mesurer après la validation (DEC-223) | complément de `prep-ordonnanceur` |
| DEC-211, DEC-215 : fournisseur de fils, zéro fil de travail, fil principal du navigateur sans attente | §3.24 point 6, §4, §9 ; L2 | `ThreadProvider` ; `task.frame_workers` et `task.service_workers` à partir de 0 ; `task.blocking_without_worker` ; coût natif nul | `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits` |
| remarque de la contre-relecture : `ordonnanceur-L6` attend les réponses de `prep-ordonnanceur` D | §14 | colonne « Dépend de » | — |

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où

Sources : l'étude verrouillée `docs/specs/000-etudes/002-core-boucle-de-frame/etudes/etude-p1-ordonnanceur-frame.md` (§4, lots de
l'ordonnanceur ; §8 ; §9, questions tranchées par DEC-154), les lignes T-CPU-17 à T-CPU-24 et
T-NON-11 de `docs/regles/03-techniques-de-pointe/00-sommaire.md`, DEC-142, DEC-148, DEC-173, DEC-181, et les
études du son, des PNJ, de la physique, de l'animation et des usages hors jeu. Le design reste
`SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-CPU-19, DEC-154 : domaines de cache et de mémoire, la règle en P1 | §3.23 point 1, §4, §9 ; `ordonnanceur-L1`, `L2` | domaines et nœuds dans la topologie, affectation pure, vol « domaine d'abord », 30 topologies injectées | `plan_workers_assigns_domains`, `domain_first_steals_local_then_remote`, `domains_read_from_sample_sysfs` ; B5 conçu |
| T-CPU-20 : CPU Sets sous Windows, chaîne de capacité sous Linux | §3.23 point 2, §10 ; L1, L5 | classe d'efficacité lue, drapeaux d'allocation absents et dits ; chaîne écrite | `capacity_fallback_chain_on_sample_sysfs`, `absent_facts_are_recorded` (L1), `absent_facts_are_reported` (L5) |
| T-CPU-18, DEC-154 : cale de conseil de performance | §3.23 point 3, §4, §9 ; L2 | `PerfHintSink`, vide par défaut ; Android en P2/P7 | `perf_hint_receives_targets_and_actuals`, `perf_hint_empty_costs_nothing` ; B10 conçu |
| T-CPU-23 : fin de nœud sur cœurs inégaux | §3.23 point 4, §9 ; L2, L6 | `task.tail_fast_only`, retirée si le banc ne la justifie pas | B4 |
| T-CPU-24 : minuteurs regroupés ; fond qui cède à l'énergie | §3.23 point 5, §4, §9, §10 ; L4 | tolérance par minuteur, marge de minuterie sous Linux (`rustix`), pause de `Deferred` | `timers_coalesce_within_tolerance`, `background_yields_when_hot` ; banc « repos » |
| relecture de conformité de la seconde passe | §3.23 point 5, §8, §9, §12, §14 | échelle thermique à nous et sa table par plateforme ; source de `park_timeout` dans Rust 1.100.0 ; tests par les commandes à L5 ; double des faits ; C4 et C5 attendent `bench/ordonnanceur` ; `forte` épinglé à `=1.0.0-beta.2` | `absent_facts_are_recorded`, `realtime_audio_class_refused_with_reason` |
| T-CPU-22 : profils de cœurs | §12 ; L6 | `bench/ordonnanceur` à 2, 4 et beaucoup de cœurs | L6 |
| T-NON-11 : ne pas changer ce qui est au meilleur niveau | §3.23, §8, §12 | rien ne change ; les bancs préparatoires C et D élargis le confirment | B2, B3 |
| DEC-181 : fil « périphérique », priorité haute pour l'horloge extérieure ; voies et travaux reprenables | §3.23 points 6 et 9, §4, §9 ; L2 | `DedicatedRole::Peripheral`, deux réglages de classe ; l'existant couvre l'écriture ordonnée des images et l'accumulation | `peripheral_thread_declared_and_listed` |
| étude du son : classe temps réel, par plateforme, refus visible ; dossier en P6b | §3.4, §3.23 point 7, §4, §9, §10 ; L1, L5 | `ThreadClass::RealtimeAudio`, table par plateforme, repli réglable | `realtime_audio_class_refused_with_reason` (L1), `realtime_audio_refusal_is_visible` (L5) |
| DEC-173 : une tâche peut déclarer une version GPU | §3.23 point 8, §4 ; L3 | `gpu_variant`, `determinism`, refus sur un nœud au déterminisme exigé | `gpu_variant_declared_never_chosen_in_p1`, `gpu_variant_refused_on_deterministic_node` |
| DEC-142, DEC-148 : tous les chemins écrits, rien supposé de la machine | §3.23 point 10 ; §3.4 (Android sans affinité) | table capacité, chemin par plateforme, repli, état ; faits absents dits | tests sur topologies et textes injectés, CI des trois systèmes |
| études des PNJ, de la physique, de l'animation | §3.23 point 9 | déjà couvert : voies et annulation, enfants d'un nœud, plans par groupe ; pas de cinquième bande | — |

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md`, l'étude
`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| rafales | une rafale est une exécution ordinaire, `Urgent`, réarmée n fois ; base de versions croissante à travers elle | §3.22 (nouvelle) |
| troisième graphe | une piste qui prédit a trois graphes, jamais deux en vol | §3.22 |
| canaux | beaucoup de pistes, au plus un lot en vol chacune, durées lues par piste ; cible à mesurer | §3.22, §12 |
| réseau | threads dédiés, files bornées, nœuds par destinataire : les formes existantes | §3.22 |
| preuves | un test (`burst_rearms_and_never_overlaps`) et une partie « canaux » de `bench/ordonnanceur` | §12 |
| file entre deux pistes | la copie appariée passe par des voies `SpscRing` à un producteur et un consommateur, ordonnées par la marche liée ; la marche liée se règle dans le conducteur, dans les deux sens, sans `run_graph_after` (quatrième relecture) | §3.22 |
| état de l'art, techniques, export | une ligne d'état de l'art (rafales de correction) ; `T-NET-1` ; l'export | §8 |
| lots | aucun lot nouveau : un test de plus à `ordonnanceur-L3`, une partie de plus à `ordonnanceur-L6` | §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` |

