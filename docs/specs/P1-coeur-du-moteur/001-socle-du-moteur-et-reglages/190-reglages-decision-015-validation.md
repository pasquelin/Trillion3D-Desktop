# reglages — amendement 15
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 15 (2026-11-24, validé par DEC-233)** : ce que la conformité de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (DEC-080) la position d'une entrée (ligne, colonne) se calcule par un curseur qui reprend le compte là où il s'est arrêté : la lecture d'un fichier reste linéaire, même écrit sur une seule ligne | §3.11 |
| 2 | le lecteur des fichiers d'auteur refuse une source interdite comme celui du joueur (`source_refusal`, avec le motif `BUILD_TIME` avant `SOURCE_NOT_ALLOWED`), avant le registre | §3.11 |
| 3 | la surface publique de `t3dd_settings::file` entre au §4, telle que L3 l'écrit : `read_command_line`, `CommandLineRead`, `ArgumentError`, `SettingsFileArgument`, `SettingsFileFormat`, `settings_file_format`, `UserFilePlace`, `SettingsText`, `PLAYER_FILE_NAME`, `USER_PROFILES_FOLDER`, `origin_of`, `check_unchanged`, `set_aside_unreadable`, `FORMAT`, `FileSection`, `new_settings_file`, `MergeOutcome`, `RenamedEntry`, `DroppedEntry`, `KeptPlayerEntry`, `KeptReason`, `PlayerSection` ; `lib.rs` (fichier de L1) gagne `pub mod file`, exception écrite | §4, §14 |
| 4 | le fichier du joueur écrit toujours son objet `meta` : la version du format, et la version du jeu reçue en paramètre de `write_player_file` (un `meta` lu d'un fichier plus ancien est mis à jour, ses autres champs gardés) | §3.11 |
| 5 | un `--set` dont la valeur commence par une marque d'ordre des octets est refusé, quel que soit le genre du réglage | §3.11 |
| 6 | un fait entier, lu de `--fact` comme de `[match]`, va de −2⁵³ à 2⁵³ (négatifs compris, des deux côtés) : au-delà, refusé ; il se compare sans perte | §3.11 |
| 7 | le fichier du joueur n'écrit jamais un flottant non fini : `write_player_file` le refuse | §3.11 |
| 8 | un `values` ou un `select` qui n'est pas un objet est signalé et gardé tel quel (`kept`) ; une entrée gardée sans clé n'est pas réécrite quand la source tient une valeur de même nom ; un fichier d'auteur plus récent mal lu reçoit `setting.file_version_too_new` (`newer_format_in`), et la marque d'ordre des octets ne décale pas les colonnes de la ligne 1 | §3.11 |
| 9 | codes : un argument de ligne de commande mal formé reçoit `setting.argument_invalid` (neuf, dans la table des codes) ; un réglage d'un module absent reçoit `command.module_absent`, comme au registre | §3.11, §9 |
| 10 | la marque et le suffixe d'une copie mise de côté refusent `/` comme `:` ; le message d'une clé trop longue se forme depuis `NAME_KEY_MAX_BYTES` | §3.11 |
| 11 | à la fusion à trois voies, une section retirée par nous où les leurs ont ajouté une entrée fait un conflit (symétrique de la règle des leurs), jamais un retour silencieux de leur seule entrée | §3.11 |
| 12 | ce que les corrections ont précisé : `meta` porte `format_version` (entier) et `game_version`, puis les autres membres du `meta` lu, gardés tels quels (`KeptEntries::meta()` rend ces membres ; un `meta` qui n'est pas un objet est gardé comme `values`) ; `write_player_file(index, source, kept, game_version, out)` ; une entrée gardée n'est sautée à l'écriture que pour « nom inconnu » et « module absent » quand la source tient ce nom, une clé écrite deux fois reste réécrite (rien ne se perd sans le dire) ; `migrate_settings_file` (appelée par `setting.file.migrate`, L4) entre aussi au §4 | §3.11, §4 |

