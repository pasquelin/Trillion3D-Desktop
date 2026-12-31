# core — 13. Écarts, risques, questions ouvertes … Réponses du mainteneur (2026-11-17) : ce qui a changé, et où (partie 1/3)
Index : [core.md](001-core-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs **sans attendre les mesures préparatoires** (DEC-223). Pour
chaque point qui attend une mesure, ce design dit donc le défaut qu'il prend en attendant (l'option
la plus probable d'après ce qu'on sait déjà), le banc qui tranchera et la règle qui choisira : entre
deux options mesurées, la plus rapide au-delà du bruit l'emporte, quelle que soit la taille du gain ;
dans le bruit, le défaut reste et se remesure ; quand chaque option gagne sur un point, on les combine
avant de choisir (DEC-103, DEC-130). Là où c'est possible, le défaut est un réglage déclaré
(DEC-105) : changer d'option sera alors un changement de valeur, pas une réécriture. Le code part sur
ces défauts ; la mesure les corrige par amendement. Aucun défaut ne suppose un trait de la machine de
mesure (DEC-148) : ceux qui dépendent du matériel restent des règles, et un verdict pris sur une
machine ne vaut que pour elle. Le design reste `SOUMIS`.

**Ce qui change dans cette passe**

| Point | Où | Ce qui change |
|-------|----|---------------|
| **Défaut réel** : l'inverse `index_at` (`⌊ns × num / (10⁹ × den)⌋`) ne rendait pas l'image de départ quand la période n'est pas un nombre entier de nanosecondes (l'image 1 à 120 images par seconde, 8 333 333 ns, rendait 0) ; `prep-temps-rationnel` compte de 1 381 020 à 6 912 000 images fausses par jour, de 24000/1001 à 120, par des calculs en entiers valables sur toute machine | §3.13, §4, §12, §14 (L1) | forme corrigée et prouvée : `⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, la dernière image qui commence au plus à `ns` ; `index_at_ns` prend un `Nanos` de 64 bits ; une cadence de période inférieure à la nanoseconde est refusée (`base.rate_period_under_ns`, test `rate_period_under_ns_refused`) ; `rate_instants_exact_over_a_day` vérifie `index_at(instant(k)) = k` et `index_at(instant(k + 1) − 1) = k` sur chaque image d'une journée et au-delà de 64 bits |
| `core-L1` et `core-L3` n'attendent plus les bancs | §14 | ils codent les défauts des points C-M1 à C-M8 ci-dessous ; la mesure ne change que des valeurs ou, pour C-M1, C-M2 et C-M8, quelques lignes derrière une interface inchangée |
| la version 2 de mimalloc devient une valeur | §4, §6.7, §9 | `memory.allocator` prend `mimalloc_v2` (l'option `v2` de la crate `mimalloc`, par une option `mimalloc-v2` de `t3dd_alloc` que la liste générée allume) ; `auto` garde la version 3 |
| les deux voies sûres du retour de la mémoire sont écrites | §4 (`TrimScope`), §6.4, §9 | L3 écrit le coup de pouce derrière `memory.release.on` (défaut `never` : rien n'est forcé, DEC-129) ; la portée `allocator` de `memory.trim` est refusée tant que ce réglage vaut `never` |
| les tampons directs ont un repli par valeur | §6.7, §9 | `memory.block.direct_min_bytes` admet `never` (tout `DirectBuffer` sur un `Vec`) |
| le handle compact lu avec DEC-130 | §6.7, §12 | gagnant partout : ajouté ; gagnant ici et perdant là : au choix par pool |
| texte resté d'avant la passe de cohérence : le vidage des caches décrit comme une tâche de service hors du graphe | §3.9 (lignes `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et `002-boucle-d-image/001-frame-sommaire-et-validation.md`), §6.4, réponse à `163-reglages-sommaire-et-validation.md` 3 | le vidage des caches est le nœud S5 du lot de service ; le vidage du journal, la lecture de la pression et la relecture de la topologie sont des tâches de service à charge fixe, hors du lot ; `install`, `stop`, `settings_changed` au nœud S3. Le reste du design le disait déjà, et `module.install_budget_fraction` est bien une part du budget du lot (§3.7, §5, §9) : vérifié, rien d'autre à aligner |

