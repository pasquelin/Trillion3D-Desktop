# mires — 0. En mots de tous les jours
Index : [mires.md](001-mires-sommaire-et-validation.md)

## 0. En mots de tous les jours

**Ce qu'est une mire.** Une mire est une petite scène d'essai, fabriquée par le programme
lui-même (aucun fichier à charger), faite pour montrer **un seul** phénomène : une traînée
derrière un objet qui bouge, une ombre qui tremble, un objet qui « saute » quand il change de
niveau de détail, une image qui arrive en retard. On sait d'avance à quoi doit ressembler la
bonne image. La mire a deux usages :

- **on la regarde** : elle se joue à l'écran en boucle, avec deux phrases, « ce qu'elle montre »
  et « à quoi ressemble une bonne image » ; tant que le moteur ne sait pas écrire du texte sur
  l'image (il l'apprend avec le premier éditeur), les deux phrases s'écrivent dans le titre de la
  fenêtre et au journal ;
- **elle juge** : elle mesure le phénomène et rend un verdict, vert ou rouge, avec un chiffre.
  Si le défaut revient un jour, elle vire au rouge. Et pour être sûr qu'elle sait voir le défaut,
  chaque mire a un **défaut volontaire** que l'on peut allumer : avec lui, elle doit virer au
  rouge ; sinon c'est la mire qui est fausse. Une mire n'entre dans la liste qu'avec ce défaut.

Dans le reste du dépôt, **l'image fixe que montre la première fenêtre** s'appelait aussi « mire » :
cette spec l'appelle **« image d'essai »**, et demande aux autres specs d'en faire autant
([009](009-mires-exigences-aux-autres-specs.md)). Le blanc de papier que règle le joueur s'appelle
**« image de réglage »**. Une mire, ici, est toujours une scène d'essai qui juge.

Chaque système du rendu se code **contre sa mire, dès son premier lot** : la mire existe avant
ou avec le système, et un lot ne fusionne pas tant que sa mire est rouge. On ne découvre plus une
lenteur ou un défaut d'image après coup.

**Trois façons de juger**, selon ce que l'on veut savoir :

1. **compter le travail** (combien d'objets parcourus, combien d'envois à la carte graphique,
   combien de réveils) : le compte jugé est le même sur toutes les machines, il se vérifie à chaque
   contrôle, sans dépendre de la vitesse de la machine ;
2. **comparer des images** à une image juste, calculée à la main ou rendue par le moteur dans un
   mode de référence lent mais exact ;
3. **chronométrer sur un vrai écran**, en plein écran, à la vraie cadence de l'écran : la cadence,
   la régularité, le retard entre le geste et l'image. Les chiffres publiés viennent de la machine
   de mesure, une mesure à la fois ; une autre machine peut se chronométrer aussi, et ses chiffres
   ne valent que pour elle.

**Les mires, et à partir de quand elles tournent.**

| La mire | Ce qu'elle montre | Ce qu'on mesure | À partir de quand |
|---------|-------------------|-----------------|-------------------|
| Repos du cœur | un monde où rien ne bouge | aucun calcul, aucun réveil, aucune mémoire prise | **dès la validation de ce design**, sur ce que le moteur compte déjà |
| Lois d'échelle du cœur | des mondes de mille à un million d'objets, dont peu bougent | les objets relus suivent ce qui bouge, jamais la taille du monde | **dès la validation**, pour ce que le moteur compte déjà ; la preuve complète quand le monde d'objets saura dire ce qu'il a lu (une demande faite à son design) |
| Repos d'une fenêtre | la fenêtre ouverte, rien ne bouge | aucune image refaite, aucun envoi à la carte | dès la première fenêtre, après la porte de P1 |
| Mémoire de la carte | des textures et des tampons chargés, gardés, puis retirés, plusieurs fois | chaque octet de la carte rangé dans sa catégorie ; rien qui grandit au repos ; tout rendu après le retrait | dès que le module et la série de mires existent, sans fenêtre |
| Cadence sous charge | une barre qui traverse une règle graduée, plein écran | images à l'heure, régularité, images perdues, sous charge de la carte et du processeur | dès que la fenêtre sait dater ses images |
| Latence | une bande que la souris fait tourner | le temps entre le geste et l'image affichée | dès que la fenêtre suit la souris, que son banc de latence existe, et que la fenêtre accepte un petit crochet d'essai pour son défaut volontaire (une demande faite à son design) |
| Lois d'échelle du rendu | d'un objet à un million, une vue vide, de petits et de grands écrans | le travail de la carte suit ce que l'on voit, pas le monde | avec le premier rendu (P3) |
| Mouvement | un objet et la caméra qui bougent à quatre vitesses, une coupure de plan | aucune traînée, aucun bord déchiré | P3 |
| Images fantômes | un objet coloré qui glisse puis s'arrête, une mire par mémoire d'image | aucune couleur laissée là où l'objet n'est plus | P3 (lissage), P3c (lumière, ombres, reflets, brouillard) |
| Lumière directe | une salle à lumières de toutes tailles ; le « four » de matières | énergie conservée, reflets de lampes jamais écrêtés | P3 |
| Lumière indirecte | des pièces colorées, des pièces fermées, un couloir à deux rebonds | la bonne teinte, aucune fuite, aucun retard | P3c, puis P10 |
| Reflets | un hall à miroirs et métaux de toutes rugosités | un reflet ne disparaît pas quand l'objet sort de l'écran | P3c, puis P10 |
| Ombres | une cour au soleil bas, fils, grillages, objets qui bougent | ni trous, ni tremblements, ni fuites ; peu de pages refaites | P3c, puis P10 |
| Niveaux de détail d'un objet | une avenue d'objets de 2 m à 5 km | pas de saut visible, pas de trou, rien de fin qui disparaît | P3 et P4, puis P10 |
| Niveaux de détail du monde (« HLOD ») | un quartier de plusieurs kilomètres, une traversée rapide | pas de saut ni de trou à la bascule, tout arrive à temps | P6 |
| Scintillement | un mur de cartes d'essai plus fines qu'un pixel | la part des pixels qui scintillent sur une vue immobile | P3 |
| Cadence de l'éditeur | l'éditeur en plein écran, la vue 3D qui tourne | images à l'heure, coût de l'interface | avec le premier éditeur (P3b) |

