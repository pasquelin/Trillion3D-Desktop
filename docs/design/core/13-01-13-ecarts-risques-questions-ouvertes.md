# core — 13. Écarts, risques, questions ouvertes … Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
Index : [core.md](../core.md)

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
| texte resté d'avant la passe de cohérence : le vidage des caches décrit comme une tâche de service hors du graphe | §3.9 (lignes `ordonnanceur.md` et `frame.md`), §6.4, réponse à `reglages.md` 3 | le vidage des caches est le nœud S5 du lot de service ; le vidage du journal, la lecture de la pression et la relecture de la topologie sont des tâches de service à charge fixe, hors du lot ; `install`, `stop`, `settings_changed` au nœud S3. Le reste du design le disait déjà, et `module.install_budget_fraction` est bien une part du budget du lot (§3.7, §5, §9) : vérifié, rien d'autre à aligner |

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
taille de l'annuaire et le poids d'un module. Les temps de build (EX-10, T-BUILD-4) : `workspace.md`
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
| un objet, deux noms | §3.6, §4, §6.1 | l'annuaire n'a qu'un nom, `&'static [KnownModule]` (`ModuleDirectory` de `commandes.md` retiré) ; `ModuleDeclarations::settings` prend `SettingSetDecl`, le nom de `reglages.md` ; l'envoi d'une commande par un système est `DeferredWriter::send` d'`ecs.md`, plus `CommandSender` |
| hôtes du module `scene` sans `server` (DEC-136) | §3.2 | `editor`, `tool`, `game`, `server`, comme `scene.md` §3.2 |
| `t3dd_settings_macros` absente de la table du socle | §3.2 | ajoutée (`reglages.md` §3.2) |
| `setting.fact.get` citée, jamais déclarée | §12 | `setting.fact.list`, que `reglages.md` §9 déclare |
| domaine `settings` au pluriel dans trois noms de réglage | §3.7, §9, §12 | `setting.facts_override`, `setting.freeze_warn_ms` (domaine au singulier, `commandes.md` §9.3, qui ajoute aussi `base`, `math` et `ecs` aux domaines du socle) |
| `module.install_budget_fraction` écrit « 0,25 du pas visé », 2,1 ms à 120 pas par seconde, soit le lot de service entier (`frame.md` §3.6, amendement `fbc4886`) | §3.7, §4, §5, §9 | 0,25 **du budget du lot de service** : 1/16 du pas avec les deux défauts, 0,52 ms à 120 pas par seconde ; bornes 0,01 à 1, unité une part du lot ; S4 et S5 ont le reste du lot |
| vidage du journal et relecture de la topologie écrits dans le lot de service | §3.5, §3.7, §5 | tâches à charge fixe de la bande `Service`, hors du lot, sans monde (`frame.md` §3.8, `ordonnanceur.md` §3.12) ; le lot part en bande `Frame` ; le vidage des caches reste le nœud S5 du lot |
| fait `cpu.level_ratio` sans fournisseur écrit (`ordonnanceur.md` §3.25 point 3) | §14 (L7) | la façade l'écrit au registre, comme `cpu.throttled` |
| `module.install_budget_fraction` lu avec un lot de « 0,25 du pas » ; `frame.service.budget_fraction` est un entier diviseur (défaut 4) ; le partage du reste du lot | §3.7, §9 | « 1/`frame.service.budget_fraction` du pas » ; S4 a `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot, S5 a le reste (`frame.md` §3.6) |
| ancienne forme de S5 (`World::trim` dans les nœuds parallèles) | §3.7, §5, §6.4 | `trim_nodes(world)` en parallèle, un nœud par magasin, puis, dans le nœud exclusif, `World::trim` et le vidage des modules (`ecs.md` §4, `frame.md` §3.8) |
| « machine de référence » dans la raison d'`engine.module_prepare_warn_ms` | §9 | « machine de mesure du moment », comme au §2 (Q-7) |
| annuaire estimé sur 60 modules | §3.6, §14 (L7) | environ 70 (les tables du §3.2) : de l'ordre de 3,5 Kio ; le test `directory_bytes_reported` de L7 tranche |
| « machine de référence » pour le seuil de démarrage | §2 (Q-7) | « machine de mesure du moment » (DEC-148, point 3), et ce que devient le seuil sur une autre machine de mesure |
| la ligne `t3dd_base` de `tools/crates.tsv` dit « errors and the log » ; le journal est dans `t3dd_journal` | §14 (L0) | `core-L0` corrige la description et régénère `docs/architecture/crates.md` (fichier produit par `tools/gen-carte-crates.sh`, qui ne se modifie pas à la main) |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où

