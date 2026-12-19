# Le second tour de la relecture de `core-L1`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 4 de cette spec.

**Précision (2026-11-20, validé par DEC-230)** : le second tour de la relecture de `core-L1`.
Un texte laissait une place à chaque valeur qui le suit, mais un identifiant de 128 bits
(`StableId`, `AssetId`) en prend deux : `message!("cannot load {path} for {id}", …)` avec un long
chemin perdait l'identifiant. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `write_all` ne savait pas combien de places prend chaque valeur à venir | `EncodeArg::slots`, 1 par défaut, 2 pour une valeur écrite par `wide` ou `stable_id` (`StableId`, `AssetId`, et à travers une référence) ; `write_all` en fait la somme une fois, sans allocation ; une crate qui écrit une valeur de 128 bits redéfinit `slots` ; `checked` borne le nombre de noms, pas les places : une valeur qui ne tient plus est retirée et signalée, jamais décalée | §3.3, §4 |

Test ajouté (§12, L1) : `text_leaves_two_slots_to_an_identifier_after_it`. Aucune implémentation
existante ne casse (défaut à 1).
