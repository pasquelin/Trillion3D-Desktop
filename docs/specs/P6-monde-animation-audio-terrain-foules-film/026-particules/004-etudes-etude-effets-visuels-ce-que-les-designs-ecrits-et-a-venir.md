# etude-effets-visuels — 6. Ce que les designs écrits et à venir doivent prévoir … 6.9 P3b, P8, P9b, P11 (pour mémoire)
Index : [etude-effets-visuels.md](002-etudes-etude-effets-visuels.md)

## 6. Ce que les designs écrits et à venir doivent prévoir

Les designs écrits au moment de cette étude sont ceux de P1 (`core.md`, `ecs.md`, `frame.md`,
`ordonnanceur.md`, `commandes.md`, `reglages.md`, `scene.md`, `workspace.md`). Les autres n'existent
pas encore ; ce qui suit se range par chantier.

### 6.1 P1 (déjà en cours) : ce qu'il faut réserver

| Design | Ce qu'il doit prévoir pour les effets | Section |
|--------|---------------------------------------|---------|
| `ordonnanceur.md` | une tâche peut déclarer une version GPU (DEC-173) ; **les effets sont la tâche type** : la déclaration doit permettre deux versions de même résultat à tolérance près, et un budget de temps dédié | tâches, budget de la boucle |
| `frame.md` | un **pas de temps fixe de simulation d'effets**, séparé du pas de jeu et du pas de rendu, avec accumulateur ; l'horloge d'effet (pause, échelle, saut, préchauffage) est un service de la boucle | horloge, découpage en pas |
| `ecs.md` | un composant « effet » : type, graine, âge, paramètres ; **pas de particule dans l'ECS** (elles vivent dans des tampons GPU) ; événement « naissance d'effet » daté | composants, événements |
| `scene.md` | un effet est une entité avec une graine sauvegardée ; la sauvegarde ne contient **jamais** l'état des particules ; un effet à état (grille) se sauve par repère optionnel | sérialisation |
| `reglages.md` | tout est réglable : plafonds, niveaux de détail, taille de grille, résolution de rendu ; un réglage par plateforme possible | schéma |
| `commandes.md` | lancer/arrêter/régler un effet, lister les effets, lire le coût : commandes enregistrées (règle 3) | catalogue |
| `core.md` | générateur à graine par hachage dans `t3dd_math` ou le socle, **à un seul endroit** (DEC-154 : un seul chemin transcendant) | maths |
| `workspace.md` | crates : un module « effets » au choix (DEC-101), séparé en simulation, rendu, outils | découpage |

### 6.2 P2 : couche GPU

- Dessin **indirect** et **lancement indirect de calcul** portés partout ; écriture des arguments
  par le GPU. Metal, Vulkan, D3D12 : les trois chemins écrits (DEC-148).
- File de calcul de fond à basse priorité (DEC-173) : les effets de fond y passent.
- Horodatages GPU par effet (étiquettes).
- Atomiques sur tampons, 32 bits partout, 64 bits en option (DEC-142).
- Tri GPU stable (tri par radix) en bibliothèque de la couche : avec indices de naissance pour le
  déterminisme.

### 6.3 P3 : rendu

- Grille de lumières **unique** et lisible par les effets (T-RND-4), volume de froxels unique.
- Passe de distorsion et passe de translucidité sans ordre où les effets écrivent (T-RND-17).
- Interface avec l'upscaler : masque de réactivité et vecteur de mouvement des effets
  (`etude-image-temporelle.md`).
- Décalques à grappes dans la passe de matière du tampon de visibilité, **un seul niveau de grille**.

### 6.4 P3c : image complète

- Transparence à voxels adaptatifs (B7) avec **lecture des brevets avant** (2.2).
- Ombres portées des effets par le volume de froxels.
- Carte de profondeur du dessus (pluie), champ de distance mondial s'il existe.

### 6.5 P5 : physique

- Le **contrat de la liste d'éclats** : la physique de destruction écrit une liste (forme, vitesse,
  matière) consommée par l'effet ; aucune autorité en retour (DEC-174).
- Le champ de vitesses du vent et des explosions écrit par le jeu, lu par les effets.
- Débris à très petite taille : jamais des corps rigides (DEC-174).

### 6.6 P6b : animation, audio, interface, particules

- La **spec `particules.md`** à écrire au début du chantier (DEC-139) doit partir de cette étude :
  moteur de particules, événements, collision à quatre sources, rubans, lumières, budget.
- Décalques sur personnages en espace UV (partage avec l'animation).
- Son des effets : un événement d'effet peut déclencher un son (liaison par événement, jamais par
  boucle de scrutation).
- Outil d'auteur : modules et graphe de valeurs, avec l'éditeur de P3b/P8.

### 6.7 P6e : séquenceur et film

- Effets déterministes par graine, repères d'état, rendu image par image identique à tolérance
  près ; pistes d'effets (déclencher, arrêter, régler) comme pistes de séquenceur.
- Échantillonnage temporel (flou de mouvement) : les effets doivent pouvoir être évalués à
  plusieurs instants dans l'image (sous-échantillons) : réserve pour les effets sans état.

### 6.8 P10 : rendu avancé

- Lancer de rayons sur les effets (rayons matériels comme source de collision) ; éclairage
  global des volumes ; simulation de fumée haute résolution pour les plans de cinéma.
- Brevets de la lumière (DEC-149) avant toute autre technique.

### 6.9 P3b, P8, P9b, P11 (pour mémoire)

- Éditeur : aperçu d'effets, scène d'essai, enregistrement de graine.
- Réseau : événements d'effets (3.17) dans le protocole.
- Serveurs dédiés : aucun code d'effet (DEC-101).
- Configurateurs : effets déterministes pour les captures.

---

