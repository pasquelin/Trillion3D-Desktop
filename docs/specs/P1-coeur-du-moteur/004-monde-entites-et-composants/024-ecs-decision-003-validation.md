# ecs — amendement 3
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 3 (2026-11-20, validé par DEC-233)** : ce que le premier tour de relecture d'`ecs-L1` a
trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `serde_json` prend l'option `float_roundtrip` dans `[workspace.dependencies]` : sans elle, la lecture d'un `f64` peut se tromper au dernier chiffre, et l'aller-retour exact (essai D) ne tient pas. `ecs-L1` écrit ce changement, seule exception à ses fichiers | §3.14, §10 |
| 2 | un flottant non fini (NaN, ±inf) est refusé à la lecture et à l'écriture par chemin (`OutOfRange`) : JSON ne sait pas l'écrire, il ne reviendrait pas | §3.14 |
| 3 | un nom lu passe par une règle que choisit l'appelant : `Intern` pour les scènes et les réglages ; `LookupOnly` pour les arguments des commandes, qui cherche le nom (`find_name`) et refuse un nom inconnu. Un client ne remplit donc pas la table des noms du moteur. Un nom n'est interné qu'après la lecture de la valeur entière | §3.14 ; `commandes.md` |
| 4 | après un refus, le champ refusé garde sa valeur d'avant la lecture (variante, option, élément de liste, coordonnée, code temporel) : l'appelant peut garder les entrées justes d'un document qui en contient de fausses | §3.14 |
| 5 | `check_bounds` descend dans les champs d'un composé imbriqué, sans allocation, et vérifie la forme d'une clé de texte : une commande qui écrit un composé entier voit un champ intérieur hors plage | §3.14 |
| 6 | les génériques publics de la crate sont ceux de l'amendement 2, point 3, plus `boxed_default<T>`, `value_as<T>`, `value_as_mut<T>`, s'ils restent utiles à la dérivation | §4 |
| 7 | le sous-ensemble des motifs n'admet l'échappement que des caractères de syntaxe (plus `-` dans une classe), et refuse un `]` ou un `}` seul, comme JSON Schema en mode unicode ; un motif est compilé une fois, sa classe en table d'intervalles | §3.14 |
| 8 | une plage posée sur une enveloppe se fusionne avec celle du champ intérieur, pour la lecture comme pour la règle des entiers de 64 bits | §3.14 |
| 9 | l'empreinte de forme mélange aussi le genre de l'élément d'une liste ou d'une option, et la source du format d'un code temporel | §3.14 |
| 10 | `t3dd_base` rend publiques une fonction des décimaux (`text.rs`) et `is_name_segment` (`label.rs`), que `label.rs`, `error.rs` et `t3dd_reflect` appellent : la règle `[a-z][a-z0-9_]*` et l'écriture des décimaux en un seul endroit. `ecs-L1` l'écrit, dans ces fichiers seulement | §4 ; `core.md` §4 |

