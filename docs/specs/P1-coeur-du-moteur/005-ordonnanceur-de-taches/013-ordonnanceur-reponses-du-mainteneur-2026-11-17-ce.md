# ordonnanceur — Réponses du mainteneur (2026-11-17) : ce qui a changé, et où (partie 1/2)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Le design reste `SOUMIS` : il sera représenté avec les résultats de ses bancs préparatoires
(DEC-107). Les `[à mesurer : …]` sont inchangés ; aucune mesure n'est faite ici.

| Réponse | Sections touchées |
|---------|-------------------|
| Q1, DEC-108 : cœurs lents au fond, rapides à l'image ; un cœur au fond sur une machine de cœurs égaux ; tous chargent quand aucune image n'est en calcul | aucune : c'est déjà le design (§3.3, §3.13) |
| Q2, DEC-108 : garder la classe « interactive » du système pour les workers de l'image | §3.4 (rôles, « Poser ») ; §8 (techniques connues) ; §9 (`task.frame_class`) ; §11 ; §12 (règle de la partie A : le tourniquet n'est plus jamais pris par défaut, son chiffre est publié) |
| Q3, DEC-108 : prendre `gdt-cpus`, enfermée dans `t3dd_topology` | aucune : c'est déjà le design (§10, §14 `ordonnanceur-L0`) |
| Q4, DEC-108 : tous les cœurs rapides libres pour l'image, au moins la moitié de la machine | aucune : c'est déjà la règle de §3.3 |
| Le mainteneur basculera lui-même le mode basse consommation pendant la partie E de `prep-ordonnanceur` | §3.3 (table des sources) ; §12 (partie E) ; « Ce qui n'a pas pu être vérifié » |
| `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` point 26 : `ordonnanceur-L0` attend `core-L4` et `core-L5`, son manifeste nommant `t3dd_collections` et `t3dd_journal` | §14 |
| Lecture de conformité courte de `prep-ordonnanceur` : le placement selon la charge est une hypothèse tirée de l'essai à blanc, à confirmer par la partie A ; les chiffres de l'essai à blanc sont indicatifs (commit `79544ad`) et ne fondent aucune règle ; règles B et C recopiées telles que la demande les écrit | §3.4 (worker de service) ; §8 (techniques connues) ; §12 (B, B4, C) |
| DEC-116 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` Q1) : 120 pas par seconde par défaut | en-tête ; §3.9 (plafond de rotation à 120) ; §3.13 (budget d'un pas de fond, travail de fond entre deux pas, banc « fond » à 120) ; §3.20 (budget de lot à 120) ; §5 (coût d'une piste éveillée) ; §9 (`task.spin_before_sleep_max_fraction`, `task.batch_budget_fraction`) ; §12 (« pas vide », « fond », « inversion » à 120) ; risques ci-dessous |
| Découpage en lots revu avec `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` (décisions de l'agent qui conduit le chantier, points 5, 11 et 13 de son §4) : identifiants de lots de sa table ; `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` dans `t3dd_module`, au lot `core-L6` ; dépendances nommées par lot (`commandes-L1`, `L2`, `reglages-L1`, `L2`) ; `ordonnanceur-L0` n'écrit plus `[workspace.dependencies]` : la section « Scheduler » tombe, ses quatre clés sont écrites par la passe `core-L0b`, qu'il attend | §3.7 (tests) ; §10 (`atomic_refcell`) ; §12 (deux lignes) ; §13 (attendu de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, point 8 ; dernière lecture de conformité) ; §14 |

**Écarts au brief et aux designs reçus.**

- **Pas de portée** : le brief prévoit qu'« une tâche qui emprunte des données de l'ECS
  repose sur une bibliothèque qui garantit cette portée ». Ce design n'en prend pas (la
  seule qui conviendrait, `rayon-core`, prend des verrous et alloue) ; les nœuds
  parallèles atteignent le stockage par la part reçue à la liaison de leur graphe et
  des emprunts contrôlés sans attente, les sections exclusives par des nœuds exclusifs
  (§3.8). Coût : deux opérations atomiques par bloc et par lot, et une barrière par section
  exclusive, mesurés ; gain : aucune règle du projet enfreinte, les accès non déclarés
  attrapés dans tous les builds.
- **Niveau (b) du contrat des arènes de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` non offert** (conséquence directe) : le
  partage passe par `FrameBuffer`, `BlockOutput` ou `WorkerLocal`.
- **« Un worker par cœur physique » (T-CPU-4)** devient une règle sur les unités permises
  (§3.3) : la famille de frame a tous les cœurs rapides libres et au moins la moitié des
  unités, la famille de service le reste, au moins un. **« Affinité des threads
  critiques »** : **conçue sous Linux et Windows** (`task.pin_workers`, masque des niveaux
  rapides, §3.4), non mesurée faute de machine ; **écart sous macOS**, où aucun épinglage
  n'existe : remplacée par la classe, vérifiée par relecture, son effet mesuré
  (`prep-ordonnanceur` A).