**À trancher par la mesure** (chaque ligne : le point, le défaut pris en attendant, le banc, la règle)

| N° | Point | Défaut pris en attendant | Réglage ? | Banc qui tranchera | Règle qui choisira |
|:--:|-------|--------------------------|-----------|--------------------|--------------------|
| C-M1 | la voie `den = 1` du temps rationnel (§3.13) | la branche `den = 1` calcule en 64 bits tant que le produit y tient (la formule entière) : une division de 64 bits est une instruction, une de 128 bits un appel de fonction | non : même valeur au bit près (quelques lignes de `Rate`) | `prep-temps-rationnel`, T1, règle 2 | la branche ne part que si la formule unique de 128 bits est plus rapide au-delà du bruit que l'entière à chaque cadence entière ; dans le bruit, elle reste et se remesure (DEC-103) |
| C-M2 | au-delà de 64 bits (§3.13 ; après environ 3,6 jours à 60000/1001) | la formule unique de 128 bits, chemin long compris | non (idem) | `prep-temps-rationnel`, famille `past_64_bits`, **complétée de la forme décomposée** (`k = q × num + r`) : une forme à ajouter au banc | la forme décomposée prend le chemin long, et seulement lui, si elle est plus rapide au-delà du bruit à chaque cadence où elle s'applique ; dans le bruit, la formule unique reste |
| C-M3 | mimalloc 3 ou 2 (Q-A2, question 10, DEC-129) | la version 3 (`memory.allocator = auto`) | oui : `memory.allocator` (`mimalloc_v2`), prise d'effet au build | complément 1 de `prep-memoire`, au calme | règle de combinaison de DEC-129 : moyenne géométrique des douze rapports (temps de la 2 sur temps de la 3, 1 dans le bruit) sous 1, sans rendre la mémoire moins vite (A5) : `auto` donne `mimalloc_v2` hors des téléphones ; à 1, la 3 reste et se remesure ; au-dessus, la 3 reste |
| C-M4 | rendre la mémoire au système (Q-A3 bis, question 11, DEC-129) ; et la lecture « réutilisable » de `Q-6` | rien de forcé : `memory.release.on = never`, `memory.allocator.purge_delay_ms = 1 000` ; « réutilisable » | oui : ces deux réglages (et `memory.release.nudge_bytes`, `nudge_delay_ms`) | complément 2 de `prep-memoire`, joué avec les deux versions de mimalloc si `core-L0` en prend une plus récente (recommandation de la demande, retenue) | la première voie dans l'ordre de la question 11 qui rend au moins 90 % de la mémoire libérée en empreinte à 1,5 s, sans ralentir A3 ni A4 au-delà du bruit : le délai à zéro donne `purge_delay_ms = 0` (posé par ce qui lance le processus, §6.4) ; le coup de pouce donne `memory.release.on = trim` ; aucune : la question 11 revient au mainteneur avec les chiffres. « Réutilisable » se confirme si la hausse de `Reclaimable` couvre au moins 90 % de ce qui quitte l'empreinte |
| C-M5 | la dernière 3.x de mimalloc (DEC-154) | celle que prend `core-L0` (au moins 3.4.1), 3.3.2 sinon, dit | une ligne de version de `core-L0` | complément B1 de `prep-memoire` | écart publié ; une perte au-delà du bruit revient au mainteneur : DEC-154 a pris la version pour ses corrections (nœuds mémoire, blocs de plus de 4 Gio), pas pour sa vitesse (DEC-102) |
| C-M6 | les gros tampons rendus au système (T-CPU-9) | le bloc direct sur `memmap2` au-dessus de max(2 Mio, 128 pages) | oui : `memory.block.direct_min_bytes`, ou `never` | complément B3 de `prep-memoire`, puis `bench/alloc-frame` (L9) | au moins 90 % rendus et un cycle complet (prendre, toucher, rendre) dans le bruit du même tampon pris à mimalloc, ou plus rapide : la taille d'où il gagne devient le défaut ; nulle part : `never` |
| C-M7 | le pré-chauffage (T-CPU-10, DEC-194) | `arenas_and_pools` sur toute plateforme | oui : `memory.prefault` | B2, partie de `bench/alloc-frame` (L9), plateforme par plateforme | `off` seulement sur la plateforme où B2 montre un gain dans le bruit ; allumé ailleurs, y compris là où B2 n'a pas tourné |
| C-M8 | le handle compact de 32 bits (T-CPU-11) | le handle de 64 bits, seul | non : une forme de donnée ; s'il entre, au choix par pool | B6, `bench/pool` (L9) | gagnant au-delà du bruit sans perdre ailleurs : ajouté ; gagnant ici et perdant là : au choix par pool (DEC-130) ; dans le bruit : rien |
| C-M9 | notre pool à plat face à `slotmap` (Q-C1, DEC-129) | notre pool, ses retards de lecture corrigés en reprenant l'idée de `slotmap` (une génération qui dit l'occupation) | non | `bench/pool` (L9) | aucune opération plus lente que `slotmap` au-delà du bruit ; sinon on corrige encore, par amendement s'il le faut ; l'avance au parcours gardée |
| C-M10 | les méthodes réécrites des maths et les enveloppes (DEC-122) | les quatre méthodes réécrites (mesurées plus rapides par `prep-maths`) ; les enveloppes en ligne | non | `bench/maths-enveloppe` (L9) | une méthode réécrite n'est gardée que plus rapide que glam au-delà du bruit, sinon glam ; une enveloppe qui coûte au-delà du bruit est corrigée (forme, attribut) |
| C-M11 | `fearless_simd` face à `wide` (T-CPU-12) | `wide` | non | complément B5 de `prep-maths` | la plus rapide au-delà du bruit, série par série ; un verdict pris sur NEON ne vaut que pour aarch64 : sur x86-64, `wide` reste jusqu'à ce qu'une machine x86-64 le mesure (DEC-148 ; réponse à la question 2 de la demande) |
| C-M12 | le journal : anneau par thread ou file partagée (Q-G1) | l'anneau par thread (`rtrb`) | non | `bench/journal` (L9, avec B4) | la file partagée seulement si elle est plus rapide par écriture au-delà du bruit à la moitié et à la totalité des cœurs de la machine mesurée (8 et 12 sur la machine du moment) ; dans le bruit, l'anneau reste |
| C-M13 | les tailles et les parts par défaut : `memory.arena.initial_bytes` et `memory.pool.default_block_bytes` (4 pages lues), `memory.arena.high_water_window_s` (10 s), `journal.thread_ring_records` (1 024), `journal.history_records` (65 536), `module.install_budget_fraction` (0,25 du lot de service), `memory.release.nudge_bytes` (64 Mio) et `nudge_delay_ms` (le délai de purge plus 100 ms) | les valeurs du §9 (les tailles qui dépendent du matériel restent des règles sur la page lue : seul leur facteur se mesure) | oui, tous | `bench/alloc-frame`, `bench/journal`, `bench/demarrage` (L9) ; complément 2 pour le coup de pouce | facteurs et fenêtres : parmi les valeurs mesurées, celle dont les frames sont plus régulières au-delà du bruit ; dans le bruit, celle qui garde le moins de mémoire ; anneaux : le plus petit sans aucune perte en régime établi sur `p1-simulation` ; historique : au moins 10 s du débit mesuré ; part d'`install` : gardée tant qu'aucun `install` de l'exemple ne la dépasse, un dépassement étant un défaut du module (§3.7) |
| C-M14 | le plafond mémoire par classe d'appareil (`memory.budget.class_cap_bytes`) | les valeurs du §9 | oui | bancs de mémoire de P7 (téléphones) et de P8b (navigateurs) | hors de P1 : relues à ces chantiers |

