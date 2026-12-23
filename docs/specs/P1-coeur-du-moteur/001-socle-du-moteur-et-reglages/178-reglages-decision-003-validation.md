# reglages — amendement 3
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 3 (2026-11-23, validé par DEC-233)** : ce que le lot `reglages-L1` a précisé. Le statut et
le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `KeyedSetting<T>` et les petits vecteurs de `t3dd_math` (variante `Vector`) sont écrits par L1, comme le dit la liste des types admis : `SettingSetValue` gagne `read_keyed` et `write_keyed` (le champ et la clé) ; `t3dd_math` entre aux dépendances de `t3dd_settings` | §3.1, §3.9, §4, §10 |
| 2 | choix des profils : le sélecteur d'un groupe est un `NameId` (`SettingValue::Name`), pour qu'une bascule n'alloue rien ; les sélecteurs sont de portée `global` (refus au gel sinon) ; un profil libre a un sélecteur booléen déclaré dans le code (`Selects::Free(nom)`), le registre n'en fabrique pas depuis les fichiers ; dans une même source, un profil libre passe devant le profil du groupe ; le contrôle d'existence du profil choisi vaut pour une commande, et `setting.profile.check` (L4) le signale pour un fichier | §3.5 |
| 3 | `SettingSetValue` hérite de `Reflect` et ajoute `swap` et `clone_set` (`as_any` retiré) ; le trait `SettingType` (liste fermée des types admis, pour la dérivation de L2) et `SetCheck` entrent au §4 ; `DefaultRule::Fixed` et `ByHost` ne portent pas de valeur : le défaut vient du `Default` de l'ensemble | §4 |
| 4 | signatures : `track_born(track, name: Option<NameKey>, scene)` (pour l'adresse `nom@piste`) ; `ImposedValues` porte la piste qui fait foi ; `output_born`, `output_removed`, `user_born`, `user_create`, `user_removed`, `Reloaded { target, module, track }` ; `SettingsEntry::SwapSource(Box<PreparedSource>)` ; les entrées d'un fichier lu sont nommées par `SettingKey` (`DeclIndex`, `ParsedSettingsFile::push_value`) | §4 |
| 5 | un cycle entre deux défauts dérivés de réglages, sans fait dérivé, a son propre code : `setting.default_cycle` | §9 |
| 6 | une liste publiée se déplace vers le monde sans conversion ni allocation à l'étape 1c (même forme que le champ `SettingList<T>`) : `settings_task_allocates_nothing_in_steady_state` couvre une liste changée | §3.9 |
| 7 | `only_in` : un réglage `development` ou `test` est retiré quand l'hôte est `ShippedGame` | §3.2 |
| 8 | les réglages `setting.*` du registre sont déclarés à la main dans `own.rs` (L1), avec leurs défauts ; ils passent à la dérivation quand `ecs-L2` est fusionné. Les réglages `setting.user.follow_platform`, `queue_capacity`, `strict_files`, `user_file`, `dev_user_dir`, `user_save_delay_ms`, `unreadable_user_file_suffix`, `list_page_size`, `schema_directive` et `facts_override` sont déclarés par les lots qui les lisent | §9, §14 |
| 9 | `t3dd_settings` porte `web-target = true` (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) | §10 |
| 10 | précisions de L1 : le nom déclaré d'un réglage à clé porte un segment `*` que chaque clé remplace (`journal.level.*` → `journal.level.render`) ; `SettingsBuilder::declare_keys(nom, &[NameKey])` déclare une liste de clés, et une liste inconnue est refusée au gel (`SettingsError::UnknownKeySet`) ; `SettingsError::Cycle` devient `FactCycle` et `DefaultCycle` ; `SettingList<T>` garde ses éléments sous la forme d'une version (`Box<[SettingValue]>`), échangée sans conversion ; `TrackDelta::value_of_key` | §4, §9 |

