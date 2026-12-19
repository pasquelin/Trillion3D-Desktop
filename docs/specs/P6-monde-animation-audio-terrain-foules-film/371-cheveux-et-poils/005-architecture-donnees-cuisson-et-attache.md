# Cheveux et poils — 3.1 à 3.9 : vue d'ensemble, modules, asset, données cuites, préfixe, cuisson, attache, cartes, chemins

Partie du design `003-cheveux-et-poils-sommaire-et-validation.md`.

## 3. Architecture

### 3.1 Vue d'ensemble

```
   018 import Alembic ──► sorte hair_curves (brute)
                              │
                 t3dd_hair_cook (programme de cuisson, DEC-332)
   guides · grappes · ordre aléatoire · compression · attache · visibilité cuite
   cartes · maillage lointain · fourrure générée · table de fibre · cache animé
                              │  sorte `hair` (pages par préfixe), `hair_cache`
                              ▼
   017 flux (budget unique) ──► pages de préfixe sur la carte
                              │
 ┌──────────────── image N, sur la carte, graphe de 012 ───────────────────┐
 │ 019 peau ─► racines ─► [hair_sim] guides ─► interpolation ─► élimination │
 │   ─► niveau continu ─► rastériseur (visibilité) ─► éclairage différé     │
 │   ─► composition dans l'image des surfaces ─► 032 (vitesse, couverture)  │
 │ ombre : visibilité cuite + volume de densité ; proxy dans les ombres 024 │
 └──────────────────────────────────────────────────────────────────────────┘
```

Le processeur n'écrit que les changements d'instance (apparition, attache, réglage, forme). Tout le
travail par image vit sur la carte.

### 3.2 Modules au choix et crates (DEC-101)

| Module | Crate | Contenu | Éteint ou non choisi |
|---|---|---|---|
| `hair` | `t3dd_hair` | composant `HairInstance`, attache, niveau, rendu, cartes, maillage lointain | aucune passe, aucun tampon ; les cartes ne sont pas déclarées à `015` |
| `hair_simulation` | `t3dd_hair_sim` | guides, solveur, interpolation guidée | les brins suivent la peau seule |
| `hair_fur` | `t3dd_hair` (fonction du même rendu) | fourrure générée, coques | les recettes `fur` sont refusées avec un code lisible |
| (cuisson) | `t3dd_hair_cook` | cuiseur dans le programme de cuisson de `018` | absent du jeu livré |

Un nouveau projet part avec `hair` actif, `hair_simulation` actif, `hair_fur` non choisi. Les trois
crates s'inscrivent dans `tools/crates.tsv` et `docs/regles/16-decoupage-en-crates.md` (demande au
conducteur, §14.3). Shaders en Slang, dans `t3dd_hair/shaders/`.

### 3.3 L'asset de chevelure

Une chevelure est une sorte `hair` du registre de `018`. Elle porte :

| Partie | Contenu |
|---|---|
| groupes | nom, forme par niveau (`strands`, `cards`, `mesh`, `off`), matière, réglages par défaut du groupe |
| brins | pages de points compressés, dans l'ordre aléatoire (§3.5) |
| guides | sous-ensemble choisi (§3.6), points rééchantillonnés pour le solveur |
| poids d'interpolation | un ou deux guides par brin, poids et décalage au repos |
| grappes | boîtes et cônes de normales, pour l'élimination |
| visibilité cuite | par point, une ombre propre directionnelle compacte (§3.16) |
| attaches | une par maillage cible déclaré (§3.7) |
| cartes | par niveau de cartes : géométrie et atlas (§3.8) |
| maillage lointain | un maillage simple et ses textures (§3.8) |
| proxy d'ombre | les cartes du niveau le plus bas, pour les ombres du décor (§3.17) |
| attributs | par brin : coordonnée de racine, graine, longueur, mèche (trois niveaux) ; par point : couleur, rugosité, occlusion, largeur, s'ils existent |
| textures dérivées | masque de follicules, textures projetées des brins (profondeur, tangente, couverture, attributs) sur un maillage choisi |

La forme d'un groupe se change à chaud, sans redémarrage (`CHV-F6`) : la donnée absente se demande au
flux ; en attendant, la forme disponible la plus proche s'affiche, et `hair.status` le dit.

### 3.4 Les données cuites des brins

| Donnée | Forme | Taille |
|---|---|---|
| position d'un point | 10+10+10 bits dans la boîte de sa grappe, plus 2 bits de type (début, milieu, fin) ; si l'erreur dépasse `hair.cook.position_error_um`, la grappe passe en 3 × 16 bits | 4 octets, sinon 8 |
| largeur | 8 bits, échelle de la grappe | 1 octet par point, ou 0 si la largeur suit la loi racine-pointe du groupe |
| tangente | tirée des points voisins dans le noyau ; jamais stockée | 0 |
| coordonnée le long du brin | tirée de l'index du point ; jamais stockée | 0 |
| en-tête de brin | premier point, nombre de points, guide 1 et 2, poids, graine | 16 octets |
| en-tête de grappe | boîte, cône des tangentes, origine, échelle | 32 octets |
| visibilité cuite | 4 octets par point au niveau `haut`, 2 sinon (§3.16) | — |