Se mesurent sans rien choisir (publiés) : C-2 au banc (`bench/alloc-frame`), les allocations des
services, le coût de `math.deterministic` et d'un tirage (`bench/maths-enveloppe`), l'étalonnage de
l'horloge par plateforme et la durée du démarrage (`bench/demarrage` ; 20 ms ne vaut que sur la
machine de mesure du moment), la vitesse de la libération depuis un autre thread (A2, `EX-3`), la
taille de l'annuaire et le poids d'un module. Les temps de build (EX-10, T-BUILD-4) : `008-modules-et-compilation/005-workspace-lot-outillage-p1.md`
§15.

**Ce que les bancs doivent changer** (transmis par l'agent qui conduit ; ce design n'écrit pas dans
`bench/`) : `prep-temps-rationnel` ajoute à sa famille `past_64_bits` la forme décomposée de C-M2, et
son contrôle des images perdues ou doublées prend l'inverse corrigé (aujourd'hui, il compte, comme il
le doit, les fautes de l'ancienne forme).

**Questions au mainteneur : toutes tranchées.** Les seize questions du design sont tranchées (DEC-108 à
DEC-113, DEC-129, DEC-147, DEC-189, DEC-193, DEC-194 ; texte et réponses plus bas) ; tout ce qui se
tranche par la mesure est dans la table ci-dessus. Les deux lectures des architectes qui restaient,
17 et 18, sont tranchées le 2026-11-19 par **DEC-224**, chacune selon la recommandation : **17 (a)**
et **18 (a)**. Leur texte reste ci-dessous pour mémoire ; §3.2 et §11 (alternatives) suivent.

