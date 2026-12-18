# ecs — amendement 2
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 2 (2026-11-20, validé par DEC-233)** : ce que le lot `ecs-L1` (la réflexion) a précisé
là où l'esquisse du §4 laissait des points ouverts. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `TypeDesc` porte `value_kind` (le genre d'un type seul, pour un réglage qui est un nombre) ; `TypeKind` garde ses quatre valeurs, et l'élément d'une liste ou d'une option est décrit par `fields[0]` ; `ValueKind::List` porte `fixed` (taille d'un tableau) ; `ValueKind::Timecode` porte la source de son format (`TimecodeFormatSource` : `Unset`, `Fixed`, `Field`) | §3.14, §4 |
| 2 | `FieldDesc` porte `aliases` (anciens noms, §3.14) ; `VariantDesc` porte `kind` (champs nommés ou par rang) et `texts` | §4 |
| 3 | le trait `Reflect` gagne, avec un comportement par défaut, `variant_rank`, `select_variant`, `item_count`, `resize_items`, `push_item` ; le trait `Reflected` (`VALUE_KIND`, `TYPE_DESC`, `from_reflected`), `desc_of::<T>` et `FieldDesc::of::<T>` sont ce que la dérivation (L2) implémente. Ce sont les seuls génériques publics de la crate, nécessaires aux types fournis `Option<T>`, `Vec<T>` et `[T; N]` | §4 |
| 4 | le champ `texts` est toujours présent ; son contenu, construit par des fonctions constantes, n'est gardé qu'avec l'option `descriptions`. Cargo réunit les options d'une crate pour tout le workspace : un descripteur écrit à la main ailleurs ne compilerait pas avec un champ conditionnel. `display` est rangé dans `TypeTexts` et `FieldTexts`, qui portent aussi `multi_edit`, `order`, `group`, `category` pour L2 | §3.14, §4 |
| 5 | `ReflectError` gagne `TooShort`, `TextInvalid`, `NoDefault`, `DuplicateField`, `UnexpectedEvent` (codes `ecs.reflect_*`) ; `ReadError` porte l'erreur, le chemin, la position dans le texte et ce que le champ admet (`Admitted`) ; `ValueEvent::Null` (le `null` de JSON) ; `ReflectSeed` porte `error` et `key` et s'emploie par `&mut seed` | §4 |
| 6 | les motifs de texte : un sous-ensemble documenté de la syntaxe de JSON Schema, écrit en Rust sûr, en temps linéaire et sans allocation (`pattern_matches`, `pattern_is_supported` ; retirés par l'amendement 31 point 36, la vérification passe par `TextPattern::matches`) ; aucune bibliothèque d'expressions régulières. L2 refuse à la compilation un motif hors du sous-ensemble | §3.14, §10 |
| 7 | la liste fermée des unités : celles de la lumière (`PhotometricUnit`), dB, dBTP, LKFS, échantillons, `none` explicite, et `Count(nom)` pour un compte (workers, cascades) | §3.14 |
| 8 | la clé de texte : des segments `[a-z][a-z0-9_]*` reliés par des points (`menu.start`) | §3.14 |
| 9 | la clé de cellule : le type porteur `CellCoords` et sa forme texte (`L3:12,-4,0`) vivent ici ; le `CellKey` de L3 s'y convertit, une seule forme texte | §3.14, §4 |
| 10 | un champ `read_only` se charge comme les autres (un champ `saved` et `read_only` doit se relire de la scène) ; seule l'écriture par chemin (`resolve_mut`) le refuse. Une commande qui écrit une valeur entière vérifie elle-même ces champs (`commandes-L1`) | §3.14 |
| 11 | un élément sans valeur de départ (référence d'entité, nom, identité) se crée à partir de la valeur lue dans une liste ou une option ; un composé sans valeur de départ est refusé (`NoDefault`) ; `[T; N]` exige une valeur par défaut de `T` | §3.14 |
| 12 | l'empreinte de forme (FNV-1a sur 64 bits) couvre noms, alias, genres, unités et espace couleur ; un espace couleur nommé par le projet compte par son nom dès que `NameKey::as_str` est constante (`core.md` amendement 15) | §3.14 |
| 13 | un champ requis : le lecteur part de la valeur de départ et accepte un champ absent ; un drapeau de champ requis, s'il faut, est tranché par `commandes-L1` | §3.14 |
| 14 | ajouts publics : `resolve` (lecture par chemin), `check_field_paths_fit`, `FieldPathOverflow` ; un indice de liste compte 5 octets ; pour un tableau fixe, le dernier indice réel | §4 |
| 15 | types fournis en plus : `Mat3`, `Vec4` (vecteurs et matrices écrits comme des listes de nombres, les matrices colonne par colonne), `WorldPosition` (liste de 3 nombres) ; et, ajoutés par L1 parce que seule cette crate peut les fournir : `ColorSpace`, `PhotometricUnit`, `TickIndex`, `NanoDuration`, que `reglages.md` emploie | §4 |

