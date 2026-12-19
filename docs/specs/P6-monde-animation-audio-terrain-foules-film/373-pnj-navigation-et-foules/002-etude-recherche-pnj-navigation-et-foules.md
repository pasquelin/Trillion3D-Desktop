# Étude de recherche — PNJ, navigation et foules : état de l'art 2024-2026, compléments

| | |
|---|---|
| **Chantier** | P6 |
| **Date** | 2026-12-19 (recherche web faite ce jour, DEC-313) |
| **Étude de base** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-…` à `011-etudes-etude-pnj-navigation-*.md` (2026-11-18, DEC-170 à DEC-172) |
| **Statut** | étude ; le conducteur la supprime après la validation de la spec |

## 1. Ce que cette étude ajoute

L'étude du 2026-11-18 couvre déjà la décision, la perception, le maillage, les chemins, l'évitement,
les liens, les foules, l'animation pilotée, le multijoueur, le débogage, les brevets et les
bibliothèques. Cette étude ne la refait pas. Elle :

1. **vérifie** les versions et les licences des bibliothèques au 2026-12-19 ;
2. **complète** quatre points demandés par la consigne : maillage incrémental, chemins
   hiérarchiques, champs de flux pour les grandes foules, foules de dizaines de milliers d'agents
   sur la carte graphique ;
3. **ajoute** les techniques récentes trouvées : loi d'interaction par temps de collision,
   dynamique par positions, couloir de navigation, chiffres publiés de jeux ;
4. **dit** ce que chaque technique donne, et le banc qui le montrera chez nous.

Aucun chiffre ici n'est une mesure de notre moteur. Chaque chiffre vient d'un jeu ou d'un article,
avec sa source.

## 2. Bibliothèques : état au 2026-12-19

Lu par l'interface de crates.io le 2026-12-19.

| Crate | Version | Mise à jour | Licence | Téléchargements | Rôle chez nous |
|-------|---------|-------------|---------|-----------------|----------------|
| `rerecast` | 1.0.0 | 2026-11-15 | MIT OU Apache-2.0 | 101 660 | génération : base de banc, puis gardée, adaptée ou réécrite |
| `polyanya` | 0.18.0 | 2026-10-27 | MIT OU Apache-2.0 | 122 845 | chemin à angles libres : comparateur et candidat |
| `landmass` | 0.9.4 | 2026-12-12 | MIT OU Apache-2.0 | 43 431 | navigation d'agents : comparateur seulement |
| `dodgy_2d` | 0.5.5 | 2025-04-24 | MIT OU Apache-2.0 | 44 866 | ORCA 2D : comparateur |
| `dodgy_3d` | 0.5.2 | 2024-12-15 | MIT OU Apache-2.0 | 6 020 | ORCA 3D : comparateur |
| `oxidized_navigation` | 0.12.0 | 2024-12-25 | MIT OU Apache-2.0 | 58 592 | écartée : liée à un autre moteur, ancienne |

Toutes les licences sont dans la liste blanche de `deny.toml` (MIT, Apache-2.0). La page de
documentation de `rerecast` indexée par un moteur de recherche montrait encore 0.3.2 : la page
était en retard sur crates.io, qui fait foi [source : docs.rs/crate/rerecast/latest, lu le
2026-12-19].

**Recast et Detour en C++.** La dernière version publiée au journal des changements est 1.6.0, du
2023-05-21 [source : https://recastnav.com/md_CHANGELOG.html]. Le projet avance par commits sans
version depuis. Licence Zlib. Il reste un comparateur de banc, jamais une dépendance (tout en Rust).

## 3. Maillage incrémental

**Constat.** Les moteurs du marché font tous la même chose : une tuile refaite entière quand sa
géométrie change, en tâche de fond.

- **Godot 4.3 à 4.5** : maillage par morceaux (« region chunks »), chacun cuit sur sa propre boîte
  avec la géométrie voisine incluse, et une bordure (`border_size`) pour que les bords se
  raccordent. La documentation conseille de cuire en fond en jeu [sources :
  https://docs.godotengine.org/fr/4.5/tutorials/navigation/navigation_using_navigationmeshes.html ;
  forum Godot, « Optimization of a large NavigationRegion2D… », 2024]. Un piège rapporté : la cuisson
  asynchrone rend un maillage vide si l'on découpe avant la fin [forum Godot, 2025].
- **Unity AI Navigation 2.0** : obstacles « creusés » dans le maillage ; un obstacle qui bouge ne
  creuse qu'à l'arrêt, après un délai réglable ; des problèmes de creusage sont encore signalés en
  avril 2026 [source :
  https://docs.unity3d.com/Packages/com.unity.ai.navigation@2.0/manual/AboutObstacles.html].
- **Génération sur la carte graphique** : travaux anciens (Oliva et Pelechano, CEIG 2012 ;
  Utrecht, MIG 2014, cartes de couloirs explicites) ; aucun travail 2024-2026 trouvé pour le
  maillage de jeu [sources : https://diglib.eg.org/handle/10.2312/LocalChapterEvents.CEIG.CEIG12.049-056 ;
  https://webspace.science.uu.nl/~gerae101/pdf/GPGPU-Accelerated_Construction_of_High-Resolution_Generalized_Voronoi_Diagrams_and_Navigation_Meshes_MIG2014.pdf].
  NVIDIA décrit en 2026 une voxélisation de centaines de millions de voxels en quelques
  millisecondes, pour des grilles de simulation [source :
  https://research.nvidia.com/labs/prl/sifakis2026dynamic/dynamic_grids.pdf]. C'est un indice :
  la voxélisation d'une tuile sur la carte est possible ; la suite (régions, contours) reste sur le
  processeur.

**Ce que nous en tirons** (inférence, à mesurer) :

1. **Cuisson avec le monde** (DEC-357) : chaque tuile porte l'empreinte de sa géométrie ; le cuit ne
   refait que les tuiles dont l'empreinte change.
2. **Correction en jeu par tuile, sous budget** (DEC-357) : une tuile sale part en tâche de fond ;
   elle est publiée d'un bloc à la fin du pas.
3. **Garder la couche de voxels compacte de la tuile** (le « cache de voxels » existe en option chez
   Unreal) : un obstacle qui bouge ne refait que la rastérisation de sa boîte, puis régions,
   contours et polygones de la tuile. Gain attendu : la collecte et la voxélisation, qui dominent
   [à mesurer par `nav-mise-a-jour`].
4. **Voxélisation sur la carte graphique** : un chemin écrit (DEC-142), choisi par banc
   seulement ; la régularité de l'image prime.
5. **Raccord des tuiles** : bordure de cellules autour de chaque tuile, comme Godot et Recast.

## 4. Chemins hiérarchiques

- **HPA\*** (Botea, Müller, Schaeffer, 2004) : secteurs, entrées, graphe abstrait ; une
  modification ne touche que les secteurs locaux [source :
  https://webdocs.cs.ualberta.ca/~mmueller/ps/hpastar.pdf].
- **HNA\*** (Rahmani et Pelechano, MIG 2017) : la même idée sur un maillage de navigation, avec un
  découpage en k parties à plusieurs niveaux, et des sous-chemins précalculés [source :
  https://www.cs.upc.edu/~npelechano/MIG2017_Rahmani.pdf].
- **Recast multi-fil avec A\*** (arXiv 2602.04130, février 2026) : 1 000 agents à plus de 350
  images par seconde ; l'article note que HPA\* perd l'optimalité et souffre des obstacles
  dynamiques [source : https://arxiv.org/html/2602.04130v1].
- **Polyanya** (Cui, Harabor, Grastien, IJCAI 2017) : chemin optimal à angles libres sur le maillage,
  sans lissage après coup ; crate `polyanya` 0.18.0.

**Ce que nous en tirons.** Deux niveaux : un **graphe de portails entre tuiles** (coûts mis en cache,
mis à jour à la publication d'une tuile) et une recherche **dans la tuile** (A\* sur polygones ou
Polyanya, choisi par banc). La perte d'optimalité du niveau haut se corrige par un raffinement du
dernier tronçon (inférence). `nav-chemins` compare A\* plat, A\* à deux niveaux et Polyanya en
longueur, temps et mémoire.

## 5. Champs de flux pour les grandes foules

- **Champs de flux par tuiles** (Emerson, Game AI Pro 1, ch. 23 ; Supreme Commander 2) : coût,
  intégration, flux ; cache par tuile ; centaines à milliers d'unités. Planet Coaster et
  Fieldrunners 2 s'en servent aussi [sources : Game AI Pro, ch. 23 ;
  https://www.gamedeveloper.com/audio/game-design-deep-dive-creating-believable-crowds-in-i-planet-coaster-i-].
- **Foules continues** (Treuille, Cooper, Popović, 2006) : la foule est un champ de densité ; la
  direction vient d'une équation eikonale. Une thèse de TU Delft (2024-2025) la porte sur la carte
  graphique, en plusieurs niveaux 3D, avec des accélérations de 5 à 1 000 fois sur le processeur
  [source : https://repository.tudelft.nl/file/File_d7517ead-ca46-4034-acd4-a891644d4dfb].
- **Solveur sur la carte graphique** : la méthode itérative rapide (FIM) est la forme parallèle de
  la marche rapide [source : https://arxiv.org/pdf/2106.15869]. Une thèse de NTNU trouve que le gain
  de la carte graphique est **moindre que prévu** pour les chemins de jeu, et que le précalcul gagne
  davantage [source : https://ntnuopen.ntnu.no/ntnu-xmlui/handle/11250/3031519].
- **Mémoire** : un champ par but et par tuile ; elle monte avec les buts distincts (Pentheny, Game
  AI Pro 1, ch. 24).

**Ce que nous en tirons.** Un champ de flux sert un **but partagé** par beaucoup d'agents (sortie de
stade, point de ralliement, place de marché). Calcul par tuile, sur le processeur en fond (Dijkstra
ou marche rapide sur la grille de la tuile), mis en cache, compté en mémoire. Le chemin sur la carte
graphique est écrit, choisi par banc. `nav-champs` mesure le point de croisement entre « N chemins »
et « un champ » selon le nombre d'agents par but.

## 6. Évitement local

- **ORCA** reste la base du jeu (Sunshine-Hill, Game AI Pro 3, ch. 19 : garanties souvent violées en
  pratique, d'où des réglages).
- **Loi d'interaction par temps de collision** (Karamouzas, Skinner, Guy, Physical Review Letters,
  2014) : l'énergie d'interaction suit l'inverse du carré du temps avant collision ; la loi forme
  seule des files et des goulets réalistes ; elle perd sa validité au-delà de 3 s et dans les foules
  très denses [sources : https://www.arxiv.org/abs/1412.1082 ;
  https://physics.aps.org/articles/v7/121]. Un article de 2026 garde la loi et remplace
  l'extrapolation linéaire par une prévision [source : https://arxiv.org/pdf/2612.14383].
- **Dynamique par positions** (Weiss, Litteneker, Jiang, Terzopoulos, MIG 2017 ; Computers &
  Graphics 2019) : les agents sont des particules ; les contraintes de non-collision se projettent ;
  « de l'ordre de cent mille agents » à cadence interactive, foules denses comprises [sources :
  https://www.math.ucla.edu/~cffjiang/research/crowd/weiss2017crowd.pdf ;
  https://web.cs.ucla.edu/~dt/papers/cag19/cag19.pdf].
- **ORCA sur la carte graphique** (Charlton et al., CGI 2019) : plus de 100 000 personnes à 60 images
  par seconde [source : https://arxiv.org/abs/1908.10107].
- **Champs de potentiel et dynamique agrégée sur la carte graphique** (Lombardo, Gadia, Maggiorini,
  IEEE Access, 2024) : grandes foules en temps réel par nuanceurs de calcul [source :
  https://air.unimi.it/retrieve/8fab3501-af71-4faf-966f-bfbfb10cd5eb/Massive_Crowd_Simulation_With_Parallel_Computing_on_GPU.pdf].

**Ce que nous en tirons.** Trois réalisations derrière une seule interface d'évitement : **ORCA** par
défaut aux niveaux proches (formes en capsule ou rectangle, choix des voisins par temps de
collision) ; **dynamique par positions** pour la foule dense (une projection par pas, stable, sans
oscillation) ; **rien** au niveau lointain. La loi du temps de collision sert de **référence de
réalisme** dans le banc `evitement` (débit dans un goulet, formation de files), pas de solveur.

## 7. Foules de dizaines de milliers d'agents

Chiffres publiés par des jeux (ni matériel ni commande de banc donnés) :

| Jeu | Chiffre | Comment | Source |
|-----|---------|---------|--------|
| Hitman: Absolution | ~1 200 personnages par zone, 500 à l'écran | foule à part, promue en PNJ complet à la demande | GDC Europe 2012, Fauerby ; https://gdcvault.com/play/1015315/Crowds-in-Hitman |
| Hitman 2 | 1 700 par niveau, 700 à l'écran ; simulation continue hors écran ; IA de foule à chaque image sur plusieurs cœurs, animation étalée | réserve de 30 PNJ invisibles, plus grande avec plus de cœurs | https://www.intel.com/content/dam/develop/external/us/en/documents/06-create-a-scalable-and-destructible-world-in-hitman2-807276.pdf |
| Assassin's Creed Unity | 10 000 figurants, 40 IA complètes, 120 modèles fins | recyclage d'IA | GDC 2015, https://www.gdcvault.com/play/1022141/Massive-Crowd-on-Assassin-s |
| Kingdom Come: Deliverance II | « des milliers de PNJ complexes » à 60 images par seconde ; branches simplifiées pour les PNJ lointains | niveaux d'IA, monde entier simulé | GDC 2026, Smrček ; https://gdcvault.com/play/1035718/Supporting-Thousands-of-NPCs-in |
| Cities: Skylines II | aucun plafond d'agents ; chemins par coût (temps, confort, argent) ; plusieurs cœurs | la limite est le matériel ; les chemins restent un gros coût du processeur | https://pcgamer.com/cities-skylines-2-has-no-cap-on-the-number-of-people-it-can-track-and-its-basically-the-matrix |

**Ce que nous en tirons.** Les jeux qui tiennent des milliers de PNJ font tous trois choses : une
**foule à part** du PNJ complet, une **promotion** sans saut, une **simulation simplifiée** hors
écran. Aucun ne règle le nombre par un **budget de temps**. Notre écart : le budget de temps d'IA par
pas (DEC-171) et le marché des niveaux (T-IA-1). Cible de travail, à confirmer par `foule-120` :
dizaines de milliers d'agents au niveau « foule », centaines au niveau « proche », dizaines au
niveau « héros », sur la machine de mesure.

## 8. Niveaux de détail de la simulation et de l'animation

- **Marché des niveaux** (Sunshine-Hill, « LOD Trader », Game AI Pro 1, ch. 14) : un budget réparti
  selon la probabilité qu'un défaut soit remarqué ; quelques dizaines de microsecondes par image.
- **Animation** : quatre niveaux alignés sur les niveaux d'IA, foule sur la carte graphique (spec
  019, §3.7, §3.33). Hitman 2 étale l'animation sur plusieurs images.
- **Branches simplifiées** pour les PNJ lointains (KCD II, AI and Games Conference 2025).

**Ce que nous en tirons.** Un seul score d'importance par PNJ (taille à l'écran, rôle, menace,
interaction récente, audibilité), lu par l'IA et l'animation ; le niveau d'IA borne le niveau
d'animation (spec 019, §3.7) ; le marché répartit le budget.

## 9. Couloir de navigation et suivi

Le couloir (bande de largeur donnée autour du chemin) laisse un agent dévier sans replanifier ;
Unreal l'offre en greffon expérimental (lecture `001-…`, §13). Detour tient aussi un « couloir de
polygones ». **Ce que nous en tirons** : le suivi garde le couloir de polygones du chemin ; il corrige
localement le début du couloir quand l'agent dérive ; il replanifie seulement quand le couloir est
coupé par une tuile publiée ou un lien fermé.

## 10. Brevets

Pas d'avis juridique. Recherches faites le 2026-12-19, sans résultat de brevet sur les champs de flux
de foule ni sur la dynamique par positions de foule ; absence de résultat ne vaut pas absence de
brevet. Les fiches de l'étude de base restent : US 10,702,778 (Disney, mise à jour du maillage
après un obstacle déplacé), US 8,810,590 (AMD, cases sur la carte et chemin global), US 12,403,402
(Bitpart AI, transcription vers réseau de tâches et directeur). DEC-172 impose leur relecture par un
conseil avant le code. Précautions gardées : état d'un lien = drapeau de coût ; pas de chaîne
« transcription vers réseau de tâches puis directeur » ; chemin de foule sur la carte écrit mais
éteint jusqu'à la relecture.

## 11. Ce qui n'est pas vérifié

- Les chiffres des jeux (§7) sont des résumés de pages ; aucune diapositive complète n'a été lue.
- Les matériels des articles de la carte graphique (2019, 2024) et de l'article Recast multi-fil.
- Le coût réel d'une tuile refaite avec cache de voxels : aucun chiffre publié trouvé.
- La date de la session de Smrček : GDC 2026 d'après le calendrier (10 mars, un mardi).
