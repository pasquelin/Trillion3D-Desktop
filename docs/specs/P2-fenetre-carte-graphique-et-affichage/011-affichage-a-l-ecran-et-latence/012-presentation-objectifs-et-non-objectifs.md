# presentation — 1. Objectifs et non-objectifs
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 1. Objectifs et non-objectifs

**Ce que ce système fait dans P2.**

1. **Les fenêtres et les écrans, sur toutes les plateformes à égalité** (DEC-148) : créer,
   montrer, cacher, réduire, agrandir, mettre au premier plan, redimensionner, passer en plein
   écran, fermer une fenêtre, chacun par une commande (§9) ; lire chaque écran
   (taille, échelle, cadence exacte, plage de cadence variable, capacité HDR) et suivre ses
   changements à chaud (EX-13) ; survivre à la mise en veille, à la perte et au retour de la
   surface (Android, iOS) ; plusieurs fenêtres, chacune avec son rythme (T-EDI-6).
2. **Les entrées, lues au plus tard, datées, dans l'ordre, sans allocation par
   événement** : clavier, souris (brute, sans accélération ni lissage), molette, manettes,
   toucher, stylet, texte et méthode de saisie ; branchement et retrait à chaud ; chaque
   événement garde son heure (celle du système quand elle existe, sinon celle de sa
   réception, et l'événement dit laquelle) ; échantillonnage **à la frontière de chaque pas**
   (la simulation) et **au début de chaque image** (l'affichage), par le même chemin pour tous
   les genres d'entrée, chacun avec sa borne d'âge écrite depuis l'arrivée (EX-11, §3.10) ; **un
   genre d'entrée, un seul producteur** (un appui, un front) ; toute entrée devient une commande enregistrée et rejouable
   (règle n°3, DEC-132), et toute entrée s'injecte par le même chemin que l'entrée réelle.
3. **La carte d'entrées** (T-JEU-11, part de P2), une forme à nous (§3.10) : une table de
   **lignes** qui change un geste d'un élément du matériel **directement en une commande de jeu
   déjà déclarée** (DEC-132), sans objet « action » entre les deux ; des **profils de source**
   par joueur (zone morte, sensibilité, courbe, inversion), appliqués une fois par élément ; des
   **situations** par joueur (des drapeaux, pas un empilement) qui choisissent les lignes ;
   rechargeable à chaud ; remappage par le joueur **par commandes** (`input.row.*`), écrit dans
   sa portée `user`.
4. **Le rythme des images** : un pilote de rythme à nous, fondé sur l'**heure réelle
   d'affichage** que donne chaque plateforme (T-LAT-8, R1) ; l'attente du système avant de
   lire l'entrée (T-LAT-9) ; une ou deux images en vol, choisies à chaud par la mesure
   (T-LAT-2) ; le limiteur d'images par seconde précis et sans valeur magique (T-LAT-4) ; la
   fréquence variable avec un plafond calculé (T-LAT-11) ; le démarrage tardif d'une image
   (Q-5) ; ce que voit le joueur quand une image manque.
5. **La présentation** : le fil qui acquiert et présente, le mode choisi par capacité
   (T-LAT-1 amendé : FIFO piloté à l'heure par défaut, MAILBOX en repli visible), l'accord
   avec les chemins `compose`, `copy` et `direct` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, toutes les attentes
   bornées (EX-5), toute image perdue comptée (EX-15), les profils de sortie HDR lus à chaud
   (T-LAT-12, part de P2).
6. **La caméra lue au dernier instant** (T-LAT-3) : au début de l'image (présentation tardive
   de `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12), puis juste avant la soumission, puis — là où la règle de l'API le
   permet, vérifiée par son lot — à l'exécution par la carte graphique ; la reprojection de
   rotation, écrite et éteinte (T-LAT-14).
7. **La latence mesurée sur tous les chemins** (T-LAT-16) : des marqueurs par image, de
   l'entrée datée à l'heure d'affichage rapportée, posés toujours ; le **protocole du banc
   `bench/latence`** (C-7, DEC-157) ; l'erreur d'animation (C-6) ; une seule interface de
   « mode basse latence » (T-LAT-13), dont notre pilote de rythme est le chemin présent
   partout, et les outils des fabricants par le pilote (T-LAT-5, DEC-156).
8. **Le module `xr`** demandé par `010-carte-graphique/001-gpu-sommaire-et-validation.md` §13.6 (T-XR-1, T-XR-2) : son contrat, ses chemins,
   bloqués et visibles sans casque (DEC-142).
9. **Le premier résultat visible du chantier** : `examples/p2-fenetre`, **une fenêtre qui
   montre une image**, pilotable par commandes et lançable sans fenêtre (§14), livré en trois
   lots nommés (`exemple-L1` à `exemple-L3`, §14) jusqu'à ce que demande le brief de P2 : un
   rendu bindless minimal et une caméra relue au dernier instant.

**Ce qu'il ne fait pas, et où c'est traité.**

| Hors de ce design | Où |
|-------------------|----|
| L'objet natif d'affichage (couche Metal, chaîne d'images Vulkan, chaîne d'échange DXGI), l'acquisition et la présentation natives, les horodatages que rend l'API graphique, l'étalonnage des horloges GPU | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, §3.21 ; ce design en fixe la **politique** et en demande les compléments (§13.6, « Demandes à `010-carte-graphique/001-gpu-sommaire-et-validation.md` ») |
| La passe finale de sortie elle-même (tonalité, gamut, fonction de transfert, interface au blanc de papier) : son shader | `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (P2) pour la compilation, `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (P3c) pour la tonalité ; ce design en écrit le **contrat** (§3.13) |
| Le graphe des passes, les coupures, l'enregistrement parallèle | `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` (P2) |
| Les commandes de jeu elles-mêmes (sauter, viser) et leurs effets | les modules de jeu (P7, la spec des mécaniques de jeu (à écrire)) ; la carte d'entrées en livre le format et le chemin |
| L'éditeur de cartes d'entrées, les panneaux, le menu de remappage du joueur | P8, P3b (« Dans l'éditeur », §9) ; le menu de remappage n'appelle que les commandes `input.row.*` et `input.element.wait` de ce design |
| L'**écran de calibration du blanc de papier** (DEC-158, T-LAT-12) : la mire que le joueur règle | `016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (P3b) : ce design en donne la valeur par défaut (celle du système, sinon 203 cd/m²) et le réglage `present.hdr.paper_white_nits` que l'écran écrit par `setting.user.set` ; la demande est portée au §13.6 |
| Le presse-papiers | `016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (P3b), là où le texte s'édite : écart déclaré au §13.1 |
| La résolution dynamique (Q-6, EX-8) | `369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` et `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` (P3) ; ce design en fournit les mesures (temps GPU, images manquées) et la règle de non-oscillation de son côté (§3.12) |
| La génération d'images | P3 (T-RND-11) ; ce design en tient les deux compteurs (T-LAT-15) et son point d'accroche dans le rythme (§3.12) |
| L'export web | `374-export-web/003-export-web-sommaire-et-validation.md` (P8b) ; table « Export web » au §8 |

**Ce que ce système apporte.** Chaque point a une mesure (DEC-069). Ce
design ne dessine rien : il apporte à **C-10** (plus d'images par seconde) en ne prenant aucun
cœur de calcul pendant l'image (ses fils dorment, §3.6), en n'ajoutant aucune attente entre
la simulation, la préparation et la carte graphique (D3), et en laissant la carte graphique
travailler une image d'avance quand la mesure le demande (deux images en vol) ; à **C-11**
(une image plus belle), il n'enlève rien et ajoute la sortie HDR adaptée au pic réel de
l'écran (T-LAT-12) et une cadence qui suit l'écran au lieu de le supposer à 60 Hz.

| Ce que le système apporte | Risque écarté ou exigence | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Moins d'images de retard entre le geste et l'écran** : une image en vol par défaut quand le processeur et la carte graphique tiennent ensemble dans la période (deux sinon, choisi à chaud), attente du système **avant** la lecture de l'entrée, entrée lue à la frontière de chaque pas et relue au début de l'image, caméra relue juste avant la soumission. Règle : ne pas accumuler une image de rendu, des images de recouvrement et une file d'images | LAT-R1, LAT-R2, LAT-R9 | **C-7**, `bench/latence` (protocole au §12) : latence médiane et p99 de l'entrée datée à l'heure d'affichage rapportée, par mode ; seuil proposé au §12 |
| **Un même chemin et une borne écrite pour toutes les entrées**, sur toutes les plateformes : clavier, souris, manette et toucher passent par la même frontière ; sous Windows, une manette arrive par GameInput, chaque lecture datée par le système et lue à son arrivée, sans appui perdu au-delà de ce que l'appareil lui-même rapporte (un appui plus bref que l'intervalle de ses rapports n'existe pour personne) (DEC-268, l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) ; là où GameInput manque, le repli (XInput lu juste avant chaque frontière et chaque départ, gilrs pour les autres) garde l'écart dit au §13.1 ; **pendant tout P2, et tant que les deux fichiers de GameInput ne sont ni livrés avec le jeu (question 9, export de P8) ni installés sur la machine, ce repli est vraisemblablement le cas général sous Windows** (le moteur d'exécution d'origine de Windows ne porte probablement pas l'API v4 : à relever, §13.1) ; le clavier n'a plus une à deux images de retard sur macOS et Linux | LAT-R3, CL-1, EX-11 | test `input_age_same_for_every_kind` (injection des quatre genres et d'une manette sans événement, cadences de pas et d'image différentes, âge relevé contre la borne de chaque chemin) ; `gameinput_age_is_that_of_a_key` (une source GameInput d'essai) ; B6 `bench/entree-haute-frequence` par genre et par plateforme |
| **Une cadence régulière, à la vraie fréquence de chaque écran** : cadence lue, suivie à chaud, plage de fréquence variable lue, plafond calculé sous le maximum, phase tenue sur l'heure d'affichage réelle et non sur un sommeil ; aucun écran supposé à 60 Hz | LAT-R5, LAT-R6, LAT-R14, CL-2, CL-4, CL-7 | **C-6**, `bench/pacing` : écart-type du temps d'image < 0,5 ms, 1 % les plus lents ≥ 90 % de la moyenne, erreur d'animation, avec et sans fréquence variable |
| **Aucune attente sans délai, aucune image perdue sans le dire** : chaque attente (acquisition, présentation, signal de l'écran) a sa borne et son compte ; une image non montrée est comptée, avec sa raison | LAT-R7, LAT-R16, CL-5, CL-15, EX-5, EX-15 | tests `every_present_wait_is_bounded`, `lost_image_is_counted_with_reason` ; `present.status` |
| **La latence se mesure sur chaque plateforme, Metal compris**, par les marqueurs du moteur, sans fournisseur de carte graphique | LAT-R8, EX-7 | `bench/latence` sur la machine de mesure (Metal) ; conçu sans être mesuré ailleurs |
| **Redimensionner ne vide jamais la carte graphique**, et rien n'est présenté quand rien ne change | LAT-R12, CL-10, LAT-R11 | test `resize_never_waits_for_gpu_idle` ; C-5 (`bench/scene-immobile-gpu`, part de la présentation : 0 présentation sans image neuve, et les réveils au repos de la table du §6, chacun compté) |
| **Une carte d'entrées qui ne coûte rien quand rien n'arrive**, et dont les durées sont exactes : le travail suit les événements, pas le nombre de lignes ; un appui long se mesure sur l'heure des événements, pas sur le pas ; une ambiguïté se refuse au chargement au lieu de se résoudre par une priorité à l'exécution. Règle : ne pas parcourir, à chaque image, toutes les liaisons et toutes les actions, ni mesurer les déclencheurs à durée avec le temps de l'image | T-JEU-11, T-NON-47 | B10 `bench/carte-entrees` : coût d'un pas sans événement avec 1 000 lignes (attendu : une comparaison par anneau), coût par événement, précision d'un appui long contre l'heure injectée ; non mesuré |