- **Classes sous Linux et Windows** : seulement ce que `gdt-cpus` offre (gentillesse,
  priorité de thread) ; ni borne d'utilisation (`uclamp`) ni mode « Eco » de Windows, faute
  d'interface sûre (§10, « Frontières non Rust »). Sur ces systèmes, c'est l'affinité au
  niveau rapide qui oriente le placement, pas la classe.
- **Paramètres de la règle des workers en constantes** (§3.3) : une règle dérivée ne lit que
  des faits ; l'auteur règle les nombres, pas les parts.
- Le placement réel d'un thread critique n'est **pas garanti** (EX-6) : il est demandé,
  vérifié, mesuré, jamais imposé.

**Risques, et comment ils se lèvent.**

- `gdt-cpus` est jeune : si elle déçoit, le remplaçant est une crate-frontière de quelques
  appels, dossier DEC-083 à faire alors ; rien d'autre ne bouge (tout est dans
  `t3dd_topology`).
- **Ce qui ne se mesure qu'ailleurs** (DEC-105, point 4) : la lecture des quotas et masques
  sous Linux, la capacité des niveaux sous Linux, les groupes de processeurs et les objets
  de travail sous Windows, les fils matériels, les machines à trois niveaux. Tout est
  conçu, joué par le test de la règle sur des topologies injectées, et **non mesuré** ; la
  CI compile les chemins Linux et Windows. **Windows au-delà de 64 processeurs** : la
  bibliothèque standard peut sous-compter ou sur-compter (documentation de
  `available_parallelism`), un objet de travail peut limiter le processeur sans que le
  moteur le lise : risque écrit, à reprendre avec une machine de ce type.
- Le coût des emprunts dépend de la taille des blocs de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (64 Kio retenus) ; l'emprunt du
  magasin se prend une fois par nœud par défaut (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) ; si le banc « emprunts » lit encore
  un coût au-delà du bruit (DEC-130, sans seuil relatif), les emprunts de blocs se prennent par
  groupe de blocs contigus.
- Le surcoût des barrières : au moins six nœuds exclusifs par pas dans la forme de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
  (1, 4, 6, 8a, 8b, 10, plus les systèmes `exclusive`). Quand
  rien de parallèle ne les sépare (ou que les plans sont nuls), ils s'enchaînent sur un même
  worker (§3.7) ; quand du travail les sépare, chacun coûte une barrière (≤ 5 µs au p50
  proposé). Le coût d'un pas vide n'est pas connu : `bench/ordonnanceur`, « pas vide », le
  mesure. S'il dépasse 25 µs de CPU, le repli de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (fusion à la compilation) reste
  possible sans rien changer ici.
- L'enchaînement garde un worker sur une suite de nœuds exclusifs : si une section exclusive
  est longue, les autres participants dorment pendant ce temps. C'est le prix de toute
  barrière ; il est visible par nœud (`task.node_timing`) et c'est à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` de
  garder les sections courtes.
- Placement sous charge : les classes ne sont qu'une intention ; `prep-ordonnanceur` A le
  chiffre ; le découpage en lots (au moins quatre par participant) limite l'effet d'un
  worker lent.
- La file globale `ArrayQueue` cède le processeur sous forte dispute : mesuré (C3), repli
  écrit (§10).
- Une file sans verrou écrite chez nous peut cacher une erreur d'ordre mémoire : elle suit la
  forme prouvée de Lê et al., et ses tests passent sous un vérificateur de modèle. L'essai
  `r1-essai` a déjà trouvé une course d'ordre (décompter un nœud après avoir libéré ses
  suivants, alors que le nœud final réarme le graphe) : la règle « décompter, puis libérer »
  est écrite en §3.7 et a son test (§12).
- Un pas de fond qui ne rend pas la main dans son budget retarde le début d'une étape : il
  est nommé (`task.step_overran`), et le banc « fond » tranche le défaut (§3.13).
- **120 pas par seconde** (DEC-116) : les budgets qui suivent la période sont deux fois plus
  courts qu'à 60 (lot et pas de fond : 0,52 ms ; plafond de rotation : 33 µs). Un travail de
  fond qui ne sait pas rendre la main en 0,52 ms dépasse plus souvent, et passe plus tôt à la
  famille de service (`task.step_overruns_before_demotion`) ; un plafond de rotation sous le
  p99 d'un réveil ferait s'endormir des workers juste avant le travail. Les deux se lisent
  dans les bancs (« fond », partie B), qui mesurent à 120 ; la règle de chaque réglage dit le
  repli.
