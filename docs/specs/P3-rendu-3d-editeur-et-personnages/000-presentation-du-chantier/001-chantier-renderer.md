# P3 — Renderer piloté par le GPU

| | |
|---|---|
| **But** | Un renderer où le GPU décide de ce qui est dessiné : scène GPU, culling en deux passes, meshlets, visibility buffer, éclairage clusterisé, upscaling temporel. Première comparaison chiffrée avec l'app de référence. |
| **Specs d'entrée** | `renderer-scene-et-culling.md`, `renderer-shading-et-eclairage.md`, `upscaling-temporel.md` ; à connaître : `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` |
| **Références Trillion3D** | `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/002-etudes-trillion3d-geometrie-et-lod.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md`, `trillion3d-niveaux-de-rendu.md` |
| **Designs à produire** | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P2 validé |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `etude-gpu-shaders.md` | mesh shaders mesurés contre le calcul indirect, fusion de passes sur GPU à tuiles (T-GPU-8, T-GPU-10 à T-GPU-12) |
| `etude-affichage-latence.md` | le rendu reste linéaire et flottant jusqu'à la passe de sortie (T-LAT-12) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | OpenPBR, visibility buffer de 64 bits avec plan B, scène GPU persistante, grille de lumières unique sans réservoir, LTC, décalques à grappes, banc de calibration (T-RND-1, T-RND-3, T-RND-4, T-RND-20 à T-RND-28) |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | compteur de version des ombres et interface de visibilité réservés dès P3, niveaux d'ombre par palier (T-RND-29, T-RND-40) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md` | agrandisseur à nous en deux étages, contrat unique, vitesse universelle et masques, scène immobile, résolution dynamique (T-RND-41 à T-RND-44, T-RND-49, T-RND-50) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` | listes de lumières déterministes puis un tirage par pixel, aucune règle de rejet d'historique par moyenne et écart-type (T-NON-2, T-NON-5) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | une passe de skinning pour toutes les passes, vecteurs de mouvement par os (T-ANI-11) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | passes d'identifiants et AOV écrites depuis le visibility buffer, stéréo multivue et fovéation, caméra physique, projection hors axe (T-FILM-9, T-FILM-12, T-XR-3, T-XR-4, T-PV-1 ; DEC-182) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | passe d'interface instanciée après la mise à l'échelle, shader de courbes de glyphes réservé (T-UI-4, T-UI-5 ; DEC-191) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | scène de rayons partagée avec l'acoustique (T-AUD-8) |
| `etude-monde-ouvert.md` | matrices en double et rendu relatif à la caméra, ombres lointaines par décalage de cellule (T-MON-2 ; DEC-154) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | volume de froxels unique et grille de lumières lisible par les effets, décalques à grappes sur un seul niveau de grille (jamais de subdivision hiérarchique), passes de distorsion et de translucidité où les effets écrivent (T-EFX-5, T-EFX-9, T-EFX-16 ; DEC-199, DEC-202) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | chemin 2 : peu de commandes d'API, passes fusionnées, dessin indirect de niveau 1 qui suffit à tout le rendu à l'export ; chemin 1 : rien (T-WEB-14 ; DEC-215) |

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | Scène GPU persistante à mises à jour incrémentales, culling GPU en deux passes avec HZB, draws indirects et compaction, meshlets, visibility buffer | `t3dd_renderer`, `t3dd_geometry` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` | Matériaux décrits en données par un graphe de nœuds compilé en shader à la préparation des assets (DEC-052), appliqués en passe différée par tuiles ou par groupes, éclairage clusterisé, structure de la frame | `t3dd_material`, `t3dd_lighting` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` | Upscaler temporel maison, intégration des upscalers des constructeurs, résolution dynamique, vecteurs de mouvement | `t3dd_upscale` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | Niveaux de rendu, sur le mécanisme de Trillion3D et avec notre propre échelle (DEC-071) : la table des valeurs par niveau, le choix automatique selon l'appareil, l'adaptation en cours de jeu, le changement à chaud, les budgets | `t3dd_render_levels` |

## Notions tirées de Trillion3D (DEC-057)

Trillion3D sert au web et donne des notions. Le renderer natif vise plus haut : il doit
faire mieux que l'app de référence dans tous les cas, et rien de ce que le navigateur impose ne le
bride. Chaque design de P3 lit ses études (`docs/regles/11-trillion3d.md`) pour :

- savoir ce qui a posé problème au mainteneur et comment il l'a réglé : chaque
  difficulté de son journal qui concerne aussi le natif a sa scène de non-régression
  (T3D-4) ;
- repérer les réglages qui méritent d'être exposés ; leurs valeurs sont des indices, les
  défauts de Trillion3D Desktop se mesurent sur la machine de référence (T3D-9) ;
- ne rien importer de ce que Trillion3D tient de l'app de référence, que le mainteneur corrige en ce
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

**Le mécanisme, pas l'échelle (DEC-071).** L'étude établit que l'échelle à cinq rangs,
le découpage en groupes et plusieurs de leurs valeurs viennent de l'app de référence. Ils ne se
reprennent pas : `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` choisit le nombre de niveaux, leurs noms et leurs
groupes, et mesure chaque valeur sur la machine de référence. Le tableau ci-dessus décrit
Trillion3D ; il ne fixe rien pour le moteur.