17. **« Ajuster module par module » (DEC-113)** — **tranchée : (a), DEC-224** (un module se garde
    ou se retire par sa marque dans le projet du jeu, pas par une option à chaque préparation), et la marque à trois valeurs qui le sert (`all`,
    `test`, `development`, §3.2). *Pour l'auteur d'un jeu* : c'est la façon de dire qu'un module
    reste dans la sortie « test » mais part de la sortie « production », ou ne vit qu'en
    développement.
    (a) **recommandé** — l'auteur change la **marque d'un module dans son projet**, par une commande
    (`project.module.set`) ou d'un clic dans la fenêtre des modules ; chaque préparation lit les
    marques ; le choix est gardé dans le projet, le même à chaque préparation ;
    (b) une option propre à chaque module, choisie à chaque préparation (`t3dd-dev-<module>`) : un
    choix à refaire à chaque fois, et autant de combinaisons à construire et à tester que de
    modules marqués ;
    (c) les deux.
18. **Un projet créé avant l'arrivée d'un module de la liste par défaut** (la lumière indirecte,
    P10 ; §3.2) — **tranchée : (a), DEC-224** (le moteur signale, l'auteur ajoute lui-même). *Pour l'auteur d'un jeu* : son projet, créé aujourd'hui, ne peut pas encore prendre
    ce module, qui n'existe pas.
    (a) **recommandé** — à l'arrivée du module, le moteur le signale (« pris par défaut dans un
    nouveau projet, absent de celui-ci ») et l'auteur l'ajoute d'une commande ou d'un clic : son
    projet ne change jamais sans lui ;
    (b) l'outil l'ajoute de lui-même à la mise à jour du moteur : le jeu gagne le module sans rien
    faire, mais pèse plus et coûte plus à la carte graphique sans l'avoir demandé ;
    (c) rien n'est signalé.

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| deux boucles de dépendances et une dépendance vers une couche plus haute : `t3dd_command` ↔ `t3dd_module` et `t3dd_settings` ↔ `t3dd_module` (l'annuaire `KnownModule` était dans `t3dd_module`, qui dépend des deux), `t3dd_settings` → `t3dd_engine` (`HostKind` était dans la façade) ; `HostSet` n'était défini nulle part | §3.1, §3.6, §3.8, §4, §14 (L1, L6) | `HostKind`, `HostProfile`, `HostSet` et `KnownModule` sont des formes de donnée sans comportement de `t3dd_base`, comme `ModuleName` et `PlayerId` ; `HostSet` est défini (un bit par hôte) ; `t3dd_command` et `t3dd_settings` ne nomment plus ni `t3dd_module` ni la façade ; `core-L1` les écrit |
| un objet, deux noms | §3.6, §4, §6.1 | l'annuaire n'a qu'un nom, `&'static [KnownModule]` (`ModuleDirectory` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` retiré) ; `ModuleDeclarations::settings` prend `SettingSetDecl`, le nom de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; l'envoi d'une commande par un système est `DeferredWriter::send` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, plus `CommandSender` |
| hôtes du module `scene` sans `server` (DEC-136) | §3.2 | `editor`, `tool`, `game`, `server`, comme `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.2 |
| `t3dd_settings_macros` absente de la table du socle | §3.2 | ajoutée (`163-reglages-sommaire-et-validation.md` §3.2) |
| `setting.fact.get` citée, jamais déclarée | §12 | `setting.fact.list`, que `163-reglages-sommaire-et-validation.md` §9 déclare |
| domaine `settings` au pluriel dans trois noms de réglage | §3.7, §9, §12 | `setting.facts_override`, `setting.freeze_warn_ms` (domaine au singulier, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3, qui ajoute aussi `base`, `math` et `ecs` aux domaines du socle) |
| `module.install_budget_fraction` écrit « 0,25 du pas visé », 2,1 ms à 120 pas par seconde, soit le lot de service entier (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6, amendement `fbc4886`) | §3.7, §4, §5, §9 | 0,25 **du budget du lot de service** : 1/16 du pas avec les deux défauts, 0,52 ms à 120 pas par seconde ; bornes 0,01 à 1, unité une part du lot ; S4 et S5 ont le reste du lot |
| vidage du journal et relecture de la topologie écrits dans le lot de service | §3.5, §3.7, §5 | tâches à charge fixe de la bande `Service`, hors du lot, sans monde (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.12) ; le lot part en bande `Frame` ; le vidage des caches reste le nœud S5 du lot |
| fait `cpu.level_ratio` sans fournisseur écrit (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3) | §14 (L7) | la façade l'écrit au registre, comme `cpu.throttled` |
| `module.install_budget_fraction` lu avec un lot de « 0,25 du pas » ; `frame.service.budget_fraction` est un entier diviseur (défaut 4) ; le partage du reste du lot | §3.7, §9 | « 1/`frame.service.budget_fraction` du pas » ; S4 a `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot, S5 a le reste (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) |
| ancienne forme de S5 (`World::trim` dans les nœuds parallèles) | §3.7, §5, §6.4 | `trim_nodes(world)` en parallèle, un nœud par magasin, puis, dans le nœud exclusif, `World::trim` et le vidage des modules (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §4, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) |
| « machine de référence » dans la raison d'`engine.module_prepare_warn_ms` | §9 | « machine de mesure du moment », comme au §2 (Q-7) |
| annuaire estimé sur 60 modules | §3.6, §14 (L7) | environ 70 (les tables du §3.2) : de l'ordre de 3,5 Kio ; le test `directory_bytes_reported` de L7 tranche |
| « machine de référence » pour le seuil de démarrage | §2 (Q-7) | « machine de mesure du moment » (DEC-148, point 3), et ce que devient le seuil sur une autre machine de mesure |
| la ligne `t3dd_base` de `tools/crates.tsv` dit « errors and the log » ; le journal est dans `t3dd_journal` | §14 (L0) | `core-L0` corrige la description et régénère `docs/regles/16-decoupage-en-crates.md` (fichier produit par `tools/gen-carte-crates.sh`, qui ne se modifie pas à la main) |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où