- Un thread qui occupe un cœur sans le déclarer (§3.19) fait déloger un worker de frame :
  la déclaration est un champ obligatoire de `DedicatedSpec` et de l'attache, sans défaut.
- **Un processus bridé par le système** (macOS : plafond de classe d'un processus lancé en
  arrière-plan ou par une commande comme `taskpolicy`) garde ses cœurs
  disponibles, donc ses nombres de workers, mais ses threads tournent plus bas que demandé.
  La relecture de classe ne suffit pas (mesuré, A5, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : sous les deux plafonds, les workers
  relisent « interactive » alors que leur vitesse tombe ; seul le thread principal relit « utility », et
  seulement sous `-c utility`) : la **sonde de vitesse** le voit (`cpu.throttled`, `task.throttled`), sauf
  un lancement déjà bridé sous `-b`, limite écrite (§3.25 point 3) ; le moteur le dit et ne réduit pas ses
  workers pour autant en P1.
- **Quota arrondi au-dessus** (§3.3) : quand les deux familles travaillent ensemble, un
  conteneur limité à 2,5 processeurs dépasse son quota et le système le freine jusqu'à la
  période suivante ; conçu sous Linux, non mesuré.
- **Masque d'affinité sous Linux** : lu sur le thread de démarrage, avant toute pose par le
  moteur ; si un autre code du processus a changé le masque de ce thread avant, la lecture
  est fausse ; conçu, non mesuré.

**Attendu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, et ce que ce design lui répond** :

1. `WorkerArena`, `TaskScratch<'t>`, `end_stage`, `trim_requested_epoch` (§6.1, §6.4) : tels
   quels ; niveau (a) honoré, niveau (b) non offert (§3.16).
2. `CacheAligned<T>`, `BoundedQueue<T>` sur `u64` : tels quels.
3. `register_current_thread` du journal : appelée par chaque thread créé ou attaché.
4. La ligne de cache et la page lues une fois par `t3dd_alloc` et passées à
   `read_topology`.
5. `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.8, « Lecture d'une clé du système » : aucune crate-frontière demandée ici.
6. `PrepareContext` donne l'accès à l'ordonnanceur pour les tâches propres du module ;
   `StopContext` ferme ses voies et retire ses minuteurs ; `StartOutput` porte ses nœuds
   (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` les assemble en `GraphSpec`).
7. **`start` en deux temps** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `428e254`) : `prepare` des modules d'un même rang en
   parallèle, en tâches en boîte de bande `Deferred`, avec l'attente coopérative de la façade
   au démarrage (rôle `Participant`) ; `install`, `stop`, `trim`, `settings_changed` en nœuds
   exclusifs du lot de service de la piste (§3.12) : **accepté** (§2).
8. La façade crée le `Scheduler` à partir de `SchedulerConfig` et de `CpuTopology`, avant
   tout module, l'arrête en dernier, et lui transmet à la frontière les changements de
   réglages et de topologie (`Scheduler::apply`, §3.15).
