# scene — amendement 5
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 5 (2026-11-23, validé par DEC-233)** : ce que le lot L1 (format et migration) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `SceneError` vit dans `format::error` ; chaque lot y ajoute ses variantes, une ligne chacune, raccordée à la fusion (DEC-234) ; `FormatTooNew { read, engine }`, `SaveNewerThanGame { file, game, spot }` | §4 |
| 2 | `SourceSpot` n'a pas de champ `file` : le format lit des octets, jamais un chemin ; l'appelant ajoute le fichier | §4 |
| 3 | `RecordSink` a des méthodes par défaut `header`, `unknown_field`, `field_filled`, `comment` ; `ObjectHead.syntax: &SourceTree` (surcharges, pistes, `meta`, commentaires des clés) ; `KeptReason::MigrationFailed` | §3.4, §4 |
| 4 | `inf` et `-inf` d'un champ flottant de composant sont gardés et relus (pas seulement au niveau de la syntaxe) : le lecteur de valeurs de la réflexion les accepte (`ecs.md` amendement 17) ; `nan` reste refusé | §3.4 |
| 5 | `ryu` est derrière `engine` (seule la partie moteur écrit des `f32`) ; `format::syntax` n'en a pas besoin | §3.19, §10 |
| 6 | codes neufs : `scene.format_unknown`, `scene.value_unwritable`, `scene.file_too_large`, `scene.migration_failed`, `scene.migration_declaration_invalid` (déclarés dans `format::codes::ALL` et `migrate::codes::ALL`, repris par `signals_have_a_channel` en L7) | §9 |
| 7 | choix d'écriture : les changements d'un delta de cellule s'écrivent en tables `[[override]]` ; les références d'entités passent par un crochet `EntityIds` (L4 fournit les poignées ; `NoEntities` les refuse) ; une table d'en-tête après les objets, ou un objet après `[[merge_conflict]]`, est une erreur de grammaire ; un commentaire dans une valeur sur plusieurs lignes passe au champ suivant ; un texte dont une ligne commence par `[` ou par `#` (espaces de tête compris) s'écrit sur une ligne ; un commentaire de fin a une espace avant `#` ; dans le chemin lent (blocs de forme rare), un bloc gardé s'écrit en texte canonique | §3.4, §3.5 |
| 8 | les fichiers d'or vivent sous `crates/t3dd_scene/tests/golden/` (L1 les crée ; chaque lot qui change le format les régénère) | §14 |