Elle reprend les décisions sur l'audio, l'interface en jeu, les grands mondes, les effets
visuels et le code de jeu (DEC-185 à DEC-206), et sur l'éditeur (DEC-207 à DEC-210 ; lignes T-AUD, T-UI, T-MON, T-EFX, T-JEU). P1 prévoit, il
ne code pas les chantiers suivants. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-MON-1, T-MON-2 : une seule réduction vers le repère de la caméra, matrices en double | §3.16 point 1, §4, §8 ; L2 | `WorldAffine`, `camera_relative` dans `t3dd_math` | `camera_relative_error_bounded` |
| T-MON-7, T-EFX-25, T-ECS-6 : un seul générateur, à compteur, au socle | §3.16 point 2, §4, §8, §12 ; L2, LT7 | `t3dd_math::draw` (Philox 4×32-10) ; l'ECS, les effets et la génération s'en servent ; aucun `rand` pour la génération | `counter_random_matches_fixture` (valeurs publiées), `counter_draw_order_independent`, étape `xarch-identity` |
| DEC-192, DEC-202, DEC-205, T-EFX-27 : modules de l'interface, des effets, du monde, du code de jeu | §3.2, §3.16 point 3 | noms réservés et place dans le jeu par défaut ; domaines `ui`, `effects`, `input`, `water`, `traffic`, `editor` dans la liste alignée, `world` au socle avec ses sous-domaines cédés ; effets jamais sur l'hôte `server` | contrôle des hôtes |
| T-AUD-2 : file un-à-un dans les deux sens | §3.16 point 4 ; L4 | rien de neuf : `SpscRing` ; la règle « le fil audio ne détruit rien » | `spsc_round_trip_returns_ownership` |
| DEC-203, T-JEU-3, T-JEU-6 : contrat de module rechargeable | §3.6, §3.16 point 5, §4 ; L6 | clé `reloadable`, `LoadFingerprint`, liste tenue par l'hôte ; crate-frontière du rechargement après le dossier de DEC-086 seulement | `module_restart_leaves_nothing`, `declare_replays_identically`, `load_fingerprint_mismatch_refused_readably` |
| DEC-209, DEC-207 (éditeur) : types de l'extension ; l'éditeur jamais dans un jeu livré | §3.16 point 6, §4 ; L1 | `ExtensionApiVersion`, `ExtensionApiRange`, `ExtensionTrust` ; seule la vue de débogage en lecture seule reste, module `debug`, marque `test` | `extension_types_text_stable` ; contrôle des hôtes |
| DEC-211, DEC-212, DEC-215 : ce que l'export web demande au socle (chemin 1 : le module de jeu ; chemin 2 : le moteur dans le navigateur) | §3.16 point 8, §9 ; L3 (`memory.returns_to_system`, le budget), L7 (`host.caller_may_wait` et `device.class`, publiés par la façade), LT1 (`web-target`) | faits `host.caller_may_wait`, `memory.returns_to_system`, `device.class` ; `memory.budget_bytes`, `memory.budget.class_cap_bytes` ; profil `web-release` ; étape `web-target` ; coût natif nul | `memory_budget_follows_device_class`, `allocator_trim_refused_where_memory_never_shrinks` |
| demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (troisième passe) : cession des sous-domaines de `world` ; noms `input`, `water`, `traffic`, `editor` ; clé de `draw` tirée de `WorldSeed` ; `generated_id` et l'auteur chez eux | §3.2, §3.16 point 2, §4 | rédaction et API alignées | — |
| DEC-204, T-JEU-8, T-BUILD-1 amendé | §3.16 point 7 ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24 ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 | rien dans le socle : ses structures rendent tout par `Drop` | `prep-panne-systeme` |

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où

