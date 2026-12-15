# Design — Le rendu : la carte décide de ce qu'elle dessine, rien n'est refait quand rien ne change (`render`)

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | **VALIDÉ** le 2026-12-14 par délégation du mainteneur (DEC-317), après trois relectures de conformité ; à relire par lui à son retour, avec les questions 8, 10 et 12 du §13.4 |
| **Date** | 2026-12-11 (reprise le même jour après sa conformité, G1 à G3, M1 à M13, faibles 1 à 13, et l'état de l'art) ; **reprise le 2026-12-13 pour DEC-316** (« je veux voir le moteur 3D moi dans l'editeur ») : premier lot court qui donne une image 3D, le reste en lots qui l'amènent au niveau visé (§14), le chemin de la première image 3D (§14.1), état de l'art revérifié (§8) ; **reprise le même jour après sa conformité** (G1 à G4, M1 à M8, faibles 1 à 10) : la passe finale et son lot (§3.20), l'état réel de chaque prérequis et la porte (§14.1, DEC-317), les choix tranchés par l'agent qui conduit (§13.4) ; **reprise le 2026-12-14 après sa seconde conformité** (A, B, moyens 1 à 8, faibles 1 à 8) : la passe finale jouée dans l'image et copiée sous Metal, en SDR d'abord (§3.20), la question 10 rendue au mainteneur et le chemin classé par porte (§14.1), la règle unique de la liste visible (§3.14) |
| **Specs d'entrée** | `docs/specs/renderer-scene-et-culling.md` (relue en entier le 2026-12-11, §17 compris) ; pour ce que le renderer porte du shading : `docs/specs/renderer-shading-et-eclairage.md` (§1 à §4.3, §11 à §14, §17.3 et §17.4) ; à connaître : `docs/specs/geometrie-virtualisee.md` (par l'étude du rendu, §2.2) |
| **Études d'entrée** | `docs/references/etude-rendu.md` (§2.0, §2.2, §4.3) ; `etude-matieres-eclairage.md` (§2.2, §2.3, §3.3, §4) ; `etude-gpu-shaders.md` (B-GPU-6, T-GPU-8, T-GPU-10 à 12) ; `etude-image-temporelle.md` (R3) ; `etude-ombres.md` (§10, question 8) ; `etude-usages-hors-jeu.md` (T-FILM-9, T-FILM-12, T-XR-3, T-XR-4, T-PV-1) ; `etude-monde-ouvert.md` (T-MON-2) ; `etude-animation.md` (T-ANI-11) ; `etude-interface-jeu.md` (T-UI-5) ; `etude-export-web.md` (T-WEB-14) ; `trillion3d-geometrie-et-lod.md` (§3, §8, §12) ; `trillion3d-lumiere-et-reflets.md` (§12.1, propositions du renderer). **Études verrouillées de DEC-150** (brief de P3, « Études d'entrée obligatoires ») et ce qu'elles imposent ici : `etude-gpu-shaders.md` (T-GPU-8, T-GPU-10 à 12 : §3.13, §8) ; `etude-affichage-latence.md` (T-LAT-12 : linéaire et flottant jusqu'à la passe de sortie, §3.20) ; `etude-matieres-eclairage.md` (T-RND-1, T-RND-3 : §3.10, §3.14) ; `etude-ombres.md` (T-RND-29 : §3.21) ; `etude-image-temporelle.md` (T-RND-43, T-RND-50 : §3.15, §3.17) ; `etude-brevets-rendu.md` (T-NON-2, T-NON-5 : §8) ; `etude-animation.md` (T-ANI-11 : §3.21) ; `etude-usages-hors-jeu.md` (T-FILM-9, T-FILM-12, T-XR-3, T-XR-4, T-PV-1 : §3.8, §3.19) |
| **Crates concernées** | `t3dd_renderer` (couche 3 ; bibliothèque et module `render`) ; `t3dd_geometry` (couche 3 ; bibliothèque sans module) ; par demande à leurs designs : `t3dd_frame`, `t3dd_gpu`, `t3dd_render_graph`, `t3dd_present` |
| **Designs dont celui-ci dépend** | `render-graph.md` (VALIDÉ, DEC-314), `gpu.md` (VALIDÉ, §3.2, §3.5, §3.7, §3.8, §3.13, §3.15, §3.16), `presentation.md` (VALIDÉ, §3.11, §3.13, §13.6), `frame.md` (VALIDÉ, §3.6, §3.9, §3.10), `ecs.md` (VALIDÉ, §3.7, §3.12), `scene.md` (VALIDÉ), `editeur.md` (VALIDÉ, §3.10, pas 10), `interface-de-jeu.md` (**BROUILLON**, §13.6 demande 14), `mires.md` (**BROUILLON** ; son amendement 1, le calibreur, validé par DEC-315 ; §15) ; **écrit contre le brouillon** `shaders-et-pipelines.md` (`cdc256433`, à sa porte, non délégué) : ce qui changerait s'il changeait est au §13.7 ; **amendements demandés, non écrits** le 2026-12-13 : G-R1, G-R2 (`gpu.md`), F-R1 à F-R3 (`frame.md`), F-R3, P-R1 à P-R3 (`presentation.md`), R-R1 (`render-graph.md`), E-R1 (`mires.md`, `editeur.md`) (§13.6) |

## Résumé pour le mainteneur (une page)

**Ce que c'est.** Le rendu prend les objets du monde (une caisse, un arbre, une ville) et les fait
dessiner par la carte graphique, pour chaque vue : la vue 3D de l'éditeur, l'écran du jeu, une
caméra de film, les deux yeux d'un casque. Ce design couvre le trajet de l'objet jusqu'à l'image :
comment la carte garde la scène, comment elle choisit ce qui se voit, comment elle dessine. La
couleur des matières et la lumière viennent ensuite (`eclairage.md`).

**Ce qu'Unreal fait, et ce que nous faisons mieux.**

1. Unreal **repasse toute la scène sur le processeur, pour chaque vue et à chaque image**, avant
   même que la carte ne travaille, puis refait une partie du tri sur la carte. Ici, **le processeur
   ne parcourt jamais la scène** : la carte garde la scène dans sa mémoire et décide seule de ce qui
   se voit, objet par objet puis paquet de triangles par paquet. Le travail du processeur par image
   ne dépend ni du nombre d'objets ni du nombre de passes.
2. Unreal envoie **un ordre de dessin par combinaison d'objet et de matière** visible. Ici, il y a
   **au plus huit ordres de dessin par vue pour la géométrie**, quelle que soit la scène : la carte remplit elle-même
   le contenu de chacun.
3. Pour savoir ce qui est caché derrière un mur, Unreal **demande à la carte et lit la réponse une
   image ou plus en retard** : un objet qui sort de derrière un mur apparaît en retard. Ici, la carte
   **teste dans la même image**, en deux temps (ce qui était visible, puis le reste contre la
   profondeur fraîche) : **aucun retard, aucune apparition tardive, jamais d'attente.**
4. Quand **un seul objet bouge parmi cent mille**, Unreal renvoie toute sa fiche et toutes ses
   copies à la carte. Ici, **64 octets** partent, ceux de l'objet qui a bougé.
5. **Quand rien ne bouge** (ni la scène, ni la caméra), Unreal refait tout. Ici, **la carte ne fait
   rien pour la vue** : l'image d'avant est gardée. Dans l'éditeur, quand seul un panneau change, la
   vue 3D ne coûte rien.

**Ce qu'il fait mieux pour l'image** : aucune apparition tardive, aucun saut de niveau de détail
qui clignote (une marge entre monter et descendre), des objets précis au millimètre à des milliers
de kilomètres de l'origine, des vecteurs de mouvement pour tous les pixels (une image plus nette
après l'agrandissement d'image).

**Le premier lot** (`rendu-L1`, court : DEC-316 demande qu'un premier lot donne tôt une image 3D)
donne **une première image 3D vraie**, sur Metal : des objets de la scène (boîtes, sphères, cylindres,
tores, un sol), à leur vraie place, vus par une vraie caméra qu'on déplace par commande, dessinés par
la carte. **Deux règles de ce design** (non de DEC-316) : l'image se fait sur l'architecture
définitive (scène gardée sur la carte, tri des objets visibles par la carte, un seul ordre de dessin,
tampon de visibilité), et rien de ce qu'on écrit pour elle n'est à jeter : la lumière simple (un
soleil et une lumière d'ambiance) reste, quand `eclairage.md` apporte la vraie, pour un projet sans
module de lumière et en vue de diagnostic (§3.16) ; l'image passe à l'écran par la passe finale de
`present`, en SDR d'abord (§3.20). On la voit d'abord dans une fenêtre du moteur (l'exemple
`examples/p3-premiere-scene`), **puis dans l'éditeur** : par le calibreur (`calibreur-apercu`, temps
2b), qui lance cette fenêtre depuis l'éditeur dès la fin du lot, puis dans la vue 3D même au pas 10
d'`editeur.md` (§14.1). Le second lot (`rendu-L2`) complète le socle (rien n'est refait quand rien ne
change, deux sortes de faces, élimination plus fine, table mesurée) ; les autres lots amènent l'image
au niveau visé (occlusion, niveaux de détail, mouvement lissé, blocs).

**Ce qu'il faut avant le premier lot** (§14.1) : ce design validé (DEC-317 le délègue à l'agent qui
conduit) ; **deux réponses du mainteneur** : la porte de P1 pour le graphe de rendu et ce qui en
dépend (question 10), et la porte de `shaders-et-pipelines.md` (non déléguée) ; **treize amendements**
à écrire (six pour `shaders-et-pipelines.md`, cinq de ce design, deux de `render-graph.md`) ; et
**quatorze lots d'autres designs** : la chaîne des shaders (`gpu-L6`, `shader-L1`, `shader-build-L1`,
et le banc qui choisit le compilateur), le dessin sous Metal (`metal-pont-dessin`, `gpu-L5`, `gpu-L7`,
`metal-dessin`), le graphe de rendu (`graphe-L1`, lancé mais non fusionné avant la question 10,
`frame-graphe-remplace`, `graphe-sortie`), la lecture des mouvements (`frame-consommateurs`,
`present-consommateurs`) et la passe qui montre juste à l'écran une image linéaire
(`present-passe-finale`). **Trois sont longs** : `graphe-L1`, `shader-L1` et `shader-build-L1` ; les
autres sont courts. **Trois** peuvent partir sans le mainteneur (`metal-pont-dessin`,
`frame-consommateurs`, le banc des shaders), plus `geometrie-L1` de ce design ; six attendent la seule
porte de P1 (question 10) ; cinq attendent les deux portes, celle de P1 et celle de
`shaders-et-pipelines.md` (et `noyaux-L1` aussi, pour `rendu-L2`).

**Ce qui est tranché, et ce qui revient au mainteneur** (§13.4) : dix choix tranchés le 2026-12-13
par l'agent qui conduit selon ma recommandation (DEC-090, DEC-317), que le mainteneur peut reprendre ;
les plus importants : tester les objets cachés en deux temps dans la même image, sans retard ; faire
entrer l'image dans l'éditeur par le calibreur d'abord, dans la vue 3D au pas 10. **Reste au
mainteneur** : la question 10 (le chemin de la première image avant la porte de P1 ; recommandé : oui,
comme DEC-258) et, dans le même questionnaire, la question 12 (la tonalité par défaut, P-R3) ; la porte de `shaders-et-pipelines.md` ; et la question 8, tranchée (b) par le
mainteneur (DEC-319) : la géométrie dense avancée (amendement 3).

## 1. Objectifs et non-objectifs

**Objectifs dans P3.**

- Une **scène de la carte persistante** (`DeviceScene`), une par appareil, mise à jour **par
  différences** : une fiche par objet qui change, jamais la scène entière ; **aucun parcours de la
  scène par le processeur**, ni par vue ni par image (EX-1, EX-4, EX-6, SCN-F1, SCN-F7).
- **Un seul chemin pour tous les objets** : ni « statique en cache » ni « dynamique reconstruit » ;
  ce qui bouge et ce qui ne bouge pas passent par les mêmes tableaux et le même tri (Q-2, SCN-F4).
- L'**interpolation des objets qui bougent sur la carte, à l'instant de chaque vue** (demande de `frame.md` §3.9), par une
  **réserve des mobiles** qui ne coûte qu'aux objets en mouvement.
- **L'élimination entièrement sur la carte**, en deux phases, avec une pyramide de profondeur de
  l'image courante, au grain de l'objet puis du paquet de triangles (T-RND-1), **sans aucune lecture
  attendue** (EX-10, D3, D15) ; une hiérarchie de blocs pour que le coût par vue ne soit pas
  linéaire en taille de scène (EX-6).
- Des **paquets de triangles** (« paquets », en anglais *meshlets*) faits par nous, au format fixé tôt
  pour servir aussi aux rayons et à la géométrie virtualisée de P10 (T-RND-2, DEC-146).
- Des **niveaux de détail** choisis par l'erreur en pixels, avec une marge, stables pour une même
  vue, forçables partout (EX-11, Q-7).
- **Peu d'ordres de dessin** : un par groupe de tramage et par phase, remplis par la carte (D7,
  T-GPU-11) ; deux chemins de tramage (instances de paquets, et shaders de maillage) derrière une
  interface, départagés par une table mesurée par carte (T-RND-2, B-GPU-6).
- Le **tampon de visibilité** : pour chaque pixel, la profondeur et « quel triangle de quel objet »
  (T-RND-3), base du shading des matières de `eclairage.md`, des passes d'identifiants du film
  (T-FILM-9) et de la **vitesse universelle** (T-RND-43).
- **Une table des vues commune** à toutes les vues d'une image (principale, éditeur, captures, yeux,
  murs d'un plateau de tournage, et les vues d'ombre de P3c) ; projections hors axe et caméra
  physique (T-PV-1, T-FILM-12) ; stéréo en un seul tour de géométrie (T-XR-3).
- **L'assemblage d'une sortie** : le renderer construit une contribution par sortie au graphe de
  rendu et offre aux autres modules de rendu des **sections** où déclarer leurs passes (matières,
  lumière, agrandissement, aides) ; `eclairage.md` en fixe le contenu.
- **La vue exportée** que l'éditeur compose sans copie (`editeur.md` §3.10, `interface-de-jeu.md`
  demande 14), et les **dessins d'aide** hors de la scène (lignes, grille, poignées) en peu de lots.
- **Une lumière simple** dans le premier lot (§3.16), pour voir la scène avant `eclairage.md` ; quand
  celui-ci prend la section `Lighting`, elle devient la vue de diagnostic « lumière simple »
  (`render.debug.view plain_light`) : rien n'est jeté.
- Tout pilotable (`render.*`), tout réglable, un module, des sous-modules au choix.

**Non-objectifs.**

| Ce qui n'est pas ici | Où |
|----------------------|----|
| Les matières, leur graphe, leur shading par classement des pixels ; la grille de lumières ; la structure de la frame après la géométrie | `eclairage.md` (P3) : ce design lui donne le tampon de visibilité, la liste des paquets visibles et les sections (§3.9) |
| L'agrandissement d'image, l'historique temporel, la résolution dynamique | `upscaling.md` (P3) : ce design lui donne la vitesse universelle et les masques (§3.15) |
| La table des niveaux de rendu | `niveaux-de-rendu.md` (P3) : chaque réglage d'ici y reçoit sa valeur par niveau |
| Ombres, ciel, transparence, image finale | P3c (DEC-065) : ce design réserve leur place (§3.21) |
| Le transcodage des pages par la carte comme chemin par défaut, les ressources éparses, les ombres virtuelles, les rayons sur la coupe, les cas difficiles | P10 (`geometrie-virtualisee.md`) : le format de paquet en réserve les champs (§3.7) ; la hiérarchie à l'image, son format, sa résidence, son disque compressé et le tramage logiciel sont avancés (amendement 3, `render_dense`) |
| L'import et la cuisson des maillages | P4 (`assets.md`) : il emploiera `t3dd_geometry` et le même format |
| Le skinning et la déformation | P6b (`animation.md`) : ce design en réserve l'entrée (§3.21) |
| Les primitives de la carte (bandes, coupures, lot indirect, noyaux communs) | `gpu.md` (VALIDÉ) |
| Les passes déclarées, la garde, la mémoire de travail | `render-graph.md` (VALIDÉ) |
| Recettes, variantes, porte de chargement, chaîne de repli | `shaders-et-pipelines.md` (à sa porte) |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Le processeur ne parcourt jamais la scène** : le temps processeur du rendu par image et par vue est constant, quel que soit le nombre d'objets (Unreal : balayage de toutes les primitives par vue et par image, appel virtuel par primitive visible, tri et fusion par passe) ; seuil proposé : au plus **50 µs par image plus 5 µs par vue** pour les nœuds du rendu sur la machine de mesure, de 10³ à 10⁶ instances | SCN-F1, SCN-F2, SCN-F11, §10 de la spec | `bench/rendu-1m-instances` (temps processeur des nœuds du rendu, 10³ à 10⁶ instances, 1 à 8 vues) ; `cmp-objets-dynamiques` (profileur des deux côtés) |
| **Au plus huit ordres de dessin par vue pour la géométrie** (quatre groupes de tramage, deux phases ; les passes plein écran et de calcul de la vue sont en nombre fixe, connu à la compilation), quelle que soit la scène (Unreal : un dessin indirect par commande fusionnée, qui croît avec les combinaisons visibles) | SCN-F3, SHG-F5 | compteur `render.cull.stats` (`draws`) sur tous les bancs ; essai `draw_count_does_not_grow_with_the_scene` |
| **Aucune lecture en retard pour l'occlusion** : latence de zéro image, résultat conservateur, jamais d'attente du processeur (Unreal : requêtes matérielles lues une image ou plus tard, boîtes élargies par heuristique, apparitions tardives) | SCN-F5, CL-8, CL-9 | essai `occlusion_never_loses_a_visible_meshlet` (tampon de visibilité identique avec et sans occlusion, mille poses tirées au hasard) ; `bench/rendu-occlusion` (temps de la carte, avec et sans) |
| **Un objet qui bouge envoie 64 octets** (son enregistrement de pas, lu tel quel par la carte) ; un changement de matière ou de maillage, une fiche fixe de 32 octets ; rien de plus (Unreal : la fiche entière, 704 octets, et toutes les instances de la primitive) | SCN-F7, CL-3 | `render.scene.get` (`bytes_sent`) ; essai `one_moved_instance_among_100k_sends_one_record` |
| **Scène et caméra immobiles : aucune passe de la vue n'est soumise** (Unreal : tout refait) | EX-1, §4.3 de la spec, SHG-F3 | `bench/scene-immobile-gpu` avec une vraie scène (C-5) ; essai `still_view_submits_none_of_its_passes` |

**C-10 et C-11.** **C-10** (plus d'images par seconde) : quatre leviers mesurés. (1) Le temps
processeur du rendu ne dépend plus de la scène : sur les scènes `cmp-*`, la part processeur
d'Unreal (visibilité, pertinence, commandes) disparaît. (2) La géométrie n'est tramée **qu'une
fois** (le tampon de visibilité ; Unreal la trame deux fois, prépasse complète puis passe de base,
SHG-F5), et la matière n'est évaluée **qu'une fois par pixel visible** (`eclairage.md`). (3)
L'élimination au grain du paquet de triangles, avec l'occlusion de l'image courante, retire des
triangles qu'Unreal trame pour ses objets classiques. (4) Sur les cartes à tuiles, le tramage de la
visibilité garde l'élimination des surfaces cachées du matériel (aucun effet de bord dans le
fragment du chemin opaque, §3.14). **C-11** (une image plus belle) : aucune apparition tardive
(occlusion sans retard), aucun scintillement de niveau de détail (marge et erreur sous le pixel),
précision au millimètre loin de l'origine (rendu relatif à la caméra en deux flottants), vitesse
écrite pour tous les pixels (moins de traînées après l'agrandissement), cisaillement exact. C-11 ne
se mesure pas en P3 (DEC-074) : le rapport publie les captures côte à côte. Rien ici ne baisse la
qualité pour gagner du temps : un dépassement de capacité grossit le détail **avec une marge et
le dit**, jamais en silence.

## 2. Exigences reprises des specs

### `renderer-scene-et-culling.md` : les treize exigences

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 scène et caméra immobiles : coût quasi nul, travail selon ce qui change | §3.17 : empreintes des passes, sortie de vue gardée, aucune passe soumise ; mises à jour par différences (§3.5) ; caméra qui bouge sur scène immobile : rien d'envoyé à la carte, processeur constant |
| EX-2 notifications regroupées, typées, appliquées à un point unique, ensembles avant/après pour les extensions | §3.4 : deux canaux de publication du module, par pas, enregistrements typés (ajout, retrait, changement de maillage, de matières, de drapeaux ; placement à l'ajout) ; pris en un seul point de l'image, une fois par appareil et par pas (`SceneIntake`, §3.5) ; les abonnés (ombres de P3c, géométrie virtualisée) lisent le **journal des changements de scène** de l'image (`SceneChangeLog`, §3.21) |
| EX-3 mise à jour en parallèle, sans allocation, gros lots compris | §3.5 : places prises par plages d'un coup, remplissage parallèle (les unités de la passe découpable `scene_upload`), capacités réservées aux points de service avec une marge ; une arrivée qui dépasse la marge reçoit une **place d'attente** et ne perd rien (§3.5) |
| EX-4 grain de mise à jour : transformation, données d'instance, divers séparés ; seules les instances changées | §3.5 : trois sortes d'enregistrements séparées (placement 64 octets par pas, fiche fixe 32 octets, jeu de matières dans la fiche), chacune à son grain |
| EX-5 représentation persistante, allocation par plages avec consolidation, croissance sans copie intégrale, limites explicites | §3.5, §6 : tableaux en blocs de la carte qui croissent par blocs ajoutés (jamais recopiés), plages de `RangeBuffer` (`gpu.md`) pour les maillages ; limites lisibles par `render.scene.get` (Q-11) |
| EX-6 coût du culling borné, pas de balayage linéaire d'une grande scène | §3.10 : blocs d'instances immobiles (une boîte par bloc, testée d'abord) et liste des mobiles ; parcours par niveaux |
| EX-7 rendu piloté par la carte ; ce qui reste au processeur listé et justifié | §3.13 : liste des dessins, leur nombre et les instances choisis par la carte ; ce qui reste au processeur : table §5 (« Ce que fait encore le processeur ») |
| EX-8 identifiant stable de primitive, utilisable par la carte et les extensions | §3.5 : `InstanceSlot`, stable de l'ajout au retrait ; l'entité reste la clé publique ; la table entité → place vit sur la carte |
| EX-9 commandes de la géométrie statique en cache, invalidation ciblée | §3.13 : il n'y a plus de commande par objet à cacher ; les groupes de tramage sont fixes et déclarés au chargement ; un changement global (un réglage) recompile la forme d'une vue en fond (`render-graph.md` §3.7), jamais la scène |
| EX-10 occlusion à latence documentée, conservatrice, jamais bloquante | §3.10 : latence zéro, conservatrice par construction, aucune lecture |
| EX-11 niveau de détail déterministe, stable, forçable par objet, par vue, globalement | §3.12 |
| EX-12 interface avec la géométrie virtualisée limitée | §3.21 : même table des vues, mêmes blocs, même journal des changements, même format de paquet ; aucune exclusion à part |
| EX-13 compteurs lisibles et pilotables à chaque étape | §3.10 (compteurs de l'élimination), §9 (`render.cull.stats`, `render.scene.get`) |

### Les onze questions

| Question | Réponse |
|----------|---------|
| Q-1 structure de visibilité, part sur la carte | **Aucune visibilité par objet sur le processeur.** Sur la carte : blocs d'instances immobiles (boîte par bloc) et liste des mobiles ; puis instance, puis paquet de triangles ; la visibilité « par primitive » disparaît au profit de l'instance et du paquet (§3.10) |
| Q-2 frontière statique et dynamique | **Supprimée** : tous les objets sont persistants dans la scène de la carte ; « immobile » et « mobile » ne changent que la place dans la hiérarchie d'élimination et la réserve d'interpolation, jamais le chemin de dessin ; la géométrie faite à chaque image (lignes de débogage, aides) passe par les dessins d'aide (§3.18) |
| Q-3 jusqu'où piloter par la carte sur Metal | Niveau 1 de `gpu.md` partout (dessin indirect à compte écrit par la carte) ; il suffit, puisque le nombre de dessins est fixe et petit (§3.13) ; shaders de maillage : lancement direct sur Apple8 ; indirect là où la **famille** le porte (Apple9 et plus) : l'appel `drawMeshThreadgroups(indirectBuffer:…)` existe depuis macOS 13 et iOS 16 (Metal 3 ; et sous Metal 4 depuis macOS 26), la porte est la famille de la carte ; niveau 2 et graphes de travail : non requis, module éteint de `gpu.md` |
| Q-4 grain de saleté, disposition mémoire | Par sorte d'enregistrement (Q-4 ⇒ EX-4) ; disposition en structures de tableaux : dernier état publié (52 octets : position en deux flottants, rotation, échelle), fiche fixe (32 octets), réserve des mobiles (K états datés), historiques de vue (bits et niveau) ; précision étendue autour de la caméra par la soustraction des parties hautes (§3.5, §3.8, §6) |
| Q-5 comment notifier, que devient le représentant de rendu | Par les **marques de ligne** de l'ECS et le journal de structure, lus par un système d'extraction du module à la publication du pas (§3.4) ; **le représentant disparaît** : un composant est une donnée, la scène de la carte est un jeu de tableaux plats, aucun objet par instance côté rendu |
| Q-6 système d'occlusion, latence, apparitions | **Deux phases sur la carte, à partir des bits de visibilité de l'image d'avant et de la pyramide de l'image courante** : latence zéro, aucune boîte élargie, aucune heuristique (§3.10) |
| Q-7 politique de niveau de détail | Erreur projetée en pixels, plus grand axe de l'échelle (leçon D-5 de Trillion3D), marge de montée et de descente, forçage par instance, vue et global ; fondu tramé réservé, éteint par défaut ; grain : l'instance en P3, le paquet en P10 (§3.12) |
| Q-8 fusion par clé stable, tri | Les dessins sont **groupés par clé de tramage stable** (le groupe), par un tri par comptage sur la carte, sans exiger que des commandes soient voisines ; l'opaque n'a pas d'ordre (la profondeur tranche) ; l'ordre du translucide (P3c) se fera par un tri par base sur la carte (`gpu.md` §3.15) (§3.13) |
| Q-9 unité de parallélisme, recouvrement | Processeur : plages de places pour les ajouts en masse (§3.5) ; carte : blocs, instances, paquets (§3.10) ; recouvrement avec l'image d'avant : par les étages de `frame.md` (pas N+1, image N, carte N-1) et par l'absence de toute lecture attendue |
| Q-10 combien de vues, partage avec la géométrie virtualisée | Une **table des vues** par image, sans nombre écrit (`render.views.max_per_image`, défaut lu de la mémoire) ; sortes : principale, éditeur, capture, œil, mur, ombre (P3c) ; la géométrie virtualisée lira la même table (§3.8) |
| Q-11 limites, saturation | Places d'instance jusqu'à 2³² − 2 (le budget mémoire borne d'abord) ; paquets visibles par vue et par image selon la règle de la liste visible (§3.14 : borne `B`, 2²⁵ au défaut ; débordement possible avant `rendu-niveaux`, compté et dit) ; saturation : la scène grandit au point de service ; à défaut, le détail de la vue grossit avec une marge et le compteur le dit ; un ajout au-delà du budget est refusé avec son code (`render.scene_over_budget`), jamais perdu en silence (§3.5, §3.10) |

### `renderer-shading-et-eclairage.md` : ce que le renderer porte

| Exigence ou question | Réponse ici, ou renvoi |
|----------------------|------------------------|
| EX-1 dépendances explicites, ajouter une étape ne change pas les autres | §3.9 : sections nommées et ancres du graphe ; le contenu, `eclairage.md` |
| EX-5 rien de recalculé quand rien ne change | §3.17 pour la géométrie ; la lumière, `eclairage.md` |
| EX-6 aucune allocation par image | §6 (géométrie) ; essai `image_allocates_nothing_once_warm` |
| EX-7 coût processeur du shading indépendant du nombre de matières | §3.14 : le tampon de visibilité ne connaît pas les matières ; le classement, `eclairage.md` |
| EX-9 aucune compilation en jeu, repli défini | §3.13 : groupes de tramage déclarés au chargement, avec leur variante à branchements et la matière neutre (`shaders-et-pipelines.md` §3.9) |
| EX-13 alternative Metal à tout ce qui suppose des groupes pré-enregistrés ou des graphes de travail | §3.13 : rien n'en dépend ; dessin indirect à compte sur les trois API (Metal : `gpu.md` P-1) |
| Q-1 tout l'opaque par le tampon de visibilité ? | **Oui**, pour toute surface opaque ou découpée ; les cheveux, l'eau et le verre ont leur place réservée (§3.21) |
| Q-9 calcul asynchrone sur Metal | Les passes d'élimination et la pyramide sont marquées `async_candidate` ; la table de politique de `render-graph.md` décide ; sous Metal, replié par défaut (B-GPU-3) |
| Q-10 ordre de frame sans variantes non essayées | Le graphe de rendu compile l'ordre (`render-graph.md` §3.8) ; les sections de §3.9 sont des ancres |
| Q-11 un G-buffer ou une variante pour cartes à tuiles | Côté géométrie : le tampon de visibilité partout ; un chemin « G-buffer en tuile » est à `eclairage.md`, départagé par B2 (étude des matières) ; ce design lui laisse un groupe de tramage par classe de matière (§3.13, §13.1) |
| Les autres (EX-2 à EX-4, EX-8, EX-10 à EX-12, EX-14 ; Q-2 à Q-8, Q-12) | `eclairage.md` |

### Ce que les autres designs demandent à celui-ci

| Demande | Source | Réponse |
|---------|--------|---------|
| lire la caméra par l'adresse de son bloc de l'image, dans toute passe qui la lit | `presentation.md` §13.6, `render-graph.md` §13.6 | §3.8 : un bloc de caméra par vue ; la passe `view_setup` en tire tout ce que les autres lisent ; aucune passe ne copie la caméra |
| une empreinte par passe ; la vue de l'éditeur exportée `keeps_output` ; historiques par `history` ; étage du pipeline qui lit ; pipelines déclarés ; `async_candidate` | `render-graph.md` §13.6 | §3.9, §3.17, §3.20 ; l'état d'une vue d'une image à l'autre (bits de visibilité, niveau retenu, τ et matrices d'avant) est fait d'**historiques du graphe** (§3.17, demande R-R1 pour les tampons) ; les historiques temporels de l'image sont à `upscaling.md` |
| indice d'instance dense attribué par le rendu ; nuanceur qui interpole ; forme matrice exacte d'un enregistrement cisaillé ; seuil de bascule de l'interpolation | `frame.md` §3.9, §13 | §3.5 (table entité → place sur la carte ; le champ de l'enregistrement reste l'indice de l'entité, demande F-R1) ; §3.6 (réserve des mobiles, interpolation à τ de chaque vue) ; §3.6 (enregistrement linéaire de suite, demande F-R2) ; §3.4 (`LatePresented`, `CpuInterpolated`, `VANISHED`, publication complète) ; `bench/rendu-mobiles` mesure le seuil |
| enregistrements neutres au noyau commun, indice de pipeline compris ; choix mesh ou calcul plus indirect | `gpu.md` §3.15 | §3.13 |
| recettes et matières par manifeste, sommets lus par le shader, demandes `ForLoad`, matière neutre par famille et par passe, déclaration des trois variantes | `shaders-et-pipelines.md` §13.6 (brouillon) | §3.13, §10 ; `crates/t3dd_renderer/shaders/manifest.toml` |
| l'image d'une vue nommée par son indice de liaison et un point de la chronologie ; une image neuve de la vue demande une image de la sortie, sans salir l'interface ; `ViewOutputId` | `interface-de-jeu.md` §13.6 demande 14 | §3.20 |
| la vue 3D, cible du rendu à la taille du trou, composée sur la carte sans copie ; la grille passe au rendu du moteur | `editeur.md` §3.10, pas 10 | §3.18 (grille), §3.20 (vue) |
| la sélection par l'identifiant au pixel et par rectangle sur la carte (T-EDI-7) | `docs/regles/03` | §3.20 (`render.view.pick`, `render.view.pick_rect`) |
| mode de référence ; images d'historique déclarées ; mires `motion-reprojection`, `fine-detail-flicker`, `object-detail`, `scale-render` et leurs lots ; loin de l'origine dans le premier lot de mire d'image | `mires.md` §15 | §3.19 (mode de référence), §14 (lots `mires-rendu-*`) |
| scène GPU à identifiant stable et deltas à l'instance ; culling en deux passes sans lecture en retard ; description de vue commune ; tampon de visibilité 64 bits avec plan B ; classe de complexité par tuile ; place des cheveux, de l'eau, du verre et du brouillard local | `etude-matieres-eclairage.md` §4 | §3.5, §3.10, §3.8, §3.14 (écart dit au §13.1 sur la forme de stockage), §3.21 ; la classe par tuile est au classement de `eclairage.md` |
| interface de dessin à deux voies ; format de paquet figé tôt ; tampon de visibilité dès P3 ; traversée par niveaux ; champ « déformé après coup » ; mécanisme de transition de niveau ; vecteurs exacts | `etude-rendu.md` §4.3 | §3.13, §3.7, §3.14, §3.10, §3.7, §3.12, §3.15 |
| vitesse universelle, masques, indicateur de pré-exposition | `etude-image-temporelle.md` §R3 | §3.15 (vitesse, masques réservés) ; la pré-exposition à `eclairage.md` |
| compteur de version des ombres et interface de visibilité, réservés dès P3 | `etude-ombres.md` question 8, T-RND-29 | §3.21 (`SceneChangeLog`, vues d'ombre dans la table des vues) |

## 3. Architecture

### 3.1 Vue d'ensemble

```
 SIMULATION (pas N+1)                 IMAGE (lot d'image, workers de frame)            CARTE (image N-1)
 ────────────────────                 ─────────────────────────────────────            ─────────────────
 composants du monde                  tête de present → consommateurs des               section de la scène
 (RenderedMesh, placement)            emplacements : SceneIntake (une fois par          (une fois par sortie) :
        │                             appareil, par numéro de pas) : ajouts,            scene_upload, scene_apply
 extraction de frame.md               retraits → places, quarantaine ; faits            (réserve des mobiles),
 (TransformRecord, 64 o ;             du processeur (versions, dernier                  blocks_refit
  voie de tête : disparitions)        mouvement) → interrupteurs des passes             sections de chaque vue :
 extraction du module render          graphe de rendu (render-graph.md) :               view_setup (caméra lue
 (DrawDelta 64 o, AddedPlacement)     PlanImageTask → passes éteintes,                  à son adresse), élimination
        │                             gardées ou à enregistrer ;                         (placements à τ de la vue),
        ▼                             RecordPassesTask → seules les                     tramage ×2 → visibilité,
 emplacement de frame ──────────────▶ passes changées s'enregistrent                    pyramide, vitesse, sections
 (voies, canaux par pas)                                                                des autres modules, export
```

Quatre idées portent tout le design :

1. **La scène vit sur la carte, et le processeur ne la parcourt jamais.** Le processeur ne touche
   qu'aux **changements** (un ajout, un retrait, une matière changée), jamais à la scène entière ;
   les mouvements passent de la simulation à la carte sans que le rendu les lise sur le processeur
   (les voies de publication de `frame.md` sont la matière première de la carte).
2. **Tout ce qui dépend de la vue est décidé par la carte**, à partir d'un bloc de caméra lu à son
   adresse : la visibilité, le niveau de détail, la liste des paquets à tramer, le nombre et le
   contenu des dessins. Le processeur enregistre une fois les mêmes quelques commandes, que le
   graphe garde.
3. **Rien n'est refait quand rien ne change** : chaque passe a une empreinte faite des versions de
   ce qu'elle lit ; une vue dont la caméra et la scène n'ont pas bougé ne soumet aucune passe.
4. **Un seul chemin et une seule table** : tous les objets, toutes les vues, toutes les passes de
   géométrie lisent les mêmes tableaux ; il n'y a ni représentant par objet, ni commande cachée par
   objet, ni second chemin « dynamique ».

Ce découpage **n'est pas** celui du moteur étudié : pas de représentant de rendu par objet créé par
le jeu, pas de tableaux de scène compactés par échanges sur un fil de rendu, pas de balayage par vue
sur le processeur, pas de commande de dessin par maillage et par passe mise en cache, pas de requête
d'occlusion matérielle, pas de second chemin pour la géométrie faite à chaque image.

### 3.2 Module au choix ou socle (DEC-101)

`render` est un **module au choix**, dans la crate `t3dd_renderer` (couche 3). Il requiert `gpu`,
`render_graph`, `shader` et `frame` (`requires = ["gpu", "render_graph", "shader", "frame"]`).

- **Pris par défaut** dans un nouveau projet des hôtes « jeu » et « éditeur » ; jamais par l'hôte
  « serveur » (aucune carte), ni par un outil sans sortie.
- **Non pris** : ses composants (`RenderedMesh`), ses commandes, ses réglages, son canal de publication
  et ses nœuds n'existent pas ; une scène qui nomme `render.rendered_mesh` le garde dans son réceptacle,
  au sens de `scene.md` (composant d'un module absent : gardé, listé, jamais perdu), et rien ne se
  dessine ; l'éditeur dit « module de rendu non choisi » dans la vue 3D.
- **Pris mais sans vue** (aucune sortie ne montre de vue 3D) : son extraction publie les changements
  (la scène de la carte reste à jour pour la vue suivante) ; aucune passe n'est déclarée ; aucune
  image n'est demandée ; coût par image : un nœud qui lit un mot de résumé et rend la main. Essai
  `render_without_views_costs_one_word_per_image`.
- **Éteint en marche** (`module.disable render`) : ses vues ferment leurs contributions, la scène de
  la carte est rendue par `gpu.md` après les images en vol ; ses composants restent dans le monde.

**Sous-modules**, chacun un module au choix qui requiert `render` :

| Module | Ce qu'il apporte | Pris par défaut | Coût éteint |
|--------|------------------|-----------------|-------------|
| `render_ids` | passes d'identifiants et de composition (AOV, T-FILM-9), élimination ordonnée et déterministe, mode de référence (§3.19) | non dans un jeu ; oui dans les profils « film » et « production virtuelle » de P6e et P9c, et dans l'éditeur | aucune passe déclarée, aucun réglage, aucune commande |
| `render_diag` | vues de diagnostic (tampon de visibilité, paquets, instances, blocs, pyramide, vitesse, niveau de détail, mobiles), figer l'élimination, compteurs détaillés par passe (§3.17, §9) | oui dans l'éditeur et les builds de développement ; non dans un jeu livré | idem |
| `render_xr` | vues d'yeux par paire, stéréo en un tour, fovéation fixe par la voie du matériel (§3.8) | non ; requis par le module des casques (P2, `presentation.md` amendement 7) | idem |
| `render_dense` | la hiérarchie de paquets à l'image, son format, sa résidence par groupe et sa lecture du disque, le dessin logiciel des triangles minuscules (amendement 3, point 7) | oui dans les hôtes « jeu » et « éditeur » ; jamais l'hôte « serveur » | son code n'est pas dans le jeu livré (option de compilation) : aucune passe, aucun réglage, aucune commande |

Le manifeste de `t3dd_renderer` porte `kind = "module"` dans `[package.metadata.t3dd]` et le bloc
`[package.metadata.t3dd.module]` pour chacun des quatre modules (écrit par `rendu-L1` pour `render`,
par le lot de chaque sous-module ensuite). `t3dd_geometry` est une bibliothèque (`kind = "library"`)
sans module : elle n'a ni commande, ni réglage, ni état ; ses paramètres lui sont donnés par qui
l'appelle (le renderer, la cuisson de P4), avec leurs réglages chez l'appelant.

### 3.3 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ce qui dépend du matériel | Très petite machine | Très grosse machine | Comment le système monte |
|---------------------------|---------------------|---------------------|--------------------------|
| Mémoire de la carte | carte intégrée de 2 Gio : 10⁶ instances immobiles et une vue coûtent de l'ordre de 100 Mio (§6) ; la marge de croissance, la réserve des mobiles et les bits de paquets suivent le budget lu (`gpu.memory.budget_bytes`) ; sous pression `critical`, les bits de paquets des instances lointaines sont rendus (l'instance retombe au bit d'instance, §3.10) | carte de 48 Gio : rien ne change dans la règle ; plus de mobiles, plus de bits | les capacités se déduisent du budget lu, jamais écrites |
| Mémoire partagée ou séparée | partagée (`gpu.memory_unified`) : les voies de publication sont lues par la carte là où l'extraction les a écrites (`frame.md` §3.9) | séparée : les voies sont copiées une fois par pas, jamais par image ; la copie est une passe déclarée | le fait est lu ; deux chemins écrits |
| Cœurs du processeur | un worker : l'image du rendu tient en quelques passes courtes ; les ajouts en masse se remplissent en série | cent workers : la passe `scene_upload` découpe un ajout en masse en unités, une par bloc de places | le plan des nœuds parallèles suit `PlanInput::participants` |
| Capacités de la carte | pas de dessin indirect à compte : dessin indirect multiple, la carte met à zéro ce qui ne sert pas, puis boucle (`gpu.md` §3.15) ; pas de shader de maillage : le chemin par instances de paquets ; pas d'atomiques 64 bits : rien ne change (le tampon de visibilité n'en demande pas, §3.14) ; pas d'opérations de groupe : la compaction passe par la mémoire partagée du groupe | shaders de maillage à lancement indirect, atomiques 64 bits, opérations de groupe : chemins pris si la table mesurée les dit gagnants | capacités lues au démarrage (`gpu.md` §3.6) ; table mesurée par carte (§3.13) |
| Plusieurs GPU | un appareil, une scène de la carte | **une scène de la carte par appareil**, chacune nourrie des mêmes différences ; chaque sortie rend sur l'appareil de sa fenêtre (`render-graph.md` §3.4) ; aucun objet ne franchit deux appareils dans ce chantier (T-GPU-15, module éteint) | les différences publiées sont appliquées à chaque appareil qui a une vue |
| Écran à haute cadence | 60 Hz : coût par image négligeable | 480 Hz : le temps processeur du rendu, constant, vaut quelques pour cent de la période (seuil du §1 : 50 µs pour 2 083 µs) ; aucun travail par image ne dépend de la cadence | — |

Aucun trait d'une machine n'est supposé ; les chiffres de la machine de mesure ne sont que des
exemples de ce que la règle donne.

### 3.4 Ce que le jeu écrit : composants, canaux de publication, et ce que le rendu lit de `frame.md` (EX-2, Q-5)

**Le composant** (déclaré par le module `render`, réfléchi par `t3dd_reflect`, documentaire au sens
de `scene.md`, chemin `render.rendered_mesh`) :

| Composant | Champs | Rôle |
|-----------|--------|------|
| `RenderedMesh` | `mesh: MeshSource` (un asset, une forme de base, ou un maillage nommé) ; `materials: MaterialSetRef` (le jeu de matières par partie, forme fixée par `eclairage.md` ; vide en P3 avant lui) ; `tint: LinearRgb` (facteur de couleur, sert à la lumière provisoire) ; `layers: u32` (masque de calques de vue) ; `flags: DrawFlags` (visible, porte ombre, deux faces, occulteur, testé à l'occlusion) ; `motion: MotionHint` (`Observe`, `Still`, `Moving` : dit à l'élimination où ranger l'instance, §3.10) ; `lod: LodChoice` (biais en huitièmes de niveau, niveau forcé) ; `draw_distance: DistanceRange` (mètres, 0 = sans borne) | `authored` |

`MeshSource` : `Asset(AssetRef)` (P4 le résout en poignée de session), `Shape(ShapeDesc)` (une forme
de base de `t3dd_geometry` : boîte, sphère, plan, cylindre, cône, capsule, tore, avec ses dimensions et
ses subdivisions), `Named(NameKey)` (un maillage enregistré par commande, pour les bancs, les mires et
les outils). Le renderer ne pose aucun composant d'exécution sur l'entité : la place de l'instance vit
dans ses propres tables (§3.5).

**L'extraction du module** est un système du module, à la publication du pas (nœud 9 de `frame.md`
§3.7), en parallèle par blocs comme l'extraction des placements. Il lit les **marques de ligne** de
`RenderedMesh` (`ecs.md` §3.7 : seules les lignes qui ont vraiment changé) et ses **sorties par
retrait** (le journal de structure, par la même lecture que la voie de tête de `frame.md`,
`StorageShare::removals_since`), et écrit dans **deux canaux** du module (`PublishChannel`, `frame.md`
§4), chacun d'un seul type :

- **`DrawDelta`** (64 octets, une forme générée d'une source Slang, §4) :

  | Champ | Taille | Contenu |
  |-------|-------:|---------|
  | entité | 8 | indice et génération |
  | sorte, drapeaux, sorte de source | 4 | `Add`, `Remove`, `Mesh`, `Materials`, `Flags` ; `DrawFlags` (16 bits, dont les 2 bits de `MotionHint`) ; asset, forme ou nom |
  | source du maillage | 16 | la poignée d'asset de session (8 octets), ou la forme empaquetée (sorte, subdivisions, trois dimensions en `f32`), ou la `NameKey` |
  | jeu de matières | 8 | poignée de session du jeu (`eclairage.md`) |
  | calques | 4 | masque |
  | niveau | 4 | biais, niveau forcé, réserve |
  | distance | 4 | min et max en demi-flottants |
  | teinte | 8 | trois demi-flottants et une réserve |
  | identifiant d'objet | 4 | hachage stable de l'identité de l'objet de scène (passes d'identifiants, sélection) |
  | réserve | 4 | zéro |

  La source du maillage voyage **telle quelle** : la simulation ne connaît pas le registre des
  maillages du rendu. C'est `SceneIntake` (§3.5) qui la traduit en `MeshId` par une table de
  correspondance (sans allocation à l'image ; une clé neuve lance une construction en fond, l'instance
  attend « sans maillage »).
- **`AddedPlacement`** (64 octets, la forme exacte de `TransformRecord`) : pour chaque `Add`, le
  placement global courant de l'entité, pour qu'une instance qui reçoit `RenderedMesh` sans bouger
  (un objet posé il y a longtemps) ait sa place sans attendre un mouvement.

Coût de l'extraction : rien quand aucune ligne de `RenderedMesh` n'a changé (le plan du système voit
la version du type et ne tourne pas, `ecs.md` §3.7) ; sinon 64 octets par ligne changée, et 64 de plus
par ajout. Le système compte aussi, par pas, **les lignes de rendu dont le placement a changé** (le
filtre `AnyRowsChanged<GlobalPlacement>` sur les lignes qui portent `RenderedMesh`, sans rien copier) et
publie ce compte dans l'en-tête du pas de `DrawDelta` : c'est le **fait processeur** « la scène vue a
bougé à ce pas », qui sert aux interrupteurs des passes (§3.17), sans lire une seule fiche de placement.

**La suite et la publication complète** (`frame.md` amendement 21 point 1). Toute suite de
publications s'ouvre par une publication complète ; le renderer applique la même règle à ses canaux :
la première publication de son extraction pour un monde (premier pas, monde neuf ou remplacé, trou du
journal) est **complète** (un `Add` et un `AddedPlacement` par ligne qui porte `RenderedMesh`) et
marquée comme telle ; à sa réception, `SceneIntake` retire toute instance de ce monde qui n'y est pas.
Côté placements, un pas marqué « complet » par `frame.md` remplace l'état de chaque instance qu'il
nomme **sans interpolation**.

**Ce que le rendu lit des placements de `frame.md`** (§3.9 et §3.12 de `frame.md`), et ce qu'il fait de
chaque drapeau :

| Ce qui arrive | Ce que fait le renderer |
|---------------|-------------------------|
| un `TransformRecord` de la voie d'une part : une ligne dont le placement global a changé, ou qui entre ou sort d'un ensemble d'affichage (même immobile) | traduit l'indice d'entité en place (table entité → place, §3.5) ; une entité sans place (lumière, caméra) est ignorée ; si l'état est **identique au bit près** au dernier état, rien ne change (une bascule d'ensemble ne fait pas d'une instance un mobile) ; sinon l'état entre dans la réserve des mobiles (§3.6) |
| `TELEPORT` | l'état neuf remplace les états gardés : aucune interpolation à travers le saut |
| `SHEARED` | l'enregistrement linéaire de suite (demande F-R2) donne la matrice exacte ; d'ici là la décomposition polaire, comptée |
| `VANISHED` (voie de tête, avant toute part : disparition d'une entité ou retrait de son placement) | l'instance de cet indice, si elle existe, est marquée **« sans placement »** et ne se dessine plus ; sa case de mobile est rendue ; le retrait de l'instance elle-même vient de `DrawDelta::Remove`. Un indice que le rendu ne tient pas est ignoré (la règle de `frame.md` amendement 21 point 2 (a)). La disparition d'un indice précède toujours la fiche de son nouvel occupant : la place de l'ancienne entité est déjà en quarantaine (`DrawDelta::Remove` du même pas), la nouvelle reçoit une autre place |
| `LATE_IN`, `LATE_OUT`, `LATE_MEMBER` (présentation tardive, `LatePresented`) | l'instance est marquée **tardive** (ou ne l'est plus) ; son placement de l'image vient alors du canal de présentation tardive (ci-dessous), jamais de l'interpolation |
| `CPU_IN`, `CPU_OUT`, `CPU_MEMBER` (`CpuInterpolated`) | **aucun effet** sur le rendu : la carte interpole par la même règle et au même instant que l'interpolateur du processeur (essai `gpu_and_cpu_interpolation_agree`, pour qu'une ancre d'interface posée au-dessus d'un objet tombe sur lui au pixel près) |
| un pas « complet » | remplacement sans interpolation (ci-dessus) |

**La présentation tardive** (`frame.md` §3.12). Pour les entités `LatePresented` (le personnage du
joueur, l'arme qu'il tient), l'étage de sortie de `present` appelle, en tête de chaque image, la
fonction d'affichage du jeu et remplit le **canal de présentation tardive** de l'emplacement. Le
renderer le lit dans son appel de consommateur (§3.5, demande F-R3) et l'écrit dans un **bloc de
l'image** `late_placements` (`render-graph.md` §3.16 : une adresse dans l'anneau d'envoi, lue par les
passes, jamais copiée) : une entrée de 64 octets par entité tardive, et une petite table « place →
entrée » mise à jour aux seules bascules. Ainsi, si `present` met une entité tardive dans son
**ensemble de verrou** (`present.late_latch.set`), son nœud du verrou peut réécrire l'entrée juste
avant la soumission, comme il le fait du bloc de la caméra (demande P-R2). Coût par image :
proportionnel au nombre d'entités tardives (quelques-unes), zéro sans elles.

### 3.5 La scène de la carte : places, tableaux, mises à jour (EX-3, EX-4, EX-5, EX-8, Q-4, Q-11)

**Une scène de la carte par appareil** (`DeviceScene`), possédée par le module, partagée par toutes
les sorties et toutes les vues de cet appareil. Elle est faite de tableaux en **structure de
tableaux**, indexés par la **place d'instance** (`InstanceSlot`, un `u32` stable de l'ajout au
retrait) :

| Tableau | Par instance | Écrit quand |
|---------|-------------:|-------------|
| dernier état publié : position, parties haute et basse (`f32` × 6) | 24 o | par la carte, à l'application d'un pas qui nomme l'instance (§3.6) ; à l'ajout |
| dernier état publié : rotation (`f32` × 4) et échelle (`f32` × 3) | 28 o | idem |
| fiche fixe (`InstanceRecord`, 32 o : maillage, jeu de matières, calques, drapeaux et classe de mouvement, biais et niveau forcé, distance en demi-flottants, teinte en 10-10-10, identifiant d'objet, case de mobile ou « aucune ») | 32 o | à un `Add`, `Mesh`, `Materials`, `Flags` ; la case de mobile, par la carte |
| bloc d'élimination et rang dans le bloc | 4 o | au point de service qui range les blocs (§3.10) |

Soit **88 octets par instance** pour la scène, quel que soit le nombre de vues. L'état propre à une
vue (niveau retenu, bits de visibilité) n'est **pas** dans la scène : c'est un historique de la vue,
possédé par le graphe (§3.17). Plus une **table entité → place** (4 octets par entité de la capacité
du monde), écrite seulement aux ajouts et retraits, que la carte lit pour traduire un
`TransformRecord`, et sa copie processeur.

**Un consommateur par appareil, nourri une fois par pas, idempotent par le numéro de pas.** Plusieurs
sorties (les fenêtres de l'éditeur) et plusieurs vues regardent la même scène : rien de ce qui touche
à la scène ne se fait par sortie ni par vue. La scène tient **le numéro du dernier pas appliqué**
(processeur et carte) ; un pas déjà appliqué ne l'est jamais deux fois. Avec plusieurs appareils
(T-GPU-15, module éteint), chaque appareil a sa scène et son numéro, nourris des mêmes publications.

**Qui écrit quoi, et quand.**

1. **La prise des changements** (`SceneIntake`) se fait **dans l'image**, dans l'appel que la tête de
   `present` fait aux **consommateurs des emplacements** avant `PlanImageTask` (demande F-R3 à
   `frame.md` et à `presentation.md`). Il prend les tampons des deux canaux du rendu et les voies de
   placement des pas non encore appliqués sur cet appareil **par échange** contre des tampons vides
   de sa réserve (aucune copie, aucune allocation ; les voies de placement ne sont rendues à leur
   réserve qu'après le compteur des images en vol, puisque la carte les lit là où l'extraction les a
   écrites), puis, seul écrivain de l'allocateur de places :
   - un `Add` prend une place dans la file des places libres ; un lot d'ajouts prend **une plage
     contiguë d'un coup** (une écriture, quelle que soit sa taille) ; sa source de maillage est
     traduite en `MeshId` (table sans allocation ; une clé neuve part en construction, §3.7) ;
   - un `Remove` rend la place à une **quarantaine** qui ne la remet en circulation qu'après le
     compteur des images en vol (`gpu.md` §3.12) : aucune place n'est réutilisée tant que la carte
     peut encore la lire ;
   - il range la liste des changements et des pas à appliquer, avance le numéro de pas du processeur,
     et **monte la version de la scène** si un changement ou un placement de rendu (le compte de
     l'en-tête, §3.4) est arrivé.
   Coût : une prise de place par ajout isolé, une par lot ; un mot lu quand rien n'est arrivé. Le
   graphe de rendu n'a pas de nœud de plus. Une seconde sortie du même appareil, appelée à son tour
   (une seule image à la fois par appareil, `render-graph.md` §3.5), ne trouve rien de neuf.
2. **L'écriture des fiches** se fait dans la passe de copie `scene_upload`, **découpable**
   (`splittable`, `render-graph.md` §3.13) sur le nombre de changements de l'image : ses unités, en
   parallèle sur les workers de l'enregistrement, écrivent les fiches fixes et les entrées de la table
   entité → place dans les **copies processeur** des tampons de la scène (`RangeBuffer` de `gpu.md` :
   un par bloc de places ; chaque unité possède ses blocs, si bien qu'aucune n'écrit la copie d'une
   autre), puis en envoient les zones marquées. Une zone que l'image ne tient pas part sur les images
   suivantes (`gpu.md` §3.8) : **une place dont la fiche n'est pas encore arrivée porte la valeur
   « sans maillage »** (les blocs neufs et les places rendues sont remis à cette valeur), donc n'est
   pas dessinée et n'est jamais lue à moitié. Les `AddedPlacement` y sont copiés comme des pas.
3. **Les placements** des pas pris sont appliqués **par la carte**, par la passe `scene_apply` (§3.6),
   un lancement par pas, dans l'ordre des pas.

Les passes de la scène (`scene_upload`, `scene_apply`, `blocks_refit`) sont portées **une seule fois
par contribution de sortie**, avant les sections des vues (§3.9), et **éteintes** pour une image où
`SceneIntake` n'a rien pris (un fait du processeur, §3.17).

**La capacité, sans allocation dans l'image.** Les tableaux sont faits de **blocs de la carte** de
`render.scene.block_slots` places ; ils croissent **par blocs ajoutés**, jamais recopiés (EX-5). Au
point de service, le module garde une **marge** de places libres de `render.scene.headroom_permille`
du nombre vivant (au moins un bloc), et l'ouverture d'une scène (`scene.open`) réserve d'avance le
nombre d'objets qu'elle annonce. **Une arrivée qui dépasse la marge dans une image** ne perd rien :
chaque entité en trop reçoit une **place d'attente** (une petite table de la carte, réservée de
même) ; la table entité → place porte alors « en attente, case k » ; `scene_apply` range ses
placements dans la case k ; au point de service suivant, qui agrandit la scène, la place d'attente
devient une place d'instance **avec son dernier placement**, et l'instance se dessine à l'image qui
suit. Compté (`render.scene.waiting`) ; essai `burst_beyond_headroom_loses_nothing`.

**Limites explicites (Q-11).** Une place est un `u32` (la valeur maximale est réservée à « aucune
place ») ; la vraie borne est le budget mémoire de la carte, lu. Au-delà du budget, la croissance est
refusée au point de service avec `render.scene_over_budget` (événement et statut, nombre d'ajouts
refusés), les ajouts restent en attente et sont repris quand le budget le permet : rien n'est perdu
en silence.

**L'identifiant stable (EX-8).** La clé publique d'une instance est **son entité** (indice et
génération) : c'est elle que nomment les commandes, l'éditeur et les extensions. La place est
interne et stable pour la vie de l'instance ; un retrait puis un ajout de la même entité dans un même
pas donnent une nouvelle place ; un ajout suivi d'un retrait dans la même image n'entre jamais dans la
scène, compté. L'identifiant d'objet stable (32 bits) sert aux passes d'identifiants et à la sélection
(§3.19, §3.20).

### 3.6 Les mobiles : interpolation sur la carte, par vue (`frame.md` §3.9, T-RND-43)

`frame.md` a décidé que **le rendu interpole sur la carte** : le processeur ne donne, par image,
qu'un nombre, l'instant affiché τ (`DisplayInstant`). Deux exigences en découlent ici : les objets
immobiles ne doivent rien en payer, et **chaque vue interpole à son propre instant** (deux fenêtres à
des cadences différentes, une capture image par image et la vue de l'éditeur ne montrent pas le même
τ). Il n'y a donc **pas d'« état affiché » unique par instance** : la scène garde des états **publiés**,
datés par leur pas, et chaque vue en tire le sien.

**La réserve des mobiles** (`MoverPool`, une par appareil). Une instance dont un pas publie un état
**différent** de son dernier état entre dans la réserve ; elle y tient ses **K derniers états publiés**
avec leur numéro de pas (56 octets chacun : 52 d'état et 4 de pas). K se lit des cadences
(`render.movers.states`, défaut `auto` : le nombre de pas par image de la sortie la plus lente plus
deux, au moins 3) : ainsi l'instant τ de toute vue, et le τ de l'image d'avant de cette vue, tombent
toujours entre deux états gardés. Elle **sort** de la réserve quand son dernier état a K pas sans
qu'un pas neuf la nomme : ses états sont alors tous égaux, son dernier état reste dans la scène, et
aucune vue ne peut plus l'interpoler autrement. La réserve est un tableau de la carte de
`render.movers.capacity` cases, et une file de cases libres sur la carte (prise et rendu par atomiques :
l'ordre des cases ne change aucun pixel).

**Les passes** :

- `scene_apply` (section de la scène, une fois par appareil, §3.5) : pour chaque pas pris, **dans
  l'ordre des pas** (un lancement par pas ; à 120 pas pour 60 images, deux), chaque enregistrement
  trouve sa place, compare son état au dernier (égal au bit près : rien), prend ou garde une case de la
  réserve, pousse l'état et son pas dans l'anneau de la case, écrit le dernier état dans la scène, et
  marque le bloc d'élimination de l'instance si elle est rangée dans un bloc (§3.10). Un pas
  « complet » ou un `TELEPORT` remplit l'anneau de l'état neuf. Une case manquante (réserve pleine) :
  l'instance prend le dernier état sans interpolation, comptée (`render.movers_pool_full`) ; le point de
  service agrandit la réserve. Idempotente par le numéro de pas.
- **Dans chaque vue**, l'élimination des instances (§3.10) calcule, pour une instance mobile visible, son
  placement **à l'instant τ de la vue** (lu dans le bloc de la vue) entre les deux états qui
  l'encadrent (position en deux flottants : partie haute et partie basse interpolées séparément ;
  rotation par interpolation sphérique ; échelle linéaire ; matrice cisaillée colonne par colonne), et
  **à l'instant τ de l'image d'avant de la vue** (gardé dans l'historique de la vue, §3.17), pour la
  vitesse ; elle les écrit dans la liste transitoire des instances visibles de la vue. Une instance
  immobile se lit dans la scène, sans calcul. Une instance **tardive** (§3.4) se lit dans le bloc
  `late_placements`.
- La **vitesse** (§3.15) lit ces deux placements pour un pixel d'une instance mobile ; pour une
  instance immobile, la seule caméra bouge.

Le coût processeur par image est **constant** (le τ de chaque vue, dans son bloc), sur mémoire partagée
comme séparée ; le coût de la carte suit le nombre de mobiles visibles, jamais le nombre d'instances.
`frame.md` laisse à P3 la mesure du seuil sous lequel interpoler sur le processeur coûterait moins :
`bench/rendu-mobiles` mesure de 10³ à 10⁶ mobiles, et peut faire de
`frame.interpolation.render_path = auto` une règle à seuil.

**Le cisaillement exact.** `frame.md` publie une ligne cisaillée par sa décomposition polaire la plus
proche, avec le bit `SHEARED`, et renvoie ici la forme exacte. Ce design demande (F-R2) qu'une ligne
cisaillée soit suivie, dans la même voie, d'un **enregistrement linéaire de suite** de 64 octets (la
matrice 3 × 3 en `f32`, 36 octets, et l'entité) ; le renderer garde ces matrices dans une **table
creuse** (case par instance cisaillée), interpolée colonne par colonne. D'ici l'amendement, la
décomposition polaire sert, comptée (`render.scene.sheared_approximated`).

**Précision loin de l'origine (D12, T-MON-2).** Les positions restent en deux flottants (partie haute,
partie basse) jusque dans les shaders ; la caméra aussi (§3.8). Toute position que lit une passe est
calculée **relative à la caméra** en soustrayant d'abord les parties hautes, puis les basses : exacte au
millimètre à 10⁷ m de l'origine (essai `relative_position_is_millimetric_at_1e7_m`, la vérité calculée
en `f64`). C'est la forme que décrit Unity pour son rendu relatif à la caméra (soustraction avant toute
autre transformation, https://docs.unity3d.com/Packages/hdrp/manual/Camera-Relative-Rendering.html) ;
ici le coût de la double précision émulée se borne à cette soustraction, une fois par instance.

### 3.7 Les maillages : format de paquet, formes de base, enregistrement (`t3dd_geometry`, T-RND-2)

**`t3dd_geometry`** est une bibliothèque Rust **à nous** (DEC-146 : le découpage en paquets et le
simplificateur sont à nous ; meshoptimizer ne sert que d'étalon dans un banc). Elle prend un maillage
indexé (`MeshData` : positions, normales, tangentes, coordonnées de texture, couleurs, parties avec
leur emplacement de matière) et rend un **maillage construit** (`BuiltMesh`) : ses niveaux, ses
paquets, ses sommets quantifiés, ses bornes. Elle tourne hors de l'image : au point de service du
renderer (une tâche de fond par maillage enregistré), à la cuisson de P4 (même code, même format),
et dans les essais.

**Le format de paquet, figé tôt** (`etude-rendu.md` §4.3 ; il sert aussi aux rayons et à P10) :

| En-tête de paquet (`MeshletHeader`, 64 octets) | Taille |
|------------------------------------------------|-------:|
| sphère englobante (centre relatif au maillage, rayon) | 16 |
| cône de faces arrière (axe octaédrique sur 2 × 8 bits, seuil sur 8 bits) et drapeaux (déformé après coup, deux faces, découpé) | 4 |
| début des sommets, début des triangles | 8 |
| nombre de sommets, nombre de triangles, emplacement de matière de la partie | 4 |
| origine du paquet dans la grille du maillage (3 × `i32`) | 12 |
| erreur propre, erreur du parent (`f32` chacune, cumulée vers la racine : leçon D-3 de Trillion3D) | 8 |
| groupe (0 hors hiérarchie ; le groupe dont le paquet est un enfant, `NO_GROUP` pour une racine ; amendement 3), page (réservé à P10) | 8 |
| borne de déplacement (demi-flottant, pour la déformation après coup, T-ANI-11), les trois largeurs de position du format de l'amendement 3 (bits 16 à 30) et un bit de réserve (amendement 3) | 4 |

- **Triangles** : trois indices locaux de 8 bits par triangle, empaquetés ; au plus
  `render.meshlet.max_triangles` triangles (défaut **à mesurer** entre 64, 96, 124 et 128 ; borne
  dure 128, ce que tient le champ du tampon de visibilité, §3.14) et `render.meshlet.max_vertices`
  sommets (défaut à mesurer, 64 ou 128 ; borne 256, ce que tient un indice local de 8 bits). Les
  fabricants ne s'accordent pas : NVIDIA conseille 64 sommets et 126 triangles
  (https://developer.nvidia.com/blog/advanced-api-performance-mesh-shaders/), AMD 128 sommets et
  256 triangles (https://gpuopen.com/learn/mesh_shaders/mesh_shaders-optimization_and_best_practices/) ;
  la borne de 128 triangles **exclut le choix d'AMD**, comme le font les hiérarchies publiées (128
  triangles au plus) : c'est un choix déclaré, et `bench/rendu-chemins` mesure 64 à 128.
- **Positions** : quantifiées sur une **grille propre au maillage**, de pas 2^−e mètre, e choisi par
  la précision voulue (`render.mesh.position_precision_m`, leçon D-20 de Trillion3D) ; chaque sommet
  est stocké en trois entiers de 16 bits relatifs à l'origine du paquet, dans la grille. Comme la
  grille est celle du maillage, deux paquets voisins quantifient un sommet partagé à la même valeur :
  **aucune fissure** (la condition que posent Kuth et al., *Towards Practical Meshlet Compression*,
  2024, https://arxiv.org/abs/2404.06359, pour leur quantification « alignée et sans fissure » des
  attributs dans la plage locale du paquet ; leur codec d'indices et ses chiffres sont une autre
  affaire, tranchée par `bench/geometrie-paquets`).
- **Un paquet qui dépasse 16 bits** (son étendue fait plus de 65 535 pas de grille) : le découpeur le
  **coupe** en paquets plus petits, la grille restant celle du maillage ; si un **seul triangle**
  dépasse (un triangle de plus de 6,5 m à 0,1 mm de pas), la grille de tout le maillage passe au plus
  petit pas en puissance de deux qui le tient, et la perte de précision est dite au rapport de
  construction (`geometry.precision_lowered`, avec le pas obtenu). Jamais un sommet tronqué. Essai
  `oversized_meshlet_is_split_or_its_grid_coarsened`.
- **Normales et tangentes** : codage octaédrique sur 2 × 16 bits (signe de la tangente à part) ;
  **coordonnées de texture** : deux demi-flottants, ou deux entiers de 16 bits relatifs à la plage du
  paquet quand elle dépasse la précision d'un demi-flottant ; le jeu d'attributs est dit par
  l'en-tête du maillage. **Aucune disposition de sommets** dans un pipeline : les shaders lisent les
  sommets par indice (`gpu.md` §3.7, `shaders-et-pipelines.md` §3.4).
- **Construction** : notre découpeur regroupe les triangles par adjacence et par proximité, sous les
  deux bornes, en visant des paquets pleins (le remplissage moyen est publié), et calcule sphère,
  cône et boîte. `bench/geometrie-paquets` le compare à meshoptimizer 1.0, dont la page de version
  dit que ses découpeurs « sont maintenant plus rapides et, pour le découpage spatial, produisent des
  paquets de meilleure qualité pour les paquets bornés par les sommets », que `partitionClusters`
  partitionne mieux les paquets disjoints, et que la bibliothèque est sous licence MIT
  (https://meshoptimizer.org/v1, lue le 2026-12-11), sur le temps de construction, le remplissage, la
  tenue des sphères et des cônes, et l'efficacité de l'élimination qu'ils donnent sur la carte ; un
  écart en notre défaveur au-delà du bruit est un défaut à corriger (DEC-130).
- **Niveaux de détail** (lot `geometrie-niveaux`) : notre simplificateur (quadriques avec attributs,
  bords de coupe verrouillés, coût de disparition des parties minces : leçons D-1, D-3, D-4 de
  Trillion3D) produit une chaîne de niveaux discrets ; l'erreur de chaque niveau est **monotone**,
  vérifiée à la construction, et un maillage qui ne l'est pas est refusé avec son niveau
  (`geometry.error_not_monotone`).
- **La hiérarchie de paquets** (lot `geometrie-hierarchie`), servie à l'image par `render_dense`, dans le
  format de l'amendement 3 (amendement 3 ; d'abord une préparation de P10, §13.2) : `t3dd_geometry` construit aussi, à la cuisson, le graphe de paquets d'un maillage (groupes de
  paquets voisins simplifiés en gardant leurs bords, erreurs cumulées vers la racine) dans le même
  format d'en-tête ; **le sous-module `render_dense` s'en sert à l'image** (amendement 3). Étalon : `clusterlod`, la bibliothèque
  d'un seul fichier livrée avec meshoptimizer 1.0, qui « met en œuvre un niveau de détail continu en
  générant une hiérarchie de paquets » (https://meshoptimizer.org/v1 ; licence MIT écrite dans l'en-tête
  du fichier, lue le 2026-12-11) ; zeux.io y rapporte 1,64 milliard de triangles construits en 2 min 35 s
  à 3 min 20 s sur 16 cœurs (https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/). Outil du
  banc seulement, jamais une dépendance (DEC-146).
- **Formes de base** : boîte, sphère, plan, cylindre, cône, capsule, tore, faites par
  `t3dd_geometry` à partir de leurs dimensions et subdivisions, puis découpées comme tout maillage :
  ce sont les formes du premier lot, et celles que l'éditeur place aujourd'hui.

**L'enregistrement d'un maillage** (renderer). Un `MeshKey` nouveau (une forme, un nom, un asset
prêt) lance une tâche de fond de construction ; son résultat est écrit dans la **réserve de
géométrie** de l'appareil (trois `RangeBuffer` : en-têtes, sommets, triangles ; une plage par
maillage) au point de service, et le maillage reçoit son `MeshId` et sa fiche (niveaux, plages,
bornes, erreurs). Une instance dont le maillage n'est pas prêt **ne se dessine pas**, comptée
(`render.mesh.pending`), et se dessine dès l'image qui suit son arrivée ; l'image n'attend jamais.
Un maillage n'est rendu à la réserve qu'au dernier propriétaire parti, après le compteur des images
en vol (D-14 de Trillion3D : le partage se fait par le contenu, jamais par l'adresse). L'état de
résidence est **par maillage**, partagé par toutes ses instances (proposition EX-17 de Trillion3D).

### 3.8 Les vues : une table commune, des projections, des sortes (Q-10, T-PV-1, T-FILM-12, T-XR-3)

**Une vue** est ce qu'on dessine d'un point de vue : une caméra, une cible, une résolution, des
règles d'élimination. **La table des vues** de l'image (`ViewTable`) est un tableau de la carte que
toutes les passes de géométrie lisent, et que la géométrie virtualisée et les ombres liront (EX-12,
T-RND-1 amendé : « une description de vue commune à toutes les vues d'une image »).

| Champ d'une vue | Rôle |
|-----------------|------|
| sorte (`ViewKind`) | `Main`, `Editor`, `Capture`, `Eye` (paire stéréo), `Wall` (portion de mur d'un plateau), `Shadow` (P3c) |
| projection (`Projection`) | `Perspective` (champ, rapport, plan proche ; plan lointain infini), `OffAxis` (les quatre bords du plan image au plan proche : un mur de LED vu d'une caméra suivie, T-PV-1), `Orthographic`, `Physical` (focale, capteur, décentrement : la caméra de cinéma de T-FILM-12, ramenée à une projection ; distorsion et ouverture vont à l'image finale de P6e) |
| profondeur | **inversée** et en flottant 32 bits, plan lointain infini : la précision la meilleure connue pour une projection en perspective (« dans toute projection en perspective, prenez un tampon de profondeur flottant avec la profondeur inversée », NVIDIA, *Depth Precision Visualized*, https://developer.nvidia.com/content/depth-precision-visualized) |
| bloc de caméra | l'adresse du bloc de l'image qui porte la caméra (position en deux flottants, rotation, projection, gigue de l'agrandisseur), lu par la passe `view_setup` ; **aucune passe ne copie la caméra** |
| calques, biais de détail, règles | masque de calques, biais de niveau de détail, occlusion permise ou non, seuil d'erreur en pixels propre à la vue (le mur extérieur d'un plateau à qualité réglable, T-PV-1) |
| historiques de la vue | les bits de visibilité, les niveaux retenus, le τ et les matrices de son image d'avant : des historiques possédés par le graphe (§3.17), jamais dans la scène |

**La passe `view_setup`** (un groupe de calcul par image) lit les blocs de caméra **à leur adresse**
(donc après la réécriture du verrou de la caméra par `present`, `presentation.md` §3.11) et écrit les
constantes de chaque vue : matrices relatives à la caméra, plans du tronc de vision, facteur de
projection de l'erreur en pixels, matrices de l'image d'avant pour la vitesse. Toutes les passes
lisent ces constantes, jamais la caméra du processeur. Ainsi la caméra verrouillée au dernier instant
vaut pour l'élimination comme pour le tramage, sans rien réenregistrer.

**Plusieurs vues dans une image.** Les vues d'une même sortie (les quatre vues de l'éditeur, une
capture) s'éliminent **dans un seul lancement** par phase (une dimension par vue), écrivent chacune
leur liste, et partagent la scène. Le nombre de vues n'est pas écrit : `render.views.max_per_image`
se déduit de la mémoire (l'état d'une vue coûte un octet et un bit par instance, plus les bits de
paquets).

**Stéréo (T-XR-3, module `render_xr`).** Une paire `Eye` est éliminée contre l'**union** des deux
troncs (un test par instance et par paquet), puis tramée **en un seul tour** par la voie du matériel
(amplification de sommets sous Metal, multivue sous Vulkan, instanciation de vues sous Direct3D 12 :
capacité `multiview` de `gpu.md` §3.5) dans un tampon de visibilité à deux couches ; sans la
capacité, une passe par œil. La **fovéation** (T-XR-4) suit la voie du matériel (carte de taux de
tramage, taux d'ombrage variable, capacité `variable_rate`) et reste **fixe** : la fovéation pilotée
par le regard attend la lecture des brevets par le conseil (T-NON-21). Conçu sans être mesuré : la
machine de mesure n'a pas de casque.

### 3.9 L'assemblage d'une sortie : la scène une fois, puis les sections de chaque vue (EX-1 du shading, Q-10)

`render-graph.md` reçoit des **contributions** ; les ressources d'une contribution ne se nomment que
par les poignées de son propre constructeur. Or une image est faite de passes de plusieurs modules (la
géométrie ici, les matières et la lumière de `eclairage.md`, l'agrandissement de `upscaling.md`) et
de plusieurs vues. Ce design en tire la règle : **le renderer construit une seule contribution par
sortie** ; elle porte **une fois** la **section de la scène** (copies, `scene_upload`, `scene_apply`,
`blocks_refit` : §3.5, §3.6, §3.10), puis, pour chaque vue que la sortie montre, les **sections de la
vue**, dans lesquelles les autres modules déclarent leurs passes par des **crochets de section**
(`SectionHook`), avec les poignées des ressources de la vue (`ViewResources` : tampon de visibilité,
profondeur, liste des paquets visibles, liste des instances visibles et leurs placements à τ, vitesse,
couleur de la vue, constantes de la vue). On dit « section » pour ne pas confondre avec les étages de
`frame.md` (piste, image, carte).

| Section (`ViewSection`) | Qui la remplit | Contenu |
|-------------------------|----------------|---------|
| `Scene` (une fois par sortie, pas par vue) | ce design | §3.5, §3.6 |
| `Setup` | ce design | `view_setup` |
| `Geometry` | ce design | la **chaîne d'élimination** puis le tramage, phase 1, pyramide, phase 2 (§3.10 à §3.14) |
| `AfterGeometry` | `eclairage.md` (classement et shading des matières), ce design (vitesse, identifiants, sélection) | |
| `Lighting` | `eclairage.md` ; sans son module (et en P3 avant lui), la lumière simple de ce design (§3.16) | |
| `Shadows` | P3c (`ombres.md`) ; réservée parce que T-RND-29 exige dès P3 l'interface de visibilité et le compteur de version (§3.21) | vide en P3 |
| `Atmosphere` | P3c (`ciel-et-atmosphere.md`) : nuages et brouillard lisent la profondeur après les opaques et se composent avant le translucide ; la perspective aérienne s'applique aux opaques en une lecture (`etude-rendu.md` §4.3) | vide en P3 |
| `Translucent` | P3c | vide en P3 |
| `Resolve` | `upscaling.md` | agrandissement, historique |
| `Helpers` | ce design (§3.18) | dessins d'aide, grille, poignées |
| `Export` | ce design | la sortie de la vue (§3.20) |

Une section vide ne déclare **rien** : aucune passe, aucun coût. Une section est une **ancre** du
graphe (`anchor_after`) : l'ordre entre sections est fixe, l'ordre à l'intérieur se déduit des usages,
et le graphe réordonne librement pour la mémoire (`render-graph.md` §3.8). Un module qui change ses
passes (un réglage, un module allumé) demande au renderer de **refaire la contribution de la sortie**,
hors de l'image ; le graphe la recompile en fond. Un crochet qui échoue (une passe mal déclarée) laisse
la vue sans cette section, compté et dit (`render.view_section_failed`), jamais sans image. **Ce design
ne fixe pas la structure de la frame après la géométrie** : `eclairage.md` la décrit (brief de P3) ;
ce design lui donne le mécanisme et les noms de section, que `eclairage.md` peut compléter par
amendement.

**Les coutures entre lots** (pour que les lots du §14 ne se disputent aucun fichier) : la section
`Geometry` est une **chaîne de passes nommées** (`cull_instances`, `cull_meshlets`, `build_draws`,
`raster`, puis, quand leurs lots sont là, `depth_pyramid`, `cull_phase2`, `raster_phase2`) ; un lot
ajoute sa passe à la chaîne par **une ligne** de la liste de la section (`src/view/sections.rs`),
dite à son départ, et ses fichiers neufs. Il en va de même des réglages, des commandes, des recettes
du manifeste, des lignes de la politique mesurée et des sections du manuel (§14).

### 3.10 L'élimination : blocs, instances, paquets, deux phases (T-RND-1, EX-6, EX-10, Q-1, Q-6, SCN-F1, SCN-F4, SCN-F5)

**Entièrement sur la carte.** Le processeur ne teste aucun objet. Trois niveaux, puis deux phases.

**Niveau 1 : les blocs.** Les instances **immobiles** sont rangées en **blocs** de
`render.cull.block_instances` places voisines dans l'espace (ordre de Morton des centres, au point de
service), chaque bloc avec sa boîte ; les instances **mobiles** forment une **liste à part**, testée
instance par instance. Un lancement teste les blocs contre les troncs de toutes les vues (et contre
la pyramide en phase 2) ; seules les instances des blocs gardés sont testées. Coût par vue : le
nombre de blocs (10⁶ instances en blocs de 128 : environ 8 000 tests), plus les instances des blocs
visibles. Au-delà de `render.cull.block_levels_from` blocs, un niveau de plus (des blocs de blocs),
parcouru **par niveaux** (un lancement par niveau, aucun fil persistant : la carte d'Apple ne garantit
pas la progression entre groupes avant Apple11, `etude-rendu.md` §2.0 et `gpu.md` §3.5).

**Toujours juste sur la carte, optimisé par le processeur en retard.** Une instance immobile qui se
met à bouger reste dans son bloc : `scene_apply` marque le bloc ; la passe `blocks_refit` recalcule
la boîte des seuls blocs marqués, **avant** l'élimination de l'image : l'élimination est donc juste
dans l'image même. Le **rangement** (sortir une instance mobile de son bloc, ranger dans un bloc une
instance au repos depuis `render.cull.still_after_steps` pas) se décide au point de service, à partir
d'une courte liste que la carte compacte (instances qui ont changé de classe, avec leur position) et
que le processeur lit **en retard, sans jamais l'attendre** (lecture de `gpu.md` §3.13). Une instance
`Still` ne quitte jamais son bloc (sa boîte grandit) ; une `Moving` est toujours dans la liste.

**Niveau 2 : les instances.** Pour chaque instance d'un bloc gardé ou de la liste des mobiles :
placement de l'instance **pour cette vue** (le dernier état publié pour une immobile ; l'interpolation
à τ de la vue pour une mobile, §3.6 ; le bloc `late_placements` pour une tardive), calques de la vue,
distance de dessin (au plus proche et au plus loin de la sphère, sans zone de fondu implicite), tronc de
vision (sphère, puis boîte orientée si la sphère coupe un plan), choix du **niveau de détail** (§3.12).
Une instance « sans maillage » ou « sans placement » est sautée. Les instances visibles écrivent leur
placement de la vue dans la liste transitoire des instances visibles, et leur plage de paquets du niveau
retenu dans une liste compacte (une somme préfixe sur les nombres de paquets, noyau commun de `gpu.md`
§3.15, puis une recherche dichotomique par fil de paquet : la répartition de travail variable sans
fil persistant).

**Au premier lot** (`rendu-L1`, DEC-316), avant le noyau commun de la somme préfixe (`noyaux-L1`) : la
passe des instances ajoute chaque instance visible à la liste transitoire par un compteur atomique et
écrit les arguments d'un **lancement indirect d'un groupe par instance visible** ; chaque groupe
parcourt les paquets de son instance par pas de la largeur du groupe. C'est juste, sans retard et sans
lecture ; c'est moins équilibré quand une instance a beaucoup de paquets (RE Engine mesure de 0,54 à
0,05 ms en passant à une répartition plus fine, REAC 2025, §8) : `rendu-L2` remplace ce lancement par la
forme ci-dessus, dans le même fichier, sans rien garder de l'ancienne.

**Niveau 3 : les paquets.** Pour chaque paquet candidat : tronc (sphère), **cône de faces arrière**,
taille à l'écran (un paquet qui ne couvre aucun centre de pixel est éliminé, dans le respect de la
gigue), occlusion (phase 2). Les paquets gardés sont ajoutés à la **liste des paquets visibles** de la
vue, triés par groupe de tramage (§3.13).

**Les deux phases, sans retard.**

1. **Phase 1, « ce qui était visible »** : les paquets dont le **bit de visibilité de l'image
   d'avant** est levé, et qui passent le tronc de cette image, sont tramés. Ils sont les meilleurs
   occulteurs connus.
2. **La pyramide de profondeur** est construite sur la profondeur de la phase 1 (§3.11).
3. **Phase 2, « tout le reste, contre la profondeur fraîche »** : tous les paquets candidats sont
   testés contre la pyramide **de l'image courante** ; ceux qui passent et n'ont pas été tramés en
   phase 1 sont tramés. Chaque paquet testé reçoit son **nouveau bit** : visible contre cette
   pyramide.

Pourquoi cette forme (Q-6). (1) **Aucune reprojection** : la phase 2 compare des objets de l'image
courante à une profondeur de l'image courante ; il n'y a ni erreur de reprojection, ni boîte à
élargir, ni cas particulier de caméra qui saute (au pire, après un saut, la phase 1 est pauvre et la
phase 2 plus chargée : le résultat reste juste). (2) **Conservatrice par construction** : un paquet
n'est éliminé que s'il est caché derrière de la géométrie effectivement tramée dans cette image ; la
pyramide garde, pour chaque case, la profondeur la plus lointaine ; un paquet testé contre une
pyramide qui le contient lui-même est toujours gardé. (3) **Aucune lecture** : rien ne revient au
processeur. Les objets qui apparaissent derrière un mur sont tramés **dans l'image même** où ils
apparaissent.

**D'où vient cette forme, et ce que font les autres.** Les deux temps viennent de Haar et Aaltonen
(SIGGRAPH 2015,
https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf),
qui testent contre la pyramide de l'image d'avant puis retestent ; la **mémoire de la visibilité de
l'image d'avant** comme premier temps est celle de Remedy pour *Alan Wake 2* (REAC 2024,
https://enginearchitecture.org/downloads/REAC_2024_Remedy.pdf : « visibilité de l'image d'avant de
chaque grappe de géométrie », dessins « visibles » puis « précédemment éliminés » ; leurs grappes de
géométrie sont des tranches de maillage à un état de rendu, 197 000 dans l'ensemble opaque d'un lieu du
jeu, les paquets venant ensuite pour les shaders de maillage). La présentation de Vulkanised 2026
(*GPU-Driven Rendering in the Quest 2 and 3*,
https://vulkan.org/user/pages/09.events/vulkanised-2026/1415-Lucas-Silva-DevshGraphicsProgramming.pptx.pdf)
**décrit ce schéma puis l'abandonne** sur ses casques, pour son coût sur carte à tuiles (ci-dessous) et
au profit de boîtes englobantes votées contre une profondeur de basse résolution. La géométrie
virtualisée publiée par Epic et Bevy fait autrement : elle teste les paquets de l'image courante
contre la pyramide de l'image d'avant (Karis, SIGGRAPH 2021,
https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf) ; Bevy
0.16 dit sa forme expérimentale pour des « known precision issues » qui peuvent marquer à tort des
objets cachés, et « pas plus rapide sur toutes les scènes » (https://bevy.org/news/bevy-0-16/), sans
que la page en donne la cause. D'où la mesure, et le réglage `render.cull.occlusion` par vue.

**Le piège pour P10, écrit dès maintenant.** Karis explique pourquoi la géométrie virtualisée ne suit
pas l'ensemble visible de l'image d'avant : quand le niveau de détail se choisit **par paquet** dans
une hiérarchie et que le chargement retire des paquets, l'ensemble d'hier ne nomme plus les paquets
d'aujourd'hui. Notre phase 1 tient en P3 parce que le niveau se choisit par instance et que les bits
d'une instance qui change de niveau sont déclarés caducs (ci-dessous). Avec la hiérarchie de P10, la
phase 1 garde des bits par paquet et par groupe ; la pyramide d'avant ne sert qu'aux listes de rejet
(amendement 3, point 4.5) ; la forme de l'état de vue (un historique du
graphe, §3.17) ne l'empêche pas.

**Sur les cartes à tuiles, une réserve mesurée.** La présentation de Vulkanised 2026 chiffre, sur un
GPU de casque à tuiles, l'aller-retour en mémoire d'une profondeur de 32 bits pour « reprendre une
passe de rendu » entre deux phases à **plus de 0,5 ms** : la coupure entre phase 1 et phase 2 a un prix sur une carte à
tuiles. La table de politique du renderer (§3.13) porte donc, par carte, `two_phase` contre `single`
(une seule phase, sans occlusion, toute la géométrie de la vue en une passe) ; `bench/rendu-occlusion`
la remplit ; la machine de mesure (Apple, à tuiles, mémoire unifiée large) la remplit en premier.

**Les bits, et leur mémoire.** Le bit d'une instance et les bits de ses paquets vivent dans les
historiques de la vue (§3.17). Les bits de paquets coûtent un bit par paquet du **niveau le plus fin** (les niveaux plus
grossiers en ont moins et réemploient les premiers bits) ; leur total est borné par
`render.cull.meshlet_bits_budget_mib` ; une instance qui n'a pas de bits de paquets (budget atteint,
ou pression mémoire) retombe sur son **bit d'instance** : en phase 1, tous ses paquets du tronc sont
tramés si l'instance était visible. C'est plus de travail, jamais une erreur. Un **changement de
niveau de détail** rend les bits de paquets de l'instance caducs pour une image (ils parlaient des
paquets d'un autre niveau) : cette image-là, la phase 1 prend le bit d'instance, et la phase 2 écrit
les bits du niveau nouveau.

**Figer l'élimination** (`render.cull.freeze`, module `render_diag`) garde les listes et les bits
d'une vue tels quels pendant que la caméra bouge : on voit ce que la vue avait gardé.

**Les compteurs (EX-13)**, par vue et par phase, écrits par la carte dans un petit tampon lu au point
de service, des images plus tard, jamais attendu : blocs testés et gardés, instances testées et
visibles, paquets candidats, éliminés par tronc, par cône, par taille, par occlusion, tramés,
triangles tramés, dessins ; débordements. `render.cull.stats` les rend.

**Débordement d'une liste, sans trou dans l'image** (leçon D-13 de Trillion3D). Les listes de paquets
ont la capacité `render.cull.visible_capacity`, selon la règle de la liste visible (§3.14).
Une instance dont les paquets ne trouvent plus de place **n'est pas perdue** : elle est écrite dans la
**réserve grossière** de la vue avec les paquets de son **niveau le plus grossier**. Cette réserve est
dimensionnée **exactement** au point de service : la somme, sur les instances de la scène, du nombre de
paquets du niveau le plus grossier de leur maillage (le processeur connaît chaque maillage et le nombre
de ses instances) ; elle ne peut donc pas déborder. L'image montre alors l'objet plus grossier, jamais
un trou. Le débordement est compté (`render.cull_overflow`), la capacité grandit au point de service,
et à défaut (budget) la vue relève son seuil d'erreur de détail de `render.cull.overflow_coarsen_px`
par image tant que la demande dépasse la capacité, puis le redescend quand la demande retombe sous
`render.cull.overflow_release_permille` de la capacité (la marge, contre le va-et-vient). Jamais en
silence. Essai `overflow_never_leaves_a_hole`.

**Les fils persistants, plus tard et seulement où ils sont sûrs.** Un parcours de hiérarchie par des
fils qui se passent le travail économise, d'après Karis, de 10 à 60 % (« une optimisation, pas une
exigence ») ; il demande que la carte garantisse la progression entre groupes, qu'Apple ne garantit
qu'à partir d'Apple11 (fiche des capacités de Metal du 23 octobre 2026, https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf). En P3, deux niveaux de blocs
n'en ont pas besoin, et rien n'en est écrit ; P10 ajoutera à la table de politique (§3.13) une ligne
`traversal` (`levels`, ou `persistent` seulement là où la capacité `forward_progress` de `gpu.md` §3.5
est lue), remplie par la mesure.

### 3.11 La pyramide de profondeur

Un passage de calcul construit, depuis la profondeur de la phase 1, une pyramide dont chaque case
garde **la profondeur la plus lointaine** de ce qu'elle couvre (profondeur inversée : la plus
petite valeur). Le niveau 0 a la moitié de la définition de la vue, arrondie au-dessus ; une case
d'un niveau impair lit 3 × 3 cases du niveau d'en dessous pour ne rien perdre au bord ; aucun
arrondi à une puissance de deux, aucune taille fixe.

**Un seul lancement** pour toute la chaîne quand l'appareil le permet : chaque groupe réduit sa tuile
sur plusieurs niveaux, et **le dernier groupe arrivé** (un compteur atomique) réduit les niveaux du
haut, sans attente active : c'est la forme du *Single Pass Downsampler* d'AMD (« un seul lancement pour
tous les niveaux », « une seule synchronisation entre groupes au lieu d'une par niveau »,
https://gpuopen.com/manuals/fidelityfx_sdk/techniques/single-pass-downsampler/), écrite par nous en
Slang, et compatible avec l'absence de progression garantie (aucun groupe n'attend un autre). Sans
atomique de portée appareil, un lancement par groupe de niveaux. Test d'occlusion : le rectangle
d'écran de la sphère ou de la boîte projetée choisit le niveau où il couvre au plus `render.cull.occlusion_texels` × `render.cull.occlusion_texels` cases (2 par défaut ; RE Engine propose 2 × 2, 4 × 4 et 8 × 8, plus coûteux à tester mais plus fins selon la taille des paquets à l'écran, REAC 2025, §8) ;
la profondeur la plus proche de l'objet est comparée à la plus lointaine des cases. La pyramide est
une ressource transitoire du graphe (`render-graph.md` §3.10) : elle ne survit pas à l'image, et
partage sa mémoire avec les autres transitoires.

### 3.12 Niveaux de détail (EX-11, Q-7, SCN-F10)

**Le choix**, par instance et par vue, sur la carte, au niveau 2 de l'élimination : l'erreur de chaque
niveau (en mètres, dans l'espace du maillage) est mise à l'échelle par **le plus grand axe** de
l'échelle de l'instance (leçon D-5 de Trillion3D, corrigée par le mainteneur : le plus petit axe
coupait trop grossier une forme écrasée), projetée à la **distance la plus proche** de la sphère de
l'instance, et comparée au seuil `render.lod.error_px` (multiplié par le biais de la vue et de
l'instance) ; on prend le niveau le plus grossier dont l'erreur projetée est sous le seuil.

**La marge (contre SCN-F10).** Le niveau retenu à l'image d'avant (un octet par instance, dans un historique de la vue)
est gardé tant que l'erreur projetée reste dans la bande [seuil × (1 − `render.lod.hysteresis`),
seuil] ; une caméra qui oscille à la frontière ne fait plus basculer l'objet à chaque image.
**Déterministe** : même vue, même état, même niveau.

**Forcer** : par instance (`RenderedMesh.lod.forced`), par vue (`render.view.set {forced_lod}`),
globalement (`render.lod.forced`) ; le biais de même.

**La transition** : le saut se fait sous le seuil d'un pixel par défaut, caché par l'agrandisseur
temporel (le choix des systèmes à erreur sous le pixel, `etude-rendu.md` §2.2.6). Le **fondu tramé**
(les deux niveaux dessinés avec un motif complémentaire pendant `render.lod.dither_ms`) est écrit dans
le tramage et la matière neutre, éteint par défaut (`render.lod.dither = off`), mesuré par la mire
`object-detail` ; il ne coûte rien éteint (une constante de pipeline, `shaders-et-pipelines.md` §3.5).

**Grain** : l'instance pour un maillage sans hiérarchie ; le groupe de paquets pour un maillage à
hiérarchie (amendement 3).

### 3.13 Les groupes de tramage et les dessins indirects (D7, EX-7, EX-9, Q-3, Q-8, SCN-F3, T-GPU-11)

**Un groupe de tramage** (`RasterGroup`) est une clé de pipeline stable du tramage de la visibilité :
`{opaque, découpé} × {une face, deux faces}`. Il n'y en a donc que **quatre**, quelle que soit la
scène : le tramage de la visibilité ne dépend pas de la matière (la matière est évaluée après, une
fois par pixel), sauf la découpe (un test d'alpha, lu par indice dans les paramètres de la matière,
une seule écriture branchée). Le sens des faces est un état dynamique là où l'API le porte (Metal :
état de l'encodeur ; Vulkan : état dynamique du cœur 1.3 ; Direct3D 12 : un pipeline par sens) ;
il reste une clé de groupe partout, pour qu'un dessin ait un seul sens.

**Le tri par comptage sur la carte.** Après l'élimination des paquets, un passage compte les paquets
par groupe, une somme préfixe donne le début de chaque groupe, un second passage range chaque paquet
à sa place : c'est un tri par comptage dont la clé est le groupe, **dans l'ordre opaques, puis
découpés** (puis translucides, en P3c) : Apple écrit que rejeter un pixel ou écrire la profondeur
dans le fragment « fait revenir au cas sans élimination » des surfaces cachées, et que l'ordre à suivre
est « d'abord les opaques, ensuite ceux qui rejettent des pixels, enfin les translucides », sans
entrelacer (WWDC20, session 10602, https://developer.apple.com/videos/play/wwdc2020/10602/) ; Qualcomm
donne la même règle pour ses cartes (https://docs.qualcomm.com/doc/80-78185-2/topic/mobile_best_practices.html).
Cet ordre ne coûte rien et garde l'élimination du matériel pour tous les opaques. C'est la même idée
que le « tri par comptage déguisé » dont la clé est le pipeline, de la présentation de Vulkanised 2026
citée au §3.10, et que les « seaux par état de pipeline » à indice persistant de Remedy (REAC 2024).
Le même passage écrit les **arguments indirects** de chaque groupe (`IndirectBatch` de `gpu.md` §3.15) :
un enregistrement neutre par groupe, indice de pipeline compris, que le noyau commun encode dans la
forme de l'API (demande de `gpu.md` §3.15). **Le processeur enregistre, par vue et par phase, au plus
quatre dessins indirects**, toujours les mêmes, que le graphe garde (bandes gardées) : huit par vue.

**Au premier lot** (`rendu-L1`, DEC-316) : un seul groupe, opaque à une face. Sans second groupe, il
n'y a rien à trier : la passe des paquets ajoute chaque paquet gardé à la liste visible par un compteur
atomique, et **écrit elle-même l'enregistrement du dessin indirect** (sommets, instances, premier
sommet, première instance : la même forme sous Metal, Vulkan et Direct3D 12, §8) ; le processeur
enregistre **un** dessin indirect par vue. Une surface marquée « deux faces » se trame à une face, le
compte le dit (`render.cull.stats`, `double_sided_as_one`). `rendu-L2` apporte le groupe à deux faces,
le tri par comptage et l'encodage par le noyau commun, et retire l'écriture directe (aucun code gardé
pour rien).

**Trois chemins de tramage, une interface** (T-RND-2, `etude-rendu.md` §2.2.3, B-GPU-6). Les trois
lisent la même liste et le même format de paquet ; la **table de politique du renderer**
(`RenderPolicy`, par appareil, sur le modèle de `render-graph.md` §3.11) choisit, mesure à l'appui :

| Chemin | Comment | Sur la machine de mesure |
|--------|---------|--------------------------|
| `instances` (défaut sans mesure) | un dessin indirect par groupe : autant d'instances que de paquets visibles, `max_triangles × 3` sommets ; le shader de sommets lit le paquet de son instance et le triangle de son sommet ; un triangle au-delà du compte du paquet est écarté par une position non valide | à mesurer ici |
| `indices` | un calcul écrit, pour les paquets visibles, la liste compacte de leurs triangles dans un tampon d'indices global ; un dessin indexé indirect par groupe ; le cache de sommets du matériel joue ; l'**élimination par triangle** (dos, taille) y est une option **éteinte par défaut sur les cartes à tuiles** : la présentation de Vulkanised 2026 la dit « contre-productive » sur Adreno, parce qu'elle refait le travail de classement du matériel ; la table mesurée la tranche par carte (le chiffre d'Adreno ne vaut pas pour Apple) | à mesurer ici |
| `mesh` | un lancement de shader de maillage par groupe : le shader d'objet élimine les paquets, le shader de maillage les émet ; **lancement direct** quand l'appareil n'a pas l'indirect (Apple8 : la grille couvre la capacité de la liste, les groupes au-delà du compte sortent aussitôt), **indirect** sinon : sous Metal, l'appel existe depuis macOS 13 et iOS 16 (`drawMeshThreadgroups(indirectBuffer:…)` de l'encodeur de Metal 3 ; sa forme à adresse de l'encodeur de Metal 4 depuis macOS 26), mais **la porte est la famille de la carte** : le dessin de maillage indirect demande Apple9 (fiche des capacités de Metal, `gpu.md` §3.2 P-3) ; Vulkan et Direct3D 12 : capacité lue | lancement direct à mesurer ici ; indirect **bloqué ici** (Apple8 : la famille manque), conçu sans être mesuré |

Le banc `bench/rendu-chemins` (la partie « mesh contre calcul et indirect » de B-GPU-6 et de B1 de
l'étude du rendu) joue les trois sur les scènes `scale-render` et `cmp-*` et écrit la table ; la règle
est celle de DEC-130 (l'option plus rapide au-delà du bruit). Les fils du forum d'Apple signalent de
mauvaises performances des shaders de maillage sur M1 (`etude-rendu.md` §2.2.3) : rien n'est présumé.

**Les pipelines** (D6, C-3, `shaders-et-pipelines.md`). Chaque groupe de tramage et chaque passe de
calcul est une **recette** du manifeste de `t3dd_renderer` ; leurs variantes sont connues et
demandées **au chargement** (`Need::ForLoad`) : 4 groupes × 3 chemins au plus, plus les passes de
calcul ; aucune ne dépend du contenu. Chaque passe déclare au graphe, pour chaque recette qu'elle
pose, la variante spécialisée, la variante à branchements et la matière neutre (la règle de
déclaration demandée à `render-graph.md` par `shaders-et-pipelines.md` §3.9). La **matière neutre**
du tramage est le groupe opaque à une face (une découpe ou un double sens perdus le temps du repli,
comptés) ; celle de la lumière simple, un gris uniforme.

### 3.14 Le tampon de visibilité (T-RND-3, Q-1 du shading)

**Le contrat** (logique, 64 bits par pixel) : **profondeur** (32 bits, flottante, inversée) et
**charge utile** (32 bits) = indice dans la liste des paquets visibles de la vue (les bits hauts) et
numéro du triangle dans le paquet (les 7 bits bas, puisque `max_triangles` ≤ 128). Le champ d'indice
borne la liste à 2²⁵ paquets par vue et par image ; la répartition des bits suit
`render.meshlet.max_triangles` (un champ de moins si les paquets ont au plus 64 triangles, et la
liste peut alors doubler). Ce n'est pas un réglage libre : c'est un invariant de structure déduit
d'un réglage, dit à la compilation de la vue.

**La règle de la liste visible** (la seule du design ; §2 Q-11, §3.10, §9 et §13.1 y renvoient).

- **Borne** : `B = 2^(32 − b)`, où `b` est le nombre de bits du numéro de triangle (7 jusqu'à 128
  triangles par paquet, donc `B = 2²⁵` au défaut de 124 ; 6 jusqu'à 64, donc `B = 2²⁶`). C'est un
  invariant de structure, dit à la compilation de la vue.
- **Capacité** (`render.cull.visible_capacity`, de 2¹⁰ à `B`) : **avant `rendu-niveaux`**, le nombre
  de paquets de toutes les instances de la scène, borné par `B` ; **à partir de `rendu-niveaux`**, un
  paquet pour 8 pixels de la plus grande vue, borné par `B`, plus la réserve grossière (§3.10). Dans
  les deux cas elle grandit seule au point de service, pour l'image suivante, jamais pendant l'image.
- **Écriture bornée** : la passe des paquets prend sa case par un compteur atomique et n'écrit que
  sous la capacité.
- **Débordement compté et dit** : chaque paquet refusé ajoute un au compteur de débordement de la vue,
  lu en différé (`render.cull.stats`, `overflow`) ; l'événement `render.cull_overflow` part au point de
  service (regroupé, jamais un par image) ; `render.status` le dit.
- **Ce qui se passe au-delà, honnêtement** : **avant `rendu-niveaux`, le débordement est possible** et
  un paquet refusé n'est pas dessiné (un trou, compté et dit, jamais silencieux). Il suffit pour cela
  d'instances d'un **même** maillage, dont la géométrie n'est gardée qu'une fois : 10⁵ instances d'un
  maillage de 400 paquets font 4 × 10⁷ paquets, plus que `B = 2²⁵` (3,4 × 10⁷), et la mémoire ne
  l'empêche pas (la liste elle-même ne coûte que 8 octets par case, 256 Mio à la borne ; et une carte
  de 24 à 48 Gio tiendrait même 6,25 Gio (6,7 Go) de paquets distincts). À la borne, une vue montre 4,3 × 10⁹
  triangles, environ 390 fois les pixels d'un écran de 4 112 × 2 658 (pris pour exemple : l'écran de
  la machine de mesure du moment, DEC-148) : c'est une scène sans niveaux de détail. **À partir de
  `rendu-niveaux`**, la réserve grossière garantit qu'aucun débordement ne fait de trou (l'objet
  s'affiche plus grossier, avec une marge, compté).
- **Essai** `visible_overflow_is_counted_and_said` (capacité forcée à 1 024 sur une scène de 4 096
  paquets visibles : le compte vaut 3 072, l'événement part une fois).

**Le stockage en P3 : deux plans** — la cible de profondeur du matériel et une cible entière de 32
bits. Pourquoi, alors que T-RND-3 parle d'un tampon de 64 bits avec un plan B en deux écritures de 32 :
le format 64 bits empaqueté sert au **tramage logiciel**, qui écrit par un maximum atomique de 64
bits ; le tramage **matériel** de P3 a déjà son test de profondeur, et écrire la charge utile par un
atomique dans le fragment rendrait le shader « à effet de bord », ce qui **coupe l'élimination des
surfaces cachées** des cartes à tuiles (celles d'Apple : le matériel résout la visibilité de la tuile
avant d'exécuter les fragments, `etude-rendu.md` §2.0 point 6, et documentation Apple *Tailor your
apps for Apple GPUs and tile-based deferred rendering*). Les deux plans sont **le chemin du matériel**
partout, et **le même contrat** que la forme empaquetée : le lot `rendu-visibilite-64` écrit la forme
empaquetée (cible `RG32Uint` vue en `ulong`, atomiques 64 bits de `gpu.md` §3.5, macOS seulement sur
Apple8) et `bench/rendu-chemins` (partie B3 de l'étude des matières) mesure les deux ; la table la
prend si elle gagne. C'est un écart de forme, dit au §13.1, pas de contrat ; le tramage logiciel de P10
écrira la forme empaquetée.

**Ce que le tampon donne aux autres.** `eclairage.md` lit, par pixel, le paquet et le triangle ;
reconstruit les attributs du triangle (positions relatives à la caméra, coordonnées barycentriques,
**dérivées exactes** par la différence des barycentriques entre pixels voisins, recalculées depuis les
sommets : la règle unique de l'étude des matières, §2.2, testée sur textures rayées) par une
**bibliothèque Slang de reconstruction** que ce design fournit (`shaders/surface.slang`), une seule
écriture pour tous ses lecteurs (matières, vitesse, identifiants, débogage). Le tampon est une
ressource transitoire de la vue, lue par les sections qui suivent.

**Deux réserves déclarées, mesurées.** (1) Le champ de **7 bits** du triangle fixe la borne de 128
triangles par paquet (§3.7) : c'est un choix, que `bench/rendu-chemins` éprouve de 64 à 128 ; passer à
256 coûterait un bit de la liste visible, par un format neuf. (2) Sur les puces d'Apple, les sommets
transformés vont dans un tampon de la tuile ; quand il est plein, la carte **coupe la passe** (« rendu
partiel ») ; Apple n'en donne ni seuil ni coût (WWDC20, session 10602). Le chemin `instances` n'écrit
par sommet qu'une position et un identifiant, ce qui limite le risque ; `bench/rendu-chemins` et
`bench/cmp-geometrie-massive` relèvent le compteur de rendus partiels là où l'outil d'Apple le donne,
et le rapport le publie. Le fabricant de la machine de mesure recommande lui-même cette forme : « M5
permet un rendu efficace par tampon de visibilité : une première passe légère, seulement les
identifiants de primitive » (Apple, présentation technique 111431,
https://developer.apple.com/videos/play/tech-talks/111431/).

**Pas d'anticrénelage par échantillons multiples** dans le tampon de visibilité : l'anticrénelage
vient de l'agrandisseur temporel et de son masque de réactivité (`etude-rendu.md` §4.3) ; une
résolution multiéchantillon dans la tuile reste une voie de `render-graph.md` §3.11 que `eclairage.md`
peut prendre sur un chemin « G-buffer en tuile ».

### 3.15 La vitesse universelle et les masques (T-RND-43, `etude-image-temporelle.md` R3)

Une passe de calcul (`velocity`, section `AfterGeometry`) écrit, **pour tous les pixels**, le vecteur
de mouvement d'écran et le **delta de profondeur** : pour un pixel d'une instance mobile, le point du
triangle est reporté par le placement de l'instance à l'instant τ de l'image d'avant de la vue (§3.6)
et les matrices de l'image d'avant de la vue (son historique, §3.17) ; pour une instance immobile ou le fond, par la seule caméra. Les sommets déformés (P6b)
fourniront leur position d'avant (T-ANI-11). La cible de vitesse a trois **canaux de masque**
réservés (réactivité, translucidité, animation de pixel), écrits par les sections qui les connaissent
(translucide, effets, matières animées), lus par tous les agrandisseurs et ignorés par ceux qui ne
les lisent pas. Le format (deux demi-flottants pour la vitesse, un pour le delta de profondeur, un
octet de masques) est le contrat que `upscaling.md` reçoit ; la vitesse est écrite **à la définition
de la vue**, jamais dans un tampon de vecteurs de plus basse définition recalé par la gigue (T-NON-5) ; sa bande passante en plus est mesurée
(`bench/rendu-1m-instances`, scénario « vitesse »).

### 3.16 La lumière simple (`shade_plain`), du premier lot à toujours

Pour que le premier lot donne une image vraie avant `eclairage.md`, la section `Lighting` reçoit une
passe de calcul, `shade_plain` : elle lit le tampon de visibilité, reconstruit la normale
du triangle (par la bibliothèque de §3.14), et calcule une lumière **simple et physiquement sage** :
un soleil (direction, éclairement, couleur) et une lumière d'ambiance hémisphérique (ciel, sol), sur
une matière diffuse de la couleur `RenderedMesh.tint` (diffus de Lambert, albédo divisé par π : une face
blanche face au soleil par défaut vaut environ 0,95), en lumière linéaire, en demi-flottants ; la
tonalité et la fonction de transfert de l'écran sont dans la passe finale de `present` (§3.20). Ses
valeurs sont des réglages (`render.plain_light.*`), que l'éditeur écrit depuis le soleil de sa scène.
Elle n'a ni ombre, ni reflet, ni matière.

**Ce n'est pas un rendu jetable** (une règle de ce design pour la première image, §14.1) : la passe garde trois
rôles après l'arrivée de `eclairage.md`, chacun une ligne de la table des sections, sans second
chemin :

| Quand | Ce que fait `shade_plain` |
|-------|---------------------------|
| le module de lumière (`eclairage.md`) n'est pas pris (DEC-101 : un outil, une vignette d'asset en P4, un projet qui ne veut pas de matières) | elle remplit la section `Lighting`, comme au premier lot |
| le module de lumière est pris | elle n'est pas déclarée ; `eclairage.md` prend la section (aucun coût, aucune recette demandée) |
| `render.debug.view plain_light` (module `render_diag`) | elle remplace la section `Lighting` de la vue, pour regarder la géométrie sans matière ni lumière complexe (la vue « lumière seule » des outils 3D) |

La matière neutre de son pipeline est un gris uniforme (§3.13). L'essai
`plain_light_is_declared_only_without_the_lighting_module` garde la règle.

### 3.17 Ce qui ne coûte rien quand rien ne change (D16, EX-1, C-5)

**Quel lot.** Les faits et les interrupteurs de cette section arrivent au **second lot**
(`rendu-L2`), pas au premier (DEC-316 demande qu'un premier lot donne tôt une image ; ce design le garde court). D'ici là, une vue refait ses
passes **à chaque image que sa sortie demande** : juste, plus coûteux, compté (`render.stats.read`,
`passes_recorded`) ; une sortie qui ne demande pas d'image (une fenêtre au repos, `frame.md`) ne coûte
toujours rien. L'écart est au §13.1, et `rendu-L2` est sur le chemin de la vue 3D de l'éditeur (§14.1),
dont le banc exige zéro passe quand seul un panneau change.

**Le principe.** Une passe ne peut être sautée que si le graphe a le droit de la sauter et si le
processeur **sait**, avant l'image, qu'elle n'a rien à faire. Deux règles en découlent :

1. **Aucune passe d'une vue n'écrit une importation.** Tout ce qu'une vue garde d'une image à l'autre
   est un **historique possédé par le graphe** (`render-graph.md` §3.6, `history`, décision DEC-314) :
   les **bits de visibilité** de l'image d'avant (instance et paquets), le **niveau de détail retenu**
   par instance, et le **τ et les matrices** de l'image d'avant de la vue (pour la vitesse). Ce sont des
   tampons à deux couches : la passe lit `previous`, écrit `current`. Un historique de tampon et la règle
   « une couche n'avance pas quand ses écrivains sont tous sautés » sont demandés à `render-graph.md`
   (R-R1, §13.6). Ainsi le second passage de `render-graph.md` §3.13 (« une passe qui n'écrit ni
   importation ni exportation et dont tous les consommateurs sont sautés est sautée ») s'applique à
   toute la chaîne de la vue.
2. **Les passes sont facultatives (`optional`), et chacune a un interrupteur** calculé par le processeur
   à partir de **faits qu'il connaît** (l'extinction par l'auteur pour l'image, `render-graph.md` §3.13 ;
   sa forme d'API demandée en R-R1 si `graphe-L1` ne la donne pas) ; leur **repli déclaré** est la
   **sortie gardée** de la vue (`keeps_output`). **Aucune empreinte ni aucun interrupteur ne repose sur
   un compte que seule la carte connaît** (un nombre de mobiles actifs, de blocs marqués, un verdict de
   l'élimination) : ces comptes ne sont jamais lus à temps par le processeur, et la leçon D-12 de
   Trillion3D (une image fixe jamais « tenue » parce que des verdicts variaient avec la gigue) l'interdit.

**Les faits du processeur**, tous connus de `SceneIntake` ou du module avant `PlanImageTask` :

| Fait | D'où il vient |
|------|---------------|
| `scene_version` | montée par `SceneIntake` à tout changement pris (`DrawDelta`) et à tout pas dont l'en-tête dit qu'une ligne de rendu a bougé (§3.4) |
| `last_render_move_step` | le dernier pas où une ligne de rendu a bougé |
| la vue a-t-elle déjà montré ce pas ? | la vue a rendu une image dont le τ **et** le τ d'avant dépassent l'instant de `last_render_move_step` (§3.6 : avant, des mobiles s'interpolent encore ou ont une vitesse) ; tenu dans l'état processeur de la vue |
| `camera_version` | la version du bloc de caméra de la vue, **et** le fait de `present` « aucune entrée de l'ensemble de verrou depuis la frontière » (demande P-R2) |
| `late_version` | le contenu du bloc `late_placements` comparé à celui de l'image d'avant (quelques entrées) |
| `settings_version` | les réglages du rendu et ceux des sections de la vue |
| `mesh_arrivals` | un maillage arrivé au point de service depuis la dernière image de la vue |
| `jitter_frozen` | le fait de `upscaling.md` : la gigue de la vue est figée (T-RND-50) |

**Les interrupteurs** :

| Passe | Éteinte quand |
|-------|---------------|
| `scene_upload` | `SceneIntake` n'a pris aucun changement ni aucune zone à envoyer |
| `scene_apply` | aucun pas neuf n'a été pris pour cet appareil (idempotente par le numéro de pas, §3.5) |
| `blocks_refit` | aucun pas pris n'a fait bouger une ligne de rendu |
| **toutes les passes d'une vue** (`view_setup`, la chaîne d'élimination, le tramage, la pyramide, la vitesse, les sections des autres modules, les aides, l'export) | la vue a montré `scene_version`, `last_render_move_step` est dépassé par son τ, et `camera_version`, `late_version`, `settings_version` n'ont pas bougé, aucun maillage n'est arrivé, et la gigue est figée (ou la vue n'a pas d'agrandisseur temporel) |

**Ce que cela donne.** Scène et caméra immobiles, gigue figée : **aucune passe de la vue n'est
soumise** ; l'image gardée est relue par la composition ; la carte ne fait rien pour la vue. Seul un
panneau de l'éditeur change : idem. La caméra seule bouge : aucun octet n'est envoyé à la carte,
aucune recompilation ; les passes de la vue tournent (elles doivent : la vue change) ; celles qui lisent
le bloc de caméra se réenregistrent tant que la **racine d'image** de `gpu.md` (G1 de
`render-graph.md`) n'est pas écrite, puis se gardent elles aussi. **Le cas de bord** : une entrée de
l'ensemble de verrou arrive entre le plan et la soumission alors que la vue a été éteinte ; l'image part
avec la vue gardée et une image est aussitôt redemandée : une image de retard, comptée
(`render.view_latched_after_off`), jamais une image fausse.

**L'essai** `still_view_submits_none_of_its_passes` tient pour de vrai : une scène de `scale-render`
chargée, rien ne bouge, gigue figée ; il compte les passes soumises de la vue par `render_graph.stats`
(zéro) et les octets envoyés (zéro), sur le backend de référence et sur Metal ; puis il fait bouger une
instance, vérifie que la vue tourne à nouveau, et qu'elle s'éteint dès qu'une image a montré le dernier
mouvement avec un τ d'avant au-delà de lui.

**Demander une image.** Une image n'est demandée (`frame.output.redraw`) que si un des faits ci-dessus
change pour une vue montrée. Sinon `frame.md` ne demande rien, et le rendu ne contredit jamais son
redessin à la demande.

### 3.18 Les dessins d'aide, hors de la scène, et l'interface (brief de P3)

Le brief demande comment « un dessin en peu de lots, hors de la scène 3D, passe par le renderer ».
Deux cas, deux réponses :

- **L'interface** (`interface-de-jeu.md`) a ses propres passes (instances et courbes de
  `t3dd_ui_draw`), après l'agrandissement, à la définition de l'écran (T-UI-5) ; elle **lit** l'image
  de la vue (§3.20) et ne passe pas par le renderer. Ce design ne dessine pas l'interface.
- **Les dessins d'aide** de la vue 3D (lignes, croix, boîtes, sphères en fil, flèches, poignées de
  déplacement, la **grille du sol** de l'éditeur) passent par le renderer, section `Helpers`, en **peu de lots** : le demandeur dépose des **lots d'aide**
  (`HelperBatch` : une sorte, une liste d'instances de 32 octets dans un tampon à plages, une
  règle de profondeur : testée contre la vue, ou par-dessus) ; une passe par sorte, une instance par
  aide, un dessin par lot. La **grille du sol** est une passe analytique (un plan infini calculé dans
  le fragment, lignes lissées à plusieurs échelles qui s'effacent en se serrant et vers l'horizon,
  `editeur.md` écart voulu 8, DEC-284) ; ses paramètres sont les réglages de l'éditeur qu'il lui
  donne. Les dessins d'aide sont tracés **après l'agrandissement**, à la définition de la vue
  exportée, pour qu'une ligne reste fine ; ils lisent la profondeur agrandie pour le test.

Un lot d'aide inchangé garde sa bande ; aucun lot : aucune passe.

**Le texte posé dans le monde** (une étiquette au-dessus d'un objet, un texte de diagnostic) n'est
**pas** une sorte d'aide : il est dessiné par l'interface, par son chemin de courbes exactes (T-UI-4,
`interface-de-jeu.md`), ancré sur le placement que l'interpolateur du processeur donne pour l'entité
(`CpuInterpolated`, `frame.md` §3.9), qui tombe au pixel sur l'objet que la carte dessine (§3.4). Une
seule écriture du texte dans le moteur.

### 3.19 Passes d'identifiants, mode de référence, déterminisme (film, configurateurs, production virtuelle)

**Le moteur ne sert pas qu'au jeu.** Ce design sert de la même façon la vidéo, le film, les
configurateurs et la production virtuelle ; ce qui change :

| Usage | Ce que le renderer y fait |
|-------|---------------------------|
| **Film et vidéo** (rendu image par image vers des fichiers, P6e) | module `render_ids` : passes de composition écrites **depuis le tampon de visibilité** (T-FILM-9) : identifiant d'objet et de matière (hachage stable, pour la composition par identifiants de type Cryptomatte), profondeur, normales, vitesse ; l'albédo et l'éclairage viennent des sections de `eclairage.md` ; **élimination ordonnée** (`render.cull.ordered = true` : les listes compactées par somme préfixe au lieu d'atomiques, même ordre à chaque exécution sur un même appareil) ; pipelines attendus avant une image (`wait_offline`, `shaders-et-pipelines.md` §3.17) |
| **Mode de référence** (demande de `mires.md`) | `render.reference.render` : une vue rendue à l'échelle 1, N fois avec une gigue décalée, accumulée en flottants 32 bits, sans historique, sans sortie gardée, sans bits de visibilité de l'image d'avant (phase 1 vide), élimination ordonnée : déterministe sur l'appareil ; jamais promis identique à l'octet entre deux familles de cartes (T-NON-41) |
| **Configurateur** (voiture, meuble, bâtiment) | changer une couleur, une jante, une finition = un enregistrement `Materials` ou `Mesh` de 32 octets ; toutes les variantes de pipelines sont dans l'inventaire (`shaders-et-pipelines.md` §3.17) ; aucune recompilation, aucune image qui attend |
| **Production virtuelle** (murs de LED, caméra suivie) | vues `Wall` en projection hors axe, une par portion de mur, plusieurs par machine ; le tronc intérieur à pleine qualité, l'extérieur à seuil de détail et définition réglables par vue (T-PV-1) ; une saccade se voit sur le plateau : mêmes exigences que le jeu |

### 3.20 La vue exportée : l'éditeur et l'interface (`ViewOutputId`)

**Ouvrir une vue** (`RenderViews::open_view(ViewDesc) -> ViewOutputId`) : le renderer ajoute à la
contribution de la sortie de la fenêtre (`render-graph.md` §3.17) les sections de la vue ; sa **couleur de sortie**
est une texture du graphe **exportée**, à la taille du trou (`Extent::Explicit`, sous la capacité de
la sortie : un trou qui change de taille ne recompile rien, `render-graph.md` §3.9), marquée
`keeps_output`, dans l'usage « lue par les fragments ». L'export est **linéaire, en demi-flottants**
(T-LAT-12 : linéaire et flottant jusqu'à la passe de sortie) ; la passe de sortie de `present`
(`presentation.md` §3.13) applique le profil de l'écran à ce qu'elle compose (demande P-R1, §13.6).

**La vue principale d'une sortie, jusqu'à l'écran** (le cas du premier lot : la fenêtre de
`examples/p3-premiere-scene`, et demain l'écran d'un jeu). La vue `Main` n'écrit jamais l'image de la
couche : sa couleur reste **linéaire, en demi-flottants** (T-LAT-12). Entre cette couleur et l'écran, il
faut la **passe finale** dont `presentation.md` §3.13 écrit le contrat (« elle lit l'image de sortie en
lumière linéaire, en flottants ; elle reçoit le profil, le pic lu de l'écran et le blanc de papier ; elle
applique la tonalité, le passage de gamut et la fonction de transfert du profil, puis compose
l'interface au blanc de papier »), et que `presentation.md` renvoie à `image-finale.md` (P3c). Une
image linéaire envoyée telle quelle à l'écran **saturerait** : avec la lumière simple, une face blanche
face au soleil vaut environ 0,95, le ciel s'ajoute, et tout ce qui dépasse 1 serait coupé net, avec un
virage des teintes. Ce design demande donc à `presentation.md` (**P-R3**, §13.6) un **premier contenu
définitif** de cette passe, au lot **`present-passe-finale`**.

**Deux temps, selon le chemin de la surface** (`presentation.md` amendement 18, ligne 7 : « `compose`
vaut dès qu'une passe finale existe et que le chemin `compose` est écrit sous la réalisation de la
surface » ; sous Metal, ce chemin vient avec `metal-L2`, et « la première fenêtre est donc en `copy` ») :

1. **D'abord, sous Metal, la surface reste en `copy`.** La passe finale **se joue dans l'image** : c'est
   une passe du graphe de la sortie (`graphe-sortie`), après les sections des vues ; elle lit la couleur
   linéaire de la vue, applique la tonalité, le passage de gamut et la fonction de transfert, et écrit
   **l'image de sortie au format de la couche** ; `present` la **copie** ensuite dans l'image de la couche
   par le chemin `copy` (`gpu.md` amendement 16), comme il copie la mire aujourd'hui. **Le profil est
   alors `sdr` (sRGB)** : avant `presentation-L4`, aucun profil d'écran n'est lu (`presentation.md` §14),
   et l'image est en SDR. C'est ce que livre `present-passe-finale`, sur le chemin de la première image
   (§14.1). **Cette part, « la passe jouée dans l'image et copiée », et son essai
   `final_pass_on_copy_writes_the_final_image` passent de `presentation-L4` à `present-passe-finale`**
   (P-R3) : un découpage en lots, rien de retiré (DEC-264).
2. **Ensuite, la même passe passe en `compose`** : quand la part `compose` de `metal-L2` (après `gpu-L4b` ;
   `metal-pont-image-cible` est fusionné) et `presentation-L4` (la lecture des profils, du pic et du blanc de
   papier) sont fusionnés, la surface prend `compose` (`SurfaceDesc::wants = Compose`), la passe finale
   écrit directement l'image acquise de la couche, et le **prolongement EDR** (ci-dessous) s'allume sur
   un écran qui le porte. Rien n'est réécrit : la passe est la même, seule sa cible change, ce que
   `presentation.md` §3.13 prévoit. Ces lots sont au §14.1, après la première image, avec leur état.

**Ce que la passe finale contient dès `present-passe-finale`** (P-R3) :

- **la tonalité neutre de Khronos** (*PBR Neutral*) par défaut : elle rend **à l'identique** les
  couleurs de base jusqu'à un seuil, puis comprime les hautes lumières en désaturant, pour que les
  couleurs d'un objet physiquement décrit restent celles de son asset (sources premières et moteurs qui
  l'emploient, chacun sourcé, au §8). Ses trois paramètres sont **les constantes publiées** par Khronos
  (réflectance de Fresnel à incidence normale F90 = 0,04 ; début de la compression Ks = 0,8 − F90 =
  0,76 ; vitesse de désaturation Kd = 0,15) : ils définissent la courbe nommée `neutral` ; un autre
  aspect se choisit par une autre courbe ou par la table de T-RND-47, jamais en déformant celle-ci (une
  constante par courbe publiée, comme la matrice d'un espace de couleur) ;
- **T-RND-47 (DEC-163, IMG R8)** demande à P3c une « tonalité par table 3D portable avec une base neutre
  à nous et deux courbes prêtes (dont une adaptée à la crête de l'écran) » : cette **base neutre à nous,
  c'est `image-finale.md` qui l'écrit** ; la courbe de Khronos est **proposée comme son point de
  départ**, rien de plus. `neutral` reste **la courbe du module `present`** : celle de la passe finale
  quand le module d'image finale n'est pas pris, et un choix parmi d'autres quand il l'est ; rien n'est
  jeté quand P3c suit T-RND-47 (sa base neutre et sa table s'ajoutent sous leurs propres noms) ;
- **le réglage `present.final.tone_curve`** (`neutral`, `none` pour le diagnostic ; liste ouverte)
  **appartient au module `present`**, que le module d'image finale soit pris ou non : `present` porte la
  passe finale et la déclare ; le module d'image finale, quand il est pris, **ajoute** ses choix à la
  liste (les courbes « film », la table 3D) ; la forme « une liste de choix qu'un module qui en requiert
  un autre complète » n'existe pas dans `reglages.md` (un choix y est une énumération fermée qui dérive
  `SettingChoice`) : elle lui est demandée
  (**S-R1**, §13.6), et d'ici là `present` déclare la liste entière, les choix d'un module absent bloqués
  et dits ; le module d'image finale place avant la passe finale l'exposition, le bloom et
  l'étalonnage ; non pris, la liste reste `neutral` et `none` ;
- **l'espace de couleur de travail n'est pas choisi ici** : la passe le lit dans un **fait de type
  `ColorSpace`** (l'étiquette de `core.md` §3.13), `render.working_color_space`, dont le **fournisseur est
  le module `render`** et la **valeur de départ `LinearSrgb`** (le seul espace que produisent la lumière
  simple et les teintes de `RenderedMesh`) ; sa ligne de `KNOWN_FACTS` (`crates/t3dd_settings/src/fact.rs`)
  est écrite par `rendu-L1`, par exception de fichier nommée à sa ligne du §14 ; `eclairage.md` ou
  `image-finale.md` le changent **par un amendement de ce design**, jamais en écrivant le fait
  eux-mêmes ; le passage de gamut va de cet espace à celui du profil (sRGB, Display P3, Rec.2020) ;
- **les fonctions de transfert de tous les profils de T-LAT-12 sont écrites** dans la passe : sRGB
  (`sdr`), linéaire étendu (EDR d'Apple, scRGB), **PQ (HDR10) et HLG** ; chacune est une variante
  compilée au chargement (C-3) ; une fonction dont l'écran, la surface ou le système manque est
  **bloquée et dite** (`gpu.path_blocked` avec la raison, `present.path.list`), jamais absente
  (DEC-142, DEC-148) : sous Apple, PQ et HLG restent bloqués tant que la lecture de P191 n'est pas codée
  (`presentation.md` §3.13) ; avant `presentation-L4`, seul `sdr` est choisi ;
- **le prolongement EDR et HDR** : la courbe neutre est étirée jusqu'au rapport du pic lu de l'écran au
  blanc de papier (le seuil de compression monte avec lui) ; ce prolongement n'est pas dans la
  publication de Khronos (écrite pour le SDR) : il est dit comme nôtre, s'allume au second temps
  ci-dessus, et sa forme est confirmée par `image-finale.md` sur la mire de calibration de T-LAT-12 ;
  son coût se mesure par le banc B7 de T-LAT-12, `bench/hdr-sortie` (coût de la passe de sortie FP16 et
  PQ).

**P-R3 est validée par le mainteneur** : elle fixe l'aspect par défaut de **toute** image du moteur avant
P3c ; elle lui est posée comme question 12 du §13.4, dans le même questionnaire que la question 10.

La même passe sert la **vue de l'éditeur** : l'image de la vue est posée dans le trou par la passe
finale, avec la même tonalité ; P-R1 est ainsi tenue par P-R3 (une seule passe, aucun second chemin).
Le moteur étudié applique à sa sortie une transformation de type film dérivée d'ACES (sa documentation
de la sortie HDR, §8) ; ici la tonalité neutre garde la couleur de l'asset, dans l'éditeur comme dans
la première image, et le choix « film » est un réglage du projet.

**Ce que reçoit la composition** (`interface-de-jeu.md` demande 14) : `ViewImage { bind: BindIndex,
timeline: u64 }`, l'indice de liaison de l'image et le numéro de l'image qui l'a écrite, lus par le
genre `View` de `t3dd_ui` ; la composition sur la carte, **sans copie** (DEC-039, T-GPU-4), reste sur
le chemin `compose` de `gpu.md` §3.20. Une image neuve de la vue demande une image de la sortie qui la
montre (`frame.output.redraw`) **sans salir l'interface** : seul le rectangle de la vue change.

**La vue 3D de l'éditeur** (`editeur.md` §3.10, pas 10) est une vue `Editor` : le lot
`editeur-vue-rendu` (de `editeur.md`) ouvre la vue, lui donne la caméra de l'éditeur (bloc de caméra
verrouillé par `present` au dernier instant, `editeur.md` §3.10 point 3), dépose la grille et les
poignées en lots d'aide (§3.18), et retire la vue provisoire. Quand seul un panneau change, la vue
ne coûte rien (§3.17).

**Désigner un objet** (T-EDI-7 : « sélection par lecture de l'identifiant d'objet au pixel dans le
tampon de visibilité, par rectangle sur le GPU » ; aucun rayon lancé sur la scène) :

- `render.view.pick {view, x, y}` : une petite passe de calcul de la section `AfterGeometry` lit, au
  pixel, la charge du tampon de visibilité, en tire l'identifiant d'objet stable (§3.5) et la
  profondeur, et l'écrit dans un tampon de lecture ; le processeur le lit **en différé**
  (`gpu.md` §3.13), au point de service d'une image suivante, **jamais attendu** ; la réponse part en
  événement (`render.picked`, avec l'entité, la profondeur et le numéro de l'image) ;
- `render.view.pick_rect {view, rect}` : la même passe marque, sur la carte, les identifiants
  d'objet présents dans le rectangle (un bit par instance, compacté en une liste), lue de même ;
- une demande de désignation **allume** la vue pour une image (elle ne réveille rien d'autre) ; la
  passe n'existe dans la contribution que si le module `render_diag` ou l'hôte éditeur l'a demandée
  (le jeu livré ne la porte pas sans raison).

### 3.21 Réserves pour la suite (DEC-065 : ce que P3 prépare)

| Pour | Ce qui est réservé ici | Ce que le chantier ajoutera |
|------|------------------------|-----------------------------|
| **Ombres** (P3c ; T-RND-29) | **le journal des changements de scène** de l'image (`SceneChangeLog` : boîtes des instances ajoutées, retirées ou déplacées, compactées par la carte, et un **compteur de version** de la scène par région) ; la sorte de vue `Shadow` dans la table des vues (T-RND-29 exige dès P3 « une interface de visibilité » des ombres : la voici), avec son propre état de visibilité : une vue d'ombre **réutilise la scène et l'élimination** (même blocs, mêmes paquets, sans pyramide de la vue principale) | `ombres.md` : quand le compteur ne bouge pas, aucune passe d'ombre n'est enregistrée |
| **Seconde vue d'éditeur** | rien de plus : une vue `Editor` de plus, éliminée dans le même lancement | — |
| **Ciel et brouillard** (`etude-rendu.md` §4.3) | la section `Atmosphere`, vide : nuages et brouillard lisent la profondeur après les opaques et se composent avant le translucide ; la perspective aérienne s'applique aux opaques en une lecture ; deux historiques (nuages, brouillard) seront des historiques du graphe ; la carte d'ombre légère des nuages et la carte « dessus » (abri sous un toit) seront des ressources de cette section | `ciel-et-atmosphere.md` (P3c) |
| **Translucide** | la section `Translucent`, vide ; le groupe de tramage translucide viendra **après** les découpés (§3.13) | `image-finale.md`, P3c |
| **Cheveux, eau, verre** | rien en P3 : leurs groupes et leurs passes s'ajouteront par leurs designs, sans place vide ici | P3c, P3d |
| **Déformation** (P6b, T-ANI-11) | drapeau « déformé après coup » et borne de déplacement du paquet ; un drapeau de la fiche fixe dit qu'une table creuse donne, pour l'instance, sa plage de sommets déformés (actuels et précédents) | `animation.md` : une passe de skinning déclarée au graphe, avant `Geometry` |
| **Géométrie virtualisée** (P10) | erreurs propre et parent, groupe et page dans l'en-tête ; table des vues commune ; journal des changements ; forme empaquetée du tampon de visibilité ; la hiérarchie, son format, sa résidence, son disque compressé, la coupe et le tramage logiciel avancés par l'amendement 3 | `geometrie-virtualisee.md` |
| **Rayons** (P3c, P10) | le même format de paquet sert à construire les structures d'accélération (`etude-rendu.md` §2.2.4 : paquets de 128 triangles « laissent la porte ouverte ») | `lumiere-indirecte.md` |
| **Acoustique** (T-AUD-8) | la scène de rayons partagée vient du même format de paquet et des mêmes instances | P6b |

### 3.22 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS, iPadOS (Metal) | PlayStation | Autres (WebGPU, chemin 2 de l'export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| dessin indirect à compte écrit par la carte (groupes de tramage) | exécution indirecte à compte | dessin indirect à compte ; sinon dessins multiples mis à zéro par la carte | tampon de commandes indirectes encodé par la carte (`gpu.md` P-1) | interface du kit | dessin indirect, un par groupe (quatre au plus) | boucle de dessins indirects | Metal : à mesurer ici (B-GPU-6) ; autres : conçus sans être mesurés |
| shaders de maillage, lancement direct | modèle 6.5 | `VK_EXT_mesh_shader` | Apple7 et plus | kit | refusé, nommé (T-WEB-13) | chemin `instances` | Metal : à mesurer ici ; autres : conçus |
| shaders de maillage, lancement indirect | exécution indirecte de maillage | indirect à compte | famille Apple9 et plus (l'appel existe depuis macOS 13 et iOS 16) | kit | refusé | lancement direct, ou `instances` | **bloqué ici** (Apple8) ; conçu sans être mesuré |
| chemin `indices` (liste compacte de triangles) | oui | oui | oui | kit | oui | `instances` | Metal : à mesurer ici |
| élimination par triangle (chemin `indices`) | allumée sans mesure | éteinte sans mesure sur une carte à tuiles lue, allumée sinon | éteinte sans mesure (tuiles) | kit | éteinte | éteinte | Metal : à mesurer ici ; autres : conçus |
| tampon de visibilité en deux plans | oui | oui | oui | kit | oui | — | Metal : à mesurer ici |
| tampon de visibilité empaqueté (atomiques 64 bits) | modèle 6.6 | `shaderInt64` et atomiques sur image | min et max sur Apple8 macOS seulement ; complètes Apple9 | kit | absent | deux plans | Metal macOS : à mesurer ici (B3) ; iOS d'avant Apple9 : bloqué, deux plans |
| pyramide en un lancement (atomique de portée appareil, dernier groupe) | oui | oui | oui | kit | selon le navigateur | un lancement par groupe de niveaux | Metal : à mesurer ici |
| opérations de groupe (compaction, sommes) | modèle 6.0 et plus | sous-groupes du cœur 1.1 | fonctions de groupe SIMD | kit | sous-groupes si accordés | mémoire partagée du groupe | Metal : à mesurer ici ; demande G-R1 (§13.6) |
| état dynamique du sens des faces | non (un pipeline par sens) | cœur 1.3 | état de l'encodeur | kit | non | un pipeline par sens | lu ; conçu |
| stéréo en un tour (`multiview`) | instanciation de vues | multivue (cœur 1.1) | amplification de sommets (Apple6, 8 vues au plus) | kit | absent | une passe par œil | conçu sans être mesuré (aucun casque ici) |
| fovéation fixe (`variable_rate`) | taux d'ombrage variable | taux d'ombrage de fragments, densité de fragments | carte de taux de tramage | kit | absent | taux plein | conçu sans être mesuré |
| mémoire partagée processeur et carte | selon l'adaptateur (architecture lue) | type de mémoire lu | toujours sur les puces d'Apple | kit | non | copie des voies une fois par pas | mesuré ici (partagée) ; séparée : conçue sans être mesurée |
| lecture différée des compteurs et des listes de rangement | lecture de `gpu.md` §3.13 | idem | idem | kit | `mapAsync` | — | Metal : à mesurer ici |
| parcours par tours (amendement 3) | oui | oui | oui | kit | oui | — | Metal : à mesurer ici ; autres : conçus |
| parcours par fils persistants (amendement 3) | permis, attente bornée, barrières du producteur et du lecteur ; la garantie, lue si la demande (c) aboutit, lève la borne | permis (le modèle mémoire et sa portée appareil sont requis par Vulkan 1.3, le plancher de `gpu.md`) | permis si le langage lu est MSL 3.2 ou plus (macOS 15, iOS 18) **et** la carte une carte d'Apple ; sinon, par tours (Mac à carte séparée) ; garantie lue dès Apple11 | kit | **par tours seulement** (atomiques relâchés, aucune barrière de portée appareil) | par tours (relais à la fin de chaque lancement) | écrit partout ; choisi carte par carte par la mesure |
| arité lue de la largeur SIMD (G-R1) (amendement 3) | largeur des vagues | taille de sous-groupe | largeur d'exécution | kit | sous-groupes si accordés | le réglage | conçu |
| lecture du format (opérations de bits) (amendement 3) | `countbits`, `firstbithigh` | `bitCount`, `findMSB` | `popcount`, `clz` | kit | `countOneBits`, `firstLeadingBit` | format du §3.7 | Metal : à mesurer ici |
| lecture du disque (amendement 3) | DirectStorage (demande (b)) | `io_uring` (Linux) ; lecture asynchrone du système (Android) | `MTLIOCommandQueue` (demande (a)) | kit (DirectStorage et décompresseur matériel sur Xbox) | lecture du navigateur | tâches bloquantes de la famille de service, puis `t3dd_io` | repli : écrit partout ; chemins natifs : conçus, demandes (a) et (b) |
| couche générale décompressée par le système ou la carte (amendement 3) | **après `flux-gdeflate`**, GDeflate par DirectStorage (demande (b)) | **après `flux-gdeflate`**, `VK_EXT_memory_decompression` ou `VK_NV_memory_decompression`, sinon le noyau GDeflate publié (Apache-2.0) porté en Slang (demande (b)) | la file de Metal, sur **sa variante du conteneur** (`lz4`, `lzBitmap`) | décompresseur matériel de la console | — | décodée sur les tâches de fond | conçus ; macOS : à mesurer ici |
| codage de disque (amendement 3) | sur la carte (`dense_decode.slang`) quand la couche y est décodée, sinon tâches de fond | idem | tâches de fond (mémoire unifiée), ou la carte | selon le kit | tâches de fond | tâches de fond | écrit partout ; temps de carte compté |
| ressources éparses (amendement 3) | réservées, liées par tuiles | liaison éparse, lue | à placement, Metal 4, Apple8 et plus | kit | absent | réserve de blocs sous-allouée sans miroir (point 4.7) | P10 ; la réserve sous-allouée est le chemin de P3 partout |
| dessin logiciel par atomique de 64 bits (amendement 3) | modèle 6.6 : tampons bruts ; textures typées si accordées | `shaderBufferInt64Atomics` ; images par `VK_EXT_shader_image_atomic_int64` (`shaderImageInt64Atomics`), lus | Apple8 macOS : minimum et maximum ; Apple9 et plus : partout | kit | absent | plan B en deux passes de 32 bits, ou circuit seul | Metal macOS : à mesurer ici ; iOS d'Apple8 : plan B ; autres : conçus |
| plan B en deux passes de 32 bits (amendement 3) | oui | oui | oui | kit | oui | circuit seul | essayé sur la référence |
| mémoire partagée ou séparée pour l'envoi des blocs (amendement 3) | selon l'adaptateur | type lu | partagée sur les puces d'Apple | kit | non | copie au point de service | partagée : mesurée ici ; séparée : conçue |

Les lignes de l'amendement 3 rangent la Xbox dans la colonne des consoles (son décompresseur matériel).

Une capacité absente est **bloquée et dite** (`render.status` : la capacité, le chemin pris, la
raison, lus de `gpu.md` `PathState`), jamais absente.

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates : types concrets, et un
trait objet pour les crochets de section, appelé hors de l'image.

```rust
// t3dd_geometry — library (no module, no state)
pub struct MeshData<'a> { pub positions: &'a [[f32; 3]], pub normals: Option<&'a [[f32; 3]]>, pub tangents: Option<&'a [[f32; 4]]>,
                          pub uvs: &'a [&'a [[f32; 2]]], pub colors: Option<&'a [[f32; 4]]>, pub indices: &'a [u32], pub parts: &'a [MeshPart] }
pub struct MeshPart { pub first_index: u32, pub index_count: u32, pub material_slot: u16 }
pub struct MeshletLimits { pub max_vertices: u16, pub max_triangles: u16 }          // checked: vertices ≤ 256, triangles ≤ 128
pub struct BuildParams { pub limits: MeshletLimits, pub position_precision_m: f32, pub lod: Option<LodParams> }
pub struct LodParams { pub max_levels: u8, pub reduction_permille: u16, pub thin_part_weight: f32 }   // lot geometrie-niveaux
pub struct BuiltMesh { /* levels, MeshletHeader array, packed vertices, packed triangles, bounds, attribute set; bytemuck::Pod arrays */ }
#[repr(C)] pub struct MeshletHeader { /* 64 bytes, generated from shaders/meshlet.slang (§3.7) */ }
pub enum ShapeDesc { Box { half: [f32; 3] }, Sphere { radius: f32, segments: u16 }, Plane { half: [f32; 2], cells: u16 },
                     Cylinder { radius: f32, half_height: f32, segments: u16 }, Cone { radius: f32, height: f32, segments: u16 },
                     Capsule { radius: f32, half_height: f32, segments: u16 }, Torus { major: f32, minor: f32, segments: u16 } }
pub fn build_mesh(data: &MeshData<'_>, params: &BuildParams) -> Result<BuiltMesh, GeometryError>;   // geometry.* codes
pub fn build_shape(shape: &ShapeDesc, params: &BuildParams) -> Result<BuiltMesh, GeometryError>;
// amendment 3: the dense geometry (replaces the offline-only hierarchy)
// t3dd_geometry — lots geometrie-hierarchie and geometrie-compacte
pub const NO_GROUP: u32 = u32::MAX;
pub struct HierarchyParams { pub group_target: u16, pub reduction_permille: u16, pub stall_permille: u16,
                             pub roots_max_permille: u16, pub normal_error_weight: f32, pub tree_arity: u8,
                             pub build_budget_bytes: u64, pub compact: CompactParams }
pub struct CompactParams { pub normal_bits: u8, pub tangent_angle_bits: u8, pub keep_tangents: bool, pub uv_bits: u8 }
pub struct MeshletHierarchy { /* groups: [MeshletGroup], origins: [u32], nodes: [TreeNode], level_roots, depth, report; Pod arrays */ }
#[repr(C)] pub struct MeshletGroup { /* 32 bytes, generated from shaders/hierarchy.slang */ }
#[repr(C)] pub struct TreeNode { /* 48 bytes, generated from shaders/hierarchy.slang */ }
pub fn build_meshlet_hierarchy(data: &MeshData<'_>, mesh: &BuiltMesh, params: &HierarchyParams)
    -> Result<MeshletHierarchy, GeometryError>;

pub enum GeometryError { /* each with its code: geometry.empty, geometry.limits_out_of_range, geometry.error_not_monotone, … */ }

// t3dd_renderer — components (module `render`)
#[derive(Component, Reflect)] pub struct RenderedMesh { pub mesh: MeshSource, pub materials: MaterialSetRef, pub tint: LinearRgb,
    pub layers: u32, pub flags: DrawFlags, pub motion: MotionHint, pub lod: LodChoice, pub draw_distance: DistanceRange }
pub enum MeshSource { Asset(AssetRef), Shape(ShapeDesc), Named(NameKey) }
pub enum MotionHint { Observe, Still, Moving }   // where the cull keeps the instance: observed, always in a block, always in the movers' list
pub struct LodChoice { pub bias_eighths: i8, pub forced: Option<u8> }
pub struct DrawFlags(u16);     // VISIBLE, CASTS_SHADOW, TWO_SIDED, OCCLUDER, OCCLUDEE, and the two bits of MotionHint
#[repr(C)] pub struct DrawDelta { /* 64 bytes (§3.4); generated from shaders/scene.slang so the layout is one source */ }
// the module's two channels: PublishChannel<DrawDelta> (with a per-step header: complete flag, count of render rows moved)
// and PublishChannel<AddedPlacement>, AddedPlacement having the exact layout of frame.md's TransformRecord

// t3dd_renderer — module state (off the image)
pub struct RenderModule { /* per device: DeviceScene, mesh store, RenderPolicy; views; settings snapshot */ }
pub struct DeviceScene { /* last applied step, slot allocator and quarantine, entity → slot table, RangeBuffers, mover pool,
                             blocks, waiting places, the processor facts (scene_version, last_render_move_step) */ }
pub struct InstanceSlot(u32);  // stable for the life of the instance; u32::MAX = none
define_handle! { pub struct MeshId; }
pub enum MeshKey { Asset(AssetHandle), Shape(ShapeKey), Named(NameKey) }   // what DrawDelta carries; SceneIntake maps it to a MeshId
#[repr(C)] pub struct InstanceRecord { /* 32 bytes (§3.5), generated from shaders/scene.slang */ }
pub struct ViewOutputId(u32);  // with a generation; stale ids refused (render.unknown_view)
pub struct ViewDesc { pub name: NameKey, pub output: RenderOutputId, pub kind: ViewKind, pub projection: Projection,
                      pub camera: CameraSource, pub extent: Extent2d, pub layers: u32, pub rules: ViewRules }
pub enum ViewKind { Main, Editor, Capture, Eye { pair: u32, eye: u8 }, Wall { wall: u32 }, Shadow }
pub enum Projection { Perspective { vertical_fov_rad: f32, near_m: f32 }, OffAxis { left: f32, right: f32, bottom: f32, top: f32, near_m: f32 },
                      Orthographic { half_height_m: f32, depth_m: f32 }, Physical { focal_mm: f32, sensor_mm: [f32; 2], shift_mm: [f32; 2], near_m: f32 } }
pub enum CameraSource { Entity(EntityRef), Block(ImageBlockId) }   // the late-latched camera of present, or an entity's published placement
pub struct ViewRules { pub occlusion: bool, pub lod_error_px: Option<f32>, pub lod_bias_eighths: i8, pub forced_lod: Option<u8>, pub picking: bool }
pub struct ViewImage { pub bind: BindIndex, pub timeline: u64 }
pub struct RenderViews { /* Send + Sync view of the module's view table, cloned by the editor and the ui */ }
impl RenderViews {
    pub fn open_view(&self, desc: ViewDesc) -> Result<ViewOutputId, RenderError>;    // deposits the view's contribution; off the image
    pub fn close_view(&self, view: ViewOutputId) -> Result<(), RenderError>;
    pub fn set_view(&self, view: ViewOutputId, change: ViewChange) -> Result<(), RenderError>;   // extent within capacity: no recompile
    pub fn image(&self, view: ViewOutputId) -> Option<ViewImage>;                       // None before its first image
    pub fn pick(&self, view: ViewOutputId, at: [u32; 2]) -> Result<PickTicket, RenderError>;      // answered later by the event render.picked; never waited
    pub fn pick_rect(&self, view: ViewOutputId, rect: RectU32) -> Result<PickTicket, RenderError>;
}

// the sections of an output's contribution (§3.9): the scene once, then each view's; other render modules add their passes
pub enum ViewSection { Scene, Setup, Geometry, AfterGeometry, Lighting, Shadows, Atmosphere, Translucent, Resolve, Helpers, Export }
pub struct ViewResources { /* DeclaredTexture/DeclaredBuffer/DeclaredHistory handles of the view: visibility (two planes), depth,
                              visible meshlet list, visible instances and their placements at the view's τ, velocity and masks,
                              view colour, view constants, the view's histories (visibility bits, retained levels, previous τ and matrices),
                              scene imports */ }
pub trait SectionHook: Send + Sync + 'static {
    fn section(&self) -> ViewSection;
    /// Declares the hook's passes for one view, off the image, in the output's own PassSetBuilder; its passes are optional
    /// and take the view's switch (§3.17) unless they say otherwise.
    fn declare(&self, view: &ViewFacts, resources: &ViewResources, set: &mut PassSetBuilder) -> Result<(), RenderError>;
}
impl RenderModule { pub fn add_section_hook(&mut self, hook: Box<dyn SectionHook>) -> Result<HookId, RenderError>;
                    pub fn remove_section_hook(&mut self, hook: HookId) -> Result<(), RenderError>; }   // the contributions are rebuilt off the image

// helper draws (§3.18)
pub enum HelperKind { Lines, Boxes, Spheres, Arrows, Handles, Grid }
pub enum HelperDepth { Tested, OnTop }
pub struct HelperBatch { pub kind: HelperKind, pub depth: HelperDepth, pub instances: RangeId, pub count: u32, pub version: u64 }
impl RenderViews { pub fn set_helpers(&self, view: ViewOutputId, batches: &[HelperBatch]) -> Result<(), RenderError>; }

// the slot consumer of the module (frame.md and presentation.md F-R3), called from present's head before PlanImageTask
pub struct SceneIntake { /* per device: takes its channels and the placement lanes of the steps not yet applied by swap
                            (idempotent by step number), allocates slots by ranges, quarantine, MeshKey → MeshId, late placements
                            into the image block; raises the processor facts; lists the image's changes */ }
// the view's switch: the processor facts compared to the view's last image (§3.17); every view pass is optional and takes it
pub struct ViewFacts { /* view kind, extent, τ and previous τ, camera_version, late_version, settings_version, last shown scene_version */ }
// scene_upload: a splittable copy pass (one unit per block of slots) that writes the fixed records and the entity → slot table
// into the RangeBuffers' processor copies and sends their marked zones; no extra node in the image graph

// the measured policy of the renderer (per device; same shape as render_graph's MeasuredPolicy)
pub enum RasterPath { Instances, Indices, Mesh }
pub enum VisibilityStorage { TwoPlanes, Packed64 }
pub enum OcclusionShape { TwoPhase, Single }
pub enum TriangleCull { Off, On }   // off by default on tile-based cards (§3.13)
pub struct RenderPolicy { /* per device: raster path, triangle cull, visibility storage, occlusion shape; each a PolicyChoice and its date */ }

pub enum RenderError { /* each with its code, render.* */ }
```

`NameKey`, `define_handle!`, `ErrorCode` viennent de `core.md` ; `AssetRef`, `EntityRef`, `Component`,
`Reflect`, `AssetHandle` d'`ecs.md` ; `PassSetBuilder`, `RenderOutputId`, `ImageBlockId`,
`PolicyChoice`, `DeclaredTexture`, `DeclaredHistory` de `render-graph.md` ; `BindIndex`, `RangeId`, `Extent2d` de `gpu.md` ;
`PublishChannel`, `TransformRecord`, `DisplayInstant` de `frame.md` ; `LinearRgb` de `t3dd_math`.
Les structures partagées entre Rust et shaders (`MeshletHeader`, `DrawDelta`, `InstanceRecord`, les
constantes de vue, les arguments des passes) sont **écrites en Slang et générées** en Rust
(`shaders-et-pipelines.md` §3.7), leur empreinte vérifiée au chargement ; la forme de
`TransformRecord`, écrite en Rust dans `t3dd_frame`, a son miroir Slang ici, comparé par l'essai
`transform_record_layout_matches_its_shader_mirror`.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| extraction des changements de `RenderedMesh` | système du module, workers de la piste, par blocs | publication du pas (nœud 9) | `BlockOutput` de `frame.md`, échangé dans les deux canaux du module |
| `SceneIntake` | workers de frame, appelé par la tête de `present` (nœud exclusif) avant `PlanImageTask`, une fois par appareil et par pas | en tête de l'image | canaux et voies pris par échange ; seul écrivain de l'allocateur de places ; idempotent par le numéro de pas |
| `scene_upload` (écriture des fiches) | workers de frame, unités de la passe découpable, dans `RecordPassesTask` | seulement s'il y a des changements (passe sautée sinon) | chaque unité possède ses blocs de places |
| construction d'un maillage (`t3dd_geometry`) | tâche de fond (`Deferred`) | à son enregistrement | rend un `BuiltMesh` possédé |
| écriture d'un maillage dans la réserve de géométrie ; croissance de la scène, de la réserve des mobiles, des bits ; rangement des blocs ; lecture différée des compteurs et des listes de rangement | point de service du module | hors image | `gpu.md` (création hors image) ; lectures jamais attendues |
| construction de la contribution d'une sortie (section de la scène, sections des vues, crochets) | point de service | hors image, à l'ouverture d'une vue ou au changement d'un crochet ou d'un réglage de forme | `ContributionSink::deposit` de `render-graph.md` |
| interrupteurs des passes (§3.17) | `PlanImageTask` de `render-graph.md`, qui lit les faits du processeur | dans l'image | lectures de mots, aucune attente |
| lecture d'une désignation (`render.view.pick`) | point de service | des images plus tard | lecture différée de `gpu.md` §3.13, jamais attendue |
| enregistrement des passes | nœuds du graphe (`RecordPassesTask`) | dans l'image, seulement les passes changées | `render-graph.md` §3.5 |
| tout le reste (application des pas, interpolation à τ de chaque vue, élimination, tramage, pyramide, vitesse) | la carte | image N-1 du point de vue du processeur | coupures du graphe |

**Ce que fait encore le processeur, et pourquoi (EX-7)** : appliquer les changements de structure (une
place, deux écritures par changement : il possède l'allocateur de places et la quarantaine, qui
dépendent du compteur des images en vol) ; construire les maillages (hors image) ; ranger les blocs
(hors image, en retard, sans jamais attendre la carte) ; enregistrer les quelques commandes de chaque
vue (gardées) ; demander une image. **Il ne fait plus** : aucune visibilité, aucune pertinence, aucun
tri, aucune fusion de commandes, aucun choix de niveau de détail, aucun envoi d'arguments.

**Place dans le recouvrement des étages (D3).** Pendant que la piste calcule le pas N+1, le lot
d'image applique les changements de l'image N et enregistre ce qui a changé ; la carte exécute
l'image N-1. Le rendu n'ajoute **aucune** attente : il ne lit rien de la carte dans l'image (compteurs
et listes de rangement se lisent au point de service, des images plus tard).

**Points de synchronisation, et pourquoi.** `SceneIntake` tourne dans le nœud exclusif de tête parce que
l'allocateur de places et la quarantaine ont un seul écrivain ; il est court (une prise de place par
changement isolé, une par lot) et ne fait rien sans changement. Il précède les passes parce qu'elles
lisent la scène qu'il met à jour ; une seule image à la fois par appareil (`render-graph.md` §3.5) :
deux sorties d'un même appareil ne prennent jamais les changements en même temps, et la seconde trouve
la scène à jour (ses passes de scène sont sautées).

## 6. Mémoire

| Donnée | Où, forme | Vie | Coût |
|--------|-----------|-----|------|
| tableaux de la scène (dernier état publié 52 o, fiche fixe 32 o, bloc 4 o) | carte, structure de tableaux, en blocs de `render.scene.block_slots` places | de l'ajout au retrait ; les blocs vides sont rendus au point de service | **88 octets par instance**, quel que soit le nombre de vues |
| historiques de chaque vue (niveau retenu 1 o, bit d'instance, bits de paquets ; τ et matrices d'avant) | historiques à deux couches possédés par le graphe (`render-graph.md`, demande R-R1) | tant que la vue vit | deux couches de 1 o et 1 bit par instance ; bits de paquets sous `render.cull.meshlet_bits_budget_mib` ; les trous des couches reçoivent d'autres transitoires (`render-graph.md` §3.10) |
| table entité → place | carte, 4 o par entité de la capacité du monde ; copie processeur | celle du monde | 4 Mio par million d'entités |
| réserve des mobiles | carte, `render.movers.capacity` cases de K états de 56 o (52 d'état, 4 de pas) ; K = 3 : 168 o | grandit au point de service | 16,8 Mio pour 10⁵ mobiles à K = 3 |
| réserve grossière de chaque vue (§3.10) | transitoire de la vue | une image | le nombre exact de paquets du niveau le plus grossier de toutes les instances, 8 o chacun : de l'ordre de 8 à 16 Mio pour 10⁶ instances |
| bloc `late_placements` | anneau d'envoi, bloc de l'image | une image | 64 o par entité tardive |
| réserve de géométrie | trois `RangeBuffer` (en-têtes, sommets, triangles) | du premier au dernier propriétaire du maillage, plus les images en vol | en-tête 64 o par paquet ; sommets de 16 à 24 o ; triangles 3 o |
| listes de l'image (candidats, visibles par groupe, arguments) | transitoires du graphe, partagées avec les autres transitoires (`render-graph.md` §3.10) | une image | dimensionnées à la capacité, jamais par image |
| tampon de visibilité (deux plans), pyramide, vitesse | transitoires de la vue | une image | 8 o par pixel pour la visibilité ; la pyramide un tiers d'un plan de 4 o au niveau 0 |
| copies processeur des tampons (`RangeBuffer`) | processeur, `DirectBuffer` du socle | celle du tampon | la taille du tampon, une fois ; 72 o par plage pour l'envoi (`gpu.md` §3.8) |
| tampons d'échange des canaux du rendu et voies de placement prises | processeur, réserve de `FrameBuffer` ; les voies rendues après le compteur des images en vol | réemployés | aucune allocation une fois chauds |
| géométrie résidente des maillages à hiérarchie (blocs des groupes et racines) (amendement 3) | un tampon de la carte sous-alloué par l'allocateur à deux niveaux de `gpu.md` (16 sous-classes par octave, découpe exacte), **sans copie gardée sur le processeur** (demande (d)) | du bloc installé au bloc retiré | **au plus le budget du point 4.7** (règle par pixel), racines, tableaux et place perdue comprises : environ 528 Mio à 4 112 × 2 658 (tangentes comprises), 108 Mio à 1 920 × 1 080 ; le moteur étudié, au moins 576 Mio quel que soit l'écran |
| groupes, origines, forêt, table de résidence (amendement 3) | une quatrième plage de la réserve, toujours résidente | celle du maillage | environ 0,05 octet par triangle de la hiérarchie : **environ 10 Mio pour 10⁸ triangles de source** (M-10), dans le budget |
| conteneur sur disque (amendement 3) | disque, dossier de cache du projet | celle du cache | de 10,5 à 11 octets par triangle de source au format par défaut (de 9,4 à 10,0 sans tangentes) avant la couche générale, estimé sur une part supposée des écarts (point 4.8) : de l'ordre de 1 Gio pour 10⁸ ; le moteur étudié : 11,4, couche comprise |
| mémoire du processeur pour le flux (amendement 3) | sommaire du conteneur, blocs en vol | celle du maillage | environ 10⁵ groupes × 16 octets : **environ 2 Mio** pour 10⁸ triangles, plus le dictionnaire du maillage, les nœuds de l'allocateur (environ 48 octets, deux par plage : environ 3 Mio employés pour environ 32 000 blocs dans 528 Mio ; le tableau réservé à l'ouverture pour le plus grand nombre de blocs que le budget permet, de l'ordre de 12 Mio au défaut) et les blocs en vol du budget de temps ; **aucune copie de la réserve** (G-1 de la sixième conformité) |
| bits de chaque vue (amendement 3) | historiques de la vue, sous `render.cull.meshlet_bits_budget_mib` | ceux de la vue | pour 10⁸ triangles et une vue : environ 195 Kio de bits de paquets, environ 49 Kio de bits de groupe |
| files, listes de rejet, liste de la phase 2, demandes, régions grossières (amendement 3) | transitoires du graphe | une image | 8 octets par entrée ; pour 10⁸ triangles, files de l'ordre de 1 Mio et liste de la phase 2 de 16 Mio (point 4.5) ; demandes : 32 Kio au défaut |
| plan logiciel (et, au plan B, deux plans de 32 bits) (amendement 3) | transitoire de la vue | une image | 8 octets par pixel : 83 Mio à 4 112 × 2 658 ; carte des tuiles : 21 Kio |

**Ordre de grandeur, calculé** : 10⁶ instances immobiles de 10⁴ maillages, une vue : 88 Mio de
tableaux, 2,25 Mio d'historiques de vue (deux couches d'un octet et d'un bit par instance), plus les bits
de paquets (10⁶ instances de 16 paquets, deux couches : 4 Mio) et la réserve grossière (8 Mio) : de
l'ordre de **102 Mio**, plus 4 Mio de table entité → place par million d'entités ; la géométrie dépend
des maillages. Le moteur étudié compte, d'après la spec (§7), 704 octets par primitive
plus 48 à 64 par instance, et un tableau par vue de la taille de la scène réinitialisé à chaque image.

**Budget d'allocation par image : zéro** sur tout le chemin du rendu (extraction, `SceneIntake`,
`scene_upload`, passes), une fois les capacités chaudes ; prouvé par l'essai
`image_allocates_nothing_once_warm` (allocateur qui compte, `core.md`), y compris avec 10⁴ mouvements et
10³ ajouts par image dans la marge. La croissance a lieu au point de service, par blocs.

**Quand rien ne change** : aucune écriture, aucun envoi, aucune passe de la vue ; la mémoire ne bouge
pas.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun objet de rendu par instance, aucun représentant, aucun `Rc` ni `Arc` : des tableaux plats indexés par place, l'entité comme clé publique, des poignées générationnelles (`MeshId`, `ViewOutputId`) ; les composants sont des données de l'ECS | essai `stale_view_id_is_refused` ; revue : aucun `Rc`/`Arc` dans `t3dd_renderer` (contrôle de conformité) |
| D2 | oui | L'extraction tourne en parallèle par blocs ; les ajouts en masse se remplissent en parallèle (unités de `scene_upload`) ; l'enregistrement des passes est parallèle (`render-graph.md`) ; la construction des maillages est en tâches de fond ; aucun fil de rendu | `bench/rendu-1m-instances` (ajout de 10⁶ instances : temps et montée avec les workers) |
| D3 | oui | Pas N+1, image N, carte N-1 ; le rendu ne lit rien de la carte dans l'image ; occlusion sans retard **et** sans lecture ; compteurs et rangement lus des images plus tard, jamais attendus | essai `render_image_never_waits_on_the_gpu` (aucune attente de `gpu.md` sur le chemin de l'image) |
| D4 | oui | Zéro allocation par image (§6) ; croissance par blocs au point de service ; tampons du canal échangés, pas copiés | essai `image_allocates_nothing_once_warm` |
| D5 | oui | `RenderedMesh` réfléchi à la compilation (`t3dd_reflect`) ; les structures partagées avec les shaders générées d'une seule source Slang, empreinte vérifiée au chargement | `shared_structs_match_their_slang_source` (étape `shaders` de `tools/check.sh`) |
| D6 | oui | Quatre groupes de tramage et des passes de calcul fixes, demandés au chargement, avec leur variante à branchements et la matière neutre ; aucun pipeline par matière ni par objet dans la géométrie ; aucune création après le chargement | `render_creates_no_pipeline_after_load` (compteur C-3 de `gpu.md`, cause `on_demand` = 0) |
| D7 | oui | Aucun dessin par objet : au plus quatre dessins indirects par vue et par phase, remplis par la carte (un seul au premier lot) ; visibilité, niveau de détail, liste et arguments décidés par la carte | essai `draw_count_does_not_grow_with_the_scene` (10³ à 10⁶ instances, nombre de dessins identique) |
| D8 | oui | Toutes les passes déclarées au graphe de rendu (usages, étage du pipeline qui lit) ; aucune coupure écrite à la main ; transitoires partagées | `render-graph.md` (validation à la compilation, contrôle des accès de `gpu.md`) |
| D9 | non | Sans objet : aucun script ; la logique est en Rust | — |
| D10 | oui | Les shaders se rechargent à chaud par `shaders-et-pipelines.md` ; un maillage réenregistré remplace sa plage au point de service sans relancer ; un réglage de forme recompile la vue en fond | `mesh_reregistered_replaces_in_place` ; `bench/shader-rechargement` (de `shaders-et-pipelines.md`) |
| D11 | oui | Le rendu tourne dans le processus du jeu comme dans l'éditeur ; une vue montrée par l'éditeur venue du processus « Jouer » passe par une importation de surface partagée que l'éditeur perd sans tomber (`render-graph.md` §3.6) ; un crochet de section qui échoue retire sa section, jamais l'image | essai `failed_section_hook_keeps_the_view` |
| D12 | oui | Positions en deux flottants jusque dans les shaders, soustraction des parties hautes d'abord : rendu relatif à la caméra exact au millimètre loin de l'origine ; aucune origine déplacée | `relative_position_is_millimetric_at_1e7_m` ; mire d'image « loin de l'origine » au premier lot de mire (`mires.md`) |
| D13 | oui | Format de paquet en tableaux `Pod` : la cuisson de P4 écrira les mêmes octets, lus sans désérialisation et envoyés tels quels ; construction des maillages en fond | `built_mesh_bytes_are_upload_ready` (aucune transformation entre `BuiltMesh` et le tampon) |
| D14 | oui | Deux petites crates, aucun générique public, un trait objet pour les crochets | `cargo build -p t3dd_renderer` mesuré par C-1 |
| D15 | oui | La caméra est lue à l'adresse de son bloc, verrouillée au dernier instant par `present` ; les entités en présentation tardive se lisent dans le bloc `late_placements`, que le verrou peut réécrire (§3.4) ; aucune passe ne copie la caméra ; aucune attente de la carte ; aucun pic de frame à un événement global (un changement de réglage recompile en fond) | `bench/latence` (C-7) avec une vraie scène ; `camera_is_read_by_address_in_every_pass` (essai de déclaration) |
| D16 | oui | État de vue en historiques du graphe, passes facultatives éteintes par des faits du processeur, sortie de vue gardée (§3.17) : vue immobile, aucune passe soumise ; caméra seule : rien d'envoyé ; un mouvement : 64 octets ; aucune image demandée sans changement. Les envois par différences dès `rendu-L1` ; l'extinction des passes à `rendu-L2` (écart du §13.1 : le premier lot est gardé court) | `still_view_submits_none_of_its_passes` (compte les passes soumises de la vue : zéro) ; `two_outputs_at_different_instants_each_show_their_own` ; `bench/scene-immobile-gpu` (C-5) ; `one_moved_instance_among_100k_sends_one_record` |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `SCN-F1` culling processeur linéaire par vue | aucune élimination sur le processeur ; sur la carte, blocs puis instances puis paquets (§3.10) | `bench/rendu-1m-instances` : temps processeur constant de 10³ à 10⁶ |
| `SCN-F2` pertinence recalculée par appel virtuel | aucune pertinence : une instance a ses calques et ses drapeaux dans sa fiche fixe, lus par la carte | `bench/rendu-1m-instances` : temps processeur constant de 10³ à 10⁶ instances (aucun calcul par objet ne peut s'y cacher) |
| `SCN-F3` un dessin indirect par commande fusionnée | quatre groupes, quatre dessins par phase (§3.13) | `draw_count_does_not_grow_with_the_scene` |
| `SCN-F4` double culling, deux modèles de visibilité | un seul modèle, sur la carte, pour toutes les instances et toutes les vues | revue ; essai `every_instance_goes_through_the_same_cull` |
| `SCN-F5` occlusion par requêtes et retours processeur | deux phases, pyramide de l'image courante, aucune lecture (§3.10) | `occlusion_never_loses_a_visible_meshlet` |
| `SCN-F6` mise à jour séquentielle sur le fil de rendu | aucun fil de rendu ; deux écritures par changement dans un nœud court, remplissage parallèle pour les lots | `bench/rendu-1m-instances` (ajouts en masse) |
| `SCN-F7` mise à jour au grain de la primitive entière | grain de l'enregistrement : 64 o par mouvement, 32 o par changement | `one_moved_instance_among_100k_sends_one_record` |
| `SCN-F8` représentations dupliquées | une seule représentation côté rendu (les tableaux de la carte), avec une copie processeur des seules fiches fixes pour l'envoi ; aucun octree | revue (§6) : la mémoire relevée par `render.scene.get` égale la somme des tableaux du §6, essai `scene_memory_is_its_arrays` |
| `SCN-F9` invalidations globales larges | un réglage de forme recompile la contribution d'une vue en fond (`render-graph.md` §3.7) ; la scène n'est jamais renvoyée ; une échelle de distance de vue est une constante de vue, pas une donnée par instance | `distance_scale_change_sends_no_instance` |
| `SCN-F10` niveau de détail sans marge | marge de montée et de descente (§3.12) | `lod_is_stable_under_camera_oscillation` ; mire `object-detail` |
| `SCN-F11` allocations par image de la préparation de passe | aucune préparation de passe par image ; zéro allocation | `image_allocates_nothing_once_warm` |
| `SHG-F3` rien n'est conservé d'une image à l'autre pour les lumières | côté géométrie : la scène est persistante, l'état de vue est gardé en historiques, rien n'est retrié ni renvoyé sans changement (§3.5, §3.17) ; côté lumières : `eclairage.md` | `still_view_submits_none_of_its_passes` ; `eclairage.md` |
| `SCN-F12` table globale de pipelines à verrou | pipelines demandés au chargement par `shaders-et-pipelines.md`, posés par identifiant ; aucune recherche à l'image | `render_creates_no_pipeline_after_load` |
| `SHG-F5` shading classique piloté par le processeur, prépasse complète | la géométrie est tramée une fois (visibilité), la matière une fois par pixel (`eclairage.md`) | `bench/cmp-*` (temps de la carte de la géométrie, des deux côtés) |
| `SHG-F14` G-buffer qui dépend de la configuration | le tampon de visibilité a un contrat unique (§3.14) | `visibility_contract_is_one` (lecture identique des deux formes de stockage) |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table du §3.22.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-RND-1 pilotage par la carte, deux passes, scène persistante, vue commune, sans lecture en retard | MUST | oui | §3.5, §3.8, §3.10, §3.13 | à mesurer ici (`bench/rendu-1m-instances`, `bench/rendu-occlusion`) |
| T-RND-2 paquets, shaders de maillage mesurés contre le calcul et l'indirect | MUST | oui | §3.7, §3.13 : trois chemins, table mesurée | `instances`, `indices`, `mesh` direct : à mesurer ici ; `mesh` indirect : bloqué ici (Apple8) |
| T-RND-6 géométrie virtualisée (hiérarchie de clusters, LOD continu, tramage logiciel des micro-triangles en calcul, atomiques 64 bits) | SHOULD (P10) | oui, avancée pour sa part (DEC-319) | amendement 3 | à mesurer ici (`bench/rendu-dense`, `bench-cmp-massive`) |
| T-IO-6 conteneur à blocs, un codec par bloc ; T-IO-9 résidence unique à budget en millisecondes | MUST (P4) | appliquées pour la géométrie dense dès P3, avec l'écart d'un bloc par groupe (amendement 3, point 4.8) | amendement 3, point 4.8 | à mesurer ici (`bench/geometrie-compacte`, `bench/rendu-dense`) |
| T-RND-3 tampon de visibilité classé par matière, plan B en deux écritures | MUST | oui, avec un écart de forme de stockage (§13.1) | §3.14 : contrat 64 bits, stockage en deux plans en P3, forme empaquetée écrite et mesurée | à mesurer ici (B3) |
| T-RND-4 éclairage par grappes, grille unique | MUST | non ici | `eclairage.md` ; ce design lui donne les sections et la visibilité | — |
| T-RND-5 agrandissement temporel | MUST | non ici | `upscaling.md` ; ce design lui donne la vitesse et les masques | — |
| T-CPU-2 SIMD sur les boucles chaudes | MUST | oui | les boucles processeur restantes : écriture des fiches en masse (`scene_upload`), construction des paquets et quantification (`t3dd_geometry`), rangement de Morton ; par `t3dd_math` (`wide`, repli scalaire) | mesuré ici (`bench/geometrie-paquets`, `bench/rendu-1m-instances` ajouts) |
| T-RND-10 taux d'ombrage variable | SHOULD | pour sa part | fovéation fixe du tramage de la visibilité des vues `Eye` par la capacité `variable_rate` (§3.8) ; l'ombrage des matières se fait en calcul, que le taux matériel ne cadence pas : un taux d'ombrage **en calcul** (la voie d'id Software, 1 à 2 ms) est demandé à `eclairage.md` (§13.6) | conçu sans être mesuré |
| T-EDI-7 sélection par l'identifiant au pixel et par rectangle sur la carte | MUST (P3b, P2) | oui, pour sa part | `render.view.pick` et `render.view.pick_rect` (§3.20) : lecture différée, jamais attendue, aucun rayon sur la scène ; les manipulateurs sont à l'éditeur | à mesurer ici (`bench/editeur-vue-3d`) |
| T-RND-11 génération d'images | SHOULD | non ici | `presentation.md` et `upscaling.md` ; ce design fournit la vitesse | — |
| T-BUILD-3 PGO à partir des scènes de banc | SHOULD | oui, au rapport de P3 | les bancs `rendu-1m-instances` et `cmp-*` servent de profils | à mesurer |
| T-GPU-8 tuiles d'Apple | MUST (tuiles) | pour sa part | le tramage de la visibilité garde l'élimination des surfaces cachées (aucun effet de bord dans le fragment opaque) ; la forme de l'occlusion par carte (`two_phase` ou `single`) mesurée parce que la coupure coûte sur tuiles ; la fusion des passes est à `render-graph.md` | à mesurer ici (`bench/rendu-occlusion`) |
| T-GPU-10 graphe compilé, gardé | MUST | oui | toutes les passes au graphe, empreintes, sorties gardées | `render-graph.md` |
| T-GPU-11 pilotage niveau 1 partout | MUST | oui | les quatre dessins par phase | à mesurer ici (B-GPU-6) |
| T-GPU-12 niveaux 2 et 3 | SHOULD | non requis | le nombre de dessins est fixe et petit : changer de pipeline sur la carte n'apporterait rien au tramage de la visibilité ; le chemin `tile_gbuffer` éventuel de `eclairage.md` pourra s'en servir | — |
| T-RND-15 matières physiquement fondées | SHOULD | non ici | `eclairage.md` | — |
| T-RND-21 identifiant de matière sur 32 bits | MUST | pour sa part | la fiche fixe porte un jeu de matières de 32 bits ; l'emplacement de matière de la partie est dans l'en-tête de paquet | — |
| T-RND-27 décalques à grappes | SHOULD | non ici | `eclairage.md` (dans la passe de matière du tampon de visibilité) | — |
| T-RND-28 table « capacité, chemin, repli » | MUST | oui | §3.22, `RenderPolicy` | — |
| T-RND-29 compteur de version des ombres et interface de visibilité réservés | MUST | oui (réserve) | `SceneChangeLog` et vues `Shadow` (§3.21) | conçu ; utilisé en P3c |
| T-RND-43 vitesse universelle et masques | MUST | oui | §3.15 | à mesurer ici (bande passante) |
| T-RND-50 scène immobile à coût quasi nul | MUST | pour sa part | §3.17 ; la gigue figée par `upscaling.md` rend la vue immobile | à mesurer ici (`bench/scene-immobile-gpu`) |
| T-ANI-11 un seul chemin de skinning, vecteurs par os | MUST | réserve | §3.21 : plage de sommets déformés, borne de déplacement, position d'avant pour la vitesse | P6b |
| T-FILM-9 passes de composition depuis le tampon de visibilité | MUST | oui | module `render_ids` (§3.19) | à mesurer ici (`bench/film-passes`, 4K) |
| T-FILM-12 caméra physique | SHOULD | pour sa part | projection `Physical` (§3.8) ; l'optique (flou, distorsion) à l'image finale de P6e | conçu |
| T-XR-3 stéréo multivue | MUST | oui | module `render_xr`, union des troncs, un tour (§3.8) | conçu sans être mesuré (aucun casque ici) |
| T-XR-4 fovéation par le matériel | SHOULD | oui, fixe | §3.8 ; regard : après le conseil (T-NON-21) | conçu sans être mesuré |
| T-PV-1 projection hors axe, plusieurs vues | MUST | oui | vues `Wall` (§3.8, §3.19) | conçu ; `bench/pv-frustum` au chantier P9c |
| T-UI-5 interface après l'agrandissement | MUST | pour sa part | l'interface lit l'image de la vue, ne passe pas par le renderer ; les aides sont après l'agrandissement (§3.18) | — |
| T-AUD-8 scène de rayons partagée | MUST | réserve | même format de paquet et mêmes instances (§3.21) | P6b |
| T-MON-2 matrices en double, rendu relatif à la caméra | MUST | oui | §3.6 | mesuré ici (essai au millimètre) ; mire « loin de l'origine » |
| T-EFX-5, T-EFX-9, T-EFX-16 effets | MUST | non ici | effets et décalques : leurs designs ; les sections réservées les accueilleront | — |
| T-LAT-12 sortie linéaire et flottante jusqu'à la passe de sortie, tonalité adaptée au pic réel | SHOULD | pour sa part | la couleur d'une vue est linéaire, en demi-flottants, jusqu'à la passe finale de `present` ; la tonalité et la fonction de transfert sont dans cette seule passe (§3.20, P-R3) | mesurable : EDR de l'écran de la machine de mesure |
| T-WEB-14 peu de commandes d'API à l'export | SHOULD | oui | quatre dessins par phase et par vue, même au chemin 2 (export) | `prep-web-dispatch` (P8b) |
| T-NON-2, T-NON-5 | interdits | respectés | aucun tirage de lumière ici ; aucun rejet d'historique ici | — |
| T-NON-8 graphes de travail comme cœur | interdit | respecté | rien n'en dépend | — |
| T-NON-21 fovéation par le regard | interdit avant le conseil | respecté | fovéation fixe seulement | — |
| T-NON-41 identité à l'octet entre familles de cartes | interdit | respecté | déterminisme promis sur un même appareil seulement (§3.19) | — |

Les techniques MUST du chantier non appliquées ici (T-RND-4, T-RND-5) le sont par `eclairage.md` et
`upscaling.md`, désignés par le brief ; ce n'est pas un écart de ce design.

### État de l'art

Recherche faite le 2026-12-11 (DEC-313), sur les deux dernières années d'abord, **revérifiée le
2026-12-13** pour la reprise de DEC-316 (cinq lignes ajoutées en fin de table : la version 5.8 du moteur
étudié, Bevy 0.19, RE Engine, le dessin indirect de Metal 4, la forme commune des arguments de dessin), puis
la tonalité de la passe finale (une ligne, après la conformité du même jour).
Chaque source ne dit que ce qui est rapporté ; ce qui n'a pu être lu est au §13.3.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Rendu piloté par la carte, en production, avec données retenues, dessin multiple indirect à compte, liaison sans emplacement, transformation et élimination sur la carte | Bevy 0.16, avril 2025, https://bevy.org/news/bevy-0-16/ : « environ trois fois mieux que Bevy 0.15 » sur une scène lourde (10,16 ms contre 33,55 ms, RTX 4090 portable, Vulkan) ; **sur Metal : transformation seule, ni dessin multiple ni élimination sur la carte** | C-10 : le processeur sort de la boucle ; montre aussi qu'un moteur Rust récent laisse Metal de côté | oui, et sur Metal aussi (niveau 1 de `gpu.md` : tampon indirect encodé par la carte) | `bench/rendu-1m-instances` sur Metal |
| Occlusion en deux phases dans un moteur ouvert | Bevy 0.16 (même page) : expérimentale, à cause de « known precision issues » qui peuvent marquer à tort des objets cachés (la page n'en dit pas la cause), « pas plus rapide sur toutes les scènes » | C-11 (aucune apparition tardive) ; C-10 selon la scène | oui, sous la forme des bits de l'image d'avant et de la pyramide de l'image courante (§3.10), réglable par vue | `occlusion_never_loses_a_visible_meshlet` ; `bench/rendu-occlusion` |
| Élimination hiérarchique qui rend le coût presque indépendant de la géométrie | Bevy 0.17, 2025, https://bevy.org/news/bevy-0-17/ : élimination par hiérarchie de boîtes ; 130 000 dragons (plus de 115 milliards de triangles) en environ 3,5 ms sur « la 4070 » (ni système ni interface donnés) ; un peu plus d'un million d'instances en environ 4,5 ms ; « environ 30 % de temps de carte en plus pour une scène près de huit fois plus complexe » | C-10 sur les grandes scènes (EX-6) | oui, pour sa forme : blocs d'instances parcourus par niveaux (§3.10) ; la hiérarchie de paquets continue est à P10 | `bench/rendu-1m-instances` (10³ à 10⁶) |
| Grappes de géométrie à identifiant persistant de 32 bits, seaux par état de pipeline à indice persistant par passe, visibilité de l'image d'avant de chaque grappe, dessins « visibles » puis « précédemment éliminés » ; paquets ajoutés ensuite pour les shaders de maillage (un groupe de 256 fils par grappe, un fil par paquet, sortie de 64 bits par paquet, nombres de paquets visibles relus de façon asynchrone) ; niveaux discrets choisis exprès pour que rayons et tramage voient la même géométrie | Remedy, *Alan Wake 2*, REAC 2024, https://enginearchitecture.org/downloads/REAC_2024_Remedy.pdf : 225 000 grappes de géométrie (tranches de maillage à un état de rendu) dans un lieu du jeu, 197 000 dans l'ensemble opaque | C-10 : peu de dessins, élimination fine | oui : groupes de tramage à clé stable (§3.13), bits de l'image d'avant (§3.10), niveaux discrets en P3 ; **non** pour la relecture des nombres (capacités au point de service, réserve grossière, §3.10) | `draw_count_does_not_grow_with_the_scene` |
| Tri par comptage dont la clé est le pipeline ; le schéma en deux temps **décrit puis abandonné** sur casques au profit de boîtes votées contre une profondeur de basse résolution, parce que l'aller-retour de profondeur entre deux phases coûte « plus de 0,5 ms » sur une carte à tuiles ; l'élimination par triangle « contre-productive » (elle refait le classement du matériel) ; le tampon de visibilité « peu pratique » sur Adreno 600 | Vulkanised 2026 (février), *GPU-Driven Rendering in the Quest 2 and 3*, https://vulkan.org/user/pages/09.events/vulkanised-2026/1415-Lucas-Silva-DevshGraphicsProgramming.pptx.pdf | C-10 : arguments faits par la carte ; et trois réserves sur tuiles | oui pour le tri par comptage ; **les réserves deviennent des lignes de la table mesurée** (`occlusion_shape`, `triangle_cull` éteint par défaut sur tuiles, `visibility_storage`) | `bench/rendu-occlusion`, `bench/rendu-chemins` |
| Le forward bat le tampon de visibilité sur une puce d'Apple à forte densité (200 000 instances : 5,44 ms contre 7,80 ms), parce que l'élimination des surfaces cachées du matériel rend le forward presque plat, et parce que la résolution du tampon lit les instances sans cohérence ; le classement des pixels par instance est proposé pour corriger | blog d'un moteur pour navigateur (WebGPU), 6 mai 2026, https://app.cinevva.com/blog/2026-05-06-open-world-browser-part-21-visibility-buffer — **source informelle, non relue par des pairs, sur WebGPU** | C-10 sur Apple : le chemin « G-buffer en tuile » de l'étude des matières peut gagner | **un indice, pas une preuve** : il appuie le banc B2 (`eclairage.md`) et la règle « aucun effet de bord dans le fragment opaque » (§3.14) ; les lectures de la reconstruction se rangent par paquet visible, donc déjà groupées par instance | B2 de l'étude des matières ; `bench/rendu-chemins` |
| Shaders de maillage à lancement indirect sous Metal | Apple : `drawMeshThreadgroups(indirectBuffer:…)` existe sur l'encodeur de rendu de Metal 3 depuis macOS 13 et iOS 16, et sur celui de Metal 4 depuis macOS 26 (https://developer.apple.com/documentation/metal/mtl4rendercommandencoder/drawmeshthreadgroups(indirectbuffer:threadsperobjectthreadgroup:threadspermeshthreadgroup:)) ; la fiche des capacités de Metal (23 octobre 2026, https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf) réserve le dessin de maillage indirect à **Apple9** (`gpu.md` §3.2 P-3) : la porte est la famille, pas le système | C-10 sur M3 et plus | oui, chemin `mesh` indirect écrit, bloqué sur Apple8 | `bench/rendu-chemins` sur une machine Apple9 |
| Graphes de travail avec nœuds de maillage | Microsoft, juillet 2024, https://devblogs.microsoft.com/directx/d3d12-mesh-nodes-in-work-graphs/ ; AMD, https://gpuopen.com/learn/work_graphs_mesh_nodes/work_graphs_mesh_nodes-intro/ (élimination et classement en nœuds de calcul qui nourrissent le tramage) ; NVIDIA, étude de cas, https://developer.nvidia.com/blog/work-graphs-in-direct3d-12-a-case-study-of-deferred-shading : « le gain doit dépasser le coût de l'exécution du graphe » | C-10 possible sur Direct3D 12 | **non comme cœur** (T-NON-8, absent de Metal) ; le module éteint de `gpu.md` pourra porter un chemin, mesuré | — |
| Géométrie virtualisée d'Ubisoft, livrée | Ubisoft, « Micropolygon Rendering in Anvil », **GDC 2026** (12 mars), dans *Assassin's Creed Shadows* : tramage, extensions des matières différées, chargement piloté par la carte ; sans support public lu (https://80.lv/articles/ubisoft-shows-off-micropolygon-rendering-in-anvil-engine) | C-10 et C-11 sur la géométrie massive | plus tard (P10) ; confirme le format de paquet unique dès P3 | — |
| Feuillage en voxels de la taille du pixel, assemblages instanciés, skinning de la géométrie virtualisée | Epic, notes de version 5.7, novembre 2025, https://dev.epicgames.com/documentation/unreal-engine/unreal-engine-5-7-release-notes | ce que CMP-2 trouvera en face en P3 | non en P3 : P6c et P10 ; le risque est au §13.2 | `cmp-geometrie-massive` |
| Compression de paquets, quantification « alignée et sans fissure » dans la plage locale du paquet ; compression des indices de 16 pour 1 ; 15,5 millions de triangles décodés et tramés en 0,59 ms sur une Radeon RX 7900 XTX | Kuth et al., *Towards Practical Meshlet Compression*, 2024, https://arxiv.org/abs/2404.06359 | mémoire et bande passante (C-10) | **oui pour la règle sans fissure** (grille du maillage, §3.7) ; la compression elle-même se tranche après `bench/geometrie-paquets` (DEC-146 point 3) | `bench/geometrie-paquets` |
| meshoptimizer 1.0 : découpeurs « plus rapides », découpage spatial de « meilleure qualité pour les paquets bornés par les sommets », `partitionClusters` meilleur pour les paquets disjoints, `clusterlod` (hiérarchie de paquets pour un niveau de détail continu), licence MIT | https://meshoptimizer.org/v1 (lue le 2026-12-11) ; construction de 1,64 milliard de triangles en 2 min 35 s à 3 min 20 s sur 16 cœurs, https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/ | qualité des paquets (C-10) ; préparation de P10 | **étalon** de notre découpeur et de notre constructeur de hiérarchie (DEC-146), jamais une dépendance du moteur | `bench/geometrie-paquets` |
| Réduction en pyramide en un seul lancement, une synchronisation entre groupes | AMD, *Single Pass Downsampler*, https://gpuopen.com/manuals/fidelityfx_sdk/techniques/single-pass-downsampler/ (jusqu'à 12 niveaux, source de 4 096 × 4 096 au plus, minimum, maximum ou moyenne) | C-10 : un lancement au lieu d'un par niveau | oui pour la forme, écrite par nous en Slang, sans borne de taille (§3.11) | `bench/rendu-occlusion` (temps de la pyramide) |
| Profondeur inversée en flottant, plan lointain infini | NVIDIA, *Depth Precision Visualized*, https://developer.nvidia.com/content/depth-precision-visualized | C-11 : pas de scintillement de profondeur au loin | oui (§3.8) | mire `fine-detail-flicker` |
| Pilote de rendu résident sur la carte d'un moteur commercial | Unity 6, *GPU Resident Drawer*, https://docs.unity.com/en-us/engine/current/manual/analysis/graphics-performance-profiling/in-urp/reduce-draw-calls-urp/reduce-rendering-work-on-cpu/gpu-resident-drawer-performance : « améliore le processeur, augmente un peu la charge de la carte » ; regrouper des objets en un dessin instancié « peut augmenter le recouvrement, surtout sur les cartes sans tuiles » | le coût de la carte se surveille | oui : le tampon de visibilité supprime ce recouvrement de shading (un pixel, une matière) | `bench/cmp-objets-dynamiques` (temps de la carte) |
| Hiérarchie continue de paquets et tramage logiciel des micro-triangles : le tramage logiciel « 3 fois plus rapide que le matériel en moyenne » ; parcours à fils persistants, 10 à 60 % d'économie ; l'ensemble visible de l'image d'avant non suivi quand le niveau change par paquet | Karis, SIGGRAPH 2021, https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf (matériel non donné) | le plus fort gain connu sur la géométrie massive (CMP-2) | **avancé (amendement 3)** ; d'abord : plus tard (P10), avec trois préparations en P3 : banc `prep-tramage-micro`, constructeur hors ligne (`geometrie-hierarchie`), fiche de CMP-2 en deux scènes (§13.2) ; le piège de la phase 1 écrit au §3.10 | `bench/prep-tramage-micro`, `bench/cmp-geometrie-massive` |
| Hiérarchie de paquets sur GPU mobile à tuiles, sans shader de maillage ni atomique 64 bits, tampon de visibilité de 32 bits écrit par le shader de sommets ; tramage logiciel écarté exprès | Tencent, NanoMesh, SIGGRAPH 2024, https://advances.realtimerendering.com/s2024/content/Cao-NanoMesh/AdavanceRealtimeRendering_NanoMesh0810.pdf : élimination des instances 0,11 ms, des paquets 0,07 ms, tramage 0,72 ms sur un « téléphone haut de gamme » | la hiérarchie ne dépend pas d'une capacité qu'Apple8 n'a qu'à moitié | appuie le chemin `instances` et les deux plans (§3.14) ; la hiérarchie reste à P10 | — |
| Ordre des dessins pour l'élimination des surfaces cachées sur tuiles : opaques, puis ceux qui rejettent des pixels, puis translucides | Apple, WWDC20, session 10602, https://developer.apple.com/videos/play/wwdc2020/10602/ ; Qualcomm, https://docs.qualcomm.com/doc/80-78185-2/topic/mobile_best_practices.html | C-10 sur cartes à tuiles (aucun chiffre publié) | oui, dans le tri par comptage (§3.13) | `bench/rendu-chemins` (scène découpée) |
| Tampon de visibilité recommandé par le fabricant de la machine de mesure (première passe légère : identifiants de primitive) | Apple, présentation technique 111431 (M5), https://developer.apple.com/videos/play/tech-talks/111431/ | C-10 sur Apple | oui, les deux plans (§3.14) | `bench/rendu-chemins` |
| Taux d'ombrage variable en calcul avec un tampon de visibilité (le taux matériel ne cadence plus un ombrage fait en calcul) : 1 à 2 ms gagnées par image | Microsoft, avril 2026, *Variable Rate Compute Shaders* de *DOOM: The Dark Ages*, https://developer.microsoft.com/en-us/games/articles/2026/04/variable-rate-compute-shaders-doom-the-dark-ages/ (Xbox Series S) | C-10, et la fovéation des yeux (T-XR-4) | **demandé à `eclairage.md`** : l'ombrage des matières est chez lui ; la fovéation fixe de ce design ne vaut que pour le tramage de la visibilité | mire à nommer par `eclairage.md` |
| La géométrie virtualisée du moteur étudié sur GPU Mali à tuiles, tramage hybride : arbres de 634 000 triangles par maillage, 199,36 ms sans contre 26,16 ms avec | Arm, mars 2026, https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/mali-and-unreal-engine-s-nanite-enabling-the-future-of-mobile-graphics | ce que CMP-2 trouvera en face | appuie la fiche de CMP-2 en deux scènes (§13.2) | `bench/cmp-geometrie-massive` |
| Activision et Frostbite, 2024 à 2026 | rien trouvé sur le rendu piloté par la carte : la publication d'Activision la plus proche est de 2021 (*Geometry Rendering Pipeline Architecture*, https://research.activision.com/publications/2021/09/geometry-rendering-pipeline-architecture) ; Frostbite : aucune présentation de cette période trouvée sur le sujet | — | — | §13.3 |
| Ce qu'apporte la version 5.8 du moteur étudié (juin 2026) au rendu des objets : une **élimination hiérarchique des instances sur le processeur** pour les instances classiques (éteinte par défaut), des **ressources réservées** pour sa scène de la carte « pour réduire les à-coups au redimensionnement et le pic de mémoire » (plus de double copie), une scène de la carte **réenvoyée en entier** quand l'échelle des distances de vue change, le tri de l'avant vers l'arrière hors de son rendu mobile ; rien sur Metal | Epic, annonce du 2026-06, https://www.unrealengine.com/news/unreal-engine-5-8-is-now-available ; relevé des performances de la version, https://tomlooman.com/unreal-engine-5-8-performance-highlights/ (lu le 2026-12-13) | la barre de CMP-1 bouge peu : son élimination reste sur le processeur pour ces objets | **dépassé** : aucune élimination sur le processeur (§3.10) ; la croissance par blocs sans copie (§3.5) fait déjà ce que ses ressources réservées visent ; un changement de réglage de distance ne réenvoie rien (la distance est lue par la carte, §3.10) | `bench/cmp-objets-dynamiques` (profileur des deux côtés) |
| Bevy 0.19 (19 juin 2026) : la préparation des lots passe sur la carte (« bin unpacking », « presque 1,5 ms » de moins sur un million de cubes ; `many_cubes` de 49,47 à 18,77 ms) ; le choix des distances de vue sur la carte ; sur Metal, la liaison sans emplacement des seules textures (pas des tableaux de tampons), « environ +15 % » sur Bistro Exterior **sur un M2 Max**, la machine de mesure | https://bevy.org/news/bevy-0-19/ (lu le 2026-12-13) | C-10 : confirme qu'un moteur Rust gagne en sortant le processeur de la boucle, **et que Metal limite les tableaux de tampons liés** | oui : le renderer ne lie aucun tableau de tampons par matière ; il lit des tableaux par adresse (§3.5) et ses textures par la table de liaison de `gpu.md` | `bench/rendu-1m-instances` sur Metal |
| Paquets en production sur console, deux phases (élimination des instances puis des paquets, tramage logiciel et matériel, pyramide, puis seconde phase), tampon de visibilité, bits de visibilité par maillage (256 bits) et par paquet ; « instance » de 80 octets ; sur PlayStation 5, *Dragon's Dogma 2* : de 19 510 à 8 172 commandes, processeur du rendu de 5,50 à 3,89 ms, carte de 27,05 à 19,90 ms, mémoire vidéo de 6,82 à 5,96 Gio ; *Monster Hunter Wilds* : carte de 34,21 à 27,61 ms ; répartir le travail d'une instance sur plusieurs vagues : élimination des paquets de 0,54 à 0,05 ms | Capcom, RE Engine, *Meshlet Rendering Pipeline*, REAC 2025, https://enginearchitecture.org/downloads/REAC_2025_Capcom.pdf (texte des diapositives extrait le 2026-12-13) | C-10 : un moteur livré gagne de 20 à 26 % de carte et moins de commandes par la même forme que ce design | oui, il confirme la forme (deux phases, bits par paquet, tampon de visibilité, §3.10, §3.14) ; la répartition du travail de leurs paquets confirme la nôtre : un fil par paquet candidat, par somme préfixe et recherche dichotomique (§3.10, lot `rendu-L2`) ; le premier lot prend leur première forme, un groupe par instance visible, qu'ils mesurent plus lente (§3.10, « Au premier lot ») ; nos fiches restent plus petites (64 octets de mouvement, 32 de fiche fixe, §3.5) | `bench/rendu-1m-instances`, `bench/cmp-geometrie-massive` |
| Le dessin indirect de Metal 4 lit ses arguments **à une adresse de la carte** (`drawPrimitives(primitiveType:indirectBuffer:)`, adresse alignée sur 4 octets, tampon marqué résident par un ensemble de résidence), « pour un travail piloté par la carte, où un calcul décide des arguments » ; la même forme existe pour le dessin indexé | Apple, https://developer.apple.com/documentation/metal/mtl4rendercommandencoder/drawprimitives(primitivetype:indirectbuffer:) et https://developer.apple.com/documentation/metal/mtl4rendercommandencoder/drawindexedprimitives(primitivetype:indextype:indexbuffer:indexbufferlength:indirectbuffer:) (lues le 2026-12-13) | le premier lot dessine sans aucun aller-retour : la passe d'élimination écrit le nombre d'instances, le dessin le lit | oui (premier lot : un dessin indirect simple, §14) | essai `render_image_never_waits_on_the_gpu` |
| Les arguments d'un dessin indirect non indexé ont **la même forme dans les trois API** (quatre entiers de 32 bits : sommets, instances, premier sommet, première instance) : `MTLDrawPrimitivesIndirectArguments`, `VkDrawIndirectCommand`, `D3D12_DRAW_ARGUMENTS` | Apple, https://developer.apple.com/documentation/metal/mtldrawprimitivesindirectarguments ; Khronos, https://registry.khronos.org/vulkan/specs/latest/man/html/VkDrawIndirectCommand.html ; Microsoft, https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ns-d3d12-d3d12_draw_arguments | le premier lot n'attend pas le noyau commun d'encodage (`noyaux-L1`) : la passe d'élimination écrit directement l'enregistrement, juste sous les trois API | oui (premier lot, un seul groupe) ; le tri par groupes et le dessin multiple à compte passent par le noyau commun au lot `rendu-L2` | essai `first_image_matches_the_reference_rasterizer` |
| Tonalité pour montrer des assets physiquement décrits : la tonalité « neutre » de Khronos (*PBR Neutral*, 2024) rend les couleurs de base à l'identique jusqu'à un seuil puis comprime les hautes lumières en désaturant ; trois constantes publiées (F90 = 0,04 ; Ks = 0,8 − F90 ; Kd = 0,15) ; les tonalités « film » (AgX, ACES) rendent mieux les scènes très contrastées mais déplacent les couleurs ; ACES 2.0 : transformations de sortie publiées (aperçu dans OpenColorIO 2.4, septembre 2024), aucune adoption confirmée dans un moteur temps réel ; un moteur en cours d'intégration signale que les sorties HDR d'ACES 2.0 posent le gris moyen à environ 14,5 cd/m² et demandent un facteur d'accord avec le SDR ; le moteur étudié applique à sa sortie HDR la transformation de visualisation d'ACES | **sources premières de Khronos** : la spécification et le code d'exemple, https://github.com/KhronosGroup/ToneMapping/tree/main/PBR_Neutral (constantes lues le 2026-12-14) ; le communiqué de Khronos, https://www.khronos.org/news/cn/khronos-pbr-3d (adoption « au lancement » par Filament, Babylon.js, `<model-viewer>` et three.js : **seule source lue pour Filament et Babylon.js**) ; **par moteur** : three.js, son forum, https://discourse.threejs.org/t/tone-mapping-overview/75204 ; `<model-viewer>`, https://modelviewer.dev/examples/tone-mapping ; Blender, https://projects.blender.org/blender/blender/pulls/118936 ; **les autres** : OpenColorIO 2.4, https://opencolorio.readthedocs.io/en/latest/releases/ocio_2_4.html ; ACES Central, https://community.acescentral.com/t/aces-2-in-game-engines-variable-reference-max-luminance/5734 ; Epic, https://dev.epicgames.com/documentation/unreal-engine/high-dynamic-range-display-output-in-unreal-engine (lues les 2026-12-13 et 14) | C-11 : les couleurs d'un asset restent celles de l'asset dans l'éditeur et dans la première image ; aucune coupure des hautes lumières | **oui, par défaut** de la passe finale (P-R3, §3.20), base neutre de la table 3D de T-RND-47 ; les tonalités « film » viennent avec `image-finale.md` (P3c), mesurées pour C-11 ; le prolongement en EDR est nôtre, dit comme tel | `bench/hdr-sortie` (B7 de T-LAT-12) pour le coût ; mire de calibration de T-LAT-12 (`image-finale.md`) ; captures côte à côte de P3 |
| un graphe de morceaux de surface précalculés, stockés hors de la mémoire centrale, choisis à l'exécution | Cignoni et al., *Batched Multi Triangulation*, IEEE Visualization 2005, https://vcg.isti.cnr.it/Publications/2005/CGGMPS05 | voir l'amendement 3, point 11 bis | oui (amendement 3) : l'origine publique du graphe à bords communs et de sa résidence par morceaux | amendement 3, point 12 |
| bords verrouillés ; dessin logiciel « 3x faster than hardware on average » ; fils persistants « 25% faster on average » ; tangentes non gardées ; 433 × 10⁶ triangles de source, 882 × 10⁶ dans la hiérarchie, 7,67 Go au format de mémoire, 11,4 octets par triangle de source sur disque | Karis, Stubbe, Wihlidal, SIGGRAPH 2021, https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf (relu le 2026-12-14) | voir l'amendement 3, point 11 bis | oui (amendement 3) : les principes publiés ; ses chiffres comme planchers | amendement 3, point 12 |
| pages de flux de 128 Kio, réservoir de 512 par défaut, pages racines (2 048 de 32 Kio d'abord), 128 installations par image, parcours testé contre la pyramide et seconde passe, simplification qui pondère les attributs, index en bandes | Spec `geometrie-virtualisee.md` du moteur étudié, §3, §4.1, §7, §10 (relue le 2026-12-14) | voir l'amendement 3, point 11 bis | oui (amendement 3) : les chiffres à battre ; ce qui est à égalité (point 11 bis) | amendement 3, point 12 |
| `partition_size` 16, `simplify_ratio` 0,5, `simplify_threshold` 0,85 ; sommets partagés verrouillés par position ; une forêt, un arbre par niveau | meshoptimizer 1.0 (9 décembre 2025, https://zeux.io/2025/12/09/meshoptimizer-v1/) ; l'en-tête `clusterlod` du dossier `demo` de https://github.com/zeux/meshoptimizer (MIT) | voir l'amendement 3, point 11 bis | oui (amendement 3) : étalon (DEC-146), deux points de départ, la forme « un arbre par niveau » | amendement 3, point 12 |
| Zorah construite en 2 min 35 s sur un Ryzen 7950X ; l'effacement d'un tableau entier par groupe dominait ; trier par taille ; « too many roots » | zeux.io, *Billions of triangles in minutes*, 30 septembre 2025, https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/ | voir l'amendement 3, point 11 bis | oui (amendement 3) : simplification par région ; tri par taille ; borne des racines | amendement 3, point 12 |
| codec de paquets de meshoptimizer 1.1 (avril 2026) : environ 6,5 bits par triangle, « up to 10 GB/s of decoding throughput on one CPU core » ; codec de sommets v1, normalisé en `KHR_meshopt_compression` « in early 2026 » : 31,3 Go pour 63,3 Go bruts ; avec zstd par-dessus : 27,4 Go ; « either decoder is noticeably faster than Zstandard » ; décodage pendant le flux « almost invisible in the profiler » ; erreurs d'attributs bornées : géométrie de 996 à 678 Mo | zeux.io, *Billions of triangles redux*, 30 septembre 2026, https://zeux.io/2026/09/30/billions-of-triangles-redux/ (relu le 2026-12-14) | voir l'amendement 3, point 11 bis | oui (amendement 3) : le codage de disque (point 4.8), la couche générale par-dessus, la borne de l'erreur des normales | amendement 3, point 12 |
| `oct11x2+a10`, 32 bits : normale à 0,027° d'erreur moyenne, tangente à 0,091° ; le SNORM de 10 bits (60 bits) : 0,031° et 0,033° ; « The orientation is always either +1 or -1 » ; décodage « ~50 ALU ops » | zeux.io, *Quantizing tangent frames*, 30 avril 2026, https://zeux.io/2026/04/30/quantizing-tangent-frames/ (relu le 2026-12-14) | voir l'amendement 3, point 11 bis | oui (amendement 3) : le repère tangent compact (point 4.2) | amendement 3, point 12 |
| listes de rejet ; flux « at the granularity of geometry groups », demandes pendant le parcours, une par image, retraits par âge, groupe le plus grossier toujours chargé ; groupes compressés (positions et coordonnées « bit-packing », index par `meshopt_encodeMeshlet`, « around 3x »), « decoded back on the CPU … fast enough to sit in the streaming path » | NVIDIA, `vk_lod_clusters`, https://github.com/nvpro-samples/vk_lod_clusters, `docs/raster_twopass_culling.md`, `docs/streaming.md` (Apache-2.0, relus le 2026-12-14) | voir l'amendement 3, point 11 bis | oui (amendement 3) : raccourci des racines, listes de rejet, unité « groupe », demande unique, décodage pendant le flux | amendement 3, point 12 |
| bandes généralisées optimales ; « 16:1 compared to the vertex pipeline » ; 15,5 × 10⁶ triangles décodés et tramés en 0,59 ms (RX 7900 XTX) | Kuth et al., *Towards Practical Meshlet Compression*, arXiv 2404.06359, 2024 | voir l'amendement 3, point 11 bis | oui (amendement 3) : les bandes à accès direct | amendement 3, point 12 |
| blocs de 128 octets de 64 sommets et 64 triangles | AMD, DGF, https://gpuopen.com/learn/amd-dgf-an-open-geometry-compression-standard/ (2025) | voir l'amendement 3, point 11 bis | oui (amendement 3) : étalon du banc | amendement 3, point 12 |
| tramage logiciel CUDA de « hundreds of millions of triangles » : « 2-5x (unique) or up to 12x (instanced) faster than Vulkan », **sans niveaux de détail** (laissés en « future work ») | Schütz et al., *CuRast*, arXiv 2604.21749, avril 2026 | voir l'amendement 3, point 11 bis | oui (amendement 3) : le tri des triangles par taille ; aucune comparaison avec le moteur étudié n'en est tirée | amendement 3, point 12 |
| atomiques de texture 64 bits, environ 0,42 ms de mieux ; tramage logiciel sous 64 pixels ; « culling is the biggest bottleneck » ; Vulkan et Metal seulement | Bevy, *Virtual Geometry in Bevy 0.16* (27 mars 2025) et *0.15* (14 novembre 2024), https://jms55.github.io/ | voir l'amendement 3, point 11 bis | oui (amendement 3) : tampon contre texture au banc | amendement 3, point 12 |
| Apple8 : minimum et maximum 64 bits « only on macOS » ; tout dès Apple9 ; progression garantie : Apple11 ; éparses à placement : Metal 4, Apple8 | Apple, *Metal Feature Set Tables*, 23 octobre 2026, https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf | voir l'amendement 3, point 11 bis | oui (amendement 3) : portes du point 14 | amendement 3, point 12 |
| une file qui lit les fichiers et écrit dans les ressources de la carte, avec décompression | Apple, `MTLIOCommandQueue` et `MTLIOCompressionMethod`, https://developer.apple.com/documentation/metal/mtliocompressionmethod (relus le 2026-12-14 : macOS 13, iOS 16 ; méthodes `lz4`, `lzBitmap`, `lzfse`, `lzma`, `zlib`) | voir l'amendement 3, point 11 bis | oui (amendement 3) : le chemin Metal du point 4.8 | amendement 3, point 12 |
| décompression par la carte, méthode GDeflate 1.0, dont les données sont « streamed in 64 KB blocks » ; l'EXT ratifiée | Khronos, `VK_EXT_memory_decompression`, https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_memory_decompression.html ; `VK_NV_memory_decompression`, https://docs.vulkan.org/refpages/latest/refpages/source/VK_NV_memory_decompression.html (relus le 2026-12-14) | voir l'amendement 3, point 11 bis | oui (amendement 3) : le chemin Vulkan du point 4.8 | amendement 3, point 12 |
| un flux ouvert et un décodeur de calcul portable | GDeflate : projet de norme à l'IETF (2024), https://www.ietf.org/archive/id/draft-uralsky-gdeflate-00.html ; décodeur de calcul publié, `microsoft/DirectStorage`, dossier `GDeflate/shaders` (`GDeflate.hlsl`, **sous Apache-2.0 d'après son en-tête**, dans un dépôt sous MIT, vérifiés le 2026-12-14), https://github.com/microsoft/DirectStorage/tree/main/GDeflate ; débits sous DirectStorage : 21,67 Go/s (Intel, Arc A770, https://www.intel.com/content/www/us/en/developer/articles/news/directstorage-on-intel-gpus.html), 33,12 Go/s (disque PCIe 5.0, https://www.tomshardware.com/news/nvidia-driver-boosts-gpu-decompression-by-17-percent-on-pcie-50-ssds) | voir l'amendement 3, point 11 bis | oui (amendement 3) : les chemins Windows et Vulkan du point 4.8 ; le noyau porté en Slang | amendement 3, point 12 |
| 64 bits obligatoires sur tampons bruts ; facultatifs sur ressources typées | Microsoft, *HLSL Shader Model 6.6 : Int64 and Float Atomics*, https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_Int64_and_Float_Atomics.html | voir l'amendement 3, point 11 bis | oui (amendement 3) : ligne Direct3D 12 du point 14 | amendement 3, point 12 |
| flux de géométrie de rayons sous budget, détail baissé plutôt que perdu ; reconstruction annoncée « jusqu'à dix fois » plus rapide (source de presse et aperçu, non mesurés ici) | NVIDIA, *RTX Mega Geometry 2.0* (presse, 2026), https://www.tomshardware.com/pc-components/gpus/nvidias-rtx-mega-geometry-2-0-streams-ray-tracing-geometry-into-vram-on-demand-nanite-inspired-design-drops-detail-instead-of-dropping-out ; Microsoft, aperçu des géométries en paquets et des structures partitionnées (octobre 2026), https://devblogs.microsoft.com/directx/clas-ptlas-preview/ | voir l'amendement 3, point 11 bis | oui (amendement 3) : pour P3c et P10 (rayons) | amendement 3, point 12 |
| rien de neuf trouvé sur les triangles ; les codecs neufs sont des bibliothèques et des billets (ci-dessus) | Recherche académique 2024 à 2026 sur les graphes de paquets de triangles | voir l'amendement 3, point 11 bis | oui (amendement 3) : — | amendement 3, point 12 |

### Notions tirées de Trillion3D

Études : `trillion3d-geometrie-et-lod.md`, `trillion3d-lumiere-et-reflets.md` (propositions du
renderer), `trillion3d-niveaux-de-rendu.md`. Ce que Trillion3D tient d'Unreal (classe 1 de ses études)
ne se reprend pas ; ses tailles (paquets de 128, seuil d'un pixel) sont des indices à mesurer.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| D-5 : l'erreur mise à l'échelle par le plus petit axe coupait trop grossier une forme écrasée | **retenu** : le plus grand axe (§3.12) | `lod_error_uses_the_largest_scale_axis` (sphère écrasée à 0,25 sur un axe) |
| D-12 : une image fixe jamais « tenue » parce que les verdicts du culling variaient avec la gigue | **retenu** : aucune empreinte ne lit un verdict de l'élimination (§3.17) | `still_view_submits_none_of_its_passes` avec la gigue figée |
| D-13 : listes de culling pleines, travail abandonné, trous | **dépassé** : réserve grossière dimensionnée exactement, donc aucun trou dans l'image même ; capacités au point de service ; seuil relevé avec une marge, jamais en silence (§3.10) | `overflow_never_leaves_a_hole` |
| D-20 : précision de position insuffisante sur grandes pièces | **retenu** : grille propre au maillage, pas choisi par l'étendue (§3.7) | `quantized_positions_hold_the_requested_precision` |
| D-3, D-4 : erreur non monotone, parties minces qui disparaissent | **retenu** dans `geometrie-niveaux` : monotonie vérifiée et refus ; coût de disparition d'une partie mince | `error_is_monotone_or_refused` ; corpus de cas de `trillion3d-geometrie-et-lod.md` EX-36 porté en essais |
| D-14 : partage de maillages par adresse | **retenu** : partage par contenu (`MeshKey`), résidence par maillage | `two_instances_share_one_mesh` |
| EX-17 : état de résidence partagé par toutes les instances d'un modèle | **retenu** (§3.7) | `two_instances_share_one_mesh` |
| EX-16 : tout décidé sur la carte parce que le navigateur relit tard | **dépassé** : le natif choisit le lieu de chaque décision ; visibilité sur la carte, structure au processeur, rangement en retard non attendu (§3.10) | — |
| Culling par « boîte qui ne couvre aucun centre de pixel » | **retenu** comme test de taille du paquet (§3.10), dans le respect de la gigue | `subpixel_meshlet_never_hides_a_covered_sample` |
| Occlusion en deux passes contre la pyramide de l'image d'avant reprojetée, et amorce de la pyramide quand l'historique manque | **dépassé** : la phase 2 teste contre la pyramide **de l'image courante** ; aucune amorce n'est nécessaire (après un saut, la phase 1 est pauvre, l'image reste juste) | `occlusion_never_loses_a_visible_meshlet` |
| Trillion3D lumière, EX-1 : une image immobile ne coûte aucun travail | **retenu** (§3.17) | `bench/scene-immobile-gpu` |
| Trillion3D lumière, EX-4 : couper une image très longue en plusieurs tampons de commandes (chien de garde de macOS) | **porté par** `gpu.md` et `render-graph.md` (bandes par unité) ; ce design rend ses passes longues `splittable` quand leur travail se coupe (élimination par plages de blocs) | essai de `gpu.md` |
| Niveaux de rendu : le seuil d'erreur en pixels indépendant des niveaux (seule la distance de vue en dépendait) | **dépassé** : `render.lod.error_px` a une valeur par niveau de rendu, fixée par `niveaux-de-rendu.md` ; aucun niveau ne dégrade l'erreur sous ce que dit le niveau (le garde-fou de l'étude) | `niveaux-de-rendu.md` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| scène de la carte, mises à jour par différences | gardée (chemin 2) | mêmes tableaux en tampons de stockage WebGPU ; mêmes envois |
| élimination sur la carte, deux phases | gardée (chemin 2) | calcul WebGPU ; la table mesurée du navigateur choisit `two_phase` ou `single` |
| dessins indirects par groupe | réduite (chemin 2) | un dessin indirect par groupe (quatre au plus par phase) : pas de compte écrit par la carte en WebGPU, les arguments à zéro tiennent lieu (T-WEB-14 : peu de commandes) |
| shaders de maillage | perdue | chemin `instances` |
| tampon de visibilité | gardé, deux plans | aucune atomique 64 bits dans le navigateur |
| interpolation sur la carte | gardée | même passe |
| stéréo, fovéation | perdues | une passe par œil si un casque WebXR est là ; dit |
| chemin 1 (le moteur de Trillion3D) | converti | `RenderedMesh` → composant de maillage de Trillion3D ; paquets et niveaux reconstruits par sa chaîne ; réglages ramenés à ce qu'il porte ; la correspondance des noms se fait à l'export (DEC-060) |

## 9. Surface de commande

Domaine `render` (réservé au module du rendu, `commandes.md` §9.3). Les sous-modules ajoutent leurs
commandes sous le même domaine, et elles n'existent que s'ils sont pris.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `render.status` | — | modules pris, appareils, chemins retenus par capacité et leur raison (`PathState`), politique (`RenderPolicy`), compteurs de l'image (changements appliqués, places d'attente, mobiles, débordements, maillages en attente), passes sans empreinte | lecture | non | — |
| `render.scene.get` | `device?` | instances (immobiles, mobiles, en attente), maillages, paquets, triangles, capacités, mémoire par tableau, octets envoyés à la dernière image, version de la scène | lecture | non | — |
| `render.instance.list` | `page`, `filter?` (maillage, calque, mobilité, visible dans une vue) | entités et leur place, page suivante | lecture | non | — |
| `render.instance.get` | `entity` | place, maillage, jeu de matières, drapeaux, mobilité réelle, bloc, niveau retenu et visibilité par vue | lecture | non | — |
| `render.mesh.list` | `page` | maillages, état (en construction, prêt, en échec), propriétaires | lecture | non | — |
| `render.mesh.get` | `mesh` (clé ou nom) | niveaux, erreurs, paquets, triangles, remplissage moyen des paquets, mémoire | lecture | non | — |
| `render.mesh.register` | `name`, `shape` ou `generator` (`{recipe, seed, size}`, pour les bancs et les mires) | clé du maillage | construit en fond, puis écrit au point de service | non | `render.mesh_ready`, `render.mesh_failed` |
| `render.mesh.unregister` | `name` | — | rendu après le dernier propriétaire et les images en vol | oui (les instances qui le nomment ne se dessinent plus, comptées) | — |
| `render.view.list` | `output?` | vues, sorte, sortie, étendue, image dernière | lecture | non | — |
| `render.view.get` | `view` | description, règles, sections et leurs crochets, ressources, coût de la dernière image par passe | lecture | non | — |
| `render.view.open` | `ViewDesc` (sortie, sorte, projection, caméra, étendue, calques, règles) | `ViewOutputId` | dépose la contribution, recompilée en fond | non | `render.view_opened` |
| `render.view.close` | `view` | — | retire la contribution | oui (la vue disparaît) | `render.view_closed` |
| `render.view.set` | `view`, changement (projection, caméra, étendue, calques, règles, passes d'identifiants) | état relu | immédiat sous la capacité ; sinon recompilation en fond | non | — |
| `render.view.capture` | `view`, `planes` (couleur, visibilité, profondeur, vitesse, identifiants), `path` | numéro de la capture | lecture différée de la carte, fichier écrit hors image, jamais attendu | non | `render.capture_done` |
| `render.view.pick` | `view`, `x`, `y` | numéro de la demande | une passe de la vue lit l'identifiant d'objet et la profondeur au pixel ; réponse en différé, jamais attendue (§3.20) | non | `render.picked` |
| `render.view.pick_rect` | `view`, `rect` | numéro de la demande | idem, les objets du rectangle, marqués sur la carte | non | `render.picked` |
| `render.cull.stats` | `view?`, `images?` | par phase : blocs, instances, paquets testés et gardés, éliminés par raison, triangles, dessins, débordements | lecture | non | — |
| `render.cull.freeze` (`render_diag`) | `view`, `on` | état | garde les listes et les bits de la vue | non | — |
| `render.debug.view` (`render_diag`) | `view`, `mode` (`none`, `visibility`, `meshlets`, `instances`, `blocks`, `pyramid {level}`, `velocity`, `lod`, `movers`, `triangles`, `plain_light`) | état | une passe de diagnostic remplace la section `Lighting` de la vue (`plain_light` : la lumière simple, §3.16) | non | — |
| `render.helpers.draw` | `view`, `kind`, `items`, `depth`, `duration_ms?` | identifiant du lot | dépose un lot d'aide (pour un agent ou un script qui veut montrer quelque chose dans la vue) | non | — |
| `render.helpers.clear` | `view`, `batch?` | — | retire des lots d'aide | oui (les lots retirés) | — |
| `render.policy.list` | `device?` | la table : chemin de tramage, stockage de la visibilité, forme de l'occlusion ; mesurée, forcée ou non mesurée, et la date | lecture | non | — |
| `render.policy.set` | `device`, `key`, `value` | état | force une ligne (`auto` la rend à la mesure) | non | — |
| `render.policy.measure` | `device`, `key?` | numéro de la mesure | joue les options sur la scène en place, en travail de fond, écrit la table, recompile | non | `render.policy_measured` |
| `render.reference.render` (`render_ids`) | `view`, `samples`, `path` | numéro du rendu | rendu de référence de la vue (§3.19), écrit en fichier | non | `render.capture_done` |
| `render.scene.trim` | `device?` | octets rendus | rend tout de suite les blocs et les capacités vides (au-delà de la marge) | non | — |
| `render.stats.read` | `images?` | par image : changements appliqués, octets envoyés, passes enregistrées, gardées, sautées, temps de la carte par passe | lecture | non | — |
| `render.mesh.get` (amendement 3, ce qui s'ajoute) | `mesh` | **en plus** : la hiérarchie (niveaux, groupes, paquets, nœuds, profondeur, octets par triangle de source en mémoire et sur disque, racines, groupes résidents, groupes calés, temps de construction, conteneur), ou pourquoi il n'y en a pas | lecture | non | — |
| `render.scene.get` (amendement 3, ce qui s'ajoute) | `device?` | **en plus** : mémoire résidente des maillages à hiérarchie (racines, blocs, place perdue, tableaux), le budget et sa règle, temps de flux par image, chemin de lecture pris, demandes pendantes, bits de la vue | lecture | non | — |
| `render.mesh.rebuild` (`render_dense`) (amendement 3) | `mesh` | numéro de la construction | reconstruit en fond ; l'ancien reste dessiné jusqu'au point de service qui pose le neuf | non | `render.mesh_ready`, `render.mesh_failed` |
| `render.cull.stats` (amendement 3, ce qui s'ajoute) | `view?`, `images?` | **en plus** : tours, nœuds par tour, rejets, groupes à affiner, paquets de la coupe, paquets et triangles par voie, pixels du dessin logiciel, débordements par cause, régions grossières, instances en racines seules, groupes plus grossiers faute de résidence | lecture | non | — |
| `render.debug.view` (`render_diag`) (amendement 3, ce qui s'ajoute) | `mode` | **en plus** : `meshlets` (les paquets de la coupe pour un maillage à hiérarchie), `meshlet_groups`, `cut_level`, `residency`, `raster_path` | une passe de diagnostic | non | — |
| `render.policy.list`, `render.policy.set`, `render.policy.measure` (amendement 3, ce qui s'ajoute) | `key` | **en plus** : `micro_raster`, `soft_clear`, `traversal`, `traversal_occlusion`, `disk_codec` | comme au §9 | non | `render.policy_measured` |
| `render.status` (amendement 3, ce qui s'ajoute) | — | **en plus** : `render_dense` pris ou non, chaque chemin du point 14 et sa raison | lecture | non | — |

Toutes les actions du moteur étudié que la spec relève (§16) ont leur équivalent ici ou dans les
réglages ; celles qu'il n'expose pas (« ajouter, retirer, interroger une primitive côté rendu, vider
le cache, lire le nombre de dessins et d'instances d'une vue ») le sont : `render.instance.*`,
`render.scene.trim`, `render.cull.stats`. **Ajouter ou retirer un objet** se fait par les commandes du
monde (`entity.*`, `component.*`, `ecs.md`) et de la scène (`scene.object.*`) : le renderer n'a pas de
second chemin. Rien n'est accessible uniquement par l'interface graphique.

**Événements** : `render.view_opened`, `render.view_closed`, `render.mesh_ready`, `render.mesh_failed`,
`render.capture_done`, `render.picked`, `render.policy_measured`, `render.scene_over_budget`,
`render.cull_overflow`, `render.movers_pool_full`, `render.view_section_failed`,
`render.view_latched_after_off`, `render.mesh_trimmed` (amendement 3, avec sa cause) ; émis seulement si un abonné existe ; ceux qui
peuvent se répéter (débordements, réserve pleine) sont regroupés par point de service, jamais un par
image.

**Fait publié** : `render.working_color_space`, de type `ColorSpace` (`core.md` §3.13), fournisseur `render`, valeur de départ `LinearSrgb` : l'espace de la couleur des vues, lu par la passe finale de `present` (§3.20) ; `eclairage.md` ou `image-finale.md` le changent par un amendement de ce design ; sa ligne de `KNOWN_FACTS` est écrite par `rendu-L1`.

**Codes** : `render.unknown_view`, `render.unknown_mesh`, `render.unknown_entity`,
`render.scene_over_budget`, `render.view_over_capacity`, `render.capability_missing` (avec la
capacité), `render.policy_unmeasured`, `render.module_not_chosen` ; `geometry.*` pour la construction, dont `geometry.build_over_budget` (amendement 3).

### Réglages

Chaque réglage est déclaré par le lot qui l'emploie (colonne « Lot » du §14). « À mesurer » : la
valeur écrite est le point de départ, le banc nommé la fixe.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `render.scene.block_slots` | entier | 4 096 ; à mesurer (`bench/rendu-1m-instances` : envois et croissance) | 256 à 65 536 | places | projet, plateforme | rechargement (la scène est réécrite au point de service) | — |
| `render.scene.headroom_permille` | entier | 250 ; à mesurer (rafales d'ajouts du banc) | 0 à 4 000 | ‰ du vivant | projet | immédiat (point de service) | — |
| `render.scene.upload_unit_slots` | entier | 4 096 (un bloc de places) ; à mesurer (taille d'unité de `scene_upload` où le parallélisme gagne) | 256 à 65 536 | places | moteur | immédiat | — |
| `render.scene.waiting_capacity` | entier | 4 096 ; à mesurer | 0 à 10⁶ | places | projet | immédiat (point de service) | — |
| `render.movers.capacity` | entier | règle : 1 % des places vivantes, au moins 1 024 ; grandit seule | 0 à 2³² − 2 | cases | projet | immédiat (point de service) | — |
| `render.movers.states` | entier ou `auto` | `auto` : le nombre de pas par image de la sortie la plus lente, plus deux, au moins 3 ; règle : le τ de chaque vue et le τ de son image d'avant tombent entre deux états gardés (§3.6) | 3 à 64 | états | moteur | point de service (la réserve est refaite) | — |
| `render.cull.occlusion` | booléen | vrai ; à confirmer par `bench/rendu-occlusion` (Bevy : pas plus rapide partout) | — | — | projet, vue | immédiat | une valeur par niveau |
| `render.cull.occlusion_shape` | choix (`auto`, `two_phase`, `single`) | `auto` : la table mesurée ; sans mesure, `two_phase` | — | — | appareil | recompilation en fond | — |
| `render.cull.block_instances` | entier | 128 ; à mesurer (de 32 à 1 024) | 16 à 4 096 | instances | projet | point de service (rangement refait en fond) | — |
| `render.cull.block_levels_from` | entier | 65 536 ; à mesurer | 1 024 à 2²⁴ | blocs | moteur | point de service | — |
| `render.cull.still_after_steps` | entier | 120 ; à mesurer (rangements par seconde contre blocs marqués) | 1 à 10⁶ | pas | projet | immédiat | — |
| `render.cull.meshlet_bits_budget_mib` | entier | règle : 1 % de `gpu.memory.budget_bytes` | 0 à 4 096 | Mio | appareil | point de service | une valeur par niveau |
| `render.cull.visible_capacity` | entier | la règle de la liste visible (§3.14) : avant `rendu-niveaux`, les paquets de toutes les instances de la scène ; ensuite, un paquet pour 8 pixels de la plus grande vue (règle de départ : un paquet couvre en moyenne plusieurs pixels quand l'erreur est sous le pixel ; à mesurer par `bench/rendu-1m-instances` et la mire `object-detail`) ; bornée par `B` ; grandit seule au point de service | 2¹⁰ à `B` (2²⁵ au défaut de 124 triangles, 2²⁶ à 64) | paquets | vue | point de service | — |
| `render.cull.occlusion_texels` | choix (2, 4, 8) | 2 ; à mesurer (`bench/rendu-occlusion` : temps du test contre paquets éliminés en plus) | 2 à 8 | cases par côté | projet, appareil | recompilation en fond | — |
| `render.cull.backface_cone` | booléen | vrai ; provenance : un test conservateur (le cône borne les normales du paquet), qui ne retire jamais un triangle visible ; le gain se mesure par `bench/geometrie-paquets` (partie « sur la carte ») | — | — | projet | immédiat | — |
| `render.cull.small_meshlets` | booléen | vrai ; provenance : la règle « aucun centre de pixel couvert », dans le respect de la gigue (§3.10, leçon de Trillion3D), conservatrice ; gain mesuré par `bench/rendu-1m-instances` | — | — | projet | immédiat | — |
| `render.cull.overflow_coarsen_px` | flottant | 0,5 ; à mesurer (images où la vue reste en débordement) | 0,05 à 16 | pixels par image | vue | immédiat | — |
| `render.cull.overflow_release_permille` | entier | 750 ; à mesurer (va-et-vient sous une demande proche de la capacité) | 100 à 1 000 | ‰ de la capacité | vue | immédiat | — |
| `render.raster.triangle_cull` | choix (`auto`, `on`, `off`) | `auto` : la table mesurée ; sans mesure, `off` sur une carte à tuiles, `on` ailleurs (Vulkanised 2026, Adreno) | — | — | appareil | recompilation en fond | — |
| `render.late.capacity` | entier | 64 ; règle : quelques entités tardives par joueur ; grandit seule au point de service | 1 à 65 536 | entités | projet | point de service | — |
| `render.cull.ordered` | booléen | faux ; vrai dans les profils « film » et « production virtuelle », et pour le mode de référence | — | — | projet, vue | recompilation en fond | — |
| `render.lod.error_px` | flottant | 1,0 ; indice de Trillion3D (classe 2), à mesurer par la mire `object-detail` | 0 à 64 | pixels | projet, vue | immédiat | **une valeur par niveau** (`niveaux-de-rendu.md`) |
| `render.lod.hysteresis` | flottant | 0,15 ; à mesurer (mire `object-detail` : bascules par seconde sous caméra oscillante) | 0 à 0,5 | fraction | projet | immédiat | — |
| `render.lod.bias_eighths` | entier | 0 | −64 à 64 | huitièmes de niveau | projet, vue | immédiat | une valeur par niveau |
| `render.lod.forced` | entier facultatif | aucun | 0 à 15 | niveau | moteur, vue | immédiat | — |
| `render.lod.dither` | booléen | faux ; à mesurer (`object-detail`) | — | — | projet | immédiat | — |
| `render.lod.dither_ms` | entier | 500 ; indice publié (Cesium, environ 0,5 s, `etude-rendu.md` §2.2.6) | 0 à 5 000 | ms | projet | immédiat | — |
| `render.raster.path` | choix (`auto`, `instances`, `indices`, `mesh`) | `auto` : la table mesurée ; sans mesure, `instances` | — | — | appareil | recompilation en fond | — |
| `render.visibility.storage` | choix (`auto`, `two_planes`, `packed64`) | `auto` : la table mesurée ; sans mesure, `two_planes` | — | — | appareil | recompilation en fond | — |
| `render.views.max_per_image` | entier | règle : la mémoire de l'état de vue tient sous 1 % du budget | 1 à 256 | vues | appareil | immédiat | — |
| `render.view.near_m` | flottant | 0,05 ; choisi pour la vue à la première personne, à confirmer par la mire `fine-detail-flicker` | 10⁻⁴ à 10 | m | vue | immédiat | — |
| `render.velocity.mode` | choix (`auto`, `always`, `off`) | `auto` : écrite quand une section la lit | — | — | vue | recompilation en fond | — |
| `render.plain_light.sun_direction` | vecteur | la direction du soleil de la vue provisoire de l'éditeur (`editeur.md` §3.10) ; l'éditeur écrit celle de sa scène | unitaire | — | scène | immédiat | — |
| `render.plain_light.sun_color` | couleur linéaire | blanc, intensité 3,0 ; provenance : une face blanche face au soleil vaut alors environ 0,95 (diffus de Lambert, 3,0 / π), juste sous 1, au-dessus du seuil de compression de la tonalité neutre (0,76) : l'image est lisible sans exposition (§3.16, §3.20) | 0 à 10⁴ | relative | scène | immédiat | — |
| `render.plain_light.sky_color`, `render.plain_light.ground_color` | couleur linéaire | bleu clair 0,3 et brun 0,1 ; provenance : une ombre propre (face opposée au soleil) à environ un dixième de la face éclairée, un rapport ordinaire de lumière d'ambiance à soleil direct, choisi comme point de départ ; à revoir sur les captures côte à côte | 0 à 10⁴ | relative | scène | immédiat | — |
| `render.plain_light.exposure_ev` | flottant | 0 ; provenance : les valeurs de la lumière simple sont déjà choisies pour qu'une face blanche vaille environ 0,95 sans exposition (§3.16) | −20 à 20 | EV | scène | immédiat | — |
| `render.helpers.line_width_px` | flottant | 1,5 ; à mesurer (lisibilité à 100 et 200 % d'échelle) | 0,5 à 16 | pixels | utilisateur | immédiat | — |
| `render.meshlet.max_triangles` | entier | 124 ; à mesurer parmi 64, 96, 124, 128 (`bench/rendu-chemins`, `bench/geometrie-paquets`) | 32 à 128 | triangles | projet | rechargement (les maillages se reconstruisent en fond) | — |
| `render.meshlet.max_vertices` | entier | 64 ; à mesurer (64 ou 128) | 32 à 256 | sommets | projet | rechargement | — |
| `render.mesh.position_precision_m` | flottant | 0,000 1 ; à mesurer (indice de Trillion3D : 2⁻⁷ cm, environ 0,08 mm) | 10⁻⁶ à 0,01 | m | projet | rechargement | — |
| `render.lod.levels` | entier | 8 ; à mesurer (`geometrie-niveaux`) | 1 à 16 | niveaux | projet | rechargement | — |
| `render.lod.reduction_permille` | entier | 500 ; à mesurer | 100 à 900 | ‰ des triangles | projet | rechargement | — |
| `render.lod.thin_part_weight` | flottant | 1,0 : la disparition d'une partie mince coûte autant d'erreur que l'aire qu'elle couvrait (même unité que l'erreur géométrique de la quadrique), point de départ raisonné ; ajusté sur le corpus des cas minces de Trillion3D (leçon D-4) par `geometrie-niveaux` | 0 à 100 | — | projet | rechargement | — |
| `render.view.always_on` (`render_diag`) | booléen | faux ; un diagnostic : aucune passe d'une vue n'est éteinte (§3.17), pour lever un doute sur un interrupteur | — | — | vue | immédiat | — |
| `render.stats.history_ms` | entier | 2 000 ; provenance : de l'ordre de deux secondes, assez pour couvrir plusieurs points de service et les lectures différées de la carte (plusieurs images de retard) à toute cadence ; à revoir sur l'usage du panneau « Rendu » | 0 à 60 000 | ms | moteur | immédiat | — |
| `render.dense.min_triangles` (amendement 3, `rendu-hierarchie`) | entier | 16 384 ; en deçà, une centaine de paquets, le choix objet par objet suffit ; à mesurer (`bench/rendu-dense`, scène « beaucoup d'instances ») | 0 à 2³² − 1 | triangles | projet | rechargement (reconstruction en fond) | — |
| `render.dense.group_target` (amendement 3, `rendu-hierarchie`) | entier | 16 ; indice publié : `partition_size` 16 de l'en-tête `clusterlod` (meshoptimizer, MIT) ; à mesurer | 2 à 64 | paquets | projet | rechargement | — |
| `render.dense.stall_permille` (amendement 3, `rendu-hierarchie`) | entier | 850 ; indice publié : `simplify_threshold` 0,85 de `clusterlod` ; à mesurer | 500 à 1 000 | ‰ | projet | rechargement | — |
| `render.dense.roots_max_permille` (amendement 3, `rendu-hierarchie`) | entier | 10 ; une hiérarchie qui ne se réduit pas sous le centième de sa source est mal construite ; à mesurer | 1 à 1 000 | ‰ de la source | projet | rechargement | — |
| `render.dense.normal_error_weight` (amendement 3, `rendu-hierarchie`) | flottant | 1,0 ; un écart d'angle compte autant que l'écart géométrique qu'il produirait ; borné par la plus longue arête du groupe ; à mesurer (écart d'image et mémoire, `bench/rendu-dense`) | 0 à 16 | — | projet | rechargement | — |
| `render.dense.tree_arity` (amendement 3, `rendu-hierarchie`) | entier | 32 ; la largeur d'un groupe SIMD sur Apple, NVIDIA et AMD en 32 voies, lue de l'appareil quand G-R1 est là ; à mesurer parmi 8, 16, 32, 64 | 2 à 64 | enfants | projet | rechargement | — |
| `render.dense.build_budget_mib` (amendement 3, `rendu-hierarchie`) | entier | règle : le quart de la mémoire du système lue au démarrage (DEC-105) | 64 à 2²⁰ | Mio | moteur | la construction suivante | — |
| `render.dense.normal_bits` (amendement 3, `rendu-hierarchie`) | entier | 16 ; le format validé ; 10 est l'option mesurée | 6 à 16 | bits par axe | projet | rechargement | — |
| `render.dense.tangent_angle_bits` (amendement 3, `rendu-hierarchie`) | entier | 12 ; repère compact (zeux.io, avril 2026), plus fin que le SNORM de 10 bits ; à mesurer | 6 à 16 | bits | projet | rechargement | — |
| `render.dense.tangents` (amendement 3, `rendu-hierarchie`) | choix (`stored`, `derived`) | `stored` (quand le maillage les donne) ; le format validé ; `derived` est l'option mesurée | — | — | projet | rechargement | — |
| `render.dense.uv_bits` (amendement 3, `rendu-hierarchie`) | entier | 16 ; le format validé (16 bits sur la plage du paquet) ; 10 est l'option mesurée | 8 à 16 | bits | projet | rechargement | — |
| `render.dense.hysteresis` (amendement 3, `rendu-hierarchie`) | flottant | 0,15 ; point de départ ; réglé par `bench/rendu-dense` entre 0 et 0,3 | 0 à 0,5 | fraction | projet | immédiat | — |
| `render.dense.traversal` (amendement 3, `rendu-hierarchie`) | choix (`auto`, `levels`, `persistent`) | `auto` : la ligne `traversal` de la table, mesurée carte par carte ; `persistent` permis sous toutes les API par l'attente bornée ; sans mesure, `levels` | — | — | appareil | recompilation en fond | — |
| `render.dense.persistent_spin_limit` (amendement 3, `rendu-hierarchie`) | entier | 64 ; point de départ : quelques centaines de cycles d'attente, de l'ordre du temps d'une poussée d'un autre groupe ; levée là où la garantie de progression est lue ; à mesurer (`bench/rendu-dense` : la part rendue à la forme par tours) | 1 à 65 536 | tours d'attente | appareil | recompilation en fond | — |
| `render.dense.traversal_occlusion` (amendement 3, `rendu-hierarchie`) | choix (`auto`, `off`, `reject_lists`) | `reject_lists` (G-A) ; `auto` prend la table quand le banc l'a écrite | — | — | appareil, vue | recompilation en fond | — |
| `render.dense.queue_capacity` (amendement 3, `rendu-hierarchie`) | entier | règle : au moins le nombre de nœuds du plus grand arbre de niveau des maillages enregistrés, et le nombre de nœuds visités à la plus grande vue, avec la marge de `render.scene.headroom_permille` ; grandit au point de service | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — |
| `render.dense.candidate_capacity` (amendement 3, `rendu-hierarchie`) | entier | règle : au moins le nombre de paquets du plus grand maillage enregistré, et quatre fois `render.cull.visible_capacity` ; grandit au point de service | 2¹⁰ à 2³⁰ | paquets | appareil | point de service | — |
| `render.dense.reject_capacity` (amendement 3, `rendu-hierarchie`) | entier | règle : `render.dense.queue_capacity` ; le banc publie la part employée | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — |
| `render.dense.coarse_regions` (amendement 3, `rendu-hierarchie`) | entier | 256 ; point de départ : un débordement par sous-arbre, rare par construction (point 4.5) ; à mesurer | 0 à 65 536 | régions | appareil | point de service | — |
| `render.dense.resident_bytes_per_pixel` (amendement 3, `rendu-hierarchie`) | entier | 41 ; le calcul du point 4.7 au format par défaut, tangentes comprises (de 12 à 41 octets par pixel ; 36 sans tangentes) ; à mesurer : la plus petite règle qui garde l'image et l'arrivée du détail meilleures que les siennes | 1 à 1 024 | octets par pixel | projet, appareil | point de service | une valeur par niveau |
| `render.dense.resident_overflow` (amendement 3, `rendu-hierarchie`) | choix (`grow`, `coarsen`) | `grow` : garder l'image d'abord (« la beauté prime »), la réserve grandissant par pages dans la limite du budget de `gpu.md`, puis `coarsen`, compté et dit ; `coarsen` garde le budget et montre plus grossier, dit | — | — | projet | point de service | — |
| `render.dense.reserve_page_mib` (amendement 3, `rendu-hierarchie`) | entier | 64 ; point de départ : quelques milliers de blocs par page, peu de pages pour une réserve de quelques centaines de Mio ; à mesurer (pages ajoutées, place perdue en fin de page) | 4 à 4 096 | Mio | appareil | point de service | — |
| `render.dense.resident_headroom_permille` (amendement 3, `rendu-hierarchie`) | entier | 200 ; réserve pour le mouvement ; à mesurer | 0 à 2 000 | ‰ | projet | point de service | — |
| `render.dense.resident_budget_mib` (amendement 3, `rendu-hierarchie`) | entier facultatif | aucun : la règle par pixel ; donné, il la remplace | 16 à 2²⁰ | Mio | projet, appareil | point de service | une valeur par niveau |
| `render.dense.prefetch_permille` (amendement 3, `rendu-hierarchie`) | entier | 250 ; demander quand l'erreur atteint les trois quarts du seuil ; à mesurer (images d'arrivée contre octets lus) | 0 à 900 | ‰ du seuil | projet | immédiat | — |
| `render.dense.prefetch_ahead_ms` (amendement 3, `rendu-hierarchie`) | entier | 100 ; la latence d'une lecture et d'une installation ; 0 éteint l'anticipation par le mouvement ; à mesurer | 0 à 2 000 | ms | projet | immédiat | — |
| `render.dense.request_capacity` (amendement 3, `rendu-hierarchie`) | entier | 4 096 ; quelques centaines de groupes demandés par image en mouvement, avec une marge ; à mesurer ; grandit au point de service | 64 à 2²⁰ | demandes | appareil | point de service | — |
| `render.dense.evict_min_age_images` (amendement 3, `rendu-hierarchie`) | entier | règle : le retard de lecture de `gpu.md` §3.13, lu, plus deux | 1 à 1 024 | images | moteur | immédiat | — |
| `render.dense.block_fineness_log2` (amendement 3, `rendu-hierarchie`) | entier | 4 : 16 sous-classes par octave, la finesse de l'allocateur de `gpu.md` (`SUBDIVISION_BITS`) ; une valeur plus grossière se prend si le banc la montre meilleure (place perdue et temps publiés par `bench/rendu-dense`) ; demande (d) | 0 à 4 (le champ de 16 bits des listes) | log₂ des sous-classes par octave | appareil | création de la réserve (au point de service) | — |
| `render.dense.read_merge_gap_kib` (amendement 3, `rendu-flux-geometrie`) | entier | 64 ; point de départ : lire jusqu'à 64 Kio de blocs non demandés pour regrouper deux demandes voisines coûte moins qu'une requête de plus ; à mesurer (lectures par image contre octets lus) | 0 à 4 096 | Kio | appareil | immédiat | — |
| `render.dense.metal_chunk_kib` (amendement 3, `rendu-flux-geometrie`) | entier | 8 ; la taille moyenne d'un groupe sur disque, pour qu'un groupe se lise en ses seuls morceaux ; à mesurer (facteur de lecture et place perdue sur disque) | 4 à 256 | Kio | projet (variante Apple du conteneur) | à la construction suivante | — |
| `render.dense.stream_ms_per_image` (amendement 3, `rendu-flux-geometrie`) | flottant | règle : le temps qu'il faut pour 16 Mio de format en mémoire par image (le plafond du moteur étudié), mesuré au démarrage sur un bloc d'essai ; point de départ 24 ms sur le repli par tâches bloquantes, 12 ms ailleurs ; temps **cumulé** de tous les fils de service | 0,1 à 1 000 | ms cumulées par image | appareil | immédiat | — |
| `render.dense.disk_codec` (amendement 3, `rendu-flux-geometrie`) | choix (`auto`, `none`, `lz4`, `zstd`, `gdeflate`, `metal_lz4`, `metal_lzbitmap`) | `auto` : la couche générale que le banc a choisie, par chemin de plateforme, qui tient les planchers du disque et de l'arrivée du détail (point 4.8) ; sans mesure, `lz4` ; les deux choix `metal_*` sont hors de la liste de T-IO-6, dits ; **`gdeflate` n'est offert qu'après la fusion de `flux-gdeflate`** (f-4) | — | — | projet | à la construction suivante | — |
| `render.dense.micro_raster` (amendement 3, `rendu-tramage-micro`) | choix (`auto`, `hardware`, `software`) | `auto` : la table ; sans mesure, `hardware` ; `software` prend le plan B sans atomique de 64 bits | — | — | appareil | recompilation en fond | — |
| `render.dense.micro_max_px` (amendement 3, `rendu-tramage-micro`) | flottant | 16 ; 124 triangles sur un disque de 16 pixels font environ 1,6 pixel par triangle ; à mesurer (`bench-prep-tramage-micro`) | 1 à 128 | pixels | projet, appareil | immédiat | — |
| `render.dense.subpixel_bits` (amendement 3, `rendu-tramage-micro`) | entier | 8 ; la précision du circuit sous Direct3D ; sous Vulkan, la valeur lue (`subPixelPrecisionBits`) ; sous Metal, non publiée, vérifiée par `no_gap_between_soft_and_hard_clusters` | 4 à 12 | bits | moteur | recompilation en fond | — |
| `render.dense.soft_clear` (amendement 3, `rendu-tramage-micro`) | choix (`auto`, `full`, `tiles`) | `auto` : la table ; sans mesure, `full` | — | — | appareil | recompilation en fond | — |
| `render.dense.soft_clear_tile_px` (amendement 3, `rendu-tramage-micro`) | entier | 8 ; une carte de 1 bit pour 64 pixels (21 Kio à 4 112 × 2 658) ; à mesurer | 4 à 64 | pixels | appareil | recompilation en fond | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille de l'en-tête de paquet | 64 octets | version du format (`MESHLET_FORMAT_VERSION`), partagé avec la cuisson de P4 et P10 |
| triangles par paquet, borne dure | 128 | invariant de structure : 7 bits du tampon de visibilité |
| sommets par paquet, borne dure | 256 | invariant de structure : indice local sur 8 bits |
| place « aucune » | `u32::MAX` | invariant de structure de la table entité → place |
| taille de `DrawDelta` | 64 octets | format du canal, généré d'une source (§3.4 : la somme de ses champs) |
| taille de la fiche fixe (`InstanceRecord`) | 32 octets | format de la carte, généré d'une source (§3.5) ; c'est elle qu'un changement de matière ou de maillage envoie |
| taille de `TransformRecord` | 64 octets | format de `frame.md` |
| répartition des bits de la charge utile | déduite de `render.meshlet.max_triangles` | invariant de structure déduit d'un réglage, dit à la compilation de la vue |
| « aucun groupe », `NO_GROUP` (amendement 3) | `u32::MAX` | invariant de structure du champ `group` de l'en-tête et des origines |
| tailles de `MeshletGroup` et de `TreeNode`, répartition d'une référence (amendement 3) | 32, 48 octets ; 16 bits | formats générés d'une source, versionnés par `MESHLET_FORMAT_VERSION` |

### Dans l'éditeur

Avant P3c la section n'est pas exigée ; elle est remplie parce que le renderer est sur le chemin de la
vue 3D de P3b.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| la première scène du rendu (`examples/p3-premiere-scene`) lancée depuis l'éditeur, en volet ou dans sa fenêtre, avant la vue 3D (E-R1) | ligne du calibreur | `t3dd_editor` (`calibrator.rs`, lot `calibreur-apercu`) | le temps 2b « Première scène du rendu » de `calibreur-apercu` | `render.status`, `render.scene.get`, `render.view.set` (par le lien de l'enfant) |
| la vue 3D sur le rendu du moteur, composée sans copie, la grille et les poignées en aides | outil de la vue 3D | `t3dd_editor` (`view.rs`, `editeur.md` pas 10) | `editeur-vue-rendu` | `render.view.open`, `render.view.set`, `render.view.close`, `render.helpers.*` |
| les lignes de `RenderedMesh` dans l'inspecteur (maillage, teinte, calques, drapeaux, indication de mouvement, niveau, distance) | lignes d'inspecteur (réflexion) | `t3dd_editor` | P3b (l'inspecteur tiré de la réflexion) | `component.set` |
| le menu de diagnostic de la vue (visibilité, paquets, instances, blocs, pyramide, vitesse, niveau, mobiles) et « figer l'élimination » | vue de diagnostic | `t3dd_editor` | `editeur-rendu-diagnostic` | `render.debug.view`, `render.cull.freeze` |
| désigner un objet au clic, sélection par rectangle (T-EDI-7) | outil de la vue 3D | `t3dd_editor` | P3b (sélection), sur `rendu-designation` | `render.view.pick`, `render.view.pick_rect` |
| le panneau « Rendu » : comptes de la scène, statistiques d'élimination par vue, table de politique et le bouton qui la mesure, mémoire | panneau | `t3dd_editor` | `editeur-rendu-diagnostic` | `render.status`, `render.scene.get`, `render.cull.stats`, `render.policy.*`, `render.stats.read` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes du tableau
ci-dessus.

## 10. Stack et dépendances

**Moteur** : aucune dépendance nouvelle, sauf `lz4_flex` et `ruzstd` (amendement 3, ci-dessous). `t3dd_renderer` dépend de `t3dd_geometry`, `t3dd_gpu`,
`t3dd_gpu_kernels`, `t3dd_render_graph`, `t3dd_shader`, `t3dd_frame`, `t3dd_ecs`, `t3dd_reflect`,
`t3dd_settings`, `t3dd_command`, `t3dd_collections`, `t3dd_tasks`, `t3dd_math`, `t3dd_base`, et de
`bytemuck` (déjà dans l'espace de travail) pour les tableaux `Pod`. `t3dd_geometry` dépend de `t3dd_math`, `t3dd_base`, `t3dd_collections`, `bytemuck`.

**Le découpeur en paquets** (DEC-102, DEC-146) :

| Besoin du moteur (et le chantier où il arrive) | Notre découpeur (Rust) | meshoptimizer 1.0 (par `meshopt` 0.7.0) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------------------------|-------------------------------------------|-----------------------------------------------|
| paquets bornés, sphère, cône (P3) | à écrire | offert | — |
| grille de quantification propre au maillage, sans fissure (P3) | à écrire, à nous | absent sous cette forme | — |
| en-tête au format figé, champs de P10 (P3) | à nous | absent | une conversion après coup |
| simplification avec nos règles d'erreur (minces, monotonie, P3 et P4) | à écrire (DEC-146) | offert sans nos règles | nos règles autour de leur simplificateur, en C++ appelé : écarté par DEC-146 et « tout en Rust » |
| construction parallèle, déterministe sur toutes les plateformes (P4) | à nous | à vérifier | — |

DEC-146 a tranché : **à nous**, meshoptimizer comme étalon. `meshopt` n'entre que dans le banc
`bench/geometrie-paquets` (outil de mesure, jamais une dépendance d'une crate du moteur ; la pile
imposée le nomme, `docs/regles/04-stack-imposee.md`).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `bytemuck` | exigence 1.24.0 de l'espace de travail ; 1.25.2 résolue dans `Cargo.lock` (lu le 2026-12-11) | celles de l'espace de travail : `derive`, `extern_crate_alloc`, `zeroable_atomics` | Zlib OR Apache-2.0 OR MIT | `bytemuck_derive` 1.12.1 (Zlib OR Apache-2.0 OR MIT ; ses macros tirent `proc-macro2`, `quote`, `syn`, MIT OR Apache-2.0, et `unicode-ident`, avec Unicode-3.0) | admise (déjà) |
| `meshopt` (banc seulement) | 0.7.0 (crates.io, publiée le 2026-10-17, lue le 2026-12-11) | défaut ; `bindgen` (facultative) **non** activée | MIT OR Apache-2.0 | `bitflags` 2 (MIT OR Apache-2.0), `float-cmp` 0.10 (MIT), `thiserror` 2 (MIT OR Apache-2.0, et sa chaîne de macros : `proc-macro2`, `quote`, `syn` MIT OR Apache-2.0, `unicode-ident` MIT OR Apache-2.0 et Unicode-3.0), `cc` 1 à la construction (MIT OR Apache-2.0, et `shlex`, `find-msvc-tools`, MIT OR Apache-2.0) ; le code C++ de meshoptimizer, MIT | toutes dans la liste blanche : admise, à l'outil du banc |
| `lz4_flex` (amendement 3) | 0.14.2 (lue le 2026-12-14) | `std`, `safe-encode`, `safe-decode`, `checked-decode`, sans les options par défaut | MIT | aucune dépendance tirée | admise ; écart à la stack déclaré (§13.1) |
| `ruzstd` (amendement 3) | 0.9.1 (lue le 2026-12-14) | `std`, sans les options par défaut | MIT | aucune dépendance tirée | admise ; écart à la stack déclaré (§13.1) |

La chaîne de `cc` et de `thiserror` a été lue sur crates.io pour leurs versions courantes ; le
`cargo deny` de l'espace de travail la refait au lot qui ajoute le banc.

### Frontières non Rust

Aucune. Le renderer n'appelle que l'API sûre de `t3dd_gpu` ; les shaders sont en Slang, compilés par
`shaders-et-pipelines.md`. `meshopt` (banc seulement) contient des appels au C++ de meshoptimizer :
il n'est lié à aucune crate du moteur, et vit dans un outil de mesure ; il est fiable parce qu'il est
la liaison de référence de la bibliothèque, publiée par son auteur depuis 2018, et que le banc n'en
tire que des nombres comparés aux nôtres.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Une hiérarchie d'élimination **sur le processeur** (arbre, grille), le reste sur la carte | simple, bien connue ; le moteur étudié en garde une | le processeur paierait par vue et par image ; deux modèles de visibilité (SCN-F4) ; la carte le fait mieux et sans aller-retour |
| Des **commandes de dessin par maillage et par passe, mises en cache**, fusionnées par clé | la barre du moteur étudié (instanciation automatique) | le nombre de dessins croît avec la scène (SCN-F3) ; quatre groupes fixes font mieux, sans cache à invalider (EX-9) |
| **Occlusion par la pyramide de l'image d'avant, reprojetée** (puis seconde passe) | forme répandue, une pyramide gardée sert dès le début de l'image | erreurs de reprojection (Bevy le dit pour la sienne), cas de la caméra qui saute, boîtes à élargir ; la pyramide de l'image courante, après la phase 1, est juste sans heuristique |
| **Requêtes d'occlusion matérielles** | aucune pyramide à construire | lues en retard, apparitions tardives, attentes (SCN-F5) |
| **Une prépasse de profondeur puis une passe de base** (forward ou différé classique) comme chemin principal | simple, compatible avec l'anticrénelage par échantillons | la géométrie tramée deux fois (SHG-F5) ; un shading par objet et par matière ; le tampon de visibilité tranche une fois ; le chemin « G-buffer en tuile » reste mesuré par `eclairage.md` pour les cartes à tuiles |
| **Les shaders de maillage par défaut** partout où ils existent | voie « moderne » | non présumés gagnants (T-RND-2, DEC-158) ; lancement indirect absent sur Apple8 ; mauvaises performances signalées sur M1 ; la table mesurée décide |
| **Les graphes de travail** comme cœur de la génération des dessins | tout sur la carte, sans retour | absents de Metal, coût d'exécution à amortir (NVIDIA) ; T-NON-8 ; inutiles quand les dessins sont fixes et peu nombreux |
| **Tampon de visibilité empaqueté de 64 bits par défaut** | une seule écriture, la forme du tramage logiciel | un atomique dans le fragment coupe l'élimination des surfaces cachées des cartes à tuiles ; absent d'iOS avant Apple9 et du navigateur ; écrit et mesuré, pris s'il gagne (§3.14) |
| **Un état affiché unique par instance, calculé une fois par image** | une interpolation par instance, lue par toutes les vues | deux sorties à des cadences différentes ne montrent pas le même instant ; il serait faux pour l'une ; chaque vue interpole à son τ, sur les seuls mobiles visibles (§3.6) |
| **L'état de vue en importations du module** (bits, niveaux retenus) | le module garde lui-même ses tampons | une passe qui écrit une importation n'est jamais sautée par le graphe (le second passage de `render-graph.md` §3.13) : la vue immobile coûterait encore ; en historiques du graphe, elle ne coûte rien (§3.17) |
| **Deux états (précédent, dernier) pour toutes les instances** | simple, aucune réserve | double la mémoire des placements pour des instances qui ne bougent pas ; la réserve des mobiles ne coûte qu'au mouvement |
| **Interpoler sur le processeur** et envoyer les transformations à chaque image | pas de passe de carte | décidé contre par `frame.md` §3.9 (18 Gio/s à 10⁶ mobiles) ; le seuil d'une petite population se mesure (`bench/rendu-mobiles`) |
| **L'indice d'instance attribué par la simulation** (une place écrite dans un composant d'exécution, lue par l'extraction de `frame.md`) | l'enregistrement porterait la place directement | couple la publication de `frame.md` au rendu ; les autres consommateurs (lumières) voudraient chacun la leur ; la table entité → place sur la carte coûte une lecture de 4 octets par enregistrement |
| **Une contribution au graphe par module** (géométrie, matières, lumière séparées) | modules indépendants | une contribution ne nomme pas les ressources d'une autre (`render-graph.md` §3.6) ; il faudrait un nommage entre contributions, que le graphe n'a pas ; les sections d'une contribution par sortie le font sans amender le graphe |
| **Reconstruire une hiérarchie de boîtes sur la carte à chaque image** | toujours fraîche, aucun rangement au processeur | coûte à chaque image même quand rien ne bouge (D16) ; nos blocs se recalent seulement quand une instance immobile bouge |
| **meshoptimizer comme dépendance du moteur** pour les paquets | éprouvé, rapide | écarté par DEC-146 (à nous, en Rust) et par la règle « tout en Rust » ; il reste l'étalon du banc |
| **Un niveau de détail choisi sur le processeur** | simple à déboguer | demanderait de connaître la distance à chaque image, donc un parcours ; la carte le fait au test de l'instance |
| **Un fondu tramé des niveaux actif par défaut** | moins de saut visible sans agrandisseur | coûte les deux niveaux pendant le fondu ; sous le pixel, le saut se cache ; mesuré par `object-detail`, allumable |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-S1 1 M d'instances, 10 k maillages | 10⁶ instances de 10⁴ maillages générés (`render.mesh.register` avec générateur), une vue, définition et réglages figés dans la fiche ; images par seconde moyennes et au 1 % le plus lent ; temps processeur des nœuds du rendu ; temps de la carte par passe | `bench/rendu-1m-instances` | ≥ 60 images par seconde (brief) ; **cible proposée 120** (le double, DEC-069) ; processeur ≤ 50 µs par image plus 5 µs par vue |
| C-5 scène immobile | une vraie scène (`cmp-objets-dynamiques` à l'arrêt, puis une ville de `scale-render`), caméra immobile, puis caméra seule qui bouge | `bench/scene-immobile-gpu` | immobile : **zéro passe de la vue soumise**, temps de carte de la vue nul ; caméra seule : zéro octet envoyé, processeur constant |
| C-10 avance sur Unreal | scènes CMP-1 (objets dynamiques) et CMP-2 (géométrie massive, **en deux scènes** : « beaucoup d'instances de maillages moyens » et « un énorme maillage », §13.2) reconstruites des deux côtés, la fiche disant si la géométrie virtualisée d'Unreal est allumée, mêmes fonctions de rendu (ni ombres, ni ciel, ni post-traitement en P3), Unreal dans son meilleur réglage raisonnable ; lancé par le mainteneur côté Unreal (DEC-068) | `bench/cmp-objets-dynamiques`, `bench/cmp-geometrie-massive` | plancher : plus d'images par seconde, en moyenne et sur le 1 % le plus lent ; cible : le double ; captures côte à côte publiées (C-11 non mesuré en P3, DEC-074) |
| C-2 zéro allocation | allocateur qui compte, 10⁴ mouvements et 10³ ajouts par image dans la marge, quatre vues | `image_allocates_nothing_once_warm` | 0 |
| C-3 zéro compilation | compteur `on_demand` de `gpu.md` après le chargement, sur tous les bancs | `render_creates_no_pipeline_after_load` | 0 |
| C-6, C-7 | les bancs de `presentation.md` avec une vraie scène du renderer | `bench/pacing`, `bench/latence` | seuils de `presentation.md` |
| C-8, C-9 | annuaire des commandes et des réglages | contrôles de `commandes.md` et `reglages.md` | 100 % |
| D7 : dessins constants | 10³ à 10⁶ instances, 1 à 10⁴ maillages | `draw_count_does_not_grow_with_the_scene` | au plus 4 dessins par vue et par phase |
| D16 : un mouvement, un enregistrement | une instance déplacée parmi 10⁵ | `one_moved_instance_among_100k_sends_one_record` | 64 octets envoyés |
| Occlusion juste | mille poses tirées au hasard dans `scale-render` ; tampon de visibilité avec et sans occlusion | `occlusion_never_loses_a_visible_meshlet` | identiques au pixel |
| Chemins de tramage, stockage de la visibilité, forme de l'occlusion | `instances`, `indices`, `mesh` direct ; deux plans contre empaqueté ; deux phases contre une ; 10³ à 10⁶ objets | `bench/rendu-chemins`, `bench/rendu-occlusion` (parties de B-GPU-6, B1 de l'étude du rendu, B3 de l'étude des matières) | DEC-130 : la plus rapide au-delà du bruit entre dans la table |
| Interpolation sur la carte | 10³ à 10⁶ mobiles : temps de la carte, mémoire, seuil où le processeur gagnerait | `bench/rendu-mobiles` | publié ; le seuil, s'il existe, devient la règle de `frame.interpolation.render_path = auto` |
| Découpeur | notre découpeur contre meshoptimizer 1.0 : temps de construction, remplissage, sphères et cônes, efficacité de l'élimination sur la carte | `bench/geometrie-paquets` | notre découpeur au moins aussi bon au-delà du bruit, sinon défaut à corriger (DEC-130) |
| Tramage logiciel contre matériel des micro-triangles (préparation de P10) | sur la machine de mesure : des paquets de triangles d'un pixel tramés par le matériel et par un calcul à maximum atomique de 64 bits (Apple8, macOS), avec le compteur de rendus partiels d'Apple ; banc préparatoire d'appels de la plateforme seulement, écrit par un agent de mesures | `bench/prep-tramage-micro` | publié ; dit si CMP-2 sera borné par le tramage ici |
| Vue de l'éditeur (DEC-039) | éditeur ouvert en plein écran sur l'écran du mainteneur, vue 3D sur le renderer | `bench/editeur-vue-3d` (de `editeur.md`) | DEC-039 tenu ; un panneau qui change : zéro passe de la vue |

**Essais unitaires et d'intégration**, par lot (le lot qui les écrit est au §14) :

- `rendu-L1` (la première image, court) : `render_without_views_costs_one_word_per_image` ;
  `one_moved_instance_among_100k_sends_one_record` ; `image_allocates_nothing_once_warm` ;
  `burst_beyond_headroom_loses_nothing` ; `add_and_remove_in_one_step_never_enters` ;
  `slot_is_not_reused_while_the_gpu_reads_it` ; `mesh_pending_draws_nothing_and_counts` ;
  `two_instances_share_one_mesh` ; `relative_position_is_millimetric_at_1e7_m` ;
  `camera_is_read_by_address_in_every_pass` ; `failed_section_hook_keeps_the_view` ;
  `stale_view_id_is_refused` ; `render_image_never_waits_on_the_gpu` ;
  `transform_record_layout_matches_its_shader_mirror` ; `shared_structs_match_their_slang_source` ;
  `render_creates_no_pipeline_after_load` ; `first_image_matches_the_reference_rasterizer` (une scène de
  formes de base, tramée aussi par un tramage de référence sur le processeur dans l'essai : même
  objet à chaque pixel, hors arêtes) ; `extent_change_under_capacity_recompiles_nothing` ;
  `view_image_change_requests_a_redraw_without_dirtying_the_ui` ;
  `plain_light_is_declared_only_without_the_lighting_module` ; `scene_memory_is_its_arrays` ; `visible_overflow_is_counted_and_said` ;
  `double_sided_surface_draws_one_sided_and_counts` ;
  **pour deux sorties à des instants différents** : `two_outputs_at_different_instants_each_show_their_own` (deux sorties d'un même appareil,
  deux τ différents : chacune montre son instant, la scène n'applique chaque pas qu'une fois) et
  `a_step_is_applied_once_per_device` ; **pour les disparitions et les publications complètes** : `vanished_instance_stops_drawing`,
  `vanished_then_reborn_index_takes_a_new_slot`, `complete_publication_replaces_without_interpolating`,
  `complete_channel_publication_drops_absent_instances`, `cpu_membership_change_does_not_make_a_mover`,
  `added_mesh_on_a_still_entity_gets_its_placement`.
  **Où tournent ces essais** (M7) : le backend de référence de `gpu.md` exécute les bandes (copies,
  effacements, remplissages, arguments indirects) **mais aucun shader** ; tout essai qui lit une image ou
  un résultat de la carte tourne donc **sur Metal seulement** (et sur Vulkan et Direct3D 12 en CI quand
  leurs réalisations existent). **Sur la référence et sur Metal** : ce qui se joue sur le processeur ou
  dans la forme des bandes : `render_without_views_costs_one_word_per_image`,
  `one_moved_instance_among_100k_sends_one_record` (octets écrits dans l'anneau d'envoi),
  `image_allocates_nothing_once_warm`, `burst_beyond_headroom_loses_nothing`,
  `add_and_remove_in_one_step_never_enters`, `slot_is_not_reused_while_the_gpu_reads_it`,
  `mesh_pending_draws_nothing_and_counts`, `two_instances_share_one_mesh`, `failed_section_hook_keeps_the_view`,
  `stale_view_id_is_refused`, `render_image_never_waits_on_the_gpu`, `transform_record_layout_matches_its_shader_mirror`,
  `shared_structs_match_their_slang_source`, `render_creates_no_pipeline_after_load` (compte des
  créations), `extent_change_under_capacity_recompiles_nothing`,
  `view_image_change_requests_a_redraw_without_dirtying_the_ui`,
  `plain_light_is_declared_only_without_the_lighting_module`, `scene_memory_is_its_arrays`,
  `a_step_is_applied_once_per_device`, `vanished_then_reborn_index_takes_a_new_slot`,
  `complete_channel_publication_drops_absent_instances`, `cpu_membership_change_does_not_make_a_mover`,
  `added_mesh_on_a_still_entity_gets_its_placement`. **Sur Metal seulement** (une image ou un résultat
  de shader est lu) : `first_image_matches_the_reference_rasterizer`,
  `relative_position_is_millimetric_at_1e7_m`, `camera_is_read_by_address_in_every_pass` (le bloc relu
  par chaque passe), `double_sided_surface_draws_one_sided_and_counts`,
  `two_outputs_at_different_instants_each_show_their_own`, `vanished_instance_stops_drawing`,
  `complete_publication_replaces_without_interpolating`, `visible_overflow_is_counted_and_said`. La
  même règle vaut pour les lots suivants : un essai qui lit une image est marqué « carte » et ne tourne
  que sur une réalisation.
- `rendu-L2` (le socle complet) : `still_view_submits_none_of_its_passes` ;
  `draw_count_does_not_grow_with_the_scene` ; `opaque_one_and_two_sided_groups_sort_in_order` ;
  `meshlet_cull_balances_an_instance_with_many_meshlets` (un maillage de 10⁴ paquets parmi des petits :
  même liste visible que la forme du premier lot) ; `backface_cone_and_small_meshlet_never_drop_a_covered_pixel` ;
  **interrupteurs** : `a_still_view_is_switched_off_by_processor_facts_only` (aucun interrupteur ne lit
  un compte de la carte), `view_histories_do_not_advance_while_the_view_is_off` ; la table de politique :
  `unmeasured_policy_row_says_so`.
- `rendu-tardif` : `late_presented_instance_reads_the_late_block`, `late_out_returns_to_interpolation`.
- `geometrie-L1` : `meshlets_respect_their_limits` ; `quantized_positions_hold_the_requested_precision` ;
  `shared_vertices_quantize_identically` (aucune fissure) ; `oversized_meshlet_is_split_or_its_grid_coarsened` ; `bounds_and_cones_are_conservative` ;
  `built_mesh_bytes_are_upload_ready` ; `build_is_deterministic_across_threads` ; une forme de base de
  chaque sorte.
- `rendu-mobiles` : `gpu_and_cpu_interpolation_agree` (la règle de `frame.md` et l'interpolateur du processeur, au même τ) ; `interpolation_matches_the_cpu_rule` (la règle de `frame.md`, vérité calculée) ;
  `teleport_does_not_interpolate` ; `mover_pool_full_snaps_and_counts` ; `still_instances_cost_no_mover` ;
  `velocity_is_written_for_every_pixel` ; `sheared_instance_draws_its_exact_matrix`.
- `rendu-occlusion` : `occlusion_never_loses_a_visible_meshlet` ; `camera_cut_stays_correct` ;
  `pyramid_is_conservative_on_odd_sizes` ; `subpixel_meshlet_never_hides_a_covered_sample` ;
  `single_phase_shape_gives_the_same_image` ; `lod_change_voids_the_meshlet_bits_for_one_image`.
- `rendu-blocs` : `moved_still_instance_is_culled_correctly_in_the_same_image` ;
  `ranging_never_waits_on_the_gpu` ; `every_instance_goes_through_the_same_cull`.
- `rendu-niveaux` et `geometrie-niveaux` : `lod_error_uses_the_largest_scale_axis` ;
  `lod_is_stable_under_camera_oscillation` ; `forced_lod_wins_at_every_scope` ;
  `error_is_monotone_or_refused` ; `meshlet_hierarchy_matches_its_reference` (amendement 3) (`geometrie-hierarchie`, contre `clusterlod` dans le banc) ; le corpus des cas minces et dégénérés de Trillion3D (EX-36 de son
  étude) ; `overflow_never_leaves_a_hole` ; `overflow_coarsening_releases_with_its_margin`.
- `rendu-chemins` : `all_raster_paths_give_the_same_visibility` ; `opaque_groups_are_drawn_before_masked_ones` ; `visibility_contract_is_one`
  (deux plans et empaqueté lus de même) ; `mesh_path_blocked_without_capability_is_said`.
- `rendu-vues`, `rendu-xr`, `rendu-ids`, `rendu-aides`, `rendu-diagnostic` : les essais nommés à leur
  ligne du §14.

**Exemple exécutable** : `examples/p3-scene`, une scène dense (formes de base et maillages générés,
objets qui bougent, deux vues), pilotée tout entière par commandes (le brief).

**Modules au choix (DEC-101)** : `render_without_views_costs_one_word_per_image` ; pour `render_ids`,
`render_diag`, `render_xr` : `off_module_declares_no_pass_and_no_setting` ; le poids d'un jeu livré
avec et sans `render` (la taille du binaire de `examples/p3-scene` contre un hôte sans rendu) est
publié au rapport de P3.

**La géométrie dense (amendement 3, point 12).** Les essais sont aux lignes des lots du point 10.
`cut_covers_each_surface_once` compare à une coupe de référence calculée par le processeur, **dans les
essais seulement**. **Bancs** :
- `bench/geometrie-hierarchie` : construction, contre `clusterlod` ;
- `bench/geometrie-compacte` : octets en mémoire et sur disque, en 16 et 10 bits, contre le §3.7, les
  bandes optimales, DGF et les codecs de meshoptimizer 1.1 ; débit de décodage par cœur ;
- `bench/prep-tramage-micro` : circuit contre calcul ;
- `bench/rendu-dense` (neuf), **sur chaque plateforme disponible** (la machine de mesure d'abord ; les
  autres dès qu'une machine les mesure, DEC-148) : temps de la carte par passe ; tours, arité,
  regroupement ; par tours contre fils persistants (permis partout, sauf sous WebGPU) ; listes de rejet avec et sans,
  part employée ; format contre §3.7 et option à 10 bits ; coût de lecture par chemin de tramage ;
  triangles tramés contre le choix objet par objet ; effacement ; lecture double ; marge ; **résidence** :
  mémoire résidente en fonction de la règle par pixel et de `normal_error_weight`, octets lus,
  **vitesse d'arrivée du détail** après des sauts, avec et sans anticipation, débit par chemin de
  lecture ; **fidélité** : écart FLIP (Andersson et al., NVIDIA, 2020, outil du banc, licence lue au
  lot) à la référence unique, stabilité sous la mire `fine-detail-flicker`, fondu avec et sans ;
- `bench/cmp-geometrie-massive` : CMP-2, comparé au moteur étudié (point 10).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| **Le tampon de visibilité est stocké en deux plans en P3** (profondeur du matériel et charge de 32 bits), alors que T-RND-3 dit « 64 bits avec un plan B en deux écritures de 32 » : le **contrat** est de 64 bits, la forme empaquetée est écrite et mesurée, la table la prend si elle gagne (§3.14) ; Apple recommande lui-même la première passe légère d'identifiants | aucun si B3 donne raison aux deux plans ; sinon la table bascule, sans changer un lecteur | à la publication de `bench/rendu-chemins` (partie B3) |
| T-RND-4 (grappes de lumières) et T-RND-5 (agrandissement) ne sont pas appliquées ici | aucun : le brief les range dans `eclairage.md` et `upscaling.md` | à leurs designs |
| La découpe (alpha) attend le tableau des paramètres de matière de `eclairage.md` | en P3 avant lui, une surface découpée se trame opaque, comptée | au lot `rendu-decoupe` |
| Les passes qui lisent le bloc de la caméra se réenregistrent à chaque image tant que la racine d'image de `gpu.md` (G1 de `render-graph.md`) n'est pas écrite | quelques microsecondes de processeur par vue et par image quand la caméra bouge | au lot de `gpu.md` qui écrit G1 |
| C-S1 n'est pas visé par les deux premiers lots : il demande les blocs, l'occlusion et les niveaux | `rendu-L2` publie une ligne de base, sans prétendre au seuil | à la fusion de `rendu-blocs`, `rendu-occlusion` et `rendu-niveaux` |
| **Le premier lot ne saute pas encore les passes d'une vue immobile** (D16, EX-1) : ce design le garde court, pour l'image tôt que DEC-316 demande | une vue refait ses passes à chaque image que sa sortie demande ; une sortie au repos ne demande rien ; compté | à `rendu-L2`, qui est sur le chemin de la vue 3D de l'éditeur (§14.1) |
| Le premier lot a **un seul groupe de tramage** (opaque, une face) et **une répartition des paquets par instance** | une surface « deux faces » perd sa face arrière, comptée ; une instance de beaucoup de paquets s'élimine moins vite (§3.10) | à `rendu-L2` |
| Le premier lot n'élimine les paquets que par le tronc et la distance (ni cône de faces arrière, ni taille) | plus de triangles tramés, image identique | à `rendu-L2` |
| Avant `rendu-niveaux`, la liste visible suit la règle du §3.14 : capacité au total des paquets de la scène, bornée par `B` ; **au-delà de `B`, un débordement fait un trou**, compté et dit | mémoire : 8 octets par paquet de la scène, au plus 256 Mio ; un trou possible sur une scène de plus de 3,4 × 10⁷ paquets en vue (des instances d'un même maillage y suffisent) | à `rendu-niveaux` (réserve grossière, §3.10) |
| **Écart à DEC-069 sur CMP-2 « un énorme maillage »** (question 8, tranchée (a) par l'agent qui conduit, **à revoir par le mainteneur**) : sans hiérarchie continue de paquets avant P10, ce design prévoit de **perdre** face à la géométrie virtualisée du moteur étudié sur cette scène (§13.2), alors que DEC-069 fait d'Unreal le minimum | un plancher de C-10 manqué sur une scène, publié « manqué » avec sa cause ; la scène « beaucoup d'instances de maillages moyens » reste visée | fermé par DEC-319 et l'amendement 3 ; tenu ou manqué selon les planchers de `bench-cmp-massive` |
| La lumière simple n'est ni physique ni complète | une image « vraie » par la géométrie, pas par la lumière ; aucune capture ne s'en sert pour C-11 | au premier lot de `eclairage.md`, qui prend la section ; la lumière simple reste pour un projet sans le module de lumière et en vue de diagnostic (§3.16) |
| La borne de 128 triangles par paquet exclut la taille que conseille AMD (256) | un choix déclaré, comme les hiérarchies publiées ; mesuré de 64 à 128 | à la publication de `bench/rendu-chemins` |
| Le conteneur de la géométrie dense range un bloc de taille variable par groupe, et non des blocs fixes de 64 Kio (T-IO-6) (amendement 3, point 4.8) | aucun : une résidence fine, au grain du groupe ; un bloc de plus de 64 Kio n'est coupé que pour la couche générale | à l'inscription de la décision dans `decisions.md` |
| Sous Apple, une variante de plateforme du conteneur dans le format de la file d'entrées-sorties de Metal, et deux choix de couche hors de la liste de T-IO-6 (amendement 3, point 4.8) | un second format sur disque pour une plateforme | à l'inscription de la décision dans `decisions.md` |
| Deux dépendances hors de la stack, `lz4_flex` et `ruzstd`, en Rust pur, MIT, sans dépendance tirée, codecs que T-IO-6 nomme déjà (amendement 3) | deux crates de plus dans `t3dd_renderer` | quand `t3dd_io` existera, les codecs y passent |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| **CMP-2 contre la géométrie virtualisée du moteur étudié avant P10.** **Ordre de grandeur, calculé** (pas une mesure) : à 4 112 × 2 658 pixels (1,09 × 10⁷ ; pris pour exemple, l'écran de la machine de mesure du moment, jamais une référence, DEC-148), un niveau de détail **par instance** à un pixel d'erreur donne au mieux de l'ordre d'un triangle par pixel couvert, et jusqu'à deux (des niveaux discrets séparés d'un facteur deux), plus ce que l'occlusion laisse ; une scène de **beaucoup d'instances de maillages moyens** (10⁵ instances de 10⁴ triangles, 10⁹ en tout) se ramène donc à de l'ordre de 1 à 3 × 10⁷ triangles tramés ; une scène d'**un énorme maillage** vu de l'intérieur (10⁸ triangles d'un seul tenant) garde son niveau le plus fin pour tout ce qui est près, soit, après le tronc (de l'ordre du quart) et l'occlusion, encore de l'ordre de 10⁷ à 2,5 × 10⁷ triangles, presque tous de la taille du pixel. Si la carte trame de l'ordre de 2 × 10⁹ triangles par seconde (**ordre de grandeur supposé**, qu'Apple ne publie pas), cela fait de 5 à 15 ms pour la première scène et de 5 à 12 ms pour la seconde, où le tramage logiciel des micro-triangles d'une géométrie virtualisée est donné « 3 fois plus rapide que le matériel en moyenne » (Karis) | ce qui le lève : l'amendement 3 (hiérarchie, format, résidence lue du disque, coupe, tramage logiciel) ; restent à mesurer le coût de lecture du format, la vitesse d'arrivée du détail et le débit de chaque chemin de lecture |
| **Le piège de la phase 1 en P10** : les bits de l'image d'avant ne suivent plus quand le niveau se choisit par paquet dans une hiérarchie (Karis) | écrit au §3.10 ; `geometrie-virtualisee.md` choisira entre le test contre la pyramide d'hier et des bits par nœud ; l'état de vue en historiques du graphe ne l'empêche pas |
| La coupure entre les deux phases coûte sur une carte à tuiles (plus de 0,5 ms sur un GPU de casque, Vulkanised 2026) | la table `occlusion_shape` par carte, remplie par `bench/rendu-occlusion` ; repli `single` |
| Le chemin `instances` fait tourner le shader de sommets trois fois par triangle, sans réemploi | les chemins `indices` (cache de sommets du matériel) et `mesh` mesurés ; la table prend le gagnant |
| Le rendu partiel d'Apple (tampon des sommets de la tuile plein) sur les grandes scènes | compteur relevé par `bench/rendu-chemins` et `bench/cmp-geometrie-massive` ; le chemin `instances` écrit peu par sommet |
| La réserve des mobiles déborde dans une rafale (une explosion de 10⁵ objets) | l'instance prend le dernier état (pas d'interpolation le temps d'une image), comptée ; la réserve grandit au point de service ; `bench/rendu-mobiles` donne la règle de capacité |
| **Le chemin de la première image 3D est long** (quatorze lots d'autres designs avant `rendu-L1`, et treize amendements à écrire ; trois lots longs : `graphe-L1`, `shader-L1`, `shader-build-L1`, §14.1) ; trois seulement partent sans le mainteneur ; six attendent la porte de P1 (question 10) et cinq les deux portes, celle de P1 et celle de `shaders-et-pipelines.md` (plus `noyaux-L1`, pour `rendu-L2`) | la question 10 au mainteneur (le chemin avant la porte de P1, recommandé : oui) et la décision 11 (le dessin sous Metal sorti en deux lots courts) ; ce qui peut partir sans le mainteneur part (§14.1) ; le banc `bench/prep-shaders-metal` se lance tout de suite ; le conducteur tient l'ordre du §14.1 dans le plan |
| Une vue éteinte alors qu'une entrée de l'ensemble de verrou arrive entre le plan et la soumission | l'image part avec la vue gardée, une image est aussitôt redemandée : une image de retard, comptée (`render.view_latched_after_off`) ; le fait « aucune entrée de l'ensemble de verrou » de `present` (P-R2) rend le cas rare |
| L'historique de tampon et la règle « une couche n'avance pas quand ses écrivains sont sautés » manquent à `graphe-L1` | demande R-R1 ; d'ici là, l'état de vue tourne à chaque image et la vue n'est pas éteinte (juste, plus coûteux), compté |
| Le rangement des blocs, fait en retard, laisse des blocs gonflés après de grands mouvements d'objets « immobiles » | l'élimination reste juste (recalage dans l'image) ; `render.cull.still_after_steps` et l'indication de mouvement (`Still`, `Moving`) ; les blocs gonflés sont comptés |
| Les bits de paquets coûtent trop de mémoire sur une petite carte | le budget les borne ; une instance sans bits retombe sur le bit d'instance (plus de travail, jamais une erreur) |
| Le tri par comptage et les sommes préfixes dépendent des noyaux communs (`noyaux-L1`) | `rendu-L2` en dépend explicitement (le premier lot s'en passe : un groupe, un compteur atomique, §3.13) ; essais des noyaux comparés au processeur |
| Un interrupteur mal écrit éteint une vue qui a changé | les interrupteurs ne lisent que des faits du processeur listés au §3.17 ; `render_graph.kept.enabled = false` et `render.view.always_on` (diagnostic) pour lever le doute ; chaque passe a son essai avec et sans extinction, images comparées |
| La passe finale de `present` n'a pas de contenu avant P3c : une image linéaire saturerait à l'écran (G1 de la conformité du 2026-12-13) | P-R3 : la passe finale reçoit un premier contenu définitif (tonalité neutre, gamut, fonction de transfert), au lot `present-passe-finale`, dépendance du premier lot (§3.20) ; aucune conversion provisoire dans le renderer |

### 13.3 Ce qui n'a pas pu être vérifié

- **Activision et Frostbite, 2024 à 2026** : aucune publication sur le rendu piloté par la carte
  trouvée (le plus récent d'Activision sur la géométrie est de 2021 ; sa publication de SIGGRAPH 2025
  porte sur la transparence).
- **La présentation d'Ubisoft sur sa géométrie virtualisée** (GDC 2026) : ni support ni vidéo publics ;
  seuls des comptes rendus de presse. **La présentation d'id Software** « Rip & Tear » et les
  diapositives de Hable (SIGGRAPH 2024, taux d'ombrage avec un tampon de visibilité) : résumés seulement ;
  le billet de Microsoft d'avril 2026 sur le taux d'ombrage en calcul a été lu.
- **Le texte complet de la présentation de Remedy** (REAC 2024) : lu par l'extraction du texte des
  diapositives ; les figures ne sont pas lues.
- **Le chiffre de plus de 0,5 ms** (Vulkanised 2026) vaut pour un GPU de casque, pas pour Apple ; la
  règle de l'élimination par triangle vient d'Adreno.
- **Le débit de tramage du M2 Max** et le coût de l'atomique de 64 bits sur Apple8 : aucun chiffre
  public ; l'ordre de grandeur de CMP-2 (§13.2) le suppose, `bench/prep-tramage-micro` le mesure. Le
  comportement de la géométrie virtualisée d'Unreal sur Apple8 : non lu (billet d'Epic illisible).
- **Le blog sur le tampon de visibilité contre le forward sur Apple** est informel, sur WebGPU, non
  relu par des pairs : un indice seulement.
- **La performance des shaders de maillage sur M2 à M5** : aucun chiffre public ; mesurée par
  `bench/rendu-chemins`.
- **L'absence d'état dynamique du sens des faces sous Direct3D 12** et **l'absence de dessin indirect
  à compte écrit par la carte sous WebGPU** : non relues à la date du design ; le design n'en dépend pas.
- **Les formes d'API** que demandent F-R3 (le consommateur des emplacements) et R-R1 (l'historique de
  tampon, l'interrupteur d'auteur) : décrites par leur besoin, à confirmer par les designs qui les
  portent.
- **Les notes complètes de la version 5.8 du moteur étudié** (juin 2026) : lues par l'annonce et par un
  relevé tiers de ses performances (Tom Looman), pas page par page ; rien sur Metal n'y est relevé.
- **La présentation de RE Engine** (REAC 2025) : lue par l'extraction du texte des diapositives ; ses
  figures et ses schémas ne sont pas lus ; les chiffres sont ceux de la PlayStation 5, sans transposition.
- **Bevy 0.19** : sa page ne dit rien de l'occlusion ni de la géométrie virtualisée ; seul le guide de
  migration dit l'occlusion « plus expérimentale », sans chiffre.
- **Le source du moteur étudié** n'a pas été relu pour ce design : la spec suffit à chaque choix
  structurant.

### 13.4 Les choix, tranchés le 2026-12-13 (recommandation en premier)

Le mainteneur, absent la nuit du 2026-12-13 au 14, a délégué la validation de ce design à l'agent qui
conduit (DEC-317). **L'agent qui conduit a tranché chaque question par la recommandation (a)**
(DEC-090) ; ces choix sont consignés ici et dans `docs/plan/ETAT.md`, et le mainteneur peut les
reprendre à son retour. **La question 10 reste posée au mainteneur** : elle porte sur une porte, que
seul le mainteneur franchit. **La question 12** (la tonalité par défaut, P-R3) lui est posée dans le
même questionnaire. **Le mainteneur doit aussi revoir**, même tranchée : la question 8 (une perte
prévue sur la scène « énorme maillage » de CMP-2 sans hiérarchie, écart à DEC-069 inscrit au §13.1).

1. **Comment tester les objets cachés.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : en deux temps dans la même image — ce
   qui était visible d'abord, puis tout le reste contre la profondeur fraîche ; aucun retard, aucune
   apparition tardive, aucune heuristique, juste même quand la caméra saute ; à revoir en P10 avec la
   hiérarchie (le piège est écrit) ; (b) contre la profondeur de l'image d'avant, recalée sur la
   caméra (la forme de la géométrie virtualisée publiée ; Bevy y signale des problèmes de précision).
2. **Comment la première image 3D entre dans l'éditeur** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (DEC-316 demande qu'un premier lot donne
   tôt une image ; ce design le fait court). (a) **Recommandé** : en deux temps. D'abord **par le calibreur** dès la fin de `rendu-L1` :
   une ligne « Première scène du rendu » dans sa liste lance l'exemple `p3-premiere-scene` comme il lance
   l'image d'essai (un programme enfant, dans sa fenêtre ou en volet, piloté par le lien) ; aucun code
   de rendu dans l'éditeur, rien de jetable. Puis **dans la vue 3D même**, au pas 10 d'`editeur.md`
   (`editeur-vue-rendu`), qui attend le pas 9 (l'éditeur affiché par le moteur) et `rendu-L2` ; (b)
   avancer dans la file unique de l'éditeur les pas qui mènent à la vue 3D (8a `editeur-boutons-systeme`,
   8 `editeur-fenetre`, 9 `editeur-affichage`, 10 `editeur-vue-rendu`) devant les pas 5 à 7
   (`editeur-disposition`, `editeur-transactions`, `calibreur-apercu`) : la vraie vue plus tôt, mais le
   pas 8 attend aussi `fenetre-L1` et `frame-accroche-entrees`, le pas 9 `presentation-L3`, le calibreur
   (qui porte la ligne de E-R1) reculerait, et la mire `editor-cadence` se rejouerait sur un chemin neuf ;
   (c) attendre le pas 10 seulement.
3. **Le stockage du tampon de visibilité.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : deux plans par défaut (ce que le
   matériel fait de lui-même, ce qu'Apple recommande, et qui garde l'élimination des surfaces cachées
   sur ses puces), la forme de 64 bits écrite et prise si la mesure la dit plus rapide ; (b) la forme de
   64 bits par défaut là où la carte a les atomiques 64 bits.
4. **Le chemin de tramage avant la mesure.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : le chemin simple (`instances`) par
   défaut, les trois chemins écrits, la table mesurée par carte décide ; (b) les shaders de maillage
   par défaut là où ils existent.
5. **La mémoire du lissage du mouvement.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : une réserve des seuls objets en
   mouvement, avec quelques états datés, et chaque vue lisse à son propre instant (deux fenêtres à des
   cadences différentes montrent chacune le bon instant ; un million d'objets immobiles ne paient
   rien) ; (b) deux états pour tous les objets, un seul instant pour toutes les vues (plus simple,
   environ 100 Mio de plus par million d'objets, faux quand deux fenêtres n'ont pas la même cadence).
6. **Le numéro d'un objet pour la carte.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : l'enregistrement de mouvement garde le
   numéro de l'entité, et le rendu le traduit sur la carte (une lecture de 4 octets) : un même
   enregistrement sert au rendu, aux lumières et aux autres (amendement F-R1 de `frame.md`, une
   phrase) ; (b) la simulation écrit le numéro du rendu dans l'enregistrement.
7. **Comment les modules de rendu partagent une vue.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : le renderer construit une
   contribution par sortie, avec la scène une fois et les sections de chaque vue, où les autres modules
   ajoutent leurs passes, sans amender le graphe de rendu ; (b) chaque module dépose sa propre
   contribution et le graphe apprend à nommer les ressources d'une autre.
8. **La géométrie massive face à Unreal avant P10.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : P3 compare avec des niveaux de
   détail par objet et l'élimination fine, publie CMP-2 tel qu'il est, **en deux scènes**, et prépare
   P10 par trois petits travaux sans risque pour l'image (le banc « tramage logiciel contre matériel »,
   la construction hors ligne de la hiérarchie avec `clusterlod` pour étalon, la fiche en deux
   scènes) ; (b) avancer en P3 la hiérarchie continue de paquets à l'image : plus de chances sur la
   scène « énorme maillage », chantier bien plus long, et la phase 1 de l'occlusion à réécrire.
   **Le mainteneur a pris (b) le 2026-12-14 (DEC-319)** : amendement 3.
9. **Le fondu entre niveaux de détail.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : écrit, éteint par défaut (le saut sous le
   pixel est caché par l'agrandisseur), allumé si la mire le demande ; (b) allumé par défaut.
10. **Question au mainteneur : le chemin de la première image 3D avant la porte de P1** (§14.1). Une
    porte reste au mainteneur : ni l'agent qui conduit ni ce design ne la franchissent. DEC-316 ouvre P3
    pendant la fin de P1 pour « voir le moteur 3D dans l'éditeur au plus vite », mais ne dit pas que le
    code des autres designs passe avant la porte de P1 (`render-graph.md`, DEC-314 : « le code attend la
    porte de P1 » ; `gpu.md`, DEC-241 : seules les crates-frontière partent avant). **La question ne
    porte que sur les lots des autres designs** du chemin : `graphe-L1`, `frame-graphe-remplace`,
    `graphe-sortie`, `present-consommateurs`, `gpu-L5`, `gpu-L7`, et, après la porte de
    `shaders-et-pipelines.md`, `gpu-L6`, `noyaux-L1`, `metal-dessin`, `shader-L1`, `shader-build-L1`,
    `present-passe-finale`. Les lots de ce design (`geometrie-L1`, `rendu-L1`…) n'attendent que sa
    validation (DEC-317) et ces lots ; `metal-pont-dessin` (crate-frontière, DEC-242),
    `frame-consommateurs` (design de P1) et le banc des shaders n'en dépendent pas. (a) **Recommandé :
    oui, comme DEC-258** pour la première fenêtre : ces lots partent dès que leur design ou leur
    amendement est validé et leurs dépendances fusionnées ; la première image arrive dès la fin du
    chemin. (b) Non : ils attendent la porte de P1 ; la première image aussi. (c) Tout à la porte de P2
    (le brief de P3). **En attendant la réponse** : `graphe-L1` **a été lancé par l'agent qui conduit sur
    sa lecture de DEC-316** ; il se code sur sa branche (`lot/graphe-L1`), mais **n'est pas fusionné
    avant la réponse du mainteneur**.
11. **Le dessin sous Metal en premier** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (demande G-R2 à `gpu.md`). Les lots `metal-pont-L2` et `metal-L2`
    portent le dessin avec beaucoup d'autres choses (structures d'accélération, captures, surfaces
    partagées, compteurs…). (a) **Recommandé** : en sortir deux lots courts, `metal-pont-dessin` et
    `metal-dessin` (pipelines de rendu et de calcul, états de profondeur, dessins et lancements directs
    et indirects), qui partent d'abord ; le reste suit sans changer ; (b) garder les lots tels quels :
    la première image attend leur fin.
12. **Question au mainteneur, dans le même questionnaire que la question 10 : l'aspect par défaut de
    toute image avant P3c** (P-R3, §3.20). La passe finale de `present` reçoit un premier contenu, qui
    donne l'aspect de toute image du moteur jusqu'à `image-finale.md`. (a) **Recommandé** : la tonalité
    neutre de Khronos (les couleurs de l'asset à l'identique jusqu'à un seuil, puis les hautes lumières
    comprimées), courbe `neutral` du module `present`, proposée comme point de départ de la base neutre à
    nous qu'écrira `image-finale.md` (T-RND-47) ; en SDR d'abord, le prolongement EDR ensuite ; (b) une
    tonalité « film » (AgX ou ACES) par défaut dès maintenant : plus contrastée, les couleurs de l'asset
    déplacées ; (c) aucune tonalité avant P3c (`none`) : les hautes lumières coupées net.

### 13.5 Questions pour le lecteur de specs

Aucune qui pèse sur un choix. Utiles à la comparaison de P3 : le temps processeur de la visibilité et
des commandes d'Unreal sur les scènes `cmp-*` (ses statistiques, lancées par le mainteneur, DEC-068),
son nombre de dessins par vue, et si sa géométrie virtualisée tourne sur la machine de mesure.

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte jusque-là |
|--------|---------|------------------------|
| `frame.md` | **F-R1** : le champ `instance` de `TransformRecord` reste l'indice de l'entité ; « l'indice dense que le rendu attribue » se fait sur la carte, par la table entité → place du rendu (§3.4) ; une phrase de §3.9 change, aucun code | amendement de `frame.md`, avant `rendu-L1` |
| `frame.md` | **F-R2** : une ligne cisaillée est suivie, dans la même voie, d'un enregistrement linéaire de suite de 64 octets (la matrice 3 × 3 en `f32` et l'entité), drapeau `SHEARED_LINEAR` | amendement, avant `rendu-mobiles` ; d'ici là la décomposition polaire, comptée |
| `frame.md` | **F-R3** : un module peut s'inscrire comme **consommateur des emplacements** : il reçoit, une fois par image et sans attendre ni allouer, les tampons de **ses** canaux et, pour un consommateur de la carte, les voies de placement (voie de tête comprise) des pas que l'image prend, qu'il prend par échange contre des tampons vides de sa réserve et ne rend qu'après le compteur des images en vol, le canal de présentation tardive, l'instant affiché (`DisplayInstant`) et les numéros de pas ; ses canaux suivent la règle de la suite (publication complète à l'ouverture, amendement 21 point 1) | amendement, avant `rendu-L1` ; son code au lot court **`frame-consommateurs`** de `frame.md` (avec F-R1), sur le chemin de la première image 3D (§14.1) |
| `presentation.md` | **F-R3, côté `present`** : la tête du graphe de l'image (`OutputHooks::head`) appelle les consommateurs des emplacements **avant `PlanImageTask`**, pour que les faits du processeur soient à jour quand le plan éteint les passes | amendement, avant `rendu-L1` ; son code au lot court **`present-consommateurs`** de `presentation.md`, après `frame-consommateurs` et `graphe-sortie` (§14.1) |
| `presentation.md` | **P-R1** : la composition (`compose`) reçoit l'image d'une vue linéaire en demi-flottants et lui applique le profil de l'écran, comme à l'image de la sortie ; **tenue par P-R3** (la même passe finale, §3.20) | amendement de `presentation.md`, avec P-R3 |
| `presentation.md` | **P-R3** : un **premier contenu définitif** de la passe finale (§3.13 de `presentation.md`), selon §3.20 de ce design : **jouée dans l'image et copiée** tant que la surface est en `copy` (sous Metal, jusqu'à la part `compose` de `metal-L2`), en `compose` ensuite ; la tonalité neutre de Khronos (constantes publiées) par défaut, courbe `neutral` du module `present`, proposée comme point de départ de la base neutre à nous qu'écrit `image-finale.md` (T-RND-47, DEC-163) ; le réglage `present.final.tone_curve` à `present`, que le module d'image finale soit pris ou non ; l'espace de travail lu du fait `render.working_color_space` (`ColorSpace`, fournisseur `render`, `LinearSrgb` au départ) ; les fonctions de transfert sRGB, linéaire étendu, PQ et HLG écrites, bloquées et dites là où manque l'écran ou le système (DEC-142, DEC-148) ; `sdr` seul avant `presentation-L4`, le prolongement EDR ensuite ; au lot **`present-passe-finale`**, qui reprend de `presentation-L4` la part « passe jouée dans l'image et copiée » et son essai `final_pass_on_copy_writes_the_final_image` (un découpage, rien de retiré, DEC-264 ; la ligne `presentation-L4` perd « le contrat de la passe finale ») ; **validée par le mainteneur**, dans le même questionnaire que la question 10 (question 12 du §13.4 : l'aspect par défaut de toute image avant P3c) | amendement de `presentation.md`, avant `rendu-L1` ; **validation du mainteneur** |
| `reglages.md` | **S-R1** : aujourd'hui un choix est une **énumération fermée** qui dérive `SettingChoice` (`reglages.md` §3, table des types ; `#[proc_macro_derive(SettingChoice)]`, « closed choices ») ; demande : une liste de choix qu'un module qui requiert le module déclarant complète (les courbes de `image-finale.md` dans `present.final.tone_curve`) ; sinon le dire, et `present` déclare la liste entière, les choix d'un module absent bloqués | amendement ou réponse, avant `image-finale.md` (P3c) ; rien n'en dépend avant |
| `presentation.md` | **P-R2** : le nœud du verrou réécrit aussi, dans le bloc `late_placements` du renderer, les entrées des entités de l'ensemble de verrou (adresse et table entité → entrée données par le renderer) ; et `present` publie au plan le fait « aucune entrée de l'ensemble de verrou depuis la frontière » | amendement, avant `rendu-tardif` |
| `render-graph.md` | **R-R1** : (a) un **historique de tampon** (`history` pour un tampon, deux couches) ; (b) une couche d'historique **n'avance pas** à une image où toutes les passes qui écrivent sa couche courante sont sautées ; (c) la forme d'API de l'interrupteur d'une passe facultative (« une passe `optional` que son auteur éteint pour cette image ») si `graphe-L1` ne la donne pas : `PassRecord::is_off(&self, image: &ImageFacts) -> bool`, lu par `PlanImageTask` | amendement, avant `rendu-occlusion` (premier historique) ; d'ici là, aucun état de vue d'une image à l'autre n'existe (`rendu-L1` n'en a pas) |
| `gpu.md` | **G-R2** (question 11 du §13.4) : sortir de `metal-pont-L2` un lot court **`metal-pont-dessin`** : pipelines de rendu et de calcul créés depuis **les octets d'une bibliothèque Metal déjà compilée** (`metallib`), états de profondeur et de gabarit, dessins et lancements directs et indirects à adresse, passe de rendu avec cible de profondeur, **les tables d'arguments de Metal 4 (P179)** qu'ils emploient, et **le contrôle des accès déclarés** (§3.9 de `gpu.md`, DEC-241 : table des enregistrements d'accès, entrée de `submit`, règle et refus), qui reste dans le jeu livré ; et de `metal-L2` un lot court **`metal-dessin`** : pipelines, dessins, lancements, indirect de niveau 1, encodés depuis les bandes. **`metal-pont-dessin` ne dépend ni de G-S3 ni du banc des shaders** : la frontière ne lit ni la forme des types de pipeline de `t3dd_gpu` (G-S3, qui sert `gpu-L6` et `metal-dessin`) ni la chaîne qui produit la bibliothèque (le banc ne choisit que la chaîne, la sortie reste une `metallib`) ; **ses essais tirent leurs shaders de petits sources Slang du dossier des essais, compilés en `metallib` par `slangc` dans l'essai** (aucun shader `.metal` : la règle « Slang ou Rust » d'`AGENTS.md` ; `slangc` est déjà sur la machine, hors du jeu livré ; la cible `metallib` de `slangc` est une des chaînes que mesure `bench/prep-shaders-metal`, sans que l'essai attende sa conclusion). **`metal-dessin` garde toutes les dépendances de `metal-L2` qui portent sur ce qu'il encode** : `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, **`gpu-L5`** (la soumission qui reçoit les accès déclarés des bandes) et **`gpu-L7`** (les portées de temps). `gpu-L5` dépend, pour l'entrée de `submit`, du **premier lot `*-pont-L2` fusionné** (`gpu.md` §14, ligne `gpu-L5`) : **`metal-pont-dessin` remplit cette dépendance** (il porte le contrôle des accès déclarés et l'entrée de `submit`), et `gpu-L5` part après lui ; `gpu-L7` ne dépend que de `gpu-L3`, fusionné. Tous deux relèvent de la porte de P1 (`gpu.md` est un design de P2, pas une crate-frontière : DEC-240, DEC-242) et sont couverts par la question 10 (§14.1) ; ses essais sont ceux de `metal-L2` pour ces parts, `undeclared_direct_access_is_skipped` compris ; **ce qui n'est pas dans ces deux lots reste dans `metal-pont-L2` et `metal-L2`, avec ses essais et ses dépendances : un découpage en lots, rien de retiré** (DEC-264) | amendement de `gpu.md`, avant `metal-pont-dessin` |
| `gpu.md` | **G-R1** : une ligne `subgroup` à la table des capacités (largeur lue, opérations de vote, de somme et de mélange par API) | amendement, avant `rendu-L2` ; d'ici là la compaction passe par la mémoire partagée du groupe |
| `gpu.md` | rappel : **G1, la racine d'image** (demande de `render-graph.md`), pour que les passes qui lisent la caméra se gardent | le lot de `gpu.md` qui l'écrit |
| `eclairage.md` | prendre la section `Lighting` quand son module est pris (la lumière simple, `shade_plain`, n'est alors plus déclarée, §3.16) ; remplir la section `AfterGeometry` (classement des matières, par tuiles ou classes) en lisant le tampon de visibilité par `shaders/surface.slang` ; donner le tableau des paramètres de matière lu par la découpe ; décrire la structure de la frame après la géométrie et ses sections réservées ; le chemin « G-buffer en tuile » mesuré par B2 ; la pré-exposition ; **un taux d'ombrage en calcul** pour l'ombrage des matières (la voie d'id Software, 1 à 2 ms, Microsoft avril 2026), qui sert aussi la fovéation des yeux | son design (P3) |
| `upscaling.md` | le contrat de la vitesse et des masques (§3.15), à la définition de la vue, sans vecteurs de plus basse définition recalés (T-NON-5) ; la gigue dans le bloc de caméra ; le fait « gigue figée » d'une vue convergée (un interrupteur des passes, §3.17) ; ses historiques en historiques du graphe ; la section `Resolve` | son design (P3) |
| `niveaux-de-rendu.md` | une valeur par niveau pour `render.lod.error_px`, `render.lod.bias_eighths`, `render.cull.occlusion`, `render.cull.meshlet_bits_budget_mib` | son design (P3) |
| `editeur.md` | le pas 10 (`editeur-vue-rendu`) dépend de `rendu-L1`, `rendu-L2` (rien n'est refait quand seul un panneau change) et `rendu-aides` (la grille) ; la sélection de P3b passe par `rendu-designation` ; un pas `editeur-rendu-diagnostic` après P3b et `rendu-diagnostic` | amendement d'`editeur.md` au départ du pas 10 |
| `editeur.md`, `mires.md` | **E-R1** (DEC-316, question 2 du §13.4) : une ligne **« Première scène du rendu »** dans la liste du calibreur (`mires.md` amendement 1, le lot `calibreur-apercu`, temps 0 à 4 ; son temps 1, l'image d'essai d'un programme enfant dans un volet, est le prérequis de cette ligne) : elle lance l'exemple `examples/p3-premiere-scene` comme l'image d'essai (un programme enfant, en volet ou dans sa fenêtre, piloté par le lien quand il en ouvre un), grisée avec sa raison tant que l'exemple n'existe pas ou que la carte manque ; le **temps 2b** de `calibreur-apercu`, placé entre son temps 2 (l'image d'essai rendue par Metal) et son temps 3 (qui attend `mires-L3`), dont il ne dépend pas | amendement de `mires.md` (amendement 1) et d'`editeur.md` (pas 7), à la fin de `rendu-L1` |
| `mires.md` | les lots `mires-rendu-echelle` (`scale-render`, avec la partie « loin de l'origine » en image), `mires-rendu-detail` (`object-detail`), `mires-rendu-mouvement` (`motion-reprojection`), `mires-rendu-scintillement` (`fine-detail-flicker`), leurs fichiers nommés par son amendement | amendement de `mires.md` |
| `interface-de-jeu.md` | la forme `ViewImage { bind, timeline }` et `ViewOutputId` (§3.20) ; le texte posé dans le monde passe par son chemin de courbes (T-UI-4), ancré par l'interpolateur du processeur (§3.18) | le lot `ui-dessin-carte` |
| `commandes.md` | le domaine de codes `geometry` de la bibliothèque `t3dd_geometry` (sans module), inscrit à l'annuaire par `geometrie-L1` ; si l'annuaire n'admet que des domaines de module, ses codes deviennent `render.geometry_*` sans autre changement | `geometrie-L1` |
| `core.md` | les modules `render_ids`, `render_diag`, `render_xr` dans la table des modules connus (§3.2), avec leurs hôtes par défaut (§3.2 de ce design) | amendement, au lot de chaque sous-module |
| `animation.md` (P6b) | la passe de skinning déclarée au graphe avant `Geometry`, la table creuse des plages de sommets déformés (actuels et précédents) | son design |
| `ombres.md` (P3c) | lire `SceneChangeLog` et les vues `Shadow` (§3.21) | son design |
| `docs/architecture/crates.md`, `tools/crates.tsv` | `t3dd_renderer` : « GPU-driven renderer: persistent device scene updated by deltas, two-phase meshlet culling on the GPU, visibility buffer, sections of an output's contribution » ; `t3dd_geometry` : « Meshlet building, quantization, level-of-detail chains and offline cluster hierarchy, ours » ; manifeste `kind = "module"` pour `t3dd_renderer`, `kind = "library"` pour `t3dd_geometry` | `rendu-L1`, `geometrie-L1` |
| `gpu.md` | **(a)** la file d'entrées-sorties de Metal dans la frontière : fichiers écrits par son contexte de compression, lectures vers un tampon de la carte, fin lue sans attente (amendement 3, point 14) | amendement de `gpu.md`, avant le chemin Metal de `rendu-flux-geometrie` ; d'ici là, bloqué et dit |
| `gpu.md` | **(b)** la lecture avec décompression par la carte : DirectStorage sous Direct3D 12 ; `VK_EXT_memory_decompression` et `VK_NV_memory_decompression` sous Vulkan, lues comme capacités (amendement 3, point 14) | amendement de `gpu.md`, avant `flux-gdeflate` pour ses chemins de la carte |
| `gpu.md` | **(c)**, facultative : la garantie de progression des fils lue par fabricant sous Direct3D 12 et Vulkan ; elle ne lève que la borne d'attente (amendement 3, point 14) | amendement de `gpu.md`, quand le fabricant la documente |
| `gpu.md` | **(d)** une réserve à plages sans miroir, sous-allouée par l'allocateur de §3.8, sans copie gardée ni envoi de zéros, sa finesse en paramètre, sa place libre lue (amendement 3, point 14) | amendement de `gpu.md`, avant `rendu-hierarchie` |
| `core.md` | la table des modules connus gagne `render_dense`, sous-module de `render`, pris par défaut dans les hôtes « jeu » et « éditeur », jamais par l'hôte « serveur » (amendement 3, point 14) | amendement de `core.md`, au lot `rendu-hierarchie` |

### 13.7 Ce qui changerait si `shaders-et-pipelines.md` changeait

Ce design est écrit contre le brouillon `cdc256433`. S'il change à sa porte :

| Si le brouillon… | Ce qui change ici |
|------------------|-------------------|
| abandonne la variante à branchements | la découpe et le double sens ne peuvent plus se replier sur le groupe opaque à branchements : chaque groupe déclare sa seule variante spécialisée et la matière neutre ; rien d'autre (les groupes sont quatre et connus au chargement) |
| fait compter à C-3 toutes les créations | aucun changement : le renderer demande tout au chargement |
| ne génère plus les structures partagées depuis Slang | chaque structure partagée (`MeshletHeader`, `DrawDelta`, `InstanceRecord`, constantes de vue) reçoit un essai de disposition par champ (`offset_of!`) contre un miroir ; plus fragile, même contrat |
| écarte la règle de déclaration des trois variantes par passe | les passes du renderer déclarent quand même les trois (rien n'interdit d'en déclarer plus) |
| change la chaîne de Metal ou le langage par défaut | aucun changement : les shaders du renderer sont des sources Slang du manifeste |
| refuse l'amendement d'`ordonnanceur.md` (préparation sur les workers de frame) | la préparation des pipelines du renderer (une trentaine) se fait sur la famille de service ; le temps de chargement le dit, rien d'autre |
| retire le refus des cibles qui ne s'accordent pas | les groupes de tramage déclarent leurs cibles exactes ; une erreur se verrait au dessin, pas à la compilation du graphe (moins bien, rien de plus) |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le
même fichier. **Les chemins sont complets** ; `R/` abrège `crates/t3dd_renderer/` et `G/` abrège
`crates/t3dd_geometry/`.

**Les coutures** (la règle de `render-graph.md` §14, nommée ici) : un lot qui suit `rendu-L1`, `rendu-L2` ou
`geometrie-L1` n'écrit dans leurs fichiers que des **lignes nommées à sa ligne du tableau**, dites à
son départ, et rien d'autre :

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules de la crate | `R/src/lib.rs`, `G/src/lib.rs` (L1) | la ligne `mod` de ses modules |
| la chaîne de passes des sections | `R/src/view/sections.rs` (`rendu-L1`) | une ligne par passe ajoutée à une section (§3.9) |
| les ressources et historiques d'une vue | `R/src/view/resources.rs` (`rendu-L1`) | un champ par ressource ou historique ajouté |
| le placement d'une instance pour une vue | `R/shaders/placement.slang` (`rendu-L1`) | une ligne d'appel par source de placement (mobile, tardive) |
| l'application d'un pas | `R/shaders/scene_apply.slang` (`rendu-L1`) | une ligne d'appel (réserve des mobiles, marque de bloc) |
| l'élimination des instances | `R/shaders/cull_instances.slang` (`rendu-L1`) | une ligne d'appel (niveau de détail, blocs) |
| la prise des changements | `R/src/scene/intake.rs` (`rendu-L1`) | une ligne d'appel (présentation tardive) |
| réglages, commandes | `R/src/settings/mod.rs`, `R/src/commands/mod.rs` (`rendu-L1`) | la ligne `mod` ; ses réglages et commandes dans ses fichiers neufs |
| recettes | `R/shaders/manifest.toml` (`rendu-L1`) | ses entrées seulement |
| politique mesurée | `R/src/policy/mod.rs` (`rendu-L2`) | une ligne par valeur ou par clé |
| les interrupteurs des passes | `R/src/view/switches.rs` (`rendu-L2`) | une ligne par passe ajoutée (son fait du processeur, §3.17) |
| les groupes de tramage | `R/src/raster/groups.rs` (`rendu-L2`) | une ligne par groupe ajouté (découpés) |
| manuel | `docs/manual/render.md` (`rendu-L1`), `docs/help/en/rendering/geometry.md` (`geometrie-L1`) | sa section, sous son titre |
| le bloc d'un module (amendement 3) | `R/Cargo.toml` (`rendu-L1`) | le bloc de `render_dense` et son option de compilation (`rendu-hierarchie`) |
| l'envoi d'un maillage construit (amendement 3) | le fichier de l'enregistrement des maillages de `rendu-L1` (nommé à son départ) | une ligne d'appel pour la hiérarchie et la résidence (`rendu-hierarchie`) |
| le tramage du circuit (amendement 3) | le shader de tramage du chemin `instances` de `rendu-L1` (nommé à son départ), `R/shaders/raster_indices.slang`, `R/shaders/raster_mesh.slang` (`rendu-chemins`) | la lecture par `compact.slang`, une ligne chacun (`rendu-hierarchie`) |
| la reconstruction au pixel (amendement 3) | `R/shaders/surface.slang` (`rendu-L1`) | la lecture par `compact.slang` (`rendu-hierarchie`) ; la lecture du plan logiciel (`rendu-tramage-micro`) |
| le test d'occlusion (amendement 3) | `R/shaders/occlusion.slang`, `R/src/cull/occlusion.rs` (`rendu-occlusion`) | le bit de groupe, les listes de rejet, les demandes après le test, une ligne d'appel chacun (`rendu-hierarchie`) |
| la pyramide (amendement 3) | `R/shaders/pyramid.slang` (`rendu-occlusion`) | la lecture du plan logiciel (`rendu-tramage-micro`) |
| la réserve grossière (amendement 3) | `R/src/cull/coarse_reserve.rs` (`rendu-niveaux`) | la source « racines » (`rendu-hierarchie`) |
| le choix du niveau (amendement 3) | `R/shaders/lod.slang` (`rendu-niveaux`) | le renvoi vers la forêt, une ligne (`rendu-hierarchie`) |
| l'élimination des instances (amendement 3) | `R/shaders/cull_instances.slang` (`rendu-L1`, déjà couture) | la semence des racines des arbres de niveau (`rendu-hierarchie`) |
| les modes de diagnostic (amendement 3) | `R/src/diag/mod.rs` (`rendu-diagnostic`) | une ligne par mode, qui renvoie au lot qui le possède, si `rendu-diagnostic` est fusionné ; sinon il les ajoute à son départ |
| la grille et le découpeur (amendement 3) | `G/src/grid.rs`, `G/src/cluster.rs` (`geometrie-L1`) | la borne d'étendue de la disposition, la borne de l'étendue du maillage pour le format serré, l'entrée « région » (`geometrie-hierarchie`) |
| la construction (amendement 3) | `G/src/lib.rs`, `G/src/input.rs`, `G/src/build.rs`, `G/src/built.rs`, `G/src/format.rs`, `G/shaders/meshlet.slang` (`geometrie-L1`) | le module, le champ `hierarchy`, l'appel, l'accesseur, la version, `NO_GROUP` (`geometrie-hierarchie`) ; la disposition `Compact`, les bits 16 à 30 de `displacement_bound`, le sens des champs (`geometrie-compacte`) |
| les paramètres de la hiérarchie (amendement 3) | `G/src/hierarchy/params.rs` (`geometrie-hierarchie`) | `CompactParams` (`geometrie-compacte`) |
| la source des blocs (amendement 3) | `R/src/dense/residency.rs` (`rendu-hierarchie`) | la lecture du disque (`rendu-flux-geometrie`) |

Le second de deux lots qui fusionnent reprend `develop` et accorde ces lignes. `rendu-L1` ne pose
**aucun point d'accroche vide** (aucun code mort) : sans `rendu-L2`, un seul groupe de tramage, aucune
passe éteinte, une répartition des paquets par instance ; sans `rendu-occlusion`, l'élimination n'a
qu'une phase ; sans `rendu-blocs`, toutes les instances sont dans une seule liste ; sans
`rendu-mobiles`, un placement remplace le dernier état ; sans `rendu-niveaux`, la liste visible tient
tous les paquets de la scène. Ce sont des formes justes, non des manques. **Ce que `rendu-L2` remplace**
(l'écriture directe de l'enregistrement de dessin, le lancement d'un groupe par instance) est retiré
dans le même lot, jamais gardé à côté.

**La porte du code** (DEC-317). Le code de ce design attend **sa validation** (STOP-design), que
DEC-317 délègue, pour ce design et cette nuit, à l'agent qui conduit après trois relectures de
conformité ; il n'attend pas la porte de P2 (DEC-316 ouvre P3 pendant la fin de P1, comme DEC-240 l'avait fait pour P2). Les lots des autres
designs du chemin qui relèvent de la porte de P1 attendent **la réponse du mainteneur à la question 10**
du §13.4. Les bancs préparatoires d'appels de la plateforme ou de bibliothèques tierces
(`bench-prep-tramage-micro`, `bench-prep-shaders-metal`) suivent la règle « Mesurer avant la porte »
(`docs/regles/03`).

**L'exception aux coutures de `rendu-L2`.** `rendu-L2` est le seul lot qui **réécrit** (et non complète
d'une ligne) des fichiers de `rendu-L1` : `R/shaders/cull_instances.slang` (la liste des instances par
compteur atomique devient la liste compacte par somme préfixe), `R/shaders/cull_meshlets.slang` (le
lancement d'un groupe par instance devient un fil par paquet, l'écriture directe de l'enregistrement de
dessin est retirée, le cône et la taille s'ajoutent), `R/src/cull/mod.rs` (la préparation des deux
lancements) et `R/src/view/sections.rs` (le tri par groupes entre l'élimination et le tramage). C'est
permis parce qu'aucun autre lot ne part sur ces fichiers avant sa fusion : tous ceux qui les touchent
dépendent de `rendu-L2`. Après lui, la règle des coutures s'applique à nouveau à ces fichiers.

| Lot | Contenu | Fichiers possédés | Lignes hors de ses fichiers (coutures) | Dépend de | Critère de fin |
|-----|---------|-------------------|----------------------------------------|-----------|----------------|
| `geometrie-L1` | **`t3dd_geometry`** : `MeshData`, `BuildParams`, notre découpeur (adjacence et proximité, deux bornes), sphères et cônes, grille de quantification propre au maillage, coupe d'un paquet qui dépasse 16 bits et grille relevée pour un triangle trop grand (§3.7), codage octaédrique, `BuiltMesh` en tableaux `Pod`, les sept formes de base ; l'en-tête de paquet et sa source Slang avec la structure générée ; codes `geometry.*` ; manifeste `kind = "library"` | `G/**` **sauf les fichiers neufs des autres lots** (`G/src/simplify/**`, `G/src/lod.rs`, `G/src/hierarchy/**`, `G/tests/lod.rs`, `G/tests/hierarchy.rs`, `G/tests/corpus/**`) ; `docs/help/en/rendering/geometry.md` | les lignes de la crate dans `tools/crates.tsv` et `docs/architecture/crates.md` | ce design validé ; l'essai de structure générée attend `shader-build-L1` (« en attente » d'ici là) | essais `geometrie-L1` du §12 ; `tools/check.sh` |
| `geometrie-niveaux` | notre simplificateur (quadriques avec attributs, bords verrouillés, parties minces), chaîne de niveaux, monotonie vérifiée, corpus des cas de Trillion3D ; **en plus (amendement 3)** : sommets verrouillés (par position), écart des normales rendu, simplification d'une **région** sur des tableaux locaux | `G/src/simplify/**`, `G/src/lod.rs`, `G/tests/lod.rs`, `G/tests/corpus/**` | `G/src/lib.rs` (mod) ; sa section de `docs/help/en/rendering/geometry.md` | `geometrie-L1` | `error_is_monotone_or_refused` ; le corpus vert ; en plus : `locked_vertices_never_move`, `region_simplification_touches_only_its_region`, `normal_deviation_is_reported` ; un compte : le nombre d'éléments lus et écrits pour simplifier un même groupe est le même dans un maillage de 10⁴ et de 10⁷ triangles (amendement 3) |
| `geometrie-hierarchie` | (amendement 3) **servie à l'image** : regroupement, simplification à bords verrouillés, écart des normales borné, calage, borne des racines, erreurs monotones, sphères emboîtées, `MeshletGroup`, origines, forêt (deux regroupements pour le banc), bornes des sous-arbres, paquets rangés par groupe-enfant, `group` et `NO_GROUP`, version du format, budget, déterminisme ; `shaders/hierarchy.slang` ; son banc contre `clusterlod` | `G/src/hierarchy/**`, `G/shaders/hierarchy.slang`, `G/tests/hierarchy.rs`, `bench/geometrie-hierarchie/**` | voir le point 10 bis ; sa section de `docs/help/en/rendering/geometry.md` | `geometrie-niveaux` | `error_is_monotone_or_refused`, `lod_spheres_nest`, `group_borders_stay_locked`, `root_meshlet_has_no_group`, l'essai de `tests/build.rs` (`group` à 0) vert, `hierarchy_build_is_deterministic`, `build_stays_under_its_budget`, `meshlet_hierarchy_matches_its_reference` ; **banc** : à erreur égale, autant de triangles que `clusterlod` ou moins ; temps de construction dans le bruit ou meilleur, à 10⁶, 10⁷ et 10⁸ triangles |
| `bench-geometrie-paquets` | `bench/geometrie-paquets` : notre découpeur contre meshoptimizer 1.0 (par `meshopt` 0.7.0, outil du banc), temps, remplissage, bornes ; l'efficacité de l'élimination sur la carte quand `rendu-L1` est là | `bench/geometrie-paquets/**` | — | `geometrie-L1` ; la partie « sur la carte » après `rendu-L1` | fiche, commande, résultat versé (agent de mesures) |
| `bench-prep-tramage-micro` | banc préparatoire : tramage logiciel (maximum atomique de 64 bits) contre matériel de triangles d'un pixel sur la machine de mesure, compteur de rendus partiels ; par l'interface sûre de `t3dd_metal_bridge`, appels de la plateforme seulement ; **en plus** : la chaîne `slangc` → `metallib` compile un maximum atomique de 64 bits et le plan B ; le croisement qui fixe `micro_max_px` (amendement 3) | `bench/prep-tramage-micro/**` | — | `metal-pont-dessin`, `gpu-L7`, `metal-L2` (l'heure de la carte, absente de `metal-pont-dessin`) (amendement 3) | fiche, commande, résultat versé (agent de mesures) |
| `rendu-L1` | **La première image 3D** (DEC-316, court). Le module `render` (manifeste, installation, point de service, ses réglages) ; `RenderedMesh` (le composant entier ; formes de base et maillages nommés ; un asset est « non chargé » avant P4) ; l'extraction, les canaux `DrawDelta` et `AddedPlacement`, la publication complète ; `SceneIntake` (consommateur des emplacements, idempotent par le numéro de pas ; `VANISHED`, `CPU_*`, pas complets) ; la passe découpable `scene_upload` ; la scène de la carte (places, quarantaine, table entité → place, fiches fixes, places d'attente, croissance par blocs) ; les maillages (construction en fond, réserve de géométrie, résidence par maillage) ; une contribution par sortie, la section de la scène une fois, les sections des vues et `SectionHook` ; les vues `Main` et `Editor` en perspective et orthographique, les blocs de caméra, `view_setup` ; `scene_apply` (un placement remplace le dernier état) ; l'élimination en une phase : instances (tronc, distance, calques) par compteur atomique, puis paquets (tronc) en un groupe par instance visible (§3.10, « Au premier lot ») ; **un** groupe de tramage, opaque à une face, dont la passe des paquets écrit elle-même l'enregistrement du dessin indirect (§3.13, « Au premier lot ») ; le chemin `instances` ; le tampon de visibilité en deux plans ; `R/shaders/surface.slang` ; la lumière simple `shade_plain` (§3.16) ; la sortie de vue (`keeps_output`, `ViewImage`, demande d'image) ; commandes `render.status`, `scene.get`, `mesh.list`, `view.list`, `view.get`, `view.open`, `view.close`, `view.set`, `cull.stats` (phase unique) ; **l'exemple `examples/p3-premiere-scene`** : une fenêtre, un sol et une vingtaine de formes de base de couleurs différentes, le soleil et le ciel de la lumière simple, une caméra qui tourne autour quand on le demande, tout par commandes (`render.view.set`, `entity.*`, `component.set`, `setting.set render.plain_light.*`) et lançable sans fenêtre (capture) | `R/**` **sauf les fichiers neufs des autres lots**, nommés à leur ligne ; `docs/manual/render.md` ; `examples/p3-premiere-scene/**` | les lignes de la crate dans `tools/crates.tsv` et `docs/architecture/crates.md` ; le membre de l'exemple au `Cargo.toml` racine ; **par exception de fichier nommée** : la ligne du fait `render.working_color_space` dans `KNOWN_FACTS` (`crates/t3dd_settings/src/fact.rs`) | ce design validé (DEC-317) ; `geometrie-L1` ; `graphe-L1`, `frame-graphe-remplace`, `graphe-sortie` ; `gpu-L6`, `metal-pont-dessin`, `metal-dessin` (demande G-R2) ; `shader-L1`, `shader-build-L1` ; `frame-consommateurs`, `present-consommateurs` (F-R1, F-R3) ; `present-passe-finale` (P-R1, P-R3) ; le tout dans l'ordre du §14.1 | essais `rendu-L1` du §12 (sorties à deux instants, disparitions et publications complètes compris) sur le backend de référence et sur Metal ; **`examples/p3-premiere-scene` montre sur la machine de mesure, dans sa fenêtre, les formes à leur place, vues par la caméra, éclairées par la lumière simple, et sa capture égale le tramage de référence de l'essai** (la capture : la commande `gpu.texture.export` de `gpu-L3`, en PNG, sur la couleur exportée de la vue, lue en différé par l'anneau de lecture de `gpu.md` §3.13 ; et, pour l'image à l'écran, `gpu.surface.export`) ; la caméra déplacée par commande montre la scène sous l'angle demandé ; `image_allocates_nothing_once_warm` ; `tools/check.sh` |
| `rendu-L2` | **Le socle complet.** Les faits du processeur et les interrupteurs de toutes les passes (§3.17) ; le groupe opaque à deux faces, le tri par comptage par groupe et l'encodage des dessins par le noyau commun (§3.13) ; la répartition des paquets par somme préfixe et recherche dichotomique (§3.10) ; le cône de faces arrière et la taille des paquets ; la table `RenderPolicy` (structure, lignes « non mesuré ») ; commandes `render.instance.list`, `instance.get`, `mesh.get`, `mesh.register`, `mesh.unregister`, `scene.trim`, `stats.read`, `policy.list`, `policy.set` ; **le banc de base `bench/rendu-1m-instances`** (écrit ici, relancé sans être modifié par les lots suivants) | `R/src/view/switches.rs`, `R/src/raster/groups.rs`, `R/src/cull/meshlet_spread.rs`, `R/src/policy/mod.rs`, `R/src/commands/instances.rs` (avec `scene.trim`), `R/src/commands/mesh_edit.rs`, `R/src/commands/stats.rs`, `R/src/commands/policy.rs`, `R/shaders/sort_groups.slang`, `R/shaders/cull_fine.slang`, `R/tests/socle.rs`, `bench/rendu-1m-instances/**` (neufs) | `R/src/lib.rs` ; `R/src/commands/mod.rs`, `R/src/settings/mod.rs` ; manifeste ; manuel ; **réécrits par l'exception aux coutures** (ci-dessus) : `R/shaders/cull_instances.slang`, `R/shaders/cull_meshlets.slang`, `R/src/cull/mod.rs`, `R/src/view/sections.rs` | `rendu-L1` ; `noyaux-L1` ; G-R1 (sinon la compaction par la mémoire partagée du groupe) ; R-R1 (c) si `graphe-L1` ne donne pas l'interrupteur d'auteur | essais `rendu-L2` du §12 ; `still_view_submits_none_of_its_passes` ; `bench/rendu-1m-instances` lancé une fois, ligne de base versée |
| `rendu-aides` | les dessins d'aide (§3.18) et la grille analytique ; commandes `render.helpers.draw`, `render.helpers.clear` | `R/src/helpers/**`, `R/shaders/helpers.slang`, `R/shaders/grid.slang`, `R/tests/helpers.rs` | `R/src/lib.rs` ; `R/src/view/sections.rs` (section `Helpers`) ; `R/src/commands/mod.rs`, `R/src/settings/mod.rs` ; manifeste ; manuel | `rendu-L2` | `unchanged_helper_batch_keeps_its_tape` ; la grille capturée égale à celle de la vue provisoire de l'éditeur (DEC-284) |
| `editeur-vue-rendu` (file unique de l'éditeur, pas 10 d'`editeur.md`) | la vue 3D sur le renderer, la grille et les poignées en aides, la vue provisoire retirée | ceux d'`editeur.md` pas 10 | — | `rendu-L2`, `rendu-aides` | ceux d'`editeur.md` pas 10 (DEC-039, `editor-cadence`) |
| `rendu-mobiles` | la réserve des mobiles à K états datés, l'interpolation à τ de chaque vue, la vitesse universelle et ses masques réservés, l'historique « τ et matrices d'avant » de la vue, la table creuse des matrices cisaillées (après F-R2) ; `bench/rendu-mobiles` | `R/src/scene/movers.rs`, `R/src/passes/velocity.rs`, `R/shaders/movers.slang`, `R/shaders/velocity.slang`, `R/tests/movers.rs`, `bench/rendu-mobiles/**` | `R/src/lib.rs` ; `R/shaders/scene_apply.slang` (appel de la réserve) ; `R/shaders/placement.slang` (source mobile) ; `R/src/view/sections.rs` (`velocity`) ; `R/src/view/resources.rs` (vitesse, historique) ; réglages ; manifeste ; manuel | `rendu-L2` ; R-R1 (historique de tampon) ; F-R2 pour les cisaillés | essais `rendu-mobiles` du §12 ; banc lancé une fois au calme, résultat versé |
| `rendu-tardif` | la présentation tardive (§3.4) : le bloc `late_placements`, la table place → entrée, les drapeaux `LATE_*` | `R/src/scene/late.rs`, `R/shaders/late.slang`, `R/tests/late.rs` | `R/src/scene/intake.rs` (appel) ; `R/shaders/placement.slang` (source tardive) ; réglages ; manuel | `rendu-L2` ; P-R2 | `late_presented_instance_reads_the_late_block`, `late_out_returns_to_interpolation` |
| `rendu-occlusion` | les bits de visibilité par vue en historiques (instance et paquets, budget), deux phases, pyramide en un lancement, compteurs par raison, `render.cull.stats` détaillé, la ligne `occlusion_shape` et la commande `render.policy.measure` ; `bench/rendu-occlusion` | `R/src/cull/occlusion.rs`, `R/src/passes/depth_pyramid.rs`, `R/src/policy/measure.rs`, `R/shaders/occlusion.slang`, `R/shaders/pyramid.slang`, `R/tests/occlusion.rs`, `bench/rendu-occlusion/**` | `R/src/lib.rs` ; `R/src/view/sections.rs` (`depth_pyramid`, `cull_phase2`, `raster_phase2`) ; `R/src/view/resources.rs` (historiques de bits) ; `R/src/policy/mod.rs` ; commandes, réglages, manifeste, manuel | `rendu-L2` ; R-R1 | essais `rendu-occlusion` ; la table écrite sur la machine de mesure |
| `rendu-blocs` | les blocs d'instances immobiles (rangement de Morton au point de service, niveaux, `blocks_refit` dans la section de la scène), la liste des mobiles, l'indication de mouvement, la lecture différée des changements de classe | `R/src/cull/blocks.rs`, `R/src/scene/ranging.rs`, `R/shaders/blocks.slang`, `R/tests/blocks.rs` | `R/src/lib.rs` ; `R/shaders/scene_apply.slang` (marque de bloc) ; `R/shaders/cull_instances.slang` (entrée par blocs) ; `R/src/view/sections.rs` (`cull_blocks`, `blocks_refit`) ; réglages ; manuel | `rendu-L2` ; `rendu-mobiles` | essais `rendu-blocs` ; `bench/rendu-1m-instances` relancé |
| `rendu-niveaux` | le choix du niveau par erreur projetée (plus grand axe), la marge, le forçage aux trois portées, le fondu tramé éteint, l'historique du niveau retenu, la **réserve grossière** et le grossissement sur débordement (§3.10) | `R/src/cull/lod.rs`, `R/src/cull/coarse_reserve.rs`, `R/shaders/lod.slang`, `R/tests/lod.rs` | `R/src/lib.rs` ; `R/shaders/cull_instances.slang` (choix du niveau) ; `R/src/view/resources.rs` (historique, réserve) ; réglages ; manuel | `rendu-L2`, `geometrie-niveaux` ; R-R1 | essais `rendu-niveaux` ; `overflow_never_leaves_a_hole` ; mire `object-detail` verte |
| `rendu-chemins` | les chemins `indices` (et l'élimination par triangle, éteinte sur tuiles sans mesure) et `mesh` (direct ; indirect écrit, bloqué sans la famille), la forme empaquetée du tampon de visibilité, l'ordre opaques puis découpés, les lignes `raster_path`, `triangle_cull` et `visibility_storage` et leur mesure ; `bench/rendu-chemins` (compteur de rendus partiels compris) | `R/src/raster/indices.rs`, `R/src/raster/mesh.rs`, `R/src/raster/packed.rs`, `R/src/policy/raster.rs`, `R/shaders/raster_indices.slang`, `R/shaders/raster_mesh.slang`, `R/shaders/raster_packed.slang`, `R/tests/raster_paths.rs`, `bench/rendu-chemins/**` | `R/src/lib.rs` ; `R/src/policy/mod.rs` ; `R/src/view/sections.rs` (choix du tramage) ; réglages ; manifeste ; manuel | `rendu-L2`, `rendu-occlusion` (la mesure) | `all_raster_paths_give_the_same_visibility` ; `visibility_contract_is_one` ; la table écrite sur la machine de mesure |
| `rendu-decoupe` | les groupes découpés (une et deux faces), tramés après les opaques, le test d'alpha lu dans le tableau des paramètres de matière | `R/src/raster/masked.rs`, `R/shaders/raster_masked.slang`, `R/tests/masked.rs` | `R/src/lib.rs` ; `R/src/view/sections.rs` ; manifeste | `rendu-L2` ; le lot de `eclairage.md` qui donne le tableau des paramètres de matière | `masked_surface_cuts_like_the_reference` ; `opaque_groups_are_drawn_before_masked_ones` |
| `rendu-vues` | plusieurs vues par sortie dans un lancement, projections `OffAxis` et `Physical`, vues `Capture` et `Wall`, `render.view.capture`, le journal `SceneChangeLog` et la sorte `Shadow` (réserve de T-RND-29) | `R/src/view/projections.rs`, `R/src/view/capture.rs`, `R/src/scene/change_log.rs`, `R/shaders/change_log.slang`, `R/tests/views.rs` | `R/src/lib.rs` ; `R/src/view/sections.rs` ; commandes ; manuel | `rendu-L2` | `four_views_cull_in_one_dispatch` ; `off_axis_wall_matches_its_frustum` ; `change_log_lists_every_moved_box` |
| `rendu-designation` | `render.view.pick`, `render.view.pick_rect` (T-EDI-7), l'événement `render.picked` | `R/src/view/pick.rs`, `R/shaders/pick.slang`, `R/tests/pick.rs` | `R/src/lib.rs` ; `R/src/view/sections.rs` (`AfterGeometry`) ; commandes ; manifeste ; manuel | `rendu-L2` | `pick_returns_the_object_under_the_pixel_without_waiting` ; `pick_rect_marks_every_object_inside` ; aucun rayon lancé |
| `rendu-xr` | le module `render_xr` : paires d'yeux, union des troncs, un tour par la multivue, fovéation fixe du tramage | `R/src/xr/**`, `R/shaders/xr.slang`, `R/tests/xr.rs` | `R/src/lib.rs` ; manifeste | `rendu-vues` ; le module des casques de `presentation.md` | `stereo_pair_draws_in_one_pass_when_capable` ; bloqué et dit sans capacité |
| `rendu-ids` | le module `render_ids` : passes de composition depuis le tampon de visibilité, élimination ordonnée, mode de référence | `R/src/ids/**`, `R/shaders/ids.slang`, `R/tests/ids.rs` | `R/src/lib.rs` ; `R/src/view/sections.rs` ; commandes ; manifeste | `rendu-vues` (la capture) | `ordered_cull_gives_the_same_image_twice` ; `reference_render_is_deterministic_on_one_device` ; `bench/film-passes` lancé |
| `rendu-diagnostic` | le module `render_diag` : vues de diagnostic, figer l'élimination, compteurs détaillés, `render.view.always_on` | `R/src/diag/**`, `R/shaders/diag.slang`, `R/tests/diag.rs` | `R/src/lib.rs` ; commandes ; réglages ; manifeste | `rendu-occlusion`, `rendu-niveaux` | chaque mode de `render.debug.view` montré et capturé ; `off_module_declares_no_pass_and_no_setting` |
| `editeur-rendu-diagnostic` (file unique de l'éditeur) | le menu de diagnostic de la vue et le panneau « Rendu » (§9 « Dans l'éditeur ») | à nommer par l'amendement d'`editeur.md` | — | P3b ; `rendu-diagnostic` | les vues n'appellent que des commandes du §9 |
| `exemple-p3` | `examples/p3-scene` : scène dense, objets qui bougent, deux vues, tout par commandes | `examples/p3-scene/**` | — | `rendu-L1`, `rendu-mobiles` | l'exemple se pilote par commandes (brief) |
| `bench-rendu` | la partie « vraie scène » de `bench/scene-immobile-gpu` (C-5) ; les relances de `bench/rendu-1m-instances` au calme (C-S1), sans le modifier | la partie « vraie scène » de `bench/scene-immobile-gpu/**` (nommée exactement au départ) | — | `rendu-blocs`, `rendu-occlusion`, `rendu-niveaux` | résultats versés au calme (agent de mesures) |
| `bench-cmp` | (amendement 3) **ne garde que CMP-1** ; un découpage, rien de retiré | `bench/cmp-objets-dynamiques/**` | — | inchangé | C-10 publié pour CMP-1 |
| `geometrie-compacte` | (amendement 3) le format en mémoire (point 4.2) et **le codage de disque** (point 4.8, la part de `t3dd_geometry` : le codeur et son décodeur, purs) ; `shaders/compact.slang` et son décodeur de référence sur le processeur (pour les essais seulement) ; son banc contre le §3.7, les bandes optimales, DGF, et les codecs de sommets et de paquets de meshoptimizer 1.1 (outils du banc) | `G/src/compact/**`, `G/src/disk_codec/**`, `G/shaders/compact.slang`, `G/tests/compact.rs`, `G/tests/disk_codec.rs`, `bench/geometrie-compacte/**` | voir le point 10 bis ; sa section du manuel | `geometrie-hierarchie` | `compact_decodes_like_the_reference`, `strip_triangle_decodes_alone` (redémarrages compris), `shared_vertices_decode_the_same`, `references_never_leave_their_group`, `wide_span_meshlet_keeps_the_grid`, `tangent_frame_holds_its_precision` (erreur moyenne du repère sous celle du SNORM de 10 bits), `disk_codec_round_trips_exactly` ; **banc** : octets en mémoire et sur disque par triangle de source, en 16 et 10 bits, sur le corpus et sur le maillage de CMP-2, contre les 11,4 du moteur étudié ; débit de décodage par cœur |
| `rendu-hierarchie` | (amendement 3) `render_dense` (manifeste, option de compilation, installation, ses vingt-neuf réglages) ; tableaux de la hiérarchie ; **résidence par groupe sous la règle par pixel**, depuis la mémoire du processeur (fermeture, demandes après l'occlusion, anticipation par le mouvement, âges gardés, installations, allocateur à sous-classes de `gpu.md`) ; lecture du format ; parcours par tours et par fils persistants (sûrs partout par l'attente bornée, choisis par la mesure) ; `refine`, marge, fondu ; raccourci ; bits ; liste de la phase 2 ; listes de rejet par défaut ; `dense_settle`, réserves, régions grossières ; réserve grossière ; compteurs ; `render.mesh.rebuild` ; modes `meshlets` (pour les maillages à hiérarchie), `meshlet_groups`, `cut_level`, `residency` (f-6, à lui) ; `bench/rendu-dense` | `R/src/dense/mod.rs`, `R/src/dense/cut.rs`, `R/src/dense/traverse.rs`, `R/src/dense/settle.rs`, `R/src/dense/residency.rs`, `R/src/dense/diag.rs`, `R/src/commands/dense.rs`, `R/src/settings/dense.rs`, `R/shaders/dense_traverse.slang`, `R/shaders/dense_traverse_persistent.slang`, `R/shaders/dense_cut.slang`, `R/shaders/dense_settle.slang`, `R/shaders/dense_requests.slang`, `R/shaders/dense_diag.slang`, `R/tests/dense.rs`, `bench/rendu-dense/**` | voir le point 10 bis ; `docs/design/core.md` (amendement : le module connu) | `rendu-L2`, `rendu-occlusion`, `rendu-niveaux`, `geometrie-hierarchie`, `geometrie-compacte` ; la recherche de brevets ; R-R1 ; G-R1 (sinon l'arité du réglage) | `cut_covers_each_surface_once`, `tree_pruning_never_drops_a_cut_cluster`, `group_margin_keeps_the_cut_valid`, `group_fade_keeps_the_cover_exact`, `hierarchy_cut_has_no_crack`, `forced_level_gives_a_valid_cut`, `occlusion_never_loses_a_visible_meshlet_across_cut_changes`, `queue_overflow_never_doubles_a_surface`, `visible_reserve_is_taken_before_phase_one`, `coarse_region_keeps_the_rest_of_the_instance`, `reject_lists_change_no_decision`, `persistent_traversal_finishes_without_progress_guarantee`, `motion_prefetch_requests_ahead_of_rotation`, `persistent_and_level_traversals_give_the_same_cut`, `residency_closure_keeps_the_cut_exact`, `hidden_groups_request_nothing`, `fresh_block_is_not_evicted`, `missing_group_shows_coarser_never_a_hole`, `deeper_mesh_draws_its_roots_until_rerecorded`, `reserve_overflow_grows_by_pages_or_coarsens`, `persistent_is_refused_off_apple_metal`, `compact_reader_matches_the_reference_decoder`, `arriving_block_wakes_a_still_view_once`, `off_dense_module_declares_no_pass_and_no_setting`, et, avec un maillage à hiérarchie, `still_view_submits_none_of_its_passes`, `image_allocates_nothing_once_warm`, `render_image_never_waits_on_the_gpu`, `draw_count_does_not_grow_with_the_scene` ; **banc** `bench/rendu-dense` (point 12) ; poids publié |
| `rendu-flux-geometrie` | (amendement 3) **le disque** (point 4.8) : le conteneur (T-IO-6, un bloc par groupe, l'écart dit), écrit par la construction, adressé par le contenu, et sa variante de plateforme sous Apple ; le sommaire ; le codage de disque à nous (son codeur et son décodeur purs sont à `geometrie-compacte`) ; la recopie des sommets nommés sur la carte ; la couche générale par `lz4_flex` et `ruzstd` (dépendances neuves de `t3dd_renderer`, sans options par défaut), avec un dictionnaire par maillage ; le regroupement des lectures voisines ; les morceaux de la variante Apple ; les lectures et le décodage **sur chaque chemin du tableau du point 4.8, hors GDeflate** (repli des tâches de fond partout ; DirectStorage sans GDeflate ; `io_uring` ; file d'entrées-sorties de Metal, mémoire unifiée ou carte séparée), chacun bloqué et dit sans sa capacité ou sans le lot de frontière qui le porte ; la réserve de blocs sans miroir et l'ordre « plage prise, bloc écrit, case résidente » sur chaque chemin ; le budget en millisecondes, cumulé ; ses quatre réglages | `R/src/dense/stream.rs`, `R/src/dense/container.rs`, `R/src/dense/stream_paths.rs`, `R/src/settings/dense_stream.rs`, `R/shaders/dense_decode.slang`, `R/shaders/dense_patch_refs.slang`, `R/tests/dense_stream.rs` | une ligne de `R/src/dense/mod.rs`, de `R/src/settings/mod.rs` et de `R/src/dense/residency.rs` (la source des blocs) ; manifeste (trois recettes) ; `R/Cargo.toml` (les deux dépendances) ; la ligne d'écart de la stack, si `docs/regles/04` en tient une liste | `rendu-hierarchie`, `geometrie-compacte` ; la recherche de brevets ; pour chaque chemin de carte ou de système, son lot de frontière demandé à `gpu.md` (demandes (a) et (b)) : sans lui, ce chemin est bloqué et dit, le repli tourne | `container_is_content_addressed`, `reads_never_run_in_the_image`, `cold_start_shows_roots_then_detail`, `stream_time_budget_is_kept`, `every_stream_path_decodes_the_same_bytes` (chaque chemin disponible donne les mêmes blocs que le repli, au bit près), `missing_path_is_blocked_and_said`, `named_vertices_are_copied_on_the_card`, `neighbour_reads_are_merged`, `block_is_written_before_its_slot_is_resident` (sur chaque chemin disponible), `block_reserve_keeps_no_mirror` (aucune copie du processeur, aucun envoi de zéros) ; **banc** : taille sur disque, taux de la couche selon la taille de bloc avec et sans dictionnaire, lectures par image, débit par chemin, temps de carte du décodage et de la recopie, facteur de lecture sous Apple, vitesse d'arrivée du détail avec le disque, sur chaque plateforme disponible |
| `flux-gdeflate` | (amendement 3) **un codeur et un décodeur GDeflate sur le processeur, écrits par nous, en Rust**, d'après la description du flux de `draft-uralsky-gdeflate-00` (brouillon individuel expiré ; aucune crate en Rust pur ne l'offre : `gdeflate` 0.4.1 lie une bibliothèque C) ; **tous les chemins GDeflate** (M-5) : DirectStorage avec GDeflate par la carte, `VK_EXT_memory_decompression` et `VK_NV_memory_decompression`, le noyau de calcul porté en Slang (`microsoft/DirectStorage`, `GDeflate.hlsl`, Apache-2.0 d'après son en-tête, son avis gardé) ; le choix `gdeflate` de `render.dense.disk_codec` ; il passera à `t3dd_io` en P4, avec les autres codecs de T-IO-6 | `R/src/dense/gdeflate/**`, `R/shaders/gdeflate.slang`, `R/shaders/NOTICE`, `R/tests/gdeflate.rs`, `R/tests/data/gdeflate/**` (vecteurs de référence) | une ligne de `R/src/dense/mod.rs` et de `R/src/dense/stream_paths.rs` ; la ligne `gdeflate` de `disk_codec` ; manifeste (une recette) | `rendu-flux-geometrie` ; demande (b) à `gpu.md` pour les chemins de la carte | `gdeflate_round_trips_exactly` ; **`gdeflate_matches_external_vectors`** : des flux de référence **écrits une fois par le codeur publié** (la bibliothèque du processeur de `microsoft/DirectStorage`), rangés comme données d'essai avec leur avis de licence, lus par notre décodeur et par le noyau porté, et nos flux lus par le décompresseur du pilote là où il existe (DirectStorage, l'extension de Vulkan), au bit près ; débit publié |
| `rendu-tramage-micro` | (amendement 3) le tri, les deux sortes dans la réserve, le dessin logiciel en 64 bits sur chaque API (point 4.6) et le plan B, la lecture du plan logiciel par `surface.slang` et la pyramide, l'effacement, les lignes `micro_raster` et `soft_clear` ; le mode `raster_path` (f-6, à lui) | `R/src/dense/micro.rs`, `R/src/settings/dense_micro.rs`, `R/shaders/raster_micro.slang`, `R/shaders/raster_micro_split.slang`, `R/tests/micro.rs` | voir le point 10 bis ; une ligne de `R/src/settings/mod.rs` et de `R/src/dense/mod.rs` | `rendu-hierarchie`, `rendu-occlusion`, `rendu-chemins` (`raster_packed.slang`, lu sans le changer), `bench-prep-tramage-micro` publié ; la recherche de brevets | `soft_and_hard_raster_agree`, `no_gap_between_soft_and_hard_clusters`, `soft_raster_is_deterministic`, `split_writes_match_packed` (deux phases, la phase 2 plus proche, dix mille triangles dans un ordre tiré au hasard, cent essais ; fautes posées : sans barrière, sans remise à 0), `soft_raster_is_millimetric_far_from_origin`, `micro_raster_blocked_without_atomic64_is_said` ; la table écrite sur la machine de mesure ; logiciel plus rapide que le circuit au-delà du bruit sur la scène de triangles minuscules, **ou** la table dit `hardware` pour cette machine, chiffres au rapport ; poids publié |
| `bench-cmp-massive` | (amendement 3) **CMP-2, comparé au moteur étudié sur la machine de mesure**, en deux scènes : « un énorme maillage » (au moins 10⁸ triangles, recette de `render.mesh.register {generator}` à graine fixe qui imite la répartition du détail d'une numérisation, écrit aussi en glTF binaire par le banc, sans dépendance neuve, importé à l'identique dans le moteur étudié, sa géométrie virtualisée allumée) et « beaucoup d'instances » (10⁵ instances de 100 maillages uniques de 10⁴ triangles ; **sa géométrie virtualisée mesurée allumée et éteinte**, la meilleure des deux pour lui retenue, f-14) ; la fiche : taille, trajectoire de la caméra (de l'intérieur, avec des sauts), durée, définition (plein écran), mêmes fonctions des deux côtés (sans ombres, ciel ni post-traitement en P3 ; aucun agrandisseur, ou le même réglage), son meilleur réglage raisonnable, jamais bridé, son réservoir à son défaut, notre règle à son défaut ; relevés : images par seconde (moyenne, 1 % le plus lent), temps de la carte, mémoire de géométrie résidente (`render.scene.get` contre son réservoir plus ses racines), taille sur disque, temps de construction (le sien à l'import du glTF), vitesse d'arrivée du détail, écart d'image, captures ; le côté du moteur étudié lancé par le mainteneur | `bench/cmp-geometrie-massive/**` | — | `bench-rendu`, `rendu-hierarchie`, `rendu-flux-geometrie`, `rendu-tramage-micro`, `geometrie-compacte` | **sur chacune des deux scènes, des planchers** : (1) **C-10**, strictement plus d'images par seconde, en moyenne et sur le 1 % le plus lent, le double publié comme cible ; (2) **mémoire de géométrie résidente** au plus la sienne, l'écart publié en Mio et en part ; (3) **taille sur disque** au plus **sa taille mesurée sur sa version 5.8** (à égalité visée au format par défaut, strictement moins avec la couche générale ; le rapport écrit ce qui est tenu) ; (4) **image strictement plus fidèle** : un écart FLIP plus faible que le sien à une seule référence, notre tramage à 16 échantillons par pixel du maillage entier, sans hiérarchie, ou le rendu de référence du moteur (T-RND-18) quand il existe ; (5) **arrivée du détail plus rapide**, sans trou ni attente visible plus longue ; (6) **temps de construction** au plus le sien à l'import (M-8) ; un plancher manqué s'écrit « manqué » avec son chiffre et sa cause, et revient au mainteneur (`docs/regles/05`) ; les chiffres valent pour la machine de mesure, et le rapport ne les transpose à aucune autre plateforme (DEC-148) |
| `mires-rendu-echelle`, `mires-rendu-detail`, `mires-rendu-mouvement`, `mires-rendu-scintillement` | les mires `scale-render` (avec la partie « loin de l'origine »), `object-detail`, `motion-reprojection`, `fine-detail-flicker` | nommés par l'amendement de `mires.md` | — | `rendu-L2` (échelle, scintillement) ; `rendu-niveaux` (détail) ; `rendu-mobiles` (mouvement) | les critères de `mires.md` |

### 14.1 Le chemin de la première image 3D

**Le but** (DEC-316 : « voir le moteur 3D dans l'éditeur au plus vite ») : que le mainteneur voie le
moteur dessiner une scène 3D, sur la carte, le plus tôt possible. **Deux règles de ce design**, non de
DEC-316 : la première image se fait **sur l'architecture définitive**, et **rien de ce qu'on écrit pour
elle n'est à jeter**. Le premier lot de ce design est court ; ce qui fait la date, c'est ce qu'il
emploie des autres designs. Le chemin ci-dessous est le plus court qui tient ces deux règles ; les mêmes
lots servent `exemple-L3` de `presentation.md` (porte de P2) : rien n'y est fait pour la seule
démonstration.

**La porte.** Le code de **ce** design attend sa validation, que DEC-317 délègue à l'agent qui
conduit. **Deux portes restent au mainteneur** : celle de P1, pour les lots du chemin qui en relèvent
(question 10 du §13.4, recommandation : oui, comme DEC-258) ; et celle de `shaders-et-pipelines.md`, qui
n'est pas validé et que DEC-317 ne délègue pas : tout ce qui compile ou crée un shader l'attend. Cela
partage le chemin en trois :

- **peut partir sans le mainteneur** : `geometrie-L1` (de ce design, dès sa validation) ;
  `metal-pont-dessin` (une crate-frontière, partie avant la porte de P1 par DEC-242, dès G-R2 validé) ;
  `frame-consommateurs` (un lot de `frame.md`, design de P1, dès F-R1 et F-R3 validés) ;
  `bench-prep-shaders-metal` (un banc préparatoire sur des outils tiers) ;
- **attend le mainteneur, porte de P1 seule (question 10)** : `graphe-L1` (**lancé par l'agent qui
  conduit sur sa lecture de DEC-316** : il se code sur sa branche `lot/graphe-L1`, **il n'est pas
  fusionné avant la réponse**), `frame-graphe-remplace`, `graphe-sortie`, `present-consommateurs`,
  `gpu-L5` (après `metal-pont-dessin`), `gpu-L7` ;
- **attend le mainteneur, les deux portes** (celle de `shaders-et-pipelines.md` **et** celle de P1, la
  question 10 les couvrant pour la porte de P1) : `gpu-L6`, `noyaux-L1`, `metal-dessin`, `shader-L1`,
  `shader-build-L1`, `present-passe-finale` ; et donc `rendu-L1`, qui n'attend lui-même que la
  validation de ce design et ces lots.

**Le banc des shaders, cette nuit** (B-GPU-8, `bench/prep-shaders-metal`) : il ne mesure que les chaînes
dont les outils sont de licence admise ou déjà sur la machine : `slangc` (Slang vers `metallib` direct,
et vers MSL), `spirv-cross` (SPIR-V vers MSL), et `metal` et `metallib` de Xcode. Les chaînes par DXC et
par le convertisseur d'Apple (DXIL vers Metal) **attendent le mainteneur** (téléchargement et lecture de
leurs licences, T-GPU-14) ; le banc les déclare « non mesurées », sans conclure contre elles.

**Ordre 0 : ce qui doit être écrit ou validé, et son état réel le 2026-12-14.**

| Prérequis | Pour quel lot | État |
|-----------|---------------|------|
| ce design | tous ceux de ce design | brouillon ; validation déléguée à l'agent qui conduit (DEC-317), après trois conformités |
| la question 10 (porte de P1) | les lots des autres designs du chemin : `graphe-L1` (fusion), `frame-graphe-remplace`, `graphe-sortie`, `present-consommateurs`, `gpu-L5`, `gpu-L7`, et, après la porte des shaders, `gpu-L6`, `noyaux-L1`, `metal-dessin`, `shader-L1`, `shader-build-L1`, `present-passe-finale` | **posée au mainteneur**, avec la question 12 (P-R3) |
| `shaders-et-pipelines.md` | `gpu-L6`, `shader-L1`, `shader-build-L1`, `noyaux-L1`, `present-passe-finale`, `metal-dessin` | **brouillon à sa porte** (`cdc256433`, huit questions au mainteneur) ; non délégué |
| ses six demandes : S1 à `render-graph.md` ; l'amendement d'`ordonnanceur.md` ; l'amendement de `workspace.md` ; G-S2, G-S3, G-S4 à `gpu.md` | `shader-L1`, `shader-build-L1`, `gpu-L6`, `metal-dessin`, les passes déclarées | **non écrites** : après la validation de `shaders-et-pipelines.md` |
| les cinq demandes de ce design sur le chemin : G-R2 (`gpu.md`) ; F-R1 et F-R3 (`frame.md`) ; F-R3 côté `present` et P-R3 (`presentation.md`, P-R1 tenue par P-R3) | `metal-pont-dessin`, `metal-dessin`, `frame-consommateurs`, `present-consommateurs`, `present-passe-finale` | **non écrites** : à écrire par l'architecte ; G-R2, F-R1 et F-R3 validés par l'agent qui conduit (DEC-233) ; **P-R3 validée par le mainteneur** (question 12 du §13.4, avec la question 10) |
| les deux demandes de `render-graph.md` (VALIDÉ, DEC-314) : F1 (`frame.md`, `OutputBoard::replace_graph`) et P1 (`presentation.md`, `present` construit son graphe par `RenderGraphs`) | `frame-graphe-remplace`, `graphe-sortie` | **non écrites** : ni `replace_graph` dans `frame.md`, ni `RenderGraphs` dans `presentation.md` |
| le banc B-GPU-8 | `shader-build-L1` | **n'existe pas** : lot de mesures `bench-prep-shaders-metal` (`bench/prep-shaders-metal`), partie admise cette nuit |
| `gpu-L3`, `metal-L1`, `frame-etages-en-marche`, `frame-disparitions` | `gpu-L5`, `gpu-L6`, `gpu-L7`, `metal-dessin`, `graphe-sortie`, `rendu-L1` | **fusionnés** |

En tout, **treize amendements** sont à écrire avant `rendu-L1` : six pour `shaders-et-pipelines.md`, cinq
de ce design, deux de `render-graph.md`.

**Les lots, dans l'ordre.** Quatorze lots d'autres designs, plus `geometrie-L1` de celui-ci, précèdent
`rendu-L1` ; les **longs** sont `graphe-L1` (le socle du graphe de rendu), `shader-L1` (le module des
shaders) et `shader-build-L1` (la chaîne Slang vers trois API) ; les autres sont courts.

| Ordre | Lot | Design | Ce qu'il apporte à l'image | Attend | Sans le mainteneur ? |
|:---:|-----|--------|----------------------------|--------|:---:|
| 1 | `geometrie-L1` | ce design | les formes de base découpées en paquets, prêtes à envoyer | ce design validé ; crate pure, sans carte, **en parallèle de tout le reste** | oui |
| 1 | `metal-pont-dessin` | `gpu.md` (G-R2) | la frontière Metal qui sait dessiner et calculer, tables d'arguments et contrôle des accès compris | G-R2 validé ; une place de frontière (DEC-242) | oui |
| 1 | `gpu-L7` | `gpu.md` | les portées de temps de la carte | `gpu-L3` (fusionné) | **non** (porte de P1) |
| 1 | `frame-consommateurs` | `frame.md` (F-R1, F-R3) | les mouvements des objets lus par le rendu, sans copie | F-R1, F-R3 validés | oui |
| 1 | `bench-prep-shaders-metal` | `shaders-et-pipelines.md` (B-GPU-8) | le choix mesuré de la chaîne vers Metal, parmi les chaînes admises | un agent de mesures | oui (banc préparatoire) |
| 1 | `graphe-L1` | `render-graph.md` (VALIDÉ) | les passes déclarées, la mémoire de l'image | lancé ; **fusion après la question 10** | **non** (porte de P1) |
| 2 | `gpu-L5` | `gpu.md` | la soumission qui reçoit les accès déclarés des bandes (vérificateur strict) | `gpu-L3` (fusionné) ; le premier `*-pont-L2` : `metal-pont-dessin` | **non** (porte de P1) |
| 2 | `frame-graphe-remplace`, `graphe-sortie` | `render-graph.md` | la fenêtre rendue par le graphe | `graphe-L1` ; F1 et P1 écrits et validés | **non** (porte de P1) |
| 2 | `gpu-L6` | `gpu.md` | les pipelines natifs créés en fond | `gpu-L3` (fusionné) ; `shaders-et-pipelines.md` validé, G-S2 à G-S4 | **non** (les deux portes) |
| 3 | `shader-L1` | `shaders-et-pipelines.md` | les pipelines demandés au chargement, jamais pendant le jeu | `gpu-L6` ; l'amendement d'`ordonnanceur.md` | **non** (les deux portes) |
| 3 | `metal-dessin` | `gpu.md` (G-R2) | les dessins et lancements encodés sous Metal | `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, `gpu-L5`, `gpu-L7` | **non** (les deux portes) |
| 3 | `present-consommateurs` | `presentation.md` (F-R3) | les mouvements pris à la tête de l'image | `frame-consommateurs`, `graphe-sortie` | **non** (porte de P1) |
| 4 | `shader-build-L1` | `shaders-et-pipelines.md` | les shaders écrits en Slang, compilés pour Metal | `shader-L1` ; `bench-prep-shaders-metal` publié ; l'amendement de `workspace.md` | **non** (les deux portes) |
| 4 | `noyaux-L1` | `gpu.md` | somme préfixe, tri, encodage des arguments (pour `rendu-L2`, pas pour la première image) | `gpu-L6` ; `shaders-et-pipelines.md` validé et son premier lot | **non** (les deux portes) |
| 5 | `present-passe-finale` | `presentation.md` (P-R3) | la passe finale **jouée dans l'image et copiée** (`copy`), en SDR : l'image linéaire montrée juste à l'écran | `shader-build-L1`, `graphe-sortie` | **non** (les deux portes) |
| 6 | **`rendu-L1`** | ce design | **la première image 3D**, dans la fenêtre de `examples/p3-premiere-scene` | tout ce qui précède, sauf `noyaux-L1` | **non** (par ses dépendances) |
| 7 | `calibreur-apercu`, temps 2b « Première scène du rendu » | `mires.md`, `editeur.md` (E-R1) | **la même scène lancée depuis l'éditeur**, par son calibreur | `rendu-L1` ; le temps 2 de `calibreur-apercu` | — |
| 7 | `rendu-L2` | ce design | rien n'est refait quand rien ne bouge ; deux faces ; élimination plus fine | `rendu-L1`, `noyaux-L1` | — |
| 8 | `rendu-aides` | ce design | la grille et les poignées dessinées par le moteur | `rendu-L2` | — |
| 9 | `editeur-vue-rendu` (pas 10) | `editeur.md` | **la vue 3D de l'éditeur dessinée par le moteur**, sans copie ; la vue provisoire retirée | `rendu-L2`, `rendu-aides` ; le pas 9 (`editeur-affichage`) | — |

**Après la première image : l'EDR** (le second temps de la passe finale, §3.20). Ces lots ne retardent
pas la première image ; ils allument `compose` sous Metal et le prolongement EDR :

| Lot | Design | Ce qu'il apporte | Attend | État le 2026-12-14 |
|-----|--------|------------------|--------|--------------------|
| `gpu-L4b` | `gpu.md` (amendement 16) | l'image acquise comme cible (chemins `compose` et `direct`) | `gpu-L4` (fusionné) | **pas lancé** |
| `metal-pont-image-cible` | `gpu.md` (amendement 16) | la part `compose` de la frontière Metal | `metal-pont-surface`, `metal-pont-images` (fusionnés) | **fusionné** (`6d96dd8fd`) |
| `metal-L2`, part `compose` | `gpu.md` (amendement 16) | `compose` sous Metal | `gpu-L4b`, `metal-pont-image-cible` (fusionné), `metal-L1`, et les dépendances de `metal-L2` | **pas lancé** |
| `presentation-L2` | `presentation.md` | la suite de la présentation, prérequis de L4 | `presentation-L1` et ses autres dépendances | **pas lancé** |
| `presentation-L4` | `presentation.md` | la lecture des profils HDR, du pic et du blanc de papier | `presentation-L2`, `gpu-L4b`, `gpu-L5`, `frame-presentation-tardive`, `metal-pont-L2`, les premiers lots de `render-graph.md` et `shaders-et-pipelines.md` | **pas lancé** |

**Ce qu'on voit à la fin de `rendu-L1`** : une fenêtre du moteur, sur la machine de mesure, qui montre un
sol et une vingtaine de formes de base (boîtes, sphères, cylindres, cônes, capsules, tores) de couleurs
différentes, à leur place, en perspective, éclairées par un soleil et la lumière d'un ciel (ombrées sur
la face opposée au soleil, sans ombre portée, sans reflet, sans matière : P3c et `eclairage.md`). On
tourne autour par une commande ; on déplace, ajoute ou retire un objet par les commandes du monde, et
l'image le suit à l'image suivante. Les comptes (`render.scene.get`, `render.cull.stats`) disent combien
d'objets et de paquets sont dessinés, en **un seul ordre de dessin**. À la fin du temps 2b de `calibreur-apercu`,
la même fenêtre s'ouvre depuis l'éditeur ; au pas 10, la scène de l'éditeur elle-même est dessinée par le
moteur dans sa vue 3D.

**Ce que fait la carte, et pas le processeur, dès cette première image** : la scène reste sur la carte
(un objet qui bouge envoie 64 octets), la carte choisit ce qui est dans le champ, écrit elle-même le
nombre d'objets à dessiner, et le processeur n'enregistre qu'un dessin par vue, quel que soit le nombre
d'objets. C'est la forme définitive ; les lots suivants l'affinent sans la changer.

**Après l'image** : les autres lots partent en parallèle après `rendu-L2`, sur leurs fichiers neufs et
leurs coutures ; `rendu-mobiles`, `rendu-occlusion` et `rendu-blocs` d'abord, parce que C-S1 et C-5 en
dépendent ; `rendu-niveaux` dès `geometrie-niveaux` ; `bench-rendu`, `bench-cmp` (CMP-1) et, après
`rendu-hierarchie`, `rendu-flux-geometrie`, `rendu-tramage-micro` et `geometrie-compacte`,
`bench-cmp-massive` (CMP-2), pour la comparaison chiffrée avec le moteur étudié (amendement 3).

## 15. Amendements

### Amendement 1 (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après la relecture complète du lot en deux tours, deux lectures de conformité et sa relecture des retouches de la seconde** ; écrit par l'implémenteur de `geometrie-L1` sur la branche `lot/geometrie-L1`, partie de `develop` à `a1f655b80` ; ce que le lot a dû fixer que le §3.7 et le §4 laissaient ouvert, et les corrections de sa relecture complète ; **aucune promesse retirée** (DEC-264) ; **deux réglages neufs** du module `render`, déclarés par `rendu-L1` (points 14 et 15) ; aucune dépendance externe neuve ; **une dépendance interne neuve, `t3dd_gpu` → `t3dd_math`** (point 13), couverte par DEC-072 (les maths viennent du socle, et de là seulement), faite par une exception de fichier nommée au point 13, **à valider** par l'agent qui conduit ; pendants : **`core.md` amendement 84** (ce que `t3dd_math` gagne) et **`gpu.md` amendement 63** (la dépendance de `t3dd_gpu`, la copie privée retirée), brouillons, à valider avec celui-ci ; aucun `unsafe`)

1. **Les mots de l'en-tête de paquet** (§3.7, `shaders/meshlet.slang`). Chaque champ est un mot de
   32 bits ou un vecteur de tels mots, pour que les trois API le lisent de même (aucune n'est tenue
   d'avoir des types de 8 ou 16 bits dans un tampon : DXIL n'a pas de type de 8 bits). Les 4 octets
   « cône et drapeaux » sont un mot : axe octaédrique 2 × 8 bits (bits 0 à 15), borne du sinus du
   cône sur 8 bits (code sur 255, arrondi vers le haut ; 255 : jamais éliminé en bloc ; bits 16 à
   23), drapeaux (bits 24 à 31). Les 4 octets « nombres et emplacement » sont un mot : nombre de
   sommets **moins un** (8 bits, 1 à 256), nombre de triangles moins un (8 bits), emplacement de
   matière (16 bits). La borne de déplacement est un demi-flottant dans la moitié basse de son mot.
2. **Le test du cône**, écrit avec le format : un paquet est vu de dos en entier depuis la caméra
   `c` quand `dot(d, axe) > |d|·s + r·(1 + s)`, `d = centre − c`, `r` le rayon de la sphère, `s` la
   borne du sinus. L'axe est la moyenne des normales unitaires ; `s` est mesuré depuis l'axe **tel
   que la carte le décode** (8 bits), donc l'arrondi de l'axe est compris. Un triangle d'aire nulle
   ne compte pas (il n'est jamais vu). Essai `bounds_and_cones_are_conservative`.
3. **Les drapeaux** : le bit 0 dit « découpé » : le paquet s'est fermé, ni plein ni dernier de sa
   partie, **alors qu'un triangle refusé pour l'étendue de 16 bits y aurait encore tenu par les
   nombres** (ses sommets à ajouter sous la borne, mesurés à la fermeture ; décision de l'agent qui
   conduit, 2026-12-14). Un refus pour l'étendue d'un triangle qui ne tiendrait plus par les
   nombres à la fermeture ne le pose pas ; essai `split_flag_says_the_span_closed_the_meshlet`,
   un cas de chaque sorte ; « déformé après coup » et « deux
   faces » n'ont pas encore de bit : rien ne les écrit en `geometrie-L1` ; le lot qui les écrit
   (`rendu-mobiles` ou celui de la déformation, et la matière à deux faces) prend les bits 1 et 2.
4. **L'enregistrement d'un sommet**, en mots de 32 bits : deux mots de position (trois décalages de
   16 bits, puis 16 bits de drapeaux du sommet, dont le **signe de la tangente**, bit 0) ; un mot de
   normale, un mot de tangente (octaédriques 2 × 16 bits, codage **précis** : des quatre codes
   voisins, celui dont la direction décodée est la plus proche) ; un mot par jeu de coordonnées de
   texture ; deux mots de couleur. `AttributeSet` dit les attributs présents, `VertexLayout` la
   place de chacun.
5. **Les couleurs de sommet**, que le §3.7 ne dit pas : quatre demi-flottants linéaires (rouge,
   vert, bleu, alpha), au-delà du plus grand demi-flottant ramenées à lui.
6. **Les coordonnées de texture « relatives à la plage du paquet »** : la plage ne tient pas dans
   les 64 octets de l'en-tête. Elle vit dans un tableau à part du maillage construit, `uv_ranges`
   (`UvRange { min: [f32; 2], scale: [f32; 2] }`, une par paquet et par jeu ainsi rangé ; la valeur
   est `min + code × scale`). **Comme les positions, ces plages sont sur une grille commune au jeu,
   pour tout le maillage** : un pas en puissance de deux par coordonnée (le plus fin qui met la plus
   large plage d'un paquet dans 16 bits, et toute valeur du jeu sous 2²⁴ pas), un début de plage
   multiple du pas ; la carte calcule `min + code × scale` exactement en simple précision, et un
   sommet que deux paquets partagent revient à la même valeur depuis les deux : **aucune fissure de
   texture** (essai `shared_vertices_decode_the_same_texture_coordinates`). Le choix, que le §3.7 laisse à « quand elle dépasse la précision d'un
   demi-flottant », est fait **jeu par jeu, pour tout le maillage, par la plus petite erreur
   maximale** mesurée sur ses sommets : demi-flottants, ou 16 bits sur la plage du paquet (égalité :
   demi-flottants, sans tableau). Aucun réglage : la règle compare deux erreurs. Essai
   `texture_coordinates_take_the_storage_that_loses_least`. Au plus huit jeux (`MAX_UV_SETS`, le
   masque des jeux rangés sur un octet).
7. **Les erreurs au premier niveau** : erreur propre 0, erreur du parent `+∞` (aucun niveau plus
   grossier) ; `geometrie-niveaux` les écrit ensuite.
8. **La couture de `geometrie-niveaux`** : `LodParams` et le champ `lod` de `BuildParams` (§4) ne
   sont pas écrits par `geometrie-L1` (ils seraient sans effet, donc du code mort) ; `geometrie-niveaux`
   les ajoute. La table des coutures du §14 doit donc nommer, pour ce lot, **`G/src/input.rs`** (le
   champ `lod` de `BuildParams`) et **`G/src/build.rs`** (l'appel de la chaîne de niveaux après le
   premier niveau), en plus de `G/src/lib.rs`.
9. **Le sens des faces** : aucun design ne le fixait ; `MeshData` le dit : la face avant est celle
   d'où les trois coins tournent dans le sens inverse des aiguilles d'une montre, normale
   `(b − a) × (c − a)` ; les formes de base le suivent (essai `each_basic_shape_builds_outward`).
10. **Ce que la construction refuse ou écarte** : les codes `geometry.*` du §9 sont complétés
    (`indices_not_triangles`, `index_out_of_range`, `attribute_length_mismatch`, `too_many_uv_sets`,
    `part_out_of_range`, `not_finite`, `direction_zero`, `precision_out_of_range`, `shape_invalid`,
    `too_large`) ; un triangle dont deux coins sont le même sommet est écarté et compté au rapport ;
    un tore dont le tube est aussi large que l'anneau est refusé.
11. **La grille relevée** a deux causes, dites au rapport (`CoarseningCause`) : un triangle de plus
    de 65 535 pas (§3.7), et un maillage qui s'étend à plus de 2³¹ − 1 pas de son origine (l'origine
    du paquet est sur 32 bits) ; essai `oversized_meshlet_is_split_or_its_grid_coarsened`.
12. **La structure générée** : `src/shaders/generated.rs` est écrit à la main en attendant
    `shader-build-L1` (sans `LAYOUT_HASH`, que le générateur calcule) ; l'essai
    `meshlet_header_follows_its_slang_source` compare d'ici là les noms, l'ordre et les décalages des
    champs avec la source ; `shared_structs_match_their_slang_source` reste en attente.
13. **La conversion en demi-flottant vit dans `t3dd_math`** (DEC-072 : les maths viennent du socle,
    et de là seulement). Le lot l'écrivait une deuxième fois, après celle, privée, du moteur de
    référence de `t3dd_gpu` (`reference/execute.rs`, l'effacement d'une texture de demi-flottants).
    Elle devient le module public `t3dd_math::half` (`to_half`, `from_half`, `F16_MAX`), employé
    par les deux crates ; ses essais (l'aller-retour des 65 536 valeurs, l'arrondi au plus proche
    pair, les sous-normaux, l'infini, NaN) y vont avec elle. **Exception de fichier** de
    `geometrie-L1`, hors de sa crate : `crates/t3dd_math/src/half.rs` (nouveau),
    `crates/t3dd_math/src/lib.rs` (le module déclaré), `crates/t3dd_gpu/Cargo.toml` (la dépendance
    à `t3dd_math`, absente de toute signature publique), `crates/t3dd_gpu/src/reference/execute.rs`
    et `execute/tests.rs` (la copie privée retirée). Aucun résultat ne change : les deux écritures
    donnaient les mêmes bits. La dépendance neuve `t3dd_gpu` → `t3dd_math` (socle vers socle, sans
    cycle) est couverte par DEC-072 ; la retouche de `t3dd_gpu` est faite par cette exception de
    fichier nommée, **validée** par l'agent qui conduit le 2026-12-14 (`gpu.md` amendement 63). **Avec elle,
    par la même exception**, passent dans `t3dd_math` (`core.md` amendement 84) : le codage
    octaédrique (`t3dd_math::octahedral`, `crates/t3dd_math/src/octahedral.rs`, déplacé de
    `t3dd_geometry` avec ses essais), la normale et l'aire d'un triangle (`t3dd_math::triangle`,
    `src/triangle.rs`, et la dimension `TRIANGLE_CORNERS` dans `src/fixed.rs`, que
    `t3dd_geometry` réexporte), les vecteurs en 64 bits (`t3dd_math::double`, `src/double.rs` ; la
    décomposition polaire de `src/stored.rs` prend son produit scalaire, sa copie privée
    retirée). `t3dd_geometry` n'écrit plus aucune de ces maths. **`f16`** : pas stable dans Rust
    1.100.0 (E0658 ; https://github.com/rust-lang/rust/issues/116909, encore ouvert, lu le 2026-12-14) ; la
    crate `half` 2.7.1 (MIT OR Apache-2.0) n'apporte que de la vitesse, hors de tout chemin d'image,
    au prix d'une dépendance : notre conversion, essayée au bit près, est gardée, `t3dd_math::half`
    restant la seule porte (raison complète : `core.md` amendement 84, point 1).
14. **Le poids de la dispersion des normales** (réglage neuf `render.meshlet.cone_weight`, flottant,
    défaut **0,5**, bornes 0 à 1, sans unité, portée projet, prise d'effet au rechargement : les
    maillages se reconstruisent en fond ; `BuildParams::cone_weight`). Entre deux triangles qui
    ajoutent autant de sommets, le découpeur prend celui de moindre coût
    `(1 − w)·d/ρ + w·|n − a|` : `d` la distance de son centre au centre du paquet, `ρ` le rayon d'un
    disque de `max_triangles` triangles d'aire moyenne de la partie, `|n − a|` la corde entre sa
    normale et la normale moyenne du paquet (de 0 à 2, à peu près l'angle tant qu'il est petit, donc
    qui croît comme `d/ρ` sur une surface courbe). **`w = 0` rend l'ordre par la distance seule**
    (le comportement d'avant). Provenance du défaut : meshoptimizer pondère de même la dispersion
    des normales (`cone_weight`, 0,25 conseillé quand on élimine par cônes, pour **son** score,
    multiplicatif ; https://github.com/zeux/meshoptimizer, README, « Clusterization » ; version 1.0,
    https://meshoptimizer.org/v1) ; sur **notre** score, additif, l'essai
    `cone_weight_narrows_the_cones` montre des cônes plus étroits à 0,5 et à 0,75 sur un tore et une
    surface ondulée, et l'effet de 0,25 y est mêlé : 0,5 est le point de départ, **à mesurer** par
    `bench/geometrie-paquets` (taux d'élimination par cônes sur la carte contre nombre de paquets).
    Code `geometry.cone_weight_out_of_range` pour une valeur hors de [0, 1].
15. **La borne des formes de base** (réglage neuf `render.mesh.max_shape_triangles`, entier, défaut
    **2²⁴ = 16 777 216** triangles, bornes 12 (une boîte) à 2³² − 1, portée projet, prise d'effet
    immédiate pour la forme suivante ; `BuildParams::max_shape_triangles`). Les subdivisions d'une
    forme sont des `u16` sans plafond : une sphère de 65 535 segments ferait 4,3 × 10⁹ triangles et
    demanderait des dizaines de Gio avant toute erreur. Les nombres de sommets et de triangles sont
    calculés **avant toute allocation** ; au-delà de la borne, `geometry.shape_invalid` ; des
    sommets ou des indices au-delà de 32 bits, `geometry.too_large` ; une borne sous 12, les
    triangles d'une boîte, est refusée par la vérification des paramètres
    (`geometry.max_shape_triangles_out_of_range`). `build_shape` vérifie les paramètres **avant**
    de compter ou de faire la forme (essai
    `shape_parameters_are_checked_before_the_shape_is_made`). Provenance du défaut : deux
    écrans 4K à un triangle par pixel (2 × 8,3 × 10⁶) ; une forme de base n'en montre jamais plus,
    et le maillage construit tient alors en moins d'un Gio. Essai
    `shapes_too_finely_cut_are_refused_before_anything_is_allocated`.
16. **Les vecteurs en 64 bits** : la demande à `core.md` qu'écrivait ce point est sans objet. Les
    opérations sont dans `t3dd_math::double`, par l'exception du point 13 et `core.md` amendement 84 ;
    `src/vector.rs` est retiré de `t3dd_geometry`.
17. **Les bornes comme la carte les lit** : sphères, cônes et boîte du maillage sont calculés sur la
    position que la carte décode, `(origine + décalage) × pas` en simple précision. (Une coordonnée
    tirée d'une position de 32 bits sur une grille en puissances de deux garde au plus 24 chiffres
    significatifs : elle tient exactement dans un flottant de 32 bits, même au-delà de 2²⁴ pas ; le
    calcul suit tout de même la lecture de la carte, et l'essai `bounds_hold_past_2_to_the_24_steps`
    le tient à 30 km de l'origine.)
18. **Piste pour `bench/geometrie-paquets` : l'ordre des triangles et des sommets dans un paquet.**
    meshoptimizer 1.0 réordonne chaque paquet pour la localité (`meshopt_optimizeMeshlet`), et
    zeux.io montre que cet ordre compte pour le tramage sur certaines cartes (« Meshlet triangle
    locality matters », 2024, https://zeux.io/2024/04/09/meshlet-triangle-locality/). Le banc mesure
    sur la carte un réordonnancement à nous contre l'ordre de croissance d'aujourd'hui ; s'il gagne
    au-delà du bruit (DEC-130), il entre au format par un amendement (l'ordre ne change pas la
    disposition, seulement le contenu).
19. **`t3dd_geometry` n'a pas de clé `kind`** (§3.2 corrigé) : `core.md` ne connaît que `socle`,
    `module` et `tool` ; une crate sans `kind` est une bibliothèque, comme `t3dd_gpu`. La phrase du
    §3.2 « `t3dd_geometry` est une bibliothèque (`kind = "library"`) sans module » se lit
    « `t3dd_geometry` est une bibliothèque, sans clé `kind` et sans module », et la ligne de
    `docs/architecture/crates.md` et `tools/crates.tsv` du §13.6 perd « manifeste `kind = "library"`
    pour `t3dd_geometry` » ; la ligne `geometrie-L1` du §14 perd « manifeste `kind = "library"` ».
20. **`t3dd_collections` n'est pas employé** par `t3dd_geometry` : le §10 la nommait ; la crate
    dépend de `t3dd_math`, `t3dd_base` et `bytemuck` seulement (ses tables sont des `Vec` indexés,
    aucune table de hachage).
21. **Les sources des bornes** (DEC-313, lues le 2026-12-14).
    - **La sphère** : le plus petit de deux candidats, la sphère centrée sur la boîte et celle de
      Ritter (J. Ritter, « An Efficient Bounding Sphere », *Graphics Gems*, 1990 ; décrite à
      https://en.wikipedia.org/wiki/Bounding_sphere, « Ritter's bounding sphere »). Plus serrées :
      la plus petite sphère exacte (Welzl, 1991 ; le *Miniball* de Gärtner,
      https://people.inf.ethz.ch/gaertner/subdir/software/miniball.html) et la sphère « extremal
      points optimal sphere » de Larsson (2008), qui règle vitesse contre justesse. **Piste pour
      `bench/geometrie-paquets`** : le rayon gagné (donc les paquets éliminés en plus sur la carte)
      contre le temps de construction, sur le corpus du banc ; la plus serrée entre si elle gagne
      au-delà du bruit (DEC-080, DEC-130).
    - **Le test du cône** : dérivé ici (point 2) d'une borne de l'angle entre les normales et
      l'axe ; l'élimination en bloc des paquets vus de dos par un cône de normales est celle de
      G. Wihlidal, « Optimizing the Graphics Pipeline with Compute », GDC 2016
      (https://www.gdcvault.com/play/1023109/Optimizing-the-Graphics-Pipeline-With), et de
      meshoptimizer (`meshopt_computeMeshletBounds`, README, « Clusterization »,
      https://github.com/zeux/meshoptimizer) ; notre forme borne la sphère entière plutôt qu'un
      sommet du cône, et mesure la borne sur l'axe tel que la carte le décode.
22. **Les lignes des tables du design** (à porter à la validation ; ⊕ = ligne neuve, ✎ = ligne
    changée).

    Table des coutures du §14 :

    | Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
    |---------|-----------------------|-----------------------|
    | ⊕ les paramètres d'une construction | `G/src/input.rs` (`geometrie-L1`) | le champ `lod` de `BuildParams` et sa vérification (`geometrie-niveaux`) |
    | ⊕ la construction d'un maillage | `G/src/build.rs` (`geometrie-L1`) | l'appel de la chaîne de niveaux après le premier niveau (`geometrie-niveaux`) |

    Table des réglages du §9 :

    | Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
    |---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
    | ⊕ `render.meshlet.cone_weight` | flottant | 0,5 ; point de départ (point 14), à mesurer par `bench/geometrie-paquets` | 0 à 1 | — | projet | rechargement (les maillages se reconstruisent en fond) | — |
    | ⊕ `render.mesh.max_shape_triangles` | entier | 2²⁴ ; deux écrans 4K à un triangle par pixel (point 15) | 12 (une boîte) à 2³² − 1 | triangles | projet | immédiat (la forme suivante) | — |

    Ces deux réglages sont déclarés par `rendu-L1`, qui les lit et les passe à `BuildParams`.

    Ligne `geometrie-L1` du §14 (✎) : dans la colonne du contenu, « codage octaédrique » se lit
    « codage octaédrique **par `t3dd_math::octahedral`** », et « manifeste `kind = "library"` »
    disparaît (point 19) ; la colonne des fichiers par exception gagne ceux du point 13 :
    `crates/t3dd_math/src/{half,octahedral,triangle,double}.rs`, `crates/t3dd_math/src/lib.rs`,
    `fixed.rs` et `stored.rs`, `crates/t3dd_gpu/Cargo.toml`,
    `crates/t3dd_gpu/src/reference/execute.rs` et `execute/tests.rs`, `docs/design/core.md`
    (amendement 84) et `docs/design/gpu.md` (amendement 63).

### Amendement 2 (2026-12-14 ; **note jumelle, validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`a3772a4c4`)** ; écrit par l'architecte, branche `design/frame-canaux-modules`, partie de `develop` à `e6db950c7`, à la demande de l'agent qui conduit après la première conformité de `frame.md` amendement 57 (M5), **repris après sa seconde, sa troisième et sa quatrième** (une valeur par ligne ; la case de tête ; plus d'en-tête de bloc ; le fait « une ligne de rendu a bougé » établi par `SceneIntake` sur sa table entité → place, arrêté à la première fiche qui a une place ; la règle de `scene_version` ; les lignes 348, 416, 446-448, 1121, 1122, 1136 et 1194 réécrites ; la source du maillage gardée à côté de la fiche) ; **jumeau de `frame.md` amendement 57** (points 2, 4 et 8) ; numéro vérifié le 2026-12-14 sur `develop` et sur les branches locales : aucun amendement 2 ; **aucune promesse retirée (DEC-264)** : le fait « la scène vue a bougé à ce pas », le drapeau « complet » et les retraits restent dits à chaque pas, sous une forme qui tient sans copie ; tout changement de `RenderedMesh` arrive encore ; **la promesse « scène et caméra immobiles : aucune passe » reste tenue** ; aucun réglage, code, commande ni dépendance neufs ; un compte mémoire neuf ; aucun `unsafe`. Le statut et le bloc « Validation » ne changent pas.) : ce que l'écriture des canaux par `ChannelOut` change à l'extraction et à `SceneIntake`

1. **Une valeur par ligne, au plus** (§3.4, `MOST_PER_ROW = 1` pour `DrawDeltas` et pour `AddedPlacements`). **La règle** : une ligne qui reçoit `RenderedMesh` (une ligne neuve pour le rendu) donne **un seul `Add`**, qui porte tout `RenderedMesh` (source du maillage, matières, drapeaux, calques, niveau, distance, teinte, identifiant) ; une ligne dont `RenderedMesh` a changé donne **une seule valeur**, de sorte **`Changed`**, qui porte aussi tout `RenderedMesh` : les sortes `Mesh`, `Materials` et `Flags` d'aujourd'hui deviennent cette seule sorte, qui remplace tout l'état de l'instance ; une ligne donne au plus un `AddedPlacement`, avec son `Add`. **Les retraits** (`Remove`, lus dans le journal de structure) **vont dans la case de tête** de l'écrivain (`PER_REMOVAL = 1`), après l'en-tête du pas, jamais dans une case de bloc ; un retrait d'une entité que le rendu ne tient pas (le journal ne filtre pas les types) est ignoré par `SceneIntake`, comme un index qu'il ne tient pas (§3.4). **Aucun en-tête de bloc** : la longueur d'une voie dit combien de valeurs elle tient. **La forme déclarée** : `DrawDeltas` : `MOST_PER_ROW = 1`, `PER_REMOVAL = 1`, `HEAD = 1` ; `AddedPlacements` : `1, 0, 0`. **Essai** au lot `rendu-L1` : `a_rendered_row_gives_one_value` (une ligne neuve, et une ligne dont la source, les matières et les drapeaux changent au même pas, donnent chacune une seule valeur ; un retrait va dans la tête ; faute posée : une valeur par champ changé)
2. **La source du maillage gardée à côté de la fiche** (§3.5) : un `Changed` porte la source du maillage même quand elle n'a pas bougé ; pour ne pas chercher sa clé dans la table des maillages à chaque `Changed`, `SceneIntake` garde, **par place d'instance**, **la source seule** reçue au dernier `Add` ou `Changed` (16 octets, alignée sur 8 octets : aucun remplissage), dans une table du processeur faite par blocs avec la table entité → place (`render.scene.block_slots` places, grandie au point de service, sans allocation à l'image) ; **le `MeshId` n'y est pas répété** : la fiche fixe le porte déjà (`InstanceRecord`, champ « maillage »), lu dans sa copie processeur. Un `Changed` dont la source est la même au bit près reprend le `MeshId` de la fiche sans recherche ; seule une source neuve est cherchée (et, inconnue, part en construction de fond, l'instance attendant « sans maillage », comme aujourd'hui). **Compte mémoire** : `render.scene.mesh_sources` ; **16 octets par place, soit 16 Kio pour 10³ instances, 1,5 Mio pour 10⁵, 15 Mio pour 10⁶** ; il suit les blocs de places, rendu avec eux. **Le tableau du §6 gagne une ligne** : « sources des maillages (`render.scene.mesh_sources`) | processeur, 16 o par place, en blocs de `render.scene.block_slots` places | celle des places | 15 Mio pour 10⁶ instances »
3. **L'en-tête du pas** (§3.4, ligne « L'extraction du module… » ; §4, le commentaire de `PublishChannel<DrawDelta>`). L'extraction est un système de `publish` découpé par blocs, qui écrit chaque bloc dans sa propre case (`frame.md` amendement 57 point 4). **La case de tête** (`HEAD = 1`) porte, à chaque pas où l'extraction est appelée, **même sans aucune ligne**, une valeur `DrawDelta` de sorte **`Header`** dont **le mot des drapeaux porte `COMPLETE`** quand `PublishSince::since()` vaut `None` (un monde vidé, ou la publication complète d'un monde vide : `SceneIntake` retire alors toute instance de ce monde), puis les retraits. La sorte `Header` prend une valeur du champ « sorte » de `DrawDelta` (4 octets « sorte, drapeaux, sorte de source ») ; sa taille ne change pas (64 octets). La sortie rangée par bloc et son état de l'art : `frame.md` amendement 57 point 16 (c)
4. **Le fait « une ligne de rendu a bougé à ce pas » sort des canaux** (§3.4, « Le système compte aussi, par pas, les lignes de rendu dont le placement a changé… publie ce compte dans l'en-tête du pas de `DrawDelta` » ; §3.17). **`SceneIntake` l'établit lui-même** sur les voies de placement qu'il prend déjà comme consommateur des emplacements (`frame.md` amendement 55 point 3, `placements(step)`) : il lit chaque fiche, dans l'ordre, cherche son index dans **sa copie processeur de la table entité → place**, et **s'arrête à la première qui a une place** : le fait est vrai. Une fiche d'une entité sans place (une lumière, une caméra, toute entité sans `RenderedMesh`) ne le rend jamais vrai : **la promesse « scène et caméra immobiles : aucune passe » reste tenue** quand seules de telles entités bougent. **Coût** : une lecture de la table par fiche, jusqu'à la première qui a une place ; une seule d'ordinaire quand une ligne de rendu bouge ; toutes les fiches du pas quand aucune n'en a (le pire : un pas où ne bougent que des entités sans place, une lecture de 4 octets par fiche) ; rien sans fiche. **Pourquoi c'est moins cher que l'en-tête de l'extraction** : l'extraction n'a plus de seconde requête (`AnyRowsChanged<GlobalPlacement>` sur les lignes qui portent `RenderedMesh`, un parcours des marques de bloc de deux types à chaque pas où un placement bouge), l'ECS n'a pas de prise neuve (un masque des lignes changées par type), et `SceneIntake` lit des fiches qu'il tient déjà, en s'arrêtant tôt. **Essai** au lot `rendu-L1` : **`a_moving_entity_without_a_place_keeps_the_view_held`** (une lumière et une caméra d'une autre vue bougent, aucune ligne de rendu ; la scène et la caméra de la vue immobiles : aucune passe de la vue, `last_render_move_step` ne bouge pas ; **faute posée : la somme des longueurs des voies** prise pour le fait)
5. **Ce qui fait monter `scene_version`, et seulement cela** (§3.17) : **un `Add`, un `Changed`, un `Remove` d'une instance tenue, un `Header` qui porte `COMPLETE`**. Rien d'autre : ni un placement (son fait est `last_render_move_step`, point 4), ni un `Remove` d'un index que le rendu ne tient pas, ni un `Header` sans `COMPLETE`. **« `SceneIntake` n'a rien pris »** (§3.4, les passes de la scène éteintes ; §3.17, `scene_upload`) suit **la même règle** : aucune de ces quatre valeurs n'est arrivée
6. **Les lignes du design réécrites.** (a) **Ligne 348** (§3.4, la table de `DrawDelta`, champ « sorte, drapeaux, sorte de source ») : « `Header`, `Add`, `Changed`, `Remove` ; `DrawFlags` (16 bits, dont les 2 bits de `MotionHint`, et `COMPLETE` dans un `Header`) ; asset, forme ou nom ». (b) **Ligne 416** (§3.5, la fiche fixe `InstanceRecord`) : « à un `Add` ou à un `Changed` qui la change ; la case de mobile, par la carte » ; et, à côté de la fiche, la source du maillage du point 2. (c) **Lignes 446-448** (§3.4, « Qui écrit quoi », point 1) : « il range la liste des changements et des pas à appliquer, avance le numéro de pas du processeur, et **monte la version de la scène** si un `Add`, un `Changed`, un `Remove` d'une instance tenue ou un `Header` qui porte `COMPLETE` est arrivé (point 5) ; il établit le fait « une ligne de rendu a bougé » sur les voies de placement prises (point 4) ». (d) **Ligne 1121** (§3.17, `scene_version`) : « montée par `SceneIntake` à un `Add`, à un `Changed`, à un `Remove` d'une instance tenue, à un `Header` qui porte `COMPLETE`, et à rien d'autre (point 5) ». (e) **Ligne 1122** (`last_render_move_step`) : « le dernier pas pris dont une fiche de placement a une place dans la table entité → place (lue jusqu'à la première, point 4) ». (f) **Ligne 1136** (`blocks_refit`) : « aucun pas pris n'a de fiche de placement d'une entité qui a une place (point 4) ». (g) **Ligne 1194** (le configurateur) : « changer une couleur, une jante, une finition = un `Changed` de 64 octets dans le canal, une fiche fixe de 32 octets réécrite sur la carte, la source du maillage comparée sans recherche (point 2) ; toutes les variantes de pipelines sont dans l'inventaire (`shaders-et-pipelines.md` §3.17) ; aucune recompilation, aucune image qui attend ». (h) **§4**, le commentaire des deux canaux : « written by `ChannelOut` (`DrawDeltas`: at most one value per row, `Add` or `Changed` carrying the whole `RenderedMesh`, the step `Header` with `COMPLETE` and the removals in the head case; `AddedPlacements`: at most one per row); whether a render row moved is read by `SceneIntake` on the placement lanes it takes, through its copy of the entity → place table »
7. **`SceneIntake` lit deux listes de voies par pas** (§3.4, « Qui écrit quoi », point 1 ; §3.5) : `TakenSlot::channel(channel, step)` rend `StepLanes { head, blocks }` (`frame.md` amendement 57 point 8 (b)) : les voies de tête (en-tête du pas et retraits de chaque écrivain, dans l'ordre des rangs) d'abord, puis les voies des blocs, dans l'ordre ; `TakenSlot::placements` ne change pas. Rien n'est copié : les voies prises sont rendues à la réserve après le compteur des images en vol
8. **Défauts, C-10 et C-11.** **D4** oui : aucune allocation dans l'image, la table des sources grandit par blocs au point de service ; *vérification* : `image_allocates_nothing_once_warm`. **D7** oui : rien ne change au rendu piloté par la carte ; *vérification* : les essais de `rendu-L1`. **D16** oui : `scene_version` ne monte qu'aux quatre valeurs du point 5, et une entité sans place qui bouge n'allume aucune passe ; *vérification* : `a_moving_entity_without_a_place_keeps_the_view_held`. **D15** oui : rien n'attend ; *vérification* : le même essai d'allocation et la latence de §12, inchangés. Les autres défauts : sans objet pour cette note (aucun objet, aucun shader, aucune I/O, aucun réseau neufs) ; *vérification* : la relecture. **C-10** : moins de travail par pas (plus de seconde requête dans l'extraction, une recherche de maillage seulement quand la source change, aucune passe quand ne bougent que des entités sans place) ; **C-11** : l'image ne change pas
9. **État de l'art (DEC-313) : sans objet pour les méthodes propres de cette note**, vérifié le 2026-12-14 : une seule valeur qui remplace l'état d'une instance, une valeur gardée par place pour éviter une recherche, et un parcours arrêté au premier trouvé sont des choix locaux, sans algorithme neuf, que rien de publié ne fait mieux à ce grain ; l'état de l'art de ce qui est neuf ici (la sortie rangée par bloc, le curseur du lecteur, l'échange des tampons) est celui de `frame.md` amendement 57 point 16
10. **Ce qui change au lot `rendu-L1`** : l'extraction écrit par `ChannelOut<DrawDeltas>` et `ChannelOut<AddedPlacements>`, après sa requête, par suite de lignes (`fill(view.block(), …)`), sa tête par `head`, et lit `PublishSince` ; elle n'a plus de seconde requête sur `GlobalPlacement` ; `SceneIntake` garde la source du maillage par place (compte `render.scene.mesh_sources`), établit le fait « une ligne de rendu a bougé » sur sa table entité → place, et suit la règle de `scene_version` du point 5 ; ses essais : la publication complète (le drapeau de tête, même pour un monde vide), `a_rendered_row_gives_one_value`, `a_moving_entity_without_a_place_keeps_the_view_held`, et `a_changed_row_keeps_its_mesh_source` (un `Changed` à source inchangée ne cherche pas la clé ; faute posée : une recherche à chaque `Changed`). Ce lot attend `frame-canaux-modules`, comme il l'attendait déjà (§14.1)

### Amendement 3 (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après sept lectures de conformité et sa relecture des reprises de la septième (`5ca0da6bd`), point 20 porté (`9c6771a31`)**, avant tout code, comme DEC-319 le demande ; écrit par l'architecte, branche `design/geometrie-massive`, partie de `develop` à `e1758dd0d`, `develop` repris à `0420b3821` ; **repris après quatre conformités** (la première : G1 à G3, M1 à M9, F1 à F9 ; la seconde : G-1 à G-4, M-a à M-g, f1 à f8 ; la troisième : G-A à G-C, M-1 à M-11, f-1 à f-14 ; la quatrième : G-1 à G-3, M-A à M-I, f-a à f-h ; la cinquième : G-1, M-1 à M-8, f-1 à f-7 ; la sixième : G-1, M-1 à M-5, f-1 à f-6 ; la septième, qui le juge validable : M-1 à M-4, f-1 à f-8) et après deux précisions du mainteneur du 2026-12-14 (« faire mieux » qu'Unreal, pas pareil, et signaler les meilleures techniques trouvées ; « il faut que ça fonctionne sur tous les OS, pas uniquement sur Apple ») ; les décisions de l'agent qui conduit (DEC-090) aux points 4.2, 4.4, 4.7, 4.8, 12 et 19 ; numéro vérifié le 2026-12-14 sur `develop` et sur les branches locales : aucun autre amendement 3 ; **pour DEC-319** (« Avancer la géométrie massive ») : la part de la géométrie virtualisée de P10 qu'il faut pour **ne jamais faire moins bien que le moteur étudié sur la scène « énorme maillage » de CMP-2, ni en images par seconde, ni en mémoire de géométrie résidente, ni en taille sur disque (visée : **strictement moins**), ni en fidélité d'image, ni en vitesse d'arrivée du détail, ni en temps de construction** (DEC-069), **sur toutes les plateformes** (DEC-148, DEC-142), et rien de plus ; **la question 8 du §13.4 est tranchée (b) par le mainteneur** ; **aucune promesse retirée (DEC-264)** : ce que ce design promettait reste (le format du §3.7 reste celui des maillages sans hiérarchie), et P10 garde tout ce qui n'est pas avancé (point 5) ; **un sous-module neuf, `render_dense`** ; **trente-huit réglages neufs**, et huit réglages existants qui prennent un sens de plus ; **six lots neufs** (`geometrie-compacte`, `rendu-hierarchie`, `rendu-flux-geometrie`, `flux-gdeflate`, `rendu-tramage-micro`, `bench-cmp-massive`, ce dernier découpé de `bench-cmp`), **trois lignes de lot changées** (`geometrie-niveaux`, `geometrie-hierarchie`, `bench-prep-tramage-micro`) et **quatre demandes à `gpu.md`** (point 14 ; leurs numéros accordés à la fusion par l'agent qui conduit) ; aucune crate neuve ; **deux dépendances externes neuves**, en Rust pur et sous licence MIT, un écart à la stack déclaré (point 4.8) : `lz4_flex` 0.14.2 et `ruzstd` 0.9.1, sans leurs options par défaut, sans aucune dépendance tirée ; aucun `unsafe` neuf hors des frontières. Le statut et le bloc « Validation » ne changent pas.) : la géométrie dense, avancée de P10

1. **Résumé pour le mainteneur.** Sur une scène faite d'**un seul maillage énorme** (une grotte, une
   statue numérisée, un relief de cent millions de triangles), le moteur étudié affiche à peu près
   autant de triangles qu'il y a de pixels, quelle que soit la taille du maillage ; il dessine les
   triangles minuscules par un programme de calcul ; il ne garde sur la carte que le détail dont la vue
   a besoin, lu du disque à la demande ; et il garde sur disque un format compressé. Ce design, tel que
   validé, ne choisissait le détail qu'**objet par objet** : un maillage énorme vu de l'intérieur aurait
   gardé tout son détail, même au loin, et perdu (§13.2). Cet amendement avance **six morceaux**, et
   seulement eux : (a) la **construction de la hiérarchie** des paquets de triangles ; (b) un **format
   en mémoire qui garde la précision du format validé** ; (c) le **choix du détail par morceau de
   surface**, à l'erreur d'un pixel, avec une marge contre le clignotement ; (d) le **tri des paquets
   par la carte**, caché ou pas, sans retard ; (e) la **résidence par morceau sous un budget plus petit
   que le sien, et la lecture du disque compressé à la demande**, sans jamais de trou ; (f) le **dessin
   logiciel des triangles minuscules**, pris seulement là où la mesure le dit plus rapide. **Chaque
   morceau a son chemin sur chaque plateforme** (Windows, Linux, Android, macOS, iOS, consoles ; point
   14) : la machine de mesure n'en est qu'une. **La première image 3D n'attend rien de neuf** : aucun
   de ces lots n'est sur son chemin ; ils passent avant toute mesure de CMP-2. **Restent à P10** : le
   transcodage des pages par la carte comme chemin par défaut, les ressources éparses, les ombres
   virtuelles, les rayons, le feuillage, les objets déformés. Le point 11 bis dit, honnêtement, **ce qui est meilleur que lui, ce
   qui est seulement à égalité, et ce qui viendra plus tard**.

2. **Le problème, chiffré** (ordres de grandeur **calculés**, non mesurés ; tous à mesurer par les
   bancs du point 12). Écran pris pour exemple : 4 112 × 2 658 pixels (1,09 × 10⁷, l'écran de la
   machine de mesure du moment, jamais une référence, DEC-148). Maillage de 10⁸ triangles, vu de
   l'intérieur.
   - **Détail objet par objet** (ce design avant l'amendement) : le niveau retenu est celui qu'exige
     le point le plus proche ; après le tronc de vision (de l'ordre du quart) et l'occlusion, il reste
     de l'ordre de **10⁷ à 2,5 × 10⁷ triangles**, presque tous plus petits qu'un pixel (§13.2) ; à
     10⁹ triangles de source, **dix fois plus** : le coût suit la taille du maillage.
   - **Détail morceau par morceau à un pixel d'erreur** : de l'ordre d'un triangle pour 1 à 4 pixels
     visibles, soit **3 × 10⁶ à 10⁷ triangles**, et ce nombre **ne dépend plus de la taille de la
     source** : il suit les pixels. Le moteur étudié est dans ce cas.
   - **Le dessin des triangles d'un pixel par le circuit de la carte** : la carte travaille par carrés
     de 2 × 2 pixels, donc au moins quatre fois le travail utile pour un triangle d'un pixel, et, sur
     les cartes à tuiles (Apple, Arm, Qualcomm), chaque triangle passe par le tampon des sommets de la
     tuile, dont le débordement coupe la passe (« rendu partiel », §3.14). À 2 × 10⁹ triangles par
     seconde (**ordre de grandeur supposé**, qu'aucun fabricant ne publie pour ce cas) : **5 à 12 ms**
     pour la première forme, **1,5 à 5 ms** pour la deuxième ; le dessin logiciel est donné « 3 fois
     plus rapide que le matériel en moyenne » par Karis (SIGGRAPH 2021, sur sa carte), soit **0,5 à
     1,7 ms**.
   - **La mémoire résidente** : le moteur étudié ne garde sur la carte que son **réservoir de flux, 512
     Mio par défaut, et ses pages racines** (spec §7 : 512 par défaut ; pages racines allouées d'abord
     par 2 048 pages de 32 Kio, soit 64 Mio, extensibles) : **au moins 576 Mio**. Tout garder résident
     coûterait 1,5 à 2,8 Gio pour 10⁸ triangles.
   - **Le disque** : il garde 11,4 octets par triangle de source **couche générale comprise** (Karis
     2021 : « Compressed sizes are on PC using Kraken at Compression Level 5 »). Le format en mémoire de
     cet amendement en fait environ 18 : il faut un codage propre au disque, plus serré que le sien.
   - **Conclusion** : sans hiérarchie, le plancher de C-10 est perdu d'un facteur de l'ordre de trois
     à dix ; avec la hiérarchie seule, le dessin des triangles minuscules garde un écart de l'ordre de
     trois ; il faut les deux ; et il faut la résidence à la demande et un disque compressé pour ne pas
     perdre en mémoire ni en disque.

3. **Ce qui est avancé, au minimum, et pourquoi chaque morceau est nécessaire pour CMP-2.** La colonne
   de droite ne dit que ce qui est **meilleur** que lui ; ce qui est seulement à égalité est au point
   11 bis.

   | Morceau | Pourquoi CMP-2 le demande (estimé, à mesurer) | Ce qui le livre | Ce qui y est meilleur que le moteur étudié |
   |---------|-----------------------------------------------|-----------------|---------------------------------------------|
   | (a) **la hiérarchie construite** : groupes de paquets voisins simplifiés ensemble, bords verrouillés, erreurs monotones, sphères emboîtées, une forêt d'arbres larges par maillage | sans elle, aucun choix du détail par morceau (point 2, premier tiret) | `geometrie-niveaux`, `geometrie-hierarchie` | erreurs en flottants de 32 bits (lui : demi-flottants, NAN-F10) ; construction bornée en mémoire (NAN-F11) et identique à l'octet quel que soit le nombre de fils (INV-7, non établi chez lui) |
   | (b) **le format en mémoire** : normales et coordonnées de texture en 16 bits comme le format validé, repère tangent compact, positions à largeur variable, bandes à accès direct, sommets partagés dans un groupe (point 4.2) | les octets lus par image | `geometrie-compacte` | une image plus fidèle par défaut : normales de 16 bits par axe (lui : 8 par défaut, jusqu'à 15, spec §7) ; tangentes gardées par défaut, angle sur 12 bits (lui : déduites au pixel par défaut, explicites en option sur 7 bits par défaut, jusqu'à 12, spec §7 : une égalité de capacité, un meilleur défaut) |
   | (c) **le choix du détail par groupe**, sous `render.lod.error_px`, **avec une marge** (point 4.3) | ramène 10⁷ à 2,5 × 10⁷ triangles à 3 × 10⁶ à 10⁷ | `rendu-hierarchie` | une marge qui garde la couverture exacte (lui : aucune) ; un fondu par groupe en option ; une erreur bornée par la taille du groupe |
   | (d) **le tri des paquets par la carte** : tronc, cône, taille, **occlusion en deux phases** avec bits par paquet et par groupe, listes de rejet par défaut (point 4.5) | vue de l'intérieur, la plus grande part est cachée (5 à 10 couches, estimé) | `rendu-hierarchie` sur `rendu-occlusion` | un débordement ne dessine jamais deux fois une surface ni n'en perd une, décidé avant la phase 1 (lui : troncature silencieuse, NAN-F6) |
   | (e) **la résidence par groupe et le disque compressé** (points 4.7 et 4.8) | sans elle, 2,5 à 5 fois sa mémoire résidente ; sans le codage, 1,6 fois son disque | `rendu-hierarchie`, `rendu-flux-geometrie` | une unité de résidence sept à huit fois plus fine que sa page ; un budget plus petit, racines comprises (de l'ordre de 50 à 110 Mio de moins à 4 112 × 2 658, estimé, place perdue de l'allocateur comprise) ; anticipation par le mouvement de la caméra (NAN-F2) ; jamais d'arrêt sur racines (NAN-F1) ; le disque : **à égalité visée, strictement moins à montrer** par le banc |
   | (f) **le dessin logiciel des triangles minuscules**, pris par la table mesurée (point 4.6) | un écart de l'ordre de trois sur le tramage | `rendu-tramage-micro` | les grands triangles au circuit **sans effet de bord dans le fragment** (l'élimination des surfaces cachées des cartes à tuiles gardée ; lui l'écrit par atomique, spec §4.1 point 7) ; un repli en deux passes de 32 bits sans atomique de 64 bits (lui : pas de géométrie virtualisée) |

   **Ce qui n'est pas avancé, parce que CMP-2 n'en a pas besoin** : le point 5.

4. **Comment, morceau par morceau.**

   4.1. **La hiérarchie construite** (`t3dd_geometry`, `geometrie-niveaux` puis `geometrie-hierarchie`).
   L'idée publiée vient de Cignoni et al. (*Batched Multi Triangulation*, IEEE Visualization 2005).
   Notre construction : (1) le premier niveau est celui de `geometrie-L1` ; (2) à chaque niveau, les
   paquets sont **regroupés** par voisinage (arêtes communes, puis proximité), en groupes d'environ
   `render.dense.group_target` paquets ; (3) chaque groupe est **simplifié** par notre simplificateur
   (`geometrie-niveaux`, DEC-146) à `render.lod.reduction_permille` de ses triangles, **les sommets
   partagés avec un autre groupe verrouillés** (par position) : **aucune fissure** ; (4) le résultat est
   redécoupé en paquets, qui forment le niveau suivant ; (5) un groupe dont la simplification garde plus
   de `render.dense.stall_permille` de ses triangles est **calé** : ses paquets deviennent des racines,
   compté (`stalled_groups`) ; la construction s'arrête quand il ne reste qu'un groupe, ou que tous
   calent. **Les racines sont bornées** par `render.dense.roots_max_permille` de la source (au-delà,
   dit au rapport, `roots_over_bound`) ; leur mémoire est comptée et entre dans le budget résident
   (point 4.7) ; un maillage dont les racines ne tiennent pas dans ce budget est refusé par le code
   existant `render.scene_over_budget`, jamais un arrêt. **Les deux coutures de `geometrie-L1`** :
   `G/src/grid.rs` reçoit la borne d'étendue d'un paquet de la disposition (16 bits pour le §3.7 ; 31
   bits pour le format du point 4.2) **et, pour ce format, borne aussi l'étendue du maillage à 2³¹ − 1
   pas** (f-1 : la borne de `grid.rs`, ±(2³¹ − 1) depuis l'origine, permettrait une étendue de 2³² − 2
   pas, qu'une racine ne tiendrait pas) : au-delà, la grille grossit, dit par
   `geometry.precision_lowered` ; `G/src/cluster.rs` reçoit cette borne en paramètre au lieu de 16 bits,
   et une entrée « région » qui découpe en paquets les triangles d'un groupe simplifié, arêtes de bord
   comptées. **Erreurs et sphères** : l'erreur d'un groupe est le maximum de l'erreur mesurée de sa
   simplification et de celles de ses enfants (monotone ; vérifiée, refus `geometry.error_not_monotone`
   sinon) ; la sphère de détail d'un groupe englobe celles de ses enfants. **L'erreur compte l'écart des
   normales**, comme le fait aussi le moteur étudié (sa simplification pondère normales, tangentes,
   couleurs et coordonnées, spec §4.1 point 4 ; c'est donc une égalité, point 11 bis) : le maximum de
   l'écart géométrique et de `render.dense.normal_error_weight` fois l'écart des normales ramené en
   mètres (le sinus de l'angle, multiplié par le rayon du triangle d'origine) ; **ce terme est déjà borné
   par la taille du triangle qui le porte** (le sinus ne dépasse pas 1), l'équivalent de la borne par
   l'aire cumulée des triangles que le moteur étudié applique à son erreur : une égalité. Des erreurs
   d'attributs trop hautes épuisent le budget de flux (zeux.io, *Billions of triangles redux*, 2026 :
   la borne par la longueur des arêtes fait passer la géométrie de 996 à 941 Mo, la borne par l'aire
   cumulée à 678 Mo, et l'auteur écrit « this problem has already been solved in Unreal Engine: their
   simplifier clamps the computed error to the accumulated triangle area ») ; **la borne par la plus
   longue arête du groupe reste en filet** ; `bench/rendu-dense` publie la mémoire résidente en fonction du poids. **Le
   simplificateur** doit savoir, en plus : verrouiller des sommets donnés, rendre l'écart des normales,
   et simplifier **une région** sur des tableaux locaux (zeux.io, 2025 : effacer un tableau à la taille
   du maillage par groupe dominait la construction). **L'en-tête** garde ses 64 octets ; son champ
   `group` porte **le groupe dont le paquet est un enfant** ; dans un maillage **sans** hiérarchie, il
   reste **0** (l'essai de `crates/t3dd_geometry/tests/build.rs` tient) ; dans un maillage à hiérarchie,
   une racine porte **`NO_GROUP = u32::MAX`**, écrit dans `shaders/meshlet.slang` et essayé
   (`root_meshlet_has_no_group`) ; `self_error` vaut l'erreur du groupe qui l'a produit (0 au premier
   niveau), `parent_error` celle du groupe dont il est l'enfant (`+∞` pour une racine). `page` reste
   réservé à P10. `MESHLET_FORMAT_VERSION` monte d'un cran. **L'indice d'un paquet dans la hiérarchie**
   est son rang dans le tableau des en-têtes du maillage, niveaux à la suite, et, dans un niveau,
   groupe-enfant après groupe-enfant (l'unité de résidence, point 4.7) ; c'est l'indice de ses bits de
   visibilité. Trois tableaux neufs, `Pod` : les **groupes** (`MeshletGroup`, 32 octets : sphère de
   détail, erreur en mètres, premier enfant, nombre d'enfants, niveau), les **origines** (4 octets par
   paquet : le groupe qui l'a produit, `NO_GROUP` au premier niveau) et la **forêt** (`TreeNode`, 48
   octets, point 4.4), générés d'une source Slang (`shaders/hierarchy.slang`). **Déterminisme** : mêmes
   octets avec 1, 4 ou tous les fils. **Mémoire de pointe** bornée par `render.dense.build_budget_mib` ;
   au-delà, refus `geometry.build_over_budget`, et le maillage suit le point 4.9. **Qui en reçoit une** :
   un maillage d'au moins `render.dense.min_triangles` triangles, quand `render_dense` est pris.
   **Esquisse** :

   ```rust
   // t3dd_geometry — lots geometrie-hierarchie and geometrie-compacte
   pub const NO_GROUP: u32 = u32::MAX;
   pub struct HierarchyParams { pub group_target: u16, pub reduction_permille: u16, pub stall_permille: u16,
                                pub roots_max_permille: u16, pub normal_error_weight: f32, pub tree_arity: u8,
                                pub build_budget_bytes: u64, pub compact: CompactParams }
   pub struct CompactParams { pub normal_bits: u8, pub tangent_angle_bits: u8, pub keep_tangents: bool, pub uv_bits: u8 }
   pub struct MeshletHierarchy { /* groups: [MeshletGroup], origins: [u32], nodes: [TreeNode], level_roots, depth, report; Pod arrays */ }
   #[repr(C)] pub struct MeshletGroup { /* 32 bytes, generated from shaders/hierarchy.slang */ }
   #[repr(C)] pub struct TreeNode { /* 48 bytes, generated from shaders/hierarchy.slang */ }
   pub fn build_meshlet_hierarchy(data: &MeshData<'_>, mesh: &BuiltMesh, params: &HierarchyParams)
       -> Result<MeshletHierarchy, GeometryError>;
   ```

   4.2. **Le format en mémoire** (`geometrie-compacte`). Il vaut pour les maillages à hiérarchie (une
   disposition `Compact` de plus dans `AttributeSet`) ; le format du §3.7 reste celui des autres. Chaque
   lecteur passe par **une seule bibliothèque de lecture**, `shaders/compact.slang`, importée par le
   tramage du circuit, le dessin logiciel et `surface.slang`. **La beauté prime** (décision de l'agent
   qui conduit) : la mémoire résidente est tenue par le budget du point 4.7, le disque par le codage du
   point 4.8, pas par des bits retirés.
   - **Positions à largeur variable** : l'origine du paquet dans la grille du maillage (les 12 octets du
     §3.7) et, dans les bits 16 à 30 du mot `displacement_bound` (le bit 31 reste réservé), **trois
     largeurs de 5 bits** (0 à 31 bits par axe) ; un sommet est un décalage entier, exactement la
     position du §3.7 ; deux paquets qui partagent un sommet le décodent à la même valeur : **aucune
     fissure**.
   - **Normales** octaédriques sur `render.dense.normal_bits` bits par axe, **16 par défaut** (le format
     validé ; lui : 8 par défaut, spec §7). **Tangentes** (M-9), quand le maillage les donne
     (`render.dense.tangents = stored`, le défaut, comme le format validé) : **un repère compact**, la
     normale ci-dessus plus **l'angle de la tangente autour d'elle** sur `render.dense.tangent_angle_bits`
     bits (**12 par défaut**) et le bit d'orientation (zeux.io, *Quantizing tangent frames*, 30 avril
     2026 : `oct11x2+a10` tient le repère en 32 bits avec une tangente à 0,09° d'erreur moyenne et une
     normale meilleure que le SNORM de 10 bits) ; à 2 × 16 bits plus 12 bits plus 1, soit 45 bits au lieu
     de 65 pour la forme du §3.7, l'angle tombe à 0,09° par pas, une erreur moyenne de l'ordre de 0,02°,
     sous les 0,033° du SNORM de 10 bits ; décodage : de l'ordre de 50 opérations (même source).
     `derived` (la tangente reconstruite au pixel, la forme du moteur étudié) reste une option mesurée.
   - **Coordonnées de texture** sur la plage du paquet (`uv_ranges`, amendement 1 point 6), sur
     `render.dense.uv_bits` bits, **16 par défaut**, sur une grille commune au jeu : **sans fissure de
     texture**.
   - **Le format à 10 bits** (normales et coordonnées sur 10 bits) reste **une option mesurée**, prise
     seulement si son image reste strictement plus fidèle que celle du moteur étudié (point 12).
   - **Couleurs de sommet** : celles de l'amendement 1 point 5, inchangées.
   - **Indices en bandes généralisées à accès direct** (Kuth et al., 2024 ; le moteur étudié range aussi
     ses index en bandes, spec §4.1 point 6 : une égalité de principe). Par paquet, **trois masques de
     bits par triangle** (quatre mots de 32 bits chacun pour 128 triangles) : **redémarrage** (le
     triangle ouvre une bande neuve et émet trois coins), **côté** (de quel côté la bande tourne),
     **neuf** (un bit par coin émis : le coin est un sommet propre neuf, rangé dans l'ordre du premier
     emploi, donc sans indice) ; puis la liste des indices de 8 bits des coins **repris**. **Le triangle
     `t` se décode seul** (f-2) : son premier coin émis a le rang `e = t + 2·r`, `r` le nombre de
     redémarrages avant `t` (`countbits` sur le masque des redémarrages) ; chaque coin émis de rang `k`
     vaut, s'il est neuf, le nombre de bits « neuf » avant `k` (`countbits`), sinon l'entrée de rang
     `k − ce nombre` de la liste des repris ; un triangle qui n'est pas un redémarrage reprend ses deux
     autres coins du triangle d'avant, choisis par le bit de côté, et, si le côté vient de changer, du
     dernier triangle de l'autre côté, trouvé par `firstbithigh` sur le masque des côtés ; une dizaine
     à une vingtaine d'opérations sur entiers. **Ordonnanceur glouton**, l'optimal par programme linéaire
     en option du banc. **Recompté** (estimé) : 3 bits de masques par triangle plus environ un coin repris
     tous les quatre triangles à 8 bits, **environ 0,8 octet par triangle**.
   - **Comment chaque chemin de tramage les lit, et à quel coût** (estimé, à mesurer par
     `bench/rendu-dense`, sur chaque plateforme) : **`instances`** : chaque appel du shader de sommets
     décode son triangle et lit son sommet (trois décodages par triangle) ; **`indices`** : le calcul qui
     écrit la liste compacte décode une fois par triangle et écrit trois indices de 32 bits (12 octets
     transitoires par triangle tramé) ; **`mesh`** : une voie par triangle et une par sommet, chacun
     décodé une fois, la forme la moins chère ; **le dessin logiciel** suit la forme `mesh`. Le coût entre
     dans la table mesurée par carte (`raster_path`, §3.13).
   - **Table de réemploi des sommets** : un sommet appartient au premier paquet **du même groupe-enfant**
     qui l'emploie ; les autres le **nomment** par une **référence de 16 bits** (f-3) : bits 0 à 7, le
     rang du sommet dans son paquet propriétaire ; bits 8 à 15, l'écart entre le rang du paquet qui nomme
     et celui du propriétaire (1 à 255) ; deux références par mot, après les sommets propres. **Jamais
     hors du groupe**, l'unité de résidence (essai `references_never_leave_their_group`). **Le sens des
     champs de l'en-tête dans ce format** : « début des sommets » est l'indice du mot du flux des
     sommets où commencent les sommets propres, suivis du nombre de références puis des références ;
     « début des triangles » est l'indice du mot du flux des bandes où commencent les trois masques puis
     la liste des repris ; « nombre de sommets » compte les sommets propres.
   - **Taille en mémoire** (estimé, à mesurer) : par sommet propre, 3 × 11 bits de position, 32 bits de
     normale, 32 bits de coordonnées : environ 12 octets (environ 14 avec le repère tangent) ; environ
     0,5 sommet propre par triangle : 6 octets ; références : environ 0,35 ; bandes : environ 0,8 ;
     en-tête et plages : environ 0,8 ; tableaux de la hiérarchie : environ 0,05 ; soit **environ 8 octets
     par triangle de la hiérarchie** (environ 9 avec tangentes), et, à 2,04 triangles de hiérarchie par
     triangle de source (882 × 10⁶ pour 433 × 10⁶, Karis 2021), **environ 16 octets par triangle de
     source résident**. C'est le format que la carte lit ; le disque en garde un autre (point 4.8).
   - **Le risque, dit** : la lecture de champs de largeur variable coûte du calcul ;
     `bench/rendu-dense` mesure ce format contre le §3.7 sur chaque carte disponible ; un écart en
     défaveur des images par seconde au-delà du bruit est un défaut à corriger dans le format (largeurs
     alignées, lecture par mots), jamais une perte acceptée sans le dire au mainteneur.

   4.3. **Le choix du détail, par groupe, avec une marge.** Pour une vue, `e(G)` est l'erreur du groupe
   `G` projetée en pixels : son erreur en mètres, mise à l'échelle par le plus grand axe de l'instance
   (leçon D-5 de Trillion3D), au point de sa sphère le plus proche de la caméra, comparée au seuil
   `τ = render.lod.error_px` (multiplié par le biais de la vue et de l'instance, et exprimé en pixels
   **de la sortie** : quand la vue rend à une définition plus basse que la sortie, pour un agrandisseur,
   le détail ne baisse pas pour autant, f-11 ; EX-4 de la spec).
   - **La décision est une fonction pure, la même partout** : **`refine(G)`** vaut vrai si et seulement
     si (1) la sphère de `G` est dans le tronc, (2) les enfants de `G` sont résidents (la table de
     résidence **figée pour toute l'image**), et (3) `e(G) > τ`, ou bien le bit « à affiner » de `G`
     **dans la couche de l'image d'avant** était levé et `e(G) > τ·(1 − h)`,
     `h = render.dense.hysteresis`. Elle ne lit jamais la couche en cours d'écriture. Le groupe d'un
     paquet se lit dans son en-tête, celui qui l'a produit dans `origins` : toute passe, toute phase,
     avec ou sans listes de rejet, calcule la même décision.
   - **La règle de la coupe** : un paquet `c`, enfant de `Q` et produit par `P`, est **dessiné** si
     `refine(Q)` et non `refine(P)` (une racine : `Q = NO_GROUP`, toujours vrai ; un paquet du premier
     niveau : `P = NO_GROUP`, toujours faux).
   - **Pourquoi la couverture reste exacte** : il suffit que `refine(P)` entraîne `refine(Q)` pour tout
     `P` plus fin que `Q`. (1) Le tronc : la sphère de `P` est dans celle de `Q`. (2) La résidence : la
     règle de fermeture du point 4.7. (3) L'erreur : `e(P) ≤ e(Q)` ; avec la marge, si `refine(P)` vient
     du bit, `P` était à affiner à l'image d'avant, donc `Q` aussi (par récurrence depuis la première
     image), et `e(Q) ≥ e(P) > τ·(1 − h)`.
   - **La couche de l'image** : effacée d'abord ; le parcours y écrit `refine(G)` pour chaque groupe
     qu'il décide ; un groupe non décidé y vaut « pas à affiner ». C'est juste : le parcours n'élague que
     ce qui est hors du tronc ou ne peut contenir aucun groupe à affiner ; une région en « racines
     seules » (point 4.5) ne décide aucun groupe. Le bit est un **historique de la vue**, sous
     `render.cull.meshlet_bits_budget_mib` ; sans bits, la règle prend `τ` seul : juste, sans marge.
   - **Le coût de la marge** (estimé) : au pire **+38 %** de triangles à `h = 0,15` (`1/0,85²`), si toute
     la coupe était dans la bande ; **de l'ordre de +5 à +20 %** en mouvement. `render.dense.hysteresis`
     est réglé par `bench/rendu-dense` entre 0 et 0,3 (bascules par seconde contre triangles).
   - **Forcer** : un niveau forcé `k` devient le seuil en mètres `E_k`, la plus grande erreur des paquets
     du niveau `k` : la coupe reste exacte (`forced_level_gives_a_valid_cut`).
   - **Raccourci** : une instance dont aucun groupe producteur de ses racines ne peut être à affiner même
     avec la marge (sous `τ·(1 − h)`) dessine ses racines sans parcourir la forêt (la forme de
     `vk_lod_clusters`).
   - **Le fondu tramé par groupe**, en option éteinte : quand un groupe change d'état, ses enfants et ses
     sorties sont dessinés ensemble pendant `render.lod.dither_ms` sous deux motifs complémentaires ;
     l'âge du changement est un octet par groupe, en images, saturé à 255 ; allumé par
     `render.lod.dither`. Sur la surface, la couverture reste exacte pixel par pixel ; à la silhouette,
     les deux contours diffèrent d'au plus l'erreur du groupe, sous `τ` pixels : un pixel de cette bande
     peut montrer le fond une image sur deux pendant le fondu ; mesuré par la mire `object-detail`, d'où
     le défaut éteint.

   4.4. **Le parcours sur la carte : une forêt d'arbres larges, par tours.** **Un arbre par niveau du
   graphe**, comme l'étalon `clusterlod`, mais **de 32 enfants par nœud** (`render.dense.tree_arity`,
   une voie d'un groupe SIMD par enfant ; la largeur est lue de l'appareil, demande G-R1) et **sans
   arbre d'arbres** : les racines des arbres de niveau sont semées par l'étape des instances, qui saute
   un niveau dont aucun groupe ne peut être à affiner. **Pourquoi par niveau** : les erreurs d'un niveau
   sont du même ordre, l'élagage par l'erreur coupe net. **Pourquoi large** : 10⁸ triangles font de
   l'ordre de 5 × 10⁴ groupes au premier niveau ; 32 enfants les tiennent en **4 tours**, là où quatre
   enfants en demandent de l'ordre de 8. **La construction** : par étages, nœuds rangés par l'ordre de
   Morton du centre de leur sphère, pris par paquets de `tree_arity` ; le regroupement de l'étalon
   (`meshopt_spatialClusterPoints`) est comparé au banc (DEC-130). **Un nœud** (`TreeNode`, 48 octets) :
   la sphère qui englobe les sphères de son sous-arbre, la plus grande erreur de groupe, la plus petite
   erreur de production, premier enfant, nombre et sorte des enfants, et **les bornes de son sous-arbre**
   (nombres de nœuds, de groupes et de paquets). **Élagage prudent** : un sous-arbre est laissé quand
   aucun groupe ne peut être à affiner (sous `τ·(1 − h)` au point le plus proche) ou quand il est hors du
   tronc ; laisser un sous-arbre « trop grossier » n'est pas pris (la marge pourrait alors dessiner deux
   fois). **Deux formes du parcours, toutes deux écrites** (M-7, DEC-142), choisies par la ligne
   `traversal` de la table (`render.dense.traversal`) :
   - **par tours**, partout : un tour est un lancement indirect, un groupe SIMD par paire (instance,
     nœud) ; le dernier groupe arrivé (compteur atomique) écrit les arguments du tour suivant, sans
     attente active. Le nombre de tours est la plus grande profondeur d'arbre des maillages résidents,
     connue au point de service ; un maillage plus profond fait réenregistrer la contribution en fond, et
     d'ici là ses instances dessinent leurs racines, comptées ;
   - **par fils persistants** (Karis 2021 : « 25 % faster on average », sur PC) : un seul lancement, une
     file partagée, sans vidange entre niveaux, **permis sous toutes les API** (G-2 de la quatrième
     conformité). **Sûr sans garantie de progression** : un groupe qui trouve la file vide alors qu'il
     reste du travail en cours n'attend qu'au plus `render.dense.persistent_spin_limit` tours, puis sort ;
     aucun groupe n'attend donc sans fin un autre ; à la fin du lancement, tous les producteurs ont fini
     et tout est écrit, et **un lancement indirect de la forme par tours prend ce qui reste**. **Le
     protocole de la file** (M-3) : chaque case porte une **marque « prête »** (le numéro du passage
     d'écriture) ; un producteur prend sa case par une addition atomique sur la queue, y écrit l'élément,
     puis publie la marque par une écriture atomique de **relâche** ; un consommateur prend un indice par
     une addition atomique sur la tête, puis lit la marque par une lecture atomique d'**acquisition** ;
     s'il a pris une case **réservée mais pas encore prête**, il n'attend qu'au plus la même borne, puis
     **range l'indice pris dans une liste de reste** (addition atomique) et sort. **La liste de reste**
     tient au plus une entrée par groupe persistant (un groupe entier ne prend qu'un indice à la fois, par sa première voie, et sort aussitôt qu'il en range un) : sa
     capacité est le nombre de groupes du lancement, connu à l'enregistrement. **Un indice pris au-delà de
     la capacité de la file** est rendu sans lecture, et la poussée qui l'aurait rempli a déjà levé le
     bit « débordée » de son instance (point 4.5, région grossière). **Le relais par tours** lit la liste
     de reste et les cases de [tête, queue), **chacune seulement si sa marque vaut le numéro du passage**
     (la tête peut dépasser la queue quand des consommateurs prennent un indice sur une file vide : une
     case d'un passage d'avant n'est jamais reprise) ; aucun élément n'est perdu, aucun n'est repris deux
     fois. Un compteur des éléments en vol dit quand la file est finie. **L'ordre mémoire, par API, lu au
     démarrage** (sinon, la forme par tours) : Direct3D 12, tampons `globallycoherent`,
     `DeviceMemoryBarrier()` **entre l'écriture de l'élément et la marque, et après la lecture de la
     marque, avant la lecture de l'élément** (HLSL n'a pas d'atomique d'acquisition) ; Vulkan, le modèle
     mémoire (atomiques de portée `Device`, sémantique `Release` et `Acquire`) : `vulkanMemoryModel` et
     `vulkanMemoryModelDeviceScope` sont requises par Vulkan 1.3, le plancher de `gpu.md` (`vulkan-L1`),
     donc toujours présentes ; la lecture n'est qu'une vérification ; Metal, seulement si la version du
     langage lue est **MSL 3.2 ou plus et la carte une carte d'Apple** (famille Apple lue) : la
     spécification du langage de Metal (version 4.1, §4.8 `coherent(device)`, §6.16.2 `thread_scope`,
     §6.16.3 `atomic_thread_fence`) réserve ces fonctions aux puces d'Apple ; sur une carte séparée (Mac
     à processeur Intel), **par tours**, et le choix forcé `persistent` y est refusé et dit. **La forme
     selon la version** (§6.16.1) : sous MSL 3.2 à 4.0, une barrière ne prend que `memory_order_seq_cst`,
     donc des barrières `seq_cst` de portée `thread_scope_device` autour d'atomiques relâchés, les
     tampons de la file en `coherent(device)` ; dès MSL 4.1, la marque publiée en relâche et lue en
     acquisition ; consoles, le kit ; **sous
     WebGPU, des atomiques relâchés sans barrière de portée appareil : la forme par tours seulement**. La
     sûreté ne dépend plus de `[forward_progress]` ; seule la vitesse en dépend, ce qui est le repli que
     `gpu.md` donne à cette capacité (« algorithmes sans attente active »). **Contexte** (f-1) : Sorensen
     et al., *Specifying and testing GPU workgroup progress models*, OOPSLA 2021 (DOI 10.1145/3485508),
     montrent que les cartes d'Apple et d'ARM ne suivent pas le modèle de progression supposé jusque-là, et
     que la terminaison diffère d'un fabricant à l'autre : d'où une forme qui ne suppose **aucun** modèle
     de progression, la borne et le relais. **Choisie carte par carte** par la ligne `traversal` de la table,
     mesurée par `bench/rendu-dense` (les deux formes, sur chaque plateforme disponible). La demande à
     `gpu.md` de lire la garantie par fabricant devient **facultative** : là où la garantie est lue, elle
     lève seulement la borne. Essai **`persistent_traversal_finishes_without_progress_guarantee`** : sur
     le backend de référence, qui ordonnance à son gré, un groupe retenu exprès **avant** sa prise, puis un
     autre retenu **entre la réservation d'une case et son écriture**, et des cases d'un passage d'avant
     laissées en place ; **et, sur de vraies cartes**, sous l'étape des shaders scellés de la machine
     de mesure et dans `bench/rendu-dense` sur chaque carte disponible, un essai de type « litmus »
     (beaucoup de producteurs retenus au hasard, coupe comparée à la forme par tours, mille passages) :
     le backend de référence ne réordonne rien, et ne peut donc pas voir une barrière manquante ; le
     parcours se termine et donne la
     même coupe que la forme par tours.
   **Coût estimé** (à mesurer) : de l'ordre de 10⁵ à 10⁶ tests de 48 octets par image, soit 5 à 50 Mo
   lus, de l'ordre de 0,1 ms sur une carte de 400 Go/s (la machine de mesure du moment, un exemple, jamais
   supposé). **Plusieurs vues** : une dimension du lancement par vue (Q-12), les vues d'ombre de P3c
   comprises.

   4.5. **L'occlusion en deux phases, avec la hiérarchie, ses files et ses demandes.**
   - **La forme** du §3.10 reste : phase 1, ce qui était visible ; pyramide de la profondeur fraîche ;
     phase 2, tout le reste contre elle. **Le piège** du §3.10 est levé par les bits de groupe : chaque
     paquet dessiné lève son bit et ceux de son groupe-enfant `Q` et de son groupe-producteur `P` ; un
     paquet de la coupe va en phase 1 si son bit était levé ou, nouveau dans la coupe, si le bit de `P`
     ou de `Q` l'était ; jamais une erreur : la phase 2 reteste tout ce que la phase 1 n'a pas tramé.
   - **L'occlusion pendant le parcours, par listes de rejet, prise par défaut** (G-A ; la forme du moteur
     étudié, spec §4.1 points 4 et 6, et de `vk_lod_clusters`, `docs/raster_twopass_culling.md`) : la
     phase 1 du parcours teste aussi instances, nœuds et groupes contre la pyramide **de l'image
     d'avant** ; ce qui y est caché n'est pas descendu mais rangé dans des listes de rejet (instances,
     nœuds, groupes, masque des paquets rejetés), filtrées d'abord contre le tronc courant ; après la
     pyramide fraîche, la phase 2 ne reprend que ces listes. Les décisions de détail y sont les mêmes
     parce que `refine` est pure ; essai `reject_lists_change_no_decision` (un paquet dont la boîte
     dépasse la sphère de son nœud compris). Rien n'est éliminé sur la pyramide d'avant, seulement remis.
     `render.dense.traversal_occlusion` vaut `reject_lists` par défaut ; `off` reste une option, que le
     banc compare.
   - **Les demandes de flux et les âges s'écrivent après le test d'occlusion** (G-A) : un **paquet
     visible** de la coupe (tramé dans sa phase, la phase 2 contre la pyramide fraîche) **pose l'âge** du
     bloc de son groupe-enfant `Q` et **demande les enfants de son groupe producteur `P`** s'ils manquent
     et si `e(P)` dépasse le seuil d'anticipation (point 4.7). Un groupe caché ne demande rien et ne
     rajeunit pas : la mémoire suit **les surfaces vues**, pas les couches cachées.
   - **Les bits** : par instance à hiérarchie et par vue, un bit par paquet de tous les niveaux, deux bits
     par groupe et par couche (à affiner, visible ; deux couches) et, si le fondu est allumé, un octet par
     groupe ; sous `render.cull.meshlet_bits_budget_mib`, comptés par `render.scene.get`.
   - **Toutes les réserves se prennent avant la phase 1.** La passe **`dense_settle`**, entre la fin de la
     coupe (phase 1 du parcours) et le tramage de la phase 1, (1) vérifie qu'aucune poussée n'a été
     refusée par une file des tours (`render.dense.queue_capacity`), une liste de rejet
     (`render.dense.reject_capacity`) ou la liste de la phase 2 (`render.dense.candidate_capacity`), et
     que les bornes des sous-arbres rejetés tiennent dans ce qui reste ; (2) réserve, d'**une addition
     atomique par instance**, la place de toute sa coupe (phases 1 et 2, plus la borne de ses rejets) dans
     la liste visible (`render.cull.visible_capacity`, §3.14).
   - **Le repli, au grain de la région** (M-6) : un débordement ne touche que **le sous-arbre de niveau
     qui l'a causé**. Ce sous-arbre devient une **région grossière** : ses groupes sont tenus pour « pas à
     affiner » pour toute l'image, **dans tous les niveaux plus fins sur la même étendue** (la région est
     la sphère du nœud refusé, et la règle s'applique à tout groupe dont la sphère y est contenue), ce qui
     garde la fonction monotone, donc la couverture exacte : la région montre ses sorties plus grossières,
     le reste de l'instance garde son détail. Une liste des régions grossières, de capacité fixe
     (`render.dense.coarse_regions`), est lue par la fonction `refine` de l'image ; si elle déborde à son
     tour, l'instance entière passe en racines seules (le dernier repli). **Pour l'énorme maillage, le
     repli ne doit pas servir** : les capacités sont **dimensionnées dès l'enregistrement** par les bornes
     des arbres du maillage (une file d'au moins le nombre de nœuds de son plus grand arbre de niveau, une
     liste de la phase 2 d'au moins son nombre de paquets ; pour 10⁸ triangles, de l'ordre de 1 Mio et
     16 Mio) ; seules des milliers d'instances denses à la fois peuvent déborder, et alors une image au
     plus avant que la capacité grandisse ; ces images sont comptées dans C-6 et dans l'écart d'image du
     banc. Compteurs : `render.cull.stats` (`queue_overflow`, `reject_overflow`, `phase2_overflow`,
     `visible_reserve_refused`, régions grossières, instances en racines seules) ; événement
     `render.cull_overflow` (regroupé). Essais `queue_overflow_never_doubles_a_surface`,
     `visible_reserve_is_taken_before_phase_one`, `coarse_region_keeps_the_rest_of_the_instance`.

   4.6. **Le dessin logiciel des triangles minuscules** (`rendu-tramage-micro`).
   - **Le tri** : un paquet va au dessin logiciel si sa sphère se projette sur au plus
     `render.dense.micro_max_px` pixels de diamètre, s'il ne coupe pas le plan proche, et si la ligne
     `micro_raster` de la table de l'appareil dit `software` ; sinon au circuit (§3.13). Les deux sortes
     prennent leur case dans la réserve de l'instance (`dense_settle`), les matériels depuis le début,
     les logiciels depuis la fin.
   - **Le dessin** : un groupe de calcul par paquet ; sommets décodés une fois en mémoire partagée (par
     `compact.slang`), puis un fil par triangle : arêtes en virgule fixe à `render.dense.subpixel_bits`
     bits, la règle de couverture du circuit (centres de pixel, « haut et gauche »), rejet des faces
     arrière et des triangles sans aire, boîte d'au plus `micro_max_px` de côté ; chaque pixel couvert
     écrit **`atomic_max((profondeur inversée << 32) | charge utile)`** dans le **plan logiciel** (64 bits
     par pixel, transitoire, effacé une fois par image). Même code, même virgule fixe à chaque passage :
     même profondeur au bit près.
   - **L'ordre dans une phase** : le circuit d'abord (grands triangles, test de profondeur, élimination
     des surfaces cachées gardée), puis le calcul, qui lit la profondeur du circuit et saute ce qui est
     déjà plus proche.
   - **Le contrat reste un** : `shaders/surface.slang` et la pyramide lisent les deux plans du circuit et
     le plan logiciel et gardent le plus proche (à profondeur égale, la plus grande charge utile).
     `bench/rendu-dense` mesure le coût de cette lecture double (estimé : 8 octets de plus par pixel et
     par lecteur) contre une conversion plein écran, prise si elle gagne.
   - **L'effacement** du plan logiciel : en entier (83 Mio à 4 112 × 2 658), ou par les tuiles écrites à
     l'image d'avant (carte d'un bit par tuile de `render.dense.soft_clear_tile_px` pixels de côté : 21
     Kio au défaut) ; la ligne `soft_clear` tranche.
   - **Les atomiques de 64 bits, plateforme par plateforme** : Direct3D 12, modèle 6.6 (tampons bruts,
     obligatoire ; textures typées si `AtomicInt64OnTypedResourceSupported`) ; Vulkan,
     `shaderBufferInt64Atomics` (tampons) et `shaderImageInt64Atomics` de `VK_EXT_shader_image_atomic_int64`
     (images), lus au démarrage ; Metal, Apple8 sous macOS (minimum et maximum sur tampons et textures),
     Apple9 et plus partout ; consoles, le kit ; WebGPU (export), absent. **Sans elles** : le **plan B en
     deux passes de 32 bits**, par phase, séparées par une barrière, sur un plan de profondeur et un plan
     de charge effacés une seule fois par image : **passe A**, `old = atomic_max(profondeur, d)`, et, si
     le fil a relevé la profondeur, il remet aussitôt à 0 la charge de ce pixel ; **barrière** ; **passe
     B**, aux pixels où la profondeur du triangle est égale à celle du plan, `atomic_max(charge, payload)`.
     La remise à 0 empêche qu'une charge de la phase 1 reste à la profondeur d'un triangle plus proche de
     la phase 2 ; entre triangles de même profondeur, la plus grande charge l'emporte, quel que soit
     l'ordre. **Coût** (estimé) : la passe B, de 0,6 à 1 fois la passe A ; le plan B, de 1,6 à 2 fois le
     dessin en 64 bits ; la table le mesure contre le circuit seul.
   - **Aucune forme n'est supposée gagner** : `bench-prep-tramage-micro` mesure circuit contre calcul pour
     des triangles de 0,5 à 64 pixels (rendus partiels relevés là où l'outil du fabricant les donne) ; la
     table de chaque appareil prend l'option la plus rapide au-delà du bruit ; **sans mesure, `hardware`**.

   4.7. **La résidence par groupe, sous un budget.**
   - **L'unité** est **le groupe** : ses paquets enfants, voisins dans le tableau, avec leurs sommets et
     leurs bandes (aucune référence de la mémoire n'en sort) ; environ 2 000 triangles à 8 ou 9 octets,
     soit **16 à 18 Kio** au format du point 4.2 (« The streaming system operates at the granularity of
     geometry groups », `vk_lod_clusters`) : **sept à huit fois plus fin que la page de flux de 128 Kio**
     du moteur étudié (spec §3). **Un bloc par groupe** (M-D), de taille variable, sur disque comme en
     mémoire (point 4.8). Les racines sont toujours résidentes et
     comptent dans le budget.
   - **Le budget** suit **une règle par pixel** (M-2, DEC-148) : `render.dense.resident_bytes_per_pixel`
     octets par pixel de la plus grande vue qui montre un maillage à hiérarchie, plus
     `render.dense.resident_headroom_permille` de réserve pour le mouvement, plus les racines et les
     tableaux ; borné par le budget de `gpu.md` (pression `critical` comprise) ; `render.dense.resident_budget_mib`
     le remplace s'il est donné. Le réservoir du moteur étudié n'est pas un modèle : c'est le chiffre à
     battre. **Le calcul, avec la profondeur** (estimé, à mesurer), pour une vue de 1,09 × 10⁷ pixels, **au
     format par défaut, tangentes comprises, environ 9 octets par triangle de la hiérarchie** (M-H) :
     - **sans** demandes après l'occlusion, la mémoire suivrait toutes les couches du tronc, 5 à 10 fois
       la surface vue : de **0,4 à 2,7 Gio** ;
     - **avec** elles : la coupe vue (3 × 10⁶ à 10⁷ triangles) × 1,5 (le grain du groupe) × 1,5 (la marge
       d'anticipation et le mouvement) × 2 (les groupes plus grossiers que la fermeture garde : chaque
       niveau a la moitié des triangles du suivant) : de 1,35 × 10⁷ à 4,5 × 10⁷ triangles, soit **de 116
       à 386 Mio**, plus de l'ordre de 10 % pour les couches cachées, gardées à leurs niveaux grossiers :
       **jusqu'à 425 Mio (445,5 × 10⁶ octets), de 12 à 41 octets par pixel** (sans tangentes : jusqu'à 378
       Mio, 36 octets par pixel) ;
     - la bande d'anticipation par le mouvement (ci-dessous) **vit dans la réserve** : elle ne demande
       que tant que la réserve a de la place, et ne compte donc pas en plus ;
     - **la place perdue par l'allocateur de blocs** (ci-dessous) : la découpe est exacte, il n'y a donc
       pas de perte dans un bloc ; restent la **fragmentation externe** (des blocs de 4 à 32 Kio qui
       entrent et sortent sans cesse) et l'**arrondi au pas de copie** (`upload_align_bytes` de `gpu.md`,
       lu : moins de 1 % pour un pas de quelques centaines d'octets) ; la fragmentation externe n'a pas de
       chiffre publié vérifié pour cette charge (Masmano et al. la disent, pour leur allocateur, « un peu
       sous » celle du meilleur ajustement, sans chiffre lu ici) : **hypothèse de départ de 5 à 15 %, à
       mesurer** ; elle **vit dans la réserve de 200 ‰**, avec le mouvement, et `bench/rendu-dense` la
       publie ;
     - **si la réserve déborde** : par défaut (`render.dense.resident_overflow = grow`, décision de l'agent
       qui conduit), **la réserve grandit pour garder l'image**, **par pages** : des tampons de la carte de
       `render.dense.reserve_page_mib` chacun, ajoutés au point de service suivant **sans rien déplacer**,
       chacun sous-alloué par le même allocateur (qui tient déjà plusieurs blocs) ; une case de résidence
       porte **(page, décalage)** (16 bits de page, 32 bits de décalage), et les shaders lisent l'adresse
       de la page dans une petite table de la vue : **une indirection de plus par paquet** (une lecture de
       8 octets, gardée en mémoire partagée du groupe), jamais par sommet. La réserve s'arrête au budget de
       `gpu.md` ; **au-delà, c'est `coarsen`**, compté et dit. Les pages vides sont rendues au point de
       service quand la demande retombe. La mémoire est alors comparée de nouveau au banc, et, si elle
       passe au-dessus de la sienne, **c'est une perte en mémoire, dite au mainteneur** ; le choix
       `coarsen` garde le budget et montre plus grossier : une image **en deçà** de la sienne, dite au
       mainteneur. Essai `reserve_overflow_grows_by_pages_or_coarsens` (la réserve forcée petite : en
       `grow`, une page ajoutée, aucun bloc déplacé, l'image inchangée ; à la limite du budget, plus
       grossier et dit ; en `coarsen`, plus grossier et dit). Le moteur étudié, lui, quand son réservoir
       dépasse environ 85 % pendant deux images, baisse un facteur de qualité de 3 % par image (plancher
       0,3), ce qui agrandit son seuil de pixels : son image devient plus grossière, sans signal (spec,
       CL-10 et NAN-F8) ;
     - d'où le défaut de **41 octets par pixel**, plus **200 ‰** de réserve, plus racines et tableaux
       (environ 15 Mio pour 10⁸ triangles) : **environ 528 Mio** à 4 112 × 2 658, soit **de l'ordre de 50
       à 110 Mio de moins, estimé** que ses 576 Mio (50 avec tangentes, 110 sans) ; environ 108 Mio à
       1 920 × 1 080, où lui garde toujours ses 576 : la mémoire suit l'écran, pas un chiffre fixe.
     - **Les vues d'ombre** (M-G) **n'écrivent pas de demandes en P3** : elles prennent ce qui est
       résident, plus grossier pour ce que la caméra ne voit pas, et c'est dit (`render.status`) ; si
       `ombres.md` (P3c) les fait demander, il ajoute leurs pixels à la règle, par amendement.
     - `bench/rendu-dense` cherche **la plus petite règle** qui garde l'image et l'arrivée du détail
       meilleures que les siennes, sur chaque plateforme mesurée.
   - **La règle de fermeture** : les enfants d'un groupe `P` ne sont installés que si les enfants de
     chaque groupe `Q` qui contient une sortie de `P` sont résidents ; un bloc n'est retiré que si aucun
     bloc qui en dépend n'est résident (un compteur de dépendants résidents). C'est ce qui garde la
     couverture exacte (point 4.3). **Jamais de trou** : un groupe dont les enfants manquent montre ses
     sorties, plus grossières, en attendant.
   - **Les demandes** (point 4.5 : après l'occlusion) : un paquet visible demande les enfants de son
     producteur `P` quand `e(P)` dépasse `τ·(1 − render.dense.prefetch_permille / 1000)`, au plus une fois
     par image (le numéro de la dernière demande, la forme de `vk_lod_clusters`), priorité = `e(P)`.
     **L'anticipation par le mouvement** (M-4) se fait **dans le même parcours**, sans second parcours :
     le tronc et le test des sphères sont élargis par le mouvement prévu de la caméra, **position et
     orientation**, extrapolées de ses deux derniers blocs sur `render.dense.prefetch_ahead_ms`, **pour
     la seule écriture des demandes**. **Bornée** (M-F), parce que ces groupes, pas encore à l'écran,
     n'ont pas d'essai d'occlusion contre l'image courante : (1) ils sont testés contre la pyramide
     de l'image d'avant, recalée sur la caméra prévue, **pour la seule demande**, mais ce test est vide
     pour ce qui sort du tronc d'avant, c'est-à-dire justement la bande d'une caméra qui tourne (f-5) :
     **ce sont les bornes (2) et (3) qui tiennent la mémoire** ; (2) ils ne demandent **qu'un niveau au-delà du résident** ;
     (3) leurs demandes passent après celles de la vue, avec une priorité plus basse, et **seulement tant
     que la réserve du budget a de la place**, sous la capacité `render.dense.request_capacity`.
     **Coût** (estimé) : à 90°/s et 100 ms, 9° de plus de chaque côté d'un champ de 90°, de l'ordre de 20 %
     de nœuds testés en plus au parcours, seulement quand la caméra bouge ; en mémoire, rien au-delà de la
     réserve ; `bench/rendu-dense` publie la mémoire et les octets lus avec et sans la bande. Essai
     **`motion_prefetch_requests_ahead_of_rotation`** (une caméra qui tourne : les groupes qui entrent dans
     la vue sont demandés avant d'y entrer ; faute posée : l'orientation non extrapolée).
   - **Les âges et le retrait, gardés** (M-3) : un bloc reçoit son âge **à son installation** ; les âges
     sont lus des images plus tard, donc **aucun bloc vu depuis moins de `render.dense.evict_min_age_images`
     images n'est retiré** (défaut : le retard de lecture de `gpu.md` §3.13, lu, plus deux) ; parmi les
     autres, les plus anciens sans dépendant résident partent d'abord ; **si le budget est plein de blocs
     récents, aucune installation n'a lieu** : la vue reste plus grossière, `render.mesh_trimmed` part
     avec sa cause (`budget_full`), compté. **L'ordre du retrait** (f-1) : la case passe d'abord à « non
     résidente », par une écriture logée dans la bande de l'image `N` ; la plage n'est rendue à
     l'allocateur qu'**après le compteur de cette image `N`**, celle qui porte l'écriture, jamais d'une
     image d'avant (la règle du §3.5).
   - **Les installations** : au point de service, demandes triées par priorité, fermeture vérifiée,
     lectures lancées sous le budget de temps du flux (point 4.8) ; **la fermeture se vérifie aussi à
     l'arrivée** (M-1) : les arrivées sont asynchrones sur tous les chemins, si bien qu'un bloc peut
     arriver avant un groupe qu'il nomme ; un tel bloc **attend**, sa plage gardée, sans recopie, sa case
     non résidente, compté (`render.cull.stats` : blocs en attente de leur groupe nommé), jusqu'au point
     de service où chacun de ses groupes nommés est résident ou recopié avant lui dans la même soumission ; un bloc décodé est écrit dans la
     réserve par l'anneau d'envoi, sa case de résidence passe à « résident » au point de service
     suivant : la carte le voit à l'image qui suit, la table restant figée pendant une image.
   - **La réserve de blocs : l'allocateur à deux niveaux de `gpu.md`, seul, sans miroir** (G-1 des
     cinquième et sixième conformités). Des classes en puissances de deux perdraient de 28 à 50 % de la
     place. La forme à deux niveaux de listes libres, en temps constant et sans déplacement, est celle de
     TLSF (« Two-Level Segregated Fit », l'allocateur par défaut de VMA depuis sa version 3.0, 2022) et
     d'`OffsetAllocator` (S. Aaltonen, MIT, « similar to the two-level segregated fit (TLSF) algorithm »).
     **C'est l'allocateur du code de `gpu.md`** (`crates/t3dd_gpu/src/memory/suballoc.rs`, M-1) : une
     classe par puissance de deux, **coupée en 16 sous-classes par octave** (`SUBDIVISION_BITS = 4`,
     constante de structure ; les listes d'une classe dans un champ de 16 bits), **une découpe exacte** de
     la plage prise (le reste retourne libre), des nœuds tenus dans un tableau réservé à l'ouverture,
     aucune allocation du processeur pour prendre une plage. **Il n'est pas employé par un `RangeBuffer`**
     (sixième conformité, décision de l'agent qui conduit) : un `RangeBuffer` garde une copie entière de
     son tampon sur le processeur (environ 528 Mio de plus, une mémoire doublée sur une machine à mémoire
     unifiée), envoie la plage prise remise à zéro (un envoi qui pourrait passer après un décodage par la
     carte et effacer le bloc) et ajoute une copie. La réserve est **un tampon de la carte sous-alloué par
     cet allocateur, sans copie gardée et sans envoi de zéros** : prendre une plage ne rend qu'un
     décalage ; **le bloc y est écrit par son décodage lui-même** (une tranche de l'anneau d'envoi copiée
     vers la plage, ou la carte qui décode droit dans la plage) ; demande (d) à `gpu.md` (point 14).
     **La finesse** : celle du code, 16 sous-classes par octave ; le réglage
     `render.dense.block_fineness_log2` vaut **4** par défaut, de 0 à 4 (le champ de 16 bits) ; la demande
     (d) fait de cette constante un paramètre de la réserve, pour que le banc en essaie de plus grossières.
     **L'ordre, sur chaque chemin : plage prise → bloc écrit → case résidente.** (1) Repli des tâches de
     fond : au point de service, la plage est prise ; la tâche de décodage reçoit le numéro de **la région
     de l'anneau d'envoi ouverte pour l'image en préparation** et décode **dans le rappel
     d'`upload_write`** de cette région (la tranche ne vit que le temps du rappel, `gpu.md`) ; si la
     région est déjà soumise (`gpu.region_submitted`), rien n'a été écrit : la tâche refait la demande sur
     la région suivante, comptée (`stream_region_retries`), sans décodage perdu ; la copie de la tranche
     vers la plage se loge dans la bande de **l'image de cette région** ; la recopie des sommets nommés
     (point 4.8) après elle ; l'écriture de la case de résidence après les deux. (2) Chemins où la carte
     décompresse (DirectStorage, décompression de Vulkan, file de Metal vers un tampon de la carte) : la
     lecture écrit dans un tampon d'arrivée ; **le travail de la carte n'est logé dans une bande qu'une
     fois la valeur de la lecture lue atteinte, sans attente, au point de service** (barrière de
     DirectStorage, sémaphore à compteur de Vulkan, événement partagé de Metal, lus) : **ni l'image ni la
     carte n'attendent jamais une lecture du disque** ; la carte décompresse et décode alors **droit dans
     la plage**, recopie les sommets nommés, puis écrit la case. (3) File de Metal sur mémoire unifiée :
     même lecture de la valeur atteinte, puis le décodage sur les tâches de fond, comme (1). **Les
     coupures** (`SyncCut::Stages` de `gpu.md` §3.9, posées par le graphe ; sous Direct3D 12, une
     barrière globale renforcée ; sous Vulkan, une barrière mémoire de `synchronization2`) : (a) copie,
     puis recopie (écriture de transfert, lecture du calcul) ; (b) entre deux niveaux de recopie
     (écriture, puis lecture, du calcul) ; (c) recopie, puis écriture de la case (écriture du calcul,
     puis écriture de la case) ; (d) écriture de la case, puis parcours de l'image suivante (écriture,
     puis lecture) : l'ordre de soumission seul n'ordonne pas la fin des copies. Une
     plage rendue ne resert qu'après le compteur des images en vol. Aucun bloc déplacé ; la place perdue
     est comptée (`render.scene.get`), publiée par `bench/rendu-dense`, et **vit dans la réserve**
     (calcul ci-dessus).

   4.8. **Le disque compressé et la lecture à la demande** (`rendu-flux-geometrie` ; décision de l'agent
   qui conduit : la compression sur disque est avancée ; **visée : strictement moins que le moteur
   étudié**, G-1 de la quatrième conformité).
   - **Le conteneur** suit **T-IO-6** (MUST, DEC-150 : « un codec par bloc ») et **T-IO-9** (MUST : ce flux
     est le premier client du gestionnaire de résidence unique, avec son budget en millisecondes), avec
     **un écart déclaré** (M-D, décision de l'agent qui conduit) : **un bloc par groupe, de taille
     variable** (16 à 18 Kio en moyenne au format mémoire, moins sur disque), et non des blocs fixes de
     64 Kio qui mêleraient plusieurs groupes. **Pourquoi** : un bloc de plusieurs groupes oblige soit à
     installer tous ses groupes (la résidence retombe au grain du bloc, de l'ordre de sa page), soit à
     jeter les voisins décodés (lectures et décodages multipliés par 4 à 5 au pire). Le sommaire du
     conteneur dit, par groupe, son décalage, sa taille et son codec ; les blocs sont rangés par niveau et
     par ordre de Morton, pour que des demandes voisines lisent des octets voisins. Un bloc de plus de
     64 Kio sur disque (aux bornes des réglages) est coupé en morceaux de 64 Kio **pour la couche
     générale seulement** (GDeflate décode par blocs de 64 Ko, « streamed in 64 KB blocks », f-g), la
     résidence restant celle du groupe. Adressé par le contenu (la clé du maillage et l'empreinte des
     réglages, D10). La cuisson de P4 écrira le même conteneur ; si son design garde des blocs fixes de
     64 Kio pour les autres sortes de données, la géométrie dense garde cet écart, dit au §13.1.
   - **Un codage propre au disque, écrit par nous** (DEC-146), distinct du format en mémoire, **en flux
     alignés sur l'octet et rangés par sorte** (positions, normales, angles de tangente, coordonnées,
     références, topologie, en-têtes) avant la couche générale : des données qui ne tombent pas sur
     l'octet desservent une couche générale (Karis 2021 : « Pad data up to byte alignment »).
     - **Positions** : écarts entiers dans le groupe, dans l'ordre du premier emploi, repliés (zigzag) et
       rangés par octets ; la largeur suit l'étendue du groupe.
     - **Normales, angles de tangente, coordonnées** : écarts repliés au sommet précédent dans l'ordre du
       premier emploi, octets répartis par plans (l'idée du codec de sommets v1 de meshoptimizer,
       normalisé en `KHR_meshopt_compression` début 2026 ; ce codec lui-même n'est pas fait pour des
       paquets sérialisés un par un, note 11 du billet *redux*, d'où notre forme par groupe).
     - **Topologie sur disque, 5 bits par triangle au plus** (visée ; le moteur étudié : environ 5 bits,
       Karis 2021, « Disk - Topology encoding ») : les bandes du format mémoire, mais chaque coin repris
       codé comme **un petit écart depuis le plus haut sommet déjà vu** (les sommets étant rangés par
       premier emploi, les reprises sont proches), sur 5 bits avec un code d'échappement ; les bandes à
       accès direct sont rebâties au décodage, pour la mémoire seulement. L'idée du codec de paquets de
       meshoptimizer 1.1 (environ 6,5 bits par triangle sur Zorah) est mise au banc à côté.
     - **Références** (M-1) : les **références dans le groupe** du format en mémoire sont gardées sur
       disque telles quelles (environ 0,175 par triangle, point 4.2), et seuls **les sommets du bord du
       groupe** (de l'ordre de 15 à 20 % des sommets propres, estimé, à environ 2 000 triangles par
       groupe), qui existent aussi dans les groupes plus grossiers dont la **règle de fermeture** (point
       4.7) garantit la résidence quand ce bloc arrive, sont **nommés** (groupe, sommet) au lieu d'être
       répétés (la forme de Karis 2021, « Disk - Vertex deduplication », environ 30 % de ses sommets en
       références, pages parentes comprises). **La recopie des sommets nommés se fait toujours sur la
       carte** (décision de l'agent qui conduit) : un petit calcul (`dense_patch_refs.slang`) lit le bloc
       du groupe nommé et écrit le sommet à sa place, avant que la case de résidence passe à
       « résident » ; aucun cache du processeur, aucune relecture en chaîne. **L'ordre** : la recopie d'un
       bloc n'est lancée qu'**une fois son bloc entier écrit** (un bloc tient dans une seule tranche de
       l'anneau, ou une seule écriture de la carte) ; un bloc qui arrive avant un groupe qu'il nomme attend
       (point 4.7, les installations) ; dans un même point de service, les blocs se recopient
       **niveau par niveau, du plus grossier au plus fin**, si bien qu'un groupe nommé arrivé au même point
       de service est déjà recopié quand un bloc plus fin le lit ; le groupe nommé est compté parmi les
       dépendants dès la prise de la plage, et ne peut donc pas partir avant la fin de la recopie. Essai
       `named_vertices_are_copied_on_the_card` (un bloc et le groupe plus grossier qu'il nomme installés au
       même point de service ; **et le bloc fin arrivé un point de service avant son groupe nommé** : il
       attend, sa case non résidente, puis se recopie juste).
   - **Une couche générale par bloc** (T-IO-6 : aucune, LZ4, zstd, GDeflate), choisie par le banc, **par
     chemin de plateforme**. **Dépendances, en Rust pur** (M-I ; « Tout en Rust ») : **`lz4_flex` 0.14.2**
     (MIT), sans ses options par défaut, avec `std`, `safe-encode`, `safe-decode`, `checked-decode` : sans
     `unsafe` sur ces chemins et **aucune dépendance tirée** (lue le 2026-12-14 sur crates.io) ;
     **`ruzstd` 0.9.1** (MIT), sans ses options par défaut, avec `std` : un décodeur zstd en Rust,
     **aucune dépendance tirée** ; son codeur ne tient que des niveaux rapides (à vérifier au lot) : si son
     taux ne suffit pas, l'écriture zstd attend `t3dd_io`, sans aucune bibliothèque C. Les deux licences
     sont dans la liste blanche de `deny.toml`. **Écart à la stack** (`docs/regles/04`, qui ne les nomme
     pas), déclaré (f-3) : T-IO-6 nomme déjà LZ4 et zstd comme codecs de bloc, et, au format par défaut,
     le codage de disque seul reste de 10,5 à 11 octets par triangle de source (ci-dessous), à égalité
     avec les 11,4 du moteur étudié, couche comprise : la couche générale est ce qui peut le faire passer
     dessous. **Un dictionnaire par maillage** (M-2) sert à la couche générale de chaque bloc
     (`lz4_flex` et `ruzstd` décodent avec dictionnaire) : de petits blocs compressent mal sans lui ;
     `bench/geometrie-compacte` publie le taux de la couche selon la taille de bloc, avec et sans
     dictionnaire. **GDeflate** (M-7) : aucune crate en Rust pur ne l'écrit ni ne le lit (la crate
     `gdeflate` 0.4.1 lie une bibliothèque C par `gdeflate-sys`, vérifié le 2026-12-14) ; **son codeur et
     son décodeur sur le processeur sont écrits par nous, en Rust**, d'après la description du flux
     publiée à l'IETF (`draft-uralsky-gdeflate-00`, **un brouillon individuel, expiré le 2025-01-08**, pas
     une norme, f-1), au lot neuf `flux-gdeflate`, **qui porte aussi tous les chemins GDeflate** (M-5) ;
     d'ici là, le choix `gdeflate` n'est pas offert et la construction prend
     LZ4 ou zstd ; la cuisson de P4 prendra ce même codeur. Quand `t3dd_io` existera, les codecs y passeront (un seul endroit pour eux,
     T-IO-6, DEC-072).
   - **La lecture et le décodage, plateforme par plateforme** (précision du mainteneur : tous les OS ;
     T-IO-1) :

     | Plateforme | Lecture | Couche générale | Codage de disque | État |
     |------------|---------|-----------------|------------------|------|
     | **toutes, repli toujours présent** | tâches bloquantes de la famille de service (avant P4), puis `t3dd_io` (T-IO-8) | décodée sur les tâches de fond (`lz4_flex`, `ruzstd`) | **décodé sur les tâches de fond, droit dans l'anneau d'envoi** (« fast enough to sit in the streaming path », `vk_lod_clusters`) | écrit partout ; macOS : mesuré ici ; autres : conçus |
     | Windows (Direct3D 12) | DirectStorage (T-IO-1) | LZ4 ou zstd sur les tâches de fond ; **après `flux-gdeflate`, GDeflate décompressé par la carte** (DirectStorage 1.1 et plus) | sur les tâches de fond ; **sur la carte** quand la couche y est décodée (les octets sont dans sa mémoire ; le noyau `dense_decode.slang`) | conçu sans être mesuré ; demande (b) à `gpu.md` |
     | Linux, Android (Vulkan) | `io_uring` (Linux), lecture asynchrone du système (Android) | LZ4 ou zstd sur les tâches de fond ; **après `flux-gdeflate`**, GDeflate par la carte : `VK_EXT_memory_decompression` (ratifiée, méthode GDeflate 1.0) ou `VK_NV_memory_decompression`, lues ; sinon le noyau de calcul GDeflate publié (`microsoft/DirectStorage`, `GDeflate/shaders/GDeflate.hlsl`, **sous Apache-2.0 d'après son en-tête**, f-a : porté en Slang, une œuvre dérivée qui garde son avis de licence et un fichier `NOTICE` ; Apache-2.0 est dans la liste blanche) ; sinon les tâches de fond | sur la carte quand la couche y est décodée ; sinon sur les tâches de fond | conçu sans être mesuré ; demande (b) |
     | macOS, iOS (Metal) | **la file d'entrées-sorties de Metal** (`MTLIOCommandQueue`, macOS 13 et iOS 16) | **décompressée par elle** ; elle ne lit que **son propre format** (fichiers écrits par `MTLIOCompressionContext`, par morceaux, méthodes `lz4`, `lzBitmap`, `lzfse`, `lzma`, `zlib`) (M-B) : **une variante de plateforme du conteneur** (le même sommaire, les mêmes blocs de géométrie, la couche écrite par le contexte de Metal), un écart à « un seul conteneur » de T-IO-6, déclaré, et les choix `metal_lz4`, `metal_lzbitmap` de `render.dense.disk_codec`, **hors de la liste de T-IO-6**, dits ; ou bien la file lit des blocs sans couche, celle-ci décodée sur les tâches de fond ; le banc tranche. **Le grain de lecture sous Apple** (M-4) : la file décompresse par morceaux de taille fixe (`MTLIOCreateCompressionContext(path, type, chunkSize)`) ; chaque groupe commence sur une frontière de morceau, le morceau valant `render.dense.metal_chunk_kib` (8 Kio par défaut, la taille moyenne d'un groupe sur disque) : un groupe se lit en ses seuls morceaux, sans décompression en trop, au prix du bourrage de son dernier morceau ; le banc publie le facteur de lecture et la place perdue sur disque selon la taille de morceau | sur les tâches de fond, depuis le tampon partagé, quand la mémoire est unifiée ; **sur une carte séparée** (Mac à processeur Intel, macOS 13 et plus ; M-5), le type de mémoire lu au démarrage fait charger la file dans un tampon de la carte et décoder par `dense_decode.slang`, ou dans un tampon du processeur décodé sur les tâches de fond puis envoyé ; le banc tranche | macOS : mesuré ici dès la frontière ; carte séparée : conçue sans être mesurée ; demande (a) à `gpu.md` |
     | **Xbox, PlayStation et autres consoles** (f-b) | le kit | **le décompresseur matériel de la console** (le moteur étudié s'en sert aussi : « Hardware LZ decompression … In consoles now », Karis 2021) | sur la carte ou sur les tâches de fond, selon le kit | conçu |
     | export web (WebGPU) | lecture du navigateur | décodée par le processeur | idem | conçu |

     Chaque chemin est choisi au démarrage par les capacités lues ; un chemin absent est **bloqué et dit**
     (`render.status`), et le repli des tâches de fond est toujours là.
   - **Le coût, étape par étape** (M-E ; estimé, à mesurer), pour la règle de **16 Mio de format en
     mémoire par image** (le plafond du moteur étudié, 128 installations de 128 Kio) : sur disque,
     environ 7 à 9 Mio (ci-dessous). **Lecture** : environ 1 000 blocs d'environ 8 Kio par image ;
     **les demandes voisines se regroupent** (M-2) : les blocs étant rangés par niveau et par ordre de
     Morton, des blocs demandés séparés de moins de `render.dense.read_merge_gap_kib` se lisent en une
     seule requête, soit de l'ordre de 125 à 250 lectures par image (estimé, à mesurer ; lui : jusqu'à 128
     installations). Par `io_uring`, DirectStorage, la file de Metal et le kit, les lectures ne tiennent
     aucun cœur ; **sur le repli par tâches bloquantes**, elles en tiennent : de l'ordre de 125 à 250
     lectures à quelques dizaines de microsecondes chacune, soit de 6 à 12 ms de cœur bloqué par image,
     réparties sur les fils de service (estimé, compté dans `stream_ms_per_image`). **Couche générale, sur un cœur** : `none`, rien ; LZ4, de l'ordre de 2 à 4 ms (un décodeur
     sûr à quelques Go/s) ; zstd par `ruzstd`, de l'ordre de 8 à 15 ms (à mesurer : aucun chiffre publié
     lu pour lui). **Codage de disque, sur un cœur** : de 3 à 8 ms (2 à 5 Go/s, l'ordre des décodeurs de
     sommets de meshoptimizer, « multiple gigabytes per second » ; les « up to 10 GB/s » du billet *redux*
     ne valent que pour son codec de topologie). **Copie dans l'anneau d'envoi** : faite par le décodage
     lui-même. **Sur les chemins de la carte** (M-C) : la couche et le codage décodés par la carte
     coûtent **du temps de la carte**, sur la file de calcul asynchrone là où la table de `render-graph.md`
     l'accorde, sinon comme une passe déclarée de l'image, **comptée dans C-10** et dans
     `bench/rendu-dense` ; estimé : de l'ordre de 0,3 à 0,8 ms de carte par image à 20 à 50 Go/s (le moteur
     étudié transcode « ~50 GB/s » sur PS5, Karis 2021), seulement pendant l'arrivée du détail.
   - **Le budget du flux, en millisecondes** (M-E, T-IO-9) : `render.dense.stream_ms_per_image` est le
     **temps de travail cumulé** des fils de service (lecture lancée, couche, codage), **toutes tâches
     additionnées**, par image ; **le défaut est la règle** (le temps qu'il faut pour 16 Mio par image,
     mesuré au démarrage par le débit du décodeur sur un bloc d'essai du maillage) ; **le point de départ
     suit les coûts réels** (f-3) : **24 ms** cumulées sur le repli par tâches bloquantes (lectures bloquées
     de 6 à 12 ms, LZ4 de 2 à 4, codage de 3 à 8 : de 11 à 24 ms ; sur quatre fils de service, de 3 à 6 ms
     chacun, hors de l'image), de 5 à 12 ms là où les lectures ne tiennent aucun cœur. **La tension entre deux planchers**, dite : le plancher du disque pousse
     vers zstd (plus serré, plus lent), celui de l'arrivée du détail vers le débit (LZ4 ou rien). Le banc
     choisit par plateforme un `disk_codec` qui tient **les deux** ; **si aucun ne les tient**, le rapport
     le signale au mainteneur, chiffres à l'appui, au lieu d'en sacrifier un en silence.
   - **La taille sur disque, refaite étape par étape** (M-1 ; estimé, à mesurer ; par triangle de la
     hiérarchie, au format par défaut, normales et coordonnées de 16 bits) :
     - sommets propres : environ 0,5 par triangle **après** les références dans le groupe (point 4.2),
       moins les sommets de bord nommés dans un groupe plus grossier (15 à 20 %) : **environ 0,42** ;
     - par sommet propre, 97 bits bruts sans tangentes (3 × 11 de position, 32 de normale, 32 de
       coordonnées), 110 avec (13 de l'angle et de l'orientation) ; les écarts au sommet précédent dans
       l'ordre du premier emploi en retirent une part **supposée de 30 à 40 %**, faute d'une source sur des
       données déjà quantifiées (les chiffres de zeux.io portent sur des flottants) : environ 8 octets sans
       tangentes, environ 9 avec ; d'où **environ 3,4 octets** sans tangentes, **environ 3,8 avec** ;
     - références : 0,175 dans le groupe et environ 0,08 vers les groupes plus grossiers, de 0,25 à 0,28
       par triangle à 1,5 octet : **environ 0,4** ;
     - topologie : 5 bits visés, **de 5,5 à 6 bits plus probables** (environ 3 bits de masques et des coins
       repris à 5 bits) : **environ 0,7** ;
     - en-têtes de paquet sur disque (environ 32 octets pour une centaine de triangles) : **environ 0,3** ;
       tableaux de la hiérarchie : **environ 0,05** ;
     - soit **de 4,6 à 4,9 octets par triangle de la hiérarchie** sans tangentes, et, à 2,04 triangles de
       hiérarchie par triangle de source, **de 9,4 à 10,0 octets par triangle de source sans tangentes, de
       10,5 à 11 avec (le défaut)** (f-2), avant la couche générale ; sans aucun gain des écarts, environ 13.
     - **Face aux 11,4 octets du moteur étudié** (Kraken compris, et Karis annonçait déjà « ~20 %
       improvement since Early Access » et « Increased focus going forward ») : **à égalité visée** au
       format par défaut ; **strictement moins** dépend de la couche générale avec dictionnaire et de la part
       supposée des écarts. Tant que `bench/geometrie-compacte` ne l'a pas
       mesuré, le point 11 bis écrit **« à égalité visée, à mesurer »**, et le plancher (3) de
       `bench-cmp-massive` se lit contre **sa taille mesurée sur sa version 5.8**, pas contre le chiffre de
       2021.
   - **Ce qui reste à P10** : le transcodage par la carte comme chemin par défaut partout, et les
     ressources éparses (point 5).

   4.9. **La première construction et le repli sur la chaîne discrète** (M-5). **Pendant la première
   construction** d'un maillage (cache vide), ses instances ne se dessinent pas (règle du §3.7),
   comptées (`render.mesh.pending`), et l'éditeur dit « en construction » avec l'avancement ; le
   conteneur adressé par le contenu fait que cela n'arrive qu'une fois par contenu et réglages ; à
   10⁸ triangles, de l'ordre de la dizaine de secondes à quelques dizaines (estimé, mesuré par
   `bench/geometrie-hierarchie`). **Un très gros maillage qui retombe sur sa chaîne discrète**
   (`geometry.build_over_budget`, module éteint en marche) **reste sous le budget résident** : seuls ses
   niveaux les plus grossiers qui tiennent sont envoyés, compté et dit (`render.mesh_trimmed`, cause `discrete_chain`) ; sa
   chaîne entière au format du §3.7 coûterait de l'ordre de 1,8 Gio pour 10⁸ triangles, plus que la
   mémoire du moteur étudié.

5. **Ce qui reste à P10, sans retrait (DEC-264).** `geometrie-virtualisee.md` (P10) part de cet
   amendement et garde :
   - le **transcodage des pages par la carte comme chemin par défaut** sur toutes les API (le point 4.8 en
     écrit déjà les chemins là où l'API le porte) ; les **ressources éparses** : à placement sous Metal 4
     (Apple8 et plus), réservées et liées par tuiles sous Direct3D 12, liaison éparse sous Vulkan (ses
     capacités lues), le kit des consoles ; la crate `t3dd_virtual_geometry` du brief de P10 reste prévue ;
   - les **ombres virtuelles** ; les ombres classiques de P3c profitent déjà de la coupe (EX-14) ;
   - les **rayons sur la coupe** (EX-13, EX-18, Q-11, Q-17, NAN-F13) ;
   - les **cas difficiles** : feuillage, objets animés et leurs formes (EX-16, EX-17, Q-13, Q-16,
     NAN-F12), relief ajouté (EX-19, NAN-F14) ;
   - les **matières programmables** au dessin logiciel (EX-12, Q-10) : d'ici là, un paquet d'une partie
     découpée ou déformée va au circuit, compté ; un seul paquet, jamais tout l'objet (NAN-F7) ;
   - plusieurs cartes ;
   - la mesure de CMP-2 « avec géométrie virtualisée des deux côtés » et image complète que demande le
     brief de P10 (rendue possible dès P3).
   Le brief de P10 et le plan sont à mettre à jour par l'agent qui conduit.

6. **L'ordre face au chemin de la première image 3D. La recommandation est tenable.** Le chemin
   (`frame-canaux-modules` → `rendu-L1`, avec `metal-dessin` et les lots du §14.1) **ne gagne aucun
   lot** : (1) l'en-tête ne change pas de taille, `group` reste 0 hors hiérarchie, le format du point
   4.2 ne vaut que pour les maillages à hiérarchie : `rendu-L1` n'a rien à réécrire ; (2) les parts de
   la carte dépendent de ce que `rendu-L1` n'a pas (`rendu-L2`, `rendu-occlusion`, `rendu-niveaux`,
   `rendu-chemins`) : les mettre avant la première image la retarderait d'au moins sept lots, plus
   `noyaux-L1` ; (3) la part du processeur (`geometrie-niveaux`, `geometrie-hierarchie`,
   `geometrie-compacte`) vit dans une crate pure : elle part **en parallèle**, dès qu'une place est libre
   selon DEC-266. **Cet amendement n'est pas un des amendements de ce design qui précèdent `rendu-L1`** :
   le compte de l'amendement 4 (`design/amendements-shaders`, sa ligne « Ordre 0 ») reste juste, et
   aucune ligne de la table d'ordre du §14.1 que l'amendement 4 réécrit (« Ordre 0 », lignes des shaders)
   n'est touchée ici (f-7). **L'ordre proposé** :

   | Temps | Lots | Attend | Sur le chemin de la première image ? |
   |:---:|------|--------|:---:|
   | dès qu'une place est libre | `geometrie-niveaux`, puis `geometrie-hierarchie`, puis `geometrie-compacte` | `geometrie-L1` (fusionné) | non |
   | dès que possible | la recherche de brevets par un agent `recherche` (point 19) ; les demandes (a), (b) et (d) à `gpu.md` (point 14), et (c), facultative | — | non |
   | dès ses dépendances | `bench-prep-tramage-micro` | `metal-pont-dessin`, `gpu-L7`, `metal-L2`, `slangc` | non |
   | le chemin, inchangé | … → `rendu-L1` (la première image), `rendu-L2` | §14.1 | oui |
   | après la première image | `rendu-occlusion`, `rendu-niveaux`, `rendu-chemins` (déjà au plan) | `rendu-L2` | non |
   | puis | `rendu-hierarchie`, puis, en parallèle, `rendu-flux-geometrie` (puis `flux-gdeflate`) et `rendu-tramage-micro` | point 10 | non |
   | puis | `bench-cmp-massive` : **la première mesure de CMP-2** | point 10 | non |

   **Le retard de la première image 3D, estimé** : **aucun lot de plus sur son chemin** ; de zéro à une
   journée et demie de retard indirect si les lots de la crate pure prennent des places, des relectures
   ou des contrôles complets au moment où un lot du chemin en a besoin ; les lots du chemin passent
   d'abord, comme DEC-258 le fait pour la première fenêtre. **Ce qui recule** : la première mesure de
   CMP-2, de deux lots de la carte en série (`rendu-hierarchie`, puis le plus long de
   `rendu-flux-geometrie` et `rendu-tramage-micro`) ; **aucune mesure de CMP-2 n'est publiée avant**.

7. **Le sous-module `render_dense`** (DEC-101 ; une ligne de plus à la table du §3.2) : la hiérarchie à
   l'image, son format, sa résidence, son flux et le dessin des triangles minuscules. **Pris par défaut**
   dans les hôtes « jeu » et « éditeur » ; jamais par l'hôte « serveur ». **Non pris** : son code n'est
   pas dans le jeu livré (une option de compilation de `t3dd_renderer`), aucune hiérarchie, aucune passe
   ni recette, aucun réglage `render.dense.*`, aucun mode de diagnostic dense. **Son poids dans le jeu
   livré** est mesuré et publié par ses trois lots de la carte. **Pris mais sans maillage assez gros** :
   aucune passe. **Éteint en marche** : retour aux racines, puis au point 4.9. Essai
   `off_dense_module_declares_no_pass_and_no_setting`. Le manifeste gagne son bloc
   `[package.metadata.t3dd.module]` ; `core.md` l'inscrit dans la table des modules connus. **La scène
   « beaucoup d'instances » de CMP-2** (10⁵ instances de **100 maillages uniques** de 10⁴ triangles)
   n'emploie pas `render_dense` au défaut (sous `render.dense.min_triangles`), sauf si `bench/rendu-dense`
   fait baisser ce défaut.

8. **Réglages** (chacun déclaré par le lot nommé, dans ses propres fichiers, tous du module
   `render_dense` ; `t3dd_geometry` n'en a aucun ; « à mesurer » : le défaut est le point de départ, le
   banc nommé le fixe). **Trente-huit**, dont vingt-neuf pour `rendu-hierarchie`, quatre pour
   `rendu-flux-geometrie` et cinq pour `rendu-tramage-micro`.

   | Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu | Lot |
   |---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|-----|
   | ⊕ `render.dense.min_triangles` | entier | 16 384 ; en deçà, une centaine de paquets, le choix objet par objet suffit ; à mesurer (`bench/rendu-dense`, scène « beaucoup d'instances ») | 0 à 2³² − 1 | triangles | projet | rechargement (reconstruction en fond) | — | `rendu-hierarchie` |
   | ⊕ `render.dense.group_target` | entier | 16 ; indice publié : `partition_size` 16 de l'en-tête `clusterlod` (meshoptimizer, MIT) ; à mesurer | 2 à 64 | paquets | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.stall_permille` | entier | 850 ; indice publié : `simplify_threshold` 0,85 de `clusterlod` ; à mesurer | 500 à 1 000 | ‰ | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.roots_max_permille` | entier | 10 ; une hiérarchie qui ne se réduit pas sous le centième de sa source est mal construite ; à mesurer | 1 à 1 000 | ‰ de la source | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.normal_error_weight` | flottant | 1,0 ; un écart d'angle compte autant que l'écart géométrique qu'il produirait ; borné par la plus longue arête du groupe ; à mesurer (écart d'image et mémoire, `bench/rendu-dense`) | 0 à 16 | — | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.tree_arity` | entier | 32 ; la largeur d'un groupe SIMD sur Apple, NVIDIA et AMD en 32 voies, lue de l'appareil quand G-R1 est là ; à mesurer parmi 8, 16, 32, 64 | 2 à 64 | enfants | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.build_budget_mib` | entier | règle : le quart de la mémoire du système lue au démarrage (DEC-105) | 64 à 2²⁰ | Mio | moteur | la construction suivante | — | `rendu-hierarchie` |
   | ⊕ `render.dense.normal_bits` | entier | 16 ; le format validé ; 10 est l'option mesurée | 6 à 16 | bits par axe | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.tangent_angle_bits` | entier | 12 ; repère compact (zeux.io, avril 2026), plus fin que le SNORM de 10 bits ; à mesurer | 6 à 16 | bits | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.tangents` | choix (`stored`, `derived`) | `stored` (quand le maillage les donne) ; le format validé ; `derived` est l'option mesurée | — | — | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.uv_bits` | entier | 16 ; le format validé (16 bits sur la plage du paquet) ; 10 est l'option mesurée | 8 à 16 | bits | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.hysteresis` | flottant | 0,15 ; point de départ ; réglé par `bench/rendu-dense` entre 0 et 0,3 | 0 à 0,5 | fraction | projet | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.traversal` | choix (`auto`, `levels`, `persistent`) | `auto` : la ligne `traversal` de la table, mesurée carte par carte ; `persistent` permis sous toutes les API par l'attente bornée ; sans mesure, `levels` | — | — | appareil | recompilation en fond | — | `rendu-hierarchie` |
   | ⊕ `render.dense.persistent_spin_limit` | entier | 64 ; point de départ : quelques centaines de cycles d'attente, de l'ordre du temps d'une poussée d'un autre groupe ; levée là où la garantie de progression est lue ; à mesurer (`bench/rendu-dense` : la part rendue à la forme par tours) | 1 à 65 536 | tours d'attente | appareil | recompilation en fond | — | `rendu-hierarchie` |
   | ⊕ `render.dense.traversal_occlusion` | choix (`auto`, `off`, `reject_lists`) | `reject_lists` (G-A) ; `auto` prend la table quand le banc l'a écrite | — | — | appareil, vue | recompilation en fond | — | `rendu-hierarchie` |
   | ⊕ `render.dense.queue_capacity` | entier | règle : au moins le nombre de nœuds du plus grand arbre de niveau des maillages enregistrés, et le nombre de nœuds visités à la plus grande vue, avec la marge de `render.scene.headroom_permille` ; grandit au point de service | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.candidate_capacity` | entier | règle : au moins le nombre de paquets du plus grand maillage enregistré, et quatre fois `render.cull.visible_capacity` ; grandit au point de service | 2¹⁰ à 2³⁰ | paquets | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.reject_capacity` | entier | règle : `render.dense.queue_capacity` ; le banc publie la part employée | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.coarse_regions` | entier | 256 ; point de départ : un débordement par sous-arbre, rare par construction (point 4.5) ; à mesurer | 0 à 65 536 | régions | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_bytes_per_pixel` | entier | 41 ; le calcul du point 4.7 au format par défaut, tangentes comprises (de 12 à 41 octets par pixel ; 36 sans tangentes) ; à mesurer : la plus petite règle qui garde l'image et l'arrivée du détail meilleures que les siennes | 1 à 1 024 | octets par pixel | projet, appareil | point de service | une valeur par niveau | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_overflow` | choix (`grow`, `coarsen`) | `grow` : garder l'image d'abord (« la beauté prime »), la réserve grandissant par pages dans la limite du budget de `gpu.md`, puis `coarsen`, compté et dit ; `coarsen` garde le budget et montre plus grossier, dit | — | — | projet | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.reserve_page_mib` | entier | 64 ; point de départ : quelques milliers de blocs par page, peu de pages pour une réserve de quelques centaines de Mio ; à mesurer (pages ajoutées, place perdue en fin de page) | 4 à 4 096 | Mio | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_headroom_permille` | entier | 200 ; réserve pour le mouvement ; à mesurer | 0 à 2 000 | ‰ | projet | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_budget_mib` | entier facultatif | aucun : la règle par pixel ; donné, il la remplace | 16 à 2²⁰ | Mio | projet, appareil | point de service | une valeur par niveau | `rendu-hierarchie` |
   | ⊕ `render.dense.prefetch_permille` | entier | 250 ; demander quand l'erreur atteint les trois quarts du seuil ; à mesurer (images d'arrivée contre octets lus) | 0 à 900 | ‰ du seuil | projet | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.prefetch_ahead_ms` | entier | 100 ; la latence d'une lecture et d'une installation ; 0 éteint l'anticipation par le mouvement ; à mesurer | 0 à 2 000 | ms | projet | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.request_capacity` | entier | 4 096 ; quelques centaines de groupes demandés par image en mouvement, avec une marge ; à mesurer ; grandit au point de service | 64 à 2²⁰ | demandes | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.evict_min_age_images` | entier | règle : le retard de lecture de `gpu.md` §3.13, lu, plus deux | 1 à 1 024 | images | moteur | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.block_fineness_log2` | entier | 4 : 16 sous-classes par octave, la finesse de l'allocateur de `gpu.md` (`SUBDIVISION_BITS`) ; une valeur plus grossière se prend si le banc la montre meilleure (place perdue et temps publiés par `bench/rendu-dense`) ; demande (d) | 0 à 4 (le champ de 16 bits des listes) | log₂ des sous-classes par octave | appareil | création de la réserve (au point de service) | — | `rendu-hierarchie` |
   | ⊕ `render.dense.read_merge_gap_kib` | entier | 64 ; point de départ : lire jusqu'à 64 Kio de blocs non demandés pour regrouper deux demandes voisines coûte moins qu'une requête de plus ; à mesurer (lectures par image contre octets lus) | 0 à 4 096 | Kio | appareil | immédiat | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.metal_chunk_kib` | entier | 8 ; la taille moyenne d'un groupe sur disque, pour qu'un groupe se lise en ses seuls morceaux ; à mesurer (facteur de lecture et place perdue sur disque) | 4 à 256 | Kio | projet (variante Apple du conteneur) | à la construction suivante | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.stream_ms_per_image` | flottant | règle : le temps qu'il faut pour 16 Mio de format en mémoire par image (le plafond du moteur étudié), mesuré au démarrage sur un bloc d'essai ; point de départ 24 ms sur le repli par tâches bloquantes, 12 ms ailleurs ; temps **cumulé** de tous les fils de service | 0,1 à 1 000 | ms cumulées par image | appareil | immédiat | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.disk_codec` | choix (`auto`, `none`, `lz4`, `zstd`, `gdeflate`, `metal_lz4`, `metal_lzbitmap`) | `auto` : la couche générale que le banc a choisie, par chemin de plateforme, qui tient les planchers du disque et de l'arrivée du détail (point 4.8) ; sans mesure, `lz4` ; les deux choix `metal_*` sont hors de la liste de T-IO-6, dits ; **`gdeflate` n'est offert qu'après la fusion de `flux-gdeflate`** (f-4) | — | — | projet | à la construction suivante | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.micro_raster` | choix (`auto`, `hardware`, `software`) | `auto` : la table ; sans mesure, `hardware` ; `software` prend le plan B sans atomique de 64 bits | — | — | appareil | recompilation en fond | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.micro_max_px` | flottant | 16 ; 124 triangles sur un disque de 16 pixels font environ 1,6 pixel par triangle ; à mesurer (`bench-prep-tramage-micro`) | 1 à 128 | pixels | projet, appareil | immédiat | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.subpixel_bits` | entier | 8 ; la précision du circuit sous Direct3D ; sous Vulkan, la valeur lue (`subPixelPrecisionBits`) ; sous Metal, non publiée, vérifiée par `no_gap_between_soft_and_hard_clusters` | 4 à 12 | bits | moteur | recompilation en fond | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.soft_clear` | choix (`auto`, `full`, `tiles`) | `auto` : la table ; sans mesure, `full` | — | — | appareil | recompilation en fond | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.soft_clear_tile_px` | entier | 8 ; une carte de 1 bit pour 64 pixels (21 Kio à 4 112 × 2 658) ; à mesurer | 4 à 64 | pixels | appareil | recompilation en fond | — | `rendu-tramage-micro` |

   **Réglages existants qui prennent un sens de plus** : `render.lod.error_px`, `render.lod.bias_eighths`,
   `render.lod.forced`, `render.lod.dither`, `render.lod.dither_ms`, `render.lod.reduction_permille`,
   `render.cull.meshlet_bits_budget_mib`, `render.cull.visible_capacity`. **Constantes gardées en dur** :
   `NO_GROUP = u32::MAX` (« aucun groupe ») ; les tailles de `MeshletGroup` (32 octets) et de `TreeNode`
   (48 octets) et la répartition d'une référence (16 bits), formats versionnés par
   `MESHLET_FORMAT_VERSION` ; la coupe à 64 Kio d'un bloc de plus de 64 Kio, pour la seule couche générale (GDeflate décode par blocs de 64 Ko).

9. **Mémoire et budgets** (calculés, à mesurer ; lignes neuves du §6 ; tout en Mio, f-10).

   | Donnée | Où, forme | Vie | Coût |
   |--------|-----------|-----|------|
   | ⊕ géométrie résidente des maillages à hiérarchie (blocs des groupes et racines) | un tampon de la carte sous-alloué par l'allocateur à deux niveaux de `gpu.md` (16 sous-classes par octave, découpe exacte), **sans copie gardée sur le processeur** (demande (d)) | du bloc installé au bloc retiré | **au plus le budget du point 4.7** (règle par pixel), racines, tableaux et place perdue comprises : environ 528 Mio à 4 112 × 2 658 (tangentes comprises), 108 Mio à 1 920 × 1 080 ; le moteur étudié, au moins 576 Mio quel que soit l'écran |
   | ⊕ groupes, origines, forêt, table de résidence | une quatrième plage de la réserve, toujours résidente | celle du maillage | environ 0,05 octet par triangle de la hiérarchie : **environ 10 Mio pour 10⁸ triangles de source** (M-10), dans le budget |
   | ⊕ conteneur sur disque | disque, dossier de cache du projet | celle du cache | de 10,5 à 11 octets par triangle de source au format par défaut (de 9,4 à 10,0 sans tangentes) avant la couche générale, estimé sur une part supposée des écarts (point 4.8) : de l'ordre de 1 Gio pour 10⁸ ; le moteur étudié : 11,4, couche comprise |
   | ⊕ mémoire du processeur pour le flux | sommaire du conteneur, blocs en vol | celle du maillage | environ 10⁵ groupes × 16 octets : **environ 2 Mio** pour 10⁸ triangles, plus le dictionnaire du maillage, les nœuds de l'allocateur (environ 48 octets, deux par plage : environ 3 Mio employés pour environ 32 000 blocs dans 528 Mio ; le tableau réservé à l'ouverture pour le plus grand nombre de blocs que le budget permet, de l'ordre de 12 Mio au défaut) et les blocs en vol du budget de temps ; **aucune copie de la réserve** (G-1 de la sixième conformité) |
   | ⊕ bits de chaque vue | historiques de la vue, sous `render.cull.meshlet_bits_budget_mib` | ceux de la vue | pour 10⁸ triangles et une vue : environ 195 Kio de bits de paquets, environ 49 Kio de bits de groupe |
   | ⊕ files, listes de rejet, liste de la phase 2, demandes, régions grossières | transitoires du graphe | une image | 8 octets par entrée ; pour 10⁸ triangles, files de l'ordre de 1 Mio et liste de la phase 2 de 16 Mio (point 4.5) ; demandes : 32 Kio au défaut |
   | ⊕ plan logiciel (et, au plan B, deux plans de 32 bits) | transitoire de la vue | une image | 8 octets par pixel : 83 Mio à 4 112 × 2 658 ; carte des tuiles : 21 Kio |

   **Budget d'allocation par image : zéro** ; la construction, les lectures et le décodage allouent hors de
   l'image, sous leurs budgets.

10. **Lots (§14).** Disjoints des lots en cours le 2026-12-14, ceux qui ont une branche (f-7) :
    `frame-canaux-modules`, `metal-pont-dessin`, `graphe-L1`, `calibreur-apercu`, `core-travail-de-fond`,
    `doublons-17-macros`, `doublons-42-bancs`, `doublons-43-charge-evenements`, `P1-audit-macros` ; aucun ne
    touche `crates/t3dd_geometry/`, `crates/t3dd_renderer/` ni les bancs nommés ici (`doublons-42-bancs`
    touche `bench/shared/**`, que cet amendement n'a pas). Les lots neufs n'écrivent dans les fichiers de
    `rendu-L1`, prochain lot de cette crate, que des lignes de couture, après sa fusion. `R/` et `G/` comme
    au §14. **La recherche de brevets** est une condition des trois lots sur la carte.

    | Lot | Contenu | Fichiers possédés | Lignes hors de ses fichiers (coutures) | Dépend de | Critère de fin (mesurable) |
    |-----|---------|-------------------|----------------------------------------|-----------|----------------------------|
    | ✎ `geometrie-niveaux` | **en plus** : sommets verrouillés (par position), écart des normales rendu, simplification d'une **région** sur des tableaux locaux | inchangés | inchangées | inchangé | en plus : `locked_vertices_never_move`, `region_simplification_touches_only_its_region`, `normal_deviation_is_reported` ; un compte : le nombre d'éléments lus et écrits pour simplifier un même groupe est le même dans un maillage de 10⁴ et de 10⁷ triangles |
    | ✎ `geometrie-hierarchie` | **servie à l'image** : regroupement, simplification à bords verrouillés, écart des normales borné, calage, borne des racines, erreurs monotones, sphères emboîtées, `MeshletGroup`, origines, forêt (deux regroupements pour le banc), bornes des sous-arbres, paquets rangés par groupe-enfant, `group` et `NO_GROUP`, version du format, budget, déterminisme ; `shaders/hierarchy.slang` ; son banc contre `clusterlod` | `G/src/hierarchy/**`, `G/shaders/hierarchy.slang`, `G/tests/hierarchy.rs`, `bench/geometrie-hierarchie/**` | voir le point 10 bis ; sa section de `docs/help/en/rendering/geometry.md` | `geometrie-niveaux` | `error_is_monotone_or_refused`, `lod_spheres_nest`, `group_borders_stay_locked`, `root_meshlet_has_no_group`, l'essai de `tests/build.rs` (`group` à 0) vert, `hierarchy_build_is_deterministic`, `build_stays_under_its_budget`, `meshlet_hierarchy_matches_its_reference` ; **banc** : à erreur égale, autant de triangles que `clusterlod` ou moins ; temps de construction dans le bruit ou meilleur, à 10⁶, 10⁷ et 10⁸ triangles |
    | ⊕ `geometrie-compacte` | le format en mémoire (point 4.2) et **le codage de disque** (point 4.8, la part de `t3dd_geometry` : le codeur et son décodeur, purs) ; `shaders/compact.slang` et son décodeur de référence sur le processeur (pour les essais seulement) ; son banc contre le §3.7, les bandes optimales, DGF, et les codecs de sommets et de paquets de meshoptimizer 1.1 (outils du banc) | `G/src/compact/**`, `G/src/disk_codec/**`, `G/shaders/compact.slang`, `G/tests/compact.rs`, `G/tests/disk_codec.rs`, `bench/geometrie-compacte/**` | voir le point 10 bis ; sa section du manuel | `geometrie-hierarchie` | `compact_decodes_like_the_reference`, `strip_triangle_decodes_alone` (redémarrages compris), `shared_vertices_decode_the_same`, `references_never_leave_their_group`, `wide_span_meshlet_keeps_the_grid`, `tangent_frame_holds_its_precision` (erreur moyenne du repère sous celle du SNORM de 10 bits), `disk_codec_round_trips_exactly` ; **banc** : octets en mémoire et sur disque par triangle de source, en 16 et 10 bits, sur le corpus et sur le maillage de CMP-2, contre les 11,4 du moteur étudié ; débit de décodage par cœur |
    | ✎ `bench-prep-tramage-micro` | **en plus** : la chaîne `slangc` → `metallib` compile un maximum atomique de 64 bits et le plan B ; le croisement qui fixe `micro_max_px` | inchangés | — | `metal-pont-dessin`, `gpu-L7`, `metal-L2` (l'heure de la carte, absente de `metal-pont-dessin`) | fiche, commande, résultat versé : temps de la carte du circuit et du calcul pour des triangles de 0,5 à 64 pixels, rendus partiels relevés |
    | ⊕ `rendu-hierarchie` | `render_dense` (manifeste, option de compilation, installation, ses vingt-neuf réglages) ; tableaux de la hiérarchie ; **résidence par groupe sous la règle par pixel**, depuis la mémoire du processeur (fermeture, demandes après l'occlusion, anticipation par le mouvement, âges gardés, installations, allocateur à sous-classes de `gpu.md`) ; lecture du format ; parcours par tours et par fils persistants (sûrs partout par l'attente bornée, choisis par la mesure) ; `refine`, marge, fondu ; raccourci ; bits ; liste de la phase 2 ; listes de rejet par défaut ; `dense_settle`, réserves, régions grossières ; réserve grossière ; compteurs ; `render.mesh.rebuild` ; modes `meshlets` (pour les maillages à hiérarchie), `meshlet_groups`, `cut_level`, `residency` (f-6, à lui) ; `bench/rendu-dense` | `R/src/dense/mod.rs`, `R/src/dense/cut.rs`, `R/src/dense/traverse.rs`, `R/src/dense/settle.rs`, `R/src/dense/residency.rs`, `R/src/dense/diag.rs`, `R/src/commands/dense.rs`, `R/src/settings/dense.rs`, `R/shaders/dense_traverse.slang`, `R/shaders/dense_traverse_persistent.slang`, `R/shaders/dense_cut.slang`, `R/shaders/dense_settle.slang`, `R/shaders/dense_requests.slang`, `R/shaders/dense_diag.slang`, `R/tests/dense.rs`, `bench/rendu-dense/**` | voir le point 10 bis ; `docs/design/core.md` (amendement : le module connu) | `rendu-L2`, `rendu-occlusion`, `rendu-niveaux`, `geometrie-hierarchie`, `geometrie-compacte` ; la recherche de brevets ; R-R1 ; G-R1 (sinon l'arité du réglage) | `cut_covers_each_surface_once`, `tree_pruning_never_drops_a_cut_cluster`, `group_margin_keeps_the_cut_valid`, `group_fade_keeps_the_cover_exact`, `hierarchy_cut_has_no_crack`, `forced_level_gives_a_valid_cut`, `occlusion_never_loses_a_visible_meshlet_across_cut_changes`, `queue_overflow_never_doubles_a_surface`, `visible_reserve_is_taken_before_phase_one`, `coarse_region_keeps_the_rest_of_the_instance`, `reject_lists_change_no_decision`, `persistent_traversal_finishes_without_progress_guarantee`, `motion_prefetch_requests_ahead_of_rotation`, `persistent_and_level_traversals_give_the_same_cut`, `residency_closure_keeps_the_cut_exact`, `hidden_groups_request_nothing`, `fresh_block_is_not_evicted`, `missing_group_shows_coarser_never_a_hole`, `deeper_mesh_draws_its_roots_until_rerecorded`, `reserve_overflow_grows_by_pages_or_coarsens`, `persistent_is_refused_off_apple_metal`, `compact_reader_matches_the_reference_decoder`, `arriving_block_wakes_a_still_view_once`, `off_dense_module_declares_no_pass_and_no_setting`, et, avec un maillage à hiérarchie, `still_view_submits_none_of_its_passes`, `image_allocates_nothing_once_warm`, `render_image_never_waits_on_the_gpu`, `draw_count_does_not_grow_with_the_scene` ; **banc** `bench/rendu-dense` (point 12) ; poids publié |
    | ⊕ `rendu-flux-geometrie` | **le disque** (point 4.8) : le conteneur (T-IO-6, un bloc par groupe, l'écart dit), écrit par la construction, adressé par le contenu, et sa variante de plateforme sous Apple ; le sommaire ; le codage de disque à nous (son codeur et son décodeur purs sont à `geometrie-compacte`) ; la recopie des sommets nommés sur la carte ; la couche générale par `lz4_flex` et `ruzstd` (dépendances neuves de `t3dd_renderer`, sans options par défaut), avec un dictionnaire par maillage ; le regroupement des lectures voisines ; les morceaux de la variante Apple ; les lectures et le décodage **sur chaque chemin du tableau du point 4.8, hors GDeflate** (repli des tâches de fond partout ; DirectStorage sans GDeflate ; `io_uring` ; file d'entrées-sorties de Metal, mémoire unifiée ou carte séparée), chacun bloqué et dit sans sa capacité ou sans le lot de frontière qui le porte ; la réserve de blocs sans miroir et l'ordre « plage prise, bloc écrit, case résidente » sur chaque chemin ; le budget en millisecondes, cumulé ; ses quatre réglages | `R/src/dense/stream.rs`, `R/src/dense/container.rs`, `R/src/dense/stream_paths.rs`, `R/src/settings/dense_stream.rs`, `R/shaders/dense_decode.slang`, `R/shaders/dense_patch_refs.slang`, `R/tests/dense_stream.rs` | une ligne de `R/src/dense/mod.rs`, de `R/src/settings/mod.rs` et de `R/src/dense/residency.rs` (la source des blocs) ; manifeste (trois recettes) ; `R/Cargo.toml` (les deux dépendances) ; la ligne d'écart de la stack, si `docs/regles/04` en tient une liste | `rendu-hierarchie`, `geometrie-compacte` ; la recherche de brevets ; pour chaque chemin de carte ou de système, son lot de frontière demandé à `gpu.md` (demandes (a) et (b)) : sans lui, ce chemin est bloqué et dit, le repli tourne | `container_is_content_addressed`, `reads_never_run_in_the_image`, `cold_start_shows_roots_then_detail`, `stream_time_budget_is_kept`, `every_stream_path_decodes_the_same_bytes` (chaque chemin disponible donne les mêmes blocs que le repli, au bit près), `missing_path_is_blocked_and_said`, `named_vertices_are_copied_on_the_card`, `neighbour_reads_are_merged`, `block_is_written_before_its_slot_is_resident` (sur chaque chemin disponible), `block_reserve_keeps_no_mirror` (aucune copie du processeur, aucun envoi de zéros) ; **banc** : taille sur disque, taux de la couche selon la taille de bloc avec et sans dictionnaire, lectures par image, débit par chemin, temps de carte du décodage et de la recopie, facteur de lecture sous Apple, vitesse d'arrivée du détail avec le disque, sur chaque plateforme disponible |
    | ⊕ `flux-gdeflate` | **un codeur et un décodeur GDeflate sur le processeur, écrits par nous, en Rust**, d'après la description du flux de `draft-uralsky-gdeflate-00` (brouillon individuel expiré ; aucune crate en Rust pur ne l'offre : `gdeflate` 0.4.1 lie une bibliothèque C) ; **tous les chemins GDeflate** (M-5) : DirectStorage avec GDeflate par la carte, `VK_EXT_memory_decompression` et `VK_NV_memory_decompression`, le noyau de calcul porté en Slang (`microsoft/DirectStorage`, `GDeflate.hlsl`, Apache-2.0 d'après son en-tête, son avis gardé) ; le choix `gdeflate` de `render.dense.disk_codec` ; il passera à `t3dd_io` en P4, avec les autres codecs de T-IO-6 | `R/src/dense/gdeflate/**`, `R/shaders/gdeflate.slang`, `R/shaders/NOTICE`, `R/tests/gdeflate.rs`, `R/tests/data/gdeflate/**` (vecteurs de référence) | une ligne de `R/src/dense/mod.rs` et de `R/src/dense/stream_paths.rs` ; la ligne `gdeflate` de `disk_codec` ; manifeste (une recette) | `rendu-flux-geometrie` ; demande (b) à `gpu.md` pour les chemins de la carte | `gdeflate_round_trips_exactly` ; **`gdeflate_matches_external_vectors`** : des flux de référence **écrits une fois par le codeur publié** (la bibliothèque du processeur de `microsoft/DirectStorage`), rangés comme données d'essai avec leur avis de licence, lus par notre décodeur et par le noyau porté, et nos flux lus par le décompresseur du pilote là où il existe (DirectStorage, l'extension de Vulkan), au bit près ; débit publié |
    | ⊕ `rendu-tramage-micro` | le tri, les deux sortes dans la réserve, le dessin logiciel en 64 bits sur chaque API (point 4.6) et le plan B, la lecture du plan logiciel par `surface.slang` et la pyramide, l'effacement, les lignes `micro_raster` et `soft_clear` ; le mode `raster_path` (f-6, à lui) | `R/src/dense/micro.rs`, `R/src/settings/dense_micro.rs`, `R/shaders/raster_micro.slang`, `R/shaders/raster_micro_split.slang`, `R/tests/micro.rs` | voir le point 10 bis ; une ligne de `R/src/settings/mod.rs` et de `R/src/dense/mod.rs` | `rendu-hierarchie`, `rendu-occlusion`, `rendu-chemins` (`raster_packed.slang`, lu sans le changer), `bench-prep-tramage-micro` publié ; la recherche de brevets | `soft_and_hard_raster_agree`, `no_gap_between_soft_and_hard_clusters`, `soft_raster_is_deterministic`, `split_writes_match_packed` (deux phases, la phase 2 plus proche, dix mille triangles dans un ordre tiré au hasard, cent essais ; fautes posées : sans barrière, sans remise à 0), `soft_raster_is_millimetric_far_from_origin`, `micro_raster_blocked_without_atomic64_is_said` ; la table écrite sur la machine de mesure ; logiciel plus rapide que le circuit au-delà du bruit sur la scène de triangles minuscules, **ou** la table dit `hardware` pour cette machine, chiffres au rapport ; poids publié |
    | ✎ `bench-cmp` | **ne garde que CMP-1** ; un découpage, rien de retiré | `bench/cmp-objets-dynamiques/**` | — | inchangé | C-10 publié pour CMP-1 |
    | ⊕ `bench-cmp-massive` | **CMP-2, comparé au moteur étudié sur la machine de mesure**, en deux scènes : « un énorme maillage » (au moins 10⁸ triangles, recette de `render.mesh.register {generator}` à graine fixe qui imite la répartition du détail d'une numérisation, écrit aussi en glTF binaire par le banc, sans dépendance neuve, importé à l'identique dans le moteur étudié, sa géométrie virtualisée allumée) et « beaucoup d'instances » (10⁵ instances de 100 maillages uniques de 10⁴ triangles ; **sa géométrie virtualisée mesurée allumée et éteinte**, la meilleure des deux pour lui retenue, f-14) ; la fiche : taille, trajectoire de la caméra (de l'intérieur, avec des sauts), durée, définition (plein écran), mêmes fonctions des deux côtés (sans ombres, ciel ni post-traitement en P3 ; aucun agrandisseur, ou le même réglage), son meilleur réglage raisonnable, jamais bridé, son réservoir à son défaut, notre règle à son défaut ; relevés : images par seconde (moyenne, 1 % le plus lent), temps de la carte, mémoire de géométrie résidente (`render.scene.get` contre son réservoir plus ses racines), taille sur disque, temps de construction (le sien à l'import du glTF), vitesse d'arrivée du détail, écart d'image, captures ; le côté du moteur étudié lancé par le mainteneur | `bench/cmp-geometrie-massive/**` | — | `bench-rendu`, `rendu-hierarchie`, `rendu-flux-geometrie`, `rendu-tramage-micro`, `geometrie-compacte` | **sur chacune des deux scènes, des planchers** : (1) **C-10**, strictement plus d'images par seconde, en moyenne et sur le 1 % le plus lent, le double publié comme cible ; (2) **mémoire de géométrie résidente** au plus la sienne, l'écart publié en Mio et en part ; (3) **taille sur disque** au plus **sa taille mesurée sur sa version 5.8** (à égalité visée au format par défaut, strictement moins avec la couche générale ; le rapport écrit ce qui est tenu) ; (4) **image strictement plus fidèle** : un écart FLIP plus faible que le sien à une seule référence, notre tramage à 16 échantillons par pixel du maillage entier, sans hiérarchie, ou le rendu de référence du moteur (T-RND-18) quand il existe ; (5) **arrivée du détail plus rapide**, sans trou ni attente visible plus longue ; (6) **temps de construction** au plus le sien à l'import (M-8) ; un plancher manqué s'écrit « manqué » avec son chiffre et sa cause, et revient au mainteneur (`docs/regles/05`) ; les chiffres valent pour la machine de mesure, et le rapport ne les transpose à aucune autre plateforme (DEC-148) |

    **10 bis. Les coutures neuves** (⊕ lignes de la table des coutures du §14) :

    | Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
    |---------|-----------------------|-----------------------|
    | ⊕ le bloc d'un module | `R/Cargo.toml` (`rendu-L1`) | le bloc de `render_dense` et son option de compilation (`rendu-hierarchie`) |
    | ⊕ l'envoi d'un maillage construit | le fichier de l'enregistrement des maillages de `rendu-L1` (nommé à son départ) | une ligne d'appel pour la hiérarchie et la résidence (`rendu-hierarchie`) |
    | ⊕ le tramage du circuit | le shader de tramage du chemin `instances` de `rendu-L1` (nommé à son départ), `R/shaders/raster_indices.slang`, `R/shaders/raster_mesh.slang` (`rendu-chemins`) | la lecture par `compact.slang`, une ligne chacun (`rendu-hierarchie`) |
    | ⊕ la reconstruction au pixel | `R/shaders/surface.slang` (`rendu-L1`) | la lecture par `compact.slang` (`rendu-hierarchie`) ; la lecture du plan logiciel (`rendu-tramage-micro`) |
    | ⊕ le test d'occlusion | `R/shaders/occlusion.slang`, `R/src/cull/occlusion.rs` (`rendu-occlusion`) | le bit de groupe, les listes de rejet, les demandes après le test, une ligne d'appel chacun (`rendu-hierarchie`) |
    | ⊕ la pyramide | `R/shaders/pyramid.slang` (`rendu-occlusion`) | la lecture du plan logiciel (`rendu-tramage-micro`) |
    | ⊕ la réserve grossière | `R/src/cull/coarse_reserve.rs` (`rendu-niveaux`) | la source « racines » (`rendu-hierarchie`) |
    | ⊕ le choix du niveau | `R/shaders/lod.slang` (`rendu-niveaux`) | le renvoi vers la forêt, une ligne (`rendu-hierarchie`) |
    | ⊕ l'élimination des instances | `R/shaders/cull_instances.slang` (`rendu-L1`, déjà couture) | la semence des racines des arbres de niveau (`rendu-hierarchie`) |
    | ⊕ les modes de diagnostic | `R/src/diag/mod.rs` (`rendu-diagnostic`) | une ligne par mode, qui renvoie au lot qui le possède, si `rendu-diagnostic` est fusionné ; sinon il les ajoute à son départ |
    | ⊕ la grille et le découpeur | `G/src/grid.rs`, `G/src/cluster.rs` (`geometrie-L1`) | la borne d'étendue de la disposition, la borne de l'étendue du maillage pour le format serré, l'entrée « région » (`geometrie-hierarchie`) |
    | ⊕ la construction | `G/src/lib.rs`, `G/src/input.rs`, `G/src/build.rs`, `G/src/built.rs`, `G/src/format.rs`, `G/shaders/meshlet.slang` (`geometrie-L1`) | le module, le champ `hierarchy`, l'appel, l'accesseur, la version, `NO_GROUP` (`geometrie-hierarchie`) ; la disposition `Compact`, les bits 16 à 30 de `displacement_bound`, le sens des champs (`geometrie-compacte`) |
    | ⊕ les paramètres de la hiérarchie | `G/src/hierarchy/params.rs` (`geometrie-hierarchie`) | `CompactParams` (`geometrie-compacte`) |
    | ⊕ la source des blocs | `R/src/dense/residency.rs` (`rendu-hierarchie`) | la lecture du disque (`rendu-flux-geometrie`) |

    Les coutures existantes du §14 restent. **Ce qui ne change pas** : `rendu-L1`, `rendu-L2`,
    `rendu-occlusion`, `rendu-niveaux`, `rendu-chemins` et leurs critères.

11. **État de l'art (DEC-313), vérifié sur le web le 2026-12-14.** Les lignes du §8 restent ; celles-ci
    s'ajoutent (la ligne de Karis 2021 du §8 passe à « avancé, amendement 3 » ; T-RND-6, au point 20).

    | Source et date | Ce qu'elle dit (chiffres de la source) | Ce qu'on en prend |
    |----------------|----------------------------------------|-------------------|
    | Cignoni et al., *Batched Multi Triangulation*, IEEE Visualization 2005, https://vcg.isti.cnr.it/Publications/2005/CGGMPS05 | un graphe de morceaux de surface précalculés, stockés hors de la mémoire centrale, choisis à l'exécution | l'origine publique du graphe à bords communs et de sa résidence par morceaux |
    | Karis, Stubbe, Wihlidal, SIGGRAPH 2021, https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf (relu le 2026-12-14) | bords verrouillés ; dessin logiciel « 3x faster than hardware on average » ; fils persistants « 25% faster on average » ; tangentes non gardées ; 433 × 10⁶ triangles de source, 882 × 10⁶ dans la hiérarchie, 7,67 Go au format de mémoire, 11,4 octets par triangle de source sur disque | les principes publiés ; ses chiffres comme planchers |
    | Spec `geometrie-virtualisee.md` du moteur étudié, §3, §4.1, §7, §10 (relue le 2026-12-14) | pages de flux de 128 Kio, réservoir de 512 par défaut, pages racines (2 048 de 32 Kio d'abord), 128 installations par image, parcours testé contre la pyramide et seconde passe, simplification qui pondère les attributs, index en bandes | les chiffres à battre ; ce qui est à égalité (point 11 bis) |
    | meshoptimizer 1.0 (9 décembre 2025, https://zeux.io/2025/12/09/meshoptimizer-v1/) ; l'en-tête `clusterlod` du dossier `demo` de https://github.com/zeux/meshoptimizer (MIT) | `partition_size` 16, `simplify_ratio` 0,5, `simplify_threshold` 0,85 ; sommets partagés verrouillés par position ; une forêt, un arbre par niveau | étalon (DEC-146), deux points de départ, la forme « un arbre par niveau » |
    | zeux.io, *Billions of triangles in minutes*, 30 septembre 2025, https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/ | Zorah construite en 2 min 35 s sur un Ryzen 7950X ; l'effacement d'un tableau entier par groupe dominait ; trier par taille ; « too many roots » | simplification par région ; tri par taille ; borne des racines |
    | zeux.io, *Billions of triangles redux*, 30 septembre 2026, https://zeux.io/2026/09/30/billions-of-triangles-redux/ (relu le 2026-12-14) | codec de paquets de meshoptimizer 1.1 (avril 2026) : environ 6,5 bits par triangle, « up to 10 GB/s of decoding throughput on one CPU core » ; codec de sommets v1, normalisé en `KHR_meshopt_compression` « in early 2026 » : 31,3 Go pour 63,3 Go bruts ; avec zstd par-dessus : 27,4 Go ; « either decoder is noticeably faster than Zstandard » ; décodage pendant le flux « almost invisible in the profiler » ; erreurs d'attributs bornées : géométrie de 996 à 678 Mo | le codage de disque (point 4.8), la couche générale par-dessus, la borne de l'erreur des normales |
    | zeux.io, *Quantizing tangent frames*, 30 avril 2026, https://zeux.io/2026/04/30/quantizing-tangent-frames/ (relu le 2026-12-14) | `oct11x2+a10`, 32 bits : normale à 0,027° d'erreur moyenne, tangente à 0,091° ; le SNORM de 10 bits (60 bits) : 0,031° et 0,033° ; « The orientation is always either +1 or -1 » ; décodage « ~50 ALU ops » | le repère tangent compact (point 4.2) |
    | NVIDIA, `vk_lod_clusters`, https://github.com/nvpro-samples/vk_lod_clusters, `docs/raster_twopass_culling.md`, `docs/streaming.md` (Apache-2.0, relus le 2026-12-14) | listes de rejet ; flux « at the granularity of geometry groups », demandes pendant le parcours, une par image, retraits par âge, groupe le plus grossier toujours chargé ; groupes compressés (positions et coordonnées « bit-packing », index par `meshopt_encodeMeshlet`, « around 3x »), « decoded back on the CPU … fast enough to sit in the streaming path » | raccourci des racines, listes de rejet, unité « groupe », demande unique, décodage pendant le flux |
    | Kuth et al., *Towards Practical Meshlet Compression*, arXiv 2404.06359, 2024 | bandes généralisées optimales ; « 16:1 compared to the vertex pipeline » ; 15,5 × 10⁶ triangles décodés et tramés en 0,59 ms (RX 7900 XTX) | les bandes à accès direct |
    | AMD, DGF, https://gpuopen.com/learn/amd-dgf-an-open-geometry-compression-standard/ (2025) | blocs de 128 octets de 64 sommets et 64 triangles | étalon du banc |
    | Schütz et al., *CuRast*, arXiv 2604.21749, avril 2026 | tramage logiciel CUDA de « hundreds of millions of triangles » : « 2-5x (unique) or up to 12x (instanced) faster than Vulkan », **sans niveaux de détail** (laissés en « future work ») | le tri des triangles par taille ; aucune comparaison avec le moteur étudié n'en est tirée |
    | Bevy, *Virtual Geometry in Bevy 0.16* (27 mars 2025) et *0.15* (14 novembre 2024), https://jms55.github.io/ | atomiques de texture 64 bits, environ 0,42 ms de mieux ; tramage logiciel sous 64 pixels ; « culling is the biggest bottleneck » ; Vulkan et Metal seulement | tampon contre texture au banc |
    | Apple, *Metal Feature Set Tables*, 23 octobre 2026, https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf | Apple8 : minimum et maximum 64 bits « only on macOS » ; tout dès Apple9 ; progression garantie : Apple11 ; éparses à placement : Metal 4, Apple8 | portes du point 14 |
    | Apple, `MTLIOCommandQueue` et `MTLIOCompressionMethod`, https://developer.apple.com/documentation/metal/mtliocompressionmethod (relus le 2026-12-14 : macOS 13, iOS 16 ; méthodes `lz4`, `lzBitmap`, `lzfse`, `lzma`, `zlib`) | une file qui lit les fichiers et écrit dans les ressources de la carte, avec décompression | le chemin Metal du point 4.8 |
    | Khronos, `VK_EXT_memory_decompression`, https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_memory_decompression.html ; `VK_NV_memory_decompression`, https://docs.vulkan.org/refpages/latest/refpages/source/VK_NV_memory_decompression.html (relus le 2026-12-14) | décompression par la carte, méthode GDeflate 1.0, dont les données sont « streamed in 64 KB blocks » ; l'EXT ratifiée | le chemin Vulkan du point 4.8 |
    | GDeflate : projet de norme à l'IETF (2024), https://www.ietf.org/archive/id/draft-uralsky-gdeflate-00.html ; décodeur de calcul publié, `microsoft/DirectStorage`, dossier `GDeflate/shaders` (`GDeflate.hlsl`, **sous Apache-2.0 d'après son en-tête**, dans un dépôt sous MIT, vérifiés le 2026-12-14), https://github.com/microsoft/DirectStorage/tree/main/GDeflate ; débits sous DirectStorage : 21,67 Go/s (Intel, Arc A770, https://www.intel.com/content/www/us/en/developer/articles/news/directstorage-on-intel-gpus.html), 33,12 Go/s (disque PCIe 5.0, https://www.tomshardware.com/news/nvidia-driver-boosts-gpu-decompression-by-17-percent-on-pcie-50-ssds) | un flux ouvert et un décodeur de calcul portable | les chemins Windows et Vulkan du point 4.8 ; le noyau porté en Slang |
    | Microsoft, *HLSL Shader Model 6.6 : Int64 and Float Atomics*, https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_Int64_and_Float_Atomics.html | 64 bits obligatoires sur tampons bruts ; facultatifs sur ressources typées | ligne Direct3D 12 du point 14 |
    | NVIDIA, *RTX Mega Geometry 2.0* (presse, 2026), https://www.tomshardware.com/pc-components/gpus/nvidias-rtx-mega-geometry-2-0-streams-ray-tracing-geometry-into-vram-on-demand-nanite-inspired-design-drops-detail-instead-of-dropping-out ; Microsoft, aperçu des géométries en paquets et des structures partitionnées (octobre 2026), https://devblogs.microsoft.com/directx/clas-ptlas-preview/ | flux de géométrie de rayons sous budget, détail baissé plutôt que perdu ; reconstruction annoncée « jusqu'à dix fois » plus rapide (source de presse et aperçu, non mesurés ici) | pour P3c et P10 (rayons) |
    | Recherche académique 2024 à 2026 sur les graphes de paquets de triangles | rien de neuf trouvé sur les triangles ; les codecs neufs sont des bibliothèques et des billets (ci-dessus) | — |

11 bis. **Meilleur qu'Unreal, à égalité, ou plus tard : la liste honnête** (précisions du mainteneur du
    2026-12-14 ; G-3 de la quatrième conformité). Rien n'y est affirmé sans source vérifiée ou sans le
    défaut de la spec qui le montre ; les chiffres sont des estimations, à mesurer.

    **Vraiment meilleur que le moteur étudié** (pris maintenant) :

    | Technique | Source | Ce qu'elle gagne | Sur quelles plateformes |
    |-----------|--------|------------------|------------------------|
    | Les grands triangles au circuit sans effet de bord dans le fragment, à côté du tramage logiciel | Apple, WWDC20 session 10602 (un effet de bord dans le fragment « fait revenir au cas sans élimination » des surfaces cachées) ; spec §4.1 point 7 (son chemin matériel écrit par atomique) | images par seconde sur les cartes à tuiles | Apple, Arm, Qualcomm (cartes à tuiles) ; ailleurs, à égalité |
    | Une marge par groupe contre le clignotement, qui garde la couverture exacte ; un fondu par groupe en option | ce design (point 4.3) ; spec : aucun mécanisme lu | beauté (stabilité) | toutes |
    | Une unité de résidence sept à huit fois plus fine (groupe de 16 à 18 Kio contre page de 128 Kio) et un budget qui suit l'écran, racines comprises | spec §3 et §7 | mémoire résidente : **de l'ordre de 50 à 110 Mio de moins, estimé** à 4 112 × 2 658 (50 avec tangentes, 110 sans), place perdue de l'allocateur comprise dans la réserve ; environ 468 de moins à 1 920 × 1 080 ; **si la réserve déborde, soit la règle grandit pour garder l'image et la mémoire est comparée de nouveau (au-dessus de la sienne, c'est une perte en mémoire), soit, au choix `coarsen`, l'image est en deçà de la sienne** ; dans les deux cas, dit et rendu au mainteneur ; le cas : une scène dont le détail utile dépasse notre budget mais tient dans son réservoir ; la mesure qui tranche : les planchers (2) et (4) de `bench-cmp-massive` sur la même trajectoire | toutes |
    | L'anticipation des demandes par le mouvement de la caméra (position et orientation), bornée | spec NAN-F2 (aucune anticipation par défaut) | arrivée du détail | toutes |
    | Une règle de fermeture et des racines dans le budget, sans arrêt | spec NAN-F1 (arrêt fatal à l'épuisement des racines) | robustesse | toutes |
    | Les débordements décidés avant la phase 1, repli par région | spec NAN-F6 (troncature silencieuse) | aucun trou, aucune surface en double | toutes |
    | Le plan B en deux passes de 32 bits | spec §15 (sur Mac, sa géométrie virtualisée exige la génération du M2 et macOS 15) | la géométrie dense sans atomique de 64 bits (M1, iPhone d'Apple8, navigateur) | toutes |
    | Les erreurs en flottants de 32 bits ; une construction bornée en mémoire et déterministe | spec NAN-F10, NAN-F11, INV-7 (« non établi ») | précision du choix aux échelles extrêmes, robustesse | toutes |

    **À égalité** (sa forme, ou une capacité qu'il a déjà ; un meilleur défaut au mieux) :
    - **le disque** : **à égalité visée** (point 4.8 : de 10,5 à 11 octets par triangle de source au
      format par défaut, de 9,4 à 10,0 sans tangentes, estimés avant couche générale, contre ses 11,4 couche
      comprise, sur une part supposée des écarts ; strictement moins avec la couche générale et son
      dictionnaire, à mesurer) ; il passe dans la table du dessus seulement si `bench/geometrie-compacte` et le
      plancher (3) de `bench-cmp-massive` le montrent ;
    - **les tangentes** : il les garde en option (jusqu'à 12 bits, 7 par défaut, spec §7) ; nous, par
      défaut, sur un repère compact à 12 bits d'angle (zeux.io, avril 2026) : un meilleur défaut, pas une
      capacité qu'il n'a pas ;
    - **la décompression par le système ou par la carte** : il se sert du décompresseur matériel des
      consoles (Karis 2021) et transcode la géométrie sur la carte ; nos chemins par plateforme (point 4.8)
      l'égalent, sans gain montré ;
    - le tramage logiciel des triangles minuscules (Karis 2021 ; *CuRast* compare au tramage de Vulkan
      sans niveaux de détail, pas à lui) ;
    - la seconde passe d'occlusion et les listes de rejet (spec §4.1 point 6) ;
    - les index en bandes (spec §4.1 point 6, §7), et la topologie de disque visée à 5 bits par triangle
      (la sienne, Karis 2021) ;
    - l'erreur qui compte les normales (spec §4.1 point 4), bornée par la taille des triangles (lui : par
      leur aire cumulée, zeux.io 2026) ;
    - la hiérarchie à bords verrouillés et à erreur monotone ;
    - les fils persistants (lui aussi sur PC ; nous, sûrs partout par l'attente bornée, choisis par la
      mesure) et les arbres de 32 enfants (un gain possible en tours, à mesurer).

    **Ce qui n'est pas une technique** : le temps de construction, la mémoire, le disque, l'arrivée du
    détail sont des **planchers mesurés** de `bench-cmp-massive`, pas des gains affirmés.

    **Plus tard** : une erreur qui tient compte de la silhouette (Surace et al., Eurographics 2023,
    trouvée par la recherche, **non relue**) ; le transcodage par la carte comme chemin par défaut, et les
    ressources éparses (P10) ; les structures de rayons par paquet (P3c, P10).

12. **Essais et bancs** (lignes neuves du §12). Les essais sont aux lignes des lots du point 10.
    `cut_covers_each_surface_once` compare à une coupe de référence calculée par le processeur, **dans les
    essais seulement**. **Bancs** :
    - `bench/geometrie-hierarchie` : construction, contre `clusterlod` ;
    - `bench/geometrie-compacte` : octets en mémoire et sur disque, en 16 et 10 bits, contre le §3.7, les
      bandes optimales, DGF et les codecs de meshoptimizer 1.1 ; débit de décodage par cœur ;
    - `bench/prep-tramage-micro` : circuit contre calcul ;
    - `bench/rendu-dense` (neuf), **sur chaque plateforme disponible** (la machine de mesure d'abord ; les
      autres dès qu'une machine les mesure, DEC-148) : temps de la carte par passe ; tours, arité,
      regroupement ; par tours contre fils persistants (permis partout, sauf sous WebGPU) ; listes de rejet avec et sans,
      part employée ; format contre §3.7 et option à 10 bits ; coût de lecture par chemin de tramage ;
      triangles tramés contre le choix objet par objet ; effacement ; lecture double ; marge ; **résidence** :
      mémoire résidente en fonction de la règle par pixel et de `normal_error_weight`, octets lus,
      **vitesse d'arrivée du détail** après des sauts, avec et sans anticipation, débit par chemin de
      lecture ; **fidélité** : écart FLIP (Andersson et al., NVIDIA, 2020, outil du banc, licence lue au
      lot) à la référence unique, stabilité sous la mire `fine-detail-flicker`, fondu avec et sans ;
    - `bench/cmp-geometrie-massive` : CMP-2, comparé au moteur étudié (point 10).

13. **Les seize défauts.**

    | # | S'applique ? | Réponse de l'amendement | Vérification |
    |---|:---:|---|---|
    | D1 | oui | tableaux `Pod` indexés, aucun objet par groupe ni par nœud, le maillage par sa poignée | revue ; contrôle de conformité ; `stale_view_id_is_refused` |
    | D2 | oui | construction des groupes en parallèle, posée dans un ordre fixé par le contenu ; lectures et décodage en parallèle sur la famille de service | `hierarchy_build_is_deterministic` ; `bench/geometrie-hierarchie` |
    | D3 | oui | rien n'est lu de la carte dans l'image : demandes, âges et compteurs lus des images plus tard ; tours connus du processeur ; débordements traités par la carte | `render_image_never_waits_on_the_gpu` avec un maillage à hiérarchie |
    | D4 | oui | files, listes, réserve de blocs et plan logiciel dimensionnés au point de service ; construction, lecture et décodage hors de l'image, sous leurs budgets | `image_allocates_nothing_once_warm` (blocs qui arrivent) ; `build_stays_under_its_budget` |
    | D5 | oui | `MeshletGroup`, `TreeNode` générés d'une source Slang ; une seule bibliothèque de lecture | `shared_structs_match_their_slang_source` ; `compact_reader_matches_the_reference_decoder` |
    | D6 | oui | douze recettes de calcul de plus (parcours par tours et persistant, coupe, `dense_settle`, demandes, rejets, tramage logiciel, plan B, décodage, recopie des sommets nommés, GDeflate, diagnostic), déclarées au chargement, sans variante par matière ni par maillage | `render_creates_no_pipeline_after_load` |
    | D7 | oui | tout sur la carte ; lancements par vue **bornés par la profondeur** des arbres résidents (par tours), ou un seul plus le relais (persistants), plus un nombre fixe de passes | `draw_count_does_not_grow_with_the_scene`, lancements compris |
    | D8 | oui | toutes les passes déclarées au graphe | validation du graphe ; `split_writes_match_packed` (faute posée sans barrière) |
    | D9 | non | sans objet : aucun script | — |
    | D10 | oui | un réglage reconstruit en fond ; `render.mesh.rebuild` ; conteneur adressé par le contenu ; shaders à chaud | `mesh_reregistered_replaces_in_place` étendu ; `container_is_content_addressed` |
    | D11 | oui | une construction ou une lecture qui échoue laisse plus grossier, dit ; jamais un arrêt | `failed_hierarchy_keeps_the_mesh_drawn` ; `missing_group_shows_coarser_never_a_hole` |
    | D12 | oui | sphères et sommets relatifs à la caméra en deux flottants ; la grille jamais relevée par un grand paquet | `soft_raster_is_millimetric_far_from_origin` ; `wide_span_meshlet_keeps_the_grid` |
    | D13 | oui | lectures asynchrones par chemin de plateforme ; blocs **décodés hors de l'image** sur les tâches de fond, ou par le système, ou par la carte (sur la file de calcul asynchrone là où elle est accordée, sinon une passe déclarée, son temps compté dans C-10), écrits droit dans l'anneau d'envoi ; installations au point de service | `reads_never_run_in_the_image` ; `every_stream_path_decodes_the_same_bytes` |
    | D14 | oui | aucune crate neuve, aucun générique public | C-1 |
    | D15 | oui | caméra lue à son adresse par les passes neuves ; aucun pic à l'arrivée d'un bloc (budget de temps du flux, réenregistrement en fond) | `camera_is_read_by_address_in_every_pass` ; `bench/latence` ; C-6 pendant l'arrivée du détail |
    | D16 | oui | scène et caméra immobiles : aucune passe ; l'interrupteur se réveille une fois à l'arrivée d'un bloc (fait « version de la résidence ») et pendant un fondu ; aucune lecture sans demande | `still_view_submits_none_of_its_passes` ; `arriving_block_wakes_a_still_view_once` ; `bench/scene-immobile-gpu` |

    **Défauts de la spec `geometrie-virtualisee.md`** : NAN-F1 : racines dans le budget, refus par code ;
    NAN-F2 : anticipation par la marge et le mouvement ; NAN-F3 : budget de temps, lectures parallèles,
    aucune allocation par bloc dans l'image ; NAN-F4 : D16 ; NAN-F5, NAN-F9 : recettes fixes, deux chemins
    de tramage ; NAN-F6 : `dense_settle`, régions grossières, compteurs ; NAN-F7 : un paquet, jamais
    l'objet ; NAN-F8 : aucun seuil relevé par la charge, un budget trop petit montre plus grossier, dit ;
    NAN-F10 : 32 bits ; NAN-F11 : budget de construction ; NAN-F12 à F14 : P10. **Exigences** : EX-1
    (point 4.1), EX-2 (limites dites, refus par code), EX-3 (`render.mesh.get`), EX-4 (point 4.3), EX-5
    (point 4.5), EX-6 (`micro_raster`), EX-7 (aucun shader de maillage requis, aucune attente entre
    groupes sans garantie), EX-8 (points 4.7 et 4.8), EX-9 (points 4.5, 4.7, 4.9), EX-10 (D16), EX-11
    (recettes au chargement), EX-14 (vues d'ombre de P3c), EX-15 (point 15) ; EX-12, EX-13, EX-16 à EX-19 :
    P10. **Questions** : Q-1 (bancs), Q-2 (point 4.7), Q-3 (mètre en 32 bits), Q-4 (point 4.4), Q-5 (point
    4.6), Q-6 (D16), Q-7 (demandes de la carte après l'occlusion plus anticipation), Q-8 (point 4.8 : codage
    sur disque, décodage pendant le flux, décompression par le système ou la carte selon la plateforme),
    Q-9, Q-12, Q-14, Q-15 ; Q-10, Q-11, Q-13, Q-16, Q-17 : P10.

14. **Les chemins, plateforme par plateforme** (DEC-148, DEC-142 ; précision du mainteneur : tous les OS).
    Aucune fonction n'est absente : chaque manque est bloqué et dit (`render.status`, `PathState`), et un
    repli tourne toujours. La machine de mesure n'est jamais le cas général ; les chiffres de cet
    amendement sont des estimations valables pour toutes les plateformes, sauf ceux qui nomment un
    exemple (l'écran, la bande passante), et les mesures du banc vaudront pour leur seule machine.

    | Capacité demandée | Windows (D3D12) | Linux et Android (Vulkan) | macOS, iOS, iPadOS (Metal) | Xbox, PlayStation et autres consoles | Export web (WebGPU) | Repli | État |
    |-------------------|-------------------------|---------------------------|------------------------------|-------------|---------------------|-------|------|
    | parcours par tours | oui | oui | oui | kit | oui | — | Metal : à mesurer ici ; autres : conçus |
    | parcours par fils persistants | permis, attente bornée, barrières du producteur et du lecteur ; la garantie, lue si la demande (c) aboutit, lève la borne | permis (le modèle mémoire et sa portée appareil sont requis par Vulkan 1.3, le plancher de `gpu.md`) | permis si le langage lu est MSL 3.2 ou plus (macOS 15, iOS 18) **et** la carte une carte d'Apple ; sinon, par tours (Mac à carte séparée) ; garantie lue dès Apple11 | kit | **par tours seulement** (atomiques relâchés, aucune barrière de portée appareil) | par tours (relais à la fin de chaque lancement) | écrit partout ; choisi carte par carte par la mesure |
    | arité lue de la largeur SIMD (G-R1) | largeur des vagues | taille de sous-groupe | largeur d'exécution | kit | sous-groupes si accordés | le réglage | conçu |
    | lecture du format (opérations de bits) | `countbits`, `firstbithigh` | `bitCount`, `findMSB` | `popcount`, `clz` | kit | `countOneBits`, `firstLeadingBit` | format du §3.7 | Metal : à mesurer ici |
    | lecture du disque | DirectStorage (demande (b)) | `io_uring` (Linux) ; lecture asynchrone du système (Android) | `MTLIOCommandQueue` (demande (a)) | kit (DirectStorage et décompresseur matériel sur Xbox) | lecture du navigateur | tâches bloquantes de la famille de service, puis `t3dd_io` | repli : écrit partout ; chemins natifs : conçus, demandes (a) et (b) |
    | couche générale décompressée par le système ou la carte | **après `flux-gdeflate`**, GDeflate par DirectStorage (demande (b)) | **après `flux-gdeflate`**, `VK_EXT_memory_decompression` ou `VK_NV_memory_decompression`, sinon le noyau GDeflate publié (Apache-2.0) porté en Slang (demande (b)) | la file de Metal, sur **sa variante du conteneur** (`lz4`, `lzBitmap`) | décompresseur matériel de la console | — | décodée sur les tâches de fond | conçus ; macOS : à mesurer ici |
    | codage de disque | sur la carte (`dense_decode.slang`) quand la couche y est décodée, sinon tâches de fond | idem | tâches de fond (mémoire unifiée), ou la carte | selon le kit | tâches de fond | tâches de fond | écrit partout ; temps de carte compté |
    | ressources éparses | réservées, liées par tuiles | liaison éparse, lue | à placement, Metal 4, Apple8 et plus | kit | absent | réserve de blocs sous-allouée sans miroir (point 4.7) | P10 ; la réserve sous-allouée est le chemin de P3 partout |
    | dessin logiciel par atomique de 64 bits | modèle 6.6 : tampons bruts ; textures typées si accordées | `shaderBufferInt64Atomics` ; images par `VK_EXT_shader_image_atomic_int64` (`shaderImageInt64Atomics`), lus | Apple8 macOS : minimum et maximum ; Apple9 et plus : partout | kit | absent | plan B en deux passes de 32 bits, ou circuit seul | Metal macOS : à mesurer ici ; iOS d'Apple8 : plan B ; autres : conçus |
    | plan B en deux passes de 32 bits | oui | oui | oui | kit | oui | circuit seul | essayé sur la référence |
    | mémoire partagée ou séparée pour l'envoi des blocs | selon l'adaptateur | type lu | partagée sur les puces d'Apple | kit | non | copie au point de service | partagée : mesurée ici ; séparée : conçue |

    **Les demandes à `gpu.md`** (leurs numéros accordés à la fusion par l'agent qui conduit ; leur texte) :
    - **(a) La file d'entrées-sorties de Metal dans la frontière** : ouvrir un fichier écrit par le
      contexte de compression de Metal (`MTLIOCompressionContext`, son propre format, par morceaux, méthodes
      `lz4` et `lzBitmap` au moins), y lire une plage vers un tampon de la carte par une file
      `MTLIOCommandQueue`, et rendre la fin de la lecture par une valeur que le point de service lit sans
      attendre ; écrire ces fichiers depuis la construction ; un lot de frontière (DEC-242), dossier de
      l'`unsafe` fait.
    - **(b) La lecture avec décompression par la carte** : sous Direct3D 12, DirectStorage (file, requêtes
      vers un tampon, GDeflate par la carte, fin signalée sans attente) ; sous Vulkan,
      `VK_EXT_memory_decompression` et `VK_NV_memory_decompression` lues comme capacités, et leur
      commande enregistrée dans une bande ; chacune bloquée et dite sans sa capacité.
    - **(c), facultative : la garantie de progression des fils** lue par fabricant et pilote sous
      Direct3D 12 et Vulkan, là où il la documente ; elle ne sert qu'à lever la borne d'attente des fils
      persistants, qui sont sûrs sans elle.
    - **(d) Une réserve à plages sans miroir** (f-5) : un tampon de la carte sous-alloué par l'allocateur à
      deux niveaux de §3.8, qui rend seulement des décalages, **sans copie gardée sur le processeur et sans
      envoi par différences ni de zéros** ; l'écriture se fait par une tranche de l'anneau copiée vers la
      plage, ou par la carte ; le nombre de sous-classes par octave en paramètre de la réserve (de 0 à 4,
      aujourd'hui la constante `SUBDIVISION_BITS = 4`), donné par son propriétaire (ici
      `render.dense.block_fineness_log2`) ; la place libre, la plus grande plage libre et la place perdue
      à l'arrondi du pas de copie, lues, pour que la fragmentation se compte.
    Chacune s'écrit en amendement de `gpu.md`, validé par l'agent qui conduit (DEC-233) ; sans elle, son
    chemin est bloqué et dit, et le repli tourne.
    **L'amendement de `core.md`** (le module connu ; numéro accordé à la fusion) : « la table des modules
    connus (§3.2) gagne `render_dense`, sous-module de `render`, pris par défaut dans les hôtes « jeu » et
    « éditeur », jamais par l'hôte « serveur » ; non pris, son code n'est pas dans le jeu livré ».

15. **Surface de commande** (lignes du §9).

    | Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
    |---------------------|-----------|----------|-------|:---:|-----------------|
    | ✎ `render.mesh.get` | `mesh` | **en plus** : la hiérarchie (niveaux, groupes, paquets, nœuds, profondeur, octets par triangle de source en mémoire et sur disque, racines, groupes résidents, groupes calés, temps de construction, conteneur), ou pourquoi il n'y en a pas | lecture | non | — |
    | ✎ `render.scene.get` | `device?` | **en plus** : mémoire résidente des maillages à hiérarchie (racines, blocs, place perdue, tableaux), le budget et sa règle, temps de flux par image, chemin de lecture pris, demandes pendantes, bits de la vue | lecture | non | — |
    | ⊕ `render.mesh.rebuild` (`render_dense`) | `mesh` | numéro de la construction | reconstruit en fond ; l'ancien reste dessiné jusqu'au point de service qui pose le neuf | non | `render.mesh_ready`, `render.mesh_failed` |
    | ✎ `render.cull.stats` | `view?`, `images?` | **en plus** : tours, nœuds par tour, rejets, groupes à affiner, paquets de la coupe, paquets et triangles par voie, pixels du dessin logiciel, débordements par cause, régions grossières, instances en racines seules, groupes plus grossiers faute de résidence | lecture | non | — |
    | ✎ `render.debug.view` (`render_diag`) | `mode` | **en plus** : `meshlets` (les paquets de la coupe pour un maillage à hiérarchie), `meshlet_groups`, `cut_level`, `residency`, `raster_path` | une passe de diagnostic | non | — |
    | ✎ `render.policy.list`, `render.policy.set`, `render.policy.measure` | `key` | **en plus** : `micro_raster`, `soft_clear`, `traversal`, `traversal_occlusion`, `disk_codec` | comme au §9 | non | `render.policy_measured` |
    | ✎ `render.status` | — | **en plus** : `render_dense` pris ou non, chaque chemin du point 14 et sa raison | lecture | non | — |

    **Événement neuf** : `render.mesh_trimmed`, avec sa cause (`budget_full` : le budget est plein de blocs récents ; `discrete_chain` : un maillage sur sa chaîne discrète n'a que ses niveaux grossiers ; f-d). **Code neuf** : `geometry.build_over_budget`. Rien n'est
    accessible seulement par l'interface.

16. **C-10 et C-11.** **C-10** : le coût de la géométrie suit les pixels, plus la taille de la source ;
    les triangles minuscules passent par le calcul là où il gagne ; sur les cartes à tuiles, les grands
    gardent l'élimination des surfaces cachées ; une vue immobile ne coûte rien. Mesuré par
    `bench-cmp-massive` ; tout chiffre ci-dessus est un ordre de grandeur jusqu'à lui. **Mémoire résidente,
    disque, temps de construction, arrivée du détail** : des planchers de `bench-cmp-massive`. **C-11** :
    normales et coordonnées de 16 bits, tangentes gardées, marge, jamais un trou, précision au millimètre ;
    l'image **strictement plus fidèle** à la référence unique est un plancher de `bench-cmp-massive` ; C-11
    au sens de `docs/regles/05` reste « non mesuré » en P3 (DEC-074).

17. **Alternatives rejetées.**

    | Alternative | Pourquoi non |
    |-------------|--------------|
    | Avancer tout P10 | rien d'autre n'est nécessaire aux planchers de CMP-2 ; des mois de plus |
    | Garder le détail objet par objet seulement | perd sur « énorme maillage » ; refusé par DEC-319 |
    | Tout garder résident | 2,5 à 5 fois sa mémoire résidente |
    | Écrire les demandes pendant le parcours, avant l'occlusion | la mémoire suivrait les couches cachées : de 0,4 à 2,7 Gio (point 4.7) |
    | Un budget fixe tiré de l'écran de la machine de mesure | DEC-148 : la mémoire doit suivre l'écran lu |
    | Un format de fichier propre, sans compression | engagerait P4 contre T-IO-6 et resterait 1,6 fois son disque |
    | Le format en mémoire tel quel sur disque, sous une couche générale | des champs qui ne tombent pas sur l'octet desservent la couche ; d'où des flux alignés et rangés par sorte |
    | Prendre les codecs de meshoptimizer ou le kit DGF comme dépendance | DEC-146 ; ils restent les étalons, leurs idées sont prises dans notre codage |
    | Tenir la mémoire par un format à 10 bits | moins fidèle que le format validé ; « la beauté prime » ; option mesurée |
    | Un seul chemin de lecture (la file de Metal) | précision du mainteneur : tous les OS ; chaque plateforme a le sien, et le repli |
    | Une résidence par niveau entier | la vue n'en voit qu'une part |
    | Un arbre de quatre enfants par niveau, puis un arbre d'arbres | sa forme, et celle que Trillion3D tient de lui (classe 1) ; plus de tours |
    | Un seul arbre sur tous les niveaux | l'élagage par l'erreur ne coupe presque plus |
    | Fils persistants sans borne d'attente | sans garantie de progression, un groupe peut attendre sans fin un autre ; l'attente bornée et le relais à la forme par tours les rendent sûrs partout (Sorensen et al. 2016) |
    | Des blocs fixes de 64 Kio mêlant plusieurs groupes (T-IO-6 à la lettre) | la résidence retombe au grain du bloc, ou les lectures se multiplient par 4 à 5 ; un bloc par groupe, l'écart dit au §13.1 |
    | zstd par sa bibliothèque C | « Tout en Rust » ; `ruzstd` décode en Rust ; à défaut d'un codeur assez serré, LZ4 ou rien |
    | « Racines seules » pour toute l'instance au premier débordement | toute l'image grossière pendant une image ; le repli par région, et des capacités dimensionnées à l'enregistrement |
    | Écrêter les files qui débordent (la forme de `vk_lod_clusters`) | une surface en double ou perdue |
    | Lire la décision dans la couche en cours d'écriture | dépendrait de l'ordre des passes |
    | Le circuit qui écrit la visibilité par atomique dans le fragment | coupe l'élimination des surfaces cachées des cartes à tuiles |
    | Le plan B en une passe, ou sans remise à 0 | une course, ou une charge laissée à la profondeur d'une autre |
    | Les shaders de maillage pour les triangles minuscules | le circuit et le tampon de la tuile restent le goulot |
    | Une crate `t3dd_virtual_geometry` dès maintenant | son design n'existe pas |
    | Mettre la hiérarchie avant `rendu-L1` | au moins sept lots de plus avant la première image |

18. **Notions tirées de Trillion3D, export web, dans l'éditeur.**
    - **Trillion3D** : **retenu**, classe 3 : le plus grand axe (D-5), l'erreur monotone et les parties
      minces (D-3, D-4), la résidence fermée (D-11, ici par groupe), les listes à marge (D-13), le codec de
      pages à références entre paquets (ici dans un groupe), le lot d'installation (D-10, ici sous un budget
      de temps). **Plus tard** : le bord de coupe verrouillé (D-1) pour les tuiles de P6c et les pièces de
      P4. **Non repris**, classe 1 : la forme de sa hiérarchie, son arbre à quatre enfants, le seuil de 32
      pixels, son simplificateur, la pression du réservoir, les noms et défauts de ses précisions.
      **Indices**, classe 2 : ses groupes de 8 à 32 paquets, son seuil d'un pixel, son éviction par dernier
      usage.
    - **Export web** : hiérarchie, format, résidence, coupe et codage de disque **gardés** (calcul WebGPU,
      décodage par le processeur) ; dessin logiciel **réduit** au plan B ou au circuit seul.
    - **Dans l'éditeur** : le menu de diagnostic gagne « paquets de la coupe », « groupes de paquets »,
      « niveau de la coupe », « résidence », « voie de tramage » ; le panneau « Rendu » gagne les compteurs,
      la mémoire résidente et sa règle, le chemin de lecture, et, pour un maillage, sa hiérarchie, sa
      mémoire, son disque et le bouton « reconstruire » ; lot `editeur-rendu-diagnostic` ; rien que des
      commandes du point 15.

19. **Ce qui n'a pas pu être vérifié, et les questions.**
    - **Non vérifié** : le débit du circuit pour des triangles d'un pixel (aucun chiffre public) ; la règle
      de couverture des bords sous Metal ; que Slang compile un maximum atomique de 64 bits vers Metal
      (vérifié par `bench-prep-tramage-micro`) ; les mesures du moteur étudié sur CMP-2 (mémoire résidente,
      disque, construction, arrivée du détail : au mainteneur, au lot `bench-cmp-massive`) ; le coût de
      lecture du format sur la carte ; la taille réelle des bandes de l'ordonnanceur glouton et de notre
      codage de disque ; la licence exacte du kit DGF et de FLIP (outils du banc) ; le flux de Bevy (non
      décrit dans ce qui a été lu) ; Surace et al. 2023 (non relu) ; le débit du noyau GDeflate porté en
      Slang, et sur quelles cartes `VK_EXT_memory_decompression` existe.
    - **Brevets** : `etude-brevets-rendu.md` ne relève rien sur ces sujets ; ce n'est pas une preuve
      d'absence : la recherche de brevets est une condition des lots sur la carte.
    - **Pour le lecteur de specs** (f-12) : `geometrie-virtualisee.md` §2 dit « erreur géométrique » quand
      §4.1 point 4 dit l'erreur pondérée par les attributs ; à corriger.
    - **`docs/plan/ETAT.md`** : remis comme sur `develop` (f-h) ; l'agent qui conduit écrit l'état.
    - **Le codeur de `ruzstd`** : ses niveaux et son taux sont à vérifier au lot ; le chiffre de décodage
      de `lz4_flex` et `ruzstd` sur nos blocs n'est pas publié : mesuré par `bench/geometrie-compacte`.
    - **La part retirée par les écarts** sur des sommets déjà quantifiés (30 à 40 % supposés) n'a aucune
      source : c'est elle qui fait du disque un « strictement moins » ou une égalité.
    - **Questions, tranchées par l'agent qui conduit le 2026-12-14 (DEC-090)** : (1) la mémoire de CMP-2 :
      sans objet, la résidence et le codage de disque sont avancés ; (2) le maillage de la scène : une
      recette à graine fixe qui imite une numérisation, exportée en glTF ; (3) une recherche de brevets
      avant le code des lots sur la carte ; (4) `render_dense` pris par défaut ; (5) la part du chargement
      par pages, le format en 16 bits, la référence unique d'image (seconde conformité) ; (6) les
      demandes après l'occlusion, les listes de rejet par défaut, la compression sur disque avancée, la
      liste honnête du point 11 bis, le budget par pixel, le repère tangent compact, les fils persistants
      écrits et bloqués (troisième conformité) ; (7) un bloc par groupe, de taille variable ; des dépendances de compression en Rust pur, `lz4_flex` et `ruzstd` ; les fils persistants permis partout par l'attente bornée ; le disque visé strictement sous le sien, écrit « à égalité visée, à mesurer » tant qu'aucun banc ne le montre (quatrième conformité) ; (8) la réserve sans miroir, sous-allouée par l'allocateur de `gpu.md` (cinquième et sixième conformités) ; **le défaut `grow` de `render.dense.resident_overflow`** : garder l'image plutôt que le budget quand la réserve déborde, la réserve grandissant par pages jusqu'au budget de `gpu.md` ; c'est un choix entre la mémoire et l'image, qui revient au mainteneur s'il le veut autrement (septième conformité).

20. **Les lignes du design à porter à la validation** (⊕ ligne neuve, ✎ ligne changée).
    - **Résumé pour le mainteneur**, dernier paragraphe : « la perte prévue sur la scène « énorme maillage »
      de CMP-2 avant P10 (question 8, écart à DEC-069) » se lit « la question 8 tranchée (b) par le
      mainteneur (DEC-319) : la géométrie dense avancée, amendement 3 ».
    - **§1, non-objectifs** ✎ : « La géométrie virtualisée (hiérarchie continue de paquets, tramage logiciel,
      pages) | P10 » se lit « Le transcodage des pages par la carte comme chemin par défaut, les ressources
      éparses, les ombres virtuelles, les rayons sur la coupe, les cas difficiles | P10 ; la hiérarchie à
      l'image, son format, sa résidence, son disque compressé et le tramage logiciel sont avancés
      (amendement 3, `render_dense`) ».
    - **§3.2** ⊕ : la ligne `render_dense`.
    - **§3.7** ✎ : « La hiérarchie de paquets, construite hors ligne … **rien ne s'en sert à l'image en P3** »
      se lit « La hiérarchie de paquets (lot `geometrie-hierarchie`), servie à l'image par `render_dense`,
      dans le format de l'amendement 3 » ; « groupe, page (réservés à P10 ; zéro en P3) » se lit « groupe (0
      hors hiérarchie ; le groupe dont le paquet est un enfant, `NO_GROUP` pour une racine), page (réservé à
      P10) » ; « borne de déplacement (demi-flottant, …) et réserve » se lit « borne de déplacement, les
      trois largeurs de position du format de l'amendement 3 (bits 16 à 30) et un bit de réserve ».
    - **§3.10**, « Le piège pour P10 » ✎ : se lit « la phase 1 garde des bits par paquet et par groupe ; la
      pyramide d'avant ne sert qu'aux listes de rejet (amendement 3, point 4.5) ».
    - **§3.12**, « Grain » ✎ : « l'instance pour un maillage sans hiérarchie ; le groupe de paquets pour un
      maillage à hiérarchie (amendement 3) ».
    - **§3.21**, ligne « Géométrie virtualisée (P10) » ✎ : « … ; la hiérarchie, son format, sa résidence, son
      disque compressé, la coupe et le tramage logiciel avancés par l'amendement 3 ».
    - **§3.22** ⊕ : les lignes du point 14.
    - **§4** ✎ : l'esquisse du point 4.1 remplace la ligne `build_cluster_hierarchy` (renommée
      `build_meshlet_hierarchy`, son résultat `MeshletHierarchy` ; « offline only, unused at the image in
      P3 » disparaît).
    - **§6** ⊕ : les lignes du point 9.
    - **§8** ⊕ : « T-RND-6 géométrie virtualisée | SHOULD (P10) | oui, avancée pour sa part (DEC-319) |
      amendement 3 | à mesurer ici (`bench/rendu-dense`, `bench-cmp-massive`) » ; T-IO-6 et T-IO-9 :
      « appliquées pour la géométrie dense dès P3 (amendement 3, point 4.8) » ; la ligne de Karis 2021 ✎ :
      « avancé (amendement 3) » ; **état de l'art** ⊕ : les lignes du point 11.
    - **§9** ⊕ ✎ : les lignes des points 8 et 15 ; la table des constantes gagne `NO_GROUP`.
    - **§12** ⊕ : le point 12 ; ✎ l'essai `cluster_hierarchy_matches_its_reference` devient
      `meshlet_hierarchy_matches_its_reference` (f-5).
    - **§13.1** ✎ : la ligne « Écart à DEC-069 sur CMP-2 » se lit « fermé par DEC-319 et l'amendement 3 ;
      tenu ou manqué selon les planchers de `bench-cmp-massive` » ; ⊕ « le conteneur de la géométrie dense
      range un bloc de taille variable par groupe, et non des blocs fixes de 64 Kio (T-IO-6) : pour une
      résidence fine (amendement 3, point 4.8) » ; ⊕ « sous Apple, une variante de plateforme du conteneur
      dans le format de la file d'entrées-sorties de Metal, et deux choix de couche hors de la liste de
      T-IO-6 » ; ⊕ « deux dépendances hors de la stack, `lz4_flex` et `ruzstd`, en Rust pur, MIT, sans
      dépendance tirée, codecs que T-IO-6 nomme déjà ».
    - **Texte de la décision à inscrire dans `decisions.md`** (M-6 ; l'agent qui conduit l'inscrit à la
      validation) : « T-IO-6, géométrie dense (`renderer.md` amendement 3) : le conteneur range **un bloc
      de taille variable par groupe de paquets**, et non des blocs fixes de 64 Kio, pour une résidence au
      grain du groupe (16 à 18 Kio) ; un bloc de plus de 64 Kio n'est coupé que pour la couche générale.
      Sous Apple, une **variante de plateforme** du conteneur est écrite dans le format de la file
      d'entrées-sorties de Metal (morceaux de `render.dense.metal_chunk_kib`, méthodes `lz4` et
      `lzBitmap`, hors de la liste de T-IO-6). Le sommaire et les blocs de géométrie restent les mêmes
      partout. »
    - **§13.2** ✎ : la ligne CMP-2 se lit « ce qui le lève : l'amendement 3 ; restent à mesurer le coût de
      lecture du format, la vitesse d'arrivée du détail et le débit de chaque chemin de lecture ».
    - **§13.4**, question 8 ✎ : « **Le mainteneur a pris (b) le 2026-12-14 (DEC-319)** : amendement 3 ».
    - **§13.6** ⊕ : les demandes (a), (b) et (c) à `gpu.md` et l'amendement de `core.md` (point 14).
    - **§10** ⊕ : `lz4_flex` 0.14.2 (MIT ; options `std`, `safe-encode`, `safe-decode`, `checked-decode`, sans les options par défaut) et `ruzstd` 0.9.1 (MIT ; option `std`, sans les options par défaut), dépendances de `t3dd_renderer`, aucune dépendance tirée (lues le 2026-12-14).
    - **§14** ⊕ ✎ : les lignes du point 10 et du point 10 bis ; **§14.1**, « Après l'image » ✎ (phrase que
      l'amendement 4 ne touche pas) : « `bench-rendu` et `bench-cmp` pour la comparaison chiffrée » se lit
      « `bench-rendu`, `bench-cmp` (CMP-1) et, après `rendu-hierarchie`, `rendu-flux-geometrie`,
      `rendu-tramage-micro` et `geometrie-compacte`, `bench-cmp-massive` (CMP-2) » ; aucune autre ligne du
      §14.1.

### Amendement 4 (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`)** ; écrit par l'architecte, branche `design/amendements-shaders`, partie de `develop` à `41401e338`, **repris deux fois le même jour**, après la première lecture de conformité (M16, M17) puis après la seconde (M6) ; demandé par `shaders-et-pipelines.md` §13.6, ligne `renderer.md` « mettre à jour son §14.1 », et par le bloc « Validation » de ce design (validé par délégation le 2026-12-14, DEC-318) ; **numéro** : 4, vérifié le 2026-12-14 sur `develop` (2 le plus haut), sur toutes les branches locales et distantes et dans les arbres de `git worktree list` : **l'amendement 3** est écrit par un autre architecte sur la branche `design/geometrie-massive` (DEC-319) ; **celui-ci ne le touche pas** : il ne change que les lignes des shaders, de la porte des shaders et de leurs prérequis dans le §14.1, et laisse à l'amendement 3 ce qu'il change pour la géométrie massive ; si les deux changent la même ligne de la table, celle de l'amendement 3 garde ses colonnes « Ce qu'il apporte » et la place des lots de géométrie, celle-ci la colonne « Attend » des lots des shaders ; **aucune promesse retirée (DEC-264)** ; aucun réglage, code, commande ni dépendance neufs ; aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

1. **Ce qui a changé depuis l'écriture du §14.1.** (a) **`shaders-et-pipelines.md` est VALIDÉ** le 2026-12-14, par délégation du mainteneur à l'agent qui conduit (DEC-318) : la porte des shaders ne reste plus au mainteneur. Restent à lui, hors du chemin de Metal, ses questions 1 (C-3 dans un monde ouvert), 5 (shaders en Rust) et 7 (DXC). (b) **La question 10 de ce design est tranchée** (DEC-318) : les lots du chemin se fusionnent dès leur relecture complète, leur conformité et leur contrôle complet, **avant la porte de P1**, qui reste au mainteneur. (c) **Plus aucun lot du chemin n'attend le mainteneur**, sauf la part DXIL de `shader-build-L1` (question 7), hors du chemin de Metal. Les phrases du §14.1 « La porte », les listes « attend le mainteneur, porte de P1 seule » et « attend le mainteneur, les deux portes », et la colonne « Sans le mainteneur ? » se lisent donc : **oui**, pour chaque lot du chemin, une fois ses prérequis fusionnés.
2. **La ligne « Ordre 0 », table des prérequis, se lit ainsi.** « `shaders-et-pipelines.md` » : **VALIDÉ** (DEC-318). « Ses six demandes » deviennent **ses demandes, telles que son §13.6 les nomme** : à `gpu.md`, **G-S2, G-S3, G-S8 (a) et G-S9** (avant `gpu-L6`), G-S1, G-S5, G-S6 et G-S7 (hors du chemin), **G-S4 seulement sous la lecture (a) de sa question 1** ; à `core.md`, **les points (1) à (3)** (la fenêtre de chargement de la façade et son dépôt, `ToolRuns`, `programs_on_path`) ; à `workspace.md`, **l'amendement de précision** (la clé pour lancer l'éditeur et les exemples, `dev.program.launch`) ; à `ordonnanceur.md`, la fenêtre de préparation, **prérequis d'aucun lot** ; à `render-graph.md`, **rien pour S1** (la liste que tient la forme compilée, écrite par `graphe-L1`, est reçue telle quelle), un amendement en deux points pour le lot `graphe-accord-pipelines`, hors du chemin. **État** : écrits en brouillon le 2026-12-14 sur la branche `design/amendements-shaders` (`gpu.md` amendement 67, `core.md` amendement 90, `workspace.md` amendement 53, `ordonnanceur.md` amendement 72, `render-graph.md` amendement 2, `shaders-et-pipelines.md` amendement 1, et celui-ci), à valider par l'agent qui conduit (DEC-233). **La phrase « En tout, treize amendements… »** se lit : « En tout, les sept amendements écrits pour `shaders-et-pipelines.md` (`gpu.md` 67, `core.md` 90, `workspace.md` 53, `ordonnanceur.md` 72, `render-graph.md` 2, `shaders-et-pipelines.md` 1 et celui-ci), ceux de ce design (cinq, validés ou écrits) et les deux de `render-graph.md` (F1, P1) précèdent `rendu-L1` » (repris M17).
3. **Les lignes des shaders, dans la table « Les lots, dans l'ordre », se lisent ainsi** (les autres lignes ne changent pas par cet amendement) :

| Ordre | Lot | Design | Ce qu'il apporte à l'image | Attend | Sans le mainteneur ? |
|:---:|-----|--------|----------------------------|--------|:---:|
| 1 | `bench-prep-shaders-metal` | `shaders-et-pipelines.md` (B-GPU-8) | le choix mesuré de la chaîne vers Metal, parmi les chaînes admises | un agent de mesures ; la chaîne (4), par DXC, attend la question 7 | oui, tout de suite |
| 1 | `graphe-L1` | `render-graph.md` (VALIDÉ) | les passes déclarées, la liste des pipelines de chaque forme | lancé ; **fusion permise** (DEC-318) | oui |
| 1 | `core-travail-de-fond` | `core.md` (amendement 86) | le travail de fond d'un module (lecture des paquets de shaders, tables refaites) ; le champ `indivisible` d'un travail | l'amendement 86 validé | oui |
| 1 | `core-lancements-ponctuels` | `core.md` (amendement 90, partie B) | les compilateurs lancés sans attente, arbres arrêtés ; une seule recherche d'un programme dans le chemin | l'amendement 90 validé | oui |
| 1 | `core-porte-de-chargement` | `core.md` (amendement 90, partie A) | la fenêtre de chargement de la façade et son dépôt | l'amendement 90 validé ; la fusion de `core-travail-de-fond`, `frame-canaux-modules`, `commandes-L6` et `doublons-43-charge-evenements` | oui |
| 2 | `gpu-L6` | `gpu.md` | les types d'un pipeline, sa création en fond, le sceau vérifié par le moteur de référence | `gpu-L3` (fusionné) ; **G-S2, G-S3, G-S8 (a) et G-S9 validés** (`gpu.md` amendement 67) ; **`core-travail-de-fond`** (chaque création est un travail indivisible, amendement 67 ligne 7) ; **`metal-pont-dessin`** (il touche `src/lib.rs` et emploie `gpu.push_data_bytes`, amendement 65) | oui |
| 3 | `shader-L1` | `shaders-et-pipelines.md` | les pipelines demandés au chargement, jamais pendant le jeu | `gpu-L6`, `core-travail-de-fond` ; il **n'attend plus** l'amendement d'`ordonnanceur.md` | oui |
| 3 | `metal-dessin` | `gpu.md` (G-R2) | les dessins et lancements encodés sous Metal | `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, `gpu-L5`, `gpu-L7` | oui |
| 4 | `shader-build-L1` | `shaders-et-pipelines.md` | les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine | `shader-L1` ; `bench-prep-shaders-metal` publié ; `core-lancements-ponctuels` ; l'amendement de précision de `workspace.md` (amendement 53) ; il **n'attend plus** d'amendement de `workspace.md` sur les essais sans carte (ils vont sous le garde `sealed-draw`) ; la part DXIL attend la question 7 | oui pour Metal et Vulkan |
| 4 | `noyaux-L1` | `gpu.md` | somme préfixe, tri, encodage des arguments (pour `rendu-L2`, pas pour la première image) | `gpu-L6` ; `shader-L1` | oui |
| 5 | `porte-chargement-modules` | `core.md` (amendement 90, point 5) ; `render-graph.md` (amendement 2) | la liste de chaque forme remise à `shader`, la porte attendue avant `mark_loading_done` | `core-porte-de-chargement`, `gpu-L6`, `graphe-L1`, `graphe-compilation-de-fond`, `shader-L1` | oui |
| 5 | `present-passe-finale` | `presentation.md` (P-R3) | la passe finale jouée dans l'image et copiée, en SDR | `shader-build-L1`, `graphe-sortie` | oui |
| 6 | **`rendu-L1`** | ce design | **la première image 3D** | tout ce qui précède, **sauf `noyaux-L1`** ; **avec `porte-chargement-modules`** | oui (par ses dépendances) |
| après | `graphe-accord-pipelines` | `render-graph.md` (§13.6 de `shaders-et-pipelines.md`) | le refus nommé d'un écart de cibles, les replis déclarés d'eux-mêmes | `graphe-L1`, `gpu-L6` | oui ; **hors du chemin** : la première image a un inventaire complet et n'emploie pas le repli |
| hors du chemin | `outils-lancer-avec-la-cle` | `workspace.md` (amendement 53) | l'éditeur et les exemples lancés en développement avec la clé de la machine, par `dev.program.launch` | `core-lancements-ponctuels`, `commandes-L6`, `shader-build-L1` | oui |
| hors du chemin | `metal-concurrence-porte`, `taches-pret-de-preparation` ; `metal-pipelines-asynchrones` (la forme asynchrone, mesurée contre le travail indivisible par B-GPU-7, la plus rapide gardée) | `gpu.md` (amendement 67 ligne 6), `ordonnanceur.md` (amendement 72) | la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour préparer à l'écran de chargement (fils de préparation) | leurs lignes (`taches-pret-de-preparation` après `core-porte-de-chargement`, `shader-L1` et `gpu-L6`) ; prérequis d'aucun lot du chemin | oui |

4. **Ce que cela change à la date de la première image.** Deux lots courts s'ajoutent au chemin, `core-porte-de-chargement` (parallèle, à l'ordre 1) et `porte-chargement-modules` (court, après `shader-L1`) : sans eux, personne n'appelle `mark_loading_done` et la porte des pipelines ne retient pas le chargement (`core.md` amendement 90, point 1). `gpu-L6` attend en plus `core-travail-de-fond`, déjà un prérequis de `shader-L1`, à l'ordre 1 et dont l'amendement est validé. Aucun lot n'attend plus le mainteneur.
5. **Défauts, C-10 et C-11.** Un ordre de lots : sans objet pour D1 à D16 et pour C-10 et C-11 ; les lots nommés portent leurs défauts dans leurs designs.
6. **État de l'art (DEC-313) : sans objet**, vérifié le 2026-12-14 : un ordre de lots n'a pas de méthode propre ; les méthodes des lots nommés sont sourcées dans leurs amendements (`gpu.md` 67, `core.md` 90, `workspace.md` 53, `ordonnanceur.md` 72).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-14
- Décision et remarques : validé par délégation du mainteneur (DEC-317, questionnaire du 2026-12-13 au soir : « Oui, valide-le toi-même »), après trois relectures de conformité et la relecture par l'agent qui conduit des retouches de la troisième (`9c2d06d1b`). Les choix 1 à 7, 9 et 11 du §13.4 sont tranchés par la recommandation (DEC-090) ; **restent au mainteneur** : la question 10 (le chemin de la première image avant la porte de P1, recommandé : oui, comme DEC-258), la question 12 (la tonalité par défaut, P-R3), et la question 8 à revoir (perte prévue sur CMP-2 avant P10, écart à DEC-069). Le code des lots de ce design attend leurs dépendances, dont `shaders-et-pipelines.md`, que DEC-317 ne délègue pas. Lignes écrites par l'agent qui conduit, comme pour `render-graph.md` (DEC-314).