9. DEC-105 touche aussi `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : ce design lui fournit `CpuTopology` (unités permises,
   maximum) pour qu'il tire la taille des arènes par worker d'une règle et pas d'un nombre.

**Attendu de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, et ce que ce design lui répond** :

1. `BackgroundRunner` : **accepté** ; `JobRunner` l'implémente, avec `should_yield` et
   `JobStep::Continue` ; un travail écrit en pas peut aussi tourner sur les workers de frame
   entre deux étapes (§3.13).
2. Threads `t3dd-link-*` : **accepté** ; `spawn_dedicated` avec `class: Economy`, une pile
   réglée, `occupancy: Sleeping`.
3. Réveil de la boucle en pause : c'est la poignée de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; le conducteur ne dort
   jamais dans l'ordonnanceur.
4. `CommandSender` : **remplacé** par le tour d'accord — les commandes qu'un système envoie
   voyagent dans les tampons différés du système (`DeferredWriter` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), avec la clé
   d'ordre de ses changements ; plus de `FrameBuffer` par participant ni de `WorkerLocal` pour
   cela. Ce design n'y est pour rien d'autre que le rang de nœud et de bloc qu'il donne.
5. **`task.*` déclarées par `t3dd_tasks`** : proposé — `t3dd_tasks` dépend de
   `t3dd_command` et de ses macros, pour déclarer `task.*` et implémenter
   `BackgroundRunner` ; aucun cycle tant que `t3dd_command` ne dépend pas de `t3dd_tasks`,
   ce que son §14 confirme : **accordé** (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.2, et sa réponse 5).
6. Les codes d'erreur du domaine `task` (§4) entrent dans la liste fermée.

**Attendu de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§13, `dca7ceb` puis `5734fe3`), et ce que ce design lui répond** :

1. Systèmes en nœuds `'static`, rang de plage donné par le graphe, stockage prêté par
   le contexte : **accepté sous une forme précisée** — chaque nœud de système tient sa
   part de stockage (`StorageShare`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `15dd586`) depuis la liaison de son graphe (c'est la forme B de
   `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9, prise au nœud plutôt qu'à la boucle des workers : aucune tâche n'a à la
   copier, et la boucle n'a pas à connaître le monde) ; le contexte donne le rang du nœud
   et la plage de blocs (§3.7, §3.8) ; **aligné** par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`dca7ceb`, §3.9).
2. Graphe d'une phase construit depuis `SystemDecl`, `conflicts` du monde, ordre de
   déclaration à défaut, rangs comme versions : **accepté** (§3.7, `NodeRank`) ; le rang
   change avec la version du graphe, quand le graphe est recompilé.
3. `task.access_conflict` avec les deux noms ; aucun nœud ne tourne pendant l'application
   des changements différés : **accepté** ; l'application est encadrée par les barrières
   « plan d'application » et « entités et journal » (§3.8).
4. Plages stables, même worker pour la même plage, groupes de quatre cœurs :
   **refusé pour macOS** (sans épinglage, un worker n'est lié à aucun cache) ; les blocs,
   eux, sont stables ; `task.range_affinity = seeded` proposé et mesuré sous Linux et
   Windows (§3.7).
5. Portée sûre sans allocation : **non offerte en P1** ; la forme A de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` reste
   fermée tant qu'aucune bibliothèque mesurée ne l'apporte.
6. Arène de tâche, systèmes `exclusive` hors des étapes parallèles : **accepté** ; un système
   `exclusive` devient un **nœud exclusif** du graphe (§3.7), qui reçoit `&mut World` par
   l'entrée.
7. Mode de test qui mélange l'ordre : **accepté**, `task.test.shuffle_seed` (§3.7).
8. `atomic_refcell` : **déclarée par la passe `core-L0b`** de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (une seule fois),
   et reprise par `ordonnanceur-L0` (les deux crates en dépendent :
   `t3dd_tasks` pour `WorkerLocal`, `BlockOutput` et l'emprunt de l'entrée).
9. Le contrat de §3.18 (ce que `WorkerLocal` a le droit de porter) entre dans la
   documentation de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` pour les systèmes qui réduisent : **fait** par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9.
10. **Champ facultatif du plan : le nombre de lignes occupées** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9, §13) :
    **accepté** (rien chez `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` n'en dépend, rien ici ne l'exige). `WorkPlan { blocks, rows: Option<u32> }`. L'ordonnanceur s'en sert pour
    l'estimation de §3.20 : le coût d'un bloc vaut le coût par ligne appris aux exécutions
    précédentes (quand `task.node_timing` est allumé) fois `rows ÷ blocks`, ce qui réduit le
    nombre de blocs par lot d'un nœud lourd et évite de couper un nœud presque vide (quelques
    lignes dans des blocs partiels) en lots qu'il ne vaut pas la peine de voler. Sans le
    champ, rien ne change. Que ce poids inégal pèse : `prep-ecs` partie E le dit.
11. **La ligne du compteur d'emprunt d'un magasin** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §13, risque) : chaque lot prend
    l'emprunt partagé du magasin, une opération atomique sur une ligne que tous les lots du
    même type touchent ; à `p` participants et 4 lots par participant, 4p opérations par nœud,
    qui font passer la ligne d'un cœur à l'autre. **Réponse : sur mesure, avec le mécanisme
    offert dès maintenant.** Ce design donne à tout nœud parallèle une **ouverture** et une
    **fermeture** par exécution, sans coût de plus : le **plan** est déjà appelé une fois par
    exécution, par un seul worker, avant tout lot (§3.7) ; `FrameTask::finish(&self)`
    (défaut : rien) est appelé une fois, par le worker qui finit le dernier lot, avant que les
    suivants soient libérés. `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` peut donc prendre l'emprunt du magasin au plan et le
    rendre à `finish` (un compteur, pas un garde : un garde ne traverse pas deux workers en
    Rust sûr) le jour où `prep-ecs` Q-ECS10 ou le banc « emprunts » le trouve au-delà de 1 %
    du temps d'un système, par un amendement de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` seul. Pourquoi pas tout de suite :
    à 8 participants, 32 opérations réparties sur la durée d'un nœud ne se voient pas
    (≈ 100 ns chacune au pire, en parallèle) ; le compteur au nœud enlève le filet de sécurité
    par lot, et ce filet attrape les accès non déclarés. Sur une machine de 64 cœurs et plus,
    la mesure décidera. **Complété par le tour d'accord de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`5734fe3`)** : la même
    ligne porte la version du type, écrite seulement si une ligne a vraiment changé. Le
    rappel « fin de nœud » **existe déjà** : c'est `FrameTask::finish`, appelé une fois par
    exécution sur le thread qui finit le dernier lot, avant la libération des suivants.
    Son coût : un appel indirect par exécution de nœud (quelques nanosecondes), rien par lot ;
    un nœud qui ne s'en sert pas a la méthode vide par défaut. Un lot qui a changé une ligne
    le note dans un `WorkerLocal<bool>` (ou-logique, réduction exacte, §3.18), et `finish`
    écrit la version une seule fois. **Attend la mesure** : `prep-ecs` Q-ECS10, puis le banc
    « emprunts » de `bench/ordonnanceur` (part du temps d'un système passée sur cette ligne, à
    1, 8 et, par participants forcés, 64 lots par nœud) ; au-delà de 1 %, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` passe à la
    prise au nœud par son propre amendement. **Dépassé** : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9 a fait de la prise au
    nœud le défaut (seconde passe, T-ECS-1), et DEC-130 retire le seuil de 1 % : le banc ne lit
    plus qu'un coût au-delà du bruit (amendement du 2026-11-19).
12. **`BlockOutput<T>` construit par le monde et rangé dans son stockage partagé** : **accepté tel
    quel** — le type ne dépend pas du `Scheduler`, n'importe qui le construit hors d'une
    frame ; celui qui le tient le possède ; la remise à zéro est le `begin` fait à une barrière
    (un nœud exclusif, ou le plan de l'écrivain) ; la croissance au-delà de la capacité
    demande `&mut`, donc une cellule du monde prise en exclusif à une barrière (§3.18).
13. **L'arène de tâche pour la table de travail de la propagation** (phase `react`) :
    **accepté** — `TaskContext::scratch()` prête le `TaskScratch<'t>` du participant (niveau (a)
    de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.1, §3.16) ; la table vit le temps de la tâche, ce que `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` demande
    (« fin de la tâche ») ; ce qui doit survivre à la tâche va dans le `BlockOutput` de la
    propagation.
