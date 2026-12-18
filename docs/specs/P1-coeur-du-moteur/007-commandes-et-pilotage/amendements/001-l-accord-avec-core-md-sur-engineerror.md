# L'accord avec `core.md` sur `EngineError`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 1 de cette spec.

**Précision (2026-11-19, validé par DEC-227)**, en accord avec le amendement [`001-l-accord-avec-core-md-sur-engineerror`](001-l-accord-avec-core-md-sur-engineerror.md)
de `core.md` (le lot `core-L1` n'a pas pu écrire `EngineError` tel que les deux designs le
décrivaient). Ce qui change ici :

- `CommandError` n'a plus ses sept champs à lui (`MessageText`, `DetailsRef` et
  `Option<FieldPath>` n'étaient définis nulle part, et l'ensemble dépassait le seuil de 128 octets
  du lint `clippy::result_large_err`) : c'est `CommandError(pub EngineError)`, la même taille, et
  la conversion depuis `EngineError` est un simple emballage (§3.5.3, §4) ;
- `details` de l'enveloppe = les valeurs nommées du message (les noms du gabarit sont les clés),
  ou la liste d'un message construit hors de la frame ; `DetailsRef` est retiré ;
- `hint` et `hint_command` viennent du gabarit statique du message ; `hint_command` est cherchée
  dans le registre à la sérialisation, omise si son module est absent ;
- `field` est le `FieldPath` de `t3dd_base`, rendu en noms par la réflexion quand le type de
  départ est connu ;
- le format `t3dd.result.v1` de l'enveloppe ne change pas (§3.5.2).

Lot touché : `commandes-L1` (la porte, l'enveloppe et ses codes), qui attend `core-L1` comme
avant. Aucun test retiré ; `boundary_allocates_nothing` couvre toujours une erreur rendue à la
frontière.
