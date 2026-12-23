# reglages — amendement 13
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 13 (2026-11-24, validé par DEC-233)** : ce que l'écriture de L3 (fichiers) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | L3 ajoute au manifeste de `t3dd_settings` `t3dd_command` (dans `public-deps` : les fichiers passent par `StorageBackend` et `persist`), `toml_edit` (optionnel, option `author-files`, par défaut) et `zmij` (DEC-234) | §10, §14 |
| 2 | signatures du §4 précisées : les lecteurs reçoivent les réglages du registre (noms proches d'un nom inconnu) ; `parse_player_file` rend aussi ce qui n'a pas été appliqué ; `write_player_file` et `edit_settings_file` reçoivent l'index des noms ; entrent `FileEdit`, l'erreur des fichiers et les fonctions de création, fusion, migration et stockage | §4 |
| 3 | une entrée `[[merge_conflict]]` d'un fichier de réglages porte aussi `section` (le même réglage peut être en conflit dans `[values]` et dans un profil) | §3.11 |
| 4 | les réglages que lisent les fichiers (`setting.user_file`, `setting.dev_user_dir`, `setting.unreadable_user_file_suffix`, `setting.schema_directive`, `setting.strict_files`) arrivent en paramètres ; ils sont déclarés par L4 avec les autres `setting.*` | §9, §14 |
| 5 | sur la ligne de commande, une valeur est lue comme du JSON si elle en est (`4`, `true`, `"4"`), comme un texte sinon (`fast`, `24000/1001`) ; dans un fichier existant, une clé nouvelle s'ajoute en fin de section (un diff d'une ligne), seul un fichier neuf est trié | §3.11 |
| 6 | `shipped_build_links_no_toml` se vérifie par l'étape de `tools/check.sh` qui construit `t3dd_settings` sans ses options par défaut, ajoutée par le prochain lot d'outillage (`core-LT`) avec l'étape « sans engine » de la scène | §12, §14 |


