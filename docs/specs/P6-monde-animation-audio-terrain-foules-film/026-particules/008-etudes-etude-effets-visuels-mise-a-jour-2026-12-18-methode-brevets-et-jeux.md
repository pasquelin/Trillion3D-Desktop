# etude-effets-visuels — 13. Mise à jour du 2026-12-18 : méthode, brevets lus, jeux récents … 15. Ce que font les jeux récents
Index : [etude-effets-visuels.md](002-etudes-etude-effets-visuels.md)

> **Statut.** Mise à jour de recherche et développement (DEC-140, DEC-313, DEC-323), écrite le
> 2026-12-18. Elle complète 002, 003 et 004. Elle ne décide rien. Elle ne contient ni design, ni
> spec, ni code. Les brevets sont lus d'après des textes publics ; ce n'est pas un avis juridique.

**Marques.** **source** : lu sur la page, la publication ou les diapositives citées. **inférence** :
mon raisonnement pour notre moteur. **non vérifié** : vu dans un résumé, ou non lu.

## 13. Mise à jour du 2026-12-18

### 13.1 Ce que cette mise à jour fait

- Elle ne refait pas 002 à 004. Elle corrige ce qui est devenu faux et ajoute ce qui manquait.
- Le ciel, la météo et le brouillard sont dans la spec 024 (DEC-334). Les particules les lisent.
  Cette étude ne les conçoit pas.
- L'éclairage commun (grille de lumières, volume de froxels) est dans la spec 015. Cette étude dit
  seulement ce que les particules lui demandent.
- L'image dans le temps (masque de réactivité, vecteurs de mouvement) est dans la spec 032.
- Les parties neuves sont : 008 (méthode, brevets, jeux), 009 (simulation, mémoire, grilles,
  fluides, caches), 010 (rendu, lumière, budgets, tableau final, questions).

### 13.2 Méthode et limite

- 27 appels web ont abouti : 20 recherches, 4 pages (3 brevets, 1 feuille de route) et 3 fichiers
  PDF de diapositives, convertis en texte. L'outil de lecture a refusé le PDF d'AVBOIT : je l'ai
  lu après conversion. La revendication 1 de US 12,651,098 vient d'un extrait de recherche coupé au
  milieu : je le dis dans le tableau. Les brevets des lignes 6 et 7 viennent d'extraits de recherche.
- Le budget de 90 recherches (DEC-164) n'est pas épuisé. J'ai arrêté pour garder le contexte
  lisible. Les sujets non cherchés sont en section 29.
- Aucune requête ne contient le nom du mainteneur, du projet ou un chemin de la machine.
- Les dates des sources vont de 2007 à 2026-12. Je signale ce qui est ancien.
- Je nomme « l'app de référence » seulement pour comparer (DEC-071). Rien de son source n'entre ici.

### 13.3 Ce qui change dans les conclusions de 002 à 004

| Point | Avant (002 à 004) | Maintenant | Où |
|-------|-------------------|------------|----|
| Brevets NVIDIA et Activision | résumés de page ; aucune revendication lue en entier | revendication 1 lue pour huit textes (un en partie) | 14 |
| Brevet NVIDIA sur FLIP creux | titre et filiation seulement | revendication 1 lue en partie ; une suite est publiée le 2026-12-10 | 14.2 |
| AVBOIT | diapositives non lues, aucun chiffre | diapositives lues : temps, mémoire, variantes d'atomiques | 22 |
| Fumée creuse | un seul schéma (briques allouées par le GPU) | trois voies, dont deux sans table de pages | 18 |
| Moteur de description des effets | « modules + graphe de valeurs » | risque de milliers de pipelines, mesuré par un jeu livré | 17 |
| Tri GPU | « tri stable en bibliothèque de la couche » | l'attente active entre blocs n'est pas sûre sur Apple | 16.2 |
| Mémoire par particule | cible non chiffrée | un outil du marché annonce plus de 500 millions de particules sur 24 Go | 16.3 |
| Caches de simulation | « cuit et compressé », sans chiffre | chiffres publics pour trois formats | 20 |

## 14. Brevets : revendications 1 lues

