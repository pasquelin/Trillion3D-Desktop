# trillion3d-niveaux-de-rendu — 1. Ce qu'est un niveau de rendu dans Trillion3D … 1.4 À quoi s'applique un niveau
Index : [trillion3d-niveaux-de-rendu.md](../trillion3d-niveaux-de-rendu.md)

## 1. Ce qu'est un niveau de rendu dans Trillion3D

### 1.1 Le vocabulaire

Trillion3D n'a pas de « profil » ni de « tier » de qualité sous forme d'objet nommé. Il a un seul
mécanisme, **la qualité du monde** (`world.quality`), fait de quatre éléments.

| Élément | Valeurs | Portée | Fichier |
|---|---|---|---|
| Préréglage (`preset`) | `smooth`, `balanced`, `fine`, `max`, `cinematic` ; plus `auto` ; `custom` en lecture seule | tout le monde : chaque groupe prend le niveau de son nom | `runtime/qualityNames.ts` |
| Niveau d'un groupe (`QualityLevel`) | les mêmes cinq noms ; plus `preset` pour rendre le groupe au préréglage | un groupe | `runtime/qualityLevels.ts` |
| Groupe de qualité (`QualityGroup`) | huit groupes (1.2) | un domaine de rendu | `runtime/renderSettings.ts` |
| Résolution (`QualityResolution`) | cinq modes, une échelle, un drapeau dynamique | l'image, hors groupes | `session/world/quality.ts` |

Il y a donc **cinq niveaux**, du moins coûteux au plus coûteux : `smooth`, `balanced`, `fine`, `max`,
`cinematic`. Le préréglage `auto` n'est pas un niveau : c'est le choix « chaque groupe prend le niveau
que la mesure de la machine lui donne » (section 3). `custom` n'est jamais écrit : `world.quality.preset`
le renvoie quand au moins un groupe posé par la page diffère du préréglage. Les niveaux 0 à 3 de la
mesure sont `smooth` à `max` ; la mesure ne donne jamais `cinematic`.

La table reprend une échelle de qualité à cinq rangs d'un moteur du marché (les commentaires du code
parlent de « la référence » et de ses rangs 0 à 4 : le rang 3 est le défaut, le rang 4 est `cinematic` ; le
commentaire de tête de la table dit que le niveau `cinematic` écrit « les valeurs de la cinquième rangée de la
référence »). Trillion3D a dévié de cette échelle quand une mesure l'a justifié (section 8).

