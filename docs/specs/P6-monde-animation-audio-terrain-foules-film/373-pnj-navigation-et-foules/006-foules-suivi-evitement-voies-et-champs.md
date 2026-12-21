# PNJ, navigation et foules — 3.19 à 3.27 : la foule (partie 3/6)
Index : [Sommaire et validation](003-pnj-navigation-et-foules-sommaire-et-validation.md)

### 3.19 Le suivi de chemin et le couloir

Le suivi (`crowd_follow`) garde, par PNJ, un **couloir de polygones** : la suite des polygones du
chemin, dans une réserve bornée (`crowd.follow.corridor_max_polys`).

- **Point visé** : le prochain coin du couloir par tirage de fil, recalculé quand l'agent avance ;
  aucune recherche de chemin pour cela.
- **Dérive** : si l'agent sort du premier polygone (poussé, évitement), le couloir se corrige
  localement par un parcours des voisins (quelques polygones) ; on ne replanifie pas.
- **Replanification** seulement si : le couloir est coupé par une tuile republiée (`Stale`), un lien
  du couloir se ferme, ou le but bouge au-delà de `crowd.follow.goal_moved_m`.
- **Arrivée** : rayon d'arrivée = tolérance du but + rayon de l'agent ; le PNJ ralentit sur
  `crowd.follow.arrive_slow_m`.
- **Blocage** : avance mesurée sur une fenêtre glissante de `crowd.follow.stuck_window_s` ; sous
  `crowd.follow.stuck_progress_m`, le PNJ est « bloqué » ; le programme reçoit l'événement
  `MoveStuck` et choisit (attendre, contourner, abandonner). Aucune règle cachée.
- **Couloir large** (notion du couloir de navigation, étude `002` §9) : pour les niveaux 0 et 1, le
  couloir garde une largeur libre lue sur le maillage ; l'évitement peut s'y écarter sans replanifier.

### 3.20 L'intention de mouvement : un seul mécanisme pour le PNJ et le joueur (EX-26 de Trillion3D)

`MoveIntent` est la sortie de la foule et l'entrée du corps : vitesse voulue (locale, en m/s), cap
voulu, posture (debout, accroupi, nage), action en cours (aucune, lien, objet intelligent).

- **Niveaux 0 et 1** : le personnage rapide de 027 lit `MoveIntent` comme il lit l'entrée du joueur ;
  pente, marche et plates-formes restent l'affaire de 027. La forme allégée de 027 (§3.13.3) est
  choisie au niveau 1 (demande D-14 de 027, déjà écrite).
- **Niveau 2** : aucun corps ; la position avance de `MoveIntent × dt` puis se **projette** sur le
  maillage (`project`, en lot) ; la hauteur vient du polygone de détail.
- **Animation** : 019 lit `MoveIntent` pour choisir le clip (niveau 2 : `CrowdClipTable`, 019
  §3.35.6) et pour la trajectoire du mouvement apparié (niveaux 0 et 1). La vitesse et le virage sont
  bornés par le profil (`crowd.move.max_accel_mps2`, `crowd.move.max_turn_dps`) pour éviter le
  patinage des pieds.

### 3.21 L'évitement : trois réalisations derrière une interface (`NAV-F2`, T-IA-5)

Une seule interface : chaque PNJ donne sa vitesse voulue et sa forme ; l'évitement rend la vitesse
choisie. Trois réalisations, choisies par niveau et par densité :

| Réalisation | Pour qui | Principe | Module |
|-------------|----------|----------|--------|
| ORCA à formes | niveaux 0 et 1 | demi-plans des vitesses sûres sur un horizon ; capsule ou rectangle orienté pour les longs agents ; voisins choisis par **temps de collision**, pas par distance ; murs du couloir comme demi-plans | `crowd` |
| positions | niveau 2 en foule dense | agents en disques ; contraintes de non-recouvrement projetées une fois par pas (Weiss et coll. 2017) ; stable quand ORCA n'a plus de solution | `crowd_dense` |
| léger | niveau 2 peu dense | séparation des voisins de la case seule | `crowd` |
| aucun | niveau 3 | — | — |

