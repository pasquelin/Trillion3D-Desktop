# Spec — Lumière indirecte hors rayons : lumière du ciel, sondes, éclairage précalculé, occlusion ambiante et reflets

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-18 |
| **Modules de l'app de référence parcourus** | Renderer, Engine, RenderCore (réglages), Shaders, plugin d'éclairage statique expérimental (GPU Lightmass), configuration livrée et modèles de projet |
| **Design associé** | le fichier `*-sommaire-et-validation.md` de ce dossier (à écrire par l'architecte) |

## 1. Périmètre

Cette étude couvre ce que l'app de référence fait pour la lumière indirecte **quand son éclairage global dynamique par rayons n'est pas là** :

- la **lumière du ciel** et sa capture : cube filtré par rugosité, harmoniques sphériques, capture statique, capture en temps réel ;
- les **sondes de reflets** (captures de reflets) et les **plans de réflexion** ;
- l'**éclairage précalculé** : cartes de lumière, volume à briques, cache des objets mobiles, bâtisseur hors ligne ;
- l'**occlusion ambiante** : à l'écran, par champ de distance, par capsules ;
- les **reflets d'écran** ;
- la **composition** de ces termes dans la couleur de scène (le terme que l'éclairage direct de `015` attend).

Elle laisse à d'autres specs :

| Sujet | Spec | Frontière |
|-------|------|-----------|
| Éclairage global dynamique par rayons : cache de surface, champs de distance, rassemblage par sondes d'écran, cache de radiance monde, reflets de ce système, rayons matériels, débruitage associé | `P10/022-eclairage-global` (étude `001`) | Rien de cela n'est relu ici. L'éclairage global dynamique **sans** rayons (DEC-138) n'a **aucun équivalent** dans l'app de référence : section 13 et Q-1. |
| Atmosphère, nuages, soleil, table du ciel, brouillard | `024-ombres-ciel-et-image` | Ici : seulement ce que la capture du ciel fait pour la lumière indirecte, et ce que l'app de référence en fait. |
| Éclairage direct, arbre de lumières, interface `AmbientProvider` | `015-eclairage-et-matieres` (`020`, `021`) | Ce sujet fournit le terme indirect ; `015` le lit. |
| Couleur résolue de l'image d'avant | `032-image-temporelle-et-montee-en-resolution` (§3.14) | Ce sujet la lit pour les reflets d'écran. |

**Ce que les specs écrites attendent déjà de ce sujet** (à ne pas contredire) :

- `015` : une fonction d'indirect `(position, normale, vue, rugosité) → { diffus, spéculaire préfiltré }`, un fait de version, la valeur **zéro dite** quand rien ne la fournit, et la possibilité de demander l'image des surfaces. Le même contrat servira à `P10/022`.
- `024` : la lumière du ciel en neuf coefficients par canal et en cube filtré (64 à 256 de côté), capturée **au seuil** seulement, **répartie** en double tampon, sans disque solaire ; un ciel immobile sans coût ; l'éclairage précalculé derrière la même interface (DEC-294).
- `032` : la couleur résolue de l'image d'avant, rendue lisible pour les reflets d'écran.

## 2. Rôle du système

Dans l'app de référence, hors éclairage global dynamique, ce groupe de systèmes :

1. **capture** le ciel (et la scène lointaine) dans un cube, le **filtre** par rugosité et en tire neuf coefficients d'harmoniques ;
2. **capture** des sondes de reflets locales (sphères et boîtes) et les range dans un tableau de cubes commun ;
3. **cuit** hors ligne la lumière statique : cartes de lumière 2D, volume à briques, ombres des lumières stationnaires ;
4. **donne** aux objets mobiles une lumière indirecte lue dans le volume précalculé ou dans un cache interpolé sur le processeur ;
5. **calcule** une occlusion ambiante à l'écran (ou par champ de distance, ou par capsules pour les personnages) ;
6. **trace** des reflets d'écran dans la profondeur hiérarchique, avec la couleur de l'image d'avant ;
7. **rend** un second point de vue par plan de réflexion ;
8. **compose** tout cela dans la couleur de scène : l'occlusion multiplie ce que la passe de base a écrit, les reflets et le ciel s'ajoutent après les lumières ;
9. **fournit** aux autres systèmes (brouillard, translucidité, eau) la lumière du ciel et le volume précalculé.

Le reste du moteur en dépend pour : l'éclairage ambiant de tout le contenu opaque, les reflets de toute surface lisse, l'ambiance du brouillard et des surfaces translucides.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Sky Light | lumière du ciel : source ambiante venue d'un cube capturé | Un seul actif par scène (le dernier activé). |
| Sky Light, mobilité statique / stationnaire / mobile | ciel cuit / ciel capturé avec ombres cuites / ciel capturé recalculable | « Stationnaire » est le défaut du composant. |
| Reflection Capture (sphère, boîte) | sonde de reflets locale à volume d'influence | Cube de 128 de côté par défaut. |
| Planar Reflection | second point de vue en miroir pour un plan | Rendu complet de scène. |
| Lightmap | carte de lumière 2D par maillage | Cuite hors ligne. |
| Volumetric Lightmap | volume d'irradiance précalculé en briques adaptatives | Lu par objets mobiles, brouillard, particules. |
| Indirect Lighting Cache | cache de lumière indirecte des objets mobiles, interpolé sur le processeur | Repli quand le volume à briques manque [à vérifier : cas exact]. |
| Lightmass, GPU Lightmass | bâtisseurs d'éclairage hors ligne (processeur ; carte graphique) | Le second est expérimental. |
| Screen Space Ambient Occlusion (SSAO), GTAO | occlusion ambiante à l'écran, deux méthodes | SSAO par défaut. |
| Distance Field Ambient Occlusion (DFAO) | occlusion de ciel par cônes dans un champ de distance | Pour le ciel mobile seulement. |
| Capsule Shadows | ombres et occlusion par capsules pour les personnages | Direct et indirect. |
| Screen Space Reflections (SSR) | reflets d'écran | Utilisent l'image d'avant. |
| Post Process Volume | volume de réglages d'image par zone | Porte la qualité d'occlusion et de reflets. |
| Scalability | niveaux de qualité du projet (0 à 3 et « Cine ») | Groupes : éclairage global, reflets, post-traitement. |
| Screen Space Global Illumination (SSGI) | éclairage global à l'écran | **Tous ses réglages sont marqués obsolètes en 5.8.** |
| Lumen | éclairage global dynamique par rayons | Hors périmètre (P10). |

## 4. Flux de bout en bout

### 4.1 Une image, sans éclairage global dynamique, avec ciel mobile, occlusion et reflets d'écran

Cas : ciel capturé en temps réel, occlusion SSAO, reflets d'écran, quelques sondes de reflets.

1. **Fil du jeu.** Rien par image pour ce sujet. Il ne marque que les composants « sales » (changement de propriété, ajout, chargement) et fournit des mises à jour de transformation.
2. **Fil de rendu, avant la passe de base.** Les tables du ciel sont calculées (`024`). Puis une **tranche** de la capture du ciel s'exécute : un cycle de 12 états, 2 faces de cube par image pour le ciel puis pour les nuages (16 images par cycle). Le résultat est écrit dans un second cube ; il est échangé à la fin du cycle.
3. **Passe de base.** Elle écrit la couleur de scène. Pour les surfaces à éclairage statique, elle y met la carte de lumière, ou le volume à briques, ou le cache des objets mobiles, plus le ciel stationnaire en harmoniques. Elle ajoute l'émission. **Cette couleur est « supposée être de l'indirect »** (commentaire du code) : aucune lumière directe n'y est encore.
4. **Après la passe de base.** La profondeur hiérarchique est construite. L'occlusion ambiante à l'écran produit une texture d'occlusion : deux passes (une à résolution réduite, une pleine) à la qualité 50 par défaut [à vérifier : répartition exacte des deux passes].
5. **Avant les lumières.** Une passe plein écran **multiplie la couleur de scène** par l'occlusion (mêlée à l'occlusion de la matière par la « fraction statique »). Si le système a une méthode d'éclairage global, elle ajoute aussi l'indirect diffus. Puis : ombres de capsules, puis occlusion par champ de distance utilisée comme ombre indirecte.
6. **Lumières directes** (`015`).
7. **Après les lumières, reflets.**
   a. Le tracé d'écran lance de 1 à 12 rayons par pixel dans la profondeur hiérarchique (8 à 24 pas). Quand un rayon touche, on lit la couleur **de l'image d'avant**, reprojetée par la vitesse du pixel touché.
   b. Un filtre temporel lisse le résultat.
   c. Une passe tuilée sur le processeur graphique combine les plans de réflexion, les reflets d'écran, les sondes de reflets (choisies par la grille de lumières partagée) et le cube du ciel. Elle **ajoute** le tout à la couleur de scène.
8. **Fin d'image.** L'historique de l'anticrénelage temporel est gardé : l'image suivante le lira pour ses reflets d'écran. Les cubes du ciel s'échangent à la fin d'un cycle.

### 4.2 Capture statique du ciel et des sondes (éditeur, chargement)

1. **Fil du jeu.** Un changement marque le composant « sale » : il entre dans une liste statique **globale**, protégée par un verrou. Un ciel à lumière statique n'est pas capturé : le bâtisseur hors ligne fait sa propre capture. L'exception : si le lancer de rayons ou les champs de distance sont permis au projet.
2. **Chaque tick.** Si la liste n'est pas vide, la capture part. Dans l'éditeur, elle **attend** la fin des compilations de shaders, de textures et de maillages asynchrones, et réessaie toutes les 5 secondes si le résultat était incomplet.
3. **Synchronisation.** Une portée de synchronisation du pipeline de commandes de rendu est ouverte ; les mises à jour de fin d'image du monde sont vidées.
4. **Rendu.** Six rendus de scène, un par face, à la résolution du cube (fois un facteur de suréchantillonnage de 1 à 8, 1 par défaut). Sans post-traitement, sans particules, **sans lumière du ciel** (pas de rétroaction). Toutes les surfaces sont rendues **rugueuses au maximum**. Pour le ciel, le **plan proche est le seuil de distance du ciel** (1,5 km par défaut) : seule la géométrie plus lointaine est dessinée. Sous l'horizon, une couleur unie (noire par défaut).
5. **Filtrage.** Réduction en niveaux ; luminosité moyenne lue par le processeur ; neuf séries de passes pour les harmoniques (un cube de 32 de côté par coefficient), lues par le processeur ; une passe de filtrage par niveau et par face.
6. **Fin.** Le composant reçoit harmoniques et luminosité moyenne ; une barrière de fin est posée ; le proxy du rendu est mis à jour.

Pour une sonde de reflets : même mécanisme, une scène rendue par face, puis copie dans le tableau de cubes partagé. Les sondes cuites sont enregistrées avec les données du niveau.

### 4.3 Le chemin « rien ne change »

| Terme | Coût quand rien ne change |
|-------|---------------------------|
| Ciel statique ou stationnaire capturé | Aucun par image. |
| Ciel en capture temps réel | Le cycle de 16 images **tourne sans fin**, sans test de changement. |
| Cartes de lumière, volume à briques | Lecture seule, aucun calcul. |
| Cache des objets mobiles | Travail seulement pour un objet qui a bougé (sauf réglage de débogage). |
| Occlusion à l'écran | Refaite à chaque image. |
| Reflets d'écran | Refaits à chaque image. |
| Plan de réflexion | Une scène complète rendue **à chaque image** (capture chaque image par défaut). |
| Sondes de reflets cuites | Lecture seule. |
| Sondes de reflets en direct | Une capture, puis rien (mode « une fois » par défaut) ; sinon en continu, les plus proches d'abord. |

### 4.4 Erreurs et dégradations

- **Pas de ciel traité et pas de temps réel** : aucun composant de rendu n'est créé ; le terme ambiant du ciel est nul.
- **Cube fourni pas encore compilé** (éditeur) : la capture attend et demande la compilation en priorité.
- **Cube fourni en flottants 32 bits** : la luminance maximale est cherchée ; le cube est remis à l'échelle pour tenir en demi-flottants ; l'échelle inverse est appliquée à la lecture.
- **Plus de sondes que la limite** (341) ou que la mémoire permise (trois quarts de la mémoire graphique, 4 Go au plus par ressource) : les sondes en trop ne sont pas utilisées.
- **Reflets d'écran** : coupés en rendu avant (hors mobile), sans état de vue, sans profondeur hiérarchique, ou si l'intensité du volume est sous 1.
- **Occlusion** : coupée si l'intensité est nulle, le rayon sous 0,1, ou le niveau de post-traitement le plus bas.
- **Téléportation de la caméra** : les sondes en direct hors budget sont retirées **sans fondu** ; trois nouvelles sont rendues d'un coup.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Profondeur, normales, rugosité, albédo de la passe de base | passe de base | image | Aucune image des surfaces séparée ; lecture du tampon de géométrie. |
| entrée | Profondeur hiérarchique | construction de la profondeur | image | Nécessaire aux reflets d'écran et à l'occlusion. |
| entrée | Couleur de l'image d'avant (après anticrénelage), vitesse | anticrénelage temporel | image | Les reflets d'écran en dépendent. |
| entrée | Cube du ciel, harmoniques, luminosité moyenne | capture du ciel | par cycle ou par ordre | Une seule lumière du ciel active. |
| entrée | Sondes de reflets : forme, rayon, boîte, luminosité, cube | tableau de cubes | par capture | Triées ; au plus 341. |
| entrée | Cartes de lumière, volume à briques, échantillons de cache | données cuites du niveau | au chargement | Figées jusqu'au prochain bâtisseur. |
| entrée | Réglages de qualité : projet, niveau de qualité, volume de post-traitement | configuration | à tout moment | Deux boutons indépendants : section 11. |
| sortie | Couleur de scène modifiée (multipliée, puis augmentée) | éclairage direct, translucidité, image finale | image | Trois à quatre passes plein écran. |
| sortie | Texture d'occlusion ambiante | passe de composition, cheveux, brouillard | image | Réutilisée au-delà de la passe qui la lit. |
| sortie | Neuf coefficients du ciel (7 vecteurs empaquetés, convolution diffuse incluse) | base, translucidité, brouillard | par cycle | Empaquetage fait pour évaluer en peu d'instructions. |
| sortie | Cube filtré par rugosité | reflets, translucidité | par cycle | Le niveau lu dépend de la rugosité. |
| sortie | Volume à briques lu par position | objets mobiles, brouillard volumétrique, particules | image | Une indirection puis des lectures 3D. |

## 6. Modèle d'exécution

- **Fil du jeu** : marque les captures « sales », garde la liste globale (verrou), déclenche les captures statiques. Pas de travail par image pour le reste.
- **Fil de rendu** : construit un seul graphe par image. La capture statique, elle, **synchronise** : elle vide les mises à jour du monde et crée ses propres rendus de scène (un par face).
- **Tâches parallèles** : le cache des objets mobiles s'actualise en tâche avec un **verrou** sur la liste des primitives à mettre à jour ; la mise en blocs et le téléversement 3D finissent sur le fil de rendu.
- **Calcul asynchrone** : l'occlusion à l'écran et les reflets d'écran offrent une variante en calcul asynchrone, **éteinte par défaut** (pixels de rastérisation par défaut).
- **Plusieurs cartes graphiques** : la capture du ciel avance **en pas synchronisés**, une seule fois par carte et par image.
- **Ordre dans l'image** : capture du ciel → passe de base → profondeur hiérarchique → occlusion → composition diffuse + occlusion → capsules et champ de distance → lumières → seconde composition → reflets et ciel → translucide.
- **Ce qui ne peut pas être parallèle** : la capture statique (synchrone) ; la lecture par le processeur des harmoniques et de la luminosité (attente de la carte graphique) ; les reflets d'écran contre l'image d'avant (dépendance temporelle).
- **Sur mobile** : une file de lectures GPU renvoie les harmoniques du ciel au processeur, avec un retard [à vérifier : chemin mobile non lu].

## 7. Mémoire

| Ressource | Format et taille | Quand |
|-----------|------------------|-------|
| Cube du ciel (capture temps réel) | cube de 128 par défaut, **11 bits de mantisse**, avec niveaux ; un cube capturé et deux cubes filtrés (double tampon) | tant que le temps réel est actif |
| Cube du ciel (capture statique) | demi-flottants quatre canaux, avec niveaux | par composant |
| Harmoniques du ciel | 28 flottants empaquetés (7 vecteurs) | par ciel |
| Sondes de reflets | tableau de cubes, demi-flottants quatre canaux ; l'alpha porte un masque de ciel ; un seul côté pour **toutes** les sondes | tant que la scène vit |
| Taille d'une sonde (calcul à partir du format lu) | à 128 : environ 1 Mio ; à 2 048 (réglage d'un modèle livré) : environ 256 Mio | par sonde |
| Cartes de lumière | deux textures par maillage (log-couleur ; harmoniques directionnelles), plus occlusion du ciel et masque d'occlusion de la matière | cuites |
| Volume à briques | briques de 4 échantillons plus 1 de bord ; neuf plans de données par brique (ambiant, 6 harmoniques, normale courbée, ombrage direct) ; budget par défaut 30 Mo ; flux par cellule de 32 m | chargé par cellules |
| Cache des objets mobiles | volume 3D de 64 de côté, 3 textures ; bloc de 5 échantillons par objet | tant que le cache est actif |
| Occlusion à l'écran | une texture d'occlusion, plus des niveaux réduits ; demi-résolution pour le champ de distance | par vue |
| Reflets d'écran | couleur d'avant réduite en niveaux (demi-résolution selon la qualité) ; historique propre | par vue |
| Plan de réflexion | cible à 50 % de l'écran par défaut, par plan | par plan, à chaque image |