14. **`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `15dd586` : la part de stockage.** Un nœud parallèle ne tient plus la
    possession partagée elle-même mais une `StorageShare` opaque, sans `Clone` : **accepté**,
    avec la suite en trois temps de §3.7 (compilé, lié, installé). Les parts se prennent au
    temps 2, à la liaison du graphe, dans le lot de service, hors d'un pas : le nœud la reçoit
    par `FrameTask::bind(&mut self, binding: &mut dyn Any)`, en retrouvant la
    `StorageBinding` que S6 ou S2 a obtenue par `World::storage_binding()`, et en y prenant sa
    part par `StorageBinding::share()`. Ce design ne voit jamais le stockage : il ne connaît que
    `dyn Any` (§3.7, §4).
15. **`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `15dd586` : le nombre de déplacements d'un nœud de magasin dans son plan**
    (`WorkPlan { blocks: 1, rows: Some(déplacements) }`, `ecs.apply.parallel_min_moves`
    retiré) : **accepté**, avec la règle de §3.20 — un nœud d'un seul bloc n'est jamais
    coupé ; les nœuds de magasin prêts ensemble sont gardés par le worker qui les libère,
    sans réveil, tant que leur coût estimé (déplacements × coût par ligne appris sur cette
    machine) reste sous `task.wake_worth_ratio` fois le réveil étalonné ; au-delà, ils sont
    répartis. Aucun seuil n'est supposé d'une machine.
16. **`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `15dd586` : l'étalonnage au démarrage des deux formes de propagation** : il
    se fait **à côté** du mien, pas par lui (le mien mesure le coût d'un réveil, le sien un
    coût de calcul par nœud), mais il passe par l'ordonnanceur pour tourner **là où la
    propagation tourne** : une tâche de fond en pas avec `TaskTraits { family:
    Some(Family::Frame) }`, que seuls les workers de frame prennent, entre deux exécutions
    (§3.13) — au démarrage, avant le premier lot, et à chaque `task.topology.changed`. Sur
    une machine à deux niveaux, un worker de service la mesurerait sur un cœur lent et le
    choix serait faux. **Accepté**, avec ce champ ajouté à `TaskTraits` (§4).

**Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§13 et §3.5 à §3.7), et ce que ce design lui répond** :

1. **Lot possédé** : **accepté** dans la forme commune de §3.8 — le monde (et la file de
   commandes datées, l'emplacement de frame) part par `run_graph_owned`, revient aussitôt
   par le `CompletionPort` avec le `RunReport`, **même en cas de faute** ; les sections
   exclusives sont des nœuds exclusifs ; n pas se jouent par réarmement, sans repasser par
   le conducteur. La suite des barrières d'un pas est **tranchée** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, dix
   nœuds, au moins six exclusifs depuis le compte corrigé du 2026-11-19 ; §3.8 ici). Le port : **inscrit une fois, en possession partagée**
   (`register_port(Arc<dyn CompletionPort>) -> PortId`), pas en `&'static` (§3.8).
