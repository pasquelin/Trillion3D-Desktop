# editeur-reglages — amendement 6, suite 2
Index : [editeur-reglages.md](001-editeur-reglages-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

**Alternatives rejetées.**

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Lier les déclarations `dev.*` à l'éditeur et les passer à son hôte | aucune commande neuve | le moteur ne dépend jamais de l'outillage ; l'hôte écrirait le fichier **du projet ouvert**, que l'outil ne lit pas ; ces déclarations entreraient dans un éditeur livré |
| Déplacer les déclarations dans une crate du moteur, liée par `xtask` et par l'éditeur | une déclaration liée des deux côtés | la même erreur de fichier ; les déclarations nomment des constantes de `bench-runner`, hors de `crates/` |
| Un schéma écrit par l'outil, l'éditeur écrivant lui-même le fichier | pas de processus à chaque appel | deux vérités (DEC-072) |
| Un lien qui appelle l'outil à côté du registre (le premier brouillon) | plus simple à écrire | ni porte unique, ni relevé, ni parité (`commandes.md` §3.2.2) |
| Un transport né avec la fenêtre Réglages | il ne servirait que la page | un terminal ou un agent qui appelle `dev.*` fenêtre fermée n'aurait pas de transport |
| Un transport dans l'éditeur, un autre dans l'outil `t3dd` (le troisième brouillon) | chacun le sien, sans crate de plus | deux écritures du lancement, de l'attente, de l'arrêt et des codes (DEC-072) |
| Retirer les commandes inscrites quand le fil tombe | le catalogue dit toujours ce qui marche | une génération de plus et l'accord à redonner sur MCP pour des commandes identiques |
| Les appels dans une tâche bloquante de la famille de service de l'hôte | aucun fil de plus | un `cargo` (des minutes au premier appel) tiendrait une place que l'hôte garde pour ses commandes |
| Regarder l'enfant à intervalle (`try_wait` puis une pause) (le second brouillon) | une seule attente, sans second fil | un réveil par intervalle pendant tout l'appel, et une fin vue en retard ; l'attente sans récolte prévient au moment de la fin ; seul un gel venu du dehors demande une pause (point 6) |
| Sous Windows, attendre la fin de toute la tâche (`JobObjectChild::wait`, le quatrième brouillon) | l'appel finit quand plus rien de son arbre ne vit, sans dernier signal | elle sonde : `wait_on_job` regarde la tâche toutes les 100 ms (`RECHECK_INTERVAL`, `src/process_wrap/windows.rs` l. 267 et 285) ; l'attente du chef ne sonde pas, et le dernier signal arrête ce qui vit encore, comme sous Unix [5. 1] |
| Sous Windows, regarder l'enfant à intervalle, faute d'arrêt depuis un autre fil | aucune poignée partagée | `JobObjectHandle::terminate` est sûre et se partage entre fils (point 6) |
| Une seule voie pour les appels et les arrêts | un seul canal | un arrêt attendrait derrière des appels ; une annulation ne trouverait pas son appel |
| Lire les sorties de l'enfant par des tubes | aucun fichier | un enfant qui écrit plus que le tube ne tient attend qu'on le lise, pendant que le fil attend sa fin *[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `core.md` amendement 74, points 6 et 8 — ce rejet ne vaut plus que pour la sortie standard ; la sortie d'erreur passe par un tube lu sans arrêt par son propre fil (`provider-read`), si bien que l'enfant n'y attend jamais, et la fin d'un appel n'attend pas la fin de ce tube.]* |
| Les sorties dans le dossier de build du dépôt | un dossier ignoré par git | le dossier de build se règle (`CARGO_TARGET_DIR`) : le supposer serait faux ; le dossier temporaire du système se lit |
| Nettoyer le dossier temporaire par les processus vivants (numéro et heure de départ, la règle de l'amendement 43) | il effacerait plus tôt | une lecture des processus par plateforme pour un nettoyage ; la borne haute de l'échéance suffit, sans rien lire |
| Arrêter depuis un autre fil sous Unix, avec le numéro du groupe | l'échéance sans réveiller le fil du transport | un autre fil ne sait pas si l'enfant a déjà été récolté ; seul le fil qui récolte signale |
| `command.timeout` pour l'échéance | un code existant | il dit que le travail continue ; ici il est arrêté |
| Un champ `plans` dans le catalogue (le second brouillon) | l'essai à blanc dit par commande | la classe, déjà portée, le dit |
| L'attente commune dans `xtask` | elle y est déjà écrite (sur la branche `lot/outils-arret-par-heure-de-depart`) | hors de `crates/` : le moteur ne peut pas la lier |
| L'attente commune dans une crate du socle | une crate de plus évitée | les crates centrales refusent les fils (T-NON-64) et `std::process`, et un jeu livré les lie |
| L'attente commune dans `t3dd_platform` | une crate des services du système existe | elle entre dans les jeux livrés ; le contrôle d'un arbre de processus n'a rien à y faire |
| L'attente commune dans `t3dd_project` [4. m8] | un outil, que les jeux ne lient pas | aucun hôte ne la lie (`tools/crates.tsv`, `kind = "tool"`, `core.md` §3.2) : l'éditeur ne pourrait pas la prendre |
| Appeler directement le programme `xtask` construit | pas de départ de `cargo` à chaque appel | seul `cargo` sait si le programme est à jour, et où il est (point 4) |
| Arrêter le seul enfant (`Child::kill`) | une ligne | `cargo` lance `xtask`, qui lance d'autres programmes |
| Sous Windows, `win32job` (sur `windows` 0.62, déjà dans l'arbre) | sûre, sans seconde version de `windows` | l'enfant n'entre dans la tâche qu'une fois lancé : ce qu'il lance avant y échappe |
| Sous Windows, les objets de tâche par la crate `windows` directement | aucune crate de plus | ses fonctions sont `unsafe`, alors qu'une interface sûre existe (DEC-083) |
| Sous Unix, `process-wrap` aussi | une crate pour les deux | elle tire `nix`, une seconde liaison au système à côté de `rustix` ; la bibliothèque standard fait le groupe |
| Mêler les lignes `dev.*` aux pages existantes | moins de pages | DEC-315 ; une valeur du dépôt mêlée à celles du projet ouvert tromperait sur le fichier écrit |
| Cacher la page derrière un interrupteur « développeur » | moins de pages | le §11 rejette l'interrupteur qui cache des lignes ; la page n'existe que dans la construction qui la demande |
| Trouver le dépôt par un chemin gardé au build | aucune règle | le chemin de la machine qui a construit, faux ailleurs, et personnel |
| Écrire chaque ligne appliquée par son propre `dev.setting.set` | aucune forme à part | N écritures et N copies, la copie ne gardant que l'état d'avant la dernière |

Sources, vérifiées le 2026-12-12 (DEC-313). **Les pages de réglages réservés** : l'éditeur de code de
Microsoft cache ses réglages « avancés » de la recherche, sauf avec `@tag:advanced` ou
`workbench.settings.alwaysShowAdvancedSettings`, et marque « Experimental » ou « Preview » les réglages de
fonctions en essai (<https://code.visualstudio.com/docs/configure/settings>) ; JetBrains range les réglages
fins dans une page à part, « Advanced Settings », groupés par domaine avec une description chacun, que la
recherche atteint, clés internes comprises (<https://www.jetbrains.com/help/idea/advanced-settings.html>) ;
Blender montre une page « Developer Tools », cachée tant que « Developer Extras » n'est pas cochée, et une
rubrique « Experimental » de même (<https://docs.blender.org/manual/en/5.0/editors/preferences/interface.html>,
<https://docs.blender.org/manual/de/5.0/editors/preferences/developer_tools.html>,
<https://docs.blender.org/manual/en/4.4/editors/preferences/experimental.html> ; ces pages refusent la
lecture directe, lues par les extraits du moteur de recherche) ; l'éditeur étudié : les réglages de son outil
de compilation dans des fichiers XML, sans page dans l'éditeur
(<https://dev.epicgames.com/documentation/en-us/unreal-engine/build-configuration-for-unreal-engine>), et une
rubrique expérimentale sous « Général », que dit une réponse de son forum
(<https://forums.unrealengine.com/t/cannot-find-the-procedural-foliage-spawner-node/326568/7>). **L'arbre de
processus** : le groupe d'un enfant, « Process groups determine which processes receive signals », un groupe
0 prenant le numéro de l'enfant (<https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html>,
Rust 1.64) ; le signal à un groupe par une fonction sûre, option `process`
(<https://docs.rs/rustix/latest/rustix/process/fn.kill_process_group.html>) ; l'attente sans récolte et la
réponse de macOS pour un enfant gelé, écrites sur la branche `lot/outils-arret-par-heure-de-depart`
(`workspace.md` amendement 43) ; l'objet de tâche de Windows : les enfants d'un processus de la tâche y
entrent par défaut, et avec `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` « closing the last job object handle
terminates all associated processes » (<https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects>) ;
`process-wrap` 11.1.0, du projet `watchexec` : un groupe (Unix) ou un objet de tâche (Windows, l'enfant créé
suspendu puis repris), MIT OR Apache-2.0 (<https://docs.rs/process-wrap/latest/process_wrap/>,
<https://crates.io/crates/process-wrap>) ; son attente de toute la tâche, écartée parce qu'elle sonde
(<https://docs.rs/process-wrap/11.1.0/x86_64-pc-windows-msvc/src/process_wrap/std/job_object.rs.html>, l. 199
à 209 ; <https://docs.rs/process-wrap/11.1.0/x86_64-pc-windows-msvc/src/process_wrap/windows.rs.html>,
`RECHECK_INTERVAL` l. 267, `wait_on_job` l. 285), et l'accès à l'enfant de la bibliothèque standard
(`inner_mut`) ; sa poignée de tâche partageable et sa fonction sûre `terminate`
(<https://docs.rs/process-wrap/11.1.0/x86_64-pc-windows-msvc/process_wrap/std/struct.JobObjectChild.html>,
<https://docs.rs/process-wrap/11.1.0/x86_64-pc-windows-msvc/process_wrap/std/struct.JobObjectHandle.html>,
`src/process_wrap/windows.rs` l. 105 à 108) ; `win32job` 2.1.0, sûre, mais qui met un processus déjà lancé
dans la tâche (<https://docs.rs/win32job/latest/win32job/struct.Job.html>). **La chaîne de `process-wrap`**
[2. m2 ; 3. M9] : le relecteur de la troisième conformité a fait tourner `cargo deny` dans un projet d'essai
jetable, avec le `deny.toml` du dépôt, en tirant `process-wrap` 11.1.0 (`std`, `job-object`, `kill-on-drop`)
sous Windows : `bans ok, licenses ok, sources ok` ; il a ensuite effacé le projet et le cache. **Non
vérifié** : la place de la page de JetBrains dans l'arbre de sa fenêtre ; la rubrique expérimentale de
l'éditeur étudié dans sa documentation (une réponse de forum seulement).
**Verdict** : une page à part, à la fin de la liste, comme JetBrains et Blender, présente seulement dans
l'éditeur construit pour développer ; des commandes fédérées, par un seul transport pour l'outil `t3dd` et
l'éditeur ; l'arrêt d'un arbre par le groupe et l'objet de tâche, la voie des outils qui lancent des
programmes en surveillance (`watchexec`), avec une attente qui prévient sans sonder ; et, mieux que chacun,
chaque ligne dit son défaut, sa marque, sa provenance et le fichier que l'outil lira.