La compression se mesure : `bench/cheveux-memoire` publie octets par point et erreur en microns,
face aux 8 octets par point d'Unreal (`001` §7). Le cuiseur publie l'erreur atteinte dans
`cook.report`. La recette fixe l'erreur admise.

### 3.5 L'ordre aléatoire et le préfixe

**L'idée.** Le cuiseur range les brins de chaque groupe dans un **ordre aléatoire stratifié** : chaque
préfixe de longueur *n* couvre le cuir chevelu de façon régulière (tirage par cellules de la
coordonnée de racine, graine tirée du contenu). Un niveau de détail est un **préfixe** : les *n*
premiers brins, avec une épaisseur multipliée pour garder la surface projetée (§3.14).

**Ce que le préfixe donne.**
- **Le flux.** Les pages se rangent dans l'ordre : une chevelure lointaine n'a besoin que de ses
  premières pages. Le flux de `017` charge les pages du préfixe demandé, sous son budget unique.
  Unreal garde tout résident par défaut (`CHV-F5`).
- **Aucune copie par niveau.** Un seul jeu de brins sert tous les niveaux de brins.
- **Les grappes.** Une grappe groupe des brins voisins **dans un même rang de préfixe** : une page est
  un ensemble de grappes. L'élimination saute une grappe entière.

**Taille de page.** `hair.cook.page_bytes` (défaut 64 Kio, origine « à mesurer, `bench/cheveux-foule` »),
aligné sur l'étendue de `017`.

### 3.6 Les guides

- **Importés** si le fichier en porte (`018` les marque).
- **Sinon générés** : la recette donne `guides_ratio` (défaut 1/100, origine « à mesurer ») ; le
  cuiseur choisit des brins représentatifs par regroupement des racines et des formes.
- **Tirés d'os** (recette `guides = bones`) : une chaîne d'os du squelette de `019` devient un guide.
  Le guide suit alors la pose animée : un animateur règle la chevelure par un rig, sans simulation.
  La passe `hair_roots` lit les matrices courantes et précédentes de `019` §3.31 (demande R-CHV-9).
- **Mélange rig et simulation** : par groupe, `rig_blend` (0 = simulation seule, 1 = rig seul) mélange
  la pose du rig et la position simulée, guide par guide.
- **Simulation locale à un os** : par groupe, `local_bone` choisit un os (la tête, en général). Le
  solveur travaille dans le repère de cet os. `local_linear_scale` et `local_angular_scale` (0 à 1)
  disent quelle part de la vitesse et de la rotation de l'os passe aux guides. Un personnage qui court
  ou tourne vite ne secoue donc pas la chevelure plus que voulu.
- Rééchantillonnés à `hair.cook.guide_points` points (défaut 16, de 4 à 32).
- Chaque brin rendu reçoit **deux guides au plus**, avec poids et décalage au repos. Une mèche
  (identifiant de mèche) ne mélange pas deux mèches différentes.

### 3.7 L'attache

**Le problème.** La racine d'un brin doit suivre le cuir chevelu animé. Unreal demande un asset
d'attache par couple chevelure et maillage ; sans lui, il projette en jeu (`CHV-F8`).

**Notre voie.** La recette `hair` liste ses maillages cibles (`bind_to = [...]`). Pour chacun, le
cuiseur projette chaque racine sur le triangle le plus proche du maillage au repos, stocke triangle et
coordonnées barycentriques, et un repère local. L'attache **fait partie de la cuisson** : la clé de
contenu inclut le maillage. Changer le maillage relance la cuisson incrémentale de l'attache seule.

**En jeu.** Une passe lit les trois sommets déformés du triangle (`019` §3.31, position courante et
précédente), reconstruit le repère, place la racine et oriente le brin au repos. La position précédente
donne la vitesse.

**Maillage cible non déclaré.** Le cuiseur ne le connaît pas : `hair.bind` refuse avec
`hair.bind_target_not_cooked` et propose la commande qui ajoute la cible à la recette. Aucune
projection en jeu, donc aucune pointe à l'apparition (D15).

**Écart de forme.** Si le maillage déformé s'éloigne trop de la forme au repos (morphs forts), une
déformation douce par points de contrôle (fonctions de base radiales) corrige les brins. Le nombre de
points vient de la recette (`bind_rbf_points`, défaut 64, origine « à mesurer »).

