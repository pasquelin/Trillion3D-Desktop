# P3 — Renderer piloté par le GPU

| | |
|---|---|
| **But** | Un renderer où le GPU décide de ce qui est dessiné : scène GPU, culling en deux passes, meshlets, visibility buffer, éclairage clusterisé, upscaling temporel. Première mesure de C-10 sur nos scènes. |
| **Specs d'entrée** | `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` ; à connaître : `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` |
| **Références Trillion3D** | géométrie et niveaux de détail, lumière et reflets, `369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` |
| **Designs à produire** | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P2 validé |

## Techniques obligatoires (DEC-150)

Les techniques retenues pour ce chantier sont **verrouillées**. Elles sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md`. Un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Sujet ou design | Ce qu'il impose à ce chantier |
|-------|--------------------------------|
| `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | mesh shaders mesurés contre le calcul indirect, fusion de passes sur GPU à tuiles (T-GPU-8, T-GPU-10 à T-GPU-12) |
| `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | le rendu reste linéaire et flottant jusqu'à la passe de sortie (T-LAT-12) |
| Matières et éclairage | OpenPBR, visibility buffer de 64 bits avec plan B, scène GPU persistante, grille de lumières unique sans réservoir, LTC, décalques à grappes, banc de calibration (T-RND-1, T-RND-3, T-RND-4, T-RND-20 à T-RND-28) |
| Ombres | compteur de version des ombres et interface de visibilité réservés dès P3, niveaux d'ombre par palier (T-RND-29, T-RND-40) |
| Image temporelle | agrandisseur à nous en deux étages, contrat unique, vitesse universelle et masques, scène immobile, résolution dynamique (T-RND-41 à T-RND-44, T-RND-49, T-RND-50) |
| Brevets de rendu | listes de lumières déterministes puis un tirage par pixel, aucune règle de rejet d'historique par moyenne et écart-type (T-NON-2, T-NON-5) |
| Animation | une passe de skinning pour toutes les passes, vecteurs de mouvement par os (T-ANI-11) |
| Usages hors jeu | passes d'identifiants et AOV écrites depuis le visibility buffer, stéréo multivue et fovéation, caméra physique, projection hors axe (T-FILM-9, T-FILM-12, T-XR-3, T-XR-4, T-PV-1 ; DEC-182) |
| Interface en jeu | passe d'interface instanciée après la mise à l'échelle, shader de courbes de glyphes réservé (T-UI-4, T-UI-5 ; DEC-191) |
| Audio | scène de rayons partagée avec l'acoustique (T-AUD-8) |
| `372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` | matrices en double et rendu relatif à la caméra, ombres lointaines par décalage de cellule (T-MON-2 ; DEC-154) |
| Effets visuels | volume de froxels unique et grille de lumières lisible par les effets, décalques à grappes sur un seul niveau de grille (jamais de subdivision hiérarchique), passes de distorsion et de translucidité où les effets écrivent (T-EFX-5, T-EFX-9, T-EFX-16 ; DEC-199, DEC-202) |
| Export web | chemin 2 : peu de commandes d'API, passes fusionnées, dessin indirect de niveau 1 qui suffit à tout le rendu à l'export ; chemin 1 : rien (T-WEB-14 ; DEC-215) |

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | Scène GPU persistante à mises à jour incrémentales, culling GPU en deux passes avec HZB, draws indirects et compaction, meshlets, visibility buffer | `t3dd_renderer`, `t3dd_geometry` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` | Matériaux décrits en données par un graphe de nœuds compilé en shader à la préparation des assets (DEC-052), appliqués en passe différée par tuiles ou par groupes, éclairage clusterisé, structure de la frame | `t3dd_material`, `t3dd_lighting` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` | Upscaler temporel maison, intégration des upscalers des constructeurs, résolution dynamique, vecteurs de mouvement | `t3dd_upscale` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | Niveaux de rendu, sur le mécanisme de Trillion3D et avec notre propre échelle (DEC-071) : la table des valeurs par niveau, le choix automatique selon l'appareil, l'adaptation en cours de jeu, le changement à chaud, les budgets | `t3dd_render_levels` |

## Notions tirées de Trillion3D (DEC-057)

Trillion3D sert au web et donne des notions. Le renderer natif vise plus haut : il doit
tenir ses budgets dans tous les cas, et rien de ce que le navigateur impose ne le
bride. Chaque design de P3 lit Trillion3D (`docs/regles/11-trillion3d.md`) pour :

- savoir ce qui a posé problème au mainteneur et comment il l'a réglé : chaque
  difficulté de son journal qui concerne aussi le natif a sa scène de non-régression
  (T3D-4) ;
- repérer les réglages qui méritent d'être exposés ; leurs valeurs sont des indices, les
  défauts de Trillion3D Desktop se mesurent sur la machine de référence (T3D-9) ;
- employer nos noms et nos valeurs, à prouver par nos bancs (T3D-10) ; ces notions se remettent
  à jour en début de chantier (T3D-11).

**Niveaux de rendu.** Trillion3D Desktop gère des niveaux de rendu comme Trillion3D (T3D-5) : des
niveaux nommés, des groupes réglables séparément, un choix automatique selon l'appareil.
Un niveau est un jeu nommé de valeurs de réglages (REG-11) ; rien n'y est en dur. Le
natif ajoute des niveaux au-dessus de ceux du web ; à l'export, chaque niveau est ramené
à ce que Trillion3D sait faire (T3D-3). Chaque design de rendu, en P3 comme en P10,
déclare la valeur de ses réglages pour chaque niveau.

### Les niveaux de rendu de Trillion3D

`369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (21 exigences, 12 questions) décrit le système dont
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

