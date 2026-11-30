# Spec — Interface utilisateur en jeu

| | |
|---|---|
| **Chantier** | P3b |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 ; § 17 ajoutée le 2026-11-30 (DEC-276, DEC-277) |
| **Modules UE parcourus** | Slate, SlateCore, SlateRHIRenderer, UMG, Engine (couche de jeu du viewport, HUD classique, viewport de jeu), Launch (ordre de la boucle) ; § 17 (30 novembre 2026) : ApplicationCore (couche application de la plateforme : Windows, Mac, Linux ; accessibilité ; méthodes de saisie ; presse-papiers), InputCore, AppFramework (sélecteur de couleur), Editor (copie d'acteurs seulement) ; AdvancedWidgets non lu |
| **Design associé** | `docs/design/interface-de-jeu.md` |

## 1. Périmètre

Cette spec décrit l'interface utilisateur affichée par un jeu (menus, HUD, panneaux, listes, textes, barres) depuis sa description jusqu'aux pixels, et depuis l'entrée du joueur jusqu'au bouton activé. Elle couvre :

- le modèle d'arbre de widgets et le lien entre la couche de description des interfaces de jeu (UMG) et le cadre d'interface sous-jacent (Slate) ;
- la mise en page, le dessin, le regroupement en lots, les tampons de sommets, le coût par frame ;
- les mécanismes d'invalidation (ne pas tout recalculer) et leur état par défaut ;
- le texte (polices, atlas de glyphes, mise en forme, texte riche) ;
- la liaison avec le jeu (propriétés liées, événements, animations d'interface) ;
- le routage du pointeur et du clavier, le focus, la navigation à la manette ;
- l'interface placée dans le monde 3D ;
- les threads, la mise à l'échelle selon la résolution, les zones sûres, la localisation ;
- le coût d'un écran immobile.

Hors périmètre, couvert ailleurs : l'éditeur (`editeur`), le trajet de l'entrée avant Slate et la présentation (`presentation-et-latence`), le script et le code de jeu (`script-et-code-de-jeu`), la RHI et le graphe de rendu (`rhi`, `render-graph`). L'animation de squelettes et l'audio ne sont pas traités ici : cette spec ne couvre que l'interface en jeu. Les consoles, mobiles, XR, Direct3D 11 et OpenGL sont ignorés. Les widgets avancés (module AdvancedWidgets) n'ont pas été lus.

Demande du mainteneur : l'interface doit être ce qu'il y a de plus performant et de moins gourmand sur un ordinateur. Cette spec chiffre donc, autant que la lecture le permet, ce que coûte l'interface par frame et par élément, et ce qui est refait quand rien ne change.

## 2. Rôle du système

Pour le jeu, l'interface en jeu :

1. décrit des écrans sous forme d'un arbre de widgets, instanciés à partir d'assets de la couche de description (UMG), eux-mêmes dérivés d'objets du graphe d'objets du moteur ;
2. traduit chaque widget UMG en un ou plusieurs widgets Slate, qui portent la mise en page, le dessin et les entrées ;
3. mesure et arrange l'arbre (tailles souhaitées puis placement), selon la résolution, l'échelle DPI, la zone sûre et la direction d'écriture ;
4. produit à chaque frame des éléments à dessiner (rectangles, bordures, textes formés, lignes), les regroupe en lots, génère les sommets et envoie le tout au GPU, par-dessus l'image de la scène ;
5. route les entrées pointeur, clavier, manette vers les widgets (survol, clic, glisser, focus, navigation) et rend la main au jeu quand l'interface ne consomme pas l'entrée ;
6. lie l'interface au jeu : propriétés liées lues par l'interface, événements diffusés vers le jeu, animations d'interface ;
7. gère le texte : polices, rastérisation des glyphes dans des atlas, formage, texte riche, localisation ;
8. permet de placer une interface dans le monde 3D, rendue dans une texture affichée sur un maillage ;
9. offre quelques mécanismes de réduction du travail (invalidation globale, boîte d'invalidation, boîte de rétention).

Dépendances du reste du moteur : la boucle de frame (qui appelle l'interface à un point précis), le système d'objets et son ramasse-miettes (qui garde en vie les widgets et les ressources), le rendu (qui exécute la passe d'interface sur la cible finale), le système d'entrées (qui la nourrit).

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Slate | cadre d'interface de bas niveau, arbre de widgets C++, mise en page, dessin, entrées | partagé avec l'éditeur |
| UMG | couche de description et d'instanciation des interfaces de jeu, widgets en objets du moteur | construit des widgets Slate |
| Widget (Slate) | nœud de l'arbre d'interface : mesure, arrange, peint, reçoit des événements | un par élément visuel |
| Widget UMG | objet du moteur décrivant un widget, avec propriétés exposées au script | un par widget Slate construit, plus un objet utilisateur par écran |
| Widget utilisateur (User Widget) | écran composé : arbre de widgets, animations, événements, tick | enveloppé par un widget Slate qui le garde en vie |
| Prepass | passe qui calcule et met en cache la taille souhaitée de chaque widget, des feuilles vers la racine | |
| Arrangement | placement des enfants dans l'espace alloué | fait pendant la peinture, pas dans une passe séparée |
| Chemin lent / chemin rapide (Fast Path) | repaint complet de l'arbre / mise à jour des seuls widgets invalidés | le chemin rapide existe par racine d'invalidation |
| Invalidation globale (Global Invalidation) | mode où la fenêtre entière est une racine d'invalidation | désactivée par défaut dans la version lue |
| Boîte d'invalidation (Invalidation Box) | racine d'invalidation locale pour un sous-arbre | ne fonctionne que si l'invalidation globale est désactivée |
| Boîte de rétention (Retainer Box) | rend un sous-arbre dans une texture et réaffiche la texture | cadence réglable par phase |
| Widget volatil | widget redessiné à chaque frame, jamais mis en cache | résulte d'une liaison de type délégué ou d'un forçage |
| Attribut lié | valeur d'un widget lue par un délégué à chaque frame au lieu d'être poussée | invalide le widget quand la valeur change |
| Lot (batch) | ensemble d'éléments dessinables en un seul appel de dessin | même couche, ressource, shader, découpe, effets |
| Atlas | grande texture regroupant plusieurs petites images ou glyphes | atlas de brosses, atlas de polices |
| Grille de hit-test | grille de cellules qui associe positions et widgets pour l'entrée | remplie pendant la peinture |
| Widget Component | composant de scène affichant un widget dans le monde via une texture | |
| HUD classique | dessin immédiat à chaque frame sur un canevas | ancien mécanisme, coexiste |

## 4. Flux de bout en bout

### Flux A. Une frame d'interface, écran immobile, configuration par défaut du moteur

Constat préalable lu : dans la version lue, l'invalidation globale est désactivée par défaut et aucun réglage de configuration du moteur ne l'active ; un projet peut l'activer [à vérifier : modèles de projet non lus]. Le chemin décrit ci-dessous est donc celui d'un jeu non réglé.

1. La boucle moteur exécute d'abord le monde (tick de jeu). Puis elle traite les opérations d'interface mises en file pendant ce tick (changements de focus demandés par le jeu), puis fait avancer la partie plateforme et entrées de Slate : curseur, infobulles, déplacement de curseur synthétique, gestes. Puis elle fait avancer le temps et les widgets (thread de jeu, sous un verrou global du tick de Slate).
2. Avant la peinture, un abonné de pré-tick fait avancer les animations d'interface des widgets utilisateurs (leur place dans l'ordre de la frame est décrite en § 6 ; le détail de l'évaluation d'une animation n'a pas été lu au-delà de son coût en § 10 [à vérifier]). Slate ne s'endort jamais en jeu : le sommeil est désactivé par défaut en jeu et le viewport est toujours actif.
3. Prepass de chaque fenêtre visible : sans invalidation globale, la fenêtre refait le prepass de tout son arbre à chaque frame. Chaque widget lit ses attributs liés, puis calcule sa taille souhaitée, de façon récursive. Les widgets masqués par « réduit » sont sautés mais marqués pour être remesurés à leur retour.
4. Un tampon de dessin est pris parmi trois ; si tous sont encore utilisés par le rendu, le thread de jeu vide la file de rendu et attend.
5. Peinture de chaque fenêtre, sous un verrou qui protège les ressources de rendu pendant toute la peinture : pour chaque widget visible, calcul des règles de découpe, exécution du tick et des timers actifs s'il y en a, écriture d'un état persistant (deux géométries, style, découpe, référence au parent), inscription dans la grille de hit-test, puis appel de la peinture du widget. Les panneaux arrangent leurs enfants dans cet appel, puis peignent chaque enfant non coupé. Chaque widget feuille ajoute ses éléments à des tableaux par type.
6. Peinture des curseurs logiciels et du glisser-déposer sans fenêtre.
7. Regroupement, sur le thread de jeu : pour chaque type d'élément, génération des sommets et indices (quatre sommets et six indices pour un rectangle ; une bordure et un rectangle étiré à neuf coupes en génèrent plus ; un texte génère un rectangle par glyphe après lookup dans le cache de formage et les atlas de polices), création de lots en fusionnant les éléments voisins compatibles. La fusion finale (tri stable par couche, fusion des lots compatibles, recopie des sommets et indices dans deux tableaux uniques) part dans une tâche sur un thread de travail.
8. Le cache de polices est mis à jour (nouveaux glyphes envoyés aux atlas), puis une commande est mise en file vers le thread de rendu avec la liste des fenêtres.
9. Thread de rendu : un graphe de passes est construit ; les tableaux de sommets et d'indices sont copiés dans des tampons GPU volatils créés pour la frame (même quand rien n'a changé) ; une passe dessine tous les lots dans l'ordre : états de découpe (scissor, pochoir), état de mélange, shader, un appel de dessin indexé par lot ; présentation. Le tampon de dessin est rendu à Slate une fois les tâches asynchrones du graphe terminées.
10. Après la peinture, un second abonné fait vider les animations restantes en fin de frame.

Ce flux ne dépend pas de ce qui a changé : une frame sans aucun changement exécute les mêmes dix étapes que une frame de transition d'écran.

### Flux B. Un clic de souris jusqu'au bouton

1. Le système d'exploitation émet un événement ; la couche plateforme le convertit et l'envoie à Slate (trajet détaillé dans `presentation-et-latence`).
2. Slate note l'heure d'interaction, donne la première chance aux pré-processeurs d'entrée, puis cherche le chemin de widgets : s'il y a capture, c'est le chemin du capteur ; sinon la grille de hit-test de la fenêtre sous le curseur donne la liste des widgets touchés, dans l'ordre de dessin, construite pendant la peinture précédente.
3. L'événement est d'abord descendu par un routage « aperçu » (du plus extérieur au plus intérieur), puis remonté en « bulle » (du feuille vers la racine) jusqu'à ce qu'un widget réponde « traité ».
4. Un bouton passe à l'état pressé et demande la capture de la souris ; au relâchement, s'il est encore survolé, il exécute son rappel. Le widget UMG correspondant diffuse alors un événement multicast ; c'est du code du jeu (script ou natif) sur le thread de jeu.
5. Si aucun widget ne traite l'événement, il arrive au viewport de jeu puis au contrôleur du joueur (voir `presentation-et-latence`). Si personne n'a le focus clavier, la feuille la plus profonde qui accepte le focus le prend.
6. À chaque frame, un déplacement de curseur synthétique est (re)généré sans mouvement réel, pour que l'interface réagisse aux changements de disposition : il refait un hit-test, envoie entrées et sorties de survol, et interroge la forme du curseur.

### Flux C. Un changement local quand l'invalidation globale est activée

1. Un setter invalide le widget avec une raison (disposition, peinture, volatilité, ordre des enfants, transformation, visibilité, inscription d'attribut).
2. L'invalidation est mise dans l'un de trois tas triés par ordre d'indice. Le travail est fait au prochain prepass de la fenêtre.
3. Dans l'ordre : traitement des changements d'ordre d'enfants et d'inscription d'attributs ; lecture de tous les attributs liés des widgets non masqués (une boucle sur la liste des widgets qui ont au moins un attribut lié) ; ajout au traitement de tous les widgets volatils, avec tick ou timers actifs ; prepass partiel (des parents vers les enfants, en sautant les sous-arbres déjà remesurés) ; mise à jour finale dans l'ordre inverse.
4. Une invalidation de disposition remesure le widget. Si sa taille souhaitée a changé, le parent est invalidé à son tour. Si on arrive à la racine d'invalidation, toute la racine repasse par le chemin lent : liste de widgets reconstruite, tout est repeint.
5. Seuls les widgets marqués sont repeints ; leurs éléments sont ajoutés à leurs listes en cache.
6. Le regroupement ajoute à chaque frame tous les lots mis en cache (recopiés), plus les lots des listes qui ont changé, puis la fusion refait un tri et une recopie des sommets (voir § 10).

### Flux D. Interface dans le monde

Seul un cas limite est détaillé (§ 9, CL-16 : extinction du composant quand le widget devient invisible) ; le dessin dans la fenêtre virtuelle et le routage des entrées vers elle n'ont pas été lus au-delà de ce résumé [à vérifier]. En bref : un composant de scène a une fenêtre virtuelle Slate ; à chaque tick (par défaut, toujours) et si son composant a été rendu récemment, il peint la fenêtre virtuelle complètement dans une liste de dessin propre et met en file un rendu dans une texture ; la texture est lue par le matériau du maillage.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | événements pointeur, clavier, manette convertis par la plateforme | système d'entrées / plateforme | par événement + un déplacement synthétique quasi chaque frame | traités sur le thread de jeu |
| entrée | assets d'écrans (arbre de widgets, animations, liaisons) | chargement d'assets | à la création d'un écran | l'instance est une copie de l'arbre modèle |
| entrée | ajout / retrait d'un écran au viewport, ordre en profondeur, ancrage | jeu (script ou natif) | à la demande | un écran = un canevas plein écran |
| entrée | propriétés liées, événements, appels de setters | jeu | liaisons : chaque frame ; setters : à la demande | |
| entrée | taille du viewport, échelle DPI, zone sûre, culture | fenêtrage, réglages, localisation | à chaque frame (échelle), sur événement (culture) | |
| sortie | événements de clic, survol, changement de valeur, focus, navigation | jeu (délégués multicast) | par événement | |
| sortie | éléments, sommets, indices, lots, appels de dessin | rendu (thread de rendu) | chaque frame de fenêtre visible | par-dessus l'image de la scène |
| sortie | texture d'interface monde | matériaux, rendu de scène | par tick du composant | |
| sortie | consommation (« traité ») de l'entrée | système d'entrées, contrôleur du joueur | par événement | décide si le jeu reçoit l'entrée |
| sortie | forme du curseur, infobulle | plateforme | chaque frame | |

Constat sur ce que les autres systèmes attendent de l'interface dans Unreal : le chargement lui fournit des arbres de widgets décrits comme assets ; le jeu y ajoute des écrans, y écrit des valeurs et reçoit des événements par délégués ; le système d'entrées lui confie les entrées pointeur, clavier et manette, avec focus et navigation, et lui demande si elles ont été consommées ; le fenêtrage et les réglages lui donnent taille, échelle DPI, zone sûre et culture ; le rendu reçoit d'elle les éléments à dessiner par-dessus la scène, et les matériaux une texture quand l'interface vit dans le monde. En sens inverse, l'interface ne rend visibles ni son arbre ni ses coûts à un outil externe autrement que par des outils d'éditeur et des compteurs de développement `[à vérifier]`.

## 6. Modèle d'exécution

**Threads.**
- Thread de jeu : toute la partie interface sauf la fusion de lots et le rendu. Cela comprend le tick de Slate sous verrou, le prepass, la peinture avec le tick et les timers des widgets, la grille de hit-test, le routage des entrées, les rappels vers le jeu, le regroupement d'éléments en lots et la génération des sommets, la mise à jour des atlas de polices, la rastérisation des glyphes (synchrone), les animations d'interface (au pré-tick et en fin de frame), le tick des composants de widget monde, le HUD classique.
- Un thread de travail : la tâche de fusion des lots d'une fenêtre. Le thread de rendu attend sa fin avant de lire les tableaux.
- Thread de rendu : une seule commande par frame pour toutes les fenêtres, construisant un graphe de passes avec préparation et exécution parallèles autorisées. Pour les cibles texture (monde, rétention), une commande de plus par mise à jour.
- Un thread de chargement ou de génération de ressources contourne le thread de jeu en prenant le verrou des ressources de rendu : celui-ci est tenu par le thread de jeu pendant toute la peinture et le regroupement de la fenêtre.

**Propriété des données.**
- L'arbre de widgets, l'état persistant, la grille de hit-test et les tableaux d'éléments appartiennent au thread de jeu. Le rendu ne voit que les tableaux de sommets, d'indices, et la liste des lots.
- Trois tampons de dessin tournent en rotation. Chaque tampon, tant qu'il est verrouillé, signale au ramasse-miettes les objets qu'il référence (matériaux, textures, polices) sous un verrou dédié.
- Les objets de jeu liés (propriétés, fonctions) sont lus sur le thread de jeu pendant le prepass et la peinture.

**Ordre dans une frame.** Monde → opérations d'interface en file → plateforme et entrées Slate → pré-tick (animations) → prepass → peinture → regroupement → mise à jour des polices → commande de rendu → post-tick (animations restantes). Les widgets Tick à l'intérieur de la peinture, donc la géométrie qu'ils voient date du dernier arrangement, et un changement qu'ils provoquent s'applique à la frame suivante.

**Parallélisme.** Il n'y en a pas dans le prepass, la peinture ni la grille de hit-test. Une frame d'interface est un bloc séquentiel sur le thread de jeu, plus une tâche et la commande de rendu.

## 7. Mémoire

- **Triple arbre.** Un écran UMG existe en objets du moteur (un par widget, copiés de l'arbre modèle à chaque création : propriétés, délégués, table des champs de la classe parcourue pour relier chaque widget à son nom) et en widgets Slate (créés une fois, au premier accès). Un écran utilisateur ajoute un widget enveloppe qui garde l'objet vivant pour le ramasse-miettes. Les deux arbres se référencent mutuellement.
- **Par widget Slate.** Grand objet à compter par octets : indicateurs, attributs, état persistant (deux géométries, rectangle de découpe, style de couleur, option de découpe, référence faible au parent), liste de métadonnées, références partagées avec compteurs atomiques (chaque widget en mémorise une vers son parent à chaque peinture, ce qui coûte une incrémentation atomique de plus). Quand l'invalidation globale est utilisée, chaque widget a aussi une entrée de 32 octets dans la liste de suivi plus des index pour ses attributs liés.
- **Par frame.** Les listes d'éléments sont des tableaux par type (rectangles, bordures, textes, textes formés, lignes, splines, dégradés, viewport, matériaux, personnalisés) réutilisés d'une frame à l'autre via un pool de listes par fenêtre, mais dont le contenu est refait. Chaque texte « simple » copie sa chaîne. Les tableaux de sommets et d'indices des lots sont reconstruits ; ceux de la fusion sont regroupés en deux tableaux uniques. Les enfants arrangés d'un panneau sont dans un tableau à stockage en ligne de quatre éléments : au-delà, c'est une allocation dans le tas à chaque peinture du panneau.
- **Sommet.** Un sommet Slate occupe de l'ordre de la quarantaine d'octets : quatre flottants de texture, deux flottants de texture matériau, position, deux couleurs, taille en pixels. Un rectangle simple = quatre sommets + six indices ; un rectangle étiré à neuf coupes = seize sommets ; un glyphe = quatre sommets.
- **Atlas.** Images de brosses petites (jusqu'à 256 × 256 pour les images du jeu, hors mosaïque) dans des atlas de 1024 × 1024 en jeu (2048 dans l'éditeur). Polices : atlas alpha 1024, couleur 512, distance signée 1024 (valeurs lues dans la configuration du moteur ; le code retient 512 en jeu si la configuration ne dit rien). Texture d'un widget image UMG en objet : ressource propre, pas atlasée.
- **Cible monde.** Un composant de widget monde crée une cible de rendu de la taille demandée (500 × 500 par défaut), une par composant.
- **Caches de texte.** Cache de séquences de glyphes formés par disposition de texte, clé : plage, échelle, contexte de texte, police ; cache de largeur de mesure.

## 8. Invariants

- INV-1 : l'arbre Slate et la grille de hit-test d'une fenêtre ne sont lus ni écrits que sur le thread de jeu.
- INV-2 : un widget n'a de taille souhaitée valide qu'après un prepass sur son sous-arbre ; l'arrangement ne s'exécute qu'avec des tailles souhaitées à jour.
- INV-3 : l'ordre de dessin est celui des numéros de couche, puis de l'ordre de peinture ; les lots ne sont fusionnés qu'à l'intérieur d'une même couche.
- INV-4 : l'ordre de hit-test suit l'ordre de dessin : la grille est remplie en peignant et lue à la prochaine entrée, donc la cible d'un clic est celle de la frame précédente.
- INV-5 : une invalidation d'ordre d'enfants ou d'inscription d'attributs se traite avant les lectures d'attributs ; pendant la lecture des attributs, seules certaines raisons d'invalidation sont permises, sinon la boucle ne se termine pas.
- INV-6 : tout widget volatil et tout widget avec tick ou timer actif est traité à chaque frame, jamais mis en cache.
- INV-7 : quand l'invalidation globale est active, une boîte d'invalidation ne met rien en cache (ses règles sont exclusives).
- INV-8 : un widget UMG ne tick que si sa classe exige un tick natif, a un tick script, a des actions latentes, des animations actives ou une extension qui le demande ; sinon il est sorti du tick.
- INV-9 : les rappels d'entrée des widgets (clic, survol, focus) s'exécutent sur le thread de jeu, dans le traitement des entrées, jamais à l'intérieur de la peinture d'un widget (sauf la synthèse de curseur, qui est un traitement d'entrée).
- INV-10 : les ressources de rendu (textures, matériaux) référencées par les éléments ne sont pas détruites tant que le tampon de dessin qui les cite est verrouillé.

## 9. Cas limites et pièges

- CL-1 **Invalidation de disposition qui remonte jusqu'à la racine.** Si la taille d'un enfant direct de la racine d'invalidation change, toute la racine repasse en chemin lent : liste reconstruite, repeinture totale, caches vidés. Un petit changement de taille d'un widget haut placé coûte donc autant qu'un changement d'écran entier.
- CL-2 **Survol de bouton.** Les attributs « survolé » et « activé » des boutons invalident la disposition et la peinture. Un simple passage de souris fait remesurer le bouton et son sous-arbre, et remonte au parent si la taille souhaitée a bougé (par exemple marge différente à l'état pressé).
- CL-3 **Deux mécanismes de cache exclusifs.** La boîte d'invalidation ne cache rien si l'invalidation globale est active ; elle ne marche qu'avec le mode global désactivé. Les deux ne se combinent pas, et le mode actif dépend d'un réglage global, pas du widget.
- CL-4 **Mode global activé : les widgets volatils annulent le cache autour d'eux.** Un widget dont une valeur est liée par un simple délégué (ancien type d'attribut, non inscrit) doit déclarer sa volatilité à la main ; sinon il n'est pas repeint. Texte riche et zone de saisie sont volatils dès qu'une de leurs propriétés est liée.
- CL-5 **Liaisons de propriété de la couche de description.** Chaque liaison est une fonction du jeu appelée à chaque frame (une fois par widget et par propriété liée, plus pour la visibilité et l'état d'activation). Une liaison sur un widget présent dans une liste de cent entrées est exécutée cent fois par frame. Le coût de chaque appel se mesure en exécution de script (§ 10).
- CL-6 **Texte lié.** Même quand le texte lié ne change pas, le texte est relu et comparé (identité puis égalité de chaîne) à chaque prepass ; en mode non global, c'est chaque frame pour chaque bloc de texte.
- CL-7 **Premier affichage d'un glyphe.** Un glyphe absent est rastérisé sur le thread de jeu, dans la peinture/regroupement, puis envoyé dans l'atlas. Un écran qui affiche beaucoup de nouveau texte (changement de langue, première apparition d'une police, grand nom de joueur) cause des accrocs.
- CL-8 **Atlas de polices plein.** Quand un atlas déborde, le cache est soit agrandi (dans une fenêtre de frames), soit vidé entièrement : tout l'interface est invalidé, tout est re-rastérisé. Un cas typique : texte en caractères asiatiques à plusieurs tailles.
- CL-9 **Changement de langue ou de données de localisation.** Un changement de révision des textes localisés invalide tous les widgets de toutes les fenêtres.
- CL-10 **Tick de widget, ordre.** Le tick d'un widget s'exécute dans sa peinture, après le prepass : une propriété modifiée en tick n'est visible à l'écran qu'à la frame suivante (un décalage d'une frame pour toute animation pilotée par le tick).
- CL-11 **Couches par enfant.** Dans le canevas ancré, chaque enfant ouvre une nouvelle couche par défaut ; les enfants qui ne se touchent pas ne peuvent donc pas se fusionner en un lot. Un réglage de projet permet de donner un ordre explicite et de partager les couches. De même, les panneaux en superposition ajoutent une marge de couches entre enfants.
- CL-12 **Texture non atlasée.** Chaque texture d'objet utilisée en image UMG est sa propre ressource : deux images différentes qui se touchent ne peuvent pas être dans le même lot.
- CL-13 **Découpe.** La découpe à rectangle aligné est faite par scissor (peu chère) ; une découpe tournée ou arrondie passe par un pochoir (une passe de plus, un tampon de profondeur-pochoir de la taille de la sortie). Chaque changement d'état de découpe interrompt le lot.
- CL-14 **Synthèse de curseur.** Même sans mouvement, des événements de déplacement sont synthétisés à presque chaque frame (voir GUI-F6) : hit-test, sortie/entrée de survol et requête de forme de curseur.
- CL-15 **Listes virtualisées.** Une liste ne crée de widgets que pour les entrées visibles ; la régénération a lieu quand un drapeau est levé ou que la taille du panneau change, pas à chaque frame. Un défilement inertiel interpole la position chaque frame.
- CL-16 **Widget monde non visible.** Le composant s'éteint (plus de tick) quand son widget devient invisible dans le mode automatique, et se réveille sur un événement de visibilité ; dans le mode par défaut (tick toujours actif), il continue de dessiner s'il a été rendu dans la dernière demi-seconde.
- CL-17 **Zone sûre.** Le widget de zone sûre lit la marge depuis l'application ; sur un ordinateur de bureau la marge est nulle sauf réglage de test, et le widget reste dans l'arbre à coût de mesure.
- CL-18 **Échelle DPI.** L'échelle est calculée à chaque frame par un attribut lié à la taille du viewport ; une variation provoque une invalidation de prepass.
- CL-19 **Touche tapée après la fermeture d'un menu par Échap.** Le focus est retiré et la touche suivante n'a pas de destinataire (voir § 17.1, trois cas : jeu, éditeur sous Windows, éditeur sous macOS non établi).
- CL-20 **Liste de cent mille entrées.** Chaque pas de défilement parcourt toutes les entrées ; la sélection de plage ou de tout parcourt tout (§ 17.4).
- CL-21 **Arbre « sale ».** Il redemande les enfants de chaque nœud parcouru, avec un tableau par appel (§ 17.4).
- CL-22 **Lecteur d'écran actif.** Tout changement de parent fait reparcourir l'arbre accessible à cent éléments par image (§ 17.7).
- CL-23 **Collage multiligne dans un champ d'une ligne.** Les retours à la ligne sont retirés sans avertissement (§ 17.2).

## 10. Coûts observés

Constats de lecture, pas mesures. Par défaut du moteur lu : invalidation globale désactivée ; le sommeil de Slate est désactivé en jeu.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Prepass complet de chaque fenêtre | travail inutile (indirections, appels virtuels, tailles de texte) | chaque frame, tout écran, même immobile (mode par défaut) | nombre de widgets visibles et masqués |
| Lecture des attributs liés | appels de délégué (script ou natif) | chaque frame, par widget lié (mode par défaut : tous ; mode global : ceux inscrits) | nombre de liaisons |
| Peinture complète : règles de découpe, état persistant, hit-grid, éléments | indirections, allocations, atomiques | chaque frame (mode par défaut) | nombre de widgets visibles |
| Arrangement des panneaux | calcul par panneau | chaque frame, dans la peinture (mode par défaut) | nombre de panneaux, enfants |
| Génération des sommets et des lots | travail inutile, copie | chaque frame (mode par défaut) ; en mode global, uniquement pour les listes invalidées | nombre d'éléments, de glyphes |
| Fusion des lots (tri stable, copie des sommets) | copie, tâche | chaque frame, aussi en mode global (recopie des lots cachés) | nombre de sommets et de lots |
| Envoi des tampons de sommets et d'indices | copie CPU→GPU de tout le contenu | chaque frame de fenêtre | nombre de sommets (4 par rectangle, 4 par glyphe, 16 par rectangle à neuf coupes) |
| Appel de dessin | un appel indexé par lot, plus changements d'état de découpe, de mélange, de shader | chaque frame | nombre de lots (non nombre de widgets) |
| Passe de rendu d'interface | une passe par fenêtre, le contenu clair/charge de la sortie | chaque frame | nombre de fenêtres, résolution |
| Tick, timers de widgets | appels, partiellement script | chaque frame pour chaque widget qui tick | nombre de widgets ticking |
| Animations d'interface | évaluation dans un système d'entités partagé, écriture de propriétés par setters | chaque frame d'animation active (peut être budgétée, expérimental) | nombre d'animations, de propriétés |
| Hit-test synthétique | recherche dans la grille, événements de survol, forme du curseur | presque chaque frame sans entrée | nombre de widgets sous le curseur |
| Mise à jour de la couche de jeu | tick de disposition, positions des joueurs, échelle DPI | chaque frame | nombre de joueurs locaux |
| Création d'un écran | duplication de l'arbre modèle d'objets, correspondance par nom de champs, création des widgets Slate, synchronisation des propriétés | à l'instanciation | nombre de widgets de l'écran |
| Premier affichage d'un glyphe | rastérisation synchrone (FreeType), envoi dans l'atlas | au premier usage | taille et variétés de glyphes |
| Vidage du cache de polices | invalidation globale, re-rastérisation | quand un atlas déborde | |
| Widget monde | peinture complète + cible de rendu + passe, par composant | par tick du composant | nombre de composants, taille de cible |
| Verrou de ressources | verrou | pendant toute la peinture et le regroupement | durée de la peinture |
| Nettoyage de la sélection d'une liste | parcours complet de la source, une recherche par entrée | chaque rafraîchissement, donc chaque pas de défilement (§ 17.4) | nombre total d'entrées |
| Remise à plat d'un arbre | un appel « enfants » et un tableau par nœud parcouru | à chaque demande de rafraîchissement de l'arbre (§ 17.4) | nombre de nœuds parcourus |
| Photo d'annulation d'un champ | copie du texte entier | chaque transaction d'édition (§ 17.2) | taille du texte |
| Lecture du presse-papiers | copie complète, sur le fil de jeu | chaque question « coller est-il possible ? » et chaque collage (§ 17.3) | taille du contenu |
| Reparcours de l'arbre accessible | cent éléments par image | tant qu'un lecteur est actif et qu'un parent a changé (§ 17.7) | nombre d'éléments de l'interface |
| Invalidation de tout par un thème | relayout et repeinture complets | à un changement de thème, éditeur et outils (§ 17.5) | nombre total de widgets |

Ordres de grandeur lus comme valeurs : cellules du hit-test 128 × 128 ; trois tampons de dessin ; huit fenêtres maximum par graphe de rendu ; atlas de brosses 1024 (taille max atlasée 256) ; atlas de polices alpha 1024, couleur 512 ; plus petit de côté comme règle d'échelle DPI par défaut (courbe) ; composant monde 500 × 500, redessin chaque tick par défaut.

**Ce qui est refait quand rien ne change (D16).**
- Mode par défaut : prepass, lecture des attributs, peinture, génération des sommets, fusion, envoi au GPU, dessin, synthèse de curseur. Tout.
- Mode global activé : prepass local et peinture sont évités, mais restent : la boucle sur les widgets à attributs liés et sur les volatils, la recopie des lots cachés, la fusion et le tri, l'envoi de tous les sommets, la passe et les appels de dessin, le tick de la couche de jeu, les animations actives, la synthèse de curseur.
- Dans tous les cas, l'image d'interface est redessinée par-dessus la scène, donc l'étape de dessin existe aussi bien pour l'écran immobile que pour le changement.

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `GUI-F1` | Aucun cache par défaut | L'invalidation globale est désactivée par défaut ; la fenêtre refait prepass, peinture, hit-grid, éléments à chaque frame. Les boîtes d'invalidation sont facultatives et n'agissent que si le mode global est inactif | Un écran immobile coûte autant qu'un écran animé ; le coût passe à l'échelle avec le nombre de widgets visibles | D16 | haute |
| `GUI-F2` | Le cache ne couvre pas la fin du pipeline | Même en mode global, les lots cachés sont recopiés à chaque frame, triés et fusionnés, les sommets recopiés dans deux tableaux, envoyés en entier au GPU dans des tampons créés pour la frame ; un appel de dessin par lot | Le coût par frame dépend du nombre de sommets et de lots, non du nombre de changements | D16, D4 | haute |
| `GUI-F3` | Tout l'interface sur le thread de jeu | Tick, prepass, peinture, hit-grid, entrées, regroupement, sommets, rastérisation, animations tournent sur le thread de jeu après la simulation ; seule la fusion est déportée ; verrous qui bloquent d'autres threads | L'interface alourdit la frame de jeu et ne profite pas des cœurs | D2 | haute |
| `GUI-F4` | Allocations dans la boucle chaude | Éléments par type, copie de chaînes de texte, listes de sommets par lot, enfants arrangés au-delà de quatre dans le tas, compteurs partagés atomiques par widget et par peinture, tableaux de tâches | Allocations et libérations à chaque frame, proportionnelles au contenu | D4 | haute |
| `GUI-F5` | Liaisons évaluées chaque frame par du script | Les propriétés liées de la couche de description sont des fonctions de jeu appelées par nom à chaque frame et par widget lié ; le tick script est présumé actif ; les événements de jeu passent par des délégués multicast vers du script visuel | Coût d'interpréteur à chaque frame, sans notion de changement ; contraire à « le moteur Rust n'a pas de script visuel » | D9, D16 | haute |
| `GUI-F6` | Hit-test et survol hors entrée | Des mouvements de curseur synthétiques sont générés presque à chaque frame, avec hit-test, notification de survol et requête de forme de curseur ; infobulles examinées chaque frame | Travail permanent sans changement ; invalidation de disposition au survol des boutons | D16 | moyenne |
| `GUI-F7` | Mise à jour permanente de la couche de jeu | La couche de jeu fait un tick par frame qui met à jour les positions, tailles des joueurs et l'échelle DPI sans condition (la garde sur changement de géométrie est commentée) | Travail constant quel que soit le changement | D16 | moyenne |
| `GUI-F8` | Interface monde redessinée en permanence | Le composant de widget monde est actif à chaque tick par défaut, peint toute sa fenêtre virtuelle et met en file un rendu de texture ; l'invalidation n'est pas activée par défaut | Plusieurs passes et peintures complètes par frame pour des panneaux souvent statiques | D16 | moyenne |
| `GUI-F9` | Rastérisation de glyphes synchrone et vidage global | Les glyphes sont créés à la peinture sur le thread de jeu ; l'atlas plein déclenche un vidage et l'invalidation de tous les widgets | Accrocs au premier affichage ; pic de plusieurs frames lors d'un débordement | hors liste (proche D13) | moyenne |
| `GUI-F10` | Lots fragmentés | Un lot par combinaison (couche, ressource, shader, paramètres, découpe) ; chaque enfant de canevas ouvre une couche par défaut ; chaque texture d'objet est sa propre ressource ; changements de découpe interrompent le lot | Nombre d'appels de dessin dépendant de la structure de l'écran, non du contenu | D7 | moyenne |
| `GUI-F11` | Triple arbre et dépendance au graphe d'objets | Chaque écran = objets du moteur + widgets Slate + enveloppe ; duplication de l'arbre à la création ; verrou de ramasse-miettes sur les tampons de dessin ; vérification des ressources objet | Création lente, mémoire par widget élevée, dépendance au ramasse-miettes | D1 | moyenne |
| `GUI-F12` | Verrous larges sur le chemin de la frame | Verrou global du tick de Slate ; verrou des ressources tenu pendant tout le regroupement ; attente avec vidage de la file de rendu quand les trois tampons sont pris | Blocages entre peinture et chargement de ressources ; la latence du rendu remonte au thread de jeu | D2, D3 | moyenne |
| `GUI-F13` | Texte non mémorisé entre frames | Le bloc de texte force la recalcul de la mise en forme à chaque prepass ; chaque run de texte retrouve sa séquence formée par une clé hachée à chaque peinture | Travail par bloc de texte et par frame même sans changement de texte | D16 | moyenne |
| `GUI-F14` | Mécanismes de réduction de travail empilés et exclusifs | Invalidation globale, boîte d'invalidation, boîte de rétention, volatilité, mode simple pour le texte : règles d'interaction subtiles, dépendantes de réglages globaux | Gains difficiles à prévoir, régressions silencieuses (un widget volatil dans une boîte annule son gain) | hors liste | moyenne |
| `GUI-F15` | Observation limitée aux outils d'éditeur | L'inspection de l'arbre, de l'invalidation et des lots passe par un outil d'éditeur et des variables de console non typées | Une IA ou un script de test ne lit pas l'état | hors liste (règle 3) | basse |
| `GUI-F16` | Touche abandonnée après la fermeture d'un menu (§ 17.1) | Échap ferme tous les menus puis retire le focus du joueur ; sans nouveau destinataire, la touche suivante n'a pas de cible | Lettre ou commande de jeu perdue sans trace, sans compteur | hors liste (perte d'entrée) | moyenne |
| `GUI-F17` | Entrée lue une fois par image (§ 17.1) | File du système vidée une fois par image (début d'image sous Windows, après la simulation sous macOS) | Latence d'entrée jusqu'à une image avant toute prise en compte | D15 | haute |
| `GUI-F18` | Changement de mode d'entrée appliqué après la simulation (§ 17.1) | Demande mise de côté, appliquée à un point fixe de l'image | Les entrées de la même image arrivées après la demande suivent l'ancien mode ; touche restée « enfoncée » sans demande d'oubli | D15 | basse |
| `GUI-F19` | Jeu relié à l'interface par la vue de jeu (§ 17.1) | Le jeu reçoit ses touches parce que la vue de jeu est un parent des widgets du jeu | Un focus perdu et non rendu : le jeu paraît gelé au clavier | hors liste | moyenne |
| `GUI-F20` | Annulation par photos du texte entier (§ 17.2) | Une photo complète du texte, du curseur et de la sélection à chaque transaction, 99 au plus (valeur figée) | Mémoire et copie à chaque frappe, proportionnelles à la taille du texte | D4 | basse |
| `GUI-F21` | Pas de composition dans le champ sous Linux (§ 17.2) | Aucun service de saisie à lui ; texte fini livré par la bibliothèque de fenêtres | Pas de texte provisoire ni de fenêtre de candidats placée par le moteur ; usage réel à observer | hors liste | moyenne à haute |
| `GUI-F22` | Deux voies de saisie sous Windows (§ 17.2) | Positions du champ et du système dans des espaces de fins de ligne différents, converties à chaque notification | Risque de décalage de curseur ou de fenêtre de candidats | hors liste | moyenne |
| `GUI-F23` | Collage de plusieurs lignes dans un champ d'une ligne (§ 17.2) | Retours à la ligne filtrés avant insertion | Lignes collées bout à bout, sans avertissement | hors liste | basse |
| `GUI-F24` | Texte du clavier virtuel relevé par sondage (§ 17.2) | Indicateur relu à chaque tick du champ | Travail à chaque image sous focus, une image de retard | D16 | basse |
| `GUI-F25` | Presse-papiers : texte seulement (§ 17.3) | Deux gestes, texte Unicode | Pas d'image, pas de fichiers ; un objet copié n'est reconnu que comme texte | hors liste | moyenne |
| `GUI-F26` | Échec d'écriture ou de lecture du presse-papiers fatal (§ 17.3) | Windows : écriture ratée après ouverture réussie ; Linux : pointeur nul rendu | Un échec rare du système peut arrêter l'application | hors liste | basse à moyenne |
| `GUI-F27` | Lecture complète pour savoir si on peut coller (§ 17.3) | La question copie tout le contenu | Coût proportionnel à la taille à chaque demande, sur le fil de jeu | D16 | basse |
| `GUI-F28` | Balayage de toutes les entrées à chaque rafraîchissement d'une liste (§ 17.4) | Nettoyage de la sélection par parcours complet de la source, à chaque pas de défilement | Coût du défilement dépendant du total d'entrées, non des lignes visibles | D16 | haute |
| `GUI-F29` | Arbre refait en entier (§ 17.4) | Liste à plat reconstruite depuis la racine, une demande d'enfants et un tableau par nœud parcouru | Un changement local coûte autant qu'un changement total | D4, D16 | haute |
| `GUI-F30` | Lignes détruites et refabriquées au défilement (liste de base) (§ 17.4) | Pas de réutilisation dans la liste de base (la couche de jeu a une réserve) | Allocations à chaque entrée qui apparaît | D4 | moyenne |
| `GUI-F31` | Position de défilement en entrées avec hauteurs variables (§ 17.4) | Barre fondée sur un nombre d'entrées | Saut du curseur, vitesse irrégulière | hors liste | basse |
| `GUI-F32` | Sélection qui ne dit qu'une entrée (§ 17.4) | Ensemble non ordonné, une entrée annoncée | Le propriétaire ne reçoit pas la dernière sélectionnée | hors liste | basse |
| `GUI-F33` | Plage et « tout » par recherche linéaire (§ 17.4) | Ancre et bout cherchés dans le tableau, insertions une à une | Centaines de milliers d'opérations sur le fil de jeu à cent mille entrées | hors liste (coût algorithmique) | moyenne |
| `GUI-F34` | Changement de thème = invalidation de tout (§ 17.5) | Aucun suivi de quelle valeur dépend de quelle couleur | Pic en une image proportionnel à l'interface (éditeur et outils ; zones en cache par défaut) | D16 | basse à moyenne |
| `GUI-F35` | Style modifié : widget non prévenu (§ 17.5) | Pointeur sur style sans abonnement | Changements silencieusement ignorés jusqu'à la prochaine invalidation | hors liste | moyenne |
| `GUI-F36` | Héritage de style au niveau du jeu seulement (§ 17.5) | Parent nommé par jeu, jamais par style | Un style « presque le même » se copie en entier, les copies dérivent | hors liste | basse |
| `GUI-F37` | Recherche de style par nom concaténé (§ 17.5) | Chaîne de noms construite et cherchée à chaque demande | Coût à la création ; erreurs de nom découvertes à l'exécution | D5 | basse |
| `GUI-F38` | Plusieurs jeux de styles de base qui se recouvrent (§ 17.5) | Chaque jeu construit à part | Apparences proches mais pas communes, corrections en plusieurs endroits | hors liste | basse |
| `GUI-F39` | Le miroir de la mise en page n'est pas automatique (§ 17.6) | Désactivé par défaut au niveau de la fenêtre | Interface en arabe ou hébreu avec texte correct mais mise en page gauche-droite tant que le projet n'y pense pas | hors liste | moyenne |
| `GUI-F40` | Images non retournées par défaut (§ 17.6) | Retournement par image, éteint | Flèches mal orientées en miroir, à corriger une à une | hors liste | basse |
| `GUI-F41` | Sens de mise en page global pendant la peinture (§ 17.6) | Valeur globale lue une fois par image, non donnée de chaque élément | Fragile si la peinture devait être parallèle (rattachement à D2 hypothétique) | hors liste | basse |
| `GUI-F42` | Pas d'accessibilité sous Linux (§ 17.7) | Fournisseurs pour Windows, macOS, iOS seulement | Aucun lecteur d'écran pour l'interface sous Linux | hors liste | haute |
| `GUI-F43` | Réponses au lecteur d'écran sur le fil de jeu (§ 17.7) | La requête d'un autre fil attend le prochain passage du fil de jeu | Latence jusqu'à une image ; fil de jeu bloqué = fil du système bloqué | D2, D15 | moyenne |
| `GUI-F44` | Rien n'est accessible par défaut (§ 17.7) | Comportement par défaut « non accessible », à déclarer | Un élément oublié est invisible au lecteur, sans contrôle | hors liste | moyenne |
| `GUI-F45` | Interface peinte à la main ou dans le monde non exposée (§ 17.7) | L'arbre accessible ne reflète que les widgets déclarés | Ces zones n'existent pas pour un lecteur d'écran | hors liste | moyenne |
| `GUI-F46` | Évènement de focus levé à la main pour les lignes de liste (§ 17.7) | Une ligne n'a pas le focus clavier ; l'accessibilité suit la sélection | Divergence entre focus clavier et focus du lecteur | hors liste | basse |
| `GUI-F47` | Arbre accessible reparcouru en entier à chaque changement de parent (§ 17.7) | Tout changement de parent marque tout l'arbre à refaire, reparcouru à cent éléments par image | Un éditeur de quelques milliers d'éléments qui défile avec un lecteur actif reconstruit son arbre en continu sur des dizaines d'images | D16 | haute |

## 12. Comportements discutables à ne pas reproduire

- **Coûts imposés au jeu par des fonctions d'outil.** Slate est le cadre de l'éditeur et du jeu ; il porte des fonctions (fenêtres natives, menus contextuels, notifications, glisser-déposer inter-fenêtres) dont un jeu n'a pas besoin, et le jeu en paie des verrous larges et des chemins lents. Ce qui n'est pas à reproduire, ce sont ces coûts, pas le partage : le mainteneur a décidé un seul système d'interface pour les jeux et l'éditeur (DEC-040). Voir EX-16 et Q-13.
- **Mise à jour paresseuse par sondage.** Les liaisons par délégué évaluées à chaque frame viennent d'un modèle « sondage plutôt que notification » inadapté à l'interface de jeu ; constat de lecture : chaque liaison est rappelée à chaque frame (CL-5).
- **Deux arbres pour un écran.** La séparation objets du moteur / widgets Slate existe pour le ramasse-miettes et l'éditeur visuel.
- **Arrangement dans la peinture.** L'absence de passe de mise en page séparée empêche de réutiliser les positions pour autre chose (hit-test, navigation) sans repeindre.
- **Ordre fait par numéros de couche.** Le tri par couche impose des fusions locales seulement.
- **Texte « simple » avec copie de chaîne.** Un second chemin de texte (mode simple) pour économiser, avec ses propres règles.
- **Option qui dépend de l'éditeur.** Plusieurs comportements changent selon que le programme est l'éditeur (cache rapide de chemins, sommeil de l'interface, tailles d'atlas).
- **HUD classique.** Dessin immédiat de texte et de formes sur un canevas à chaque frame, hors de l'arbre d'interface ; deux chemins de rendu pour l'interface.
- **Interface sans notion de changement.** L'interface ne sait pas qu'elle a changé : elle sait seulement quelles propriétés peuvent avoir changé.
- **Perdre en silence la touche qui suit la fermeture d'un menu** (§ 17.1), **parcourir toutes les entrées d'une liste à chaque pas** (§ 17.4), **reparcourir tout l'arbre accessible à chaque changement de parent** (§ 17.7), **ne pas mettre en miroir par défaut** (§ 17.6) : à ne pas reproduire ; ce qui est reproduit, c'est la logique visible décrite en § 17 (DEC-277).

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Racine d'invalidation et chemin rapide.** Les structures de suivi (liste de widgets triée, tas par ordre, drapeaux de mise à jour par widget) et la règle « on ne repropage à un parent que si la taille souhaitée change » sont bien pensées ; la recopie d'éléments cachés évite de repasser par la peinture.
- **Attributs liés inscrits.** Les attributs inscrits dans un index par groupe de widgets rendent la boucle de lecture proportionnelle aux seuls widgets qui ont une liaison.
- **Arbre et événements souples.** Aperçu/bulle, capture, focus par utilisateur, utilisateurs multiples, utilisateur virtuel pour l'interface monde : un modèle d'entrée complet.
- **Navigation configurable.** Configuration de navigation (touches, seuils analogiques, cadence de répétition), règles explicites par widget et repli spatial par la grille.
- **Listes virtualisées.** Génération de widgets pour les seules entrées visibles, défilement inertiel ; la liste de la couche de jeu réutilise ses écrans de ligne (la liste de base les détruit et les refabrique, § 17.4).
- **Saisie, sélection, styles, miroir, accessibilité** (§ 17) : champ avec annulation propre, composition sur Windows et macOS, cascade d'Échap ; quatre modes de sélection et gestes clavier ; jeux de styles avec parent et thèmes de couleurs ; texte bidirectionnel complet ; accessibilité inactive et gratuite tant qu'aucun lecteur n'écoute.
- **Texte.** Mise en forme complète (écritures bidirectionnelles, ligatures), cache de séquences formées, atlas multiples, support de glyphes en distance signée, polices composites, texte riche à décorateurs.
- **Mise à l'échelle.** Règle d'échelle par plus petit côté, par courbe ou par règle personnalisée, mémorisée par taille.
- **Rétention et cadence.** La boîte de rétention permet de réduire la fréquence de rendu de zones entières ; le composant monde est budgétable.
- **Outillage.** Réflecteur de widgets, canal de trace par widget, variables de visualisation (découpe, lots, surdessin), statistiques par widget.
- **Triple tampon.** Rotation de trois tampons de dessin entre jeu et rendu.
- **Animations d'interface.** Animations évaluées par un système d'entités commun avec le séquenceur.

## 14. Exigences et questions pour le design

**Exigences**

- EX-1 : un écran dont rien ne change ne consomme aucun temps de CPU d'interface : pas de parcours d'arbre, pas de lecture de liaisons, pas de génération de sommets, pas de copie, pas d'envoi de données vers le GPU. Le coût CPU doit être mesurable à zéro, la mesure à l'appui.
- EX-2 : le coût CPU par frame, quand l'écran change, est proportionnel à ce qui a changé et non à la taille de l'écran. Un changement de texte dans une liste ne touche que ce texte.
- EX-3 : la détection de changement est exacte et locale : l'interface sait quelles valeurs ont changé et prévient ; aucune propriété n'est lue chaque frame pour savoir si elle a changé.
- EX-4 : aucune allocation sur le chemin chaud de l'interface (mesure, arrangement, génération, regroupement, routage d'entrée), vérifiée par test.
- EX-5 : l'interface s'exécute sans bloquer le thread de simulation sur du travail d'interface ; les parties parallélisables (mesure de sous-arbres indépendants, formage de texte, génération de sommets) peuvent l'être.
- EX-6 : le nombre d'appels de dessin dépend du nombre de combinaisons d'état dans l'écran, pas du nombre de widgets ; en cas d'écran statique, le dessin lui-même doit pouvoir être sauté ou réduit à la copie d'un résultat déjà calculé.
- EX-7 : les écrans de jeu se décrivent en données et en Rust ; aucune liaison évaluée par script ; les événements sont des appels typés vers du code compilé.
- EX-8 : la création d'un écran est peu coûteuse : instance à partir d'un modèle compilé, sans duplication d'objets ni recherche de champs par nom.
- EX-9 : le texte est formé et mis en cache par contenu, police, taille et échelle ; un changement de texte n'invalide que le texte concerné ; l'ajout d'un glyphe ne bloque aucune frame ; un atlas plein ne force aucune invalidation globale.
- EX-10 : la zone sûre, l'échelle selon la résolution et la direction d'écriture sont des entrées du calcul de mise en page, avec changement de valeur localisé ; un changement de résolution ne reconstruit pas les écrans.
- EX-11 : le hit-test et la navigation utilisent le même placement que le dessin sans repasser par un arrangement complet ; un pointeur immobile ne génère pas de travail.
- EX-12 : l'interface dans le monde a un coût nul tant que son contenu et sa visibilité n'ont pas changé ; elle ne repeint que ce qui a changé.
- EX-13 : le focus, la capture et la navigation à la manette s'expriment par données, avec un ordre de focus déterministe ; plusieurs utilisateurs locaux sont possibles.
- EX-14 : l'arbre d'interface, son état (visible, tailles, focus), les compteurs de coût (widgets, éléments, sommets, lots, appels de dessin, temps) sont lisibles et pilotables par commande, sans fenêtre.
- EX-15 : tout écran est testable en mode sans fenêtre (génération des éléments, entrées simulées, captures).
- EX-16 : le socle d'interface sert aussi un éditeur sans que le jeu en paie le coût : listes de milliers de lignes, fenêtres multiples, menus, saisie de texte (composition comprise) doivent y fonctionner sans verrou large ni chemin lent sur le jeu. Cette spec décrit mal ces besoins (voir section 15) ; le design doit les faire lire d'abord.

**Questions**

- Q-1 : l'interface se compose-t-elle chaque frame par-dessus la scène, ou le résultat d'un écran immobile peut-il être conservé et réutilisé (texture persistante) ? Quel coût de mémoire et de bande passante contre quel gain CPU ?
- Q-2 : faut-il un modèle de mise en page par passes séparées (mesure, arrangement) avec positions conservées, pour partager placement, dessin et entrée ?
- Q-3 : comment exprimer la liaison avec l'état du jeu (notification de changement, abonnement, valeurs réactives) sans polling ? Quel contrat pour les listes d'entrées ?
- Q-4 : quelle granularité de changement suivre : par widget, par propriété, par sous-arbre, et comment un changement remonte-t-il pour les tailles ?
- Q-5 : quels éléments de dessin primitifs offrir (rectangles étirés, bordures, texte, formes) et lesquels dessiner côté GPU par instances plutôt que par sommets générés sur le CPU ?
- Q-6 : le texte doit-il être rendu en distance signée, en glyphes pré-rastérisés par taille, ou les deux ? Quelle politique d'atlas évite le vidage global ?
- Q-7 : comment décrire les écrans (format de données, hiérarchie, composition, styles, animations) pour qu'un éditeur et du code s'accordent, sans script visuel ?
- Q-8 : comment relier l'interface au système de commandes (règle 3) : arbre lisible, boutons activables, valeurs modifiables à distance ?
- Q-9 : le moteur doit-il offrir un mode immédiat (HUD de débogage) à côté du mode retenu ?
- Q-10 : l'interface dans le monde partage-t-elle le même moteur de dessin et un même format de lots, ou une variante dédiée ?
- Q-11 : comment piloter la navigation à la manette (règles explicites, recherche spatiale, ordre déclaratif) ?
- Q-12 : quelle part de l'interface (mesure, formage, génération) mérite d'être parallélisée, au vu de tailles d'écran réelles ?
- Q-13 : comment un même socle sert-il l'éditeur (listes de milliers de lignes, fenêtres multiples, menus, saisie de texte) et un jeu, sans que l'un porte le coût des besoins de l'autre ?

**Exigences et questions ajoutées par les lectures du 30 novembre 2026 (§ 17)**

- EX-17 : le minimum, qui est ce qu'Unreal atteint : les touches sont traitées une par une dans l'ordre d'arrivée, la cible est le focus à l'instant de chaque touche, une touche n'est jamais donnée deux fois ni à un destinataire disparu (§ 17.1). Unreal perd la touche qui suit la fermeture d'un menu par Échap dans le jeu (et sans doute dans l'éditeur sous Windows) : refaire pareil est le plancher ; **aller plus loin** (ne jamais perdre en silence) serait un dépassement d'Unreal, à justifier par DEC-277 et que le design choisit de prendre ou non, et par quel moyen. Pour le menu de l'application et le menu du clic droit, qui sont ceux du système (DEC-272, DEC-275), la touche qui suit leur fermeture est traitée par le système, non par notre interface.
- EX-18 : le minimum : au plus une image entre l'arrivée d'un message du système et sa lecture par l'interface (Unreal : jusqu'à une image) ; le résultat à viser : aucune attente d'une image entre l'arrivée et la prise en compte ; la latence mesurée est publiée (§ 17.1).
- EX-19 : les trois modes d'entrée (jeu, interface, mixte), les quatre règles de verrouillage du curseur et les cinq règles de capture de la souris existent ; le focus est par joueur local, tandis que, comme chez Unreal, la capture, le verrouillage et « ignorer les entrées » sont communs à la vue de jeu (le dernier qui demande l'emporte) ; **les rendre par joueur serait un dépassement d'Unreal**, à décider par le design. Un changement de mode s'applique dès l'image suivante, et après lui les entrées de cette image qui l'ont suivi (§ 17.1).
- EX-20 : le champ de texte offre curseur, sélection, annulation propre au champ, retour à la valeur d'origine sur Échap en option, validation avec cause, saisie par composition sur Windows, macOS et Linux, clavier virtuel ; un champ au repos ne coûte rien ; le texte venu de l'extérieur n'écrase jamais une saisie en cours (§ 17.2).
- EX-21 : le presse-papiers est celui du système ; ni lecture ni écriture ne peuvent arrêter l'application ; un type de contenu est déclaré (§ 17.3).
- EX-22 : une liste ou un arbre de cent mille lignes défile au coût des seules lignes visibles ; un changement local d'un arbre ne refait que la branche touchée ; sélection de plage et de tout sans parcours entrée par entrée ; aucune création ni destruction de ligne pour chaque entrée qui apparaît (§ 17.4).
- EX-23 : les styles sont des jeux nommés avec parent et états (survolé, pressé, grisé, focus clavier) ; le thème se change à chaud. Chez Unreal les thèmes n'existent que dans l'éditeur et les outils ; qu'ils existent aussi dans ce que l'on fabrique avec le moteur, et qu'un changement ne recalcule que ce qui en dépend, dépasse Unreal (§ 17.5).
- EX-24 : le sens du texte (par contenu et par paragraphe) et le sens de la mise en page (miroir) sont deux choses ; le miroir suit la langue par défaut (§ 17.6).
- EX-25 : une arborescence d'accessibilité existe sur Windows, macOS et Linux, à coût nul sans lecteur ; avec un lecteur, un changement de parent ne force pas à reparcourir tout l'arbre (GUI-F47) ; réponse au lecteur au plus à une image (Unreal : jusqu'à une image). Linux dépasse Unreal, qui n'y a aucun fournisseur (§ 17.7).
- Q-14 : quand un menu se ferme, qui reçoit la touche d'après : le menu fermé, le destinataire d'avant l'ouverture, ou la vue de jeu ? La réponse d'Unreal est « celui qui a le focus à cet instant, donc personne tant que le focus n'est pas rendu » (dans le jeu : établi ; dans l'éditeur : voir § 17.1). La question ne vaut que pour nos fenêtres surgissantes à nous ; pour le menu de l'application et le menu du clic droit (DEC-272, DEC-275), c'est le système qui traite la touche suivante.
- Q-15 : où vivent les pièces de base (bouton, champ, liste, arbre) : dans un paquet partagé par l'éditeur et les jeux, comme chez Unreal, ou dans l'éditeur seulement ? Unreal les met dans le socle partagé et garde dans l'éditeur ce qui est de l'éditeur (explorateur de scène, éditeur de propriétés, navigateur de contenu).
- Q-16 : la liste d'un éditeur (milliers de lignes) et la liste d'un jeu ont-elles le même composant ? (Unreal : oui pour la liste de base ; la couche de jeu ajoute une réserve d'écrans de ligne, établi à la lecture.)

## 15. Limites de cette spec

- Aucune mesure : tous les coûts sont des constats de lecture. Les ordres de grandeur sont des valeurs par défaut lues, non des performances observées.
- L'état par défaut de l'invalidation globale vient du code et de la configuration du moteur ; les modèles de projet et les réglages de projet par défaut n'ont pas été lus [à vérifier].
- Distance signée pour le texte : le réglage est activé dans le code ; son usage effectif par défaut (par police) n'a pas été vérifié [à vérifier].
- Règle exacte de découpe (rectangle aligné contre pochoir) : lue en survol ; la liste complète des cas n'a pas été relue.
- Coût d'un appel de liaison par nom (résolution de fonction, exécution script) : mécanisme lu, durée non évaluée [à vérifier].
- Valeur par défaut du tick de widgets utilisateur scriptés : le défaut de la classe est « présumé actif » ; l'analyse à la compilation du script qui le désactive n'a pas été lue [à vérifier].
- Cadence exacte des déplacements de curseur synthétiques : le mécanisme est lu (deux frames actives par cycle) ; la cadence stricte n'a pas été simulée [à vérifier].
- Texte simple : valeur par défaut côté UMG non relevée [à vérifier].
- Non lus ou peu lus, et dont les designs de P3b auront besoin : la relecture de début de chantier doit les lire d'abord.
  - **lus le 30 novembre 2026 (§ 17)** : saisie de texte et méthodes de saisie (composition, clavier virtuel : mobiles en survol) ; presse-papiers ; mode d'entrée, capture de la souris, focus clavier ; arbres et listes ; styles et thèmes ; écriture de droite à gauche ; accessibilité. Menus et fenêtres surgissantes, glisser-déposer : `editeur.md` § 17 ;
  - la mise en forme des écritures complexes (ligatures, formes de l'arabe) reste **peu lue** : § 17.6 nomme la bibliothèque de mise en forme sans l'avoir parcourue ; le texte bidirectionnel est lu au niveau de la détection de sens et du réordonnancement par ligne seulement ;
  - restent non lus : formes du curseur, curseur masqué et verrouillé en détail (seul le verrouillage par mode d'entrée est lu), tableaux à colonnes, curseur dans un texte bidirectionnel, mobiles, greffons d'entrée et d'interface ;
  - une vue 3D d'éditeur exige ces entrées (capture, curseur masqué et verrouillé, focus, **molette**) : la molette des listes est lue (§ 17.4), celle d'une vue 3D ne l'est pas.
- Peu lus, non requis par P3b : widgets avancés, écrans de chargement avec fil dédié, canevas HUD classique au-delà du point d'appel, pilotes de rendu des matériaux d'interface.
- **Manques annoncés, non lus ou peu lus** : (1) le vocabulaire des contraintes de mise en page : règles de taille, alignement, marges, minimum et maximum, débordement, défilement, retour à la ligne, grille, superposition, découpe, ordre en profondeur ; (2) les primitives visuelles : coins arrondis, ombres, dégradés, anticrénelage, couleur et plage dynamique étendue avec la scène ; (3) les animations d'interface : évaluation, courbes, déclenchement ; (4) l'interface placée dans le monde et ses entrées (visée, pointeur, interaction). Un design qui les vise doit d'abord les faire lire.
- Animation de squelettes et audio : non traités ici (autres sujets, autres specs).
- Entrées avant Slate, présentation : `presentation-et-latence`. Script : `script-et-code-de-jeu`. Éditeur : `editeur`. Mémoire et conteneurs : `core-memoire-conteneurs`. Objets et ramasse-miettes : `core-modele-objet`.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Inventaire de ce qu'UE permet sur l'interface en jeu. Les commandes sont décrites par ce qu'elles font.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Ajouter ou retirer un écran du viewport, ordre, ancrage | action | script, code | partiel | pas de commande générique ; la console n'ouvre pas d'écran |
| Changer visibilité, activation, texte, valeur d'un widget | action | script, code | partiel | aucun accès par commande générique ; pas d'adressage par chemin |
| Jouer, arrêter une animation d'interface | action | script, code | partiel | |
| Définir le mode d'entrée (interface seule, jeu, mixte), focus, capture de la souris | action | script, code | partiel | |
| Lire l'arbre de widgets, tailles, géométries, focus | lecture | outil d'éditeur (réflecteur), code | non | pas de lecture par commande |
| Activer ou désactiver l'invalidation globale | réglage | console | oui | réglage global, pas par fenêtre |
| Forcer l'invalidation de tous les widgets | action | console (hors livraison) | oui | |
| Activer les boîtes d'invalidation, la rétention | réglage | console, propriété du widget | oui | |
| Vider le cache de polices, activer l'affichage des statistiques de cache | action, lecture | console | oui | |
| Afficher la découpe, les lots, le surdessin, le fil de fer d'interface | réglage | console (hors livraison) | partiel | visualisation par image, non lisible comme donnée |
| Statistiques d'interface (widgets peints, éléments, lots, sommets, temps de peinture) | lecture | console, outil de profil | oui (profil) / non (valeurs) | compteurs non exposés par commande à valeur structurée |
| Journal de texte peint, trace par widget | lecture | console, canal de trace | partiel | |
| Régler l'échelle DPI (règle, courbe, taille de référence) | réglage | réglages du projet (éditeur), console | partiel | |
| Débogage de zone sûre, simulation de zones | réglage | console, outil d'éditeur | partiel | |
| Visibilité du canevas du joueur, du viewport, du canevas de débogage | réglage | console | oui | |
| Désactiver la tooltip, le sommeil de l'interface | réglage | console | oui | |
| Navigation : configuration des touches, seuils | réglage | code | non | |
| Composant de widget monde : redessin à la demande, cadence, tick, taille | action, réglage | script, code, propriété | partiel | |
| Capture d'écran de la fenêtre d'interface | action | console | oui | |
| Événements : clic, changement de valeur, focus | événement | délégués (script, code) | non | pas de flux d'événements pour un client distant |
| Choisir le mode d'entrée (jeu, interface, mixte), verrouillage et capture de la souris, curseur caché pendant la capture (§ 17.1) | action, réglage | script, code ; défaut du projet pour la capture et le verrouillage | partiel | demande appliquée après la simulation de l'image |
| Donner le focus à la vue de jeu, demander d'oublier les touches enfoncées (§ 17.1) | action | script, code | partiel | |
| Vitesse de défilement de la molette, lissage, rebond, mode de sélection d'une liste (§ 17.4) | réglage | propriété de l'élément, code | non | un réglage global de vitesse de molette |
| Changer de thème, dupliquer un thème, réinitialiser une couleur (§ 17.5) | action | fenêtre des préférences de l'éditeur, code | non | fichiers de thème dans trois dossiers |
| Suivre la langue pour le sens de mise en page, sens du texte par défaut (§ 17.6) | réglage | variables de console, propriété de l'élément | oui (console) / non | |
| Activer ou éteindre l'accessibilité (§ 17.7) | état | le système d'exploitation, au premier appel d'un lecteur | non | aucun réglage ni commande dans le jeu |
| Lire / écrire le presse-papiers (§ 17.3) | action | code | non | texte seulement |
| Sélectionner une entrée, une plage ou tout ; ouvrir ou fermer un nœud d'arbre ; défiler jusqu'à une entrée (§ 17.4) | action | code | non | aucune commande par nom ; gestes souris et clavier |
| Couper, copier, coller, annuler, rétablir, sélectionner tout dans un champ (§ 17.2) | action | commandes du champ liées à des touches, menu contextuel du champ | non | pas de commande générique adressable |
| Niveaux d'annulation d'un champ (99) (§ 17.2) | valeur figée | constante du code, aucun réglage | non | contraire à la règle 4 |
| Piloter l'interface par un lecteur d'écran : activer un bouton, donner le focus, changer une valeur (§ 17.7) | action | canal du système (UI Automation, accessibilité de Cocoa) | oui, depuis un programme externe | seul canal de pilotage à distance de l'interface, limité aux éléments déclarés accessibles ; nombre d'éléments traités par image réglable par console (cent par défaut) |

Trous à ne pas reproduire : l'état de l'arbre (widgets, tailles, volatilité, invalidations) n'est lisible qu'avec un outil graphique d'éditeur ; les actions sur l'interface (ouvrir un écran, activer un bouton, changer une valeur) n'existent que comme appels de script ou de code ; les réglages de coût sont des variables de console globales sans schéma ; aucun abonnement d'événements pour un client distant.

## 17. Lectures du 30 novembre 2026 : les sept sujets restés non lus (DEC-276, DEC-277)

Section ajoutée à la demande du mainteneur, avant la validation du design de l'interface. Elle comble sept des manques annoncés en § 15. Méthode : source lu seulement, rien lancé. Les repères (dossiers, rôles, fonctions) sont dans la trace locale de lecture, sous les entrées L17b-n. Les plateformes lues : Windows, macOS, Linux ; consoles, Android, iOS et réalité virtuelle non lus. Les noms de bibliothèques et de systèmes (OLE, Cocoa, SDL, UI Automation, IME) sont ceux des systèmes eux-mêmes.

Chaque sujet suit le même plan : la logique d'Unreal vue par la personne (ce qu'elle voit et obtient, cas par cas ; c'est cette logique que le design reprend, DEC-277), puis le mécanisme interne (qui sera le nôtre, pas celui d'Unreal), les coûts, les défauts, les `[à vérifier]`, et ce que cela demande au design. Les numéros des défauts (GUI-F16 et suivants), des exigences (EX-17 et suivantes) et des questions (Q-14 et suivantes) continuent ceux des sections 11 et 14.

### 17.1 Qui reçoit la souris et le clavier (sujet 1)

**La logique d'Unreal, vue par la personne.**

- **Trois modes d'entrée, choisis par le jeu. La demande vient du contrôleur d'un joueur local et le focus est par joueur ; mais la capture de la souris, le verrouillage du curseur et « le jeu ignore les entrées » sont posés sur la vue de jeu, commune à tous les joueurs locaux : le dernier qui demande l'emporte.** *Jeu seul* : l'interface ne reçoit rien ; la souris est capturée en permanence dès le premier clic dans la fenêtre (ce clic-là est avalé par défaut, un réglage le laisse passer au jeu) ; le curseur est caché et le jeu lit des mouvements relatifs. *Interface seule* : le jeu ne reçoit plus ni touches ni souris (seule la console de développement les lit) ; la souris est libre ; l'interface décide de tout. *Interface et jeu* : l'interface a la première chance ; ce qu'elle ne traite pas passe au jeu ; la souris n'est capturée que le temps d'un appui, avec un curseur caché pendant la capture (activé par défaut, réglable).
- **Verrouillage du curseur dans la fenêtre : quatre règles** : jamais, seulement pendant la capture, toujours, seulement en plein écran exclusif. Le mode jeu seul impose son propre verrouillage ; les quatre règles ne se choisissent que dans les deux autres modes ; « plein écran seulement » ne vaut que pour l'interface seule.
- **Un changement de mode demandé par le jeu n'est pas instantané.** La demande est mise de côté et appliquée à un point précis de l'image, après la simulation du monde et avant la partie « plateforme et entrées » de l'interface. Les entrées arrivées dans la même image que celle qui déclenche le changement, après elle, suivent encore l'ancien mode ; dès l'image suivante le nouveau mode s'applique. Le jeu peut demander d'oublier les touches enfoncées au moment du changement (sinon une touche enfoncée avant le changement reste vue comme enfoncée par le jeu).
- **Qui reçoit une touche : le widget qui a le focus du clavier, puis ses parents.** Chaque joueur local a son propre focus. La touche est d'abord offerte du plus extérieur au plus intérieur (aperçu) ; si personne ne la prend, du plus intérieur au plus extérieur (bulle). Dans le jeu, la vue de jeu est un parent des widgets du jeu : une touche qu'un champ ou un bouton n'a pas traitée remonte jusqu'à la vue de jeu, qui la donne au jeu. Si aucun widget n'a le focus, la touche **n'est donnée à personne** (voir le cas du menu ci-dessous).
- **Qui reçoit la souris : le widget qui a capturé la souris, sinon le widget sous le curseur** (selon la grille de hit-test remplie à la peinture précédente, voir INV-4), de la même façon en deux temps (aperçu puis bulle). Un widget qui a capturé la souris reçoit tout jusqu'au relâchement. Un glisser en cours reçoit les mouvements avant tout autre ; Échap l'annule.
- **Cas : Échap qui ferme un menu, puis une touche tapée aussitôt.** Les touches sont traitées une par une, dans l'ordre d'arrivée, sur un seul fil ; chaque réponse d'un élément est appliquée avant l'évènement suivant. Échap ferme **tous** les menus ouverts sur-le-champ, puis **retire le focus clavier du seul joueur qui a tapé**. La touche suivante cherche un destinataire : si le focus a été rendu, elle va à lui ; sinon elle est **abandonnée sans trace** (ni au menu fermé, ni à la fenêtre, ni au jeu, ni comptée, ni rejouée). Elle n'est jamais donnée deux fois ni à un destinataire qui n'existe plus. Trois cas à ne pas confondre :
  - *Dans un jeu ou une application faits avec Unreal* : la vue de jeu demande que ses menus soient dessinés dans la fenêtre du jeu ; aucune fenêtre n'est créée ni détruite, aucun message d'activation du système n'intervient, tout est synchrone. Seule la liste déroulante reprend elle-même le focus à la fermeture de sa liste ; un menu ouvert par une ancre ordinaire ne rend rien. La reprise (quand elle existe) se fait pendant la fermeture, donc **avant** le retrait du focus d'Échap, qui l'efface : la touche suivante est perdue. Établi par la lecture, sous réserve des greffons d'entrée et d'interface et du code du jeu, non lus.
  - *Dans l'éditeur d'Unreal, sous Windows* : les menus sont des fenêtres du système ; c'est la **fenêtre parente** qui retient l'élément focalisé à sa désactivation et le retrouve à sa réactivation. Si Windows envoie l'activation pendant la destruction de la fenêtre du menu (cas courant), la reprise précède le retrait d'Échap et est effacée : touche perdue. Dépend de l'ordre des messages de Windows `[à vérifier : lancer Unreal sous Windows]`.
  - *Dans l'éditeur, sous macOS* : **non établi**. Les évènements sont mis en file ; l'activation de la fenêtre parente arriverait au tour suivant, après le retrait : le focus serait rendu et seules les touches arrivées avant ce tour seraient perdues `[à vérifier : lancer Unreal sous macOS]`.
  - *Menu fermé autrement qu'avec Échap* (choix d'une entrée, clic dehors) : le focus passe là où le clic ou la fermeture l'a mis ; la pile est fermée par la perte de focus ou d'activation. Non relu cas par cas `[à vérifier]`.
  - Cette logique est celle des menus **d'Unreal**, dessinés par son cadre d'interface. Pour notre moteur, le menu de l'application et le menu du clic droit sont ceux du système (DEC-272, DEC-275) : la touche qui suit leur fermeture est traitée **par le système**, qui rend le focus à la fenêtre qui l'avait ; la logique ci-dessus ne s'applique qu'à nos fenêtres surgissantes à nous (liste déroulante, palette).
- **Cas : la fenêtre perd l'activation (alt-tab, clic ailleurs).** Les captures de souris sont relâchées, les menus et bulles sont fermés, les boutons de souris enfoncés sont oubliés, la vue de jeu oublie les touches enfoncées. Au retour : la vue de jeu reprend le focus et la capture **si elle les avait** ou si le mode est « capture permanente » ; un retour **par un clic** ne reprend pas le focus tout de suite (le clic lui-même provoquera la capture) ; un clic sur l'en-tête ou sur un widget d'interface ne déclenche pas de capture.
- **Cas : une fenêtre modale est ouverte.** Seule la modale en tête et ses descendantes reçoivent le focus et les touches ; une demande de focus pour une autre fenêtre est refusée avec un avertissement ; les périphériques de jeu (manettes) ne sont plus interrogés.
- **Cas : plusieurs joueurs locaux.** Chacun a son focus et sa navigation (mais voir plus haut : capture, verrouillage et « ignorer les entrées » sont communs) ; la souris et le clavier appartiennent à un seul « utilisateur » ; les manettes sont d'autres utilisateurs. Un utilisateur virtuel existe pour l'interface placée dans le monde.
- **Cas : touche répétée.** La répétition du système est signalée comme telle ; le jeu voit « appui » puis « répétition ».

**Mécanisme interne (à titre d'information, ne se reprend pas).** Sous Windows, le fil de jeu vide la file des messages du système une fois au début de chaque image ; chaque message est traité aussitôt (le report des messages n'existe que lorsqu'on vide la file hors de la boucle principale ; un réglage de console le désactive). Linux : même principe. macOS : les évènements sont rangés dans une file à verrou, puis traités par le fil de jeu dans la partie « plateforme et entrées » de l'interface, après la simulation `[à vérifier : quel fil produit les évènements]`. Le chemin de focus est conservé en faible référence et résolu une fois par image dans un cache fort, vidé à chaque changement de focus et en fin de traitement des entrées. Chaque réponse de widget est appliquée immédiatement (libérer la capture, retirer le focus, verrouiller la souris, lancer un glisser).

**Coûts (lecture).** Rien au repos : un parcours du chemin de focus par touche, un parcours du chemin sous le curseur par clic. La **latence d'entrée** est de jusqu'à une image avant que l'évènement soit lu (Windows : lu au début de l'image suivante) ; sous macOS il est lu après la simulation de l'image où il a été reçu, c'est-à-dire plus tard dans l'image mais utilisé seulement par l'interface de cette image et le jeu de la suivante `[à vérifier : quand le jeu lit les touches reçues par la vue de jeu]`. Dans l'éditeur seulement, quand un menu est ouvert, l'interface passe en mode réactif pour que le menu réponde à faible cadence (la vue de jeu demande que ses menus ne le déclenchent pas).

**Défauts.**

- `GUI-F16` **Touche abandonnée après la fermeture d'un menu.** Mécanisme : Échap ferme tout puis retire le focus ; sans nouveau destinataire, la touche suivante n'a pas de cible et est abandonnée sans compteur. Conséquence : lettre ou commande de jeu perdue, sans trace. Réf. : hors liste (perte d'entrée). Gravité : moyenne.
- `GUI-F17` **Entrée lue une fois par image.** Mécanisme : la file du système n'est vidée qu'une fois par image (début d'image sous Windows, milieu d'image sous macOS) et la cible est calculée au moment du traitement. Conséquence : latence d'entrée de jusqu'à une image avant toute prise en compte, plus la latence de la présentation. Réf. : D15. Gravité : haute.
- `GUI-F18` **Changement de mode d'entrée différé d'une image.** Mécanisme : demande mise de côté, appliquée après la simulation. Conséquence : les entrées arrivées dans la même image que celle qui déclenche le changement, après elle, suivent l'ancien mode ; dès l'image suivante c'est le nouveau ; une touche enfoncée avant le changement reste « enfoncée » pour le jeu sans demande explicite d'oubli. Réf. : D15. Gravité : basse.
- `GUI-F19` **Interface et jeu liés par la vue de jeu.** Mécanisme : le jeu reçoit ses touches parce que la vue de jeu est un parent des widgets du jeu ; si le focus est perdu (menu fermé, clic dans un coin), le jeu ne reçoit plus rien jusqu'à ce que quelqu'un redonne le focus. Conséquence : un jeu qui ne rend pas le focus après un menu paraît gelé au clavier. Réf. : hors liste. Gravité : moyenne.

**Où vivent les pièces de base.** Bouton, champ de saisie (une ligne et plusieurs lignes), liste, arbre, menu déroulant, champ numérique à glisser, barre de défilement : **dans les modules d'exécution du cadre d'interface, que l'éditeur et les jeux emploient tous deux** ; le sélecteur de couleur est dans un module d'exécution de support. **Propre à l'éditeur** : l'explorateur de scène, l'éditeur de propriétés, le navigateur de contenu et les widgets d'éditeur communs, tous bâtis sur ces pièces. La couche UMG enveloppe les pièces de base pour les écrans de jeu et y ajoute ses propres choses (par exemple, pour ses listes, une réserve d'écrans de ligne réutilisés).

**`[à vérifier]`.** Dans l'éditeur : l'ordre réel des messages d'activation du système pendant la destruction d'une fenêtre de menu (Windows), et tout le cas macOS. Dans le jeu : le moteur de base ne rend le focus à la vue de jeu après un menu que par un clic, un appel du jeu ou la réactivation de la fenêtre ; les greffons d'entrée et d'interface et le code du jeu, non lus, peuvent le faire eux-mêmes. Comportement sous Linux. À quel moment de l'image le jeu lit les touches reçues par la vue de jeu. À lancer (DEC-068, en dernier recours) : l'éditeur sous macOS, menu ouvert puis Échap puis une lettre aussitôt ; un jeu en mode « interface et jeu », liste déroulante ouverte, Échap puis une touche de jeu ; Windows pour l'ordre des messages.

**Ce que cela demande au design (minimum à atteindre).** Aucune touche ne se perd après la fermeture d'un menu : la touche qui ferme un menu rend le focus à son destinataire précédent dans le même traitement, et une touche sans destinataire est rejouée ou comptée, jamais jetée en silence ; l'entrée est lue à l'arrivée et non une fois par image ; les trois modes (jeu, interface, mixte) et les quatre règles de verrouillage existent, par joueur local, et un changement de mode s'applique avant la touche suivante.

### 17.2 La saisie de texte (sujet 2)

**La logique d'Unreal, vue par la personne.**

- **Un champ a un curseur, une sélection et sa propre histoire d'annulation.** Le curseur clignote tant que le champ a le focus. La sélection se fait à la souris (glisser, double clic pour un mot ; aucun triple clic dans le composant d'édition lu) et au clavier (majuscule et flèches, tout sélectionner). Couper, copier, coller, supprimer, annuler, rétablir sont des commandes du champ, aussi offertes par un menu contextuel du champ. L'annulation du champ est **à lui** : elle ne remonte pas à l'annulation globale de l'éditeur tant que le champ est en cours d'édition. Annuler : 99 niveaux au plus ; chaque niveau est une photo du texte entier avec le curseur et la sélection. Rétablir : sur plusieurs combinaisons de touches.
- **Annuler pendant une composition est refusé** (voir plus bas) : le champ ne défait rien tant que le système de saisie a une composition en cours.
- **Échap dans un champ agit en cascade, une étape par appui** : d'abord il efface une recherche en cours dans le champ ; sinon il efface la sélection ; sinon, **si le champ est réglé ainsi**, le texte revient à sa valeur d'avant l'édition (valeur mémorisée au moment où le champ prend le focus) ; sinon l'appui **n'est pas traité** et remonte aux parents (c'est ce qui permet à Échap de fermer un menu ou un dialogue autour du champ). Le champ ne rend pas lui-même le focus.
- **Valider : une validation à l'appui sur Entrée, une autre à la perte de focus.** Le champ prévient celui qui l'écoute avec la **cause** : Entrée, perte de focus par navigation ou clic, effacement du focus, autre. À la validation l'historique d'annulation du champ est vidé. Un champ n'est donc pas « annulable » après avoir été validé.
- **Coller dans un champ d'une seule ligne : les retours à la ligne sont supprimés sans avertissement**, les lignes sont donc collées bout à bout, sans espace. Les caractères que le champ refuse (réglage par champ) sont aussi retirés en silence. Un champ de mot de passe n'offre pas la copie.
- **Ce qui se passe quand le texte lié change pendant qu'on tape** : si le champ a le focus, le texte venu de l'extérieur n'est pas appliqué (la saisie n'est jamais écrasée) ; sans focus, il l'est.
- **La saisie par composition (japonais, chinois, coréen, accents morts).** Windows : le champ s'enregistre auprès d'un service de saisie du système (deux voies, une moderne et une ancienne) à la prise du focus, et s'en retire à la perte du focus. Pendant la composition, le texte provisoire apparaît dans le champ, souligné, avec une plage de composition. Le champ répond au système sur : longueur du texte, sélection, texte dans une plage, **position à l'écran d'une plage de texte** (pour placer la fenêtre de candidats près du curseur), fenêtre native. Un changement de disposition (mouvement, redimensionnement) est signalé au système à chaque tick. Si le focus est perdu en cours de composition, la composition est annulée. Sur un déplacement de curseur à la souris pendant la composition, elle est terminée proprement. macOS : un système équivalent existe `[à vérifier : détail non lu]`. Linux : **le moteur n'a pas de service de composition à lui** : le texte fini arrive par les évènements de texte de la bibliothèque de fenêtres (SDL), donc pas de composition affichée dans le champ ni de fenêtre de candidats placée par le moteur ; l'usage réel du japonais ou du chinois dépend de ce que la bibliothèque de fenêtres fait avec le service de saisie du bureau, ce que le source du moteur ne montre pas `[à vérifier : lancer sous Linux]`.
- **Le clavier virtuel (mobiles).** Sur une plateforme qui exige un clavier virtuel, le champ ne s'enregistre pas auprès du système de saisie : à la prise du focus, selon le déclencheur choisi (focus par pointeur, ou tout focus), il demande au système d'afficher le clavier et se donne en cible. Le texte revient du clavier par un relevé à chaque tick (un indicateur « changé par le clavier ») et la validation par un autre indicateur. Un champ peut déclarer ses types de clavier (texte, nombre, adresse…). Non lu en détail : mobiles hors cible actuelle.
- **Trois pièces voisines :** champ d'une ligne, champ de plusieurs lignes, champ avec cadre (qui ajoute étiquette, aide, erreur) ; un champ numérique à glisser (saisie au clavier ou glisser pour changer) existe aussi.

**Mécanisme interne (ne se reprend pas).** Les trois champs partagent un même composant interne de mise en forme et d'édition du texte. Le texte lié est comparé à chaque tick quand le champ n'a pas le focus (identité du texte, puis égalité de chaîne). À la prise du focus, le champ s'abonne à un tick pendant que le curseur clignote (une pulsation toutes les demi-périodes de clignotement).

**Coûts (lecture).** Champ au repos et sans focus : coût de mesure et de peinture comme tout widget ; en plus, la comparaison du texte lié à chaque tick si le champ tique `[à vérifier : si un champ sans focus tique chaque image]`. Champ avec focus : un tick et une repeinture à chaque pulsation du curseur, plus l'annulation par photo entière du texte (coût proportionnel à la taille du texte, par modification ; 99 photos conservées). La question « coller est-il possible ? » lit **tout le presse-papiers** à chaque fois qu'on la pose (menu contextuel, états de commandes).

**Défauts.**

- `GUI-F20` **Annulation par photos du texte entier.** Mécanisme : une photo complète à chaque transaction, 99 au plus. Conséquence : un grand texte multiligne coûte en mémoire et en copie à chaque frappe. Réf. : D4 seulement (une photo par frappe n'est pas un travail fait quand rien ne change). Gravité : basse.
- `GUI-F21` **Pas de composition dans le champ sous Linux.** Mécanisme : le moteur n'a pas de service de saisie à lui sous Linux, seulement le texte fini livré par la bibliothèque de fenêtres. Conséquence : pas de texte provisoire dans le champ ni de fenêtre de candidats placée par le moteur ; l'usage réel du japonais et du chinois dépend du service du bureau `[à vérifier : lancer sous Linux]`. Réf. : hors liste. Gravité : moyenne à haute selon ce qu'on observe.
- `GUI-F22` **Deux voies de saisie sous Windows à maintenir** (une ancienne et une moderne). Mécanisme : le champ dialogue avec le système dans un espace de positions où les fins de ligne ont un seul caractère, alors que son texte en a deux sous Windows ; une conversion entre les deux est nécessaire à chaque notification. Conséquence : risque de décalage entre les positions du champ et celles du système, donc de curseur ou de fenêtre de candidats mal placés. Réf. : hors liste. Gravité : moyenne.
- `GUI-F23` **Collage de plusieurs lignes dans un champ d'une ligne sans avertissement.** Mécanisme : les retours à la ligne sont filtrés avant l'insertion. Conséquence : lignes collées bout à bout, sans espace, sans que la personne le sache. Réf. : hors liste. Gravité : basse.
- `GUI-F24` **Texte du clavier virtuel relevé par sondage à chaque tick.** Mécanisme : un indicateur « changé par le clavier » relu à chaque tick du champ. Conséquence : travail à chaque image tant que le champ a le focus, et une image de retard sur le texte. Réf. : D16. Gravité : basse.

**`[à vérifier]`.** macOS en détail ; Linux avec un système de saisie en dehors du code lu ; les mobiles ; si un champ sans focus tique chaque image.

**Ce que cela demande au design (minimum).** Un champ avec curseur, sélection (souris et clavier), annulation propre au champ (au moins 99 niveaux, sans photo entière du texte), retour à la valeur d'origine sur Échap en option, validation avec cause ; la saisie par composition sur Windows, macOS **et Linux** (fenêtre de candidats placée près du curseur, composition annulée à la perte de focus) ; le texte venu de l'extérieur n'écrase jamais une saisie en cours ; un champ au repos ne coûte rien (aucun tick, aucune comparaison) ; coller dans un champ d'une ligne dit ce qu'il a retiré.

### 17.3 Le copier-coller (sujet 3)

**La logique d'Unreal, vue par la personne.**

- **Le presse-papiers est celui du système, et il ne porte que du texte.** L'interface d'écriture et de lecture ne connaît que deux gestes : « mettre ce texte » et « lire le texte ». Aucune image, aucun fichier, aucun format riche, aucune étiquette de type n'est écrit ni lu par ce chemin.
- **Copier remplace tout ce qui était dans le presse-papiers**, quels que soient ses formats d'origine (sous Windows, le contenu est vidé puis le texte Unicode est écrit). Coller sous Windows lit d'abord le texte Unicode, sinon le texte ancien (conversion), sinon rien.
- **Dans un champ de texte :** copier met le texte sélectionné (rien si la sélection est vide, jamais pour un mot de passe) ; couper copie puis supprime ; coller remplace la sélection (l'ensemble est **une seule** transaction d'annulation). « Coller » est grisé quand le presse-papiers est vide ou le champ en lecture seule.
- **Ce que l'éditeur met pour ses objets :** du **texte**, dans un format décrivant les objets (acteurs, nœuds de graphes, propriétés, composants) sous forme de blocs lisibles, avec les valeurs différentes du défaut. Coller un acteur est donc « lire ce texte et recréer les objets ». Un objet copié se colle dans un éditeur de texte comme texte brut ; un texte étranger qui ne ressemble pas à ce format n'est pas reconnu comme objets (rien n'est collé). `[à vérifier : le collage d'un texte étranger et d'objets d'un autre projet, non lus ; seul l'export pour copier a été lu]`
- **Cas : échec d'ouverture du presse-papiers.** Windows : un simple avertissement journalisé, rien n'est copié ; seul l'échec de l'écriture **après** une ouverture réussie est une **erreur fatale** (le jeu s'arrête). Linux : la lecture est fatale si la bibliothèque rend un pointeur nul ; ce qu'elle rend en cas d'échec ordinaire (chaîne vide ou nul) n'est pas dans le source du moteur `[à vérifier]`.
- **Cas : un autre programme tient le presse-papiers.** Sous Windows l'ouverture peut échouer par intermittence ; le cas donne alors un avertissement et une copie manquée, sans réessai ; le source contient des réserves sur l'ouverture du presse-papiers dont la nature n'a pas été relue `[à vérifier]`.

**Mécanisme interne.** Lecture et écriture synchrones sur le fil de jeu, texte complet à chaque fois. Un écouteur de changement de presse-papiers existe sous Windows pour l'éditeur `[à vérifier : usage]`.

**Coûts.** Chaque lecture est une copie complète ; la lecture est répétée pour décider si « coller » est possible, puis pour coller. Un très gros texte bloque le fil de jeu le temps de la copie.

**Défauts.**

- `GUI-F25` **Texte seulement.** Mécanisme : deux gestes, texte Unicode. Conséquence : pas d'image, pas de fichiers, pas de format propre au moteur sans passer par du texte ; un objet copié n'est pas reconnu comme tel par un autre programme. Réf. : hors liste. Gravité : moyenne.
- `GUI-F26` **Échec d'écriture ou de lecture fatal.** Mécanisme : sous Windows, l'écriture ratée après une ouverture réussie arrête le programme ; sous Linux, la lecture arrête le programme si la bibliothèque rend un pointeur nul. Conséquence : un échec rare du système (pas le simple cas d'un autre programme qui tient le presse-papiers sous Windows) peut tuer le jeu ou l'éditeur. Réf. : hors liste. Gravité : basse à moyenne.
- `GUI-F27` **Lecture complète pour savoir si on peut coller.** Mécanisme : la question « coller est-il possible ? » copie tout le contenu du presse-papiers. Conséquence : coût proportionnel à la taille du contenu à chaque demande (menu, états de commandes), sur le fil de jeu. Réf. : D16. Gravité : basse.

**`[à vérifier]`.** Formats écrits par macOS et Linux ; réessai sous Windows ; copie d'images ou de fichiers par des modules d'éditeur non lus ; écouteur de changement.

**Ce que cela demande au design (minimum).** Texte Unicode du système avec lecture et écriture qui ne tuent jamais l'application ; un copier d'objets qui reste lisible en texte brut ; au-delà d'Unreal : un type de contenu déclaré (texte, image, fichiers, objets du moteur) pour qu'un collage refuse proprement ce qu'il ne comprend pas, et « coller possible ? » sans lire tout le contenu.

### 17.4 Les listes et les arbres (sujet 4)

**La logique d'Unreal, vue par la personne.**

- **Seules les lignes visibles existent.** Une liste de cent mille entrées n'a que quelques dizaines de lignes vivantes : celles qui remplissent la fenêtre, plus une fraction pour les lignes coupées en haut et en bas. Ce qui se passe quand on défile : les lignes qui sortent sont détruites, les lignes qui entrent sont créées. **Une ligne n'est pas recyclée dans la liste de base** : elle est détruite (avec un rappel « ligne relâchée » que le propriétaire peut employer pour sa propre réserve) et la suivante est fabriquée neuve. **La liste de la couche de description de jeu (UMG), elle, garde une réserve d'écrans de ligne** : une ligne relâchée y retourne, la suivante est prise dans la réserve (établi à la lecture). Une ligne est retrouvée **par l'identité de l'entrée** : tant qu'une entrée reste visible d'une image à l'autre, c'est la même ligne qui la montre.
- **Hauteurs : variables permises, mais la barre se règle sur des entrées.** Chaque ligne a la hauteur que son contenu demande (ou une hauteur fixe). La position de défilement est exprimée en **nombre d'entrées, fractionnaire** (3,5 = la quatrième entrée à moitié défilée). Le curseur de la barre est donc fidèle en nombre d'entrées, et sa taille est la part visible du total ; avec des hauteurs mélangées, un déplacement égal de la barre ne fait pas défiler la même distance en pixels, et le curseur peut sauter quand une grande ligne entre ou sort.
- **Défilement.** *Molette* : un pas dont la taille est estimée avec la hauteur moyenne des lignes visibles à ce moment, multiplié par un réglage de vitesse global propre à Unreal (la vitesse de molette du système n'est pas lue `[à vérifier]`) ; le contrôle enfoncé laisse passer la molette ; la liste peut ou non « consommer » la molette quand elle est au bout (réglage : toujours, jamais, seulement si elle a bougé). *Animation de défilement lissée* : **éteinte par défaut**, vitesse d'interpolation de 12 quand on l'allume. *Inertie* : au glisser du doigt (tactile) et au glisser du bouton droit de la souris, la vitesse est échantillonnée à chaque image, puis la liste continue sur sa lancée ; toucher la molette ou sélectionner arrête l'inertie (selon réglage). *Rebond en bout de liste* : **permis par défaut** dans la liste de base, au glisser et au toucher (réglable) ; la molette ne rebondit jamais. *Barre* : un curseur dont la taille et la position sont ceux décrits ci-dessus, clic et glisser comme une barre ordinaire.
- **Sélection : quatre modes** : aucune (pas de survol de sélection), une seule, une seule avec bascule (un clic sur l'entrée choisie la désélectionne), plusieurs. En mode plusieurs : contrôle-A = tout ; espace = sélectionner (ou basculer avec contrôle) ; **clic = cette entrée seule ; contrôle-clic = bascule ; majuscule-clic = plage depuis le dernier point d'ancrage dans l'ordre affiché `[à vérifier : conventions attendues, le code de la ligne n'a pas été relu]`**. **Au clavier :** les flèches passent par le système de navigation (la ligne suivante prend le focus et, selon réglage, est sélectionnée) ; début, fin, page haut et page bas sautent à la première, dernière, ou une page entière d'entrées ; majuscule étend la plage. Si l'entrée atteinte n'a pas de ligne vivante, la liste défile jusqu'à elle (c'est différé d'une image).
- **La sélection est une propriété des entrées, pas des lignes.** Elle survit au défilement (les lignes qui disparaissent restent sélectionnées) et le propriétaire est prévenu avec **une seule** entrée (la première trouvée dans un ensemble non ordonné) et la cause (clic, clavier, programme) ; pour tout savoir il demande l'ensemble. Une entrée retirée de la source quitte la sélection et le propriétaire en est prévenu.
- **Arbres.** Une liste « à plat » est fabriquée à partir de l'arbre : racines, puis enfants des nœuds ouverts, dans l'ordre. Une ligne d'arbre sait son niveau d'indentation, si elle a des enfants, si elle est la dernière de sa branche, quels traits verticaux dessiner. L'ouverture/fermeture d'un nœud (clic sur la flèche, flèche droite/gauche ; **ouverture récursive avec majuscule `[à vérifier : non lue]`**) se mémorise **par identité d'entrée**, y compris pour les nœuds qui n'existent plus à l'écran. Flèche gauche sur un nœud ouvert le ferme ; sur un nœud fermé, la sélection monte au parent.
- **Rafraîchir.** Un changement dans les données ne se voit pas tout seul : le propriétaire demande « rafraîchir » ; la liste n'est refaite que sur demande, ou quand la taille change, ou pendant un défilement.

**Mécanisme interne (ne se reprend pas).** Table de hachage entrée → ligne. À chaque rafraîchissement le panneau est regénéré à partir de l'entrée de départ, et chaque ligne, y compris celles déjà vivantes, est mesurée de nouveau. L'arbre, quand il est « sale », refait la liste à plat **entière**.

**Coûts (lecture) : où cela casse avec cent mille lignes.**

- Une liste en défilement refait, à **chaque image de défilement**, une génération des lignes visibles (donc ∝ nombre de lignes visibles : bon) **mais aussi** un balayage de **toutes les entrées** pour retirer de la sélection celles qui ont disparu de la source (une recherche par entrée dans la sélection, une copie de la sélection) : coût **∝ nombre total d'entrées, à chaque rafraîchissement**. Pour cent mille entrées, c'est cent mille recherches à chaque pas de défilement, même quand la sélection est vide ; pendant un défilement animé ou inertiel, c'est à chaque image. **Valable pour la liste ; l'arbre traite sa sélection lors de sa remise à plat**, pas à chaque pas.
- Sélection de plage et « tout sélectionner » : une recherche linéaire de l'ancre et du bout dans le tableau, puis une insertion par entrée dans la sélection ; à cent mille entrées, des centaines de milliers d'opérations d'un coup, sur le fil de jeu.
- Arbre : à chaque **demande de rafraîchissement de l'arbre** (pas à chaque pas de défilement), chaque nœud parcouru reçoit un appel « donne-moi tes enfants » (avec un tableau neuf par appel), fermé ou non ; on ne descend sous un nœud que s'il est ouvert ou a un descendant ouvert. Une arborescence de cent mille entrées à plat coûte cent mille appels et cent mille tableaux à chaque demande, par exemple à chaque changement de filtre ou de nom.
- La détection des lignes à retirer garde une copie du tableau des lignes précédentes et fait une suppression par ligne vue : coût ∝ carré du nombre de lignes visibles (petit tant que l'écran montre quelques dizaines de lignes).
- Chaque sélection d'une entrée prévient en plus le système d'accessibilité (voir 17.7).
- Au repos (rien ne change, liste immobile) : le coût d'une liste est celui d'un widget qui tique et se mesure ; la génération ne se refait pas sans demande.

**Défauts.**

- `GUI-F28` **Balayage de toutes les entrées à chaque rafraîchissement.** Mécanisme : nettoyage de la sélection par parcours complet de la source, appelé à chaque pas de défilement. Conséquence : le coût du défilement dépend du nombre total d'entrées, pas des lignes visibles. Réf. : D16. Gravité : haute (listes de milliers d'entrées de l'éditeur).
- `GUI-F29` **Arbre refait en entier.** Mécanisme : liste à plat reconstruite depuis la racine, une demande d'enfants par entrée, une allocation par entrée. Conséquence : un changement local coûte autant qu'un changement total. Réf. : D4, D16. Gravité : haute.
- `GUI-F30` **Lignes détruites et refabriquées au défilement dans la liste de base.** Mécanisme : pas de recyclage. Conséquence : allocations (création et destruction de toute une ligne de widgets) à chaque entrée qui apparaît. Réf. : D4. Gravité : moyenne.
- `GUI-F31` **Position de défilement en entrées avec hauteurs variables.** Mécanisme : barre fondée sur le nombre d'entrées. Conséquence : saut du curseur, vitesse de défilement irrégulière. Réf. : hors liste. Gravité : basse.
- `GUI-F32` **Sélection qui ne dit qu'une entrée.** Mécanisme : un ensemble non ordonné. Conséquence : un propriétaire qui veut la dernière sélectionnée ne la reçoit pas. Réf. : hors liste. Gravité : basse.
- `GUI-F33` **Plage et « tout » par recherche linéaire.** Mécanisme : l'ancre et le bout sont cherchés dans le tableau, puis chaque entrée est insérée une à une dans la sélection. Conséquence : un geste de sélection sur cent mille entrées coûte des centaines de milliers d'opérations sur le fil de jeu. Réf. : hors liste (coût algorithmique à un changement, non un travail refait sans changement). Gravité : moyenne.

**`[à vérifier]`.** Les gestes de souris sur une ligne (contrôle-clic, majuscule-clic) et l'ouverture récursive avec majuscule : décrits d'après les conventions de la sélection lue, le code de la ligne n'a pas été relu ; le rebond de fin de liste et sa valeur par défaut ; la liste de la couche de description de jeu (réserve de lignes, entrées par classe) ; la vitesse de molette du système ; la grille et les tuiles (même mécanique, non lues) ; la liste des tables à colonnes (en-tête de colonnes) ; les mesures réelles à cent mille entrées.

**Ce que cela demande au design (minimum).** Seules les lignes visibles existent **et sont réutilisées** ; le coût d'un pas de défilement dépend des lignes visibles et non du total des entrées ; un arbre ne refait que la branche changée ; sélection d'une plage et de tout sans parcours un par un pour des cent mille entrées ; la sélection dit toutes les entrées changées, dans l'ordre, et la dernière active ; mêmes quatre modes de sélection et mêmes gestes clavier et souris que ci-dessus ; défilement par molette, glisser, barre et inertie (lissage activable), position stable avec hauteurs mélangées.

### 17.5 Les styles (sujet 5)

**La logique d'Unreal, vue par la personne.**

- **L'apparence d'un élément vient d'un jeu de styles nommé, pas du widget.** Un jeu de styles est une table de noms vers des valeurs : couleurs, images et cadres (brosses), marges, polices, sons, nombres, et des « styles de widget » (un style complet pour un type de widget : un bouton, une case, un champ, une barre de défilement, une liste…). Un widget reçoit un style au moment de sa création, soit par le jeu de styles de l'application (« style de l'application »), soit par un style donné à la main, soit par défaut du type. Des jeux de styles séparés existent pour le cadre de base, l'éditeur, les écrans de jeu (couche de description) et chaque module qui veut le sien.
- **Héritage : un jeu de styles peut nommer un jeu parent.** Une valeur absente est cherchée dans le parent ; absente partout : un avertissement est journalisé et une valeur par défaut visible (un cadre magenta, une couleur neutre) est employée. L'héritage se fait par jeu, **pas par élément** : un élément ne « dérive » pas d'un autre style avec une modification ; il faut copier le style et le modifier.
- **États : un style de bouton, de case, de ligne… porte une valeur par état**, et le widget choisit à la peinture. Un bouton a quatre apparences (repos, survolé, pressé, grisé), plus une couleur de texte par état (repos, survolé, pressé) et une marge qui change à l'appui (pour que le contenu descende d'un cran). Une case a ses états coché, décoché, indéterminé, chacun avec ses variantes survolé et pressé. Une ligne de liste a sélectionné, survolé, sélectionné et survolé, avec et sans le focus de la fenêtre. **Le focus a sa propre marque** : un contour apparaît quand le focus vient de la navigation au clavier ou à la manette, pas quand il vient d'un clic ; l'élément peut l'y dire autrement.
- **Couleurs : quatre manières de dire une couleur** : fixe ; **héritée de l'avant-plan du parent** (un texte qui prend la couleur donnée par son bouton, donc grisée avec lui) ; **une case du tableau de couleurs du thème** (« fond de panneau », « texte principal », « accent », etc.) ; ou une version atténuée de l'avant-plan.
- **Thèmes.** Un thème est un fichier qui donne une valeur à chaque case du tableau de couleurs. Le thème est cherché dans le dossier du moteur, du projet et de l'utilisateur ; un thème sombre est le défaut ; l'utilisateur peut dupliquer le thème actif, changer des couleurs une à une, réinitialiser une couleur ou toutes. Il y a aussi des couleurs « d'accent » choisies par l'utilisateur.
- **Changer de thème à chaud : possible, et visible tout de suite, mais d'un seul coup.** Le tableau de couleurs actif est recopié du nouveau thème, puis **tous les widgets de toutes les fenêtres sont invalidés** (relayout et repeinture complets, une fois). **Les thèmes n'existent que dans l'éditeur et les programmes d'outils**, compilés hors du jeu livré ; dans la configuration par défaut tout est déjà refait à chaque image (GUI-F1), donc le pic ne touche que les zones mises en cache ; ce qui est fixé en dur dans un style (couleur « fixe », image) ne change pas. Aucune animation de transition. L'évènement « thème changé » est diffusé pour que les éléments qui ont gardé une copie de leur couleur la reprennent.
- **Changer un style en cours de route.** Un widget garde un pointeur vers son style : si le jeu de styles est modifié, le widget **ne le sait pas** ; il faut le lui redonner (il s'invalide alors) ou invalider tous les widgets. Un style de widget donné à la main à un élément se change par appel dédié, qui l'invalide. Une modification de couleur du thème, en revanche, est reprise sans rien refaire.
- **Ce qui est recalculé quand un style change.** Mesure et peinture de l'élément concerné ; dans le cas du thème, de tous les éléments. Les images (brosses) ne sont pas rechargées : seules les couleurs changent.

**Mécanisme interne (ne se reprend pas).** Registre global de jeux de styles par nom ; chaque jeu est une série de tables par type de valeur ; pour chaque recherche, une concaténation de noms (nom + précisant) puis une recherche dans une table ; les styles de widget sont stockés par pointeur.

**Coûts (lecture).** Au repos : aucun coût de recherche (les styles sont des pointeurs déjà résolus à la création). À la création de chaque widget : plusieurs recherches par nom. Changement de thème : un travail proportionnel au nombre total de widgets visibles ou non dans toutes les fenêtres (invalidation globale, voir CL-1).

**Défauts.**

- `GUI-F34` **Changement de thème = invalidation de tout.** Mécanisme : aucun suivi de quelles valeurs dépendent de quelle couleur ; l'invalidation est globale. Conséquence : un pic de travail en une image, proportionnel à la taille de l'interface, même pour une couleur seule modifiée ; ne touche que l'éditeur et les outils, et dans la configuration par défaut seulement les zones mises en cache. Réf. : D16. Gravité : basse à moyenne.
- `GUI-F35` **Style modifié = widget non prévenu.** Mécanisme : pointeur sur style sans abonnement. Conséquence : changements silencieusement ignorés jusqu'à la prochaine invalidation. Réf. : hors liste. Gravité : moyenne.
- `GUI-F36` **Héritage au niveau du jeu seulement.** Mécanisme : le parent est nommé par jeu de styles, jamais par style d'élément. Conséquence : un style « presque le même » se copie en entier ; une dérive des copies. Réf. : hors liste. Gravité : basse.
- `GUI-F37` **Recherche par nom concaténé.** Mécanisme : une chaîne de noms construite et cherchée à chaque demande, avertissement de journal en cas d'absence. Conséquence : coût à la création, erreurs de nom découvertes à l'exécution. Réf. : D5. Gravité : basse.
- `GUI-F38` **Plusieurs jeux de styles de base qui se recouvrent** (cadre de base, application, couche de jeu) avec des valeurs proches mais pas communes. Mécanisme : chaque jeu est construit à part. Conséquence : une même apparence demandée à deux endroits peut différer légèrement, et les corrections se font en plusieurs endroits. Réf. : hors liste. Gravité : basse.

**`[à vérifier]`.** Les états exacts des cases et des lignes de liste, les couleurs d'accent choisies par l'utilisateur, le dossier d'utilisateur des thèmes et l'aspect exact de la valeur par défaut en cas de style absent (décrits d'après les noms et les structures lus, non d'après leur emploi) ; le détail de la mise en forme du texte par style (jeux de polices composites) ; les valeurs de chaque case de couleur ; la manière dont les écrans de la couche de description de jeu héritent d'un jeu de styles (assets de styles) ; le comportement quand le thème change pendant qu'un menu est ouvert.

**Ce que cela demande au design (minimum).** Jeux de styles nommés avec parent ; états survolé, pressé, grisé, focus (le focus visible seulement quand il vient du clavier ou de la manette) ; couleurs de quatre sortes (fixe, héritée, de la table du thème, atténuée) ; thème en fichier, changeable à chaud ; au-delà d'Unreal : un style qui change prévient seulement les éléments qui en dépendent, et un thème qui change ne recalcule que ce qui emploie les cases changées.

### 17.6 L'écriture de droite à gauche (sujet 6)

**La logique d'Unreal, vue par la personne.** Deux choses distinctes, qui ne se commandent pas l'une l'autre.

- **Le sens du texte (dans une ligne, un paragraphe) suit le contenu, par défaut.** Chaque paragraphe est examiné : son sens de base est celui de son premier caractère à sens fort (arabe, hébreu : de droite à gauche ; latin, cyrillique, chinois : de gauche à droite). Le réglage par texte peut forcer gauche-droite, droite-gauche, ou « suivre la langue de l'interface » au lieu du contenu. Un texte mêlé (une phrase arabe avec un mot latin, des nombres, une marque) est découpé en tronçons de sens propre ; **chaque tronçon est mis en forme dans son sens, puis les tronçons d'une ligne sont réordonnés visuellement** selon l'algorithme de sens bidirectionnel du système de texte international. Les ligatures et les formes de lettres de l'arabe viennent de la bibliothèque de mise en forme de texte (HarfBuzz), non parcourue en détail `[à vérifier]`. La justification « à gauche » ou « à droite » d'un texte reste **visuelle** (gauche = gauche de l'écran) ; une ligne qui commence par du texte droite-gauche demande un calcul d'ajustement des espaces de fin de ligne repliée.
- **Le sens de la mise en page (le miroir des panneaux) est une autre décision : désactivé par défaut au niveau de la fenêtre.** Un réglage global permet de suivre la langue de l'interface au niveau de la fenêtre ; sinon c'est **chaque élément qui choisit** : hériter du parent, suivre la langue, forcer gauche-droite, forcer droite-gauche. Là où le miroir est actif : les rangées horizontales placent leurs éléments de droite à gauche ; les alignements « gauche » et « droite » des enfants, **et les marges gauche et droite**, sont échangés ; les décalages en x des transformations de rendu sont inversés et leur pivot est reflété ; les barres de progression se remplissent de droite à gauche ; les menus s'ouvrent du côté opposé `[à vérifier : d'après un fichier lu en survol]` ; les boutons, les champs de texte, les listes défilantes, les cadres, les boîtes d'onglets et les panneaux « enroulés » reposent sur le même mécanisme de mise en page commune `[à vérifier : seuls la mise en page commune, l'image, le texte et la barre de progression ont été lus ; les autres sont déduits de leur référence au sens de flux]`.
- **Ce qui n'est pas mis en miroir :** les empilements verticaux ; **les images**, sauf si on le demande image par image (réglage « retourner pour droite-gauche », éteint par défaut : une flèche « suivant » reste à droite si l'on ne dit rien) ; les polices ; l'ordre des onglets d'un programme `[à vérifier : non lu]` ; les nombres, qui gardent leur sens interne (règle bidirectionnelle) ; la forme des icônes ; la **direction du défilement et des barres de défilement** `[à vérifier]` ; la **navigation au clavier** (gauche et droite gardent leur sens physique, pas leur sens de lecture) `[à vérifier]`.
- **Cas : un même écran avec du texte arabe dans une interface en anglais.** Le texte arabe s'affiche correctement (sens, ligatures) mais la mise en page reste gauche-droite : le bouton « Annuler » est à gauche, comme en anglais. Pour une vraie interface arabe, il faut allumer le miroir ; ce n'est pas automatique avec le changement de langue.
- **Cas : la langue change en cours de route.** La direction de la mise en page est lue **une fois par image** au plus ; le changement de langue invalide tous les widgets (voir CL-9).
- **Cas : édition d'un texte bidirectionnel.** Le curseur se déplace dans l'ordre logique de frappe ; sa position visuelle saute à la frontière d'un tronçon de sens inverse `[à vérifier : détail du déplacement des flèches]`. La sélection à la souris suit les positions visuelles.

**Mécanisme interne (ne se reprend pas).** Un sens global de peinture, positionné pendant la descente de l'arbre selon la préférence de chaque élément ; les panneaux lisent ce sens à l'arrangement ; la détection de sens du texte et le réordonnancement viennent de la bibliothèque de texte international (ICU) ; la mise en forme du texte complexe (arabe, devanagari, thaï) vient d'une bibliothèque de mise en forme (HarfBuzz).

**Coûts (lecture).** Le miroir ne coûte presque rien de plus (une branche par arrangement) ; l'examen bidirectionnel d'un paragraphe n'est fait qu'à la mise en forme, en dehors de ce que le texte change. Un jeu uniquement gauche-droite paie un parcours de détection de sens par ligne `[à vérifier : s'il est court-circuité pour du texte purement latin]`.

**Défauts.**

- `GUI-F39` **Le miroir n'est pas automatique.** Mécanisme : désactivé par défaut au niveau de la fenêtre, à demander par fenêtre ou par élément. Conséquence : un jeu localisé en arabe ou en hébreu a un texte correct dans une mise en page gauche-droite tant que le projet ne pense pas à l'activer ; chaque élément écrit à la main oublie. Réf. : hors liste. Gravité : moyenne.
- `GUI-F40` **Images non retournées par défaut.** Mécanisme : le retournement est un réglage par image, éteint. Conséquence : flèches et icônes de direction qui pointent du mauvais côté dans une interface en miroir, à corriger image par image. Réf. : hors liste. Gravité : basse.
- `GUI-F41` **Le sens de la mise en page est global pendant la peinture et lu une fois par image.** Conséquence : un élément qui veut deux sens dans le même arbre doit le dire explicitement ; fragile si la peinture devait un jour se faire en parallèle (le sens étant une valeur globale, non une donnée de chaque élément). Réf. : hors liste (rattachement à D2 seulement hypothétique). Gravité : basse.

**`[à vérifier]`.** Sens du défilement et de la navigation en miroir ; ouverture des menus ; flèches dans un texte bidirectionnel ; chiffres indo-arabes ; comportement d'un texte purement latin (coût).

**Ce que cela demande au design (minimum).** Séparer le sens du texte (par contenu, par paragraphe, réordonné par ligne, avec ligatures) du sens de la mise en page ; le miroir au niveau de la fenêtre doit suivre la langue **par défaut** (plus fort qu'Unreal : on ne l'oublie pas) avec dérogation par élément ; échanger alignements, marges, rangées, transformations et remplissages ; images retournées sur demande, flèches de direction retournées par défaut ; navigation au clavier et défilement : à décider explicitement.

### 17.7 L'accessibilité (sujet 7)

**La logique d'Unreal, vue par la personne.**

- **Ce qu'un lecteur d'écran obtient.** Sous **Windows**, par l'interface d'automatisation de l'interface utilisateur (UI Automation) ; sous **macOS**, par l'interface d'accessibilité de Cocoa ; un module existe aussi pour **iOS**. **Aucun fournisseur n'est présent pour Linux** dans le code lu, et le code Android n'a pas été lu `[à vérifier]`. Pour la personne qui écoute : une arborescence d'éléments (fenêtre, panneaux, boutons, cases, champs, listes et lignes de liste, curseurs, images, textes, liens, boîtes à choix), chacun avec un nom, un type, un état (focus, activé), une position à l'écran, et des actions (activer, changer une valeur, lire/écrire un texte pour un champ). Le focus annoncé par le lecteur d'écran **suit le focus de l'interface** et peut s'en écarter : une ligne de liste n'a pas le focus clavier mais est annoncée quand on la sélectionne (un évènement de focus est levé à la main).
- **Rien n'est accessible tant qu'un élément ne le dit pas.** Chaque élément a un comportement d'accessibilité : *non accessible* (défaut du cadre de base), *automatique* (le nom est choisi par l'élément : le texte d'un bloc de texte, le texte d'un bouton, etc.), *résumé* (le nom est la concaténation des noms de ses enfants), *personnalisé* (un texte donné, qui peut être lié et changer) ou *info-bulle* (le texte de la bulle d'aide). Les pièces de base se déclarent elles-mêmes (bloc de texte, champs, boîte à choix, liste : automatique ; **bouton : résumé**, son nom est la concaténation de celui de ses enfants) ; un élément de mise en page se déclare à la main, ou pas. Un élément dit aussi si **ses enfants** peuvent être accessibles, pour masquer un sous-arbre (par exemple le contenu d'une carte déjà résumée). Chaque élément a un nom « principal » et un nom « résumé » distincts. Chaque fenêtre est accessible.
- **Plusieurs utilisateurs :** seuls les utilisateurs enregistrés comme « accessibles » reçoivent les évènements ; les autres joueurs locaux ne sont pas annoncés.
- **Les évènements** : changement de focus, activation, changement de valeur, de nom, d'état, ajout/retrait dans l'arbre. Le lecteur peut aussi **piloter** l'interface : activer un bouton, mettre le focus, définir une valeur (champ, curseur).
- **Quand aucun lecteur n'écoute :** le système d'accessibilité est inactif ; aucun évènement n'est traité, aucune file de tâches, aucun arbre n'est construit. Il s'allume au premier appel d'un lecteur d'écran (sous Windows : à la première demande d'un fournisseur d'automatisation) et s'éteint quand le dernier fournisseur est relâché. Un lecteur qui se connecte en cours de jeu est donc servi **sans redémarrage** ; la première demande construit l'arbre.
- **Ce qui manque.** Linux (aucun) ; les consoles (hors lecture) ; **un jeu qui se dessine lui-même** (un texte peint par du code de dessin, une interface de débogage immédiate) n'existe pas pour le lecteur ; un élément personnalisé qui ne déclare rien est muet ; **la navigation du lecteur n'est pas celle du focus** et le jeu n'a pas de repère de lecture pour une scène 3D ; une info-bulle n'est lue que si l'élément déclare le comportement « info-bulle » `[à vérifier : le détail du mode dédié, non lu]` ; l'interface dans le monde (texture sur un maillage) n'est pas un arbre accessible `[à vérifier]` ; il n'y a pas de réglage utilisateur commun « annoncer plus ou moins » `[à vérifier]`. Les fenêtres de menus et de bulles du cadre de l'éditeur se décrivent comme des fenêtres accessibles `[à vérifier : menus]`.

**Mécanisme interne (ne se reprend pas).** Les requêtes du système arrivent sur des fils du système ; elles sont déposées dans une file protégée par un verrou, puis **exécutées par le fil de jeu une fois par image** dans la partie « plateforme » de l'interface (le fil du système attend le résultat ; une requête déjà sur le fil de jeu est exécutée aussitôt) ; un mode de développement les exécute par tranche de 0,5 ms pour garder la réactivité. Un cache de représentations accessibles par élément est tenu (créé à la demande, vidé à l'extinction). Un élément dont le comportement change marque l'ensemble « à refaire » ; **tout changement de parent d'un élément marque tout l'arbre accessible**, qui est reparcouru à raison de cent éléments par image (GUI-F47).

**Coûts (lecture).** Aucun lecteur : coût par élément de deux champs de comportement (principal et résumé) plus un champ « enfants accessibles », et un marquage « à refaire » chaque fois que ces réglages changent ; un test « actif ? » à chaque évènement de focus ou de sélection ; rien de plus. Avec un lecteur : une file d'attente exécutée sur le fil de jeu à chaque image (la latence d'une réponse à un lecteur d'écran venue d'un autre fil est donc **jusqu'à** une image), un reparcours de tout l'arbre accessible à chaque changement de parent (GUI-F47), un cache d'éléments, et un évènement par changement de focus, d'état ou de valeur. Chaque sélection dans une liste de cent mille lignes lève son évènement de focus au lecteur.

**Défauts.**

- `GUI-F42` **Pas d'accessibilité sous Linux.** Mécanisme : fournisseurs seulement pour Windows, macOS et iOS. Conséquence : un joueur sous Linux n'a aucun lecteur d'écran pour l'interface. Réf. : hors liste. Gravité : haute pour la couverture « toutes les plateformes à égalité » (DEC-148).
- `GUI-F43` **Réponses au lecteur d'écran sur le fil de jeu, une fois par image.** Mécanisme : la requête d'un fil du système attend le prochain passage du fil de jeu, qui vide une file ; une requête déjà sur le fil de jeu est exécutée aussitôt. Conséquence : latence **jusqu'à** une image ; un fil de jeu bloqué (un chargement) bloque le fil du système, et un jeu qui rate des images rend le lecteur lent. Réf. : D2, D15. Gravité : moyenne.
- `GUI-F44` **Rien n'est accessible par défaut.** Mécanisme : le comportement par défaut d'un élément est « non accessible » ; il faut le déclarer. Conséquence : un élément de jeu oublié est invisible pour un lecteur d'écran, sans contrôle qui l'avertisse. Réf. : hors liste. Gravité : moyenne.
- `GUI-F47` **Arbre accessible reparcouru en entier à chaque changement de parent.** Mécanisme : avec un lecteur d'écran actif, tout changement de parent d'un élément (ligne de liste créée ou détruite au défilement, écran ouvert) marque tout l'arbre accessible « à refaire » ; il est alors reparcouru, toutes fenêtres comprises, à raison de cent éléments par image (réglage de console, défaut lu dans le code). Conséquence : un éditeur de quelques milliers d'éléments qui défile avec un lecteur actif reconstruit son arbre accessible en continu sur des dizaines d'images. Réf. : D16. Gravité : haute (en regard d'EX-25).
- `GUI-F45` **Interface peinte à la main ou dans le monde non exposée.** Mécanisme : l'arbre accessible ne reflète que les widgets déclarés ; le dessin à la main et la texture d'une interface dans le monde ne déclarent rien. Conséquence : ces zones n'existent pas pour un lecteur d'écran. Réf. : hors liste. Gravité : moyenne.
- `GUI-F46` **Évènement de focus levé à la main pour les lignes de liste.** Mécanisme : une ligne ne prend pas le focus clavier, l'accessibilité est collée à la sélection. Conséquence : divergence entre focus clavier et focus du lecteur. Réf. : hors liste. Gravité : basse.

**`[à vérifier]`.** Android ; consoles ; menus et bulles ; interface dans le monde ; réglage utilisateur d'annonce ; la liste complète des types d'éléments déclarés par les pièces de base ; ce que le lecteur voit d'un champ à composition ; l'état exact de la prise en charge de macOS (l'étendue du code est plus petite que celle de Windows).

**Ce que cela demande au design (minimum).** Une arborescence d'accessibilité qui existe pour **les trois systèmes de bureau**, Linux compris (Unreal n'y a aucun fournisseur ; l'interface que Linux offre n'a pas été lue `[à vérifier]`) ; un coût nul quand aucun lecteur n'écoute (aucun champ à tenir par élément en dehors de ce qui est déjà là) ; chaque pièce de base se déclare accessible d'elle-même avec nom, type et état, et un élément personnalisé ne peut pas rester muet sans le dire (un contrôle à la construction) ; réponses au lecteur sans passer par la fin d'une image ; focus du lecteur et focus clavier explicitement distincts quand ils le sont ; interface dans le monde et interface de débogage décrites elles aussi.
