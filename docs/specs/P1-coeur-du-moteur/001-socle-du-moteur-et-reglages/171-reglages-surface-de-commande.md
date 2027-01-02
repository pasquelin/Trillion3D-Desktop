# reglages — 9. Surface de commande … Dans l'éditeur
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

## 9. Surface de commande

Toutes les commandes sont **génériques** : aucune commande par réglage, le catalogue ne
grossit pas avec leur nombre (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.11). Domaine `setting`, du socle. Phases :
`immediate` pour les métadonnées figées, `frame_boundary` en `scope = global`
(`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.15 : acceptées à la frontière de la piste principale, exécutées au point
de service) pour tout ce qui lit ou change l'état du registre, `background` pour l'écriture d'un fichier
après la pose par la tâche de réglages. Toutes rendent l'enveloppe
`t3dd.result.v1` et acceptent l'essai à blanc.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `setting.list` | `prefix?`, `module?`, `group?`, `changed_only?` (différent du défaut), `pending_only?`, `cursor?`, `limit?` | page : nom, type, valeur effective, source gagnante, unité, état du module | `observe` | non | — |
| `setting.search` | `query`, `limit?` | noms classés et leur ligne de description | `observe` | non | — |
| `setting.describe` | `name` | déclaration complète : schéma, défaut et origine, bornes et limites de l'appareil, unité, description, sources admises, `writer`, moment et raison, groupe, `rebuilds`, module et son état, `since`, `renamed_from` | `observe` | non | — |
| `setting.get_schema` | `format: index\|full`, `fingerprint_only?` | schéma JSON 2020-12 de tous les réglages présents, sélecteurs, profils et leurs écritures ; un texte ou une liste sous plafond le dit par `x-t3dd-capped-by` (§3.14) | `observe` | non | — |
| `setting.get` | `names` (un ou plusieurs, `nom@piste` admis) ou `prefix`, `facts?` (aperçu d'un autre appareil, sans effet) | valeur effective, valeur qui tourne, attente et cible, source et position gagnantes, limites appliquées, règle dérivée et faits lus ; pour un réglage `track` sans piste : une ligne par piste | `observe` | non | — |
| `setting.source.list` | `name` | provenance complète (§3.7) | `observe` | non | — |
| `setting.pending.list` | — | réglages en attente de rechargement, leur cible, la valeur qui tourne et celle qui attend | `observe` | non | — |
| `setting.set` | `name` (`nom@piste` admis pour un réglage `track`), `value` (ou `"auto"` pour un défaut dérivé), `dry_run?` | état effectif relu, numéro de version ; avertissements | `control` : source session | non | `setting.changed` si la valeur effective change |
| `setting.clear` | `names` ou `prefix` (tout nom qui commence par ce texte ; finir par un point pour un seul domaine) ou `all`, `dry_run?` | réglages retirés de la session, valeurs qui reparaissent | `control` | non | `setting.changed` |
| `setting.user.set`, `setting.user.clear` | comme `setting.set`, `setting.clear` | état relu ; fichier utilisateur réécrit en tâche de fond | `persist` (copie précédente gardée) | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.changed`, `setting.file.changed` |
| `setting.project.set`, `setting.project.clear` | idem ; `select` pour un choix de profil | état relu ; `settings/project.toml` édité en gardant sa forme | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.set`, `setting.platform.clear` | `platform`, puis idem ; `limit {min?, max?}` pour une limite | idem, sur le fichier de la plateforme | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.save` | `names` ou `prefix` ou `all`, `to: user\|project\|platform`, `platform?`, `keep_in_session?` | valeurs déplacées de la session vers le fichier visé | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.file.changed` |
| `setting.export` | `path?`, `include: effective\|explicit`, `with_provenance?` | ensemble des valeurs (REG-10), ou chemin écrit | `observe` sans `path`, `persist` avec | non (récupérable : copie gardée par `replace_file`, toujours) | — |
| `setting.import` | `path` ou `values` | valeurs posées dans la session, refus ligne par ligne | `control` | non | `setting.changed` |
| `setting.diff` | `a`, `b` : chacun un export, un fichier ou une source | réglages qui diffèrent, avec les deux valeurs | `observe` | non | — |
| `setting.selector.list` | — | sélecteurs, leurs profils, le profil actif, la source du choix, les groupes qui s'écartent du profil global | `observe` | non | — |
| `setting.profile.list` | `selector?` | profils, fichiers, parents | `observe` | non | — |
| `setting.profile.describe` | `selector`, `profile` | valeurs posées (chaîne de parents résolue), groupe, fichier et lignes | `observe` | non | — |
| `setting.profile.diff` | `selector`, `a`, `b` | réglages qui diffèrent entre deux profils (comparer deux niveaux, EX-20) | `observe` | non | — |
| `setting.profile.check` | — | chevauchements, cycles, parents absents, profondeur, écritures hors groupe, profils du projet qui remplacent ceux du moteur | `observe` | non | — |
| `setting.profile.create` | `selector`, `profile`, `file?` (par défaut `settings/profiles/<sélecteur>.toml` du projet), `extends?`, `after?`, `values?` (nom → valeur), `dry_run?` | profil écrit dans le fichier, en gardant sa forme ; chaque valeur validée par la fonction de §3.8 (type, bornes, groupe du sélecteur) ; résultat de `setting.profile.check` sur l'ensemble ; réglages changés si le profil est choisi | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.file.changed`, `setting.changed` |
| `setting.profile.set` | `selector`, `profile`, `values?`, `extends?` (`null` retire le parent), `after?` (liste complète), `dry_run?` | idem, sur un profil existant ; un profil livré par le moteur ou un module n'est jamais modifié : la commande écrit dans le projet un profil de même nom, qui le remplace (avertissement `setting.profile_replaced`, §3.5) | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.profile.clear` | `selector`, `profile`, `names` ou `all`, `dry_run?` | valeurs retirées du profil ; ce qui reparaît dans chaque piste | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.profile.remove` | `selector`, `profile`, `dry_run?` | profil retiré de son fichier ; refusé tant qu'une source le choisit ou qu'un autre profil l'étend (`setting.profile_in_use`, avec la liste) | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.list` | — | fichiers de plateforme dans l'ordre du projet, résultat de leurs conditions et la raison, limites | `observe` | non | — |
| `setting.platform.create` | `platform`, `match?` (fait → valeur, ou `{min?, max?}`), `position?` (`first`, `last` par défaut, `before: <nom>`, `after: <nom>`), `dry_run?` | `settings/platforms/<nom>.toml` créé, le nom inscrit dans `[platforms] order` de `settings/project.toml` ; conditions validées (fait connu, type du fait) ; résultat des conditions sur la machine courante | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.file.changed`, `setting.changed` si elle s'applique |
| `setting.platform.remove` | `platform`, `dry_run?` | fichier retiré (sa dernière version gardée dans la réserve de copies commune) et nom retiré de l'ordre ; réglages changés ; `command.conflict`, rien de retiré, si un autre programme a changé le fichier ; un échec du disque après le retrait, la synchronisation du dossier comprise, remet le fichier et l'ordre ensemble ; la réponse nomme chaque fichier qui n'a pas pu être remis et sa copie gardée | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.match.set` | `platform`, `conditions` (fait → valeur ou `{min?, max?}`), `dry_run?` | conditions posées dans `[match]` ; une condition qui ne porte que sur un nom rend l'avertissement `setting.platform_matches_by_name_only` ; résultat sur la machine courante et sur les machines synthétiques | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.match.clear` | `platform`, `facts` ou `all`, `dry_run?` | conditions retirées ; un fichier sans condition s'applique partout, et la réponse le dit | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.order.set` | `order` (liste complète des plateformes), `dry_run?` | `[platforms] order` réécrite ; refusé si un nom n'a pas de fichier (`setting.platform_unknown`) ou si un fichier existant manque à la liste (`setting.platform_not_listed`) ; réglages changés | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.fact.list` | — | faits (niveaux de cœurs, quel qu'en soit le nombre, cœurs disponibles, énergie…), leur valeur, leur fournisseur, s'ils changent en marche, simulés ou non | `observe` | non | — |
| `setting.machine.check` | `machines?` (par défaut la table synthétique de §3.6), `prefix?` | pour chaque machine : fichiers de plateforme qui s'appliquent, valeurs effectives, défauts dérivés, valeurs ramenées par une limite, erreurs | `observe` | non | — |
| `setting.fact.simulate` | `facts` | faits remplacés pour la session (développement seulement) ; réglages changés | `control` | non | `setting.fact.changed`, `setting.changed` |
| `setting.fact.clear` | `names?` | faits réels rendus | `control` | non | idem |
| `setting.file.list` | — | fichiers lus : source, chemin, format, empreinte, état, erreurs, lignes gardées d'un module absent, et si le fichier a changé sur le disque depuis sa lecture (empreinte) ; les copies gardées se listent par `backup.list` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `observe` | non | — |
| `setting.file.check` | `path?` | erreurs et avertissements avec ligne et colonne ; valeurs du projet masquées sur chaque plateforme ; depuis la seconde passe, conflits de fusion restants | `observe` | non | — |
| `setting.file.merge` (seconde passe, §3.11 ; verbe `merge` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3) | `base`, `ours`, `theirs` (chemins), `out?`, `dry_run` | conflits listés (nom, base, nôtre, leur) ; fichier écrit ; `command.conflict` si un autre programme a changé `out` pendant la fusion, que `out` soit ou non une des trois versions, sous ce nom ou un autre | `persist` avec `out`, `observe` sinon | non | — |
| `setting.schema.generate` (seconde passe, T-REG-4) | `path?` (défaut `.t3dd/schema/settings.schema.json`) | chemin écrit, empreinte | `persist` | non | — |
| `setting.user.create` (troisième passe, §3.4) | `profile`, `from_platform?` (vrai par défaut) | profil créé ; valeurs de départ écrites depuis les faits d'accessibilité de la plateforme | `persist` (le fichier du profil) | non | `setting.changed` |
| `setting.user.list` / `setting.user.remove` (troisième passe) | — / `profile` | profils vivants et leurs joueurs liés / profil retiré, son fichier mis à la corbeille (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) | `observe` / `persist` | non | `setting.changed` |
| `setting.file.reload` | `path?` (tous si absent) | sources relues ; réglages changés | `control` | non | `setting.file.changed`, `setting.changed` |
| `setting.file.migrate` | `path`, `dry_run?` | fichier réécrit : noms renommés, format monté ; rapport gardé, renommé, abandonné, **avec la valeur de chaque ligne abandonnée** | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) ; les lignes abandonnées restent aussi dans le rapport | `setting.file.changed` |
| `setting.coverage.check` | — | rapport C-9 : réglages incomplets, `to_measure` restants | `observe` | non | — |
| `setting.get_fingerprint` | `track?` | empreinte des réglages `simulation` de la piste, et la liste de leurs noms (DEC-136, §3.17) | `observe` | non | — |
| `project.build_setting.set` (outil `t3dd`, domaine `project`) | `name`, `value`, `folder` | configuration du build du projet écrite (option ou `[env]`, §3.13) ; un nouveau build est nécessaire | `persist` | oui (`backup.restore`) | — |
| `project.build_setting.list` (outil `t3dd`) | `folder` | réglages de build, valeur configurée, valeur du dernier build | `observe` | non | — |

