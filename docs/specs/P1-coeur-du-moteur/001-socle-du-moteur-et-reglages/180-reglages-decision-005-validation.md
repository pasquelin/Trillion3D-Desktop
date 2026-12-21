# reglages — amendement 5
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 5 (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 1 de `reglages-L1` ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un profil de joueur créé deux fois est refusé avec `setting.user_exists` (`SettingsError::UserProfileExists`), distinct de `setting.profile_exists` (deux profils de réglages du même nom) ; `user_create` rend un `Result` | §4, §9 |
| 2 | la tâche de réglages ne libère rien, réponses comprises : les valeurs d'avant et d'après qu'`apply_write` rend vivent dans un tampon de réponses réutilisé, et ce qu'il remplace part dans `released_values` ; écrit par `reglages-L1` | §6 |
| 3 | un fichier dont seules les lignes ont bougé (`PreparedSource::moved`) recompile les profils et les limites pour leurs origines, sans `reshape` ni nouvelle résolution | §3.4 |
| 4 | à la lecture de la ligne de commande, seuls le type, la largeur et les bornes sont contrôlés ; le profil choisi, les limites de l'appareil et le contrôle de l'ensemble le sont à la fin du gel, comme pour une commande | §3.6 |
| 5 | entrent au §4 : `WriteOutcome::dry_run`, le champ `suggested` de `SettingsError::CommandLine`, `KnownFact::names_machine` ; le gel émet une note `setting.clamped` pour chaque valeur ramenée à une limite | §4, §9 |