Pièges que l'étude relève dans Trillion3D, à ne pas reproduire : un réglage écrit à la
main sur un groupe fixé à un niveau nommé est enregistré sans effet (d'où REG-14) ; le
niveau le plus bas coupe toutes les ombres alors que son aide en promet ; aucune table
de coûts par niveau n'est publiée ; aucun outil ne permet à un agent de choisir un
préréglage ou de lancer la mesure.

Ce que `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` ajoute pour un ordinateur (T3D-2) : des niveaux au-dessus
du plus haut niveau de Trillion3D si le matériel le permet, les écrans à haute fréquence,
plusieurs API graphiques, et un coût mesuré par niveau sur la machine de référence. Chaque
valeur d'un niveau reste un réglage modifiable (règle n°4).

## Ce que P3 ne rend pas encore (DEC-065)

Les ombres, le ciel et l'atmosphère, la transparence et le post-traitement ne sont pas
de ce chantier : ils arrivent en P3c, après le premier éditeur (P3b). P3 rend des
surfaces opaques éclairées, sans ombre portée, et une image sans chaîne finale au-delà
de l'upscaling.

Ce que les designs de P3 doivent préparer pour autant :

- `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` décrit la structure de la frame en y réservant la place des ombres, du
  ciel, des surfaces transparentes et de la chaîne finale, pour que P3c s'y branche sans
  la refaire ;
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` dit comment une vue supplémentaire (une vue d'ombre, une seconde vue
  d'éditeur) réutilise la scène GPU et le culling ;
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` dit aussi comment un dessin en peu de lots, hors de la scène 3D, passe
  par le renderer : l'interface de P3b s'en sert.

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
| T-RND-1, T-RND-2, T-RND-3, T-RND-4, T-RND-5, T-CPU-2 | T-RND-10, T-RND-11, T-BUILD-3, T-GPU-8 (GPU à tuiles), T-RND-15 (matériaux physiquement fondés) |

Statut : l'upscaler maison et MetalFX sont mesurés ; DLSS et XeSS sont conçus sans être
mesurés ; un portage de FSR vers Metal est à évaluer. Le design isole chaque upscaler
tiers derrière la même interface.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-S1 1 M d'instances, 10 k meshes | `bench/rendu-1m-instances` | ≥ 60 fps sur la machine de référence |
| CMP-1 objets dynamiques | `bench/cmp-objets-dynamiques` | reproduit dans l'app de référence |
| CMP-2 géométrie massive | `bench/cmp-geometrie-massive` | reproduit dans l'app de référence |
| C-10 avance sur l'app de référence | les deux bancs `cmp-*` | plancher : plus d'images par seconde que l'app de référence, en moyenne et sur le 1 % le plus lent ; cible : le double (DEC-069) |
| C-11 qualité d'image | — | **non mesuré** en P3 (DEC-074) : l'image n'a ni ombres ni ciel, aucun rendu hors temps réel ne lui correspond. Le rapport publie les captures côte à côte ; la mesure commence en P3c |
| C-5 scène immobile | `bench/scene-immobile-gpu` | avec une vraie scène |
| C-1, C-2, C-3, C-6, C-7, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p3-scene` — une scène dense, pilotable par commandes.

## Comparaison avec l'app de référence

P3 ouvre la comparaison. Prérequis à réunir **pendant P2** (DEC-050) :

- l'app de référence tourne déjà sur la machine de référence : un agent prépare les scènes, le
  mainteneur les lance ;
- les scènes CMP-1 et CMP-2 décrites sans ambiguïté dans leur fiche de banc, pour être
  reconstruites à l'identique des deux côtés ;
- les mêmes réglages d'affichage : résolution, fréquence, synchronisation ;
- les mêmes fonctions de rendu des deux côtés : tant que le moteur n'a ni ombres, ni
  ciel, ni post-traitement, l'app de référence est réglé sans eux, et la fiche du banc le dit. La
  comparaison sur image complète se fait en P3c (DEC-065) ;
- l'app de référence dans son meilleur réglage raisonnable pour la scène, jamais bridé. Son rendu
  hors temps réel, image de référence de C-11 (DEC-075), est essayé pendant P2 ; il ne
  sert qu'à partir de P3c.

**L'app de référence est le minimum (DEC-069).** Ses chiffres, relevés pendant P2, sont le niveau le
plus bas admis. Chaque design de P3 dit ce qu'il apporte à C-10 et à C-11, et les deux se
lisent ensemble : plus d'images par seconde pour une image moins belle n'est pas un gain.
En P3, C-11 n'est pas encore mesuré (DEC-074) : les captures côte à côte en tiennent lieu.

La comparaison se fait sur Mac, où le backend de l'app de référence est moins complet qu'ailleurs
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
- l'app de référence balaie toutes les primitives côté CPU, par vue et par frame, puis fait un second
  culling sur GPU : double travail.
- Un draw indirect par commande fusionnée, soumis par le CPU ; tri et fusion refaits à
  chaque frame.
- L'occlusion des objets classiques passe par des requêtes matérielles lues en retard.
- Une primitive modifiée renvoie son enregistrement complet et toutes ses instances.
- Bien fait chez l'app de référence, donc barre à dépasser : le culling d'instances sur GPU, avec arguments indirects et compteurs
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
3. Rédiger les quatre designs, relecture de conformité, **STOP-design** pour chacun.
4. Après validation : implémenter par lots, mesurer, comparer avec l'app de référence.
5. `docs/specs/000-suivi/RAPPORT-P3.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les quatre designs portent `Statut : VALIDÉ`.
- [ ] C-S1 est mesuré ; CMP-1 et CMP-2 sont mesurés des deux côtés, captures à l'appui.
- [ ] C-10 est publié scène par scène : le plancher est tenu, l'écart à la cible du double est dit.
- [ ] Les captures côte à côte sont publiées ; C-11 est écrit « non mesuré » (il commence en P3c, DEC-074).
- [ ] Scène immobile : coût GPU mesuré et publié.
- [ ] L'exemple se pilote par commandes ; le rapport est déposé.