**Renvoi de la décision 48 (`226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).** L'essai à blanc de `setting.profile.create`, `set`, `clear` et
`remove` nomme ses tables : « `<fichier>, line <n>: the table of the profile <nom>` » pour une
table existante (pour `remove`, chacune, dans l'ordre de `written_rank`), « `<fichier>: a new
table [profiles.<groupe>.<nom>]` » pour une table neuve ; un appel refusé (profil inconnu, profil
créé qui existe, profil utilisé, écriture gardée en ligne) n'en nomme aucune et répond son refus.

**Éditer les profils et les plateformes.** Tout ce qu'un fichier de profils ou de
plateforme contient s'écrit par commande : un profil (ses valeurs, `extends`, `after`) par
`setting.profile.create`, `set`, `clear` et `remove` ; un fichier de plateforme, ses
conditions et l'ordre des plateformes par `setting.platform.create`, `remove`,
`match.set`, `match.clear` et `order.set` ; ses valeurs et ses limites par
`setting.platform.set` et `clear`. Toutes sont de classe `persist`, acceptent l'essai à
blanc, éditent le fichier en gardant sa forme (§3.11) et passent par la même validation
(§3.8). L'éditeur de P3b édite les niveaux et les plateformes par elles seules.

**Destructrice ? Pourquoi « non » pour les commandes qui retirent des lignes.** Une
commande `persist` qui retire une ligne, un profil ou un fichier (`*.clear`, `*.remove`,
`setting.file.migrate`) écrit par `PersistCtx::replace_file`, **le seul mécanisme de copie
de secours du moteur** (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1, DEC-072) : la version précédente du fichier
est **toujours** gardée (un lien dur quand le système de fichiers le permet, une copie
sinon ; jamais zéro copie), dans la réserve commune (`persist.backup_dir`,
`persist.backups_kept`), et `backup.restore` la remet. Ce design n'a ni réglage ni commande
de copie à lui. Ce qui est retiré se récupère donc par une commande, sans outil de
versions : c'est la classe `persist` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.4 (« récupérable : corbeille ou
copie »), et non `destroy` (« écrasement sans copie »).

**Ce que déclenche la remise d'un fichier de réglages** (ce qui est propre à ce design) :
une fois `backup.restore` fait sur un fichier que le registre a lu, ce fichier est relu en
tâche de fond et échangé par la tâche de réglages comme par `setting.file.reload` (§3.10) :
seuls les réglages dont l'entrée change sont recalculés, `setting.file.changed` et
`setting.changed` partent. Le registre apprend la remise par le lecteur que l'hôte publie (`PutBackReader`) :
`backup.restore` l'appelle dans son propre travail, et sa réponse dit ce qui a changé. Un hôte sans ce lecteur, ou dont la piste principale n'est pas ouverte, remet les fichiers sans rien relire : `backup.restore` y reste une tâche de fond seule. `setting.file.migrate` met en plus, dans son rapport, la valeur de chaque ligne
abandonnée.

Commandes déclarées par d'autres designs avec ce mécanisme : `scene.setting.set`,
`scene.setting.clear`, `scene.setting.list` (source scène, classe `edit`, un pas
d'annulation : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) ; `dev.hardcoded.check` (outillage du dépôt, `xtask`, §3.15).
Le verbe `reload` n'est pas dans la liste de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 : ce design en demande
l'ajout (« relire depuis le disque et appliquer », §13).

Portée : les commandes qui lisent ou changent l'état du registre sont `scope = global`
(`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.15) : acceptées à la frontière de la piste principale, appliquées par
la tâche de réglages, au nœud S1 du lot de service qui suit (§3.10). Un système ne peut pas envoyer une écriture : `DeferredWriter::send` exige
`SystemSendable`, que les commandes `scope = global` n'ont pas (refus à la compilation) ;
`command.not_sendable_from_system` sur les chemins sans type connu (§3.10 ; décidé, §13,
question 6).

