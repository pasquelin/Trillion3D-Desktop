# core — 3.11 `t3dd_math` : ce dont le moteur a besoin, l'interface commune, ce qu'il y a dessous … 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136) (partie 2/3)
Index : [core.md](001-core-sommaire-et-validation.md)

#### 3.11.4 Réversible : nos types, la bibliothèque à l'intérieur

DEC-102 veut que changer de bibliothèque ne limite rien. Trois formes possibles :

| Forme | Ce qu'un changement de bibliothèque toucherait | Temps de build | Vitesse | Ce qui empêche une autre crate de dépendre de la bibliothèque |
|-------|-----------------------------------------------|----------------|---------|----------------------------------------------------------------|
| **R1** types de la bibliothèque réexportés | **tout appel d'une méthode** de ces types dans tout le moteur, et tout format qui écrirait leur disposition | le plus court | aucun coût | rien : leurs méthodes sont celles de la bibliothèque |
| **R2** types à nous qui enveloppent, partout (`#[repr(transparent)]`, champ privé, méthodes `#[inline]` qui délèguent) | **l'intérieur de `t3dd_math` seulement** | plus long : `t3dd_math` compile les méthodes qui délèguent ; ne touche que `t3dd_math`, et seulement ce qui est employé est générique | nul si chaque méthode est mise en ligne : **à vérifier** (ci-dessous) | le champ privé : aucune crate ne peut atteindre le type de la bibliothèque |
| **R3** types à nous, simples (`#[repr(C)]`, `x, y, z`), pour les données stockées et les lots ; opérations par des fonctions de `t3dd_math` ; types de la bibliothèque seulement à l'intérieur | l'intérieur de `t3dd_math` seulement | le plus long côté API (chaque opération écrite) | une conversion à chaque opération isolée (chargement dans un registre SIMD) ; nulle dans un lot | aucun type de la bibliothèque n'est visible |

**Retenue : R2**, avec la disposition mémoire de R3 pour ce qui est **stocké** : les
composants et les documents stockent nos types simples (`Vec3`, `Quat`, `Mat4` à nous, champs
publics, sans alignement SIMD imposé), et les opérations isolées passent par les types
enveloppes (`Vec3A`, `Affine`…) dont la conversion depuis un type stocké est une méthode
`#[inline]`. C'est la forme qui laisse le choix ouvert au moindre coût : un changement de
bibliothèque ne touche que `t3dd_math`, la vitesse est celle de la bibliothèque si la mise en
ligne tient, et nos formats ne dépendent pas d'une disposition étrangère. L'API grandit à la
demande : une méthode n'existe chez nous que quand une crate en a besoin (pas de recopie
des centaines de méthodes de glam). `dev.math_usage.measure` le suit : par crate du moteur,
les éléments publics de `t3dd_math` (types, fonctions, méthodes, constantes) qu'elle nomme,
et les éléments publics que personne ne nomme — candidats au retrait. C'est une lecture du
texte, comme `dev.math_api.check` ; un relevé pour le rapport, sans seuil ni étape.

**Comment se vérifie le « sans coût ».** Banc annoncé `bench/maths-enveloppe` (code du
moteur, mesuré après l'implémentation) : les boucles M1 à M11 écrites avec nos types et
avec glam directement, sur la machine de mesure ; **seuil : dans le bruit** (écart sous
deux fois le plus grand écart interquartile). Plus un test de la crate qui compare, pour
quelques fonctions témoins, le code machine produit en `release` avec et sans
l'enveloppe (même nombre d'instructions).

**Comment le contrôle empêche une autre crate de dépendre de la bibliothèque.**

1. `crate-graph` refuse toute crate autre que `t3dd_math` qui dépend de `glam`, `wide` ou
   `ultraviolet` (DEC-072, déjà la règle ; le contrôle s'ajoute au lot d'outillage) ;
2. ces dépendances sont **privées** dans les métadonnées de `t3dd_math` (`public-deps` ne
   les nomme pas) ;
