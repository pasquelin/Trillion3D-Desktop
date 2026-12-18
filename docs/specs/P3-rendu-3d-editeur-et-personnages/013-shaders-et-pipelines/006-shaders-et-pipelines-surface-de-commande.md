# shaders-et-pipelines — 9. Surface de commande … Dans l'éditeur
Index : [shaders-et-pipelines.md](001-shaders-et-pipelines-sommaire-et-validation.md)

## 9. Surface de commande

Domaines `shader` (module du jeu) et `shader_build` (crate d'outil, déclaré comme `mcp` l'est par
`t3dd_mcp`) : un domaine par crate, réglages compris. Verbes de la liste fermée de `commandes.md` §9.3.
**La colonne « Effet » est la classe d'effet de `commandes.md` §3.4** (`observe`, `control`, `edit`,
`persist`, `destroy`, `external`) ; pour une commande `control`, la colonne « Destructrice ? » nomme la
commande qui la défait. **Un argument `replace?` vaut `false` par défaut**, partout : un fichier qui
existe est alors refusé (`shader.file_exists`, `shader_build.file_exists`), jamais écrasé en silence.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `shader.status` | `device?` | paquets, recettes, pipelines par qualité et par besoin, porte, politiques, chemins bloqués | `observe` | non | — |
| `shader.pipeline.list` | `device?`, `quality?`, `need?`, `cursor?` | pour chaque pipeline, **ce que seul `shader` sait** : identifiant, recette, valeurs, qualité, besoin, propriétaires ; **l'état natif, la durée de création, la mémoire et « après le chargement » ne sont pas répétés** : ils sont à `gpu.pipeline.list` (une seule source), que la vue de l'éditeur joint par l'identifiant | `observe` | non | — |
| `shader.pipeline.get` | `device`, `pipeline` | description remplie et réflexion ; l'état natif est lu de `gpu` au moment de la réponse, jamais copié | `observe` | non | — |
| `shader.recipe.list` | `source?` | recettes, axes et sortes | `observe` | non | — |
| `shader.recipe.get` | `recipe` | variantes, variante à branchements, statistiques par variante | `observe` | non | — |
| `shader.inventory.get` | `api?` | compte par API, statistiques | `observe` | non | — |
| `shader.inventory.export` | `path`, `replace?` (défaut `false`) | chemin écrit | `persist` : écrit les cas imprévus captés, en travail de fond | non (refus si le fichier existe et `replace` faux) | `job.*` |
| `shader.inventory.clear` | — | — | `destroy` : vide la capture de la session | oui, capture seulement : « ne peut pas être annulée » (DEC-270) | — |
| `shader.prepare.run` | `device?`, `scope` (`scene`, `build`, `recipe`, `reconfigure`) | — | `control` : prépare un ensemble ; `reconfigure` en fond, l'ancien rendu gardé jusqu'à la bascule ; après le chargement, fait bouger le compteur de C-3 (outil de développement, §3.8) | non : défait par `shader.trim` | `shader.prepare.progress`, `shader.prepare.done` |
| `shader.prepare.status` | `device?` | restant, prêts, échecs, par besoin | `observe` | non | — |
| `shader.prepare.pause`, `shader.prepare.resume` | `device?` | — | `control` : suspend ou reprend les créations hors de la porte (`Ahead`, `Reconfigure`, sous la lecture (a)) | non : l'une défait l'autre | — |
| `shader.fallback.list` | `device?` | cas en repli : recette, valeurs, niveau, usages | `observe` | non | — |
| `shader.package.list` | — | paquets, API, signature, octets tenus | `observe` | non | — |
| `shader.package.load` | `path` | identifiant du paquet, recettes déclarées | `control` : lit, vérifie (signature, empreintes), déclare ses recettes ; ne crée aucun pipeline (une préparation le fait) | non : défait par `shader.package.unload` | `shader.package_loaded`, `shader.package_refused` |
| `shader.package.unload` | `package` | — | `control` : retire un paquet ; refusé si l'un de ses pipelines a un propriétaire (`shader.package_in_use`, avec les propriétaires) | non : défait par `shader.package.load` | `shader.package_unloaded` |
| `shader.package.reload` | `path` | pipelines remplacés | `control` : relit, recrée en fond, substitue sous le même identifiant | non : défait par `shader.package.reload` du paquet d'avant | `shader.reload.applied`, `shader.reload.failed` |
| `shader.axis.measure` | `recipe`, `axis`, `images?` | temps de la carte, temps de création, pipelines, par sorte | `control` : travail de fond ; crée des pipelines de mesure (outil de développement) | non : ses pipelines sont rendus à la fin | `job.*` |
| `shader.stats.read` | `device?` | compteurs du §3.13 | `observe` | non | — |
| `shader.trim` | `device?` | pipelines rendus | `control` : rend ce que plus aucun contenu ne demande | non : refait par `shader.prepare.run` | — |
| `shader.pipeline_cache.clear` | `device?` | octets rendus | `destroy` : vide le cache du pilote par la fonction de `gpu` (G-S5) ; le chargement suivant recompile | oui (cache seulement, recalculable) : « ne peut pas être annulée » | `shader.cache_invalidated` |
| `shader.archive.export` | `path`, `replace?` (défaut `false`) | chemin écrit | `persist` : sous Metal, l'archive moissonnée en développement, par la fonction de `gpu` (G-S6) | non | `job.*` |
| `shader_build.run` | `sources?`, `apis?`, `profile` | rapport | `persist` : compile, valide, scelle, écrit les paquets (compilateurs lancés par `ToolRuns`, fins lues sans sondage) | non | `shader_build.finished`, `shader_build.failed`, `shader_build.job_timed_out` |
| `shader_build.cancel` | — | travaux arrêtés | `control` : arrête le travail en cours, chaque compilateur avec tout son arbre | non : `shader_build.run` le relance | `shader_build.failed` |
| `shader_build.check` | — | constats | `observe` : structures générées à jour, budgets, déterminisme ; n'écrit que le cache des travaux (recalculable) | non | — |
| `shader_build.status` | — | outils et versions, chaînes et chemins bloqués, cache des travaux, travail en cours | `observe` | non | — |
| `shader_build.source.list` | — | sources, langage, recettes | `observe` | non | — |
| `shader_build.variants.list` | `source?` | programmes et pipelines par axe, facteur d'un axe neuf | `observe` | non | — |
| `shader_build.bindings.generate` | `source?` | fichiers écrits | `persist` : écrit les structures Rust (versionnées) | non | — |
| `shader_build.inventory.import` | `path` | entrées ajoutées | `persist` : verse une capture dans l'inventaire du projet | non | — |
| `shader_build.archive.generate` | `api`, `families?`, `replace?` (défaut `false`) | chemins écrits | `persist` : archive de Metal, ou base d'états (une par sortie Xbox, une par paquet de contenu ailleurs) | non | `job.*` |
| `shader_build.artifact.export` | `recipe`, `values`, `api`, `path`, `replace?` (défaut `false`) | chemin écrit | `persist` : code intermédiaire ou cible d'une variante | non | — |
| `shader_build.job_cache.status` | — | taille, entrées | `observe` | non | — |
| `shader_build.job_cache.trim` | — | octets rendus | `persist` : rogne au-delà de `job_cache.max_bytes`, les plus anciennes d'abord | non (recalculable) | — |
| `shader_build.job_cache.clear` | — | octets rendus | `destroy` : vide le cache des travaux | oui (recalculable) : « ne peut pas être annulée » | — |
| `shader_build.key.create` | — | clé publique de développement de la machine (64 caractères hexadécimaux), et si elle vient d'être tirée | `persist` : lit, ou tire une fois, la graine de la machine (`t3dd/dev-shader-key/seed` sous le dossier de données de la personne), par `machine_key`, **la même fonction que l'outillage** (§3.11) ; ne la remplace ni ne l'efface jamais ; une graine aux droits trop larges est refusée (`shader_build.key_unreadable`, avec la commande `chmod`) | non | — |
| `shader_build.service.run`, `shader_build.service.stop` | — | état | `control` : lance ou arrête le service du rechargement | non : l'une défait l'autre | `shader_build.service.started`, `shader_build.service.stopped`, `shader_build.service.watch_fallback` |
| `shader_build.service.status` | — | sources surveillées, mode de surveillance (système ou repli), compilations en cours, dernière erreur | `observe` | non | — |

