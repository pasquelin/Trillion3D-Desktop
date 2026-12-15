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


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md) | 413 | 3. Architecture … 3.7 Les maillages : format de paquet, formes de base, enregistrement (t3dd_geometry, T-RND-2) |
| [03-01-p2-3-8-les-vues-une-table-commune-des-p.md](renderer/03-01-p2-3-8-les-vues-une-table-commune-des-p.md) | 275 | 3.8 Les vues : une table commune, des projections, des sortes (Q-10, T-PV-1, T-FILM-12, T-XR-3) … 3.12 Niveaux de détail (EX-11, Q-7, SCN-F10) |
| [03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md) | 423 | 3.13 Les groupes de tramage et les dessins indirects (D7, EX-7, EX-9, Q-3, Q-8, SCN-F3, T-GPU-11) … 3.21 Réserves pour la suite (DEC-065 : ce que P3 prépare) |
| [03-02-p2-3-22-table-des-chemins-dec-142-dec-1.md](renderer/03-02-p2-3-22-table-des-chemins-dec-142-dec-1.md) | 38 | 3.22 Table des chemins (DEC-142, DEC-148) |
| [04-01-4-api-publique.md](renderer/04-01-4-api-publique.md) | 123 | 4. API publique |
| [09-01-9-surface-de-commande.md](renderer/09-01-9-surface-de-commande.md) | 185 | 9. Surface de commande … Dans l'éditeur |
| [12-01-12-plan-de-tests-et-de-mesures.md](renderer/12-01-12-plan-de-tests-et-de-mesures.md) | 121 | 12. Plan de tests et de mesures |
| [13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md) | 217 | 13. Écarts, risques, questions ouvertes … 13.7 Ce qui changerait si `shaders-et-pipelines.md` changeait |
| [14-01-p1-14-decoupage-en-lots.md](renderer/14-01-p1-14-decoupage-en-lots.md) | 104 | 14. Découpage en lots |
| [14-01-p2-14-1-le-chemin-de-la-premiere-image.md](renderer/14-01-p2-14-1-le-chemin-de-la-premiere-image.md) | 113 | 14.1 Le chemin de la première image 3D |
| [amendements/README.md](renderer/amendements/README.md) | 1453 | amendements 1-2, 3, 4 : un fichier par amendement, une ligne chacun dans cet index (8 fichiers) |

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
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.1 Vue d'ensemble
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.2 Module au choix ou socle (DEC-101)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.3 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.4 Ce que le jeu écrit : composants, canaux de publication, et ce que le rendu lit de `frame.md` (EX-2, Q-5)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.5 La scène de la carte : places, tableaux, mises à jour (EX-3, EX-4, EX-5, EX-8, Q-4, Q-11)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.6 Les mobiles : interpolation sur la carte, par vue (`frame.md` §3.9, T-RND-43)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.7 Les maillages : format de paquet, formes de base, enregistrement (`t3dd_geometry`, T-RND-2)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.8 Les vues : une table commune, des projections, des sortes (Q-10, T-PV-1, T-FILM-12, T-XR-3)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.9 L'assemblage d'une sortie : la scène une fois, puis les sections de chaque vue (EX-1 du shading, Q-10)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.10 L'élimination : blocs, instances, paquets, deux phases (T-RND-1, EX-6, EX-10, Q-1, Q-6, SCN-F1, SCN-F4, SCN-F5)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.11 La pyramide de profondeur
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.12 Niveaux de détail (EX-11, Q-7, SCN-F10)
[03-01-p1-3-architecture.md](renderer/03-01-p1-3-architecture.md)
### 3.13 Les groupes de tramage et les dessins indirects (D7, EX-7, EX-9, Q-3, Q-8, SCN-F3, T-GPU-11)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.14 Le tampon de visibilité (T-RND-3, Q-1 du shading)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.15 La vitesse universelle et les masques (T-RND-43, `etude-image-temporelle.md` R3)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.16 La lumière simple (`shade_plain`), du premier lot à toujours
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.17 Ce qui ne coûte rien quand rien ne change (D16, EX-1, C-5)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.18 Les dessins d'aide, hors de la scène, et l'interface (brief de P3)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.19 Passes d'identifiants, mode de référence, déterminisme (film, configurateurs, production virtuelle)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.20 La vue exportée : l'éditeur et l'interface (`ViewOutputId`)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.21 Réserves pour la suite (DEC-065 : ce que P3 prépare)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
### 3.22 Table des chemins (DEC-142, DEC-148)
[03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md](renderer/03-02-p1-3-13-les-groupes-de-tramage-et-les-d.md)
## 4. API publique
[04-01-4-api-publique.md](renderer/04-01-4-api-publique.md)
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
[09-01-9-surface-de-commande.md](renderer/09-01-9-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](renderer/09-01-9-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](renderer/09-01-9-surface-de-commande.md)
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
[12-01-12-plan-de-tests-et-de-mesures.md](renderer/12-01-12-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.1 Écarts au brief ou aux règles
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.2 Risques, et ce qui les lève
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.3 Ce qui n'a pas pu être vérifié
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.4 Les choix, tranchés le 2026-12-13 (recommandation en premier)
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.5 Questions pour le lecteur de specs
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.6 Ce que ce design demande aux autres designs
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.7 Ce qui changerait si `shaders-et-pipelines.md` changeait
[13-01-13-ecarts-risques-questions-ouvertes.md](renderer/13-01-13-ecarts-risques-questions-ouvertes.md)
## 14. Découpage en lots
[14-01-p1-14-decoupage-en-lots.md](renderer/14-01-p1-14-decoupage-en-lots.md)
### 14.1 Le chemin de la première image 3D
[14-01-p1-14-decoupage-en-lots.md](renderer/14-01-p1-14-decoupage-en-lots.md)
## 15. Amendements

Les amendements sont rangés un par fichier (texte intact), un amendement long en suites ; l'index dit en une ligne ce que porte chaque fichier :

| Fichier | Amendements | Lignes |
|---|---|---|
| [amendements/README.md](renderer/amendements/README.md) | 1-2, 3, 4 | 1453 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-14
- Décision et remarques : validé par délégation du mainteneur (DEC-317, questionnaire du 2026-12-13 au soir : « Oui, valide-le toi-même »), après trois relectures de conformité et la relecture par l'agent qui conduit des retouches de la troisième (`9c2d06d1b`). Les choix 1 à 7, 9 et 11 du §13.4 sont tranchés par la recommandation (DEC-090) ; **restent au mainteneur** : la question 10 (le chemin de la première image avant la porte de P1, recommandé : oui, comme DEC-258), la question 12 (la tonalité par défaut, P-R3), et la question 8 à revoir (perte prévue sur CMP-2 avant P10, écart à DEC-069). Le code des lots de ce design attend leurs dépendances, dont `shaders-et-pipelines.md`, que DEC-317 ne délègue pas. Lignes écrites par l'agent qui conduit, comme pour `render-graph.md` (DEC-314).