3. dans `t3dd_math`, un test refuse toute signature publique qui nomme `glam::`, `wide::`
   ou `ultraviolet::` (lecture du source par l'outillage, `dev.math_api.check`), et le
   champ des enveloppes est privé : une autre crate ne peut ni nommer ni atteindre un type
   de la bibliothèque. Limite : c'est une lecture du texte ; Cargo ne vérifie pas encore les
   dépendances privées (§2, EX-2), il le fera quand l'option sera stable.

**Aucune voie exacte dans le cœur** (DEC-122). L'égalité au bit près avec le moteur web
n'est plus un critère du cœur : aucun module `exact`, aucun code de Trillion3D dans le dépôt,
aucun test de valeurs de référence du web dans `t3dd_math`. Elle se traite à l'export
(`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, P8b ; exigence au §13), qui reçoit les chiffres de Q-M2 (§3.11.3) comme
information. **Garde-fou** : `crate-graph` refuse toute dépendance vers la crate
`trillion3d-math`, partout dans le workspace (et `cargo-deny` refuse sa licence) ; seuls les
projets de banc hors du workspace la lient.

**Les méthodes réécrites (DEC-122).** Pour les seuls calculs où la méthode de Trillion3D est
plus rapide que glam **hors du bruit** (§3.11.3, vérification de DEC-122 ; le seuil de 10 % tombe par DEC-130, sans changer la liste), la
méthode est **réécrite** dans `t3dd_math` :

- **une réécriture, pas une copie** : notre code, écrit sous nos noms, sur nos types stockés
  (`Vec3`, `Quat`, `Ray`, `Aabb`, `Sphere`, `Frustum`, `WorldPosition` : R2), selon
  `07-conventions-rust.md` (Rust sûr, aucune valeur en dur, commentaires en anglais) ; aucun
  fichier, aucun identifiant ni commentaire de Trillion3D n'entre ;
- **rien de ce qu'elle tient de l'app de référence** (DEC-071) : les méthodes ci-dessous sont des
  procédés publics du métier, et la lecture du §8 n'a rien trouvé de l'app de référence dans cette
  bibliothèque ; la relecture de conformité du lot L2 le vérifie méthode par méthode ;
- **rien d'autre** : ni ses fonctions transcendantes (`scalar::acos`, `scalar::trig`, tirées
  de fdlibm, origine Sun : elles n'entrent pas, et la question de leur licence tombe), ni son
  slerp, ni ses boîtes, ni sa décomposition, ses suites, ses couleurs ou sa géométrie des
  triangles ; slerp (M4-slerp) et interpolation de transformations (M10) prennent glam ;
- **mesurée après coup** : `bench/maths-enveloppe` (§12) compare chaque méthode réécrite à
  glam ; l'identité avec le web n'est pas demandée.

| Calcul | Méthode mesurée (forme de Trillion3D, pour mémoire) | Ce que nous écrivons | Où elle sert |
|--------|------------------------------------------------------|----------------------|--------------|
| M4-rotate `f64` | rotation d'un vecteur par un quaternion par deux produits vectoriels, en scalaire sur trois composantes | la même méthode, chez nous, en `f64` | `WorldPosition::offset_rotated` (§4) et toute rotation `f64` isolée ; en série : le lot `wide` (`f64x2`), DEC-123, §3.11.3 |
| M4-rotate `f32` | la même méthode, en `f32` scalaire (non par les types SIMD de glam) | la même, en `f32` | la rotation d'un `Vec3` par un `Quat` (types stockés), isolée ; en série : le lot `wide` (`f32x4`), DEC-123, §3.11.3 |
| M6 `f32` | test rayon contre boîte par dalles, en scalaire, axes l'un après l'autre | la même, **branche de l'inverse infini comprise** (§3.11.3, « Ce que la mesure ne tranche pas proprement », point 1) | `Ray` contre `Aabb`, isolé ; en série : le lot `wide` |
| M7 `f32` | marge d'une sphère contre six plans par produits scalaires sommés dans l'ordre, en scalaire | la même | `Sphere` contre `Frustum`, isolé ; en série : le lot `wide` |
| M8 `f32` | normalisation par division de chaque composante par la longueur, en scalaire | la même | normalisation d'un `Vec3` isolé ; en série : le lot `wide` |

Partout ailleurs, nos enveloppes (`Vec3A`, `Affine`, et celles qui naîtront à la demande, en
`f32` comme en `f64`) délèguent à glam (R2) ; les séries (`lanes`) de M1 (`f32`, `f64`), M5
`f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9 sont écrites sur `wide` (DEC-123) ; leurs
signatures ne nomment que nos types (tranches de `Vec3`, `WorldPosition`, `Aabb`…), la
disposition par paquets reste à l'intérieur de `t3dd_math`.

`std::simd` n'est toujours pas stable en 2026 (suivi https://github.com/rust-lang/rust/issues/86656,
lu le 2026-11-17) : la voie SIMD portable reste `wide` sur le canal stable (DEC-097).