**États lus sans commande propre** : réglages par `setting.get` ; événements par `event.subscribe`
(`shader.pipeline_ready`, `shader.unforeseen`, `shader.fallback_used`, `shader.cache_invalidated`,
`shader.layout_mismatch`, `shader.package_refused`). **Ce qui n'est pas une commande** : déclarer une
recette est le manifeste d'une crate, compilé par `shader_build.run`. **Parité (C-8)** : les essais
`parity_mcp_schemas` (`crates/t3dd_mcp/tests/surface.rs`) et `parity_utcp`
(`crates/t3dd_utcp/tests/manual.rs`), lancés par l'étape de parité des commandes, couvrent les deux
domaines dès leur premier lot.

### Réglages

Ensembles `shader` et `shader_build`, déclarés dans `SETTING_SETS`. **Tous ont `scope = global`** (une
valeur pour tout l'hôte, `reglages.md` §3.3 : aucun ne varie d'un monde à l'autre) ; la colonne
« Sources » dit qui peut les fixer (`reglages.md` §3.4 : `project`, `platform`, `user`, `session`).
**Couverture (C-9)** : l'essai `settings_coverage` (`crates/t3dd_settings/tests/commands_coverage.rs`)
vérifie défaut, bornes, description et les trois surfaces de chacun.

| Réglage | Type | Défaut, et son raisonnement (REG-3) | Bornes | Unité | Sources | Prise d'effet | Valeur par niveau de rendu |
|---------|------|-------------------------------------|--------|-------|---------|:---:|----------------------------|
| `shader.after_load.creations` | choix `none` (et `ahead` sous la lecture (a) de la question 1 seulement) | `none` : C-3 tel qu'il est promis (§3.8) ; rien d'autre n'est déclaré tant que la question n'est pas tranchée (a) | — | — | project, platform | au chargement suivant | — |
| `shader.after_load.policy` | choix `never`, `fast_link`, `background`, `wait_offline` | `never` : une création après le chargement fait bouger le compteur de C-3 ; `wait_offline` refusé hors horloge hors temps réel | — | — | project, session | immédiat | — |
| `shader.unforeseen.fallback` | choix `branching`, `neutral`, `skip` | `branching` : la même image (EX-21) | — | — | project | immédiat | — |
| `shader.unforeseen.queue_slots` | entier | 256 : la file est vidée à chaque point de service, donc elle ne tient que les cas neufs d'une image ; une matière neuve apporte un cas par famille de géométrie et par passe qu'elle touche (une dizaine), si bien que 256 tient plus de vingt matières neuves dans une même image ; 16 octets par place, 4 Kio ; un dépôt perdu revient au dessin suivant du même cas (retard d'une image, compté), jamais une perte de la capture | 16 à 65 536 | places | project | rechargement (module) | — |
| `shader.unforeseen.distinct_slots` | entier | 4 096 : deux fois les 2 000 pipelines du jeu de la cible de Q-4, si bien que même un inventaire tout entier manquant serait capté ; 16 octets par cas, 64 Kio ; au-delà, un cas neuf est compté et non capté | 64 à 1 048 576 | cas | project | rechargement (module) | — |
| `shader.prepare.order` | choix `longest_first`, `first_use`, `declared` | `longest_first` : la porte finit au plus à 4/3 de l'optimum avec m créateurs (Graham, 1969, §3.8) ; durée lue dans l'inventaire, à défaut la taille des artefacts ; les programmes du moteur toujours en tête ; `bench/pipelines-chargement` compare les trois ordres | — | — | project | au chargement suivant | — |
| `shader.prepare.in_flight` | entier ou `auto` | `auto`, une règle lue sur la machine : sous Vulkan et Direct3D 12, le nombre de workers admis à créer (la famille de service, §3.8) : en remettre plus à `gpu` n'irait pas plus vite et retarderait l'escalade ; sous Metal 3 et Metal 4, **deux fois les cœurs permis lus** (`cpu.allowed_units`) : le compilateur du système répartit sur ses propres fils, et pour qu'un fil qui finit trouve aussitôt la création suivante sans attendre notre prochain point de service, chaque fil doit avoir une création en cours et une qui attend, d'où deux par cœur ; au-delà, des demandes en file chez le système ne servent qu'à retarder l'escalade | 1 à 4 096 | créations | project, user | immédiat | — |
| `shader.prepare.warn_after_ms` | entier | 10 000 : une création coûte de quelques ms à plus de cent ; 2 000 pipelines (cible de Q-4) à 50 ms sur un seul worker durent 100 s, sur seize workers environ 6 s ; 10 s signale donc une porte anormale sur une machine ordinaire, sans crier à chaque lancement d'une petite machine, à qui le message dit seulement le nombre restant | 100 à 600 000 | ms | project, user | immédiat | — |
| `shader.ahead.max_in_flight` | entier | 1 (lecture (a) seulement) : une création non coupable tient un worker de service tout son temps ; sur une machine où la famille de service n'en a qu'un, une seule à la fois laisse le reste du fond avancer entre deux créations | 0 à 64 | créations | project, platform | immédiat | — |
| `shader.ahead.max_per_second` | entier ou `auto` | `auto` (lecture (a) seulement), une règle lue sur l'écran : **la moitié de la cadence de l'écran de la sortie** (lue par `frame`, arrondie vers le bas, au moins 1) : une création lancée au plus toutes les deux images laisse au worker de service une image sur deux pour le reste du fond, même quand une création dure une période entière ; 30 sur un écran de 60 Hz, 60 sur un de 120 Hz ; sans écran (sortie hors ligne), la moitié de la cadence visée de la sortie ; la règle est revue par `bench/pipelines-chargement`, scénario progressif, C-6 | 0 à 10 000 | créations par seconde | project, platform | immédiat | — |
| `shader.inventory.capture` | booléen | règle de l'hôte : `true` dans l'hôte éditeur et une sortie de développement (on y cherche les cas imprévus), `false` dans une sortie de livraison (aucun coût) | — | — | project, session | immédiat | — |
| `shader.release.after_unload_ms` | entier | 5 000 (lecture (a) seulement) : un asset qui sort du chargement progressif et revient vite (aller-retour à une frontière) ne doit pas faire recréer ses pipelines ; 5 s couvre un demi-tour de caméra à pied sans tenir la mémoire longtemps ; revu sur le scénario progressif | 0 à 600 000 | ms | project | immédiat | — |
| `shader.package.dir` | chemin | règle : la sortie de la préparation du projet, lue dans le projet | — | — | project | rechargement (module) | — |
| `shader.package.keep_bytes` | choix `keep`, `release_after_load` | règle : `release_after_load` quand rien ne peut créer après la porte (livraison, `after_load.creations = none`, sans rechargement), `keep` sinon (§3.10) | — | — | project, platform | rechargement (module) | — |
| `shader.pieces.mode` | choix `auto`, `whole`, `pieces` | `auto` : la capacité est lue, et B-GPU-7 dit si les morceaux gagnent au-delà du bruit (DEC-130) | — | — | platform | au chargement suivant | — |
| `shader.reload.enabled` | booléen | règle de l'hôte : `true` dans l'hôte éditeur, `false` ailleurs ; absent d'une sortie de livraison (EX-17) | — | — | session | immédiat | — |
| `shader.reload.vulkan_shader_objects` | choix `auto`, `on`, `off` | `auto` : actif si l'extension est lue (T-GPU-13), puisqu'il retire la création d'un pipeline par itération | — | — | session | immédiat | — |
| `shader.check.branching_tolerance` | entier | 1 : un pas de quantification de la cible (1/255 sur 8 bits, 1/1023 sur 10 bits), l'arrondi d'une seule opération fusionnée différemment (§3.9) | 0 à 255 | pas de la cible, par canal | project | immédiat | — |
| `shader.check.branching_tolerance_relative` | réel | 2⁻¹⁰ : l'écart entre deux flottants de 16 bits voisins autour de 1, soit un arrondi de différence ; plancher absolu 2⁻¹⁴, une propriété du format gardée en dur (table des constantes ci-dessous, §3.9) | 0 à 2⁻⁴ | écart relatif | project | immédiat | — |
| `shader_build.language.default` | choix `slang`, `rust` | `slang` : DEC-031 ; Rust est une option bloquée avant son banc | — | — | project | immédiat (sources neuves) | — |
| `shader_build.language.per_source` | table (source → langage) | vide : chaque source suit le défaut | — | — | project | au build | — |
| `shader_build.budget.programs_per_source` | entier | **à mesurer** (`bench/shader-variantes`, comptes des recettes de P3) ; 256 en attendant : un programme ne naît que d'un axe qui **change l'interface** (§3.5), et 256 = 2⁸ laisse huit tels axes binaires indépendants par source, plus qu'aucune recette du moteur n'en déclare ; au-delà, le temps de préparation d'une seule source passe la dizaine de secondes sur une machine de seize cœurs dès 0,5 s par programme (256 × 0,5 s ÷ 16), ce que le rechargement à chaud ne peut plus cacher | 1 à 65 536 | programmes | project | au build | — |
| `shader_build.budget.pipelines_per_recipe` | entier | **à mesurer** sur `cmp-*` ; 64 en attendant : 2⁶, soit par exemple quatre formes de cibles × seize combinaisons de constantes ; à 50 ms la création, 64 pipelines tiennent 0,2 s de porte par recette sur seize créateurs, si bien qu'une recette seule ne peut pas faire la porte | 1 à 65 536 | pipelines | project | au build | — |
| `shader_build.axis.kind_overrides` | table (recette.axe → sorte) | vide : la sorte par défaut du §3.5, jusqu'à ce que `shader.axis.measure` en montre une meilleure | — | — | project, platform | au build | — |
| `shader_build.archive.metal.gpu_families` | liste | règle : les familles que porte la cible de déploiement du projet (version minimale des systèmes d'Apple visés), lue dans le projet | — | — | project, platform | au build | — |
| `shader_build.archive.sodb` | booléen | règle : `true` pour une sortie Windows livrée par un magasin qui le prend (§3.10), `false` sinon | — | — | project, platform | au build | — |
| `shader_build.compile.optimization` | choix `none`, `size`, `speed` | règle du profil : `speed` en livraison (C-10), `none` en développement (compilation la plus courte pour le rechargement) | — | — | project | au build | — |
| `shader_build.compile.debug_info` | booléen | règle du profil : `true` en développement (T-GPU-16), `false` en livraison | — | — | project | au build | — |
| `shader_build.job_cache.dir` | chemin | règle : sous le dossier de cache de la personne (`os.user_cache_dir`) | — | — | user | immédiat | — |
| `shader_build.job_cache.shared_dir` | chemin | vide : aucun partage tant que le projet n'en nomme pas | — | — | project, user | immédiat | — |
| `shader_build.job_cache.max_bytes` | entier | règle : 4 fois le dernier paquet complet : la version courante plus trois autres (des changements de branche) se reconstruisent sans recompiler | 16 Mio à 256 Gio | octets | user | immédiat | — |
| `shader_build.max_processes` | entier ou `auto` | `auto`, une règle lue : les cœurs permis (`cpu.allowed_units`) : un compilateur de shaders tourne sur un fil ; plus de processus que de cœurs n'ajoute que des changements de contexte ; la mémoire de pointe d'un `slangc` est mesurée par `bench/shader-compilation`, et la règle s'amende si elle borne plus tôt | 1 à 1 024 | processus | user | immédiat | — |
| `shader_build.job.deadline_ms` | entier | 120 000 : au-delà de toute compilation légitime d'un point d'entrée (quelques secondes pour les plus gros, à mesurer : le p99 de `bench/shader-compilation` fois vingt fixera le défaut) ; borne haute `LONGEST_CALL_WAIT` de `t3dd_process_transport` (une heure) | 1 000 à 3 600 000 | ms | project, user | immédiat (travaux suivants) | — |
| `shader_build.service.settle_ms` | entier | 30 : un éditeur qui enregistre en écrivant à côté puis en renommant émet ses événements en quelques ms ; 30 ms les fond en un et ne coûte que 12 % des 250 ms visés par le banc du rechargement ; à mesurer par `bench/shader-rechargement` | 0 à 1 000 | ms | user | immédiat | — |
| `shader_build.service.queue_slots` | entier | 256 : un chemin par fichier changé entre deux points de service ; une sauvegarde de tout un dossier de shaders d'un projet moyen (quelques centaines de fichiers) y tient ; pleine, le service relit toute la fermeture une fois, compté | 16 à 65 536 | places | user | rechargement (service) | — |
| `shader_build.service.fallback_poll_ms` | entier | 1 000 : seulement quand la surveillance du système échoue (disque réseau) ; la période par défaut de `notify` est 30 s, trop lente pour itérer ; 1 s garde le rechargement sous deux secondes sans relire en boucle un disque distant | 100 à 60 000 | ms | user | immédiat | — |
| `shader_build.tools.slangc` | chemin | vide : la règle commune avec l'outillage (§3.11, `find_slangc`) : ce réglage s'il est rempli, sinon la variable `T3DD_SLANGC`, sinon le chemin du système ; un chemin relatif se lit depuis la racine du dépôt ; la machine de mesure a `slangc` sous `~/.local/bin`, une autre ailleurs | — | — | user | immédiat | — |
| `shader_build.tools.cargo_gpu` (et `spirv_cross`, `spirv_val`, `metal`, `metal_tt`, `sodb`) | chemin | vide : ce réglage s'il est rempli, sinon le chemin du système, par la même recherche (`programs_on_path`) ; aucune variable propre | — | — | user | immédiat | — |
| `shader_build.key.release_seed` | chemin | vide : aucune préparation de livraison n'est signée tant que le projet ne nomme pas sa graine de livraison (un fichier de la machine de préparation, hors du dépôt, mêmes droits exigés que la graine de développement) ; refus `shader_build.release_key_missing`, jamais la clé de développement à sa place (§3.11) | — | — | user | au build | — |
| `shader_build.slang_version` | texte | la version épinglée par le projet : 2026.24 à cette date (§8) | — | — | project | au build | — |
| `shader_build.rust_gpu_version` | texte | la version épinglée : 0.11.0, avec sa chaîne `nightly-2026-08-15` (§3.2) | — | — | project | au build | — |

Aucune valeur par niveau de rendu : les niveaux changent des valeurs d'axes, toutes à l'inventaire.

**Constantes gardées en dur**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| version du format de paquet (`PACKAGE_FORMAT_VERSION`) | entier | identifiant de format |
| taille des empreintes et de la signature | 32 et 64 octets | BLAKE3 (`ContentHash`, `CONTENT_HASH_BYTES`), Ed25519 |
| valeurs d'axes d'une variante | 64 bits | forme de `AxisValues` ; une recette qui les dépasse est refusée |
| règle de disposition | scalaire | invariant partagé par le shader et Rust |
| plancher absolu de la tolérance des cibles flottantes (§3.9) | 2⁻¹⁴ | le plus petit flottant normal de 16 bits, une propriété du format ; seul l'écart relatif au-dessus (`shader.check.branching_tolerance_relative`) est un réglage |
| version de la table signée (`SIGNED_TABLE_VERSION`) | 1 | identifiant de format, partagé avec les frontières (§3.10) |
| convention de liaison | ressources 0, échantillonneurs 1, données poussées 2 | invariant partagé avec la frontière (`gpu.md` amendement 65 ligne 4 (c)), écrit une fois dans `t3dd_binding.slang` (§3.7) |
| forme du bloc des données poussées | mots de 32 bits, vecteurs de deux ou quatre alignés sur leur taille, sans vecteur de trois, tableau ni structure imbriquée | la seule forme commune aux quatre règles de disposition (§3.7) |
| tables « capacité SPIR-V → nom de chemin » et « bit de `SFI0` → nom de chemin » | — | identifiants de formats écrits par Khronos et Microsoft ; une entrée inconnue est refusée, jamais devinée (§3.4) |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| Réglages `shader.*` et `shader_build.*` | lignes de la fenêtre Réglages | `t3dd_editor` (générique) | `shader-L1`, `shader-build-L1` (déclarations) | `setting.get`, `setting.set` |
| Préparation, pipelines (champs de `shader` joints à ceux de `gpu` par l'identifiant), replis | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader.status`, `shader.prepare.status`, `shader.pipeline.list`, `gpu.pipeline.list`, `shader.fallback.list` |
| Erreur rattachée à la ligne, état « en compilation », surveillance en repli | diagnostic du fichier | `t3dd_editor` | `editeur-shaders` | `shader_build.service.status`, `shader_build.cancel`, événements `shader.reload.*`, `shader_build.service.watch_fallback` |
| Budgets et coût des axes | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader_build.variants.list` |

Rien n'est accessible uniquement par ces vues.

