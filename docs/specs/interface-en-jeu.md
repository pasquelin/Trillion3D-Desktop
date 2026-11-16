# Spec — Interface utilisateur en jeu

| | |
|---|---|
| **Chantier** | P3b |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | Slate, SlateCore, SlateRHIRenderer, UMG, Engine (couche de jeu du viewport, HUD classique, viewport de jeu), Launch (ordre de la boucle) ; AdvancedWidgets non lu |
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

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Racine d'invalidation et chemin rapide.** Les structures de suivi (liste de widgets triée, tas par ordre, drapeaux de mise à jour par widget) et la règle « on ne repropage à un parent que si la taille souhaitée change » sont bien pensées ; la recopie d'éléments cachés évite de repasser par la peinture.
- **Attributs liés inscrits.** Les attributs inscrits dans un index par groupe de widgets rendent la boucle de lecture proportionnelle aux seuls widgets qui ont une liaison.
- **Arbre et événements souples.** Aperçu/bulle, capture, focus par utilisateur, utilisateurs multiples, utilisateur virtuel pour l'interface monde : un modèle d'entrée complet.
- **Navigation configurable.** Configuration de navigation (touches, seuils analogiques, cadence de répétition), règles explicites par widget et repli spatial par la grille.
- **Listes virtualisées.** Génération de widgets pour les seules entrées visibles, recyclage, défilement inertiel.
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
  - saisie de texte et méthodes de saisie (composition, clavier virtuel) ;
  - curseur (formes, capture) et presse-papiers ;
  - mode d'entrée : capture de la souris, curseur masqué et verrouillé, focus clavier, molette. Une vue 3D d'éditeur les exige ; le mode d'entrée du contrôleur (interface seule, jeu, mixte) est donc à lire d'abord pour P3b, et non plus classé « non requis » ;
  - menus et fenêtres surgissantes ;
  - glisser-déposer ;
  - arbres et tableaux (vues en liste, virtualisation) ;
  - styles et thèmes ;
  - texte bidirectionnel et mise en forme des écritures complexes ;
  - accessibilité.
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

Trous à ne pas reproduire : l'état de l'arbre (widgets, tailles, volatilité, invalidations) n'est lisible qu'avec un outil graphique d'éditeur ; les actions sur l'interface (ouvrir un écran, activer un bouton, changer une valeur) n'existent que comme appels de script ou de code ; les réglages de coût sont des variables de console globales sans schéma ; aucun abonnement d'événements pour un client distant.