**Ce qui tourne tout de suite, et ce qui attend quoi** (c'est la demande première : « optimisé dès
le départ ») :

- **tout de suite, dès la validation** : le repos du cœur et les lois d'échelle du cœur, sur ce qui
  est déjà fusionné (le monde d'objets, l'ordonnanceur, la boucle de la simulation, le compteur de
  mémoire) : pas joués et pas endormis, images, réveils, tâches lancées, mémoire prise, lignes que
  le système de la mire reçoit. Puis les outils de comparaison d'images, écrits d'avance pour que le
  premier rendu ait ses mires le jour où il arrive, après une recherche des brevets sur l'une des
  mesures ;
- **quand le monde d'objets saura dire ce qu'il a lu** (une demande faite à son design, qui la place
  dans un de ses lots) : la preuve qu'un bloc d'objets où rien n'a bougé n'est jamais relu ;
- **quand la façade du moteur sera fusionnée** : les commandes des mires, leur programme, la série
  de mires, et le contrôle automatique de chaque lot qui touche un système jugé, une fois acceptées
  deux petites demandes à d'autres documents (la marque qui tient les mires hors d'un jeu livré,
  l'étape du contrôle) ;
- **dès la première fenêtre, après la porte de P1** (comme tout le code de la carte graphique et de la
  fenêtre qui n'est pas sur le chemin de la première fenêtre) : le repos de la fenêtre, compté sur les
  images ; les envois à la carte et les réveils se chronomètrent d'abord, et se comptent quand la carte
  et la fenêtre sauront les compter (une demande faite à leurs designs) ; le lot du rythme de la
  présentation est prié de ne fusionner qu'avec cette mire verte ;
- **dès que la fenêtre sait dater ses images**, puis suivre la souris : la cadence en plein écran ;
  la latence attend en plus le petit crochet d'essai demandé à la fenêtre pour son défaut volontaire.

Les lots de la carte graphique et de la fenêtre qui avancent en ce moment n'ont pas encore de mire
qui les juge : la première arrive avec la première fenêtre, et chaque lot suivant de ces systèmes se
juge contre elle.

**L'éditeur** (`crates/t3dd_editor`, l'ancien « aperçu », devenu l'éditeur du moteur le 2026-12-03) n'a
pas de mire écrite par cette spec : sa mire est celle de la cadence de l'éditeur, en plein écran, sur le
modèle de « cadence sous charge » ; elle juge sa vue 3D qui tourne, et son lot est nommé par la spec de
l'éditeur. Sa chute de cadence en plein écran reste un défaut ouvert, à corriger dans l'éditeur.

**Le calibreur** (§3.14). Dans l'éditeur, le menu Outils › Débogage liste toutes les mires. Un clic en
ouvre une dans un onglet ; jusqu'à quatre côte à côte, chacune dans son propre petit programme. Tout
réglage du moteur changé dans la fenêtre Réglages part en direct aux mires ouvertes. Aujourd'hui, le menu
et l'onglet existent, toutes les mires y sont grisées, et l'image d'essai s'y affiche, par le backend de
référence et par Metal.

**Une question pour vous**, en fin de document (§13.4) : à quel moment une série de mires peut
occuper votre écran en plein écran. Les autres choix sont tranchés par les règles déjà écrites :
la comparaison avec l'app de référence reste aux trois scènes de comparaison prévues, et relever un seuil
reste votre décision.

---