**Provenance (T3D-10, DEC-071).** La table 10.0 donne la classe de chaque élément ; en résumé.
**Établis repris de l'app de référence** (le source le dit ; ne se reprennent pas) : l'échelle à cinq rangs et la
rangée de chaque niveau (les commentaires disent, réglage par réglage, que `smooth` est la première rangée
de la référence, `max` la quatrième, `cinematic` la cinquième), ses échelles de distance 0,4 à 10, le
découpage en groupes (les huit groupes en descendent pour l'essentiel : § 1.2), le groupe `foliage` et ses
valeurs 0 / 0,4 / 0,8, les valeurs de la table des ombres, pool de 4 096 pages compris (§ 2.3), celles des
textures, du ciel, du post-traitement, de la profondeur de champ, de la translucidité, de la diffusion sous
la surface, des sondes et de leurs caches, des reflets (§ 2), la part de débit des particules par niveau
(§ 2.9), les niveaux de l'anticrénelage temporel (§ 2.2), les tests, les poids, la machine d'indice 100 et
les seuils 18 / 42 / 105 / 115 de la mesure du matériel (§ 3.2), la pression du pool de géométrie (§ 3.4).
**Origine à établir (indices permis, à mesurer)** : les cinq étiquettes `smooth`, `balanced`, `fine`, `max`,
`cinematic` (aucune ligne ne dit qu'elles viennent de l'app de référence : elles servent d'étiquettes aux cinq rangs
repris), les étiquettes des niveaux de sondes d'écran, de reflets et d'anticrénelage, le brouillard
volumétrique, les paliers de la fraction de résolution par défaut. **Du mainteneur (notions à peser)** :
le mécanisme (niveaux nommés, groupes réglables séparément, choix automatique selon l'appareil, registre à
sources ordonnées, refus nommés, schéma généré), son histoire des réglages (§ 8), ses écarts déclarés, la
garde de cadence, la mesure en 3 s, les règles « aucune perte d'image » et « plus grossier, jamais refusé ».

### 1.2 Les huit groupes

> Provenance (DEC-071) : découpage et noms de groupes en grande partie repris de la référence (l'app de référence), établi
> par les commentaires qui parlent des « groupes de réglage de la référence » et des groupes « ombrage » et
> « paysage » qu'elle a et que Trillion3D n'a pas : **ils ne se reprennent pas ; seul le mécanisme des
> groupes est une notion**. Le groupe `foliage` est repris lui aussi du
> groupe de qualité de végétation de l'app de référence (message du commit `50653f063e` du 11 novembre 2026, relu par
> `git show -s`) ; seule la fusion de l'éclairage indirect et des reflets en un groupe, et la famille de
> réglages, sont du mainteneur (§ 10.0). Les seuils de la dernière colonne sont ceux de la référence (§ 3.2).

Le code compte **huit groupes**, pas sept : `foliage` a été ajouté le 11 novembre 2026 (commit
`50653f063e`, dont le message dit qu'il reprend le groupe de qualité de végétation de l'app de référence et ses trois
valeurs sous le maximum). Un commentaire de l'éditeur (`QualityPanel.tsx`) et `audit-parite.md` disent encore
« sept groupes ».

| Groupe | Ce qu'il règle | Réglages écrits | Indice de la mesure (3.2) |
|---|---|---|---|
| `viewDistance` | distance d'affichage des objets ; héberge aussi, sans niveau, le cut, la diffusion en continu, la résolution dynamique, le raster | 1 | min(CPU, GPU), 18, 42, 105 |
| `edgeSmoothing` | anticrénelage temporel | 2 | GPU, 18, 42, 115 |
| `imageEffects` | flou de mouvement, bloom, flou gaussien, profondeur de champ, film, occlusion ambiante, étalonnage, rayons de lumière | 31 | GPU, 18, 42, 115 |
| `shadows` | ombres (cartes virtuelles), brouillard volumétrique | 17 | min(CPU, GPU), 18, 42, 105 |
| `textures` | anisotropie | 2 | GPU, 18, 42, 115 |
| `effects` | ciel et atmosphère, volume de translucidité, diffusion sous la surface | 17 | min(CPU, GPU), 18, 42, 105 |
| `indirectLight` | sondes d'écran, reflets, cache de surface, GI des translucides, lumière du ciel, rebond | 25 | GPU, 18, 42, 115 |
| `foliage` | densité des instances et de l'herbe | 2 | GPU, 18, 42, 115 |

Chaque réglage du moteur appartient à un groupe, même quand aucun niveau ne l'écrit : la table
`SETTING_FAMILIES` (`runtime/settingFamilies.ts`) range les 53 familles de réglages (`viewDistance` pour
le raster, la diffusion, le cut, la résolution dynamique, l'exposition ; `shadows` pour les lumières
spéciales ; `effects` pour l'eau, les cheveux, les translucides…). La famille `skyQuality` se répartit sur
trois groupes. Un réglage « déclaré par règle » n'est écrit par un niveau que si la table du groupe le
liste (`RULE_FIELDS`) ; les autres ne sont jamais touchés par un préréglage.

### 1.3 Les autres choses qui tiennent lieu de niveau

| Notion | Valeurs | Qui l'écrit | Fichier |
|---|---|---|---|
| Niveau d'anticrénelage (`antialiasing`) | `off`, `low`, `medium`, `high`, `max` ; défaut `max` | `edgeSmoothing` | `post/taa/levels.ts` |
| Niveau des sondes d'écran (`screenProbes`) | `off`, `high`, `ultra`, `cinematic` ; défaut `ultra` | `indirectLight` | `bounce/screenProbeLevels.ts` |
| Niveau des reflets (`reflectionQuality`) | `off`, `medium`, `high`, `ultra`, `cinematic` ; défaut `ultra` | `indirectLight` | `contracts/reflectionLevels.ts` |
| Qualité du brouillard volumétrique | `off`, `low`, `high` (défaut), `ultra` | `shadows` | `contracts/volumetricFogOptions.ts` |
| Mode de résolution | `native` 1, `sharp` 1/1,5, `mixed` 1/1,7, `fast` 1/2, `turbo` 1/3 | page ou éditeur | `runtime/qualityNames.ts` |
| Module (`world.modules`) | actif ou non, avec parties | page, éditeur, qualité, scène | `docs/sdk/modules.md` |
| Profils de banc `desktop`, `mobile` | affichage 4112×2294 ratio 2 ou 2532×1170 ratio 3 ; limites de l'appareil, ou limites minimales de la spécification WebGPU | le banc seul | `bench/dawn/report/profiles.ts` |

Les profils de banc ne sont pas des niveaux : ils décrivent ce que l'appareil accorde pour vérifier que
le moteur s'ouvre sur un appareil modeste. Ils ne fixent aucun réglage.

### 1.4 À quoi s'applique un niveau

- **Global au monde, puis par domaine** : un préréglage fixe tous les groupes ; un groupe peut ensuite
  prendre son niveau propre, qu'aucun préréglage ultérieur ne remplace.
- **Par appareil, indirectement** : seul `auto` dépend de l'appareil, par la mesure gardée par adaptateur.
- **Par projet et par scène, côté éditeur** : le projet porte un jeu de réglages moteur, chaque scène peut
  porter le sien par-dessus (section 4).
- **Par effet** : les particules déclarent une part de débit par niveau du groupe `effects` (2.9).
- **Pas de niveau pour la physique** : elle n'a que des budgets (section 5).

