# etude-effets-visuels — 6. Ce que les designs écrits et à venir doivent prévoir … 6.9 P3, P8, P9, P11 (pour mémoire)
Index : [etude-effets-visuels.md](002-etudes-etude-effets-visuels.md)

## 6. Ce que les designs écrits et à venir doivent prévoir

Les designs écrits au moment de cette étude sont ceux de P1 (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`,
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`). Les autres n'existent
pas encore ; ce qui suit se range par chantier.

### 6.1 P1 (déjà en cours) : ce qu'il faut réserver

| Design | Ce qu'il doit prévoir pour les effets | Section |
|--------|---------------------------------------|---------|
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | une tâche peut déclarer une version GPU (DEC-173) ; **les effets sont la tâche type** : la déclaration doit permettre deux versions de même résultat à tolérance près, et un budget de temps dédié | tâches, budget de la boucle |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | un **pas de temps fixe de simulation d'effets**, séparé du pas de jeu et du pas de rendu, avec accumulateur ; l'horloge d'effet (pause, échelle, saut, préchauffage) est un service de la boucle | horloge, découpage en pas |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | un composant « effet » : type, graine, âge, paramètres ; **pas de particule dans l'ECS** (elles vivent dans des tampons GPU) ; événement « naissance d'effet » daté | composants, événements |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | un effet est une entité avec une graine sauvegardée ; la sauvegarde ne contient **jamais** l'état des particules ; un effet à état (grille) se sauve par repère optionnel | sérialisation |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | tout est réglable : plafonds, niveaux de détail, taille de grille, résolution de rendu ; un réglage par plateforme possible | schéma |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | lancer/arrêter/régler un effet, lister les effets, lire le coût : commandes enregistrées (règle 3) | catalogue |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | générateur à graine par hachage dans `t3dd_math` ou le socle, **à un seul endroit** (DEC-154 : un seul chemin transcendant) | maths |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | crates : un module « effets » au choix (DEC-101), séparé en simulation, rendu, outils | découpage |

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
  (`docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md`).
- Décalques à grappes dans la passe de matière du tampon de visibilité, **un seul niveau de grille**.

### 6.4 P3 : image complète

- Transparence à voxels adaptatifs (B7) avec **lecture des brevets avant** (2.2).
- Ombres portées des effets par le volume de froxels.
- Carte de profondeur du dessus (pluie), champ de distance mondial s'il existe.

### 6.5 P5 : physique

- Le **contrat de la liste d'éclats** : la physique de destruction écrit une liste (forme, vitesse,
  matière) consommée par l'effet ; aucune autorité en retour (DEC-174).
- Le champ de vitesses du vent et des explosions écrit par le jeu, lu par les effets.
- Débris à très petite taille : jamais des corps rigides (DEC-174).

### 6.6 P6 : animation, audio, interface, particules

- La **spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md`** à écrire au début du chantier (DEC-139) doit partir de cette étude :
  moteur de particules, événements, collision à quatre sources, rubans, lumières, budget.
- Décalques sur personnages en espace UV (partage avec l'animation).
- Son des effets : un événement d'effet peut déclencher un son (liaison par événement, jamais par
  boucle de scrutation).
- Outil d'auteur : modules et graphe de valeurs, avec l'éditeur de P3/P8.

### 6.7 P6 : séquenceur et film

- Effets déterministes par graine, repères d'état, rendu image par image identique à tolérance
  près ; pistes d'effets (déclencher, arrêter, régler) comme pistes de séquenceur.
- Échantillonnage temporel (flou de mouvement) : les effets doivent pouvoir être évalués à
  plusieurs instants dans l'image (sous-échantillons) : réserve pour les effets sans état.

### 6.8 P10 : rendu avancé

- Lancer de rayons sur les effets (rayons matériels comme source de collision) ; éclairage
  global des volumes ; simulation de fumée haute résolution pour les plans de cinéma.
- Brevets de la lumière (DEC-149) avant toute autre technique.

### 6.9 P3, P8, P9, P11 (pour mémoire)

- Éditeur : aperçu d'effets, scène d'essai, enregistrement de graine.
- Réseau : événements d'effets (3.17) dans le protocole.
- Serveurs dédiés : aucun code d'effet (DEC-101).
- Configurateurs : effets déterministes pour les captures.

---