Indirections sur le chemin chaud : une lecture d'indirection puis des lectures 3D pour le volume à briques ; une table d'indices de sondes par cellule de la grille de lumières ; la capture du ciel a une table d'état par carte graphique.

## 8. Invariants

- **INV-1** Une seule lumière du ciel est active par scène : la dernière activée ; en retirer une réactive la précédente.
- **INV-2** La capture du ciel ne contient ni le disque solaire ni la lumière du ciel elle-même.
- **INV-3** Une scène à éclairage statique ne téléverse jamais les harmoniques de son ciel : le diffus est déjà dans les cartes.
- **INV-4** Les sondes de reflets cuites et en direct s'excluent au niveau du projet : l'un des deux modes est actif, jamais les deux.
- **INV-5** L'occlusion multiplie la couleur de scène **avant** les lumières : tout ce qui y est déjà écrit, y compris l'émission, est assombri.
- **INV-6** Les reflets d'écran lisent toujours l'image d'**avant**, jamais l'image en cours.
- **INV-7** Au plus 341 sondes de reflets ; au plus 2 vues de plan de réflexion ; au plus 4 plages de fondu pour les sondes rafraîchies.
- **INV-8** Un cube a toujours log₂(côté) + 1 niveaux, et la rugosité choisit le niveau par une courbe fixe (échelle 1,2).
- **INV-9** La position de capture du ciel est celle du composant, pas celle de la caméra.
- **INV-10** Qualité effective des reflets d'écran et de l'occlusion = le **minimum** de deux réglages indépendants (projet, volume).

