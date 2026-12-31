# Rendu de la scène — 13. Écarts, risques, questions ouvertes … 13.7 Ce qui changerait si `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` changeait
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| **Le tampon de visibilité est stocké en deux plans en P3** (profondeur du matériel et charge de 32 bits), alors que T-RND-3 dit « 64 bits avec un plan B en deux écritures de 32 » : le **contrat** est de 64 bits, la forme empaquetée est écrite et mesurée, la table la prend si elle gagne (§3.14) ; Apple recommande lui-même la première passe légère d'identifiants | aucun si B3 donne raison aux deux plans ; sinon la table bascule, sans changer un lecteur | à la publication de `bench/rendu-chemins` (partie B3) |
| T-RND-4 (grappes de lumières) et T-RND-5 (agrandissement) ne sont pas appliquées ici | aucun : le brief les range dans `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` et `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` | à leurs designs |
| La découpe (alpha) attend le tableau des paramètres de matière de `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` | en P3 avant lui, une surface découpée se trame opaque, comptée | au lot `rendu-decoupe` |
| Les passes qui lisent le bloc de la caméra se réenregistrent à chaque image tant que la racine d'image de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (G1 de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`) n'est pas écrite | quelques microsecondes de processeur par vue et par image quand la caméra bouge | au lot de `010-carte-graphique/001-gpu-sommaire-et-validation.md` qui écrit G1 |
| C-S1 n'est pas visé par les deux premiers lots : il demande les blocs, l'occlusion et les niveaux | `rendu-L2` publie une ligne de base, sans prétendre au seuil | à la fusion de `rendu-blocs`, `rendu-occlusion` et `rendu-niveaux` |
| **Le premier lot ne saute pas encore les passes d'une vue immobile** (D16, EX-1) : ce design le garde court, pour l'image tôt que DEC-316 demande | une vue refait ses passes à chaque image que sa sortie demande ; une sortie au repos ne demande rien ; compté | rendu par `rendu-L2` (§3.17) |
| Le premier lot a **un seul groupe de tramage** (opaque, une face) et **une répartition des paquets par instance** | une surface « deux faces » perd sa face arrière, comptée ; une instance de beaucoup de paquets s'élimine moins vite (§3.10) | rendu par `rendu-L2` (§3.10, §3.13) |
| Le premier lot n'élimine les paquets que par le tronc et la distance (ni cône de faces arrière, ni taille) | plus de triangles tramés, image identique | rendu par `rendu-L2` (§3.10) |
| Avant `rendu-niveaux`, la liste visible suit la règle du §3.14 : capacité au total des paquets de la scène, bornée par `B` ; **au-delà de `B`, un débordement fait un trou**, compté et dit | mémoire : 8 octets par paquet de la scène, au plus 256 Mio ; un trou possible sur une scène de plus de 3,4 × 10⁷ paquets en vue (des instances d'un même maillage y suffisent) | à `rendu-niveaux` (réserve grossière, §3.10) |
| **Écart à DEC-069 sur CMP-2 « un énorme maillage »** (question 8, tranchée (b) par le mainteneur, DEC-319) : sans hiérarchie continue de paquets avant P10, ce design prévoit de **manquer** le budget de C-10 sur cette scène (§13.2), que DEC-069 pose comme minimum | un plancher de C-10 manqué sur une scène, publié « manqué » avec sa cause ; la scène « beaucoup d'instances de maillages moyens » reste visée | fermé par DEC-319 et la géométrie dense ; tenu ou manqué selon les planchers de `bench-scene-massive` |
| La lumière simple n'est ni physique ni complète | une image « vraie » par la géométrie, pas par la lumière ; aucune capture ne s'en sert pour C-11 | au premier lot de `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, qui prend la section ; la lumière simple reste pour un projet sans le module de lumière et en vue de diagnostic (§3.16) |
| La borne de 128 triangles par paquet exclut la taille que conseille AMD (256) | un choix déclaré, comme les hiérarchies publiées ; mesuré de 64 à 128 | à la publication de `bench/rendu-chemins` |
| Le conteneur de la géométrie dense range un bloc de taille variable par groupe, et non des blocs fixes de 64 Kio (T-IO-6) (géométrie dense, point 4.8) | aucun : une résidence fine, au grain du groupe ; un bloc de plus de 64 Kio n'est coupé que pour la couche générale | à l'inscription de la décision dans l'ancien registre des décisions (archive) |
| Sous Apple, une variante de plateforme du conteneur dans le format de la file d'entrées-sorties de Metal, et deux choix de couche hors de la liste de T-IO-6 (géométrie dense, point 4.8) | un second format sur disque pour une plateforme | à l'inscription de la décision dans l'ancien registre des décisions (archive) |
| Deux dépendances hors de la stack, `lz4_flex` et `ruzstd`, en Rust pur, MIT, sans dépendance tirée, codecs que T-IO-6 nomme déjà (géométrie dense) | deux crates de plus dans `t3dd_renderer` | quand `t3dd_io` existera, les codecs y passent |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| **CMP-2 sans géométrie virtualisée avant P10.** **Ordre de grandeur, calculé** (pas une mesure) : à 4 112 × 2 658 pixels (1,09 × 10⁷ ; pris pour exemple, l'écran de la machine de mesure du moment, jamais une référence, DEC-148), un niveau de détail **par instance** à un pixel d'erreur donne au mieux de l'ordre d'un triangle par pixel couvert, et jusqu'à deux (des niveaux discrets séparés d'un facteur deux), plus ce que l'occlusion laisse ; une scène de **beaucoup d'instances de maillages moyens** (10⁵ instances de 10⁴ triangles, 10⁹ en tout) se ramène donc à de l'ordre de 1 à 3 × 10⁷ triangles tramés ; une scène d'**un énorme maillage** vu de l'intérieur (10⁸ triangles d'un seul tenant) garde son niveau le plus fin pour tout ce qui est près, soit, après le tronc (de l'ordre du quart) et l'occlusion, encore de l'ordre de 10⁷ à 2,5 × 10⁷ triangles, presque tous de la taille du pixel. Si la carte trame de l'ordre de 2 × 10⁹ triangles par seconde (**ordre de grandeur supposé**, qu'Apple ne publie pas), cela fait de 5 à 15 ms pour la première scène et de 5 à 12 ms pour la seconde, où un tramage logiciel des micro-triangles serait plus rapide que le matériel (écart à mesurer par `bench/prep-tramage-micro`) | ce qui le lève : la géométrie dense (hiérarchie, format, résidence lue du disque, coupe, tramage logiciel) ; restent à mesurer le coût de lecture du format, la vitesse d'arrivée du détail et le débit de chaque chemin de lecture |
| **Le piège de la phase 1 en P10** : les bits de l'image d'avant ne suivent plus quand le niveau se choisit par paquet dans une hiérarchie | écrit au §3.10 ; `021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` choisira entre le test contre la pyramide d'hier et des bits par nœud ; l'état de vue en historiques du graphe ne l'empêche pas |
| La coupure entre les deux phases coûte sur une carte à tuiles (plus de 0,5 ms sur un GPU de casque, Vulkanised 2026) | la table `occlusion_shape` par carte, remplie par `bench/rendu-occlusion` ; repli `single` |
| Le chemin `instances` fait tourner le shader de sommets trois fois par triangle, sans réemploi | les chemins `indices` (cache de sommets du matériel) et `mesh` mesurés ; la table prend le gagnant |
| Le rendu partiel d'Apple (tampon des sommets de la tuile plein) sur les grandes scènes | compteur relevé par `bench/rendu-chemins` et `bench/scene-geometrie-massive` ; le chemin `instances` écrit peu par sommet |
| La réserve des mobiles déborde dans une rafale (une explosion de 10⁵ objets) | l'instance prend le dernier état (pas d'interpolation le temps d'une image), comptée ; la réserve grandit au point de service ; `bench/rendu-mobiles` donne la règle de capacité |
| **Le chemin de la première image 3D est long** (quatorze lots d'autres designs avant `rendu-L1`, et treize amendements à écrire ; trois lots longs : `graphe-L1`, `shader-L1`, `shader-build-L1`, §14.1) ; trois seulement partent sans le mainteneur ; six attendent la porte de P1 (question 10) et cinq les deux portes, celle de P1 et celle de `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (plus `noyaux-L1`, pour `rendu-L2`) | la question 10 au mainteneur (le chemin avant la porte de P1, recommandé : oui) et la décision 11 (le dessin sous Metal sorti en deux lots courts) ; ce qui peut partir sans le mainteneur part (§14.1) ; le banc `bench/prep-shaders-metal` se lance tout de suite ; le conducteur tient l'ordre du §14.1 dans le plan |
| Une vue éteinte alors qu'une entrée de l'ensemble de verrou arrive entre le plan et la soumission | l'image part avec la vue gardée, une image est aussitôt redemandée : une image de retard, comptée (`render.view_latched_after_off`) ; le fait « aucune entrée de l'ensemble de verrou » de `present` (P-R2) rend le cas rare |
| L'historique de tampon et la règle « une couche n'avance pas quand ses écrivains sont sautés » manquent à `graphe-L1` | demande R-R1 ; d'ici là, le graphe avance encore les historiques à chaque image. La vue immobile est éteinte quand même (`rendu-L2`) : aucune passe ne lit encore un historique. Le premier lot qui en lit un (`rendu-occlusion`) attend R-R1 |
| Le rangement des blocs, fait en retard, laisse des blocs gonflés après de grands mouvements d'objets « immobiles » | l'élimination reste juste (recalage dans l'image) ; `render.cull.still_after_steps` et l'indication de mouvement (`Still`, `Moving`) ; les blocs gonflés sont comptés |
| Les bits de paquets coûtent trop de mémoire sur une petite carte | le budget les borne ; une instance sans bits retombe sur le bit d'instance (plus de travail, jamais une erreur) |
| Le tri par comptage et les sommes préfixes dépendent des noyaux communs (`noyaux-L1`) | `rendu-L2` en dépend explicitement (le premier lot s'en passe : un groupe, un compteur atomique, §3.13) ; essais des noyaux comparés au processeur |
| Un interrupteur mal écrit éteint une vue qui a changé | les interrupteurs ne lisent que des faits du processeur listés au §3.17 ; `render_graph.kept.enabled = false` et `render.view.always_on` (diagnostic) pour lever le doute ; chaque passe a son essai avec et sans extinction, images comparées |
| La passe finale de `present` n'a pas de contenu avant P3c : une image linéaire saturerait à l'écran (G1 de la conformité du 2026-12-13) | P-R3 : la passe finale reçoit un premier contenu définitif (tonalité neutre, gamut, fonction de transfert), au lot `present-passe-finale`, dépendance du premier lot (§3.20) ; aucune conversion provisoire dans le renderer |

### 13.3 Ce qui n'a pas pu être vérifié

- **2024 à 2026** : peu de publications complètes sur le rendu piloté par la carte. **Les
  diapositives de Hable (SIGGRAPH 2024, taux d'ombrage avec un tampon de visibilité)** : résumé seulement ;
  le billet de Microsoft d'avril 2026 sur le taux d'ombrage en calcul a été lu.
- **Le chiffre de plus de 0,5 ms** (Vulkanised 2026) vaut pour un GPU de casque, pas pour Apple ; la
  règle de l'élimination par triangle vient d'Adreno.
- **Le débit de tramage du M2 Max** et le coût de l'atomique de 64 bits sur Apple8 : aucun chiffre
  public ; l'ordre de grandeur de CMP-2 (§13.2) le suppose, `bench/prep-tramage-micro` le mesure.
- **Le tampon de visibilité contre le forward sur Apple** : aucune source relue par des pairs ;
  un indice seulement, à mesurer par B2.
- **La performance des shaders de maillage sur M2 à M5** : aucun chiffre public ; mesurée par
  `bench/rendu-chemins`.
- **L'absence d'état dynamique du sens des faces sous Direct3D 12** et **l'absence de dessin indirect
  à compte écrit par la carte sous WebGPU** : non relues à la date du design ; le design n'en dépend pas.
- **Les formes d'API** que demandent F-R3 (le consommateur des emplacements) et R-R1 (l'historique de
  tampon, l'interrupteur d'auteur) : décrites par leur besoin, à confirmer par les designs qui les
  portent.

### 13.4 Les choix, tranchés le 2026-12-13 (recommandation en premier)

Le mainteneur, absent la nuit du 2026-12-13 au 14, a délégué la validation de ce design à l'agent qui
conduit (DEC-317). **L'agent qui conduit a tranché chaque question par la recommandation (a)**
(DEC-090) ; ces choix sont consignés ici et dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, et le mainteneur peut les
reprendre à son retour. **La question 10 reste posée au mainteneur** : elle porte sur une porte, que
seul le mainteneur franchit. **La question 12** (la tonalité par défaut, P-R3) lui est posée dans le
même questionnaire. La question 8 (la scène « énorme maillage » de CMP-2) est tranchée (b) par le mainteneur (DEC-319) : la géométrie dense.

1. **Comment tester les objets cachés.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : en deux temps dans la même image — ce
   qui était visible d'abord, puis tout le reste contre la profondeur fraîche ; aucun retard, aucune
   apparition tardive, aucune heuristique, juste même quand la caméra saute ; à revoir en P10 avec la
   hiérarchie (le piège est écrit) ; (b) contre la profondeur de l'image d'avant, recalée sur la
   caméra (elle a des problèmes de précision connus).
2. **Comment la première image 3D entre dans l'éditeur** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (DEC-316 demande qu'un premier lot donne
   tôt une image ; ce design le fait court). (a) **Recommandé** : en deux temps. D'abord **par le calibreur** dès la fin de `rendu-L1` :
   une ligne « Première scène du rendu » dans sa liste lance l'exemple `p3-premiere-scene` comme il lance
   l'image d'essai (un programme enfant, dans sa fenêtre ou en volet, piloté par le lien) ; aucun code
   de rendu dans l'éditeur, rien de jetable. Puis **dans la vue 3D même**, au pas 10 d'`009-editeur/009-editeur-sommaire-et-validation.md`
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
   enregistrement sert au rendu, aux lumières et aux autres (amendement F-R1 de `002-boucle-d-image/001-frame-sommaire-et-validation.md`, une
   phrase) ; (b) la simulation écrit le numéro du rendu dans l'enregistrement.
7. **Comment les modules de rendu partagent une vue.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : le renderer construit une
   contribution par sortie, avec la scène une fois et les sections de chaque vue, où les autres modules
   ajoutent leurs passes, sans amender le graphe de rendu ; (b) chaque module dépose sa propre
   contribution et le graphe apprend à nommer les ressources d'une autre.
8. **La géométrie massive avant P10.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : P3 se mesure avec des niveaux de
   détail par objet et l'élimination fine, publie CMP-2 tel qu'il est, **en deux scènes**, et prépare
   P10 par trois petits travaux sans risque pour l'image (le banc « tramage logiciel contre matériel »,
   la construction hors ligne de la hiérarchie avec `clusterlod` pour étalon, la fiche en deux
   scènes) ; (b) avancer en P3 la hiérarchie continue de paquets à l'image : plus de chances sur la
   scène « énorme maillage », chantier bien plus long, et la phase 1 de l'occlusion à réécrire.
   **Le mainteneur a pris (b) le 2026-12-14 (DEC-319)** : géométrie dense.
9. **Le fondu entre niveaux de détail.** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (a) **Recommandé** : écrit, éteint par défaut (le saut sous le
   pixel est caché par l'agrandisseur), allumé si la mire le demande ; (b) allumé par défaut.
10. **Question au mainteneur : le chemin de la première image 3D avant la porte de P1** (§14.1). Une
    porte reste au mainteneur : ni l'agent qui conduit ni ce design ne la franchissent. DEC-316 ouvre P3
    pendant la fin de P1 pour « voir le moteur 3D dans l'éditeur au plus vite », mais ne dit pas que le
    code des autres designs passe avant la porte de P1 (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, DEC-314 : « le code attend la
    porte de P1 » ; `010-carte-graphique/001-gpu-sommaire-et-validation.md`, DEC-241 : seules les crates-frontière partent avant). **La question ne
    porte que sur les lots des autres designs** du chemin : `graphe-L1`, `frame-graphe-remplace`,
    `graphe-sortie`, `present-consommateurs`, `gpu-L5`, `gpu-L7`, et, après la porte de
    `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, `gpu-L6`, `noyaux-L1`, `metal-dessin`, `shader-L1`, `shader-build-L1`,
    `present-passe-finale`. Les lots de ce design (`geometrie-L1`, `rendu-L1`…) n'attendent que sa
    validation (DEC-317) et ces lots ; `metal-pont-dessin` (crate-frontière, DEC-242),
    `frame-consommateurs` (design de P1) et le banc des shaders n'en dépendent pas. (a) **Recommandé :
    oui, comme DEC-258** pour la première fenêtre : ces lots partent dès que leur design ou leur
    amendement est validé et leurs dépendances fusionnées ; la première image arrive dès la fin du
    chemin. (b) Non : ils attendent la porte de P1 ; la première image aussi. (c) Tout à la porte de P2
    (le brief de P3). **En attendant la réponse** : `graphe-L1` **a été lancé par l'agent qui conduit sur
    sa lecture de DEC-316** ; il se code sur sa branche (`lot/graphe-L1`), mais **n'est pas fusionné
    avant la réponse du mainteneur**.
11. **Le dessin sous Metal en premier** **Décision du conducteur du 2026-12-13 (DEC-090) : (a).** (demande G-R2 à `010-carte-graphique/001-gpu-sommaire-et-validation.md`). Les lots `metal-pont-L2` et `metal-L2`
    portent le dessin avec beaucoup d'autres choses (structures d'accélération, captures, surfaces
    partagées, compteurs…). (a) **Recommandé** : en sortir deux lots courts, `metal-pont-dessin` et
    `metal-dessin` (pipelines de rendu et de calcul, états de profondeur, dessins et lancements directs
    et indirects), qui partent d'abord ; le reste suit sans changer ; (b) garder les lots tels quels :
    la première image attend leur fin.
12. **Question au mainteneur, dans le même questionnaire que la question 10 : l'aspect par défaut de
    toute image avant P3c** (P-R3, §3.20). La passe finale de `present` reçoit un premier contenu, qui
    donne l'aspect de toute image du moteur jusqu'à `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`. (a) **Recommandé** : la tonalité
    neutre de Khronos (les couleurs de l'asset à l'identique jusqu'à un seuil, puis les hautes lumières
    comprimées), courbe `neutral` du module `present`, proposée comme point de départ de la base neutre à
    nous qu'écrira `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (T-RND-47) ; en SDR d'abord, le prolongement EDR ensuite ; (b) une
    tonalité « film » (AgX ou ACES) par défaut dès maintenant : plus contrastée, les couleurs de l'asset
    déplacées ; (c) aucune tonalité avant P3c (`none`) : les hautes lumières coupées net.

### 13.5 Questions pour le lecteur de specs

Aucune qui pèse sur un choix. Utiles à P3 : notre temps processeur de la visibilité et
des commandes sur les scènes `scene-*`, et notre nombre de dessins par vue.

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte jusque-là |
|--------|---------|------------------------|
| `002-boucle-d-image/001-frame-sommaire-et-validation.md` | **F-R1** : le champ `instance` de `TransformRecord` reste l'indice de l'entité ; « l'indice dense que le rendu attribue » se fait sur la carte, par la table entité → place du rendu (§3.4) ; une phrase de §3.9 change, aucun code | amendement de `002-boucle-d-image/001-frame-sommaire-et-validation.md`, avant `rendu-L1` |
| `002-boucle-d-image/001-frame-sommaire-et-validation.md` | **F-R2** : une ligne cisaillée est suivie, dans la même voie, d'un enregistrement linéaire de suite de 64 octets (la matrice 3 × 3 en `f32` et l'entité), drapeau `SHEARED_LINEAR` | amendement, avant `rendu-mobiles` ; d'ici là la décomposition polaire, comptée |
| `002-boucle-d-image/001-frame-sommaire-et-validation.md` | **F-R3** : un module peut s'inscrire comme **consommateur des emplacements** : il reçoit, une fois par image et sans attendre ni allouer, les tampons de **ses** canaux et, pour un consommateur de la carte, les voies de placement (voie de tête comprise) des pas que l'image prend, qu'il prend par échange contre des tampons vides de sa réserve et ne rend qu'après le compteur des images en vol, le canal de présentation tardive, l'instant affiché (`DisplayInstant`) et les numéros de pas ; ses canaux suivent la règle de la suite (publication complète à l'ouverture, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` (A21.1)) | amendement, avant `rendu-L1` ; son code au lot court **`frame-consommateurs`** de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (avec F-R1), sur le chemin de la première image 3D (§14.1) |
| `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | **F-R3, côté `present`** : la tête du graphe de l'image (`OutputHooks::head`) appelle les consommateurs des emplacements **avant `PlanImageTask`**, pour que les faits du processeur soient à jour quand le plan éteint les passes | amendement, avant `rendu-L1` ; son code au lot court **`present-consommateurs`** de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, après `frame-consommateurs` et `graphe-sortie` (§14.1) |
| `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | **P-R1** : la composition (`compose`) reçoit l'image d'une vue linéaire en demi-flottants et lui applique le profil de l'écran, comme à l'image de la sortie ; **tenue par P-R3** (la même passe finale, §3.20) | amendement de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, avec P-R3 |
| `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | **P-R3** : un **premier contenu définitif** de la passe finale (§3.13 de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`), selon §3.20 de ce design : **jouée dans l'image et copiée** tant que la surface est en `copy` (sous Metal, jusqu'à la part `compose` de `metal-L2`), en `compose` ensuite ; la tonalité neutre de Khronos (constantes publiées) par défaut, courbe `neutral` du module `present`, proposée comme point de départ de la base neutre à nous qu'écrit `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (T-RND-47, DEC-163) ; le réglage `present.final.tone_curve` à `present`, que le module d'image finale soit pris ou non ; l'espace de travail lu du fait `render.working_color_space` (`ColorSpace`, fournisseur `render`, `LinearSrgb` au départ) ; les fonctions de transfert sRGB, linéaire étendu, PQ et HLG écrites, bloquées et dites là où manque l'écran ou le système (DEC-142, DEC-148) ; `sdr` seul avant `presentation-L4`, le prolongement EDR ensuite ; au lot **`present-passe-finale`**, qui reprend de `presentation-L4` la part « passe jouée dans l'image et copiée » et son essai `final_pass_on_copy_writes_the_final_image` (un découpage, rien de retiré, DEC-264 ; la ligne `presentation-L4` perd « le contrat de la passe finale ») ; **validée par le mainteneur**, dans le même questionnaire que la question 10 (question 12 du §13.4 : l'aspect par défaut de toute image avant P3c) | amendement de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, avant `rendu-L1` ; **validation du mainteneur** |
| `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | **S-R1** : aujourd'hui un choix est une **énumération fermée** qui dérive `SettingChoice` (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3, table des types ; `#[proc_macro_derive(SettingChoice)]`, « closed choices ») ; demande : une liste de choix qu'un module qui requiert le module déclarant complète (les courbes de `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` dans `present.final.tone_curve`) ; sinon le dire, et `present` déclare la liste entière, les choix d'un module absent bloqués | amendement ou réponse, avant `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (P3c) ; rien n'en dépend avant |
| `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | **P-R2** : le nœud du verrou réécrit aussi, dans le bloc `late_placements` du renderer, les entrées des entités de l'ensemble de verrou (adresse et table entité → entrée données par le renderer) ; et `present` publie au plan le fait « aucune entrée de l'ensemble de verrou depuis la frontière » | amendement, avant `rendu-tardif` |
| `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` | **R-R1** : (a) un **historique de tampon** (`history` pour un tampon, deux couches) ; (b) une couche d'historique **n'avance pas** à une image où toutes les passes qui écrivent sa couche courante sont sautées ; (c) la forme d'API de l'interrupteur d'une passe facultative (« une passe `optional` que son auteur éteint pour cette image ») si `graphe-L1` ne la donne pas : `PassRecord::is_off(&self, image: &ImageFacts) -> bool`, lu par `PlanImageTask` | amendement, avant `rendu-occlusion` (premier historique) ; d'ici là, aucun état de vue d'une image à l'autre n'existe (`rendu-L1` n'en a pas) |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-R2** (question 11 du §13.4) : sortir de `metal-pont-L2` un lot court **`metal-pont-dessin`** : pipelines de rendu et de calcul créés depuis **les octets d'une bibliothèque Metal déjà compilée** (`metallib`), états de profondeur et de gabarit, dessins et lancements directs et indirects à adresse, passe de rendu avec cible de profondeur, **les tables d'arguments de Metal 4 (P179)** qu'ils emploient, et **le contrôle des accès déclarés** (§3.9 de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, DEC-241 : table des enregistrements d'accès, entrée de `submit`, règle et refus), qui reste dans le jeu livré ; et de `metal-L2` un lot court **`metal-dessin`** : pipelines, dessins, lancements, indirect de niveau 1, encodés depuis les bandes. **`metal-pont-dessin` ne dépend ni de G-S3 ni du banc des shaders** : la frontière ne lit ni la forme des types de pipeline de `t3dd_gpu` (G-S3, qui sert `gpu-L6` et `metal-dessin`) ni la chaîne qui produit la bibliothèque (le banc ne choisit que la chaîne, la sortie reste une `metallib`) ; **ses essais tirent leurs shaders de petits sources Slang du dossier des essais, compilés en `metallib` par `slangc` dans l'essai** (aucun shader `.metal` : la règle « Slang ou Rust » d'`AGENTS.md` ; `slangc` est déjà sur la machine, hors du jeu livré ; la cible `metallib` de `slangc` est une des chaînes que mesure `bench/prep-shaders-metal`, sans que l'essai attende sa conclusion). **`metal-dessin` garde toutes les dépendances de `metal-L2` qui portent sur ce qu'il encode** : `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, **`gpu-L5`** (la soumission qui reçoit les accès déclarés des bandes) et **`gpu-L7`** (les portées de temps). `gpu-L5` dépend, pour l'entrée de `submit`, du **premier lot `*-pont-L2` fusionné** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §14, ligne `gpu-L5`) : **`metal-pont-dessin` remplit cette dépendance** (il porte le contrôle des accès déclarés et l'entrée de `submit`), et `gpu-L5` part après lui ; `gpu-L7` ne dépend que de `gpu-L3`, fusionné. Tous deux relèvent de la porte de P1 (`010-carte-graphique/001-gpu-sommaire-et-validation.md` est un design de P2, pas une crate-frontière : DEC-240, DEC-242) et sont couverts par la question 10 (§14.1) ; ses essais sont ceux de `metal-L2` pour ces parts, `undeclared_direct_access_is_skipped` compris ; **ce qui n'est pas dans ces deux lots reste dans `metal-pont-L2` et `metal-L2`, avec ses essais et ses dépendances : un découpage en lots, rien de retiré** (DEC-264) | amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avant `metal-pont-dessin` |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-R3** : l'anneau d'envoi lu par un shader, le format entier `R32Uint`, l'export d'une couleur en demi-flottants | écrite le 2026-12-21, validée ([partie 016](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md), G-R3.1 à G-R3.17), au lot `gpu-besoins-du-rendu`, avant `rendu-L1` |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G6** (demande du graphe de rendu) : l'empreinte d'une ressource, sans laquelle la profondeur transitoire de la vue est refusée | écrite le 2026-12-21, validée (même partie, G6.1 à G6.12), au lot `gpu-empreinte`, avant `rendu-L1` |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-R1** : une ligne `subgroup` à la table des capacités (largeur lue, opérations de vote, de somme et de mélange par API) | amendement, avant `rendu-L2` ; d'ici là la compaction passe par la mémoire partagée du groupe |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | rappel : **G1, la racine d'image** (demande de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`), pour que les passes qui lisent la caméra se gardent | le lot de `010-carte-graphique/001-gpu-sommaire-et-validation.md` qui l'écrit |
| `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` | prendre la section `Lighting` quand son module est pris (la lumière simple, `shade_plain`, n'est alors plus déclarée, §3.16) ; remplir la section `AfterGeometry` (classement des matières, par tuiles ou classes) en lisant le tampon de visibilité par `shaders/surface.slang` ; donner le tableau des paramètres de matière lu par la découpe ; décrire la structure de la frame après la géométrie et ses sections réservées ; le chemin « G-buffer en tuile » mesuré par B2 ; la pré-exposition ; **un taux d'ombrage en calcul** pour l'ombrage des matières, qui sert aussi la fovéation des yeux | son design (P3) |
| `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` | le contrat de la vitesse et des masques (§3.15), à la définition de la vue, sans vecteurs de plus basse définition recalés (T-NON-5) ; la gigue dans le bloc de caméra ; le fait « gigue figée » d'une vue convergée (un interrupteur des passes, §3.17) ; ses historiques en historiques du graphe ; la section `Resolve` | son design (P3) |
| `369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | une valeur par niveau pour `render.lod.error_px`, `render.lod.bias_eighths`, `render.cull.occlusion`, `render.cull.meshlet_bits_budget_mib` | son design (P3) |
| `009-editeur/009-editeur-sommaire-et-validation.md` | le pas 10 (`editeur-vue-rendu`) dépend de `rendu-L1`, `rendu-L2` (rien n'est refait quand seul un panneau change) et `rendu-aides` (la grille) ; la sélection de P3b passe par `rendu-designation` ; un pas `editeur-rendu-diagnostic` après P3b et `rendu-diagnostic` | amendement d'`009-editeur/009-editeur-sommaire-et-validation.md` au départ du pas 10 |
| `009-editeur/009-editeur-sommaire-et-validation.md`, `011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` | **E-R1** (DEC-316, question 2 du §13.4) : une ligne **« Première scène du rendu »** dans la liste du calibreur (`011-affichage-a-l-ecran-et-latence`, le lot `calibreur-apercu`, temps 0 à 4 ; son temps 1, l'image d'essai d'un programme enfant dans un volet, est le prérequis de cette ligne) : elle lance l'exemple `examples/p3-premiere-scene` comme l'image d'essai (un programme enfant, en volet ou dans sa fenêtre, piloté par le lien quand il en ouvre un), grisée avec sa raison tant que l'exemple n'existe pas ou que la carte manque ; le **temps 2b** de `calibreur-apercu`, placé entre son temps 2 (l'image d'essai rendue par Metal) et son temps 3 (qui attend `mires-L3`), dont il ne dépend pas | amendement de `011-affichage-a-l-ecran-et-latence`) et d'`009-editeur/009-editeur-sommaire-et-validation.md` (pas 7), à la fin de `rendu-L1` |
| `011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` | les lots `mires-rendu-echelle` (`scale-render`, avec la partie « loin de l'origine » en image), `mires-rendu-detail` (`object-detail`), `mires-rendu-mouvement` (`motion-reprojection`), `mires-rendu-scintillement` (`fine-detail-flicker`), leurs fichiers nommés par son amendement | amendement de `011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` |
| `016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` | la forme `ViewImage { bind, timeline }` et `ViewOutputId` (§3.20) ; le texte posé dans le monde passe par son chemin de courbes (T-UI-4), ancré par l'interpolateur du processeur (§3.18) | le lot `ui-dessin-carte` |
| `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | le domaine de codes `geometry` de la bibliothèque `t3dd_geometry` (sans module), inscrit à l'annuaire par `geometrie-L1` ; si l'annuaire n'admet que des domaines de module, ses codes deviennent `render.geometry_*` sans autre changement | `geometrie-L1` |
| `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | les modules `render_ids`, `render_diag`, `render_xr` dans la table des modules connus (§3.2), avec leurs hôtes par défaut (§3.2 de ce design) | amendement, au lot de chaque sous-module |
| `019-animation/009-animation-sommaire-et-validation.md` (P6b) | la passe de skinning déclarée au graphe avant `Geometry`, la table creuse des plages de sommets déformés (actuels et précédents) | son design |
| `025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md` (P3c) | lire `SceneChangeLog` et les vues `Shadow` (§3.21) | son design |
| `docs/regles/16-decoupage-en-crates.md`, `tools/crates.tsv` | `t3dd_renderer` : « GPU-driven renderer: persistent device scene updated by deltas, two-phase meshlet culling on the GPU, visibility buffer, sections of an output's contribution » ; `t3dd_geometry` : « Meshlet building, quantization, level-of-detail chains and offline cluster hierarchy, ours » ; manifeste `kind = "module"` pour `t3dd_renderer`, `kind = "library"` pour `t3dd_geometry` | `rendu-L1`, `geometrie-L1` |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **(a)** la file d'entrées-sorties de Metal dans la frontière : fichiers écrits par son contexte de compression, lectures vers un tampon de la carte, fin lue sans attente (géométrie dense, point 14) | amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avant le chemin Metal de `rendu-flux-geometrie` ; d'ici là, bloqué et dit |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **(b)** la lecture avec décompression par la carte : DirectStorage sous Direct3D 12 ; `VK_EXT_memory_decompression` et `VK_NV_memory_decompression` sous Vulkan, lues comme capacités (géométrie dense, point 14) | amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avant `flux-gdeflate` pour ses chemins de la carte |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **(c)**, facultative : la garantie de progression des fils lue par fabricant sous Direct3D 12 et Vulkan ; elle ne lève que la borne d'attente (géométrie dense, point 14) | amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, quand le fabricant la documente |
| `010-carte-graphique/001-gpu-sommaire-et-validation.md` | **(d)** une réserve à plages sans miroir, sous-allouée par l'allocateur de §3.8, sans copie gardée ni envoi de zéros, sa finesse en paramètre, sa place libre lue (géométrie dense, point 14) | amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avant `rendu-hierarchie` |
| `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | la table des modules connus gagne `render_dense`, sous-module de `render`, pris par défaut dans les hôtes « jeu » et « éditeur », jamais par l'hôte « serveur » (géométrie dense, point 14) | amendement de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, au lot `rendu-hierarchie` |

### 13.7 Ce qui changerait si `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` changeait

Ce design est écrit contre le brouillon `cdc256433`. S'il change à sa porte :

| Si le brouillon… | Ce qui change ici |
|------------------|-------------------|
| abandonne la variante à branchements | la découpe et le double sens ne peuvent plus se replier sur le groupe opaque à branchements : chaque groupe déclare sa seule variante spécialisée et la matière neutre ; rien d'autre (les groupes sont quatre et connus au chargement) |
| fait compter à C-3 toutes les créations | aucun changement : le renderer demande tout au chargement |
| ne génère plus les structures partagées depuis Slang | chaque structure partagée (`MeshletHeader`, `DrawDelta`, `InstanceRecord`, constantes de vue) reçoit un essai de disposition par champ (`offset_of!`) contre un miroir ; plus fragile, même contrat |
| écarte la règle de déclaration des trois variantes par passe | les passes du renderer déclarent quand même les trois (rien n'interdit d'en déclarer plus) |
| change la chaîne de Metal ou le langage par défaut | aucun changement : les shaders du renderer sont des sources Slang du manifeste |
| refuse l'amendement d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (préparation sur les workers de frame) | la préparation des pipelines du renderer (une trentaine) se fait sur la famille de service ; le temps de chargement le dit, rien d'autre |
| retire le refus des cibles qui ne s'accordent pas | les groupes de tramage déclarent leurs cibles exactes ; une erreur se verrait au dessin, pas à la compilation du graphe (moins bien, rien de plus) |