Elle reprend les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels et du code de jeu (DEC-185 à DEC-206), et l'étude de l'éditeur (DEC-207 à DEC-210 ; lignes T-AUD, T-UI, T-MON, T-EFX, T-JEU). P1 prévoit, il
ne code pas les chantiers suivants. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-MON-1, T-MON-2 : une seule réduction vers le repère de la caméra, matrices en double | §3.16 point 1, §4, §8 ; L2 | `WorldAffine`, `camera_relative` dans `t3dd_math` | `camera_relative_error_bounded` |
| T-MON-7, T-EFX-25, T-ECS-6 : un seul générateur, à compteur, au socle | §3.16 point 2, §4, §8, §12 ; L2, LT7 | `t3dd_math::draw` (Philox 4×32-10) ; l'ECS, les effets et la génération s'en servent ; aucun `rand` pour la génération | `counter_random_matches_fixture` (valeurs publiées), `counter_draw_order_independent`, étape `xarch-identity` |
| DEC-192, DEC-202, DEC-205, T-EFX-27 : modules de l'interface, des effets, du monde, du code de jeu | §3.2, §3.16 point 3 | noms réservés et place dans le jeu par défaut ; domaines `ui`, `effects`, `input`, `water`, `traffic`, `editor` dans la liste alignée, `world` au socle avec ses sous-domaines cédés ; effets jamais sur l'hôte `server` | contrôle des hôtes |
| T-AUD-2 : file un-à-un dans les deux sens | §3.16 point 4 ; L4 | rien de neuf : `SpscRing` ; la règle « le fil audio ne détruit rien » | `spsc_round_trip_returns_ownership` |
| DEC-203, T-JEU-3, T-JEU-6 : contrat de module rechargeable | §3.6, §3.16 point 5, §4 ; L6 | clé `reloadable`, `LoadFingerprint`, liste tenue par l'hôte ; crate-frontière du rechargement après le dossier de DEC-086 seulement | `module_restart_leaves_nothing`, `declare_replays_identically`, `load_fingerprint_mismatch_refused_readably` |
| DEC-209, DEC-207 (étude de l'éditeur) : types de l'extension ; l'éditeur jamais dans un jeu livré | §3.16 point 6, §4 ; L1 | `ExtensionApiVersion`, `ExtensionApiRange`, `ExtensionTrust` ; seule la vue de débogage en lecture seule reste, module `debug`, marque `test` | `extension_types_text_stable` ; contrôle des hôtes |
| DEC-211, DEC-212, DEC-215 : ce que l'export web demande au socle (chemin 1 : le module de jeu ; chemin 2 : le moteur dans le navigateur) | §3.16 point 8, §9 ; L3 (`memory.returns_to_system`, le budget), L7 (`host.caller_may_wait` et `device.class`, publiés par la façade), LT1 (`web-target`) | faits `host.caller_may_wait`, `memory.returns_to_system`, `device.class` ; `memory.budget_bytes`, `memory.budget.class_cap_bytes` ; profil `web-release` ; étape `web-target` ; coût natif nul | `memory_budget_follows_device_class`, `allocator_trim_refused_where_memory_never_shrinks` |
| demandes d'`ecs.md` et `commandes.md` (troisième passe) : cession des sous-domaines de `world` ; noms `input`, `water`, `traffic`, `editor` ; clé de `draw` tirée de `WorldSeed` ; `generated_id` et l'auteur chez eux | §3.2, §3.16 point 2, §4 | rédaction et API alignées | — |
| DEC-204, T-JEU-8, T-BUILD-1 amendé | §3.16 point 7 ; `ordonnanceur.md` §3.24 ; `workspace.md` §15.18 | rien dans le socle : ses structures rendent tout par `Drop` | `prep-panne-systeme` |

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où

Elle reporte ce qui a été tranché depuis la soumission : les études verrouillées du socle
(`etude-p1-socle-memoire.md`) et de l'ordonnanceur (`etude-p1-ordonnanceur-frame.md`), avec
DEC-151 à DEC-154 et les lignes T-CPU-9 à T-CPU-16 et T-BUILD-4 de
`docs/regles/03-techniques-de-pointe.md` ; la règle d'or (DEC-142, DEC-148) ; le débogage et le
travail en équipe (DEC-143 à DEC-145, études `etude-debug.md` et `etude-equipe.md`) ; les usages
hors jeu (DEC-177, DEC-181 à DEC-184, étude `etude-usages-hors-jeu.md` §9.1) ; ce que demandent à
P1 les études des PNJ, de la physique, de l'animation et des assets. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : cadence rationnelle, instant rationnel, code temporel avec images sautées, horloge murale | §3.3, §3.13, §4 ; lot L1 | `Rate`, `RationalTime`, `Timecode`, `WallTime` dans `t3dd_base`, avec leurs formes textuelles ; `UtcTime` garde l'audit | `rate_instants_exact_over_a_day`, `timecode_drop_frame_roundtrip` et cinq autres (§12) ; `prep-temps-rationnel` |
| DEC-181 : unités de lumière et espace colorimétrique déclarables | §3.3, §3.13, §4 ; L1 | `ColorSpace`, `PhotometricUnit`, des étiquettes ; la réflexion les porte (`ecs.md`) | `color_space_and_units_text_stable` |
| DEC-181 : fil « périphérique » ; « sans fenêtre » n'est pas « sans carte graphique » | §3.8, §3.13 | la règle et la place (`t3dd_tasks`, `ordonnanceur.md` §3.23) | test de `ordonnanceur.md` (`peripheral_thread_declared_and_listed`) |
| DEC-153 : allocateur du système sur téléphone et tablette | §3.14, §6.7, §9 ; L3, L8 | `memory.allocator`, ligne générée par cible, marque de construction | `allocator_line_follows_target` ; compilation du socle pour iOS et Android en CI |
| DEC-154 : mimalloc à la dernière 3.x | §6.7, §10 ; L0 | version prise par L0, écart publié | B1 |
| T-CPU-9 (MUST) : gros blocs rendus au système, sans `unsafe` | §6.7, §4, §10 ; L3 | `DirectBuffer<T: Pod>` sur `memmap2` ; limite écrite pour les pools | B3 |
| T-CPU-10 : pré-chauffage | §6.7, §9 ; L3 | `memory.prefault`, par le thread qui s'en sert | B2 (`bench/alloc-frame`) |
| T-CPU-7 amendé : grandes pages en réglage éteint | §6.3, §6.7, §9 ; L3 | `memory.huge_pages`, chemins par système, refus dit | `huge_page_advice_reported` (CI Linux) |
| T-CPU-11 : handle compact | §3.3, §6.7 | réservé, sans code ; le banc décide | B6 (`bench/pool`) |
| T-CPU-12 : `fearless_simd` | §3.14, §10 | au banc des maths seulement | B5 |
| T-CPU-13 (MUST) : `deterministic` fige les chemins | §3.12, §8 ; L2 | largeur des lots figée, `mul_add` des séries interdit, aucune bascule de fusion | `deterministic_has_no_mul_add`, `deterministic_values_match_fixture` (CI aarch64 et x86-64) |
| T-CPU-14 : latences du journal par centile | §3.5, §12 ; L9 | méthode de mesure de `bench/journal` | B4 |
| T-CPU-15 : troisième puits de profilage | §3.14, §8 ; `workspace.md` §15.17 | réservé ; branché en P2 | test du puits éteint (LT1) |
| T-CPU-16 : ce que la machine de mesure ne teste pas | §6.7, §12 ; L3 | tests de CI sur pages de 4, 16 et 64 Kio, grandes pages | `rules_hold_on_4_16_64_kib_pages`, `huge_page_advice_reported` |
| T-BUILD-4 : temps de build | §3.14, §8 ; `workspace.md` §15.10 | `wild` documenté sous Linux, frontal parallèle et Cranelift remesurés, unification des options lue | B7 |
| DEC-142, DEC-148 : tous les chemins écrits ; rien supposé de la machine | §3.2 (module bloqué), §3.6 (`needs`), §3.14 (table des chemins), §9 ; L6 | état `Blocked` d'un module, avec sa raison ; table capacité, chemin par plateforme, repli, état | `blocked_module_says_why` ; tests de CI |
| DEC-144 : domaines `debug`, `inspect`, `trace`, `replay` ; « le débogage ne change jamais la simulation » ; console et outils de débogage en modules marqués `test` ; dessin de débogage | §3.2, §3.5, §3.8, §3.15 ; L5 | appartenance des domaines, sujet du journal, place de `t3dd_debug_draw` | `journal_subject_roundtrip` ; `debug_tools_change_nothing` (`frame.md`) |
| DEC-145 : `project.create` prépare git, LFS, le pilote de fusion ; `project.vcs.generate` ; réglages partagés et locaux | §3.6, §3.15, §4, §9 ; L8 | `.gitignore`, `.gitattributes`, configuration locale, fournisseur de versions ; le fichier local des réglages ignoré (sa séparation : `reglages.md` §3.11) | `project_create_prepares_git` et trois autres |
| DEC-145, T-IO-3 (MUST) : identité d'asset indépendante du chemin | §3.3, §3.15, §4 ; L1 | `AssetId(u128)` dans `t3dd_base`, réexporté par `ecs.md` ; création et rangement avec P4 | `asset_id_text_roundtrip` (L1) ; P4 (collision, index) |
| étude du son (`etude-audio.md` §4) : commande datée à l'échantillon ; file sans attente un-à-un au socle | §3.13 ; L1, L4 | `RationalTime` à la cadence de l'appareil, sans type de plus ; `SpscRing` (`rtrb`) déjà offert, `triple_buffer` (MPL-2.0) refusé | `rational_time_compares_across_rates` ; `spsc_ring_never_waits_nor_allocates` |
| étude des assets : le cache de cuisson hors de git | §3.15, §9 (`project.vcs.ignore_patterns`) | dans la liste des fichiers ignorés | `project_create_prepares_git` |
| études des PNJ, de la physique, de l'animation, des usages hors jeu : leurs modules | §3.2 | `nav` et `npc` pris par défaut ; une table des modules au choix connus, avec leur marque et leur chantier ; noms en anglais | relecture de conformité de leurs designs |
| DEC-189 : noms des modules en anglais ; `tomllib` comme outil de contrôle du TOML 1.0 | §3.2, question 14 close ; `workspace.md` §15.17 | correspondance écrite ; A10 de `workspace.md` close | — |
| DEC-193 : deux types d'heure murale | §3.3, §3.13, question 15 close | rien de plus : la forme écrite est celle qui est retenue | `wall_time_sample_brackets_monotonic` |
| DEC-194 : pré-chauffage allumé par défaut, jugé plateforme par plateforme | §6.7, §9, question 16 close | la règle de B2 vaut par plateforme | B2 |
| DEC-190 : comportements de base des PNJ livrés en module éteint | §3.2 | nom réservé `npc_behaviors` | — |
| `workspace.md` §14 ne nommait pas la passe LT7 | §14 ; `workspace.md` §14 | LT7 décrite dans `workspace.md` §14, qui la reprend | — |

**Questions de la seconde passe, tranchées par le mainteneur le 2026-11-18** (fermées) :

14. **Les noms des modules des études** → **DEC-189** : en anglais, comme tout identifiant du code,
    alignés sur les domaines (`npc`, `nav`, `crowd`…) ; la correspondance est écrite au §3.2.
15. **L'horloge murale à côté de l'heure de l'audit** → **DEC-193** : deux types, `WallTime` pour se
    caler sur une horloge extérieure, `UtcTime` pour dater l'audit (§3.3, §3.13).
16. **Le pré-chauffage par défaut** → **DEC-194** : allumé par défaut, jusqu'à ce que B2 dise,
    **plateforme par plateforme**, s'il sert (§6.7).

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md` (« Un seul
serveur, trois tailles »), l'étude `docs/references/etude-multijoueur.md`. Le design reste
`SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| compositions | jeu solo, jeu en réseau, serveur dédié : un seul code de jeu, des choix de modules ; un module dit s'il vit sur un serveur (`hosts`) ; contrôle du graphe d'un programme serveur | §3.6 (contrôles), §3.12 (nouvelle) |
| preuve du solo léger | la marque de construction dit l'état des options `rollback`, `paired-tracks`, `replication` ; `project.module.check_presence` le rend | §3.6, §3.12, §12 |
| rôles | `engine.role` : `solo` (défaut), `local_pair`, `host`, `join`, `server`, `scripted_player` — nos noms, qui disent ce que fait la machine, distincts des rôles des pistes ; relation écrite entre hôte, profil de lancement et rôle ; la façade crée les pistes d'un rôle par commande, sans nommer les types d'une option ; refus au démarrage quand l'option, le module ou l'hôte manque (`engine.role_needs_host` pour `server` dans un programme `Game`) ; démarrage de `local_pair` décrit : piste principale créée comme en solo (même graine de rang), puis miroir adjoint avant le pas 0 | §3.12, §4, §9 (réglage, `engine.info`) |
| `math.deterministic` | où il est exigé (rejeu sur une autre architecture, jeu entre pairs, comparaison au bit près entre architectures), où il ne l'est pas (le défaut), ce qu'il garantit et ce qu'il ne garantit pas ; preuve : valeurs figées comparées en CI en x86-64 et aarch64 (`deterministic_values_match_fixture`), wasm32 à P8b | §3.12, §9, §12 |
| socle | `PlayerId` dans `t3dd_base` ; fonction aléatoire à compteur dans les « suites à graine » de `t3dd_math` | §3.12, §4 ; lots L1, L2 |
| module réseau par défaut | `net` pris par défaut, `server` non (DEC-147, question 13 close) ; `project.module.suggest` conseille de retirer un `net` qui ne sert pas | §3.2 (table), §3.12, §13 |
| serveur pilotable | le module `link` nomme l'hôte `server` (PIL-5) | §3.2 (`commandes.md` §3.16) |
| état de l'art, techniques, export | une ligne d'état de l'art (compositions d'un même code, rôles d'un même programme) ; `T-NET-1` ; les rôles à l'export | §8 |
| lots | L1, L2, L6, L7, L8, LT1, LT6 complétés ; **une passe nouvelle, LT7** : l'étape de `tools/check.sh` et de la CI qui construit et teste `t3dd_command`, `t3dd_ecs` et `t3dd_frame` avec et sans leurs options, après les lots qui écrivent ces options (elle était à LT1, trop tôt) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Le mainteneur a répondu aux neuf questions de ce design (DEC-108 à DEC-112) ; d'autres
réponses du même jour touchent aussi ce design (DEC-113, DEC-116 à DEC-118). Chaque réponse
est écrite sous sa question, plus bas. Le design reste soumis : il sera représenté avec les
résultats de ses bancs préparatoires (DEC-107), et ses `[à mesurer]` restent ouverts. *Depuis
DEC-223 (2026-11-19), il est validé sans attendre ses bancs : ses points ouverts ont chacun un
défaut et une règle (« Préparation de la validation », en tête du §13).*

| Réponse | Ce qu'elle change | Sections touchées |
|---------|-------------------|-------------------|
| Q1 → DEC-109, **remplacée par DEC-122** : la bibliothèque de maths de Trillion3D devait être versée dans `t3dd_math` | plus rien (voir la ligne DEC-122) | — |
| Q2 → DEC-108 : conseil suivi, le moteur conseille dans les deux sens | §3.10 n'est plus une proposition | §3.10 |
| Q3 → DEC-110 : une fenêtre de l'éditeur liste les modules, un interrupteur chacun, chaque clic est une commande | exigence pour `editeur.md` ; commandes `project.module.list`, `project.module.describe`, `project.module.set` ajoutées, `cascade` sur `project.module.remove` ; catalogue enrichi pour la fenêtre | §3.6, §9 (table et « Dans l'éditeur »), §14 (L8) |
| Q4 → DEC-108 : les quatre crates acceptées | aucun changement de fond | en-tête, §3.1 |
| Q5 → DEC-111 : aucun temps de compilation promis avant la mesure ; le plus rapide possible | les seuils proposés (socle, sans changement, froid) sont retirés ; le rapport de P1 les proposera | §2 (EX-10), §7 (`BLD-F1`), §11, §12 (EX-10) |
| Q6 → DEC-112 : la liste conseillée, plus la lumière indirecte | la liste par défaut est écrite, lumière indirecte comprise, nommée par une ligne de table jusqu'à P10 | §3.2, §3.10, §9 (`project.module.suggest`), §11 |
| Q7, Q8 → DEC-108 : conseils suivis | lecture de DEC-102 confirmée ; la pression se lit, sans `unsafe` | §3.11, §6.4 |
| Q9 → DEC-108, avec DEC-113 : marque par module, posée par commande ; deux sorties d'un jeu livré, « test » et « production » | conçu ici pour servir DEC-113 : la marque a trois valeurs (`all`, `test`, `development`) et deux options du jeu (`t3dd-development`, `t3dd-test`) ; « ajuster module par module » lu comme un changement de marque dans le projet, lecture des architectes confirmée par le mainteneur (DEC-224, question 17 (a)) ; `link` pris avec la marque `test` (clé `default-only-in`) ; les explications des commandes suivent `t3dd-test` | §3.2, §3.6 (marque de construction, contrôles), §9, §11, §12, §14 (L8, LT) |
| DEC-116 : le monde avance 120 fois par seconde | aucun défaut de ce design n'était à 60 Hz ; ce qui suit le pas est dit | §9 (« La cadence du monde ») |
| DEC-117 : une feature propre à une plateforme le dit | aucune feature de ce design ne l'est ; le contrôle va au lot LT | §3.6 (contrôles), §10, §14 (LT) |
| DEC-118 : Rust 1.100 | L0 refait la résolution et `cargo-deny` avec 1.100 | §10, §12, §14 (L0) |
| demande de `reglages.md` (§3.6) : quatre faits « dossiers de l'utilisateur » | la façade les lit et les fournit avec les faits `os.*` | §3.7 (étape 1), §3.9, §13 (attentes de `reglages.md`) |
| `scene.md` Q1 → DEC-108 : module `scene` au choix, pris par défaut | la réserve tombe | §3.2, §13 (attentes de `scene.md`) |
| Résultats de `prep-maths` (`bench/resultats/P1/prep-maths.json`, commit `0d8b7af`, 2026-11-17 ; au repos au sens du banc, lancé dans le mode de DEC-103) | les `[à mesurer : prep-maths …]` tranchés par les règles de la demande : glam sous la plupart des familles ; Trillion3D plus rapide hors du bruit pour M4-rotate (`f32`, `f64`) et M6, M7, M8 en `f32` (Q-M1) ; lots `wide` pour M6, M7, M8 en `f32` (Q-M3) ; `ultraviolet` écarté (Q-M4) ; M1 `f32` et M9 (Q-M3) et la vitesse de la méthode réécrite de M6 laissés au mainteneur (précisé par DEC-123, ligne suivante) | §3.11 (en tête, 3.11.2, 3.11.3), §10, §12, §14 (L2) |
| DEC-122 (remplace DEC-109) : calcul par calcul, la forme la plus rapide mesurée ; rien n'est versé de la bibliothèque de Trillion3D ; l'égalité avec le web passe à l'export | glam en général, `wide` pour les séries M6, M7, M8 `f32` ; la **méthode** de Trillion3D réécrite sous nos noms pour M4-rotate (`f32`, `f64`), M6, M7, M8 `f32` isolés, chaque avantage vérifié hors du bruit ; plus de « verser », plus de voie exacte (`exact`), plus de test de valeurs de référence du web ; `scalar::acos` et `scalar::trig` (fdlibm) n'entrent pas, slerp et M10 sur glam ; Q-M2 gardée comme information ; exigence à `export-web.md` ; la question de licence de fdlibm tombe (précisé par DEC-123, ligne suivante) | §3.11 (en tête, 3.11.1, 3.11.2, 3.11.3, 3.11.4), §4 (`exact` retiré), §8 (notions de Trillion3D, export web), §10, §11, §12, §13 (exigence à `export-web.md`), §14 (L2) |
| DEC-123 (précise DEC-122) : `wide` partout où il est plus rapide que glam hors du bruit ; la rotation en série par `wide` se mesure | le seuil de 1,5 fois tombe ; séries `wide` pour M1 (`f32`, `f64`), M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9, chacune hors du bruit aux quatre tailles mesurées ; les deux lectures sur M1 `f32` (`Affine3A`) et M9 (« toutes les tailles ») tombent ; la rotation en série par `wide` à mesurer, la plus rapide hors du bruit gagne (mesurée depuis : ligne « Rotation `wide` de DEC-123 mesurée ») | §3.11 (en tête, 3.11.2, 3.11.3, 3.11.4), §10, §12, §14 (L2) |
| Demande du mainteneur (2026-11-17) : le contrôle de conformité au lot d'outillage | LT possède aussi `tools/check-conformite.sh` (hors de sa section « Licences », qui reste au lot de la CI de P0) et reçoit les reports inscrits pour ce contrôle dans `docs/plan/ETAT.md` (lots `P1-conformity-script-fixes` et `P1-conformity-quoted-names`) | §14 (LT) |
| Relecture du banc `prep-memoire` : la règle de Q-A4 ne pouvait pas se calculer sous macOS (avec « réutilisable », le résident ne rend rien) | Q-A4 se lit sur ce qui quitte l'empreinte en restant résident, et sur la part que macOS en tient pour reprenable (`Reclaimable` de `/usr/bin/footprint`, relevé à ajouter au banc) ; seuils : 90 % reprenable, sans objet sous 10 % ; `memory.status` sous macOS compte l'empreinte | §2 (`Q-6`), §12 (Q-A4) ; demande du banc (`docs/plan/P1-bancs-preparatoires/core.md`, Q-A4) |
| Rotation `wide` de DEC-123 mesurée (`bench/resultats/P1/prep-maths-rotation.json`, commit `7cc865a`, Rust 1.100.0, au repos selon le banc) | la rotation en série prend `wide` : `f32x4` (1,82 à 2,03 fois la méthode réécrite, 3,73 à 4,11 fois glam) et `f64x2` (1,32 à 1,36 ; 1,78 à 1,87), hors du bruit aux quatre tailles ; la rotation isolée reste la méthode réécrite ; la lecture « dans le bruit, la méthode réécrite reste » tombe, sans objet | §3.11 (en tête, 3.11.2, 3.11.3, 3.11.4), §10, §12, §14 (L2) |
| Demande de l'architecte de `workspace.md` (amendement pour LT, sa question A3) | LT possède aussi `.github/workflows/ci.yml`, `bench/shared/**`, la ligne `members` du `Cargo.toml` racine (raccordée à la fusion, DEC-082) et les tests de listes de variables des bancs ; LT se livre en six passes LT1 à LT6 avec leurs attentes ; `dev.math_usage.measure` défini (éléments publics de `t3dd_math` nommés par crate, et ceux que personne ne nomme) ; deux points signalés : `bench/shared` tenu aussi par les lots de bancs en cours, et la section « Licences » de `tools/check-conformite.sh` que LT4 supprime | §3.11.4, §9, §14 (LT et texte qui suit) |
| Plan des lots de P1 (`docs/plan/P1-lots.md` §3.3, §4), décisions de l'agent qui conduit | L0 inscrit les six crates de P1 absentes de `tools/crates.tsv` (dont `t3dd_settings_macros`) et attend `core.md` et `commandes.md` validés (#1, #3) ; **L0b** nouveau : seul auteur avec L0 de `[workspace.dependencies]` pour P1, clés des cinq autres designs, après les sept validations, sans bloquer L1 (#13) ; L1 nomme `TickIndex` et `TrackId` (#4) ; L5 « réveil armé » (#22) ; L6 attend `ordonnanceur-L4`, `ecs-L6`, `frame-L3`, `commandes-L2`, `reglages-L2` et prend `module_change_waits_for_graphs`, `stopped_module_node_plans_nothing` (#5) ; L7 crée l'ordonnanceur et attache le conducteur (#23), possède `examples/p1-simulation` (manifeste, `main.rs`, `README.md`, entrée `members`, tests C-2 `tests/alloc_frame.rs` et `tests/alloc_per_task.rs`) et crée vides les fichiers des autres lots, table au §14 (#14, #18) ; L8 ne dépend plus de l'outil `t3dd` (#6) ; **L9** nouveau : les quatre bancs (#14) ; réglages de `t3dd_command` déclarés par la façade (#20, acceptée) | §3.7, §9, §12, §14 |
| Alignement de `commandes.md` (#20, son §4, §9.4, §14) | l'ensemble déclaré par la façade pour `t3dd_command` s'appelle `CommandCoreSettings` (domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`, `history`, `persist`) ; ses deux points d'entrée : `CommandSettingsValues` passée à `RegistryBuilder::new`, `Registry::apply_settings` appelée depuis `settings_changed` au nœud S3 ; L7 crée vides aussi les trois fichiers de `commandes-L8` dans l'exemple (`tests/commands_end_to_end.rs`, `tests/shipped_outputs.rs`, `scripts/commandes-demo.jsonl`) | §3.7, §9, §14 |
| Demandes de `workspace.md` (amendement LT, §15.16) D3 et D5 | `profiling.status` rend `mode` (`off`, `full`, `on_demand`), lu dans `t3dd_profiling::INSTRUMENTATION_MODE` (§9, L7) ; LT possède aussi `tools/conformity/**`, les quatre scripts `tools/gen-carte-crates.sh`, `gen-index-specs.sh`, `gen-squelette.sh`, `normaliser-etudes.sh` (retirés), tout `tools/check-conformite.sh` section « Licences » comprise (sous réserve de A2 ; A2 tranchée depuis en (a) par DEC-224 : retirée sans portage), et, dans les bancs qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` | §9, §14 (L7, LT) |
| Points restants du plan des lots (`docs/plan/P1-lots.md` §4, n° 25, 31, 35) | L7 attend `commandes-L3` (le manifeste de l'exemple nomme `t3dd_link`) ; L6 dépend de `reglages-L1` et reprend les demandes de `reglages.md` §14 (`settings_changed` au nœud S3, copies publiées, annuaire des modules) ; L7 reprend les siennes (faits, ligne de commande, les deux ensembles de la façade, gel, registre au conducteur, profil de lancement) ; fichiers neufs de l'exemple complétés : `tests/frame_transitions.rs` (`frame-L7`), `tests/settings_integration.rs`, `settings/platforms/*.toml` et le script de démonstration des réglages (`reglages-L6`) | §14 (L6, L7, fichiers de l'exemple) |
| Lecture de conformité (diff `7616056..db22750`, « à reprendre ») | `bench/shared` et « Licences » : règle de `workspace.md` §15.5 et question A2 ; méthodes réécrites gardées seulement si `bench/maths-enveloppe` les mesure plus rapides que glam hors du bruit, sinon glam ; Q-M2 : « identique à la bibliothèque du moteur web compilée en natif sur la machine de référence », la cible WebAssembly à vérifier à l'export ; « cinq familles, quatre méthodes » ; séries sans forme `wide` mesurées à `bench/maths-enveloppe` ; lots de `commandes.md` nommés ; LT4 ajoute `tools/conformity` à `members` ; `prep-maths-rotation.json` cité au §12 ; règle de Q-M1 au §12 alignée sur DEC-122 | §3.11.2, §3.11.3, §12, §13, §14 (L2, LT) ; demande du banc (`docs/plan/P1-bancs-preparatoires/core.md`, Q-M1, Q-A4) |
| demandes de `commandes.md` à la même date (DEC-110, DEC-113, son §13) | `project.module.list`, `describe`, `set` ; clé `default-only-in` ; les explications des commandes rattachées à `t3dd-test`, et dites par `check_presence` ; classes de `suggest`, `check`, `check_presence` : `control`, puisqu'elles lancent `cargo`, un processus qui écrit sur le disque (décision de l'agent qui conduit) | §3.2, §3.6, §9 |
| **Résultats de `prep-memoire`** (`bench/resultats/P1/prep-memoire.json`, commit `4979a19`, Rust 1.100.0, 2026-11-18 ; machine pas au repos, DEC-103 ; règles de la demande appliquées) | mimalloc reste (Q-A1), en version 3 (Q-A2, repli : A2 dans le bruit) ; mimalloc 3 ne rend rien en 5 s (Q-A3 : question 11) ; « réutilisable » retenu en lecture (Q-A4 sans objet pour mimalloc, `Q-6` lu sur snmalloc, à confirmer par Q-A3 bis) ; bumpalo (Q-B1) ; pools : blocs par défaut et forme à plat au choix par pool, `Refuse` imposé (Q-C2, réglage `memory.pool.layout`), forme à plat sur `SlotMap` par la lettre de Q-C1 (question 12) ; `quanta` sous `t3dd_base`, qui en prend sa seule dépendance (Q-D1) ; 1 s pour la pression (Q-D2) ; `cap` et `allocation-counter` (Q-E1, Q-E2), `stats_alloc` sort ; `rustc-hash` pour `FastMap` et `SeededMap` à graine pour les clés venues de l'extérieur (Q-F1) ; anneau par thread pour le journal (Q-G1) ; le test du vidage lit l'empreinte ; tous les `[à mesurer : banc préparatoire prep-memoire …]` remplacés, sauf la vitesse de A2, à relire sur machine calme ; trois questions au mainteneur (10 à 12) ; complément de banc proposé (demande, « Suite de la mesure du 2026-11-18 ») | en-tête, §2 (`EX-3`, `EX-4`, `EX-16`, `Q-6`), §3.1, §3.3, §3.4, §3.5, §3.7, §4, §6.2, §6.4, §6.6, §7, §8, §9, §10, §11, §12 (« Résultats de `prep-memoire` »), §13, §14 (L0, L1, L3, L4, L9) |
| **Réponses du mainteneur aux questions 10 à 12 (2026-11-18, DEC-129)** | question 10 (a) : mimalloc 3 reste, remesuré au calme (complément 1) ; question 11 (a) : d'abord le délai de purge à zéro et le coup de pouce, mesurés par le complément 2, la première qui rend 90 % en 1,5 s sans ralentir le reste ; rien de forcé d'ici là ; `brk_alloc` et la crate-frontière ne reviennent que si la question revient ; question 12 : **notre pool à plat reste** (conseil changé par la réponse : plus de `SlotMap` en attendant), ses retards lisibles face à `slotmap` se corrigent en reprenant au besoin son idée (génération qui dit l'occupation), `bench/pool` entre au lot L9 ; `slotmap` n'est plus une dépendance du moteur | §6.2, §6.4, §9 (`memory.trim`, `memory.release.*`, `memory.allocator.purge_delay_ms`), §10, §11, §12 (table des règles, Q-C1, ligne `bench/pool`), §13 (questions 10 à 12), §14 (L0, L3, L9) ; demande (« Suite de la mesure du 2026-11-18 ») |
| **DEC-130 : tout gain lisible compte, plus de seuil relatif entre deux options mesurées** | chaque règle de ce design et de sa demande qui gardait un seuil de 10 %, 20 % ou « deux fois » se lit au-delà du bruit (Q-M1, Q-M4, Q-A2, Q-B1, Q-C1, Q-C2, Q-D1, Q-G1, les méthodes réécrites des maths) ; quand chaque option gagne sur un point, on combine (Q-C2 ; impossible pour la version de mimalloc, d'où la moyenne de la règle de combinaison) ; **aucun verdict déjà rendu ne change** (aucun écart hors du bruit n'était sous l'ancien seuil, sauf deux parcours de Q-C2, déjà tranchée en combinant) ; les budgets absolus restent (90 % rendus, 100 µs par lecture, 10 % de Q-A4, 20 ms de démarrage) | §3.5, §3.11.3, §3.11.4, §6.2, §11, §12 (table des règles, « Où une règle… »), §13 (questions 10 et 12) ; demande (règles des bancs 1 et 2, compléments) |

**Écarts au brief.**

- Quatre crates de plus (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, et l'outil
  `t3dd_project`) ; le journal quitte `t3dd_base` (§3.1). Coût : quatre lignes de
  `tools/crates.tsv`, rien à l'exécution.
- Le brief admet une crate-frontière pour l'allocateur de test : ce design n'en demande pas
  (§10).
- `t3dd_base` prend une dépendance tierce, `quanta`, que la mesure retient (Q-D1, §3.3) ; elle
  était jusqu'ici sans aucune dépendance. Coût : trois petits paquets compilés une fois ; gain :
  une lecture d'horloge 13,4 fois moins chère. **Depuis l'amendement 3 (DEC-228)**, ce gain ne vaut
  que pour une durée mesurée sur un même fil (`ThreadStopwatch`) ; tout instant comparé entre fils
  paie les 17 ns de `std::time::Instant` (`MonotonicClock`), dont chaque écriture retenue du journal.
- `t3dd_engine` ne « rassemble » pas les crates du moteur : elle n'assemble que le socle et
  les modules que le jeu lui passe (DEC-101).
- L'arène « de frame » du brief devient une **arène de tâche** : le partage entre tâches
  d'une étape n'est pas exprimable en Rust sûr avec des workers persistants (essai du §6.1) ;
  ce qui doit vivre plus longtemps qu'une tâche va dans un `FrameBuffer`. Coût : une donnée
  partagée entre tâches passe par un tampon possédé plutôt que par l'arène ; aucun verrou
  ni allocation en régime établi.
- La première passe réexportait les types de glam ; DEC-102 la fait passer à nos types
  enveloppes (§3.11.4). Coût : du temps de build dans `t3dd_math` seulement, mesuré.

**Ce que P0 a confié à ce design (« Reçu de P0 »).**

| Reçu | Réponse |
|------|---------|
| ordre de démarrage tiré du graphe, arrêt inverse (EX-4) | §3.7 : rang puis nom ; arrêt dans l'ordre inverse du tri |
| hôte, phase, plateformes par données (EX-3) | §3.6 (pas de phase : le graphe) |
| dépendances publiques et privées (EX-2) | §3.6 (`public-deps`, contrôle de `crate-graph`) |
| mesure « socle » et seuils (EX-10) | §12 |
| contrôle « pas de script de build sans justification » (DEC-094) | §3.6 : clé `build-script` et contrôle de `crate-graph` ; aucune crate de ce design n'en a |
| option « enregistrer seulement quand un profileur est connecté » | **amendement de `docs/design/workspace.md`**, lot d'outillage : une feature `instrumentation-on-demand` de `t3dd_profiling`, qui implique `instrumentation` et active l'option `ondemand` du client Tracy ; elle compile sur les trois systèmes (DEC-099). Recommandation : la prendre pour les sessions longues (éditeur, jeu lancé à la main) ; garder l'enregistrement complet pour une capture qui part du démarrage (bancs instrumentés, exemple de P0) |

**Demandes à l'amendement de `docs/design/workspace.md`** (lot d'outillage de P1), sous la
forme de commandes `dev.*` que le programme `t3dd` fédère (`commandes.md` §3.14) : les
contrôles de §3.6 dans `dev.crate_graph.check` ; `dev.math_api.check` et
`dev.math_usage.measure` ; la feature `instrumentation-on-demand`. Les commandes
`project.module.*` ne sont pas de l'outillage du dépôt : elles appartiennent à l'outil
`t3dd`, logique dans `t3dd_project` (lot L8, §14).

**Ce que les autres designs de P1 attendent de `core.md`** (leurs sections « Attendu de
`core.md` », relues le 2026-11-17 aux commits de l'en-tête ; tous en brouillon) :

| Design et attente | Réponse |
|-------------------|---------|
| `ecs.md` 1 : `define_handle!`, `RawHandle`, génération retirée au bout du compteur | **acceptée** (§3.3) |
| `ecs.md` 2 : `FrameBuffer`, `RetainedVec`, `TaskScratch`, `CacheAligned`, `BitSet`, `FastMap`, `ContentHash`, `NameId` | **acceptée** |
| `ecs.md` 3 : constructeurs et accesseurs publics de `WorldPosition`, `Vec3`, `Quat` ; « position plus décalage local tourné » en `f64` | **acceptée** : `from_array`, `to_array`, champs publics des types stockés, `WorldPosition::offset_rotated` (§4) |
| `ecs.md` 4 : `ModuleDeclarations::components`, `StartOutput` (systèmes, ressources, changements différés), `StopContext`, `RunningModule::trim` qui atteint le monde | **acceptée, la dernière partie remplacée** (§4) : `install`, `settings_changed` et `stop` reçoivent le monde par le `ServiceContext` (nœud S3) ; `trim` ne le reçoit plus : il passe dans le nœud exclusif de S5, module après module, sur ce que le module possède, et ce qu'un module garde dans le monde est vidé par `World::trim` de `ecs.md`, dans les nœuds parallèles de S5 (`frame.md` §3.8). Qui assemble les nœuds : **tranché** (tour d'accord final, point 1) : `frame.md` fournit le gabarit du pas, `ecs.md` les nœuds de systèmes et d'application, `ordonnanceur.md` compile (§3.7) |
| `ecs.md` 5 : étiquettes `ecs.storage`, `ecs.entities`, `ecs.deferred`, `ecs.log`, `ecs.index`, canal `ecs` | **acceptée** : `ecs.md` les déclare à son étape `declare` ; rien à ajouter ici |
| `ecs.md` 6 : comptage des allocations par thread | **acceptée** (`allocation-counter`, §10, §12) |
| `ordonnanceur.md` 1 : `WorkerArena`, `TaskScratch`, `end_stage`, `trim_requested_epoch` ; niveau (a) honoré, (b) non offert | **acceptée** ; §6.1 le dit comme un fait |
| `ordonnanceur.md` 2 à 4 : `CacheAligned`, `BoundedQueue<u64>` ; `register_current_thread` à chaque thread créé ou attaché ; page et ligne lues une fois et passées à `read_topology` | **acceptée** (`read_machine_memory_facts`, §6.3) |
| `ordonnanceur.md` 5 : aucune crate-frontière de son côté ; lecture sans allocation et empreinte restent ouvertes | **prise en compte** : §6.4 le dit ; aucune crate-frontière demandée ici non plus |
| `ordonnanceur.md` 6 : le contexte de démarrage donne l'ordonnanceur (`spawn_fixed`, `open_lane`, `arm_timer`) ; `StopContext` ferme voies et minuteurs ; `StartOutput` porte ses nœuds | **acceptée** : c'est `PrepareContext` depuis que `start` est coupé en `prepare` et `install` (§3.7, §4) ; l'assemblage des nœuds est tranché (ligne `ecs.md` 4) |
| `ordonnanceur.md` 7 et 8 : démarrage d'un rang par `spawn_boxed` et attente coopérative ; ordonnanceur créé avant tout module, arrêté en dernier | **acceptée** (§3.7, ordre de démarrage, étapes 5 et 7) |
| `frame.md` 1 et 2 : types de temps et conteneurs ; `SimInstant` chez lui | **acceptée** |
| `frame.md` 3 : `RunningModule::trim` reçoit un `ServiceContext` qui prête le monde de chaque piste | **remplacée par `frame.md` lui-même** (§3.8, `425f3ad`) : les étapes de service sont les nœuds S1 à S6 d'un lot de service `run_graph_owned` ; `stop`, `install`, `settings_changed` au nœud exclusif S3, avec un `ServiceContext` ; `trim` au nœud exclusif de S5, module après module, sans le monde ; `World::trim` aux nœuds parallèles de S5 (§3.7) |
| `frame.md` 4 : allumage et extinction acceptés à la frontière, exécutés au point de service qui suit | **acceptée** (§3.7) |
| `frame.md` 5 : le conducteur lit « anneau non vide ? » et ne poste le service que s'il y a quelque chose ; intervalle de vidage à vide qui s'allonge | **acceptée pour la première moitié ; la seconde est remplacée** : plus de minuteur ; l'écrivain qui remplit un anneau vide réveille le conducteur seulement si la boucle est au repos, par la valeur « réveil armé » que pose le conducteur (tour d'accord final, point 4 ; §3.5) : 0 réveil au repos, aucun pendant le jeu |
| `frame.md` §3.8 : `start` coupé en deux, pour qu'un module qui lit ses fichiers n'arrête pas sa piste | **acceptée** : `prepare` (tâche de fond, sans le monde) et `install` (nœud exclusif du lot de service, budget en fraction du pas) (§3.7, §4) |
| `frame.md` 6 : `FrameBuffer` par système, et par voie | **acceptée** (§6.1) |
| `frame.md` 7 : la façade crée le conducteur, lui donne l'attente de l'hôte, implémente `ServiceHooks` ; `engine.stop` passe par lui | **acceptée** (§3.7, étape 8) |
| `reglages.md` 1 : registre gelé avant les services du socle qui lisent leurs réglages ; avant, défauts déclarés | **acceptée** (§3.7, étapes 2 à 6) ; `declare` des modules se fait avant le gel, dans l'ordre du tri, sans worker |
| `reglages.md` 2 : ensemble `EngineCoreSettings` tenu par la façade pour la couche 0 | **acceptée** (§9) |
| `reglages.md` 3 : `settings_changed` sur `RunningModule` | **acceptée** (§4) ; il tourne au nœud exclusif S3 du lot de service, `trim` au nœud S5 (§3.7) |
| `reglages.md` 4 : le contexte de démarrage donne le registre en lecture ; `StartOutput` publie les ensembles ; `stop` les retire | **acceptée** (§4) : ce contexte est `PrepareContext` depuis que `start` est coupé en `prepare` et `install` |
| `reglages.md` 5 et 6 : faits du socle (système, architecture, puce, mémoire, page, profil, hôte) ; `HostProfile` et `HostKind` passés au `SettingsBuilder` | **acceptée** : la façade les réunit (la mémoire et la page par `read_machine_memory_facts`, les cœurs par `ordonnanceur.md`) |
| `reglages.md` (après la porte, 2026-11-17, §3.6) : quatre faits « dossiers de l'utilisateur », `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`, fournis par la façade avec les autres faits `os.*`, lus par la bibliothèque standard, sans `unsafe`, absents quand le système n'en donne pas | **acceptée** (§3.7, ordre de démarrage, étape 1) : la façade les lit une fois au démarrage et les passe au registre avec les autres faits du socle ; un dossier absent reste absent (chaque consommateur refuse d'écrire avec son propre code, comme `persist.no_data_dir` de `commandes.md`) ; `t3dd_command` peut retirer son repli dès L7 |
| `reglages.md` 6 (`0ccf7b2`) : deux faits mémoire de plus, `memory.allowed_bytes` (relue à l'intervalle de la pression) et `memory.pressure` (poussée au registre quand elle change, sans seconde lecture) ; toute règle « par Gio » lit `memory.allowed_bytes` ; `memory.pressure.simulate` et `setting.fact.simulate` ne font qu'une chose | **acceptée en entier** (§6.3, §6.4, §9) : `memory.pressure.simulate` est un alias de `setting.fact.simulate` sur `memory.pressure` ; une seule valeur simulée, dans `t3dd_alloc`. Écart dit : sous Windows, la limite d'objet de tâche n'est pas lue en P1 (aucune interface sûre), la mémoire permise y vaut la physique et `memory.status` le dit |
| `reglages.md` 8 (g) : `memory.cache_line_check` reçoit une origine | **retiré** (§9) : un contrôle d'une comparaison au démarrage n'a pas à s'éteindre |
| `reglages.md` 7 : la table « Réglages » à sa forme (sources, prises d'effet, réglages à clé, `id.session_seed` en session, `math.deterministic` au build) | **acceptée** (§9) ; « un rédacteur pour chacun » se lit dans la colonne « Portée » |
| `reglages.md` 8 et 9 : annuaire des modules pour les réglages ; comptage par thread | **acceptée** (§3.6, §10) |
| `commandes.md` 1 et 7 : erreurs, message sans allocation, `From<EngineError>` vers `CommandError` ; métadonnées et annuaire des modules | **acceptée** (§3.3, §3.6) ; la conversion vit chez `t3dd_command` |
| `commandes.md` 2 et 3 : identifiants (`IdSource`, `id.session_seed`, forme textuelle stable) ; `UtcTime`, `UtcClock` | **acceptée** (§3.3) |
| `commandes.md` 4 : journal (numéro posé par le service, lecture sans verrou partagé avec la frame, crochet du service pour `journal.record` et les trous) | **acceptée** (§3.5) ; « le retard d'un événement est celui du service (100 ms) » n'est plus vrai : pendant le jeu, un point de service ; au repos, un réveil immédiat |
| `commandes.md` 5 : arène de frame pour `CommandSender` | **tranché** (tour d'accord final, point 5) : les commandes envoyées par un système voyagent dans le `DeferredWriter` de `ecs.md`, avec la clé d'ordre des changements différés ; un système ne peut pas écrire un réglage (§6.1) ; file bornée, anneau, comptage par thread : acceptés |
| `commandes.md`, version en cours : `SequencedRing`, `BoundedQueue`, `SessionCounter` pour les numéros d'invocation par source, `ContentHash` | **acceptée** (§3.3, §3.4) |
| `ecs.md` (seconde passe, placement global affine) : `Mat3` (`f32`) à accesseurs publics, et le produit d'une `Mat3` par un décalage appliqué à une `WorldPosition` en `f64` | **acceptée** : `Mat3` stockée (`x_axis`, `y_axis`, `z_axis`, `from_cols_array`, `to_cols_array`) et `WorldPosition::offset_linear` (somme en `f64`) (§4) |
| `scene.md` 1 et 2 : forme textuelle de `StableId` ; bit de poids fort à 0 pour une graine tirée ou fixée, 1 pour une identité dérivée | **acceptée** (§3.3) |
| `scene.md` 3 : `t3dd_scene` sort du socle, module `scene` actif par défaut ; un moyen d'avoir un module en développement et absent d'un jeu livré | **acceptée** ; le mainteneur a confirmé le module au choix pris par défaut (question 1 de `scene.md`, DEC-108) ; le moyen est conçu ici (§3.2 : marque `only_in`, options `t3dd-development` et `t3dd-test` du jeu, DEC-113) ; la commande de préparation d'un jeu livré, qui choisit la sortie « test » ou « production », est à `application-native.md` (P7) |
| `scene.md` 4 : `scan_types`, liée par l'outil pour `project.module.suggest` | **acceptée, avec la précision de `scene.md` `35b7bf8`** (§3.10) : `scan_types(file: &[u8])` prend les octets ; `t3dd_project` lit le fichier et la lie |
| `ecs.md` `15dd586` : `Mat3` et `WorldPosition::offset_linear` ; plafond de son journal de structure lu sur `memory.allowed_bytes` ; noms de son API changés (`EntityHandle`…) | **acceptée** : le fait est fourni par `t3dd_alloc` (§6.3) ; le seul nom de `ecs.md` cité ici est passé à `EntityHandle` (§3.3) |
| `scene.md` 5 : `ContentHash` par morceaux | **acceptée** : `ContentHasher` (§3.4, §4) |
| `commandes.md` 6 : `ContentHash` pour l'empreinte du catalogue | **acceptée** |
| `commandes.md` `1a9ad54`, §13 : (1) `TrackId` au socle ; (2) `journal.clear` en `control`, une marque de lecture ; (3) `id.session_seed` au singulier ; (4) une métadonnée « allumer ou éteindre exige `admin` » ; (5) L0 porte `t3dd_link` et la section « Commands » ; (6) le lot d'outillage reçoit `dev.*`, `xtask catalog` et `call`, le portage de la mesure du temps de build, l'étape `command-parity` et la page `workspace-tools.md` ; copie gardée de tout fichier écrit | **toutes acceptées** : (1) `TrackId(u16)` dans `t3dd_base` (§3.3, §4) ; (2) §9 ; (3) et, par la même règle, `names.*` devient `name.*` (§9) ; (4) clé `switch-scope = "admin"` du manifeste, champ `switch_needs_admin` de `PresentModule` (§3.6, §4) ; (5) et (6) §14 ; copie gardée : les commandes `project.*` qui écrivent passent par `PersistCtx::replace_file` (§9) |

**Exigence pour `export-web.md` (P8b), DEC-122.** Le cœur ne garantit pas l'égalité au bit
près de ses maths avec celles du moteur web : il prend la forme la plus rapide mesurée. L'export
web dit, calcul par calcul, s'il convertit, recalcule ou vérifie, et avec quelle tolérance ; il
part des chiffres de Q-M2 (§3.11.3) : glam `f64` est identique à la bibliothèque du moteur web compilée en natif sur la machine de mesure pour M1, M2, M3, M6
et M9, et ne l'est pas pour M4-rotate, M4-slerp, M5, M8 et M10 ; l'identité avec la cible
WebAssembly reste à vérifier à l'export. Ce
que le cook (P4) en attend se dit dans `export-web.md`, pas ici.

**Risques.**

- La lecture de la pression par `sysctl` alloue à chaque lecture (lu dans la source de
  `sysctl` 0.7.1 ; **mesuré** : 4 allocations et 1 réallocation, 29 à 37 octets, 1,66 µs,
  `prep-memoire` Q-D2) : c'est un service hors du graphe de frame, publié (§12). La lecture sans allocation et l'empreinte resteront ouvertes tant qu'aucune
  crate-frontière des appels du système n'existe.
- La mise en ligne des enveloppes des maths : si `bench/maths-enveloppe` montre un coût, la
  méthode fautive est corrigée (forme, attribut) ; un amendement ne repasse à des types
  réexportés que pour elle, chiffres à l'appui.
- Sous Linux et Windows, les lectures de la machine sont conçues et testées par la CI, jamais
  mesurées ; sous Windows, la limite d'objet de tâche et, sur ARM, la ligne de cache ne se
  lisent pas sans `unsafe` (§6.3) : un jeu lancé dans un objet de tâche limité y verrait ses
  règles « par Gio » calculées sur la mémoire physique, jusqu'à la crate-frontière qui
  ajoutera cette lecture.
- Les chiffres par défaut marqués « à mesurer » (§9) se fixent sur `p1-simulation` ; ils
  changeront avec les vrais systèmes. Ceux qui dépendent du matériel sont des règles
  (DEC-105) ; seuls leurs facteurs se mesurent.
- **Les choix de `prep-memoire` ont été mesurés sur une machine chargée** (§12). Ceux qui
  tiennent à un écart d'un seul thread (horloge, hachage, arène, pools) ont des écarts
  interquartiles fins et des marges larges ; ceux qui tiennent à plusieurs threads (version de
  mimalloc, journal) reposent sur un repli de la règle, faute d'écart lisible. Une mesure sur
  machine calme, au rapport de P1, peut les déplacer : chacun se change en une ligne
  (§10, DEC-102).
- **La mémoire libérée ne retourne pas au système** tant que le complément 2 n'a pas désigné
  la voie retenue par la question 11 (a) (DEC-129) :
  mesuré, mimalloc 3 garde le Gio libéré au moins 5 s, et rien ne dit qu'il le rendra tant
  qu'aucune page ne se libère. Après une grosse scène déchargée, le jeu garde aux yeux du
  système la mémoire de son pic ; il la réutilise lui-même sans rien redemander au système.
- **L'étalonnage de `quanta`** au premier appel prend de 0,5 à 200 ms (constantes de sa
  source) : il tombe dans le démarrage, avant tout thread du moteur (§3.7), et `bench/demarrage`
  le publie ; s'il dépassait le budget de démarrage, la façade le lancerait en tâche de fond
  avant le premier usage du chronomètre d'un fil (`ThreadStopwatch`, seul à lire `quanta` hors du
  navigateur depuis l'amendement 3), par amendement.
- **Lectures d'horloge prévues par les autres designs** (amendement 3, DEC-228). Ils nomment
  `MonotonicClock`, qui reste juste partout puisqu'elle tient l'ordre entre fils ; seul le coût
  change (environ 17 ns au lieu de 1,3 ns). Aucun ne compare entre fils une lecture qu'il voulait
  rapide, hors du journal (§3.5). Deux usages mesurent une durée sur un seul fil et pourraient
  prendre `ThreadStopwatch` par un amendement de leur design, s'ils le veulent : la rotation avant
  sommeil d'`ordonnanceur.md` (une lecture toutes les 64 itérations : 16 ns de plus par 64
  itérations) et sa boucle témoin (`run_probe_loop`, une durée sur un fil). Tout ce qui mesure un
  réveil (un fil réveille, un autre lit l'heure) compare deux fils et garde `MonotonicClock` ; avec
  `quanta`, il aurait pu se tromper de quelques centaines de nanosecondes sur une mesure de
  l'ordre de la microseconde. Le conducteur de `frame.md` (une lecture par cycle, instant de l'image
  publié à d'autres fils) garde `MonotonicClock`. Rien n'oblige à changer : c'est un gain possible,
  pas un défaut.
- **`rustc-hash` n'a pas de graine** : une table de `FastMap` dont les clés viendraient, par
  erreur, de l'extérieur pourrait être ralentie par des clés choisies. La revue de conformité
  vérifie que les tables dont les clés viennent d'une requête ou d'un fichier sont des
  `SeededMap`, et celles qui reçoivent des requêtes du réseau des tables à SipHash (§3.4).
  `foldhash` lui-même ne prétend pas résister à un attaquant interactif : sa graine rend
  l'attaque plus difficile, pas impossible.
- **`cap` coûte 1,6 à 1,8 µs par allocation à 8 threads** (Q-E1) : la garde globale de C-2 se
  lit sur le nombre d'allocations, jamais sur le temps des frames du binaire de comptage.

**Questions pour le mainteneur** (recommandation en premier ; pour chacune, ce que le choix
change pour l'auteur d'un jeu). **Les seize sont tranchées** ; elles restent ici avec leur
réponse, pour la trace. Les questions 17 et 18, nées de la préparation de la validation, sont
tranchées aussi (DEC-224, au début du §13) : **il ne reste aucune question au mainteneur** :

1. **La bibliothèque de maths de Trillion3D.** Son manifeste déclare une licence
   « non commerciale » (`PolyForm-Noncommercial-1.0.0`), que la liste blanche refuse, et elle
   vit hors de ce dépôt. *Pour l'auteur d'un jeu* : c'est elle qui garantit qu'un jeu exporté
   vers le web calcule exactement comme dans le moteur natif. Si le banc des maths la garde
   pour ce rôle : (a) **recommandé** : vous la publiez sous une licence permissive (MIT ou
   Apache-2.0), à une version fixée, et seul le module de maths en dépend ; (b) vous la versez
   dans ce dépôt comme une partie du moteur, sous nos noms et nos règles ; (c) on s'en passe et
   on réécrit chez nous le calcul identique au web.

   **Réponse du mainteneur (2026-11-17, DEC-109)** : (b). Si le banc des maths la garde, il
   la verse dans ce dépôt, dans `t3dd_math`, sous nos noms et nos règles, chaque emprunt relu
   et rien de ce qu'elle tient d'Unreal ; elle n'est ni publiée sous licence libre ni prise
   en dépendance.

   **Remplacée par DEC-122 (2026-11-17, sur les résultats de `prep-maths`)** : rien n'est
   versé. Le cœur prend, calcul par calcul, la forme la plus rapide mesurée ; seules quatre
   méthodes de la bibliothèque, plus rapides hors du bruit, sont réécrites sous nos noms
   (§3.11.4, « Les méthodes réécrites ») ; l'égalité avec le web se traite à l'export
   (exigence ci-dessus). Plus rien n'est à reposer sur ce point, ni sur la licence de fdlibm.
2. **« On doit être intelligent »** (DEC-101). *Pour l'auteur d'un jeu* : le moteur lui dit
   quels modules il peut retirer pour un jeu plus léger, et lequel ajouter quand une scène en
   a besoin. (a) **recommandé** : les deux ; (b) seulement le module manquant, au chargement
   d'une scène ; (c) rien de plus que le jeu par défaut.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Le moteur conseille dans les deux
   sens : retirer un module qui ne sert pas, ajouter celui qui manque (§3.10).
3. **Comment un projet choisit ses modules.** *Pour l'auteur d'un jeu* : avec (a), ajouter un
   module, c'est une commande, et le moteur n'a pas à être recompilé ; avec (b), c'est cocher
   une option du moteur, qui se recompile à chaque changement. (a) **recommandé** : le jeu
   dépend des modules qu'il choisit, par une liste que l'outil `t3dd` génère ; (b) une option
   par module dans le moteur.

   **Réponse du mainteneur (2026-11-17, DEC-110)** : (a), et dans l'éditeur, une fenêtre qui
   liste les modules avec un interrupteur chacun. Derrière elle, la liste générée par
   l'outil, sans recompiler le moteur ; chaque clic est une commande (§3.6, §9 « Dans
   l'éditeur »).
4. **Quatre parties de plus dans le socle et l'outillage.** *Pour l'auteur d'un jeu* : rien ne
   change dans ce qu'il écrit ; avec (a), une modification du cœur du moteur se recompile plus
   vite. (a) **recommandé** : les accepter ; (b) tout regrouper.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Les quatre crates sont acceptées :
   `t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`.
5. **Les temps de compilation promis.** *Pour l'auteur d'un jeu* : c'est l'attente entre une
   modification et un moteur prêt à relancer. (a) **recommandé** : moteur complet en moins de
   90 s, cœur en moins de 20 s, une partie isolée en moins de 5 s, corrigés au rapport de P1
   sur la première mesure ; (b) n'en promettre qu'après la mesure.

   **Réponse du mainteneur (2026-11-17, DEC-111)** : (b). Aucun temps n'est promis avant
   d'être mesuré ; l'objectif est « le plus rapide possible ». Les seuils se fixent au
   rapport de P1, après la première mesure, et lui sont soumis ; C-1 reste le critère du
   brief (§12).
6. **Les modules pris par défaut dans un nouveau projet.** *Pour l'auteur d'un jeu* : c'est
   ce qu'il a sans rien faire ; il retire ce dont il n'a pas besoin. (a) **recommandé** :
   fenêtre, entrées, carte graphique, shaders, rendu, géométrie, matériaux, éclairage,
   mise à l'échelle de l'image, niveaux de rendu, ombres, ciel, image finale, assets,
   lecture des fichiers, chargement progressif, physique, animation, son, interface des jeux,
   code de jeu et le pilotage par un outil (`link`) ; laissés de côté, avec la raison :

   | Laissé hors du défaut | Raison |
   |-----------------------|--------|
   | lumière indirecte | le plus coûteux pour la carte graphique ; votre exemple d'un projet qui ne l'embarque pas ; s'ajoute d'une commande |
   | géométrie virtualisée | ne paie que pour des scènes très denses ; lourde en mémoire et en compilation |
   | ombres virtuelles | va avec la géométrie virtualisée ; les ombres classiques sont dans le défaut |
   | texturing virtuel | ne paie que pour des textures plus grandes que la mémoire |
   | monde découpé en zones | ne sert qu'aux mondes plus grands que ce qui tient en mémoire |
   | réseau | seulement pour un jeu en réseau |
   | code de jeu isolé (WebAssembly) | seulement pour des modifications de joueurs ; l'export web a son propre chemin |
   | rechargement à chaud | outil de développement, jamais dans un jeu livré |

   (b) la même chose, avec la lumière indirecte prise par défaut (l'image est plus belle sans
   réglage, au prix de la carte graphique) ; (c) un jeu minimal où l'auteur ajoute tout.

   **Réponse du mainteneur (2026-11-17, DEC-112)** : (b). La liste conseillée, plus la
   lumière indirecte active par défaut ; l'auteur la retire s'il n'en veut pas. Jusqu'à son
   arrivée en P10, c'est la table de §3.2 qui la nomme.
7. **Lecture de DEC-102** (par l'agent qui conduit le chantier). *En mots simples* : on choisit
   une bibliothèque d'abord parce qu'elle sait faire tout ce dont le moteur aura besoin,
   ensuite parce qu'elle est la plus rapide, et on l'enferme derrière nos propres types pour
   pouvoir en changer sans toucher au reste. (a) **recommandé** : confirmer ; (b) préciser.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Lecture confirmée : capable
   d'abord, puis rapide, toujours derrière nos types.
8. **Être prévenu de la mémoire qui manque** (DEC-105, réveils au repos). *Pour l'auteur d'un
   jeu* : quand l'ordinateur manque de mémoire, le moteur libère ce qu'il garde en réserve. Il
   le découvre en regardant toutes les 1 à 10 secondes au repos (environ un réveil toutes les
   10 secondes, imperceptible), ou en étant prévenu par le système (aucun réveil), ce qui
   demande une petite partie écrite avec le mot « non sûr » de Rust. (a) **recommandé** :
   regarder (aucune partie « non sûre » n'est nécessaire, DEC-083) ; (b) être prévenu, par une
   crate-frontière dédiée à ce seul appel.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Le moteur regarde lui-même la
   pression mémoire, sans aucun `unsafe` (§6.4).

   **Remplacée sous les systèmes d'Apple (2026-12-08, DEC-311, amendement 47)** : (b). Le
   mainteneur : « unsafe peut etre utiliser a condition de le justifier […] je veux de la
   performance ». Le moteur y est prévenu par le système, par la crate-frontière
   `t3dd_apple_pressure_signal` ; ailleurs, (a) reste.

9. **Un module présent pendant le développement, absent du jeu livré** (par exemple le
   document de scène, si un jeu livré ne charge que des données préparées : question 1 de
   `scene.md`). *Pour l'auteur d'un jeu* : il marque un module « seulement en
   développement » d'une commande ; le jeu qu'il livre ne le contient pas, et le moteur le
   prouve. (a) **recommandé** : une marque par module dans le projet, que l'outil applique
   à chaque build (§3.2) ; (b) pas de module « seulement en développement » : un module
   pris l'est partout.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Une marque par module, posée par
   commande.

   *Conçu ici pour servir DEC-113* (pas une réponse du mainteneur) : la marque prend une
   troisième valeur, `test`, pour ce qui reste en sortie « test » et part en sortie
   « production », comme le pilotage et les explications des commandes (§3.2). La lecture de
   « ajuster module par module » (changer la marque dans le projet) est celle des
   architectes, confirmée par le mainteneur (DEC-224, question 17 (a)).

**Après la mesure de `prep-memoire`** (§12, « Résultats de `prep-memoire` »). La question
conditionnelle sur l'allocateur du système (Q-A1) ne se pose pas : mimalloc est nettement plus
rapide. Trois questions sont nées de la mesure ; **le mainteneur y a répondu le 2026-11-18
(DEC-129, et la règle générale DEC-130)**, réponses sous chaque question : mimalloc 3 gardé et
remesuré (question 10), les voies sûres du retour de la mémoire mesurées d'abord (question 11),
notre pool à plat gardé et corrigé là où `slotmap` est plus rapide (question 12).

10. **Quelle version de l'allocateur de mémoire** (Q-A2). L'allocateur est la partie qui donne
    de la mémoire au moteur et la reprend. Mesuré, sur un ordinateur occupé par d'autres
    programmes : sa version 3 est de 19 à 25 % plus rapide pour les toutes petites demandes
    (quelques dizaines d'octets, la taille d'un petit objet) quand un ou quatre cœurs du
    processeur travaillent ; sa version 2 est 5 fois plus rapide pour des demandes d'environ
    mille octets faites par huit cœurs à la fois, et cet écart grandit avec le nombre de cœurs.
    Une autre mesure que la règle demandait (un morceau de mémoire pris par un cœur et rendu
    par un autre) n'a rien pu dire, à cause de l'ordinateur occupé ; la règle dit donc « la
    3 ». Pour comparaison, un autre allocateur, snmalloc, fait aussi bien que la meilleure des
    deux pour les demandes jusqu'à mille octets et rend la mémoire tout de suite, mais il est
    2,3 à 2,8 fois plus lent pour les grandes zones de mémoire qui grossissent (jusqu'à 64
    millions d'octets), justement parce qu'il rend et redemande sans cesse ; et il n'est pas
    dans la liste des outils imposés.
    (a) **recommandé** — garder la 3 pour l'instant, et refaire la mesure des deux versions
    sur un ordinateur au calme, avec les essais qui disent d'où vient l'écart. Pour que les
    résultats mêlés ne laissent pas de doute, la façon de conclure est écrite avant : on fait
    la moyenne des écarts lisibles sur toutes les tailles mesurées, chaque taille comptant
    pareil (un écart trop petit pour se lire compte pour zéro) ; la 2 remplace la 3 si elle
    gagne en moyenne, au-delà de l'incertitude de mesure, sur l'ensemble des cas (un seul cœur
    qui prend et rend, et un cœur qui prend et un autre qui rend) — *la question posée disait
    « au moins 10 % » ; réécrit selon DEC-130 : tout gain lisible compte*. Changer de version
    est une ligne ;
    (b) passer à la 2 tout de suite, sur la mesure d'aujourd'hui ;
    (c) étudier snmalloc comme allocateur du moteur : une mesure de plus (le temps qu'il
    ajoute à la compilation, une mesure au calme), puis un changement de la liste imposée, que
    vous accepteriez ou non.
    *Pour l'auteur d'un jeu :* avec (a), rien ne change aujourd'hui ; si la 2 gagne, le moteur
    passe moins de temps à demander de la mémoire quand plusieurs cœurs en demandent à la fois
    (lors d'un chargement, par exemple : c'est une supposition, pas encore mesurée sur un vrai
    chargement).

    **Réponse du mainteneur (2026-11-18, DEC-129)** : (a). La version 3 reste ; les deux
    versions se remesurent au calme (complément 1 de la demande), et la règle de combinaison
    se lit avec DEC-130 : la 2 remplace la 3 dès qu'elle gagne au-delà du bruit en moyenne sur
    les douze cas de A1 et A2 à 8 threads, sans rendre la mémoire moins vite (§12, « Où une
    règle ne s'applique pas proprement », Q-A2).
11. **Rendre à l'ordinateur la mémoire que le jeu n'utilise plus** (Q-A3). Mesuré : quand le
    moteur libère environ un milliard d'octets, l'allocateur n'en rend rien à l'ordinateur,
    même 5 secondes plus tard. Il garde cette mémoire pour la redonner au jeu, et ne la rend
    que lorsqu'une grande zone se libère encore plus tard, ce qui peut ne jamais arriver dans
    un jeu qui, en pleine partie, ne demande plus de mémoire. Le retour peut se provoquer de
    plusieurs façons ; aucune n'est encore mesurée. Le moment où il se fait est un réglage :
    après un vidage des réserves du moteur (`memory.trim`), quand l'ordinateur manque de
    mémoire, et, si vous le voulez, quand le jeu se met au repos parce que rien ne bouge.
    (a) **recommandé** — mesurer d'abord les deux façons qui n'ajoutent ni bibliothèque
    nouvelle ni code que Rust ne sait pas vérifier, et prendre celle qui rend au moins 90 % de
    la mémoire libérée en une seconde et demie sans ralentir le reste : soit demander à
    l'allocateur, dès le lancement du jeu, de rendre sans attendre (un réglage de
    l'allocateur, posé par le programme qui lance le jeu ; le risque mesuré ailleurs est qu'il
    ralentisse les grandes demandes de mémoire, comme snmalloc), soit un « coup de pouce »
    (prendre puis rendre une grande zone une seconde après, pour réveiller l'allocateur). C'est
    la voie la plus sûre : rien n'est pris sans mesure, et rien n'échappe aux vérifications de
    Rust. En attendant, rien n'est forcé ;
    (b) si les deux échouent : appeler directement la fonction de l'allocateur qui rend la
    mémoire, au moment choisi. Elle n'existe qu'en langage C : il faut une toute petite partie
    du code, écrite chez nous, que Rust ne peut pas vérifier (une ligne, justifiée par écrit,
    comme le veulent nos règles) ;
    (c) prendre une petite bibliothèque, `brk_alloc`, qui fait ce même appel pour nous ; elle
    est récente (octobre 2026), peu utilisée, faite pour un autre projet, et pas encore
    vérifiée (ses licences, ce qu'elle tire avec elle) : seulement après cette vérification ;
    (d) ne rien forcer : le jeu garde la mémoire de son plus haut niveau et la réutilise ;
    seuls les autres programmes la voient prise.
    *Pour l'auteur d'un jeu :* avec (a), (b) ou (c), après le déchargement d'un gros niveau, la
    mémoire du jeu redescend dans le Moniteur d'activité et les autres programmes la
    récupèrent (la mesure dira en combien de temps) ; avec (d), elle reste comptée au jeu
    jusqu'à sa fermeture.

    **Réponse du mainteneur (2026-11-18, DEC-129)** : (a). D'abord les deux voies sans
    bibliothèque nouvelle ni `unsafe` — le délai de purge à zéro posé au lancement, et le coup
    de pouce —, mesurées par le complément 2 de la demande (Q-A3 bis) ; la première qui rend au
    moins 90 % de la mémoire libérée en 1,5 s sans ralentir le reste est prise (§6.4, §9). En
    attendant, rien n'est forcé. Si aucune ne convient, la question revient avec les chiffres.
12. **Comment ranger les objets d'un pool « à plat »** (Q-C1). Un pool range des objets du
    moteur et les retrouve par un numéro. Par défaut, il les range par blocs, ce qui le laisse
    grandir sans à-coup. La mesure fait d'une forme « à plat », plus rapide à lire quand le
    pool est petit, un choix possible par pool (Q-C2). Pour cette forme, la règle disait : la
    nôtre si elle est aussi rapide que la bibliothèque `slotmap` à lire et à parcourir, sinon
    `slotmap`. Résultat : retrouver un objet par son numéro va aussi vite avec la nôtre, sauf
    dans trois cas sur neuf, pour de gros objets, où elle est un tiers plus lente (dont un
    petit pool) ; quand le numéro est périmé (l'objet a été retiré et sa place reprise),
    `slotmap` répond plus vite dans 8 cas sur 9, de 1,2 à 2 fois ; mais la nôtre passe sur
    tous les objets d'un pool 1,2 à 7,7 fois plus vite, partout.
    (a) **recommandé** — garder la nôtre, en Rust sûr, et chercher, dans la partie du travail
    consacrée à la mémoire, d'où vient l'écart quand on retrouve un objet ; une mesure dédiée
    la compare ensuite à `slotmap` : si un écart lisible reste (la question posée disait
    « au-delà de 10 % » ; réécrit selon DEC-130 : tout écart lisible compte), il se corrige
    encore, par une modification écrite du plan s'il le faut ;
    (b) la lettre de la règle : `slotmap` sous la forme à plat (ce que ce design écrit en
    attendant) ;
    (c) la variante « dense » de `slotmap` : la plus rapide pour passer sur tous les objets,
    mais 2 à 9 fois plus lente pour en retirer un.
    *Pour l'auteur d'un jeu :* rien à faire dans aucun cas ; avec (a), ce qui passe sur tous
    les objets d'un pool (par exemple mettre à jour toutes les entités d'un type) va plus vite ;
    avec (b), retrouver un objet par son numéro va un peu plus vite dans les cas mesurés.

    **Réponse du mainteneur (2026-11-18, DEC-129)** : aucune des options telle quelle, mais la
    règle « toujours ce qui rend le moteur le plus rapide ; il n'y a pas de petit gain, tout est
    bon à prendre » (d'où DEC-130). Notre pool « à plat » reste, puisqu'il passe sur tous les
    objets 1,2 à 7,7 fois plus vite ; ses retards lisibles face à `slotmap` (lecture de gros
    objets, numéro périmé) se corrigent, en reprenant au besoin l'idée de `slotmap` ; puis
    `bench/pool` (L9) les compare : il ne doit rester aucune opération plus lente que `slotmap`
    au-delà du bruit (§6.2, §12). `slotmap` n'entre pas dans le moteur (§10).

**Née de DEC-136** (le 2026-11-18, en reportant la décision dans les sept designs) :

13. **Le module réseau est-il pris par défaut dans un nouveau projet ?** (§3.12). DEC-136 dit
    « tout est multijoueur par défaut, et on peut le désactiver » ; la liste des modules d'un
    nouveau projet (DEC-112) ne le nomme pas encore, puisque le module n'existe qu'en P9.
    *Pour l'auteur d'un jeu* : avec (a), un nouveau projet sait déjà jouer à plusieurs, et
    l'auteur d'un jeu solo retire le module d'un clic (le moteur le lui conseille s'il ne
    s'en sert pas) ; avec (b), il l'ajoute quand il veut du multijoueur ; dans les deux cas,
    la logique du jeu est la même et un jeu solo livré ne contient rien du réseau.
    (a) **recommandé** — `net` pris par défaut, `server` (le serveur dédié, P9b) non pris ;
    `project.module.suggest` signale un `net` qui ne sert pas ;
    (b) ni `net` ni `server` pris par défaut ; `project.module.suggest` propose `net` dès
    qu'une commande ou un type du réseau apparaît dans le projet ;
    (c) les deux pris par défaut.

    *Réponse du mainteneur, 2026-11-18 (DEC-147)* : (a). Un nouveau projet prend `net`, pas
    `server` ; le moteur conseille de retirer `net` à un jeu qui ne s'en sert pas. Reporté au
    §3.2 (table des modules par défaut) et au §3.12.

**Écart dit, jusqu'à `core-L6b`** (amendement 25 points 202 et 216) : le nœud S3 n'écrit pas les capacités. `engine.info`, `host.describe` et la porte voient l'ensemble de départ ; une capacité retenue en marche y est encore dite présente, et le module répond lui-même par son code. Fin : `core-L6b`, qui écrit l'appel de `Registry::set_capabilities` une fois `commandes-L15` fusionné.