## 9. Cas limites et pièges

- **CL-1 Ciel statique avec éclairage statique.** Le diffus du ciel vit dans les cartes de lumière. Changer le ciel plus tard exige de rebâtir l'éclairage. Un piège : un ciel « statique » posé dans un niveau n'éclaire rien tant qu'on n'a pas bâti.
- **CL-2 Capture au lancement.** Le code dit qu'une capture est une opération lourde qui peut dépasser le délai de certaines plateformes au lancement. Un ciel mobile ou stationnaire est capturé à l'ouverture du niveau.
- **CL-3 Changement de résolution en plein cycle temps réel.** Une cible filtrée noire sert le temps de refaire le cycle (commentaire du code).
- **CL-4 Cube fourni en 32 bits.** La luminance maximale est cherchée sur la carte graphique, avec une attente.
- **CL-5 Plans de réflexion.** La distorsion de normale, le fondu à la distance (60 à 100 cm) et à l'angle (20° à 30°), et le champ de vision élargi sont des réglages par plan. Au-delà de 2 vues (stéréo), les vues en trop sont ignorées.
- **CL-6 Redimensionner le tableau de cubes** (ajout ou retrait de sondes) recopie **tout** le tableau sur la carte graphique avec une table de remappage ; les plages de fondu sont recopiées à part.
- **CL-7 Mélange avec les cartes de lumière.** Pour les surfaces rugueuses (rugosité 0,1 à 0,3), le reflet de sonde se mélange à l'indirect diffus des cartes. Les deux sont réglables (désactiver le mélange, ou ne garder que le noircissement).
- **CL-8 Reflets d'écran sans anticrénelage temporel.** Une texture de vitesse grise est donnée ; une passe temporelle propre à la qualité lisse le bruit.
- **CL-9 Qualité du volume sous 40.** Les reflets d'écran tombent au niveau « bas » (1 rayon, 8 pas, pas de lobe).
- **CL-10 Occlusion et matières Substrate.** Sans éclairage statique, sans éclairage global dynamique et sans cubemap ambiant, la passe de composition de l'occlusion est sautée. Où l'occlusion s'applique alors : [à vérifier].
- **CL-11 Champ de distance.** L'occlusion de ciel par champ de distance exige un ciel **mobile** et des champs de distance générés par maillage ; la distance d'occlusion pèse exponentiellement sur le coût (commentaire du composant).
- **CL-12 Volume à briques au-delà du budget.** Les briques à haute densité les plus éloignées de la géométrie sont écartées d'abord.
- **CL-13 Ciel compensé.** Au niveau d'éclairage global le plus bas, l'occlusion de ciel est coupée ; la configuration livrée **baisse alors l'intensité du ciel à 80 %**.
- **CL-14 Effets et sondes.** Les captures excluent les particules et, par défaut, les fonctions de lumière : ces reflets n'apparaissent pas dans les sondes.