2. **Le conducteur n'est pas un worker** : accepté ; rôle `Conductor`, non compté par la règle.
3. **Sa classe** : `Critical`, posée et relue.
4. **Bilan d'une exécution** : `RunReport` ; « quelque chose a changé ? » et la plus proche
   échéance remontent par le nœud de bilan, qui a `&mut` sur l'entrée : plus besoin de
   `WorkerLocal` pour cela.
5. **Panique** : en développement, `RunOutcome::Failed { node, code }`, entrée rendue ; dans
   un build livré, abandon du processus.
6. **Qui possède quoi** : accepté (§3.7).
7. **Point de service** : accepté sous la forme du tour d'accord — le conducteur ne fait que
   décider ; tout le travail de service passe dans le **lot de service** de la piste
   (`run_graph_owned`, entrée : les mondes rentrés, les modules prêtés, le registre ; graphe
   de six nœuds de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `425f3ad` §3.8 : S1 registre des réglages ▪, S2 commandes
   globales ▪, S3 modules ▪, S4 projection de scène ▪, S5 vidage des caches, un nœud parallèle par
   magasin puis un nœud exclusif pour les modules, S6 installation ▪) ; tout graphe est compilé, lié, puis installé (§3.7) : le
   graphe de pas est lié et installé par S6, le graphe de service lié par S6 (S2 à la
   naissance d'une piste) et installé par le conducteur entre deux lots de la piste, par le
   mécanisme sans verrou de §3.7 ; la capacité du port de fin de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` vaut
   `frame.tracks.limit` + 1 (une piste n'a qu'un lot en vol), ce que ce design n'a pas à
   connaître : un port est une file à son propriétaire ; la relecture de la topologie est une tâche de service posée
   au plus toutes les `task.topology.reread_interval_ms`, à un cycle qui a lieu de toute
   façon (§3.12, §3.15).
8. **Bande de chaque étape** : `Urgent` pour la préparation de l'image, `Frame` pour la
   simulation, et un lot de pas en `Urgent` quand la phase est verrouillée sur les images :
   **accepté par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** (§3.5).
9. **`prewake`** : offert ; délai égal à la rotation étalonnée : **accepté par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`**.
10. **Plans des racines évalués chez le conducteur** : **retiré** (refus de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, que ce
    design suit) : la racine d'un pas est un nœud exclusif qui a toujours du travail ; le
    conducteur pose une tâche de départ et n'évalue aucun plan (§3.7) ; un lot vide coûte un
    réveil, et une piste immobile s'endort.
11. **La période d'image visée** : définie et transmise par le conducteur,
    `Scheduler::set_target_frame_period` (§4) : **accepté**. Les budgets de lot, de pas de
    fond et le plafond de rotation en sont des fractions (§9).
12. **L'emplacement de frame** : reste dans l'entrée possédée ; les tâches de publication
    écrivent dans une `BlockOutput` tenue depuis la construction, que le nœud de bilan
    échange : **accepté** (§3.8).

**Demandé par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`55080b6` puis `104e545`, §3.7 et §13, « Transmis »), et la
réponse** :

- (a) **Terminer l'exécution avant les nœuds restants** (une pause appliquée au pas k) :
  **accepté**. Tout nœud exclusif peut rendre `ExclusiveOutcome::EndRun` ; c'est une barrière,
  donc rien n'est en vol et rien n'est à défaire ; l'entrée revient avec
  `RunOutcome::Ended { node, steps_completed }` (§3.7). Un essai compilé montre que la forme
  s'écrit en Rust sûr et tourne (essai, pas une mesure) ; le test « fin anticipée » (§12) la
  vérifie. Le repli de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (« pas annulé » et barrières à vide) n'est donc pas
  nécessaire.
- (b) **Nœuds exclusifs enchaînés sur le même worker, sans sommeil** : **accepté, et plus
  large que la demande**. Garanti : quand tous les nœuds parallèles entre deux nœuds
  exclusifs ont un plan nul — qu'ils existent ou non —, le worker qui finit le premier
  exécute le suivant par son emplacement de suite, sans file, sans réveil, sans vol possible ;
  le réarmement fait de même avec la racine du pas suivant ; un lot de n pas vides coûte un
  seul réveil (§3.7) ; un essai compilé montre que la forme s'écrit en Rust sûr et tourne
  (essai, pas une mesure). Ce que
  `bench/ordonnanceur` mesure pour trancher, partie « pas vide » (§12) : le CPU de tous les
  threads par pas où rien ne change sur le graphe du pas de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, contre le seuil de
  25 µs, avec l'enchaînement puis sans (`task.chain_exclusive`), à 1, 2, 4, 8 et 12
  participants ; et, partie « barrière », le surcoût d'une barrière précédée de travail
  parallèle (≤ 5 µs au p50). La fusion à la compilation (repli de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) n'est pas
  retenue : elle ne couvre pas les plans nuls d'un pas, et elle efface le nom de chaque
  section dans les bilans (§11).