Méthode : page publique de chaque brevet (Google Patents ou le site de l'office américain), lecture de
la revendication 1. Une revendication n'est contrefaite que si **tous** ses éléments sont présents
(**inférence** : règle générale du droit des brevets, à confirmer par le conseil). Les dates
d'expiration viennent de la base publique : « hypothèse de la base, pas une conclusion juridique ».
Règle du mainteneur (DEC-332) : jamais une technique brevetée ; s'en inspirer pour faire mieux par une
autre voie. DEC-199 : le conseil lit les brevets des effets avant P3.

### 14.1 Tableau

| Brevet | Titulaire, dates | Revendication 1, en mots simples (**source**) | Ce qui nous touche (**inférence**) | Voie sans le brevet |
|--------|------------------|-----------------------------------------------|-------------------------------------|---------------------|
| US 9,940,689 B2 | NVIDIA ; déposé 2015-11-02 ; accordé 2018-04-10 ; expire 2036-03-18 (hypothèse de la base) | Un processeur central détermine une liste de briques que le fluide occupera à une image **future**, d'après les données de l'image courante ; puis met à jour une table virtuelle qui associe la mémoire GPU à des ressources **en tuiles** correspondant aux briques, avant la simulation de l'image future | Les deux éléments sont : décision **par le processeur** et table de **ressources en tuiles**. Une table de briques écrite par le GPU, sans prédiction du processeur, n'a pas le premier. Une table en logiciel n'a pas le second | 18.2 : clipmaps emboîtées sans table ; ou table de briques logicielle écrite par une passe de calcul |
| US 10,580,198 B2 | NVIDIA ; déposé 2015-11-16 ; accordé 2020-03-03 ; expire 2037-06-21 (hypothèse) | Lister les briques occupées par le fluide ; les **grouper en seaux selon la profondeur** ; rendre chaque seau **séparément** ; après chaque seau, **écarter** un pixel qui a atteint un seuil de transmittance | Touche un rendu de volume creux par seaux de profondeur rendus l'un après l'autre | Un seul passage de marche de rayon ; arrêt anticipé par une carte de profondeur de transmittance nulle calculée avant le dessin (voir 22.3) |
| US 12,651,098 B1 | NVIDIA ; déposé 2019-04-01 (provisoire 2018-04-02) ; **accordé 2026-06-09** | Le GPU alloue la topologie d'une simulation de particules dans un **arbre de volume creux** (hiérarchie de nœuds ; feuilles = briques de voxels qui représentent des positions de particules) ; marque, retire et ajoute des nœuds d'un pas à l'autre ; produit une visualisation d'une projection d'information de comportement par sous-cellule. Le milieu du texte est coupé par la page : extrait partiel | Touche un FLIP ou un MPM sur arbre hiérarchique de briques | MPM et FLIP sur grille plate (blocs denses ou table de hachage de blocs, sans arbre) |
| US 2026/0397691 A1 | NVIDIA ; suite de la précédente ; déposée 2026-06-08 ; publiée **2026-12-10** | Revendication 1 plus large : arbre creux de briques ; **diviser les briques en sous-cellules dimensionnées selon une capacité du processeur** ; simuler en projetant l'information de comportement par sous-cellule | Toute simulation de particules sur arbre creux avec sous-cellules adaptées au matériel entre dans le texte publié. Une demande n'est pas un droit ; ses revendications peuvent changer | Même voie : pas d'arbre hiérarchique, pas de sous-cellules à taille liée au matériel |
| US 12,064,688 B2 | Activision ; déposé 2021-12-23 (priorité 2020-12-30) ; accordé 2024-08-20 ; expire 2042-07-23 (hypothèse) | Pour un jeu multijoueur, diviser progressivement le champ de vision en groupes d'unités spatiales de résolution croissante ; tester les unités du groupe le plus grossier pour trouver les décalques qui les coupent ; **tester les groupes suivants avec le sous-ensemble du groupe précédent**, jusqu'au plus fin ; ombrer avec le sous-ensemble final | Concerne les décalques, pas les particules. Garde la règle de 002 §2.3 : une seule grille à un niveau | Grille de décalques à un seul niveau (T-RND-27) |
| US 6,989,840 B1 | NVIDIA ; déposé 2001-08-31 ; accordé 2006-01-24 | Dépouillement de profondeur (depth peeling) en plusieurs passes, avec la carte d'ombre qui définit la couche précédente ; mélange dans un ordre prédéterminé | Ne nous touche pas : nous ne pelons pas la profondeur. Durée de 20 ans depuis le dépôt : expiré vers 2021 (**inférence**, ajustements non lus) | n/a |
| US 9,646,412 B1 | Dassault Systèmes SolidWorks ; déposé 2014-07-18 ; accordé 2017-05-09 ; expiration non lue | Garder par pixel un sous-ensemble **non ordonné** des fragments les plus proches ; remplacer le plus lointain quand un plus proche arrive ; **trier** le sous-ensemble ; mélanger | Toute transparence « les k fragments les plus proches par pixel » en est proche, dont l'exemple de blocs d'image d'Apple (22.5). Revendication écrite pour un modèle de CAO : portée à faire lire | Pas de liste de fragments par pixel : AVBOIT et WBOIT (DEC-162) |

### 14.2 Ce que ces lectures changent

- **Nouveau fait.** NVIDIA a obtenu le brevet sur le FLIP creux le 2026-06-09. Elle avait déposé
  une suite la veille (2026-06-08), publiée le 2026-12-10. La ligne de 002 §2.1 (« non lu ») est
  dépassée. **À ajouter à la liste du conseil (DEC-199).**
- **Bonne nouvelle.** La revendication 1 de US 9,940,689 exige un processeur qui décide. DEC-200
  demande déjà une grille creuse. Une grille dont le GPU décide seul les briques, ou une grille
  sans briques, ne contient pas cet élément (**inférence**).
- **Prudence.** US 10,580,198 demande des seaux rendus séparément. Notre rendu de volume ne les
  utilise pas. Le conseil doit confirmer que l'arrêt anticipé de 22.3 n'en est pas un.
- **Non trouvé.** Deux recherches de brevet sur AVBOIT (titre, inventeurs, mots-clés) n'ont rien
  ramené. Une recherche sur WBOIT et MBOIT n'a rien ramené non plus, et la demande US 9,646,412
  cite le WBOIT comme art antérieur publié en 2013. **Résultat de recherche, pas preuve d'absence :
  non vérifié.** Activision dépose des brevets de rendu (US 12,064,688) : le doute reste.
- **Transparence par pointillé.** Une demande publiée (US 2010/0188416 ; revendication 1 lue :
  choisir un motif de pointillé selon l'opacité, la profondeur étant précisée dans les dépendantes)
  existe. Titulaire non lu. **Ne pas livrer de transparence par pointillé choisi selon l'opacité et la
  profondeur avant l'avis du conseil.**

### 14.3 Règle mise à jour (remplace 002 §2.3)

1. Aucune subdivision hiérarchique de la vue pour les décalques (US 12,064,688).
2. Aucune grille creuse dont le **processeur** décide les briques d'une image future, ni dont les
   briques sont des ressources en tuiles du matériel (US 9,940,689).
3. Aucun rendu de volume par seaux de profondeur rendus séparément avec écart par seuil de
   transmittance (US 10,580,198).
4. Aucun FLIP ni MPM sur arbre hiérarchique de briques avec sous-cellules (US 12,651,098 et sa suite).
5. Aucune transparence « k fragments les plus proches par pixel » (US 9,646,412) ni par pointillé
   (US 2010/0188416) en chemin livré.
6. La pluie ne part pas d'échantillons d'images de pluie réelle (US 7,692,647, 002 §2.1).
7. AVBOIT : lu dans ses diapositives, brevet non trouvé ; passe par le conseil avant P3 (DEC-199).

## 15. Ce que font les jeux récents

Question posée : qui fait le mieux, et que reprend-on pour battre l'app de référence ? Les chiffres
sont ceux des sources, avec leur matériel quand il est donné.

### 15.1 Tableau

| Jeu, studio | Ce que la source dit | Source, date | Ce que l'on en retient (**inférence**) |
|-------------|----------------------|--------------|-----------------------------------------|
| DOOM: The Dark Ages (id Software) | La simulation de particules tourne sur une **file de calcul asynchrone**, en parallèle de l'éclairage global et de la mise à jour de la structure de rayons (capture sur Xbox Series X). Les GPU particles sont « améliorés » dans idTech 8 | GDC 2026, diapositives de Hammer et Lazarek, 2026-04-01 | Même schéma que DEC-173 : les effets sont du travail de fond sur la file asynchrone, qui se recouvre avec l'image suivante |
| DOOM: The Dark Ages | Grille de lumières **en cascades dans le monde** : 16×16×16 cellules × 8 cascades, première cascade de 32 m, 64 identifiants au plus par cellule, environ 30 Mo ; « aussi utilisée pour les particules et le verre » ; l'éclairage par sommet avec des grappes liées au cadre de vue donnait des défauts | SIGGRAPH 2025, « Fast as Hell », 2025-08-14 | Précédent direct pour DEC-202. L'app de référence coupe l'éclairage des translucides à 1 500 puis 5 000 unités (001 CL-17) ; huit cascades exponentielles n'ont pas de coupure nette |
| DOOM: The Dark Ages | Volume d'irradiance en froxels, harmoniques sphériques à 2 bandes : **50 Mo (25 Mo sur configurations basses)**, « utilisé pour particules, verre, etc. » | même source | Ambiance des particules lue dans un volume déjà calculé pour le brouillard : aucun calcul de plus (voir 24) |
| DOOM: The Dark Ages | Avec le path tracing : **une structure de rayons pour les particules et le mélangé, une autre pour le reste** ; fumée et brouillard **exclus** (un rayon croiserait des centaines de cartes) ; particules coupées par distance ; l'émissif des particules éclaire la scène | GPC 2025, diapositives de Khan, 2026-01-06 | Si P10 trace des rayons : deux structures séparées, pas de fumée en cartes dans les rayons |
| DOOM (2016) | Chaque sprite de fumée est éclairé **dans une tuile d'un atlas de 4k**, à résolution variable selon distance et qualité ; l'éclairage est donc découplé de la résolution de l'écran | Étude de Courrèges, 2016-09-09 | Ancien mais encore le modèle de « lumière à cadence propre ». Voir 24.3 |
| Ghost of Yōtei (Sucker Punch) | Les particules GPU **lisent la matière du terrain, sa déformation et le flux d'eau** ; un tampon de coupe créé par les coups d'arme fait naître des particules ; une grille directionnelle autour du personnage donne boue, sang et neige ; « des centaines de milliers » de particules (feuilles, neige, cendres, brouillard) près et loin | Blog PlayStation, 2025-10-23 ; interview Automaton, 2025-09-22 | Contrat de lecture : un effet lit des champs du monde (vent, eau, terrain : DEC-334, spec 024) sans écrire dans le jeu (DEC-174) |
| Battlefield 6 (Battlefield Studios, Frostbite) | Des émetteurs de joints et de surfaces **écoutent l'activation des débris et les ondes de choc** ; l'effet est choisi selon le **matériau visuel** ; les mêmes paramètres servent à l'audio | EA, 2025-11-10 | Un événement unique (débris activé) pilote effet et son, par la table de matériaux de DEC-334. Rien sur la technique de particules elle-même |
| Call of Duty: Black Ops 7 (Activision) | AVBOIT est la transparence livrée (annoncée « shipping » dans le post de l'organisatrice du cours, 2025-09-30). Avant : sprites rastérisés **en calcul** plus transparence sans ordre pour les maillages (2016) | SIGGRAPH 2025 ; rapport ATVI-TR-16-02, 2016-09-01 | Une série à fort débit a choisi la transparence sans ordre voxélisée pour ses effets (section 22) |
| Enshrouded (Keen Games) | Système de particules **entièrement GPU**, scripts en HLSL ; 376 particules, 1 689 définitions d'effets, 16 519 nœuds ; **6 787 pipelines** ; 761 Mo de binaires de shaders ; plus de 30 minutes de compilation à l'exécution | GPC 2025, diapositives de Feller | Le risque principal d'un langage compilé par effet (section 17) |
| SEED (EA), prototype Vaporwave | Simulation d'air autour du joueur en grilles emboîtées ; 1 ms et 2,5 ms de simulation « sur une console » | GPC 2025, diapositives de Lewin | Section 18 |
| GTA 6 (Rockstar) | **Aucune présentation technique des effets n'a été trouvée.** Les analyses de Digital Foundry (2025-05-08, 2026-11-18) portent sur l'éclairage global, les reflets, le ciel et la météo. Un commentaire de Corridor Crew relayé par un site (2026-11-13) dit que le feu reste en sprites 2D | Digital Foundry ; SMBtech | **Non vérifié** pour le feu (source de seconde main). Si c'est vrai, le feu en fluide est une marge pour passer devant le jeu le plus attendu |

### 15.2 Ce que les jeux ne font pas encore

- Aucun jeu trouvé ne publie une fumée 3D simulée en grille creuse sur toute une scène pour le
  joueur. Les outils (EmberGen 2) le font pour la création, pas pour le jeu (**inférence** : absence
  de résultat de recherche, pas preuve).
- Aucun jeu trouvé ne publie de cache de simulation compressé à tous les niveaux de détail.
- Les titres cités n'annoncent pas de budget d'effets mesuré sur GPU avec dégradation graduelle.
  Une page de 2017 (interview d'un artiste d'effets de DOOM) dit que les budgets d'effets
  dépendent de la vue et que les outils sont : limiter le débit, fondre près et loin, naître sur le
  GPU, dessiner dans un tampon plus petit, découpler l'éclairage du dessin (80.lv, 2017-05-25). **Ancien.**

## Sources de cette partie

Brevets (pages publiques, lues le 2026-12-18) : Google Patents US9940689B2, US10580198B2,
US12064688B2 ; USPTO PPUBS US12651098B1, US20260397691A1, US6989840B1, US9646412B1, US8633948B2,
US20100188416A1. Jeux : blog PlayStation (Ghost of Yōtei) ; Automaton ; EA (Battlefield 6) ;
GDC 2026 (DOOM) ; SIGGRAPH 2025 (Sousa ; Drobot) ; GPC 2025 (Khan ; Feller ; Lewin) ; Digital
Foundry ; Activision Research ; 80.lv.