Elle reporte ce qui a été tranché depuis la soumission : les décisions sur le socle
(`001-core-sommaire-et-validation.md`) et sur l'ordonnanceur (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) :
DEC-151 à DEC-154 et les lignes T-CPU-9 à T-CPU-16 et T-BUILD-4 de
`docs/regles/03-techniques-de-pointe/00-sommaire.md` ; la règle d'or (DEC-142, DEC-148) ; le débogage et le
travail en équipe (DEC-143 à DEC-145) ; les usages
hors jeu (DEC-177, DEC-181 à DEC-184) ; ce que demandent à
P1 les PNJ, la physique, l'animation et les assets. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : cadence rationnelle, instant rationnel, code temporel avec images sautées, horloge murale | §3.3, §3.13, §4 ; lot L1 | `Rate`, `RationalTime`, `Timecode`, `WallTime` dans `t3dd_base`, avec leurs formes textuelles ; `UtcTime` garde l'audit | `rate_instants_exact_over_a_day`, `timecode_drop_frame_roundtrip` et cinq autres (§12) ; `prep-temps-rationnel` |
| DEC-181 : unités de lumière et espace colorimétrique déclarables | §3.3, §3.13, §4 ; L1 | `ColorSpace`, `PhotometricUnit`, des étiquettes ; la réflexion les porte (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | `color_space_and_units_text_stable` |
| DEC-181 : fil « périphérique » ; « sans fenêtre » n'est pas « sans carte graphique » | §3.8, §3.13 | la règle et la place (`t3dd_tasks`, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.23) | test de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`peripheral_thread_declared_and_listed`) |
| DEC-153 : allocateur du système sur téléphone et tablette | §3.14, §6.7, §9 ; L3, L8 | `memory.allocator`, ligne générée par cible, marque de construction | `allocator_line_follows_target` ; compilation du socle pour iOS et Android en CI |
| DEC-154 : mimalloc à la dernière 3.x | §6.7, §10 ; L0 | version prise par L0, écart publié | B1 |
| T-CPU-9 (MUST) : gros blocs rendus au système, sans `unsafe` | §6.7, §4, §10 ; L3 | `DirectBuffer<T: Pod>` sur `memmap2` ; limite écrite pour les pools | B3 |
| T-CPU-10 : pré-chauffage | §6.7, §9 ; L3 | `memory.prefault`, par le thread qui s'en sert | B2 (`bench/alloc-frame`) |
| T-CPU-7 amendé : grandes pages en réglage éteint | §6.3, §6.7, §9 ; L3 | `memory.huge_pages`, chemins par système, refus dit | `huge_page_advice_reported` (CI Linux) |
| T-CPU-11 : handle compact | §3.3, §6.7 | réservé, sans code ; le banc décide | B6 (`bench/pool`) |
| T-CPU-12 : `fearless_simd` | §3.14, §10 | au banc des maths seulement | B5 |
| T-CPU-13 (MUST) : `deterministic` fige les chemins | §3.12, §8 ; L2 | largeur des lots figée, `mul_add` des séries interdit, aucune bascule de fusion | `deterministic_has_no_mul_add`, `deterministic_values_match_fixture` (CI aarch64 et x86-64) |
| T-CPU-14 : latences du journal par centile | §3.5, §12 ; L9 | méthode de mesure de `bench/journal` | B4 |
| T-CPU-15 : troisième puits de profilage | §3.14, §8 ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17 | réservé ; branché en P2 | test du puits éteint (LT1) |
| T-CPU-16 : ce que la machine de mesure ne teste pas | §6.7, §12 ; L3 | tests de CI sur pages de 4, 16 et 64 Kio, grandes pages | `rules_hold_on_4_16_64_kib_pages`, `huge_page_advice_reported` |
| T-BUILD-4 : temps de build | §3.14, §8 ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.10 | `wild` documenté sous Linux, frontal parallèle et Cranelift remesurés, unification des options lue | B7 |
| DEC-142, DEC-148 : tous les chemins écrits ; rien supposé de la machine | §3.2 (module bloqué), §3.6 (`needs`), §3.14 (table des chemins), §9 ; L6 | état `Blocked` d'un module, avec sa raison ; table capacité, chemin par plateforme, repli, état | `blocked_module_says_why` ; tests de CI |
| DEC-144 : domaines `debug`, `inspect`, `trace`, `replay` ; « le débogage ne change jamais la simulation » ; console et outils de débogage en modules marqués `test` ; dessin de débogage | §3.2, §3.5, §3.8, §3.15 ; L5 | appartenance des domaines, sujet du journal, place de `t3dd_debug_draw` | `journal_subject_roundtrip` ; `debug_tools_change_nothing` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| DEC-145 : `project.create` prépare git, LFS, le pilote de fusion ; `project.vcs.generate` ; réglages partagés et locaux | §3.6, §3.15, §4, §9 ; L8 | `.gitignore`, `.gitattributes`, configuration locale, fournisseur de versions ; le fichier local des réglages ignoré (sa séparation : `163-reglages-sommaire-et-validation.md` §3.11) | `project_create_prepares_git` et trois autres |
| DEC-145, T-IO-3 (MUST) : identité d'asset indépendante du chemin | §3.3, §3.15, §4 ; L1 | `AssetId(u128)` dans `t3dd_base`, réexporté par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; création et rangement avec P4 | `asset_id_text_roundtrip` (L1) ; P4 (collision, index) |
| son : commande datée à l'échantillon ; file sans attente un-à-un au socle | §3.13 ; L1, L4 | `RationalTime` à la cadence de l'appareil, sans type de plus ; `SpscRing` (`rtrb`) déjà offert, `triple_buffer` (MPL-2.0) refusé | `rational_time_compares_across_rates` ; `spsc_ring_never_waits_nor_allocates` |
| assets : le cache de cuisson hors de git | §3.15, §9 (`project.vcs.ignore_patterns`) | dans la liste des fichiers ignorés | `project_create_prepares_git` |
| PNJ, physique, animation, usages hors jeu : leurs modules | §3.2 | `nav` et `npc` pris par défaut ; une table des modules au choix connus, avec leur marque et leur chantier ; noms en anglais | relecture de conformité de leurs designs |
| DEC-189 : noms des modules en anglais ; `tomllib` comme outil de contrôle du TOML 1.0 | §3.2, question 14 close ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17 | correspondance écrite ; A10 de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` close | — |
| DEC-193 : deux types d'heure murale | §3.3, §3.13, question 15 close | rien de plus : la forme écrite est celle qui est retenue | `wall_time_sample_brackets_monotonic` |
| DEC-194 : pré-chauffage allumé par défaut, jugé plateforme par plateforme | §6.7, §9, question 16 close | la règle de B2 vaut par plateforme | B2 |
| DEC-190 : comportements de base des PNJ livrés en module éteint | §3.2 | nom réservé `npc_behaviors` | — |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §14 ne nommait pas la passe LT7 | §14 ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §14 | LT7 décrite dans `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §14, qui la reprend | — |

**Questions de la seconde passe, tranchées par le mainteneur le 2026-11-18** (fermées) :

14. **Les noms des modules réservés** → **DEC-189** : en anglais, comme tout identifiant du code,
    alignés sur les domaines (`npc`, `nav`, `crowd`…) ; la correspondance est écrite au §3.2.
15. **L'horloge murale à côté de l'heure de l'audit** → **DEC-193** : deux types, `WallTime` pour se
    caler sur une horloge extérieure, `UtcTime` pour dater l'audit (§3.3, §3.13).
16. **Le pré-chauffage par défaut** → **DEC-194** : allumé par défaut, jusqu'à ce que B2 dise,
    **plateforme par plateforme**, s'il sert (§6.7).

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md` (« Un seul
serveur, trois tailles »). Le design reste
`SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| compositions | jeu solo, jeu en réseau, serveur dédié : un seul code de jeu, des choix de modules ; un module dit s'il vit sur un serveur (`hosts`) ; contrôle du graphe d'un programme serveur | §3.6 (contrôles), §3.12 (nouvelle) |
| preuve du solo léger | la marque de construction dit l'état des options `rollback`, `paired-tracks`, `replication` ; `project.module.check_presence` le rend | §3.6, §3.12, §12 |
| rôles | `engine.role` : `solo` (défaut), `local_pair`, `host`, `join`, `server`, `scripted_player` — nos noms, qui disent ce que fait la machine, distincts des rôles des pistes ; relation écrite entre hôte, profil de lancement et rôle ; la façade crée les pistes d'un rôle par commande, sans nommer les types d'une option ; refus au démarrage quand l'option, le module ou l'hôte manque (`engine.role_needs_host` pour `server` dans un programme `Game`) ; démarrage de `local_pair` décrit : piste principale créée comme en solo (même graine de rang), puis miroir adjoint avant le pas 0 | §3.12, §4, §9 (réglage, `engine.info`) |
| `math.deterministic` | où il est exigé (rejeu sur une autre architecture, jeu entre pairs, comparaison au bit près entre architectures), où il ne l'est pas (le défaut), ce qu'il garantit et ce qu'il ne garantit pas ; preuve : valeurs figées comparées en CI en x86-64 et aarch64 (`deterministic_values_match_fixture`), wasm32 à P8b | §3.12, §9, §12 |
| socle | `PlayerId` dans `t3dd_base` ; fonction aléatoire à compteur dans les « suites à graine » de `t3dd_math` | §3.12, §4 ; lots L1, L2 |
| module réseau par défaut | `net` pris par défaut, `server` non (DEC-147, question 13 close) ; `project.module.suggest` conseille de retirer un `net` qui ne sert pas | §3.2 (table), §3.12, §13 |
| serveur pilotable | le module `link` nomme l'hôte `server` (PIL-5) | §3.2 (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) |
| état de l'art, techniques, export | une ligne d'état de l'art (compositions d'un même code, rôles d'un même programme) ; `T-NET-1` ; les rôles à l'export | §8 |
| lots | L1, L2, L6, L7, L8, LT1, LT6 complétés ; **une passe nouvelle, LT7** : l'étape de `tools/check.sh` et de la CI qui construit et teste `t3dd_command`, `t3dd_ecs` et `t3dd_frame` avec et sans leurs options, après les lots qui écrivent ces options (elle était à LT1, trop tôt) | §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` |