**Cache de géométrie.** Une chevelure peut aussi s'attacher à un cache de géométrie (même voie :
triangles de la première image de topologie). `018` importe la sorte `geometry_cache` et renvoie son
cuiseur compressé à `019`, mais `019` ne l'a pas écrit : ce cache n'a pas encore de propriétaire pour
sa cuisson et sa lecture. Demande R-CHV-10 à `019`. D'ici là, l'attache à un cache est bloquée et
dite (`hair.bind_target_not_cooked`).

### 3.8 Les cartes et le maillage lointain

**Le générateur.** Dans `t3dd_hair_cook`, en Rust :
1. groupe les brins en mèches (identifiant de mèche, sinon regroupement par racine et forme) ;
2. pose une carte par mèche, alignée sur la direction moyenne ; ajoute des cartes croisées pour les
   cheveux courts ou crépus et une calotte (méthode publiée, `002` §4) ;
3. projette les brins de la mèche dans la texture de sa carte, en courbes 2D ;
4. optimise la géométrie et la texture par descente de gradient sur un rendu différentiable écrit
   par nous, d'abord carte par carte, puis toutes ensemble ;
5. range les textures dans un atlas **partagé entre niveaux de cartes** : un niveau plus bas réduit
   les triangles et réutilise les textures.

**Reproductible.** Graine tirée du contenu, calcul en ordre fixe, flottants en ordre fixe. La classe
de reproductibilité de `018` est `Tolerant { reason: "optimisation en flottants" }` tant que
`bench/cuisson-reproductibilite` ne montre pas l'identité. Bornes de la recette : cartes, triangles,
textures, taille d'atlas par niveau.

**Cartes apportées.** Une recette peut fournir ses cartes (maillage et textures importés) ; le
générateur est alors sauté.

**Maillage lointain.** Une coque simple de la chevelure, texturée par projection des brins
(profondeur, tangente, couverture, attributs). Les mêmes projections donnent les **textures
dérivées** d'un maillage choisi (barbe peinte) et le **masque de follicules** pour la peau (§3.3).

**Attache et mouvement des cartes et du maillage lointain.** Les cartes et le maillage suivent la
même peau et **les mêmes guides** que les brins :
- chaque sommet de carte reçoit à la cuisson un triangle d'attache (§3.7), puis un ou deux guides,
  avec poids et décalage au repos, choisis parmi les guides des brins de sa mèche ;
- la passe `hair_interpolate` déplace les sommets des cartes par la même formule que les brins ;
- le maillage lointain suit la peau par le triangle d'attache de chaque sommet, plus un décalage
  tiré des guides voisins, borné par `hair.lod.mesh_guide_weight` ;
- sans simulation, cartes et maillage suivent la peau seule, comme les brins.

**Aucun saut au passage brins → cartes** (promesse du §3.14). Pendant le fondu, brins et cartes lisent
les mêmes guides à la même image. Une carte reste donc posée sur sa mèche simulée. Essai :
`cards_follow_guides_without_pop` (sous vent et course, l'écart entre le centre de chaque mèche en
brins et sa carte reste sous `hair.lod.transition_max_offset_px` à l'écran, et FLIP entre images
voisines du fondu reste sous le bruit). Le banc `bench/cheveux-niveaux` le mesure en mouvement.

**Matière des cartes.** Les cartes déclarent leur classe à `015` par `ShadingClassDecl` (`015` §3.20) :
classe `hair_cards`, lobes de fibre, tangente tirée de la texture. Elles passent par le tampon de
visibilité de `014`, comme tout l'opaque, avec une couverture en test alpha tramé.

### 3.9 Table des chemins (DEC-142, DEC-148)

Le chemin se choisit au démarrage d'après les capacités lues de la carte (`gpu.*`). Aucun nom de
machine.

| Fonction | Capacité lue | Chemin 1 | Chemin 2 (repli) | Chemin 3 | Bloqué si |
|---|---|---|---|---|---|
| visibilité des brins | atomique min 64 bits sur image ou tampon | rastériseur différé 64 bits (§3.12) | 32 bits : profondeur 16 bits et identité locale à la tuile (§3.13) | lignes matérielles en deux passes | aucun calcul : cartes seulement, dit |
| trois couches | atomique 64 bits et mémoire lue suffisante | trois couches | un échantillon et filtre | — | — |
| simulation | calcul et lancement indirect | carte | processeur, borne réduite (`hair.sim.cpu_points_max`) | peau seule | — |
| calcul en parallèle des files | file de calcul asynchrone | simulation et volume sur la file asynchrone | file principale | — | — |
| rayons | sphères balayées | primitive matérielle (§3.19) | courbes de Metal | boîtes par segment | aucun rayon : dit |
| fourrure | même que visibilité | brins courts | coques | — | — |

Ce que la machine de mesure n'exécute pas (Vulkan, D3D12, sphères balayées) est **conçu sans être
mesuré**. Sur Metal, l'atomique 64 bits min existe sur macOS à partir d'Apple8, complet à Apple9
(étude `015/007`) ; ailleurs chez Apple, chemin 2.