## 10. Coûts observés

Constats de lecture. Aucun chiffre mesuré ici ; le code d'origine range la capture complète en une image parmi les passes lourdes, et ses chiffres ne sont pas repris.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Capture statique : 6 rendus de scène + 9 séries de passes d'harmoniques + filtrage + 2 lectures GPU | thread · I/O (attente carte graphique) · travail inutile | à tout « sale » ; au lancement | résolution du cube, facteur de suréchantillonnage, contenu lointain |
| Capture temps réel du ciel : 16 images de passes, jamais arrêtées | travail inutile | chaque image, sans changement | résolution du cube, nuages |
| Harmoniques du temps réel : 64 échantillons sur un niveau de 16 | travail | par cycle | — |
| Composition de l'occlusion : copie de la couleur de scène entière si le mélange à double source manque | allocation · bande passante | chaque image | pixels |
| 8 axes de permutations sur la passe de composition | permutations | compilation | combinaisons |
| Occlusion à l'écran : 2 passes à qualité 50 | travail | chaque image | pixels, rayon |
| Occlusion par champ de distance : 9 cônes × 10 pas à demi-résolution | travail | chaque image si ciel mobile | pixels, distance max (20 000 cm), objets |
| Ombres de capsules | travail | par personnage | personnages, distance |
| Reflets d'écran : 1 rayon et 16 pas au niveau moyen ; jusqu'à 12 rayons à 12 pas | travail | chaque image | pixels, rayons |
| Réduction de la couleur d'avant en niveaux | travail · bande passante | chaque image si actif | pixels |
| Composition des reflets : une lecture de la grille de lumières partagée par pixel | indirection | chaque image | sondes par cellule |
| Plan de réflexion : un rendu de scène complet | travail inutile | chaque image | plans, pourcentage d'écran |
| Cache des objets mobiles : interrogation d'arbre sur processeur, mise en blocs, téléversement 3D par bloc | thread · verrou · allocation | par objet qui bouge | objets mobiles |
| Tableau de cubes : copie complète au redimensionnement | allocation · bande passante | à l'ajout ou au retrait | sondes × taille² |
| Volume à briques : une indirection + 3 à 9 lectures 3D | indirection | par pixel de surface mobile | pixels |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `LIN-F1` | La capture statique **gèle** le fil de rendu et attend la carte graphique | Rendu de six faces de la scène dans une portée synchrone ; deux lectures GPU (luminosité, harmoniques) ; liste « sale » globale à verrou ; attente des compilations asynchrones | Saccade à l'édition ; capture au lancement qui peut dépasser le délai d'une plateforme (le code le dit) ; aucun budget par image | D15 · D3 | haute |
| `LIN-F2` | La capture temps réel ne regarde jamais si le ciel a changé ; l'échange est brusque | Cycle de 16 images relancé sans fin ; double tampon échangé sans fondu | Travail constant sur ciel immobile ; marche brusque de l'ambiance à l'échange (déjà traité par `024` §3.30, non repris) | D16 | moyenne |
| `LIN-F3` | La lumière du ciel ne voit pas la scène proche, ni de rebond, depuis un seul point | Temps réel : ciel et nuages seulement. Statique : plan proche = seuil de 1,5 km, sans lumière du ciel, surfaces rugueuses ; position du **composant**, pas de la caméra ; **un seul** ciel actif (pile) | Un intérieur, un fond de vallée, un grand monde reçoivent le même ciel ; l'occlusion du proche repose sur d'autres systèmes ; sous l'horizon noir par défaut ; l'intensité doit être baissée à la main (0,8) quand l'occlusion manque | D12 · hors liste | haute |
| `LIN-F4` | Deux boutons de qualité indépendants dont le **minimum** décide ; l'aide ment | Qualité effective des reflets d'écran et de l'occlusion = min(projet, volume) ; le volume vaut 50 par défaut ; l'aide du réglage dit « 0 par défaut » alors que le code met 3, « 1 par défaut » pour le temporel alors que le code met 0, « 1 par défaut » pour le sous-échantillonnage de GTAO alors que le code met 0 | Les niveaux « haut », « épique » et « cinéma » des reflets d'écran et de l'occlusion **ne changent rien** tant qu'on ne relève pas chaque volume (le niveau moyen est le plafond) ; réglages indéchiffrables | hors liste | haute |
| `LIN-F5` | L'indirect s'applique par plusieurs passes plein écran qui relisent et réécrivent la couleur de scène | Occlusion = multiplication de la couleur « supposée indirecte » avant les lumières ; reflets et ciel ajoutés après ; copie de la couleur entière sans mélange double source ; 8 axes de permutations | Bande passante ; ordre fragile (toute lumière écrite avant est assombrie) ; compilation lourde | D6 · hors liste | haute |
| `LIN-F6` | Les reflets d'écran lisent l'image **d'avant** et ne voient que l'écran | Tracé dans la profondeur hiérarchique ; couleur de l'image d'avant reprojetée par la vitesse ; repli brutal sur les sondes ou le ciel quand le rayon sort | Retard d'une image, traînées, reflets absents hors champ, coupure franche à la sortie d'écran ; 1 seul rayon et sans lobe au niveau livré par défaut | hors liste | moyenne |
| `LIN-F7` | Les sondes de reflets : cuites **ou** en direct, un seul côté, un plafond hérité | Mode exclusif à tout le projet ; cube de même côté pour toutes ; 341 hérité d'une limite de tableau de texture d'une ancienne API ; copie complète du tableau au redimensionnement ; six rendus de scène par sonde | Reflets figés qui ne suivent ni la lumière ni l'heure ; mémoire en côté² × sondes (256 Mio par sonde à 2 048) ; saccade à l'ajout | hors liste | haute |
| `LIN-F8` | Un plan de réflexion rend une **seconde scène complète à chaque image** | Capture chaque image par défaut ; plans plats seulement ; 2 vues au plus | Presque un rendu de plus par plan, même quand rien ne bouge | D16 · D7 | haute |
| `LIN-F9` | L'éclairage précalculé est un monde à part, long à bâtir et multiplicateur de permutations | Cartes de lumière à UV uniques par maillage ; données figées jusqu'au prochain bâtisseur ; le bâtisseur matériel est expérimental, éteint par défaut, Windows seulement, avec lancer de rayons matériel ; 13 politiques de carte de lumière dans la passe de base | Itération lente ; Mac sans bâtisseur matériel ; explosion des programmes de la passe de base | D10 · D6 | haute |
| `LIN-F10` | Trois mécanismes pour l'indirect des objets mobiles, dont un pilote CPU par objet | Volume à briques ; cache interpolé sur processeur (octree, blocs de 5, téléversement 3D, verrou) ; échantillon unique | Coût processeur par objet qui bouge ; code en trois variantes | D7 | moyenne |
| `LIN-F11` | L'occlusion de ciel par champ de distance exige des données d'objets et limite la portée | Champs par maillage générés au cuit (réglage de projet) ; 9 cônes × 10 pas ; demi-résolution ; 200 m ; ciel mobile seulement ; mode « statique » éteint par défaut | Qualité et portée limitées ; coûteux à grande distance (le code le dit) ; deux modes d'application | hors liste | moyenne |
| `LIN-F12` | Précision et estimateur incohérents entre les deux captures du ciel | Temps réel : cube à 11 bits de mantisse, emission bornée à 64 512, harmoniques estimées avec 64 échantillons uniformes sur 16×16 ; statique : demi-flottants, 32×32 par coefficient | Le même ciel donne une lumière diffuse un peu différente selon le mode ; bandes dans les ciels lisses | hors liste | basse |
| `LIN-F13` | Valeurs figées | 341 sondes ; 2 vues de plan ; 4 plages de fondu ; 64³ du cache ; 9 cônes ; 12 états ; plan proche des sondes 5 cm ; mip du cube de diffus 32 ; échelle 1,2 | Aucun réglage ne permet de les changer | règle 4 (hors liste) | moyenne |
| `LIN-F14` | Plusieurs travaux d'occlusion pour des cas distincts | Occlusion à l'écran, par champ de distance, par capsules, par ray tracing matériel : quatre voies, quatre réglages | Surface de réglage large, comportements variables | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Éclairage global à l'écran conservé mais obsolète** : tous ses réglages sont marqués obsolètes dans cette version. Raison : historique.
- **Cubemap ambiant de post-traitement** : un cube posé sur le volume s'ajoute comme lumière ambiante par une passe à part. Raison : héritage d'un ancien pipeline ; [à vérifier : détail de la passe].
- **Intensité du ciel baissée à 80 % quand l'occlusion manque** : une rustine d'artiste dans la configuration livrée.
- **Capture sans rebond** : la lumière du ciel est coupée dans la capture pour éviter la rétroaction ; le prix : aucun rebond de la scène lointaine.
- **Mode exclusif des sondes** et **plafond de 341** : un seul chemin de proxy par mode, et une limite d'une ancienne API (LIN-F7).
- **Un bâtisseur matériel expérimental présenté comme voie de cuisson** : éteint par défaut, une seule plateforme.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Un empaquetage du diffus du ciel pensé pour l'évaluation.** Neuf coefficients par canal, convolution cosinus déjà incluse, sept vecteurs : peu d'instructions par pixel.
- **Une capture du ciel jamais d'un bloc en temps réel.** Le cycle de 12 états, le double tampon, la première image complète (une carte noire n'est jamais montrée), le diviseur de résolution des nuages, le même mécanisme pour toutes les cartes graphiques : une bonne base de découpage.
- **Un cube filtré par rugosité avec une courbe de niveau réglée** : la rugosité 0 tombe sur un niveau choisi pour bien employer la résolution.
- **Des sondes de reflets choisies par la grille de lumières partagée**, triées par rayon, avec fondu d'entrée, avec un budget en direct (plus proches d'abord, marge pour ne pas osciller), un rendu en une image au chargement et à la téléportation, et un fondu doux de rafraîchissement : un système de budget propre, nouveau dans cette version.
- **Un mélange des sondes avec les cartes de lumière selon la rugosité** : on évite de compter deux fois l'indirect diffus et on garde les surfaces lisses cohérentes avec les reflets d'écran et de plan.
- **Une occlusion qui ne touche que l'indirect**, avec la « fraction statique », l'occlusion de la matière, l'occlusion spéculaire par intersection de cônes, et un terme à **rebonds multiples** selon l'albédo : l'esprit juste (l'occlusion ne doit pas assombrir le direct).
- **Des reflets d'écran bien outillés** : marche dans la profondeur hiérarchique, échantillonnage d'importance des lobes visibles, reprojection du point touché par sa vitesse, vignette, moyenne pondérée pour limiter les paillettes, classification par tuiles pour sauter les pixels inutiles.
- **Un volume à briques adaptatif** : trois niveaux de détail, une indirection, un budget mémoire avec perte ordonnée (les briques loin de la géométrie partent d'abord), un flux par cellule, un lissage des oscillations des harmoniques.
- **Des vues de débogage** : visualisation des sondes, du volume à briques, de la densité de carte de lumière, du niveau de qualité des reflets d'écran.
- **Une échelle de niveaux de qualité par groupe** (éclairage global, reflets, post-traitement) : l'idée de découper les coûts est bonne ; c'est son lien avec les volumes qui est fautif.

**Ce que l'app de référence n'offre pas pour la lumière indirecte hors rayons** et que DEC-138 et DEC-149 demandent à ce moteur : une lumière indirecte **dynamique sans rayons** (sondes d'irradiance qui suivent la lumière, passes à l'écran), avec ombrage du ciel. L'app de référence n'a, hors rayons ou champs de distance, que de l'indirect cuit, un ciel unique et l'éclairage global à l'écran obsolète. La barre à dépasser n'existe donc pas pour ce point ; l'étude de l'état de l'art (rôle `recherche`) doit la fixer.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** Un seul terme indirect pour l'éclairage : diffus et spéculaire préfiltré, versionné, quelle que soit sa source (ciel, sondes dynamiques, précalculé, rayons plus tard). Ce que `015` lit ne change pas quand on change de source (DEC-294).
- **EX-2** Aucune capture ne gèle l'image. Tout calcul de lumière du ciel ou de sonde a un coût par image **borné, visible et réglable**, et le résultat neuf se **fond** avec l'ancien.
- **EX-3** Un ciel immobile ne coûte rien ; un ciel qui change se recalcule au seuil et en tranches (DEC-326, DEC-331).
- **EX-4** La capture du ciel suit la zone du joueur : elle ne dépend pas d'un seul point fixe, et plusieurs ciels ou zones (intérieur, vallée) peuvent coexister sans saut.
- **EX-5** L'occlusion ne s'applique qu'à l'indirect, jamais à l'éclairage direct ni à l'émission. L'occlusion de la matière et l'occlusion spéculaire cohérente en font partie.
- **EX-6** Les reflets suivent un ordre de repli **dit** (écran, puis sonde locale, puis ciel) avec une confiance par pixel, sans saut visible entre sources.
- **EX-7** Les reflets d'écran lisent la couleur résolue d'avant fournie par `032`, avec correction de pré-exposition, et rejettent l'historique à la téléportation, à la coupure de caméra et aux objets sans vitesse connue.
- **EX-8** Sondes cuites et sondes en direct **cohabitent** par la même interface ; une sonde porte son mode (DEC-294).
- **EX-9** Aucune borne figée (nombre de sondes, vues de plan, dimension du cache, cônes, états de découpage) : chaque borne est un réglage déclaré ou une valeur lue sur l'appareil, avec un défaut.
- **EX-10** Le coût de chaque terme (ciel, sondes, occlusion, reflets) se lit par commande et en vue de débogage, et un budget de temps de carte peut abaisser la qualité dans un ordre dit.
- **EX-11** Sans ciel ni sonde, le terme indirect est **zéro, dit** ; aucune ambiance en dur.
- **EX-12** Scène immobile = quasi aucun travail par image pour les termes qui ne dépendent pas de la caméra ; ceux qui en dépendent (occlusion, reflets d'écran) le déclarent et sautent leur travail quand la vue ne bouge pas, si la qualité le permet.
- **EX-13** Un seul estimateur et une seule précision pour les harmoniques du ciel, quel que soit le mode de capture.
- **EX-14** Le choix du chemin est lu au démarrage ; tous les chemins sont écrits ; aucun n'exige un trait de machine (DEC-142, DEC-148).
- **EX-15** Un objet mobile reçoit son indirect par un seul mécanisme, sans pilote processeur par objet.
- **EX-16** Chaque action et état de la section 16 est une commande enregistrée et un réglage déclaré (règles 3 et 4).

### Questions

- **Q-1** Que fait ce chantier pour l'indirect **dynamique sans rayons** (DEC-138), puisque l'app de référence n'a pas d'équivalent ? Quelle représentation de sondes, quelle fréquence de mise à jour, quelle fuite de lumière acceptée ?
- **Q-2** Le champ de distance est construit par `P10/022` (DEC-349). Ce chantier, qui arrive avant, fait-il une occlusion de ciel **sans** champ de distance, ou construit-il un champ à lui ?
- **Q-3** Les reflets d'écran lisent-ils la couleur résolue d'**avant** (`032`), ou une couleur de l'image en cours déjà éclairée par le direct ? Quel retard accepte-t-on ?
- **Q-4** Les sondes de reflets : cuites et en direct dans le même niveau, avec quelle règle de priorité et de fondu entre elles ?
- **Q-5** Les plans de réflexion restent-ils un point de vue supplémentaire du graphe (`014`, `012`), avec quel budget, ou sont-ils remplacés ?
- **Q-6** Comment cuit-on l'éclairage précalculé **avant** les rayons de `P10` (DEC-294) ? Qui produit les données : un outil hors ligne, le même code de sondes poussé à la convergence, un import ?
- **Q-7** Où vit la **capture du ciel** par rapport à la caméra : un cube par zone, un cube qui suit la caméra, un cube par vue ? Que se passe-t-il pour deux vues d'un même monde (éditeur, joueur, capture) ?
- **Q-8** Quelle précision de stockage et quel estimateur d'harmoniques pour un ciel avec soleil fort ? Comment sait-on que le diffus reste juste (comparaison avec une référence hors temps réel) ?
- **Q-9** L'occlusion à l'écran : une méthode ou deux ? À quelle résolution, avec quel nombre de niveaux, avec quel rôle de l'historique temporel ?
- **Q-10** Veut-on un équivalent des ombres de capsules pour les personnages, ou l'occlusion de ciel des sondes et l'occlusion à l'écran suffisent-elles ?
- **Q-11** Où se **compose** l'indirect : dans la passe de lumière de `015` (une seule écriture) ou en passes à part ? Que devient la copie de la couleur de scène ?
- **Q-12** Quels sont les deux boutons de qualité (niveau et volume) et comment le design évite que l'un plafonne l'autre sans le dire ?

## 15. Limites de cette spec

- **Non lu :** le bâtisseur CPU (Lightmass : algorithme, durée, plateformes), le format exact du vecteur ambiant du volume à briques, l'empaquetage des UV de carte de lumière, les shaders d'occlusion (SSAO, GTAO, champ de distance, capsules), de composition tuilée, de parallaxe des sondes, d'occlusion spéculaire du ciel, les chemins mobiles, le lancer de rayons matériel du ciel et de l'occlusion, le cubemap ambiant, le volume d'éclairage de la translucidité, le corps du budget des sondes en direct. Détail dans la trace de lecture locale.
- **Incertain :** le cas exact où le cache des objets mobiles sert encore à côté du volume à briques ; l'effet de la passe de composition sautée avec Substrate ; la valeur initiale du réglage de projet des champs de distance générés ; le comportement des ciels capturés dans un jeu cuit (données du niveau ou recapture).
- **Valeurs par défaut :** quand le code et la configuration livrée diffèrent, c'est la **configuration livrée qui l'emporte** (réglage de qualité, modèle de projet) ; le **code** donne le défaut en son absence. Exemples : méthode d'éclairage global *aucune* et reflets d'écran en code ; Lumen dans les modèles « troisième personne » ; éclairage statique **permis** en code, **interdit** dans les modèles courants.
- **Tension entre specs écrites :** `032` dit que la couleur résolue d'avant est lue par les reflets d'écran « de la lumière indirecte (P10) », alors que ce sujet est en P3 ; `015` dit « P3 puis P10 ». À aligner dans `032` par le design.
- **Brevets :** non vérifiés ici. Les techniques de sondes d'irradiance, de cache de radiance et de réservoirs sont traitées par `P10/022/002` ; DEC-149 écarte les réservoirs. Une revue des brevets de sondes est à faire avant le design (section 14, Q-1).
- **Doublon avec `024/001` (§4.5, §4.12) :** cette étude ne reprend pas la capture temps réel ni la configuration d'occlusion déjà décrites ; elle ajoute la capture statique, les harmoniques, les sondes de reflets, le précalculé, l'ordre de composition et les défauts.

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|-------------------------------|:---:|----------|
| Recapturer les ciels mobiles et stationnaires | action | console | oui | Aide au débogage. |
| Recapturer à chaque image (débogage) | réglage | console | oui | |
| Marquer un ciel « sale » | action | code seulement (changement de propriété ou méthode du composant) | partiel | Pas de commande directe. |
| Régler intensité, couleur, source, résolution, seuil de distance, hémisphère du ciel | réglage | éditeur, script (propriétés) | partiel | Aucune commande console par propriété. |
| Activer la capture temps réel | réglage | éditeur, script, réglage de projet | partiel | |
| Multiplicateur d'intensité du ciel par qualité | réglage | console, configuration de qualité | oui | La rustine à 0,8. |
| Cube fourni, angle, fondu entre deux cubes | action | script | partiel | |
| Découpage de la capture temps réel : activer, faces par image, résolution, diviseur des nuages | réglage | console | oui | |
| Bâtir l'éclairage et les sondes de reflets | action | éditeur ; ligne de commande du bâtisseur [à vérifier] | partiel | |
| Rafraîchir une sonde en direct (vite, avec fondu) | action | script | partiel | |
| Mode des sondes (cuites ou en direct) | réglage | console, projet | oui | Exclusif au projet. |
| Budget des sondes en direct : nombre, marge, fondu, téléportation, plages de fondu | réglage | console | oui | |
| Résolution des sondes | réglage | éditeur (projet), console | partiel | Demande une recapture. |
| Réglages du bâtisseur (rebonds, qualité, cellule de détail, mémoire de briques) | réglage | éditeur (paramètres du monde) | non | |
| Qualité d'éclairage global, de reflets, de post-traitement | réglage | éditeur (projet), console, configuration | oui | Deux boutons : LIN-F4. |
| Méthode d'occlusion (SSAO, GTAO) et ses paramètres | réglage | console, volume de post-traitement | oui | |
| Intensité, rayon, puissance, qualité de l'occlusion par volume | réglage | éditeur, script | partiel | |
| Reflets d'écran : qualité, demi-résolution, passe temporelle, tuiles | réglage | console, volume | oui | |
| Visualisation des reflets d'écran, des sondes, du volume à briques, de la densité de carte de lumière | lecture | éditeur, console | partiel | |
| Plan de réflexion : pourcentage d'écran, distorsion, fondu | réglage | éditeur, script | partiel | |
| Éclairage statique permis ou non | réglage | projet (lecture seule à l'exécution) | non | Recompile les shaders. |
| Capture du ciel en cours, statut (éditeur seulement) | lecture | éditeur seulement | non | Aucune lecture hors éditeur. |
| Coût GPU des passes | lecture | console (statistiques) | oui | |

**Valeurs figées dans le code, qui gênent** (règle 4) : 341 sondes ; 2 vues de plan de réflexion ; 4 plages de fondu ; cache de 64³ ; 12 états de capture ; neuf coefficients ; 9 cônes et 10 pas du champ de distance ; plan proche des sondes à 5 cm ; cube de 32 de côté pour les harmoniques ; courbe de niveau des cubes ; temporisation de 5 s des captures incomplètes de l'éditeur.
