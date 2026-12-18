# scene — amendement 7
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 7 (2026-11-23, validé par DEC-233)** : ce que la relecture de L1 (tour 3) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un commentaire placé dans la dernière valeur d'un bloc suivi d'un bloc gardé va au dernier champ du composant précédent, sur les deux chemins de lecture ; le commentaire d'un champ d'une sous-table ou d'une clé pointée va au champ du haut | §3.4 |
| 2 | un champ mis de côté dont une étape suivante remplace, retire, copie ou renomme la table qui le contient est rattaché au bloc (jamais perdu, jamais copié comme un vrai champ) ; une étape qui crée ou renomme un champ vers le nom d'un champ mis de côté échoue (le bloc est gardé, `MigrationFailed`) | §3.5 |
| 3 | un objet écrit en ligne dans l'en-tête et gardé (invalide) l'est sous la forme d'un bloc `[[object]]` en texte canonique | §3.4 |
| 4 | `MigrationError::NameSetAside` (code `scene.migration_failed`) : le refus d'un nom mis de côté est noté dans l'arbre et fait échouer le pas qui l'a demandé (les `set_*` ne rendent rien) | §3.5, §4 |

