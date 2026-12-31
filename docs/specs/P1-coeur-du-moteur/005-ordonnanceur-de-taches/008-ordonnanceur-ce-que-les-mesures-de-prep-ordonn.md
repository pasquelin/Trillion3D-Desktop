# ordonnanceur — 3.25 Ce que les mesures de `prep-ordonnanceur` imposent (commit mesuré `51bdf39`, résultats versés en `6312072`)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

### 3.25 Ce que les mesures de `prep-ordonnanceur` imposent (commit mesuré `51bdf39`, résultats versés en `6312072`)

Sources : la fiche `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Dépouillement de la mesure
(2026-11-18) », son tableau de quinze amendements, et les deux séries de résultats du banc
`prep-ordonnanceur` : série normale et série en basse consommation (E2). **Les
chiffres valent pour la machine de mesure seulement** (MacBook Pro M2 Max, macOS ; DEC-148 : elle n'est
pas une référence), et la mesure a été prise **sous charge étrangère** : les autres programmes chargeaient
la machine de 125 à 427 %. Les autres plateformes restent conçues, à mesurer. Les verdicts se lisent selon
DEC-130 (§12).

1. **La classe du service (Q-S2) : la règle commune donne `idle`, défaut pris en attendant la
   remesure** (amendement du 2026-11-19, qui corrige une lecture fausse du fichier de résultats ;
   préparation de la validation du 2026-11-19, DEC-223 : l'ancienne question 7 devient le point
   « à trancher par la mesure » TM-1 du §13). Chiffres de
   la série normale de `prep-ordonnanceur`, partie A, médiane des médianes des 8 threads de frame :
   **seuls, à côté du mélange utilitaire, 502 516 127 itérations par seconde, écart interquartile
   2 510** ; **dans le mélange avec 4 threads utilitaires, 502 098 565, écart interquartile 0**. L'écart
   vaut **417 562 it/s** (0,083 %, environ quatre pas d'horloge d'une tranche de 200 µs) ; le bruit vaut
   2 × 2 510 = **5 020 it/s**. La règle commune (`bench/shared/src/noise.rs`, DEC-103) le lit **hors du
   bruit** : l'un des deux écarts interquartiles n'est pas nul, le cas « sous la résolution de
   l'horloge » ne s'applique donc pas. Avec 4 threads d'arrière-plan, 503 040 000 des deux côtés : écart
   nul, et les threads d'arrière-plan avancent (au moins 2 564 tranches par seconde). La règle de ce
   design (§12, ligne A) donne donc **`idle`** sur cette machine. L'ancienne lecture, « l'écart
   interquartile vaut 0, le bruit n'est pas lisible, l'écart est dans le bruit », prenait l'écart
   interquartile du seul mélange ; elle est retirée. Hors médiane, le p10 des threads de frame tombe à
   125 M avec l'utilitaire contre 406 M avec l'arrière-plan, leur part sur cœur performance à 0,834
   contre 0,904 : ces écarts vont dans le même sens, bien plus grands. Ce qui pèse en face : la charge
   étrangère pendant la mesure ; l'écart ne vaut qu'environ quatre pas d'horloge, au-dessus du cas
   « sous la résolution » de la règle commune (moins de 1,5 pas) mais de peu ; et Apple prévient qu'un
   thread en arrière-plan peut ne pas tourner du tout pendant longtemps, ce dont pâtirait la bande
   `Deferred` (commandes, chargement, `prepare`). Ce dernier risque est borné par le design lui-même :
   les workers de frame (`critical`) prennent les pas de fond entre deux exécutions
   (`task.frame_helps_background = between_runs`, §3.13), et tous les workers chargent quand aucune
   étape ne tourne ; seuls les travaux qui ne savent pas se couper et les tâches bloquantes restent
   à la famille de service. Le service en arrière-plan est **lent
   par construction** : p10 de 13 M contre 122 M itérations par seconde pour l'utilitaire à N = 8 ; il
   avance (au moins 2 564 tranches par seconde et par thread dans le mélange), lentement.

   **À trancher par la mesure (TM-1, §13).** *Défaut pris en attendant* : la valeur que la règle
   commune lit dans la mesure faite, **`idle` sous macOS** sur une machine à niveaux plus lents ;
   `economy` sur les autres systèmes à niveaux plus lents (conçu, non mesuré) ; `standard` sur un seul
   niveau ; sous Windows, `prompt` sur tout nombre de niveaux (§3.4). C'est la sortie de la règle dérivée `service_class_rule` de `task.service_class` (§9) :
   changer d'option plus tard change la valeur que rend la règle, rien d'autre. *Banc qui tranche* :
   la remesure au calme de `prep-ordonnanceur` (commande 6, course `calm`, de la série de nuit
   déjà prête), partie A à tranches de 2 000 µs (environ 48 000 pas d'horloge : les quatre pas de
   l'écart d'aujourd'hui y pèsent dix fois moins), et partie Aservice (trois séries : `economy`, `idle`,
   la combinaison). *Règle* : DEC-103 et DEC-130, par la règle commune de `bench_runner` (cas de
   l'horloge compris) : l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; dans le
   bruit, `economy`, le repli. **C'est une exception écrite à « dans le bruit, le défaut reste »** : au
   sens de DEC-103, l'option en place est `economy`, le défaut que ce design avait avant la mesure et
   le repli écrit dans la règle de la partie A (§12) ; `idle` n'est pris en attendant que parce que la
   règle commune le lit dans la mesure faite. Si la remesure, plus fine, ne lit plus d'écart au-delà du
   bruit, rien ne justifie plus `idle`, et l'avertissement d'Apple (un thread en arrière-plan peut ne
   pas tourner du tout pendant longtemps) fait revenir à l'option en place, qui garde le travail de
   fond en marche. Le verdict d'Aservice ne compte que si la part de la période calculée par
   les threads de frame, au calme, ne perd pas plus d'une tranche d'Aservice par image sur la part
   demandée (la perte que la construction du banc admet : une tranche qui finirait après la part de
   calcul n'est pas commencée ; 0,5 demandé et des tranches de 1 000 µs à 120 images par seconde donnent
   au moins 0,38) ; les essais chargés donnaient 0,13 à 0,19 (note du banc, essai sur `51ce822`, non publié comme mesure), ce qui, au calme, dira si c'était la charge
   (hypothèse de la note) ou la méthode. Si la part reste en dessous, Aservice ne tranche pas : la
   lecture de A seule décide, et la fiche du banc est reprise.
   - **Candidate, la combinaison** (DEC-130 : chacune gagne sur un point), **hors du choix fermé de P1
     tant que le banc ne l'a pas mesurée** (§13) : `idle` pendant qu'une image calcule (le service ne prend
     alors rien à la frame), `economy` le reste du temps (la bande `Deferred` avance). Son mécanisme : le
     conducteur publie un **drapeau atomique « image en cours »** ; **à chaque prise de tâche**, un worker de
     service lit ce drapeau et pose `idle` si une image calcule, `economy` sinon, **seulement si sa classe
     doit changer**. Le coût d'un changement de classe est mesuré et publié par le complément du banc. Elle
     ne s'écrit pas à `ordonnanceur-L5`.
   - **Le complément du banc, au calme, à une résolution suffisante** (la remesure de la série de nuit, commande 6),
     compare trois séries : `economy`, `idle` et la combinaison ; la règle dérivée prend la gagnante
     au-delà du bruit de la règle commune, `economy` dans le bruit.
   - **La règle lit `reads = [os, cpu.levels]`** : `idle` n'est possible que sur les systèmes où il a été
     mesuré ; ailleurs, `economy`, « conçu, non mesuré ».
   - **Risque** (§13) : l'utilitaire n'envoie que **7,3 %** du service sur les cœurs efficacité à
     4 threads, pour 90 % attendus ; l'arrière-plan l'y envoie entièrement dans le mélange (74 % à N = 4
     seul).
2. **La classe de frame** ne change pas : interactive (`critical`, DEC-108). Le manuel dit ce que
   `fixed_realtime` fait gagner sur cette machine, **avec sa réserve** : p10 de 499 M contre 342 M
   itérations par seconde à 8 threads, part sur cœur performance 0,993 contre 0,906 ; mais **sous charge
   étrangère**, où le tourniquet passe devant les autres programmes ; **à égalité à N = 4** (497 M
   contre 494 M) ; **non lisible à N = 1** (479 M contre 477 M : un seul thread, une seule série, aucun
   écart interquartile entre threads, la règle commune ne peut rien y lire ; amendement du 2026-11-19). Ce que l'auteur perd : le thread sort des classes du
   système (il se relit « défaut »), le système ne le ménage plus pour l'énergie ni la chaleur.
3. **Le bridage (Q-S10, A5) : une sonde de vitesse, sur un worker au repos.** Le processus du banc, lancé
   sous `taskpolicy -c utility` puis `-b`, mélange 8 + 4 (une série chacun) : sous les deux plafonds, **les
   workers relisent « interactive »** du début à la fin ; leur vitesse tombe pourtant : part sur cœur
   performance 0,318 et p10 de 112,5 M (la vitesse d'un cœur efficacité) sous `-c utility`, part 0,000 et p10
   de 8,3 M (15 fois sous la référence efficacité) sous `-b`. Seul **le thread principal** relit
   « utility », sous `-c utility` ; sous `-b`, il relit « interactive ». La classe relue ne suffit donc
   pas, et la vitesse est nécessaire pour `-b`.
   - **La boucle témoin** (L1) : une boucle entière sans mémoire, chronométrée par l'horloge monotone ; elle
     rend la durée et son rapport à sa référence. **Sa longueur se dérive au démarrage** du fait
     `clock.resolution_ns` (lu par la façade, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 8) : la boucle est étalonnée jusqu'à
     durer au moins `task.throttle.min_resolution_multiple` fois la résolution (défaut 100), sans dépasser
     le plafond déclaré de `task.throttle.probe_iterations` (la borne haute du réglage). Une horloge à
     100 ns (Windows) donne une boucle d'au moins 10 µs, une horloge à quelques dizaines de nanosecondes une
     boucle plus courte ; là où même le plafond ne suffit pas (le navigateur), la sonde est bloquée, et
     c'est dit. **La boucle s'arrête d'elle-même** dès que sa durée dépasse `task.throttle.slowdown_factor`
     fois la référence : sous bridage, une sonde ne coûte pas plus que ce seuil.
   - **Sa référence, son propre étalonnage** : la **meilleure durée vue** de la boucle depuis le
     démarrage, qui **ne remonte jamais** ; un passage lu comme nul ne devient
     jamais la référence. Elle n'a rien à voir avec l'étalonnage de la rotation (point 5), qui mesure un
     aller et retour de réveil.
   - **Où et quand elle tourne** (L2) : sur **un worker de frame au repos, juste avant qu'il ne dorme, hors
     de tout lot**, au plus une fois par `task.topology.reread_interval_ms`. Elle ne tourne **jamais chez
     le conducteur**, dont le cycle reste borné à 2 µs (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5, §3.8 ; §3.8 de ce design :
     rien de long chez lui), ne réveille jamais personne, et **ne tourne jamais dans une frame**.
   - **« En vol », défini** : un graphe de frame a une exécution ouverte (un pas, une image ou un lot de
     service lancé et pas encore fini, quel que soit le nombre d'étapes en recouvrement, D3), ou le worker
     tient un lot. La sonde n'a lieu que si rien n'est en vol, **sans exception**. **Si aucun moment hors
     exécution ne vient** (une charge continue), la sonde ne tourne pas : l'âge de la dernière sonde dépasse
     `task.throttle.max_probe_age_ms`, et **le fait `cpu.throttled` devient absent** — l'issue visible,
     dite par `task.topology.get` avec l'âge de la dernière sonde ; il redevient présent à la sonde
     suivante. `max_probe_age_ms` = 0 est **refusé** (hors des bornes) : un fait qui ne vieillirait jamais
     cacherait une sonde arrêtée.
   - **Hystérésis** : `cpu.throttled` passe à vrai après `task.throttle.confirmations` sondes **de suite**
     plus lentes que `task.throttle.slowdown_factor` fois la référence, et repasse à faux après autant de
     sondes de suite plus rapides que `task.throttle.release_factor` fois la référence (un seuil de
     retour distinct, plus bas). **Combinaison invalide** (REG-6) : `release_factor` ≥ `slowdown_factor`,
     refusée par la fonction `check` de l'ensemble `task.throttle.*` (`setting.invalid_combination`, qui
     nomme les deux réglages).
   - **Le facteur est strictement au-dessus du rapport entre niveaux** (DEC-105), par une marge déclarée,
     `task.throttle.factor_margin` (défaut 0,25) : facteur = rapport × (1 + marge). Un thread sain qui
     tombe sur le cœur le plus lent de la machine tourne au rapport entre niveaux, jamais au-delà : la
     sonde ne le prend donc pas pour un bridage, même sans hystérésis ; la marge couvre ce qui ralentit un
     cœur sain sans le brider (une fréquence baissée par l'énergie ou la chaleur, de l'ordre de
     20 % au plus : 1 ÷ 0,8 = 1,25). Le rapport se lit dans `cpu.levels` : sur une machine à plusieurs
     niveaux de **capacité donnée** (Linux, Windows), celui du plus rapide au plus lent ; sur une machine
     **d'un seul niveau**, 1, d'où un facteur de 1,25 ; sur des niveaux **sans capacité donnée** (macOS, iOS,
     iPadOS), le rapport n'est pas donné : il est **mesuré au démarrage** (amendement du 2026-11-19,
     ci-dessous), d'où un facteur de rapport × 1,25 ; les bridages légers se voient par le second
     indice (ci-dessous).
   - **Le rapport, mesuré là où le système ne le donne pas** (amendement du 2026-11-19 ; DEC-142,
     DEC-105 point 1, DEC-148 point 2). Le défaut fixe de 4 (`task.throttle.assumed_level_ratio`) était le
     rapport d'un seul M2 Max (4,03 entre ses cœurs performance et efficacité, noyau de débit de la
     partie A) : il aurait valu pour tout macOS et tout iOS, quelle que soit la puce, et il était pris
     d'un autre noyau que la boucle de la sonde. **Il est retiré, sans repli numérique** (décision de
     l'agent qui conduit le chantier, 2026-11-19). La règle : `task.throttle.level_ratio` = `auto` lit
     le fait **`cpu.level_ratio`**, mesuré par la **méthode saturée** du banc (partie A, troisième
     méthode), **avec la boucle de la sonde elle-même** : les workers des deux familles et le thread
     qui démarre (au plus un participant par cœur physique permis, ou par processeur logique quand la
     topologie ne distingue pas les deux : ci-dessous, « Les fils matériels ») font tourner la boucle
     témoin pendant `task.throttle.level_calibration_ms`, chacun dans une place réservée avant le
     départ, hors de toute frame : `max(level_least_durations, ⌈level_calibration_ms ÷ d⌉ + 1)` durées,
     où `d` est la meilleure durée de la boucle vue à son étalonnage (la règle de §9 ; aucune durée
     n'est perdue faute de place, le minimum tient toujours, et `task.topology.get` dit la taille) ; **les boucles interrompues sont retirées d'abord**, comme
     le fait le banc (`prep-ordonnanceur`, sa sonde de vitesse) : seules restent les durées au-dessous de
     `task.throttle.level_interrupt_factor` (défaut 2) fois **la plus grande des médianes des
     participants qui ont gardé au moins `task.throttle.level_least_durations` durées** (défaut 64).
     Cette limite est la médiane du niveau le plus lent sur lequel l'un d'eux a surtout tourné : un
     niveau lent garde ainsi toutes ses durées, si lent soit-il, même visité par un fil que le système
     déplace d'un cœur rapide vers un cœur lent ; une interruption (des millisecondes contre quelques
     microsecondes de boucle) reste bien au-delà ; un participant qui perd son cœur juste après le
     départ et ne rend qu'une ou deux longues durées ne fixe pas la limite des autres. Le nombre de
     boucles retirées est gardé et dit par `task.topology.get`. Sans ce retrait, une traîne de boucles
     interrompues (une machine chargée, ou douze participants sur quatre cœurs lents sous un plafond
     de classe) capterait la coupure. **Aucun participant au minimum** : pas de limite, donc pas de
     rapport, le fait est absent (raison `no_participant_at_least_durations`). Puis les durées
     restantes sont coupées en groupes (la coupure qui laisse le moins de dispersion dans chacun, sur
     le logarithme ; deux groupes, ou autant que de niveaux lus, ci-dessous) ; le rapport est celui des
     médianes du groupe le plus lent et du groupe le plus rapide. Le fait est **absent** si ces deux
     groupes ne se séparent pas au-delà du bruit
     (règle commune, `bench/shared/src/noise.rs`, sur les médianes et leurs écarts interquartiles), si
     les participants ne couvrent pas tous les cœurs permis (un participant par cœur, ci-dessous), si
     aucun participant n'a gardé le minimum de durées, si la mesure a été coupée
     (ci-dessous), ou si la sonde est éteinte (alors rien n'est mesuré, DEC-101). **Fait absent : la
     sonde est bloquée et le dit**, comme quand l'horloge est trop grossière : `cpu.throttled` est
     absent, et `task.topology.get` donne la raison `level_ratio_unmeasured`. L'auteur qui connaît la
     puce de sa cible peut poser `task.throttle.level_ratio` lui-même, par le fichier de réglages de sa
     plateforme : la sonde le prend alors, et `task.topology.get` dit que le rapport vient du projet.
     **Quand il se mesure, et jamais avec quoi.** Au démarrage, pendant que les modules se déclarent,
     hors de toute frame : **d'abord** l'étalonnage de la rotation (§3.9, deux workers qui se
     réveillent l'un l'autre), **puis** cette mesure ; l'un après l'autre, **jamais ensemble** (la
     mesure saturée occupe tous les cœurs et fausserait l'aller et retour). Un démarrage demandé depuis une
     tâche ou sur un worker n'attend pas (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 17) : il demande la mesure, qu'un worker de
     frame lance au repos, rien n'étant en vol et l'étalonnage fini, comme une remesure. Après une relecture de la
     topologie qui change un fait, il se remesure **seulement quand rien n'est en vol** (la porte de
     la sonde, « en vol » défini ci-dessus), et la mesure **s'arrête dès qu'un lot est posé** :
     chaque participant regarde les masques des bandes de frame entre deux tours de la boucle
     témoin (une lecture), si bien qu'un lot ne part jamais plus tard que d'un tour de boucle ; le fait
     n'est alors pas changé, et la mesure n'est retentée qu'à l'intervalle de relecture suivant. En jeu,
     où les lots se suivent à quelques millisecondes, elle n'aboutit donc pas : elle aboutit **au
     chargement suivant** (un écran de chargement ou un repos, où rien n'est en vol pendant plus que
     `level_calibration_ms`). Jamais une mesure de tous les cœurs ne retarde un pas : à 20 ms, elle
     figerait le jeu environ 2,4 pas à 120 pas par seconde. D'ici là, l'ancien fait reste, et
     `task.topology.get` le dit à remesurer.
     Pourquoi pas un nombre fixe : aucun nombre ne vaut pour toutes les puces d'Apple (rapports
     différents d'une génération et d'une gamme à l'autre), et le rapport dépend du noyau mesuré — les
     essais à blanc du banc du 2026-11-19 (`prep-ordonnanceur`, indicatifs, machine
     chargée, non publiés comme mesures) donnent **de 1,31 à 1,36** pour la boucle entière de la sonde
     (cinq mesures de 20 ms à 1,3645 et une mesure de 10 s à 1,3645 sur `87aeea1` ; cinq de 1,3058 à
     1,3110 sur `e06ab69`), contre 4,11 pour le noyau `chain` de la partie A dans un essai antérieur
     (4,03 pour le noyau de débit de la mesure publiée). Coût : au plus `level_calibration_ms`
     de calcul sur tous les cœurs, au démarrage et, rarement, au repos ou à un chargement ; rien dans
     une frame. Le fait arrive au registre comme `cpu.throttled` (ci-dessous) : `t3dd_tasks` le mesure
     (L1) et en tient la valeur (L2), la façade l'écrit (`core-L7`) ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` doit le déclarer
     parmi les faits. Tests `level_ratio_measured_with_probe_loop`,
     `probe_blocked_when_level_ratio_unmeasured` (L1, sur une horloge et des vitesses d'essai : fait
     absent, `cpu.throttled` absent, raison `level_ratio_unmeasured` ; un rapport posé par le projet
     débloque la sonde) ; `level_calibration_after_spin_calibration_never_together` et
     `level_remeasure_waits_for_nothing_in_flight` (L2, où vivent les workers et l'étalonnage de la
     rotation : une relecture qui change un fait pendant
     qu'une exécution est en vol ne lance aucune mesure ; un lot posé pendant la mesure la coupe, part
     avec au plus un tour de boucle de retard, et le fait reste inchangé).
     **Ce que le banc fait déjà** (`prep-ordonnanceur`, depuis le lot
     `lot/P1-ordonnanceur-rapport-niveaux`, `29bf5cf`, puis `b7f9e29` ; le `PROBE_ASSUMED_LEVEL_RATIO` = 4
     d'avant est retiré, sans repli) : il mesure le rapport par la méthode saturée **avec la boucle de la
     sonde**, sur `PROBE_LEVEL_CALIBRATION_MS` (20 ms, le défaut de `level_calibration_ms`), boucles
     interrompues retirées d'abord (`A_INTERRUPT_FACTOR` = 2, `PROBE_LEVEL_LEAST_DURATIONS` = 64, les
     défauts des deux réglages ci-dessus) ; quand la coupure ne sépare pas, il publie la sonde
     « bloquée » (`level_ratio_unmeasured`), sans verdict de bridage ; il publie le rapport, sa durée et
     sa dispersion sur cinq mesures courtes, comparée par une variante de la règle commune à une mesure
     saturée de 10 s ; il rejoue A5 et le taux de fausses alertes avec ce facteur. Rien n'en est encore
     mesuré au calme : la commande 6 de la série de nuit le fera.

     **À trancher par la mesure (TM-2, §13) : la durée de l'étalonnage.** *Défaut pris en attendant* :
     `task.throttle.level_calibration_ms` = 20 (les essais à blanc donnent le même rapport à 20 ms et à
     10 s, « sous la résolution de l'horloge »). *Banc* : commande 6 (`calm`), partie Aprobe, cinq mesures
     de 20 ms contre une de 10 s. *Règle* : DEC-103, DEC-130 ; seul un écart « apart » au-delà du bruit
     change le défaut ; dans le bruit ou sous la résolution de l'horloge, 20 ms reste.

     **Ce que le design fait dans les cas que la coupure en deux ne couvre pas** (points ouverts de la
     fiche du banc, « Ouverts, à l'architecte », lus avec DEC-148 : aucun trait de la machine n'est
     supposé) :
     - **Une machine à trois niveaux ou plus.** Couper en deux groupes fusionnerait deux niveaux : le
       groupe lent mêlerait le niveau moyen et le plus lent, sa médiane tomberait entre les deux, le
       rapport serait sous-estimé et un thread sain sur le cœur le plus lent pourrait passer le facteur
       (fausse alerte). Conduite : le nombre de niveaux est lu (`cpu.levels` ; sous macOS et iOS, le
       nombre de niveaux de performance que donne le système, sans leur capacité) ; les durées sont
       coupées en **autant de groupes que de niveaux lus**, par le même critère (la dispersion la plus
       faible sur le logarithme, soit un partage optimal en k groupes sur une seule dimension, calculé
       exactement par programmation dynamique en O(k · n) après le tri : Grønlund et al., « Fast Exact
       k-Means, k-Medians and Bregman Divergence Clustering in 1D », 2017, arXiv:1701.07204 ; Wang et
       Song, « Ckmeans.1d.dp », The R Journal 3(2), 2011) ; le rapport est celui des médianes du groupe
       le plus lent et du plus rapide ; il compte si **ces deux** groupes se séparent au-delà du bruit
       (deux niveaux voisins presque égaux n'empêchent pas la mesure). Niveaux non lus : deux groupes,
       comme aujourd'hui. Conçu, non mesuré : aucune machine de mesure n'a trois niveaux ; test
       `level_ratio_cut_in_as_many_groups_as_levels` (L1, durées d'essai à trois niveaux).
     - **Les fils matériels (hyperthreading) sur une machine hybride.** Deux participants sur les deux
       fils d'un même cœur se ralentissent l'un l'autre et formeraient un groupe qui n'est pas un niveau.
       Conduite : **un participant par cœur physique permis**, non par processeur logique, quand la
       topologie distingue les deux (`cpu.levels` porte, par niveau, cœurs et fils matériels, §3.3) ; la
       condition de couverture porte alors sur les cœurs ; un système qui place les fils en tenant compte
       des fils matériels (Linux, Windows) les répartit d'abord sur des cœurs distincts. Si la topologie ne
       distingue pas cœurs et fils, un participant par processeur logique, comme aujourd'hui, et
       `task.topology.get` le dit (`level_ratio_hardware_threads_not_told`). En pratique la mesure ne
       tourne que là où le système ne donne pas la capacité des niveaux (macOS, iOS, iPadOS), dont les
       puces hybrides d'aujourd'hui n'ont pas de fils matériels ; la règle est écrite pour celles qui en
       auraient. Conçu, non mesuré ; test `level_ratio_one_participant_per_core` (L1, topologie injectée
       à fils matériels).
     - **La fréquence quand tous les cœurs tournent.** La mesure saturée lit chaque niveau à la fréquence
       qu'il tient quand tous les cœurs sont chargés, plus basse pour le niveau rapide qu'avec un seul
       thread ; or la référence de la sonde est la meilleure durée vue, prise seule. Le rapport est donc
       **sous-estimé**, d'environ 5 % sur la machine de mesure (estimation de l'agent qui conduit le
       chantier, 2026-11-19, d'après les essais du banc ; non mesurée). Conduite : la marge
       `task.throttle.factor_margin` (0,25) l'absorbe ici (1,25 ÷ 1,05 ≈ 1,19 : le facteur reste
       strictement au-dessus du rapport d'un thread seul) ; une machine dont le niveau rapide perd bien
       plus en charge le verrait par des fausses alertes au repos, publiées par la sonde
       (`task.topology.get`, nombre de sondes au-dessus du facteur) ; l'auteur relève alors la marge. Une
       mesure non saturée, niveau par niveau, demanderait d'épingler un thread sur un cœur, ce que macOS
       ne permet pas. **À trancher par la mesure (TM-3, §13)** : *défaut* `factor_margin` =
       0,25 ; *banc* : commande 6, partie Aprobe (fausses alertes sans charge et avec charge sur tous les
       processeurs logiques), puis la commande 8 (E2 sur secteur, un ralentissement qui n'est pas un
       bridage) ; *règle, qui ne peut que monter* : 0,25 reste si ces phases sans bridage ne donnent
       aucune suite de `confirmations` sondes au-dessus du facteur (un taux de fausses alertes nul, pas
       une comparaison de vitesse) ; sinon, la plus petite marge au-dessus de 0,25 qui rend ce taux nul.
       Elle ne descend pas : la mesure ne vaut que pour la machine de mesure (DEC-148), et une marge plus
       basse donnerait des fausses alertes là où un cœur sain ralentit plus.
   - **`-b` posé après le départ : non détecté de façon sûre, conduite écrite** (essais à blanc du banc,
     `prep-ordonnanceur`, 2026-11-19, machine chargée, non publiés comme mesures). Avec
     le rapport de la boucle elle-même (1,31 à 1,36, donc un facteur de 1,63 à 1,71), la sonde tourne
     sous `-b` à environ 1,65 fois sa référence au p50 ; 43 à 50 % des sondes passent le facteur, et 7 à
     18 % des suites de trois possibles se finissent, à l'écart joué par le banc (2 ms, non celui du
     design, 2 000 ms : ce taux en suite ne vaut que pour cet écart). Un processus confiné aux cœurs
     lents ressemble à un thread sain tombé sur un cœur lent : la vitesse d'une sonde seule ne le
     distingue pas sûrement. **Ce que fait le moteur dans ce cas** : la sonde applique sa règle sans
     chemin particulier ; `cpu.throttled` peut rester faux, ou passer à vrai tard (une suite de
     `confirmations` sondes au-dessus du facteur), et une fois vrai il y reste tant que trois sondes de
     suite ne repassent pas sous le seuil de retour (environ 1,33 ici, à mi-chemin entre 1 et le
     facteur, à peu près la vitesse d'un cœur lent sain) ;
     `task.topology.get` dit la limite (`confined_to_slow_cores_not_told_apart`). En P1, le moteur ne
     réduit pas ses workers sur ce fait (ci-dessous) : un fait faux ne change ni l'image ni le pas, il
     dit seulement mal l'état. **Un troisième indice, écrit et coupé par défaut** (DEC-142 : écrit,
     pas absent) : `task.throttle.confined_probes` (entier, défaut 0 = coupé) ; posé à N > 0,
     `cpu.throttled` passe à vrai quand **les N dernières sondes** sont toutes plus lentes que
     `release_factor` fois la référence, c'est-à-dire qu'aucune n'est revenue à la vitesse du niveau
     rapide (un worker sain qui va dormir sur une machine au repos retombe tôt ou tard sur un cœur
     rapide ; un processus confiné jamais) ; une seule sonde rapide le remet à faux. **À trancher par la
     mesure (TM-4, §13)** : *défaut* 0 (coupé, la limite écrite ci-dessus) ; *banc* : commandes 6 et 7
     (Aprobe sans bridage, sans et avec charge ; A5 sous `-c utility` et sous `-b`), le banc publiant
     par phase la plus longue suite de sondes au-dessus du seuil de retour (complément de fiche) ;
     *règle* : le plus petit N qui ne donne aucune fausse alerte dans les phases sans bridage et qui
     voit `-b` ; aucun N ne le fait : 0 reste et la limite aussi. Sur une **très grosse machine** (beaucoup de cœurs, plusieurs domaines de
     cache), la règle ne change pas : la boucle n'a pas de mémoire, elle ne mesure que la vitesse du cœur
     qui la fait. **La remesure de A5 fait jouer la sonde elle-même** et publie son taux de fausses alertes
     (`005-table-des-lots.md` §1.8).
   - **Bridé dès le lancement : une limite écrite.** La référence étant prise bridée, la vitesse seule ne
     voit rien. Le **second indice** est la classe relue du **thread principal** au démarrage (« utility »
     sous `-c utility`) : elle fait passer `cpu.throttled` à vrai d'emblée.
   - **Bridage léger posé après le lancement** : la classe du thread principal **se relit à chaque sonde,
     sur le thread principal lui-même** (une relecture coûte 0,035 µs au p50 et 0,036 µs au p99, partie E,
     machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`). La sonde poste cette relecture dans la boîte de réception du thread principal (un
     thread attaché, §3.11) ; il la fait **à son point de service**, celui de la façade ou de l'hôte, au
     rythme de la sonde, **jamais pendant une exécution ouverte**. Là où le thread principal n'a **aucun
     point sûr** (il n'est pas attaché, ou il appartient à une boucle qui n'est pas la nôtre : la page du
     navigateur, la boucle de Trillion3D au chemin 1 de l'export web, une boucle d'interface du système), la
     relecture ne se fait pas : un bridage léger posé après le lancement **n'est pas vu**, c'est une limite,
     écrite dans le tableau ci-dessous et dite par `task.topology.get` (`main_thread_reread: unavailable`).
     Tests `main_thread_class_reread_at_probe_rhythm` (L2) et `no_main_thread_service_point_reported` (L5). Sous `-b`, où le thread
     principal se relit « interactive », un lancement bridé n'est **pas détecté** tant que le plafond ne
     se lève pas : c'est la limite, dite par `task.topology.get`. Test
     `throttled_from_start_seen_by_main_thread_class` (L1).
   - **Éteinte, elle ne coûte rien** (DEC-101) : `task.throttle.probe` (`auto`, `off`) ; `off`, et aussi
     `task.topology.reread_interval_ms` = 0, n'exécute ni la boucle ni la lecture de l'horloge, et le fait
     est absent. Test `throttle_probe_off_costs_nothing` (L2).
   - **Qui fournit le fait, et comment il arrive au registre** : `t3dd_tasks` (`ordonnanceur-L2`), là où sont
     l'hystérésis et les confirmations, tient l'état de la sonde dans une valeur atomique (vrai, faux ou
     absent, avec le rapport et l'âge) ; `t3dd_tasks` ne dépend pas de `t3dd_settings` à ce lot. La façade
     (`core-L7`) inscrit au démarrage un fournisseur de fait qui lit cette valeur au point de service et
     n'écrit le fait `cpu.throttled` dans le registre des réglages que quand il change ; c'est un **fait
     dérivé** au sens de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (il lit les réglages `task.throttle.*`). Les sujets
     `task.throttled` et `task.unthrottled`, le rapport et l'âge dans `task.topology.get` sont à L5. En P1,
     le moteur le dit et ne réduit pas ses workers ; une réaction se décidera sur mesure.
   - **Par plateforme** (DEC-142, DEC-148) :

   | Plateforme | Ce qui bride | Ce qui se lit, par quel chemin | Repli | État |
   |------------|--------------|--------------------------------|-------|------|
   | macOS | plafond de classe du processus (`taskpolicy`, lancement en arrière-plan), mode basse consommation, chaleur | la sonde, avec le rapport entre niveaux mesuré au démarrage (`cpu.level_ratio`, capacité des niveaux non donnée ; non mesuré : sonde bloquée, raison `level_ratio_unmeasured`, sauf rapport posé par le projet) ; la classe du thread principal relue à chaque sonde à son point de service ; `NSProcessInfo` (§3.23 point 5) | la sonde seule | mesuré (A5) ; lancement sous `-b` non détecté (limite) ; `-b` posé après le départ non détecté de façon sûre (limite ; troisième indice `task.throttle.confined_probes` écrit, coupé, TM-4) ; sans point de service sur le thread principal, bridage léger après le lancement non vu (limite) |
   | iOS, iPadOS | chaleur, économiseur d'énergie, application en arrière-plan | `NSProcessInfo.thermalState` et `isLowPowerModeEnabled` ; la sonde, avec le rapport entre niveaux mesuré au démarrage (`cpu.level_ratio`, capacité des niveaux non donnée ; non mesuré : sonde bloquée, raison `level_ratio_unmeasured`, sauf rapport posé par le projet) ; la classe du thread principal relue s'il est attaché, sinon pas (limite : bridage léger après le lancement non vu) | la sonde | conçu, non mesuré |
   | Windows | EcoQoS (bridage d'énergie d'un processus), plafond de taux processeur d'un objet de tâche | la sonde ; ce que le processus a demandé lui-même : **à instruire en P2 selon DEC-083** (une interface sûre cherchée d'abord) ; ce que le système impose seul ne se lit que par la sonde | la sonde | conçu, non mesuré |
   | Linux | quota d'un groupe de contrôle (`cpu.max`), fréquence | le fait `cpu.quota` (§3.3) dit le quota ; **la sonde ne le voit pas** : un quota coupe le processus par périodes (100 ms par défaut), une boucle courte passe entre deux coupures ; la sonde voit la fréquence | `cpu.quota` pour le quota, la sonde pour le reste | conçu, non mesuré |
   | Android | chaleur, économiseur d'énergie | l'état thermique (§3.23 point 5) et le mode d'économie ; la sonde | la sonde | conçu, non mesuré (P7) |
   | Xbox, PlayStation | le kit | le kit | la sonde | non vérifié |
   | navigateur (chemin 2 de l'export web) | la page en arrière-plan, l'économiseur | le thread principal est celui de la page, sans point de service à nous : pas de relecture de classe (limite) ; l'horloge de la page est trop grossière (de quelques à une centaine de microsecondes, selon le navigateur et l'isolation) : la boucle devrait durer plus que son plafond déclaré ; **la sonde y est bloquée, et c'est dit** (`task.topology.get`) | aucune | bloqué, visible |

   - **Coût** : une boucle d'au moins cent fois la résolution de l'horloge et au plus le plafond déclaré,
     arrêtée sous bridage dès le seuil franchi, au plus une fois par intervalle de relecture, sur un
     worker qui allait dormir ; rien chez le conducteur ; rien dans une frame ; rien quand elle est éteinte.
   Tests : `throttle_probe_detects_injected_slowdown`, `throttled_from_start_seen_by_main_thread_class`,
   `probe_length_follows_clock_resolution`, `probe_loop_stops_at_threshold` (L1, sur une horloge et des
   classes d'essai) ; `throttle_probe_never_runs_in_flight`, `stale_probe_makes_fact_absent`,
   `throttle_probe_off_costs_nothing`, `throttle_hysteresis_needs_consecutive_probes` (L2) ;
   `main_thread_class_reread_at_probe_rhythm` (L2) ; `release_not_below_slowdown_refused`, `topology_get_reports_probe_age` et `no_main_thread_service_point_reported` (L5) ;
   `conductor_never_runs_the_probe` (`frame-L2`) ; préparation de la validation (2026-11-19) :
   `level_ratio_drops_interrupted_loops`, `level_ratio_absent_without_participant_at_least_durations`,
   `level_ratio_cut_in_as_many_groups_as_levels`, `level_ratio_one_participant_per_core` (L1, sur des
   durées et des topologies d'essai) ; `confined_probes_off_by_default`,
   `confined_probes_flag_when_no_probe_comes_back_fast` (L2).
4. **Le réveil (Q-S3).** Budget du réveilleur **manqué** : `park`/`unpark` coûte au réveilleur de **6,96 à
   83,8 µs** au p99, pour 5 µs, sans allocation. Budget de latence **manqué** aussi : 660 µs au p99 pour un
   réveil après 50 µs de sommeil, pour 50 µs. **Aucun dossier d'`unsafe` (DEC-083) n'est ouvert avant la
   remesure de la partie B au calme**. **À trancher par la mesure (TM-5, §13 ; l'ancienne question 6)** :
   *défaut pris en attendant* : `park`/`unpark` de la bibliothèque standard (sûr, sans allocation),
   derrière la primitive de sommeil de `t3dd_tasks` (`src/sleep.rs`, L2), seule à la connaître ; *bancs* :
   la remesure de la partie B au calme (commande 6), puis, si le budget reste manqué, `atomic-wait`
   (interface sûre) mesurée contre `park` dans `bench/ordonnanceur` (L6) ; *règle* : les budgets
   absolus de 5 µs (réveilleur, p99) et de 50 µs (latence, p99) ; entre deux primitives sûres, la plus
   rapide au-delà du bruit (DEC-130) ; un dossier d'`unsafe` seulement si aucune primitive sûre ne
   tient le budget (DEC-083, DEC-086), et il revient alors au mainteneur avec la mesure. Le plafond de rotation reste à
   **1/256** de la période : 32,55 µs, contre un p99 de 29,38 µs pour le réveil d'une frame à la suivante
   (après 1 ms de sommeil), soit une marge de 3,2 µs. `task.spin_before_sleep_ratio.service` vaut **0**
   (latence p50 du service au pire 13,1 µs, sous 1 ms). `task.wake_policy` reste **en chaîne**, par le
   repli : 20,5 µs contre 16,3 µs, dans le bruit (15,9 µs).
5. **L'étalonnage de la rotation (B4, Q-S9).** Gardé par le repli du bruit, mais il mesure **1,17 µs** (un
   aller et retour à chaud) là où la partie B mesure **7,5 µs** pour le réveil d'un thread qui vient de
   s'endormir, et **0 %** des démarrages tombent à ± 30 % de B1. **Amendement du banc, fait dans un lot**
   (`ordonnanceur-L6`, partie « étalonnage » de `bench/ordonnanceur`) : l'étalonnage actuel face à un
   étalonnage qui mesure **un réveil après un court sommeil** (50 µs, la référence de B4). **Règle, selon
   DEC-130** : la méthode **la plus proche de B1 au-delà du bruit** l'emporte, quelle que soit l'avance ;
   dans le bruit, l'étalonnage actuel reste (le repli). Seule la borne de **20 ms** de durée de
   l'étalonnage reste un budget absolu. **À trancher par la mesure (TM-6, §13)** : *défaut* l'étalonnage
   actuel (allers et retours à chaud, `task.spin_calibration.*`) ; *bancs* : la remesure de B4 au calme
   (commande 6), puis la partie « étalonnage » de `bench/ordonnanceur` (L6) ; *règle* : ci-dessus. La
   méthode est cachée derrière l'étalonnage de L2 : en changer ne touche que lui.
   **Tranché par la mesure (2026-12-28, demande 193)**, sur les machines de GitHub (`windows-2025-vs2026`, `ubuntu-26.04`, `macos-26-arm64` ;
   vingt démarrages par méthode, alternés ; B1 : 1 000 réveils après 50 µs de sommeil, trois séries) :

   | Système | B1, p50 | à chaud, p10 / p50 / p90 | après 50 µs, p10 / p50 / p90 | cent nœuds légers répartis, à chaud / après 50 µs |
   |---|---|---|---|---|
   | Windows | 15,2 à 24,2 µs | 0,2 / 1,1 / 56,5 µs | 25,2 / 25,3 / 25,5 µs | 218 / 0 tours sur 400 |
   | Linux | 7,8 à 10,1 µs | 24,2 / 25,2 / 26,9 µs | 6,9 / 8,4 / 9,1 µs | 0 / 7 tours sur 400 |
   | macOS | 23,0 à 23,3 µs | 1,9 / 5,9 / 12,8 µs | 3,1 / 5,7 / 16,6 µs | 150 / 199 tours sur 400 |

   L'étalonnage **après un court sommeil** est le plus proche de B1 sous Windows et sous Linux, et dans
   le bruit sous macOS, sur une machine virtuelle chargée ; la machine de mesure de B4, sous macOS, avait
   montré le même défaut à chaud (1,17 µs contre 7,5 µs). Il est donc le défaut partout
   (`task.spin_calibration.rest_us` = 50 ; 0 rend l'aller et retour à chaud). Sous macOS, un démarrage
   sur vingt a lu 934 µs, la plupart de ses réveils étant interrompus : la dispersion se juge donc aussi
   sous la médiane (§3.9). La durée du graphe ne
   change pas : cent nœuds légers, 19,3 µs et 19,3 µs sous Windows, 20,5 µs et 20,5 µs sous Linux ; huit
   nœuds lourds, 178,9 µs et 179,4 µs, puis 180,1 µs et 182,7 µs. L'étalonnage dure plus longtemps,
   hors image et sur ses deux workers : 15,3 ms au lieu de 5,7 ms sous Linux, et la borne de 20 ms le coupe
   sous Windows, où la médiane des réveils déjà mesurés sert. Une machine de GitHub est virtuelle : ces
   temps valent pour elle seulement.
6. **Les files (Q-S5).** **Confirmées, chiffres à l'appui** : la file qui grandit alloue en régime établi
   (C1 : 6,0 et 19,8 allocations par frame à n = 200 et 1 000 ; C2 : 15,9 à 27,7 pour 1 000), donc la file
   fixe et la file globale bornée à nous restent (§3.6, §10). **C3 manque le budget de 20 µs (278,5 µs)** au
   p99,9 à 12 producteurs, avec 20 threads pour 12 processeurs. **Écart à la règle de ce design** (§12,
   ligne C : « moins de producteurs la partagent ») : elle est déclenchée et **pas appliquée**, parce que la
   série mettait plus de threads que de processeurs sous une charge étrangère ; la règle reste
   **candidate**. **La remesure au calme garde la série actuelle et en ajoute une** où producteurs et
   consommateurs ensemble ne dépassent pas le nombre de processeurs ; la règle s'applique si cette
   seconde série manque aussi le budget. **À trancher par la mesure (TM-7, §13)** : *défaut* une file
   globale par bande, partagée par tous les producteurs (§3.6) ; *banc* : la partie C
   remesurée au calme (commande 6), les deux séries ; *règle* : le budget absolu de 20 µs au p99,9 ; si la
   seconde série le manque aussi, moins de producteurs par file. Le partage des files globales vit dans
   `src/queue/**` (L2) : le changer ne touche pas l'API.
7. **La barre des bibliothèques (Q-S6, partie D).** Chiffrée (§10, §12) : **`rayon-core` avec `join`,
   0 allocation, 79,8 % (D1) et 82,4 % (D2) d'efficacité à 8 threads** ; l'allocation de
   `rayon-core` vient de `scope` (200 allocations par frame), pas de `join` ; `chili` alloue de 4,3 à 75,7
   fois par frame et fixe la barre des petites tâches. **Le choix entre une bibliothèque et notre boucle
   attend `bench/ordonnanceur`**, comme prévu (DEC-102). **À trancher par la mesure (TM-8, §13 ;
   l'ancienne question 5)** : *défaut pris en attendant* : **notre boucle**, celle de ce design, codée
   par les lots L2 à L4 ; *banc* : `bench/ordonnanceur` (L6), notre boucle face à la barre de D
   (`rayon-core` `join`, `chili`, et `forte` quand D2nd est mesuré) dans le même harnais ;
   *règle* : DEC-130, la plus rapide au-delà du bruit au p50 et au p99, sans allocation dans la frame ;
   dans le bruit, notre boucle reste. **Ce qui reste derrière l'interface** pour qu'un changement ne
   touche pas le reste : tout ce qui est public dans §4 (`Scheduler`, graphes, `FrameTask`,
   `ExclusiveTask`, `WorkerLocal`, `BlockOutput`, voies, minuteurs, `JobRunner`) ne nomme aucun type
   d'une bibliothèque de tâches (DEC-102) ; seule la boucle des participants (`src/participant/**`,
   `src/queue/**`, `src/sleep.rs`) changerait, et les bandes, les deux familles, l'arène prêtée et le
   sommeil sans verrou qu'une bibliothèque n'a pas restent à nous (§10).
8. **La relecture de la topologie (Q-S7)** : `task.topology.reread_interval_ms` = **2 000 ms**, la
   relecture complète coûtant 2,96 µs au p99.
9. **Le mode basse consommation (E2).** Il ne change pas le nombre de cœurs (12, 8, 4 des deux côtés), mais
   les cœurs performance ralentissent d'environ **16,5 %** (420,2 M contre 503,2 M). L'effet n'est pas
   isolé : E2 tournait sur batterie ; **E2 se remesure sur secteur** (commande 8 de la série de nuit ;
   depuis DEC-223, après la validation, et non plus avant la porte). La relecture garde
   l'état thermique (§3.23, point 5) ; l'hystérésis et le facteur de la sonde (point 3) ne prennent pas ce
   ralentissement pour un bridage. **À trancher par la mesure (TM-9, §13)** : *défaut* : le mode basse
   consommation ne change pas les nombres de workers (les cœurs disponibles ne changent pas) ; la sonde
   ne le prend pas pour un bridage ; *banc* : E2 sur secteur (commande 8) ; *règle* : si les cœurs
   disponibles changent, la règle de §3.3 les suit déjà (fait relu) ; si la sonde y lève des fausses
   alertes, TM-3 relève la marge.
10. **La seconde passe est écrite, pas mesurée** : `forte` (D2nd), C4 et C5 sont dans le
    banc depuis sa seconde passe (`74d5c95`) ; la file à blocs n'a pas de forme publiée et admissible, et
    attend `bench/ordonnanceur`. T-NON-11 reste **ni confirmé ni infirmé**. **À trancher par la mesure
    (TM-10, §13)** : *défaut* : Chase–Lev à plage coupée pour les files locales, file fixe et file globale
    bornée à nous (§3.6) ; *banc* : la seconde passe de `prep-ordonnanceur` (C4, C5, D2nd), de la série
    de nuit ; *règle* : DEC-130 ; dans le bruit sur la charge réelle, Chase–Lev reste.
11. **Le poids (Q-S8, partie F)** : +0,18 s au build à froid (5,86 contre 5,68 s), +50 784 octets : dans
    le bruit, sous les 3 s ; rien à signaler au rapport de P1.

