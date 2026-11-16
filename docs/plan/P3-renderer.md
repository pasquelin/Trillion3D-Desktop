# P3 — Renderer piloté par le GPU

| | |
|---|---|
| **But** | Un renderer où le GPU décide de ce qui est dessiné : scène GPU, culling en deux passes, meshlets, visibility buffer, éclairage clusterisé, upscaling temporel. Première comparaison chiffrée avec Unreal. |
| **Specs d'entrée** | `renderer-scene-et-culling.md`, `renderer-shading-et-eclairage.md`, `upscaling-temporel.md` ; à connaître : `geometrie-virtualisee.md` |
| **Références Trillion3D** | `trillion3d-geometrie-et-lod.md`, `trillion3d-lumiere-et-reflets.md`, `trillion3d-niveaux-de-rendu.md` |
| **Designs à produire** | `renderer.md`, `eclairage.md`, `upscaling.md`, `niveaux-de-rendu.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P2 validé |

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `renderer.md` | Scène GPU persistante à mises à jour incrémentales, culling GPU en deux passes avec HZB, draws indirects et compaction, meshlets, visibility buffer | `t3dd_renderer`, `t3dd_geometry` |
| `eclairage.md` | Matériaux décrits en données par un graphe de nœuds compilé en shader à la préparation des assets (DEC-052), appliqués en passe différée par tuiles ou par groupes, éclairage clusterisé, structure de la frame | `t3dd_material`, `t3dd_lighting` |
| `upscaling.md` | Upscaler temporel maison, intégration des upscalers des constructeurs, résolution dynamique, vecteurs de mouvement | `t3dd_upscale` |
| `niveaux-de-rendu.md` | Niveaux de rendu repris de Trillion3D : la table des valeurs par niveau, le choix automatique selon l'appareil, l'adaptation en cours de jeu, le changement à chaud, les budgets | `t3dd_render_levels` |

## Notions tirées de Trillion3D (DEC-057)

Trillion3D sert au web et donne des notions. Le renderer natif vise plus haut : il doit
faire mieux qu'Unreal dans tous les cas, et rien de ce que le navigateur impose ne le
bride. Chaque design de P3 lit ses études (`docs/regles/11-trillion3d.md`) pour :

- savoir ce qui a posé problème au mainteneur et comment il l'a réglé : chaque
  difficulté de son journal qui concerne aussi le natif a sa scène de non-régression
  (T3D-4) ;
- repérer les réglages qui méritent d'être exposés ; leurs valeurs sont des indices, les
  défauts de Trillion3D Desktop se mesurent sur la machine de référence (T3D-9) ;
- ne rien importer de ce que Trillion3D tient d'Unreal, que le mainteneur corrige en ce
  moment (T3D-10) ; les études datent d'avant cette correction et se remettent à jour en
  début de chantier (T3D-11).

**Niveaux de rendu.** Trillion3D Desktop gère des niveaux de rendu comme Trillion3D (T3D-5) : des
niveaux nommés, des groupes réglables séparément, un choix automatique selon l'appareil.
Un niveau est un jeu nommé de valeurs de réglages (REG-11) ; rien n'y est en dur. Le
natif ajoute des niveaux au-dessus de ceux du web ; à l'export, chaque niveau est ramené
à ce que Trillion3D sait faire (T3D-3). Chaque design de rendu, en P3 comme en P10,
déclare la valeur de ses réglages pour chaque niveau.

### Ce que l'étude des niveaux de rendu relève

`trillion3d-niveaux-de-rendu.md` (21 exigences, 12 questions) décrit le système dont
Trillion3D Desktop s'inspire :

| Trait | Dans Trillion3D |
|-------|-----------------|
| Niveaux | cinq : `smooth`, `balanced`, `fine`, `max`, `cinematic` ; plus le préréglage `auto` |
| Groupes | huit, réglables séparément : distance de vue, lissage des bords, effets d'image, ombres, textures, effets, lumière indirecte, végétation |
| Défaut | `max` n'écrit rien : c'est la valeur par défaut de chaque réglage |
| Sources | un registre à cinq sources, de la moins à la plus prioritaire : défaut, scène, qualité, application, éditeur |
| Choix automatique | une mesure courte du processeur et du GPU, gardée par appareil ; le monde s'ouvre à un niveau moyen pendant qu'elle tourne |
| En cours de jeu | les niveaux ne changent pas ; seules la résolution dynamique et la pression mémoire s'adaptent |
| Budgets | mémoire GPU, pools, mémoire CPU ; sous pression on affiche plus grossier, on ne refuse jamais |
| Garde-fou | aucun niveau ne dégrade l'erreur en pixels de la géométrie |

Pièges que l'étude relève dans Trillion3D, à ne pas reproduire : un réglage écrit à la
main sur un groupe fixé à un niveau nommé est enregistré sans effet (d'où REG-14) ; le
niveau le plus bas coupe toutes les ombres alors que son aide en promet ; aucune table
de coûts par niveau n'est publiée ; aucun outil ne permet à un agent de choisir un
préréglage ou de lancer la mesure.

Ce que `niveaux-de-rendu.md` ajoute pour un ordinateur (T3D-2) : des niveaux au-dessus
de `cinematic` si le matériel le permet, les écrans à haute fréquence, plusieurs API
graphiques, et un coût mesuré par niveau sur la machine de référence. Chaque valeur d'un
niveau reste un réglage modifiable (règle n°4).

## Défauts visés

| Défaut | Ce que P3 doit montrer |
|--------|------------------------|
| D7 | Aucun draw call par objet ; le CPU ne parcourt pas la scène à chaque frame. |
| D6 | Pas d'explosion de permutations : ubershaders, spécialisation tardive, pipelines connus au chargement. |
| D16 | Scène et caméra immobiles : culling, rastérisation et shading ne sont pas refaits. |
| D4, D2 | Mise à jour de la scène sans allocation, en parallèle. |
| D3, D15 | L'occlusion ne dépend pas d'une lecture GPU attendue. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-RND-1, T-RND-2, T-RND-3, T-RND-4, T-RND-5, T-CPU-2 | T-RND-10, T-RND-11, T-BUILD-3 |

Statut : l'upscaler maison et MetalFX sont mesurés ; DLSS et XeSS sont conçus sans être
mesurés ; un portage de FSR vers Metal est à évaluer. Le design isole chaque upscaler
tiers derrière la même interface.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-S1 1 M d'instances, 10 k meshes | `bench/rendu-1m-instances` | ≥ 60 fps sur la machine de référence |
| CMP-1 objets dynamiques | `bench/cmp-objets-dynamiques` | reproduit dans Unreal 5.8 |
| CMP-2 géométrie massive | `bench/cmp-geometrie-massive` | reproduit dans Unreal 5.8 |
| C-5 scène immobile | `bench/scene-immobile-gpu` | avec une vraie scène |
| C-1, C-2, C-3, C-6, C-7, C-8 | — | toujours mesurés |

Exemple : `examples/p3-scene` — une scène dense, pilotable par commandes.

## Comparaison avec Unreal

P3 ouvre la comparaison. Prérequis à réunir **pendant P2** (DEC-050) :

- Unreal 5.8 tourne déjà sur la machine de référence : un agent prépare les scènes, le
  mainteneur les lance ;
- les scènes CMP-1 et CMP-2 décrites sans ambiguïté dans leur fiche de banc, pour être
  reconstruites à l'identique des deux côtés ;
- les mêmes réglages d'affichage : résolution, fréquence, synchronisation.

La comparaison se fait sur Mac, où le backend d'Unreal est moins complet qu'ailleurs
(`docs/regles/08-machine-de-reference.md`). Le rapport le rappelle : un écart mesuré ici
ne se transpose pas tel quel à Windows.

## Surface de commande minimale

- scène de rendu : lire le nombre d'instances, de meshes, de meshlets, de lumières ;
- culling : lire les compteurs par passe, figer le culling pour inspection ;
- affichage de diagnostic : choisir la vue (visibility buffer, clusters, HZB, vecteurs de
  mouvement) ;
- upscaling : choisir l'upscaler, le rapport de résolution, réinitialiser l'historique ;
- matériaux et lumières : lister, créer, modifier, supprimer.

## Points d'attention tirés des specs

**Scène et culling**
- Unreal balaie toutes les primitives côté CPU, par vue et par frame, puis fait un second
  culling sur GPU : double travail.
- Un draw indirect par commande fusionnée, soumis par le CPU ; tri et fusion refaits à
  chaque frame.
- L'occlusion des objets classiques passe par des requêtes matérielles lues en retard.
- Une primitive modifiée renvoie son enregistrement complet et toutes ses instances.
- Bien fait chez Unreal, donc barre à dépasser : le culling d'instances sur GPU, avec arguments indirects et compteurs
  atomiques, est déjà le bon modèle.

**Upscaling**
- L'upscaler s'exécute en entier à chaque frame, même en pause.
- L'interface offerte aux upscalers tiers ne transmet ni masque de réactivité ni
  translucidité séparée.
- La résolution dynamique repose sur un modèle de coût que le source lui-même dit faux.
- Aucun SDK d'upscaler tiers n'est présent dans le source lu : leur contrat se lit dans
  leur propre documentation, pas dans la spec.

**Géométrie virtualisée, à anticiper**
- P10 construira la géométrie virtualisée sur les meshlets et le visibility buffer de P3 :
  le format de meshlet et le contenu du visibility buffer se décident ici en y pensant.

## Déroulé

1. Relire les specs ; lever les `[à vérifier]` décisifs.
2. Vérifier dans la documentation Apple les capacités Metal marquées `[à vérifier en P3]`.
3. Rédiger les trois designs, relecture de conformité, **STOP-design** pour chacun.
4. Après validation : implémenter par lots, mesurer, comparer avec Unreal.
5. `docs/rapports/RAPPORT-P3.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les trois designs portent `Statut : VALIDÉ`.
- [ ] C-S1 est mesuré ; CMP-1 et CMP-2 sont mesurés des deux côtés, captures à l'appui.
- [ ] Scène immobile : coût GPU mesuré et publié.
- [ ] L'exemple se pilote par commandes ; le rapport est déposé.