- **Voisins** : lus dans l'**index de cases unique du monde** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19), jamais une grille à
  nous ; au plus `crowd.avoid.max_neighbors` par agent, les plus proches en temps de collision.
- **Par blocs** : colonnes SoA, SIMD de `t3dd_math` ; tous les workers ; aucun verrou ; écriture dans
  un tampon double, appliqué dans l'ordre des identifiants (déterminisme, §3.38).
- **Densité** : par case, comptée à chaque pas ; au-dessus de `crowd.dense.density_per_m2`, la case
  passe à la réalisation « positions » (si le module est là).
- **Obstacles d'évitement** : un objet mobile (`NavObstacle` rapide, véhicule) est un agent sans but,
  vu par l'évitement sans changer le maillage.
- **Le personnage du joueur** entre dans l'évitement comme un **agent sans but** : les PNJ le voient
  et s'écartent ; lui ne reçoit aucune vitesse de l'évitement (son mouvement vient de ses entrées).
  Sa priorité est réglable (`crowd.avoid.player_priority`) : à la priorité haute, les PNJ prennent
  toute la part de l'écart.
- **Candidate de plus** : la dynamique projective multi-agents (Weiss, MIG 2025 : intégration
  implicite, ressorts créés à la volée entre agents) entre au banc `evitement` contre ORCA et la
  dynamique par positions ; elle remplace la réalisation « positions » seulement si le banc le montre.
- **Cas difficiles** : le banc `evitement` joue les cas qui cassent les algorithmes de foule
  (Chen et Weiss, « How to Break Crowd Simulation Algorithms », SIGGRAPH 2025) : groupes qui se
  croisent à angle droit, dépassement, flux opposés dans un couloir, goulet.
- **Référence de réalisme** : la loi du temps de collision (Karamouzas et coll. 2014) sert de
  référence dans le banc `evitement` (débit d'un goulet, formation de files, contre des mesures de
  piétons) ; elle n'est pas un solveur ici.
- **Comparateurs** : `dodgy_2d` 0.5.5, `dodgy_3d` 0.5.2, RVO2 (C++) ; jamais liés au moteur livré.

### 3.22 Les champs de flux (module `crowd_flow`)

Quand beaucoup d'agents visent le **même but** (sortie de stade, point de ralliement, place), un champ
de flux remplace leurs chemins.

- **Création** : par le programme (`FlowGoal`) ou automatiquement quand plus de
  `crowd.flow.auto_min_agents` demandes visent le même but à `nav.paths.share_radius_m` près.
- **Calcul** : par tuile, sur une grille de `crowd.flow.cell_m` posée sur le maillage ; coûts des zones
  du profil ; propagation de Dijkstra depuis le but, tuile par tuile, en tâche de fond ; les tuiles
  lointaines du but s'arrêtent à leurs portails (le niveau haut des chemins donne la suite de tuiles).
- **Lecture** : un agent lit la direction de sa case ; coût nul par agent hors de la lecture.
- **Mémoire** : un champ par but et par tuile ; une réserve bornée (`crowd.flow.max_fields`) ; le moins
  servi part le premier. La mémoire est comptée et publiée (`crowd.flow.bytes`).
- **Carte graphique** : la propagation par méthode itérative rapide est écrite (DEC-142), choisie par
  `nav-champs` seulement ; l'étude `002` §5 dit que le gain publié est faible pour les chemins de jeu.

### 3.23 Les voies, les trottoirs et les carrefours (module `crowd_lanes`, `PNJ-F13`, T-MON-14)

Une **voie** est une courbe orientée sur laquelle marchent les figurants (trottoir, allée, quai) ou
roulent les véhicules (route). Le **graphe de voies** est cuit avec la cellule (T-MON-14).

- **Une seule donnée de marche** : une voie piétonne est **déduite** du maillage du profil « humain »
  (squelette médian des régions marchables longues et étroites, marquées par une zone `Sidewalk`), ou
  posée par l'auteur sur des courbes du monde (routes de 372). À chaque publication d'une tuile, les
  voies de la tuile sont revérifiées ; une voie coupée se ferme (`lanes_follow_navmesh_changes`).