- (c) **Table de graphes qui grandit hors exécution, deux graphes par piste** : **accepté**.
  Plus de `task.max_graphs` ; `task.graphs.initial` et des segments doublés, alloués par la
  tâche de compilation, qui ne bougent jamais ; garde `task.graphs.limit`, changeable à
  chaud ; limite de structure 16 384 graphes vivants (format de la `TaskRef`, §3.5, §3.7).
- (d) **`frame: FrameIndex` remplacé par la base de versions de la piste** : **accepté**.
  `run_graph_owned(slot, band, version_base, input, port)` ; la base avance du nombre de
  nœuds à chaque réarmement, `RunReport::version_base_end` la rend (§3.7).
- (e) **`set_target_frame_period`** : **accepté** (§4, §3.13, §3.20).

**Attendu de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§13), et ce que ce design lui répond** :

1. Tâches de fond pour lire, analyser, écrire les fichiers : **accepté** (`JobRunner`, en
   pas).
2. **Faits** : `CpuTopology` par niveaux, quel qu'en soit le nombre, avec unités disponibles
   et maximum, caches par niveau, quota, mode d'énergie et état thermique : **fournis** par
   `t3dd_topology` ; **ils changent en marche** : la relecture (tâche de service, §3.15) pousse
   au registre chaque fait changé, le registre recalcule les seuls défauts `derived(…)` qui le
   lisent : **accordé** (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6). **Un fait de plus, demandé ici** :
   `cpu.occupied_units` (threads du moteur déclarés `DuringFrame`, §3.19), fourni par
   `t3dd_tasks`, change en marche quand un tel thread naît ou s'arrête ; il vaut 0 en P1, et
   la règle des workers le lit (§9) : **accordé** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `0ccf7b2`, §3.6). Il ajoute
   `memory.allowed_bytes` et `memory.pressure` (ce design ne les lit pas) et la règle « une
   baisse de moyens s'applique tout de suite, seule une hausse attend
   `setting.fact_settle_ms` », que §3.15 suit.
3. Ses réglages déclarés par `t3dd_tasks` lui-même : **accepté** ; chaque réglage porte
   `machine = none` avec sa raison, ou un défaut `derived(fonction, reads = [faits])` ; les
   budgets qui dépendent d'une cadence sont des fractions de la période d'image visée ; la
   portée « moteur » n'est plus listée comme une source (§9).
4. **Dépendance** `t3dd_tasks` → `t3dd_settings` : **accordée** (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §13).
5. **`task.topology.override` retiré** au profit des faits donnés de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
   (`setting.facts_override`, `--fact`, `setting.fact.simulate`, `writer = author`) ; la
   façade construit `CpuTopology::from_description` à partir d'eux ; `task.topology.plan`
   reste, en lecture seule (§3.21) : **accepté**.

**Attendu de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`26b08a8`, §13), et ce que ce design lui répond** :

1. **Tâches de service `'static` qui possèdent leurs tampons**, rendent leurs résultats par une
   file de fin, et **tâches déclarées bloquantes** (lecture et écriture de fichiers) :
   **accepté** (§3.12) ; les bloquantes ne tournent que sur la famille de service, au plus
   `task.service.max_blocking` à la fois, les autres attendent leur tour dans la file sans
   occuper de worker.
2. **Annulation d'un travail de fond** : **accepté** — `JobHandle::cancel()` et `job.cancel`
   posent un drapeau, lu par `is_cancelled()` entre deux pas ; délai au plus un pas ; un
   travail qui n'a pas commencé est retiré sans tourner (§3.12).
3. **Nombre de workers de service lisible, et l'événement qui dit qu'il change** :
   **accepté** — `Scheduler::worker_counts()`, `task.worker.list`, `task.workers.changed`
   (anciens nombres, nouveaux, cause) (§3.12).
4. **Ce qu'un décodage de scène doit respecter pour que les workers de frame le prennent
   quand aucun pas ne tourne** (question du tour d'accord) : écrit en pas reprenables, chaque
   pas s'arrête quand `should_yield()` le dit (consulté à chaque objet ou à chaque millier
   d'octets), aucune attente bloquante (les octets sont lus avant, par une tâche bloquante de
   la famille de service), entrées et sorties possédées, aucun monde touché (la projection
   passe au lot de service), annulation lue entre deux pas. Le budget d'un pas est une
   fraction de la période d'image visée (défaut un seizième). Un travail qui dépasse trois
   fois de suite est rangé à la famille de service jusqu'à sa fin (§3.13).

