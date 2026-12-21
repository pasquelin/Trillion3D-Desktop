# reglages — amendement 8
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 8 (2026-11-23, validé par DEC-233)** : ce que la relecture de `reglages-L1` (tour 3) a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un espace couleur nommé (`named:<clé>`) se garde dans `SettingValue` comme une clé de nom tassée (`SettingValue::Key(PackedKey)` : longueur puis lettres en base 37, 22 octets, pour que la valeur reste à 24 octets ; `PackedKey::pack` / `unpack` depuis et vers la `NameKey` de `t3dd_base`, sans tas), pas comme un texte ; un texte est refusé comme espace couleur : écrire, vider ou échanger un espace couleur, seul, facultatif ou en liste, n'alloue ni ne libère jamais ; le texte n'est fabriqué qu'à la lecture par une commande, hors de l'image | §3.9, §4, §6 |
| 2 | `FactSet::replace_owned(Box<str>, valeur)` garde le nom reçu pour un fait nouveau ; pour un fait connu, l'ancienne valeur et le nom en trop partent dans les listes à libérer | §3.7 |
| 3 | une adresse mal écrite d'un réglage dont le module est absent répond `ModuleAbsent` | §3.10 |