**Le mécanisme, pas l'échelle (DEC-071).** L'échelle, les groupes
et leurs valeurs sont à nous : `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` choisit le nombre de niveaux, leurs noms et leurs
groupes, et mesure chaque valeur sur la machine de référence. Le tableau ci-dessus décrit
Trillion3D ; il ne fixe rien pour le moteur.

Exigences que ce design ajoute : un réglage écrit à la main sur un groupe fixé à un niveau
nommé prend effet ou se refuse (REG-14) ; l'aide d'un niveau dit exactement ce qu'il coupe,
ombres comprises ; une table publie le coût de chaque niveau ; un agent peut choisir un
préréglage et lancer la mesure.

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
| CMP-1 objets dynamiques | `bench/scene-objets-dynamiques` | scène fixe, rejouée à l'identique |
| CMP-2 géométrie massive | `bench/scene-geometrie-massive` | scène fixe, rejouée à l'identique |
| C-10 images par seconde | les deux bancs `scene-*` | budget de C-10 (`docs/regles/05-criteres-chiffres.md`), en moyenne et sur le 1 % le plus lent (DEC-069) |
| C-11 qualité d'image | — | **non mesuré** en P3 (DEC-074) : l'image n'a ni ombres ni ciel, aucun rendu hors temps réel ne lui correspond. Le rapport publie les captures ; la mesure commence en P3c |
| C-5 scène immobile | `bench/scene-immobile-gpu` | avec une vraie scène |
| C-1, C-2, C-3, C-6, C-7, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p3-scene` — une scène dense, pilotable par commandes.

## La mesure de C-10

P3 ouvre la mesure de C-10. Prérequis à réunir **pendant P2** (DEC-050) :

- la mesure est prête sur la machine de référence : un agent prépare les scènes, le
  mainteneur la lance ;
- les scènes CMP-1 et CMP-2 décrites sans ambiguïté dans leur fiche de banc, pour être
  rejouées à l'identique ;
- des réglages d'affichage fixes : résolution, fréquence, synchronisation ;
- les fonctions de rendu dites dans la fiche du banc : tant que le moteur n'a ni ombres, ni
  ciel, ni post-traitement, la mesure se fait sans eux. La mesure sur image complète se
  fait en P3c (DEC-065) ;
- le meilleur réglage raisonnable pour la scène, jamais bridé. Le rendu
  hors temps réel, image de référence de C-11 (DEC-075), est essayé pendant P2 ; il ne
  sert qu'à partir de P3c.

**Le budget de C-10 est un minimum (DEC-069).** Il se fixe pendant P2 : c'est le niveau le
plus bas admis. Chaque design de P3 dit ce qu'il apporte à C-10 et à C-11, et les deux se
lisent ensemble : plus d'images par seconde pour une image moins belle n'est pas un gain.
En P3, C-11 n'est pas encore mesuré (DEC-074) : les captures en tiennent lieu.

La mesure se fait sur Mac (`docs/regles/08-machine-de-reference.md`). Le rapport le
rappelle : un chiffre mesuré ici ne se transpose pas tel quel à Windows.

## Surface de commande minimale

- scène de rendu : lire le nombre d'instances, de meshes, de meshlets, de lumières ;
- culling : lire les compteurs par passe, figer le culling pour inspection ;
- affichage de diagnostic : choisir la vue (visibility buffer, clusters, HZB, vecteurs de
  mouvement) ;
- upscaling : choisir l'upscaler, le rapport de résolution, réinitialiser l'historique ;
- matériaux et lumières : lister, créer, modifier, supprimer.

## Points d'attention

**Scène et culling**
- Le CPU ne balaie pas toutes les primitives, par vue et par frame, avant un second
  culling sur GPU : ce serait un double travail.
- Aucun draw indirect par commande fusionnée soumis par le CPU, ni tri et fusion refaits à
  chaque frame.
- Aucune requête matérielle d'occlusion lue en retard.
- Une primitive modifiée ne renvoie ni son enregistrement complet ni toutes ses instances.
- Le culling d'instances se fait sur GPU, avec arguments indirects et compteurs atomiques.

**Upscaling**
- L'upscaler ne s'exécute pas en entier quand rien ne change, en pause par exemple.
- L'interface offerte aux upscalers tiers transmet le masque de réactivité et la
  translucidité séparée.
- La résolution dynamique repose sur un modèle de coût vérifié par la mesure.
- Le contrat d'un SDK d'upscaler tiers se lit dans sa propre documentation, pas dans la spec.

**Géométrie virtualisée, à anticiper**
- P10 construira la géométrie virtualisée sur les meshlets et le visibility buffer de P3 :
  le format de meshlet et le contenu du visibility buffer se décident ici en y pensant.

## Déroulé

1. Relire les specs ; lever les `[à vérifier]` décisifs.
2. Vérifier dans la documentation Apple les capacités Metal marquées `[à vérifier en P3]`.
3. Rédiger les quatre designs, relecture de conformité, **STOP-design** pour chacun.
4. Après validation : implémenter par lots, mesurer, comparer aux budgets de C-10.
5. Le rapport du chantier P3 (à écrire), puis **STOP-chantier**.

## Terminé quand

- [ ] Les quatre designs portent `Statut : VALIDÉ`.
- [ ] C-S1 est mesuré ; CMP-1 et CMP-2 sont mesurés, captures à l'appui.
- [ ] C-10 est publié scène par scène : le budget est tenu, l'écart à la cible est dit.
- [ ] Les captures côte à côte sont publiées ; C-11 est écrit « non mesuré » (il commence en P3c, DEC-074).
- [ ] Scène immobile : coût GPU mesuré et publié.
- [ ] L'exemple se pilote par commandes ; le rapport est déposé.
