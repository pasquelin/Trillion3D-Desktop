# Cheveux et poils — 3.20 à 3.26 : guides, solveur, collisions et vent, interpolation, sommeil et coupure, fourrure, chevelure animée

Partie du design `003-cheveux-et-poils-sommaire-et-validation.md`.

### 3.20 Ce qui se simule

Seuls les **guides** se simulent (§3.6). Les brins rendus suivent par interpolation (§3.23). La
simulation est **cosmétique** (classe B de `019`, `027` §3.17) : elle ne lit que la peau, les
collisionneurs d'effets, les champs et le vent ; elle n'écrit jamais dans le jeu. Elle tourne sur la
carte, **un lancement par étape du solveur pour tous les guides actifs de toutes les chevelures**
(`CHV-F7`). La borne `hair.sim.points_max` limite les points simulés par image ; au-delà, les
chevelures les moins visibles passent à la peau seule (§3.24).

### 3.21 Le solveur : tiges de Cosserat stables

Méthode publiée (Hsu, Wang, Wu, Yuksel, SIGGRAPH 2025 ; `002` §5), écrite par nous :
1. **prédiction** des positions (gravité, vent, souffles, traînée de l'air) ;
2. **positions** : contraintes d'étirement et de collision par Gauss-Seidel coloré sur la carte ;
3. **orientations** : mise à jour fermée, quasi statique, par segment (flexion et torsion) ;
4. **vitesses** depuis les positions ; amortissement.

Sous-pas : `hair.sim.substeps` (adaptatif jusqu'à `hair.sim.substeps_max` quand la vitesse de la
racine monte). Itérations : `hair.sim.iterations`. Pas fixe tiré de la boucle d'image ; au film, pas
fixe de `367`.

**Réglages compris par la personne.** Par groupe : **raideur** (de 0 « souple » à 1 « raide »),
**tenue** (retour à la coiffure), **amortissement**, **poids**, **frisure tenue**. Le cuiseur les
traduit en modules physiques ; la personne ne règle pas des gigapascals (`001` §12). Le mode
« physique » expose les grandeurs réelles pour qui les veut.

**Préchargement de la gravité.** La forme au repos est corrigée à la cuisson pour qu'une coiffure
ne tombe pas au premier pas (méthode courante, faite par le cuiseur).

### 3.22 Collisions, vent et souffles

| Source | Lue chez | Usage |
|---|---|---|
| corps du personnage | `027` §3.17, liste des collisionneurs d'effets (sphères, capsules) attachés au squelette | contrainte de collision, frottement réglable |
| décor proche | même liste (boîtes, enveloppes, tuiles de hauteur) | idem, à portée `hair.sim.world_collision_radius_m` |
| autres cheveux | grille de vitesse par chevelure : viscosité et volume tenu (méthode classique) | niveaux `haut` et au-dessus |
| vent | fenêtre météo de `024` (DEC-334), échantillonnée à la position de la tête | force de traînée |
| souffles, explosions | champs de `027` §3.16, même formule que sur la carte | impulsion datée |

### 3.23 L'interpolation des brins

- Niveaux `minimal` à `moyen` : **linéaire** depuis un ou deux guides, décalage au repos dans le repère
  du guide.
- Niveaux `haut` et `sans plafond` : **guidée par la physique** (Hsu et coll., SIGGRAPH 2024 ;
  `002` §5) : une correction par forces qui garde la forme fine quand le guide se déforme beaucoup ;
  environ 20 % de plus publié.
- Sans simulation : les brins suivent les racines seules (corps rigide de la tête).

### 3.24 Sommeil, coupure par distance, téléportation

- **Sommeil** (D16) : si la racine bouge moins que `hair.sim.sleep_motion_mm` pendant
  `hair.sim.sleep_frames` images et que le vent est calme (`weather_wind_calm` de `024`), la chevelure
  dort : aucune étape, aucune interpolation.
- **Coupure** : sous `hair.sim.min_screen_fraction` de l'écran, la chevelure passe à la peau seule ;
  au retour, elle repart de sa forme au repos fondue sur `hair.sim.wake_blend_frames` images.
- **Téléportation** : un saut de racine au-delà de `hair.sim.teleport_m` remet la chevelure à son
  repos.
- **Graine** : le tirage du bruit de vent par chevelure part de l'identité de l'entité. Deux machines
  voient le même mouvement au même pas et au même vent (`CHV-F15`, D12).

### 3.25 La fourrure

**Le besoin.** Un animal porte des millions de poils courts. Unreal n'a pas de voie propre
(`CHV-F12`) ; MachineGames juge les brins sur animaux « pas un succès complet » (`002` §2.1).

**Notre voie** (module `hair_fur`) :
1. **Peinture.** La personne peint, sur le maillage de l'animal, une carte de **densité**, de
   **longueur** et de **direction** (outil de la vue 3D, commandes `hair.fur.paint`).
2. **Génération à la cuisson.** Le cuiseur tire les racines selon la densité (tirage stratifié, donc
   préfixe régulier, §3.5), pousse chaque poil selon la direction et la longueur, ajoute une frisure
   réglable. Les poils sont des brins courts, en grappes par zone du corps.
3. **Rendu.** Le même rastériseur et le même niveau continu, avec un exposant plus fort
   (`hair.fur.lod_exponent`) : de loin, peu de poils épais.
4. **Coques au très loin.** Sous `hair.fur.shells_below_px`, quelques coques texturées
   (`hair.fur.shell_count`) remplacent les poils ; elles sont cuites depuis les mêmes poils.
5. **Mouvement.** Pas de simulation par poil : les poils suivent la peau, plus une oscillation par
   zone tirée du vent et de la vitesse de la peau (`hair.fur.sway`). Les longues mèches d'un animal
   sont un groupe de cheveux ordinaire, simulé.
6. **Ombre.** Un volume de densité par partie du corps (§3.16).

La valeur par défaut pour une foule d'animaux est une question au mainteneur (§13.5, A).

### 3.26 La chevelure animée importée

**Le besoin.** Un outil de film exporte une chevelure déjà animée (positions par image).

**Voie.** `018` lit les courbes avec leurs échantillons de temps (demande au §13.3 : la sorte
`hair_curves` porte ses images quand le fichier en a). Le cuiseur produit une sorte `hair_cache` :
positions par image, largeurs et couleurs en option ; topologie et ordre de préfixe tirés de la sorte
`hair` associée. **Aucun codec propre** : les positions s'encodent par le **codec de l'animation** de
`019` (§3.10), en pistes de position, comme les sommets des corps mous du cache de `027` (§3.16.2).
`027` a déjà demandé ces pistes de position à `019` ; ce design rejoint cette demande (R-CHV-11),
avec un ordre de pistes par page de préfixe pour que le flux ne lise que les premières pages.
`hair.cache.prefetch_s` règle l'avance de lecture, par le flux de `017`.

**Lecture.** Une piste `hair_cache` de `367` donne le temps. La passe `hair_interpolate` lit les deux
images voisines et les mélange ; la simulation est coupée pour cette instance. Le préfixe s'applique
aussi : une chevelure lointaine ne lit que ses premières pages.