- **Données** : par voie, une courbe (points en `f32` locaux à la cellule), une largeur, un sens, des
  étiquettes (piéton, véhicule, file d'attente), une densité voulue.
- **Carrefours** : un carrefour a des feux ou des priorités en données ; il ouvre et ferme ses voies ;
  les piétons attendent dans des **places d'attente** déclarées ; un feu est un état réplicable.
- **Changement de voie** : les figurants changent de voie aux nœuds, au hasard pondéré par la
  graine et la densité voulue.

### 3.24 La population semée et la circulation (T-MON-14, T-IA-8)

- **Population semée** : le nombre de figurants d'une cellule vient d'une table du projet (heure du
  monde, sorte de lieu, densité voulue de ses voies). Leur identité, leur apparence, leur emploi du
  temps et leur place sur les voies se tirent de `(graine de cellule, heure du monde, rang)`. Deux
  machines qui voient la même cellule à la même heure voient la même foule, sans réseau (§3.38).
- **Seules les exceptions voyagent** : un figurant dont le jeu a touché l'état (blessé, a parlé, suit
  le joueur) devient une exception : il garde une entité persistante, répliquée un par un.
- **Circulation des véhicules** : quatre niveaux décidés par le budget, jamais par la distance seule
  (T-MON-14) : **flux** (débit par voie, aucun véhicule), **agrégé** (pelotons sur voie), **simulé**
  (véhicule sur voie, suivi et feux), **physique** (véhicule de 027). La frontière avec 372 est la
  question Q-PNJ-3 (§13.4) ; ce design écrit les niveaux flux à simulé ; le niveau physique est 027.
- **Passage de niveau sans saut** : un figurant semé qui devient visible reçoit la position que son
  emploi du temps lui donne à l'heure courante ; la pose part de la phase tirée de la graine (019).

### 3.25 La simulation lointaine (niveau 3)

Un PNJ du niveau 3 n'a ni corps, ni perception, ni évitement. Son emploi du temps (§3.30) le place
sur une voie ou dans un lieu à l'heure courante. La famille `crowd_far` avance sa position sur la voie
à 1 Hz, par lots. Un PNJ persistant hors des cellules chargées n'avance qu'en **rattrapage** : à son
rechargement, son emploi du temps donne sa position à l'heure courante ; rien ne tourne pendant son
absence.

### 3.26 La promotion et la rétrogradation sans saut

- **Montée** (3 → 2 → 1 → 0) : la position est celle de l'emploi du temps ou de la voie, projetée sur
  le maillage ; le programme reprend à l'état que l'emploi du temps désigne (« au marché, en train
  d'acheter ») ; la perception démarre vide, avec un délai de réaction ; l'animation passe par
  l'inertialisation de 019 (§3.7).
- **Descente** : l'état du programme est résumé dans `NpcMemory` (lieu, activité, cible) ; le chemin
  en cours devient un but sur voie ; rien n'est perdu d'un état que le jeu a touché.
- **Réserve de modèles** : les entités de niveau 0 et 1 se recyclent (comme le recyclage d'AC Unity,
  étude de base §3.7) ; aucune création ni destruction d'entité au passage de niveau, seulement un
  changement d'archétype par lots (§3.7).
- Essai : `level_change_never_teleports`.

### 3.27 La foule sur la carte graphique (module `crowd_gpu`)

L'évitement et le suivi du niveau 2 ont une réalisation sur la carte : ORCA ou positions en nuanceur
de calcul (Slang), tri des agents par case sur la carte. Les résultats du pas N servent au pas N+1 ;
jamais une lecture dans le même pas (DEC-173, D3).

**Déclenchement interdit** avant la relecture du brevet US 8,810,590 (AMD, cases sur la carte et
chemin global, T-NON-13). Le code est écrit et testé sur la machine de mesure ; `crowd.gpu.enabled`
vaut faux et ne peut passer à vrai sans la marque de relecture (`crowd.gpu.patent_cleared`, réglage du
projet, faux par défaut). Le répartiteur de DEC-173 choisit ensuite le chemin par mesure.