Sujets d'événements : `setting.changed {name, track?, source, cause, version, invocation, old?, new?}` ;
`setting.pending.changed {name, target, state}` ; `setting.file.changed {path, source,
changed_count}` ; `setting.fact.changed {names}`.

Codes d'erreur du domaine `setting` (liste fermée, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.3) : `unknown`,
`source_not_allowed`, `not_writable_by_player`, `wrong_type`, `out_of_range`,
`not_in_choices`, `beyond_device_limit`, `build_time`, `invalid_combination`,
`text_too_long`, `list_too_long`, `not_per_track`, `unknown_track`, `not_per_output`, `unknown_output`, `not_per_user`, `unknown_user`, `fact_cycle`, `profile_unknown`, `profile_cycle`, `profile_too_deep`,
`profile_overlap`, `profile_outside_group`, `profile_exists` (**renvoi de la décision 48 (`226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`)** :
son message nomme le fichier et la ligne de l'écriture écartée, et celles de l'écriture gardée),
`profile_in_use`,
`platform_not_listed`, `platform_unknown`, `platform_exists`, `fact_unknown`,
`file_invalid`, `file_version_too_new`, `file_format_unknown` (extension ni `.toml` ni `.json`,
§3.12), `author_files_absent` (build sans `setting.author_files`, §3.11) ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : `profile_admin_setting` s'ajoute à cette liste, et seize commandes de ce tableau vérifient à la porte l'écriture d'un réglage marqué `admin`, leur classe inchangée (la décision 24 (`202-reglages-decision-024-validation.md`) points 4 et 6) ; **renvoi du 2026-12-03** (la décision 26 (`205-reglages-decision-026-global.md`), validé par DEC-233) : `all_projects_absent` s'ajoute à cette liste, les commandes `setting.all_projects.set` et `setting.all_projects.clear` s'ajoutent au tableau, et les seize commandes vérifiées deviennent dix-huit (la décision 26 (`205-reglages-decision-026-global.md`) point 8). Avertissements typés : `masked`, `clamped`, `module_off`,
`pending_reload`, `lost_at_close`, `module_absent_kept`, `profile_replaced`,
`derived_out_of_bounds`, `platform_matches_by_name_only` ; **renvoi de la décision 45 (`223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`)** :
`outweighs` (la valeur écrite emporte celle d'un autre réglage de son ensemble).

Ce qui ne peut pas être exposé : rien. Un réglage de build ne s'écrit pas à l'exécution,
mais il se lit, et sa commande d'écriture existe dans l'outil `t3dd`.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `setting.strict_files` | booléen | faux ; `reasoning:` un jeu ne doit pas refuser de démarrer pour une ligne fausse, la CI doit la refuser (elle le pose à vrai par `--set`) ; `machine = none` : une politique, pas une capacité | — | — | `global`, `group = none` ; projet, session ; auteur | `reload(resource("settings_files"))` : au prochain chargement des fichiers | — |
| `setting.schema_directive` (seconde passe, T-REG-4) | booléen | vrai ; `reasoning:` une ligne de commentaire qui donne le schéma à tout éditeur de TOML ; `machine = none` | — | — | `global`, `group = none` ; projet ; auteur | prochaine écriture d'un fichier | — |
| `setting.dev_user_dir` (seconde passe, §3.11) | chemin | `derived(user_config_dir, reads = ["os.user_config_dir"])`, puis `t3dd/projects/<identité du projet>` ; `fact` : hors du projet, un fichier par projet | — | — | `global`, `group = none` ; session ; auteur | `reload(resource("settings_files"))` | — |
| `setting.place_lock_wait_ms` (la décision 59 (`239-reglages-decision-059-defaut-a-fermer-releve-par-larchitecte-des-co.md`)) | entier | 2 000 ; `machine = none ; reasoning:` une reprise copie quelques fichiers de quelques dizaines de Kio en quelques millisecondes sur un disque local ; deux secondes en laissent cent fois plus à un disque lent sans retarder un démarrage de façon visible ; `[à mesurer]` : la durée d'une reprise sur la machine de mesure et sur un disque lent | 0 – 60 000 | ms | `global`, `group = none` ; projet, session ; auteur | `reload(host, reason = "read once at the start, before the file of the player")` : au prochain démarrage | — |
| `setting.place_lock_poll_ms` (la décision 59 (`239-reglages-decision-059-defaut-a-fermer-releve-par-larchitecte-des-co.md`)) | entier | 50 ; `machine = none ; reasoning:` quarante et un essais au plus aux défauts, chacun une ouverture de fichier ; un hôte qui attend reprend la main au plus 50 ms après que l'autre a fini ; `[à mesurer]` : le coût d'un essai de prise | 10 – 1 000 | ms | `global`, `group = none` ; projet, session ; auteur | `reload(host, reason = "read once at the start, before the file of the player")` : au prochain démarrage | — |
| `setting.user.follow_platform` (troisième passe, §3.4) | booléen | `false`, `machine = none` ; `reasoning:` une valeur d'accessibilité qui change seule pendant une partie surprend : les faits de la plateforme donnent les valeurs de départ d'un profil, puis la personne décide ; à `true`, un réglage du profil sans entrée posée suit la plateforme en marche | — | — | `user` ; plateforme, utilisateur, session ; `player` | `next_boundary` | — |
| `setting.user_file` | chemin | `derived(user_config_dir, reads = ["os.user_config_dir"])` (fait du §3.6), puis `<studio>/<jeu>/settings.json` (JSON : règle 2 de `prep-reglages-formats`, §3.11) ; `standard:` le dossier de configuration de l'utilisateur que chaque système définit (macOS : `Application Support` ; Windows : dossier connu `%APPDATA%` ; Linux : `$XDG_CONFIG_HOME` de la spécification XDG Base Directory), §3.11 | longueur ≤ `setting.max_text_bytes` | — | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `setting.author_files` | booléen, **réglage de build** (option Cargo `author-files` de `t3dd_settings`, §3.13) | vrai ; `measure: bench/resultats/P1/prep-reglages-formats.json` (règle 2, DEC-126 : `toml_edit` ajoute 161,8 Kio à un programme d'essai minimal, au-delà de 150 Kio) : l'éditeur, l'outil et le jeu en développement lisent et éditent les fichiers de l'auteur ; la préparation d'un jeu livré le pose à faux, à ses deux sorties « test » et « production » (DEC-113, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` P7), et le jeu ne lit plus que la table cuite et le fichier du joueur ; `machine = none` : un choix de build, pas une capacité | — | — | `global`, `group = none` ; build ; auteur | au build (§3.13) ; sans lui, les commandes qui touchent un fichier de l'auteur rendent `setting.author_files_absent` (§3.11) | — |
| `setting.user_save_delay_ms` | entier | 500 ; `reasoning:` un curseur qu'on fait glisser écrit à chaque frame ; une demi-seconde sans écriture marque la fin du geste, et une fermeture brutale juste après ne perd que ce geste ; `to_measure: bench/reglages, scénario « rafale »` (nombre d'écritures de fichier pour un glissé de 2 s) ; `machine = none` : le rythme d'un geste humain, pas une capacité | 0 à 60 000 | ms | `global`, `group = none` ; projet, utilisateur, session ; joueur | immédiat | — |
| `setting.unreadable_user_file_suffix` | texte | `".unreadable"` ; `reasoning:` un fichier utilisateur illisible est mis de côté sous son nom suivi de ce suffixe et de la date (§3.11) : jamais relu, jamais effacé, et son nom dit pourquoi ; `machine = none` | longueur 1 à 32, mêmes caractères | — | `global`, `group = none` ; projet ; auteur | immédiat | — |
| `setting.max_text_bytes` | entier | 4 096 ; `standard:` la longueur de chemin la plus grande des systèmes visés (`PATH_MAX` de Linux, 4 096 octets) ; un texte de réglage plus long n'est pas un réglage mais une donnée ; `machine = none` | 16 à 1 048 576 | octets | `global`, `group = none` ; projet ; auteur | immédiat | — |
| `setting.max_list_items` | entier | 1 024 ; `reasoning:` une liste de réglage s'écrit à la main ou se choisit dans un formulaire (canaux, chemins, valeurs admises) ; au-delà de mille éléments, c'est une donnée (un fichier de données ou un asset), pas un réglage ; la borne protège la tâche de réglages d'une liste démesurée lue dans un fichier ; `machine = none` | 1 à 1 048 576 | éléments | `global`, `group = none` ; projet ; auteur | immédiat | — |
| `setting.reader_kept_bytes` | entier | 1 048 576 ; `reasoning:` la mémoire la plus grande qu'une lecture de valeurs garde d'une valeur à la suivante ; elle contient la plus longue liste admise par défaut, 1 024 éléments de 1 024 octets ; une valeur plus grande est rare, et la lire coûte bien plus que redemander sa mémoire ; au-delà, les plus gros morceaux sont rendus dès la fin de la lecture, même abandonnée ; à 0, rien n'est gardé ; au lancement, le défaut s'applique, car les fichiers ne sont pas encore lus ; `machine = none` | 0 à 1 073 741 824 | octets | `global`, `group = none` ; projet ; auteur | immédiat | — |
| `setting.max_profile_depth` | entier | 8 parents ; `reasoning:` au-delà, une chaîne n'est plus lisible par un auteur ; `machine = none` | 1 à 64 | profils | `global`, `group = none` ; projet ; auteur | au prochain chargement des fichiers | — |
| `setting.profile_limit_policy` | choix : `clamp`, `refuse` | `clamp` ; `reasoning:` une valeur de profil au-delà d'une limite d'appareil est ramenée, avec un avertissement (§3.6), pour qu'un profil écrit pour une grosse machine reste utilisable sur une petite ; `machine = none` | — | — | `global`, `group = none` ; projet, session ; auteur | au prochain chargement des fichiers | — |
| `setting.suggestions` | entier | 3 ; `reasoning:` assez pour couvrir une faute de frappe et un renommage, assez peu pour qu'une réponse d'erreur se lise d'un coup d'œil ; `machine = none` | 0 à 16 | noms | `global`, `group = none` ; utilisateur, session ; joueur | immédiat | — |
| `setting.suggestion_max_distance` | entier | 2 ; `reasoning:` nombre de modifications d'une lettre (ajout, retrait, remplacement, interversion de deux voisines) au-delà duquel un nom n'est plus une faute de frappe vraisemblable ; 2 couvre une lettre oubliée plus une interversion ; un nom proposé est aussi un nom du même domaine ou un ancien nom (`renamed_from`) ; `machine = none` | 0 à 8 | modifications | `global`, `group = none` ; utilisateur, session ; joueur | immédiat | — |
| `setting.list_page_size` | entier | 100 ; `reasoning:` la taille de page de `setting.list` et `setting.search` quand l'appel ne donne pas `limit` : une page qu'un agent lit en un appel sans remplir son contexte, et qu'une interface montre sans long défilement ; `limit` la remplace appel par appel, dans les mêmes bornes ; `machine = none` | 1 à 10 000 | entrées | `global`, `group = none` ; projet, utilisateur, session ; joueur | immédiat | — |
| `setting.event_values` | booléen | vrai ; `reasoning:` un client qui suit les changements n'a pas à relire chaque valeur ; seulement pour les scalaires, donc une charge bornée ; un client qui ne veut que les noms le coupe ; `machine = none` | — | — | `global`, `group = none` ; session ; auteur | immédiat | — |
| `setting.fact_settle_ms` | entier | 2 000 ; `reasoning:` un fait qui **rend** des moyens doit rester stable ce temps avant d'être appliqué ; une baisse s'applique tout de suite (§3.6) ; égal à l'intervalle de relecture de la topologie (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), pour qu'une hausse soit confirmée par une seconde lecture ; `to_measure: prep-ordonnanceur, partie E` (fréquence réelle des changements de mode d'énergie) ; `machine = none` : un délai de confirmation, pas une capacité | 0 à 60 000 | ms | `global`, `group = none` ; projet, session ; auteur | immédiat | — |
| `setting.facts_override` | chemin ou vide | vide ; `reasoning:` les faits sont lus sur la machine ; un fichier de faits donnés remplace la lecture (tests, autre forme de machine, §3.6) ; remplace `task.topology.override` ; `machine = none` | longueur ≤ `setting.max_text_bytes` | — | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `setting.queue_capacity` | entier | 1 024 entrées ; `reasoning:` la rafale la plus grosse attendue entre deux lots de service est un agent qui écrit un à un les réglages d'un profil (quelques centaines) : elle tient entière ; au-delà, `command.busy` dit d'attendre plutôt que de laisser grossir la file ; `to_measure: bench/reglages, scénario « rafale »` ; `machine = none` : le rythme des appels, pas la machine | 16 à 65 536 | entrées | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `setting.delta_capacity` | entier | 4 096 champs par version et par piste ; `reasoning:` la plus grosse version attendue est la bascule d'un sélecteur global, qui touche au plus tous les réglages des groupes de rendu (de l'ordre du millier à la fin de P3, §6) : elle tient sans grandir ; au-delà, le tampon grandit dans la tâche de réglages (une allocation hors de l'étape 1c, comptée et signalée au journal) : une version n'est jamais coupée entre deux pas ; `to_measure: bench/reglages, scénario « profil »` ; `machine = none` : la taille des profils, pas la machine | 64 à 1 048 576 | champs | `global`, `group = none` ; projet ; auteur | `reload(host)` | — |
| `setting.freeze_warn_ms` | entier | 100 ; **un seuil d'avertissement, pas un budget** : au-delà, un avertissement au journal nomme les étapes lentes du gel et de la première résolution ; rien n'est arrêté ni changé ; `reasoning:` un démarrage plus long que ce qu'une personne perçoit comme immédiat (de l'ordre du dixième de seconde) mérite d'être expliqué ; `machine = none` : il ne règle aucune charge. Sur une très petite machine (un cœur, 1 Gio), un projet de 10 000 réglages peut le dépasser : le journal le dit, rien ne casse ; sur une très grosse, il ne sonne jamais. Le chiffre mesuré sur la machine de mesure (≤ 5 ms pour 10 000 réglages, §12) est un critère du banc, pas un défaut | 1 à 60 000 | ms | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `dev.hardcoded.allowed_literals` | liste d'entiers | `[0, 1]` ; `reasoning:` les deux littéraux qui ne portent pas de choix (un compte vide, un élément, un indice de départ), §3.15 ; `machine = none` | 16 éléments au plus | — | `global`, `group = none` ; projet (le dépôt du moteur est le projet de l'outil `xtask`), session ; auteur | au prochain lancement de la commande | — |
| `dev.hardcoded.paths` | liste de chemins | le code du moteur et de son outillage, `crates/*/src`, `xtask/src`, `tools/*/src`, `examples/*/src`, `bench/*/src`, `bench/*/*/src` (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`023-retouches-de-levee-tooling-nombres-en-dur`](../008-modules-et-compilation/amendements/023-retouches-de-levee-tooling-nombres-en-dur.md), l'ancien texte `045-la-pression-des-systemes-d-apple-sans-allocation-le-signal` (archive) et l'ancien texte `056-une-personne-attend-le-lancement-ses-preparations-vont` (archive)) ; `reasoning:` la règle n°4 vaut pour le moteur, les outils, les exemples et les bancs ; les tests ont leurs propres données ; `machine = none` | 256 éléments au plus | — | `global`, `group = none` ; projet (même projet), session ; auteur | au prochain lancement de la commande | — |
| `dev.hardcoded.excluded_paths` | liste de chemins (dossiers ou fichiers) | les seize bancs préparatoires de `bench/`, nommés un par un (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`025-nombres-en-dur-des-bancs-reponse-du-mainteneur`](../008-modules-et-compilation/amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md) et l'ancien texte `056-une-personne-attend-le-lancement-ses-preparations-vont` (archive)) ; `reasoning:` ces bancs restent tels quels, la liste est fermée ; `machine = none` | 256 éléments au plus ; `*`, la racine et un chemin absent refusés | — | `global`, `group = none` ; projet (même projet), session ; auteur | au prochain lancement de la commande | — |

Tous ces réglages sont `scope = global` (aucun ne varie d'un monde à l'autre), `group = none`
(aucun niveau de rendu ne les touche) et, sauf `setting.user_file` (dérivé du système),
`machine = none`, avec pour chacun la raison écrite dans sa ligne : délais d'interface,
tailles liées au rythme des appels ou à la taille des profils, politiques ; aucun ne suit le
nombre de cœurs ni la mémoire.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| nombre et ordre des sources | six, §3.4 ; **sept par la décision 26 (`205-reglages-decision-026-global.md`)** (renvoi du 2026-12-03, Global entre le défaut et le projet, l'ordre relatif des six inchangé ; validé par DEC-233) | contrat : changer l'ordre changerait le sens de tous les fichiers existants (EX-22) |
| règle de composition des profils | §3.4 | contrat, pour la même raison |
| moments de prise d'effet | trois, et quatre sortes de cible | règle n°4 |
| identifiant du format | `t3dd.settings.v1` | identifiant de format |
| liste des types admis dans une structure de réglages | §3.3 | contrat de la macro : un type à mutabilité intérieure ferait de la lecture autre chose qu'une lecture de champ |
| taille d'une valeur scalaire | 24 octets | invariant de structure (stockage dense) |
| grammaire des noms | celle de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 | contrat de nommage, vérifié par test |
| codes d'erreur et avertissements `setting.*` | §9 | contrat stable : un code ne change jamais de sens |
| les quatre sortes de constantes du contrôle des valeurs en dur | `math`, `format`, `standard`, `structure` | règle n°4, « Ce qui reste une constante » |

### Dans l'éditeur

Sans objet en P1 : l'éditeur arrive en P3b (DEC-063). Ce que ce design lui impose : tous
les formulaires de réglages sont tirés de `setting.get_schema` ; une case modifiée appelle
`setting.set` en essai à blanc pour valider, puis la commande de la source visée ; à côté
de chaque valeur, la source gagnante et un accès à `setting.source.list` ; un réglage
masqué ou ramené par une limite le montre ; un réglage en attente de rechargement le dit,
avec sa cible. Le panneau des réglages et celui des niveaux de rendu se conçoivent dans
`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b) et `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3).