**Questions pour le mainteneur** (recommandation en premier ; pour chacune, ce que le choix
change pour l'auteur d'un jeu ; les quatre premières sont tranchées le 2026-11-17, la réponse suit
chaque question, telle qu'elle a été posée ; les questions 5 à 7, nées des mesures de
`prep-ordonnanceur`, **ne sont plus des questions depuis le 2026-11-19** : chacune se tranche par la
mesure, selon une règle déjà décidée (DEC-130, DEC-083, DEC-086), et devient un point « à trancher par
la mesure » avec son défaut — TM-8, TM-5 et TM-1 en tête de ce §13. Leur texte est gardé pour
l'histoire. **Aucune question ne reste ouverte au mainteneur dans ce design** ; deux points lui
reviendraient seulement si leur mesure le déclenche : un dossier d'`unsafe` pour le réveil (TM-5) et un
surcoût de la panique attrapée hors du bruit (TM-12, DEC-204)) :

1. **Les cœurs que le moteur garde pour le travail de fond** (chargement, sauvegardes,
   travaux longs). (a) **recommandé** : sur une machine à cœurs rapides et lents, les cœurs
   lents font le travail de fond et les rapides font l'image ; sur une machine où tous les
   cœurs sont pareils, un seul est réservé au fond (un sur seize au-delà) ; et **quand aucune
   image n'est en calcul — un écran de chargement, par exemple — tous les cœurs chargent** ;
   (b) les cœurs lents aident aussi l'image dès le départ ; (c) toujours une part fixe de
   cœurs réservée au fond. *Pour l'auteur d'un jeu* : avec (a), l'image reste régulière et
   un chargement utilise toute la machine ; (b) peut donner quelques images par seconde de
   plus dans les scènes très chargées, au risque d'images moins régulières ; (c) charge plus
   vite pendant le jeu mais calcule l'image avec moins de cœurs.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Les cœurs lents font le
   fond et les rapides l'image ; quand aucune image n'est en calcul, tous les cœurs chargent.
2. **(À poser seulement si `prep-ordonnanceur` A le trouve meilleur) Une priorité fixe pour
   les workers de l'image.** (a) **recommandé** : garder la classe « interactive » du système,
   qu'il sait placer et économiser ; (b) passer à la priorité fixe, que le banc aurait
   trouvée plus rapide, en sachant qu'elle retire ces threads du système de classes pour
   toujours. *Pour l'auteur d'un jeu* : (b) peut donner des images un peu plus régulières
   sous forte charge, mais le système ne peut plus ménager la batterie ni la chaleur pour
   ces threads.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi, sans attendre le banc.
   Les workers de l'image gardent la classe du système ; la priorité fixe reste un réglage que
   l'auteur peut choisir, jamais le défaut.
3. **Une bibliothèque jeune pour lire la machine et dire au système quels threads sont
   importants** (`gdt-cpus`, un an et demi d'existence). (a) **recommandé** : la prendre, enfermée
   dans une seule crate, remplaçable par quelques lignes à nous si elle déçoit ; elle nous
   donne aussi la lecture des machines Linux et Windows ; (b) écrire tout de suite ces
   lignes nous-mêmes, dans une crate-frontière (du code que le compilateur ne vérifie pas,
   alors qu'une solution vérifiée existe : DEC-083 le déconseille). *Pour l'auteur d'un
   jeu* : rien ne change dans ce qu'il écrit ni dans ce que son jeu fait.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. `gdt-cpus` est prise,
   enfermée dans `t3dd_topology`, remplaçable si elle déçoit.
4. **La part de la machine que le jeu prend pour calculer l'image.** (a) **recommandé** : par
   défaut, tous les cœurs rapides qui ne sont pas déjà pris, et au moins la moitié de la
   machine, sur quelque machine que ce soit (sur un ordinateur comme celui du mainteneur :
   8 cœurs pour l'image et 4 pour le fond ; sur un PC de 16 cœurs égaux : 15 et 1) ;
   (b) laisser systématiquement un cœur rapide libre pour le reste de l'ordinateur (l'éditeur
   à côté, un navigateur). *Pour l'auteur d'un jeu* : (a) donne toute la puissance au jeu ;
   (b) garde la machine plus réactive pour ce qui tourne à côté, au prix d'environ un
   huitième de calcul en moins sur un ordinateur comme celui du mainteneur. C'est un réglage
   dans les deux cas, et le joueur peut le changer : la question porte sur le défaut.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a), conseil suivi. Par défaut, l'image
   prend tous les cœurs rapides libres, et au moins la moitié de la machine ; le joueur peut
   changer ce réglage.

