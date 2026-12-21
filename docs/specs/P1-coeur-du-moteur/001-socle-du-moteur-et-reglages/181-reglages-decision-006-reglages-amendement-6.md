# reglages — amendement 6
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 6 (2026-11-23, validé par DEC-233)** : la tâche de réglages ne libère rien sur aucun chemin (§6).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `VersionOut` porte aussi `released_replies`, `released_notes`, `released_prepared`, `released_facts`, `released_fact_values`, et `free_released()` les vide hors de l'image ; `SettingType` gagne `take_value` et `into_value` ; `FactSet::replace` | §4, §6 |
| 2 | les profils se compilent hors de l'image, dans la tâche qui lit les fichiers, à côté de `prepare_source` : un fichier de profils ou de plateforme qui change de forme (ou dont les lignes bougent) donne un recueil compilé que la tâche de réglages échange contre l'ancien, rendu dans une liste à libérer ; `reshape` n'alloue ni ne libère plus rien dans la tâche ; écrit par `reglages-L1` | §3.4, §6 |
| 3 | entrent au §4 : `ProfileCompiler` (créé par `SettingsRegistry::profile_compiler()` une fois le registre gelé ; il garde sa copie de ce que la compilation lit), `CompiledShape` (seul `notes()` public), `PreparedSource::shape`, `released_shapes` ; la façade passe chaque fichier de forme par le compilateur, dans l'ordre où le registre les reçoit. La tâche de réglages ne compile jamais : une forme reçue sans compilation applique ses valeurs, garde profils et rangs, et la réponse porte `setting.shape_not_compiled` (§9) | §4, §9 |
| 4 | `ProfileCompiler::compile(&mut self, prepared, own: &RegistrySettings)` : la façade lui donne à chaque compilation les réglages `setting.*` courants (profondeur, plafonds), qui ne sont que des nombres ; le compilateur ne garde pas de copie qui vieillit | §4 |

