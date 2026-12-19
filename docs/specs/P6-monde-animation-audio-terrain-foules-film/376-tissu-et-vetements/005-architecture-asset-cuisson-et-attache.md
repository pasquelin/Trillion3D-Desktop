# Tissu et vêtements — 3.1 à 3.9 : vue d'ensemble, modules, asset, matière, masques, cuisson, liaison, attache, chemins

Partie de la spec `003-tissu-et-vetements-sommaire-et-validation.md`.

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 fichiers (glTF, FBX, USD, OBJ, patrons)
        │ 018 §3.39 : import, attributs de sommet
        ▼
 t3dd_cloth_cook (programme de cuisson de 018)
   maillage de simulation par niveau · couleurs · liaison du rendu · masques
   patrons cousus et drapés · formes de taille · état de départ · cuisson de foule
        │ sorte `garment` (et `cloth_cache`, `outfit`)
        ▼
 t3dd_cloth (jeu)                                   019 : peau du corps et du maillage de simulation
   ClothInstance (ECS) ──► tampon d'envoi ──► carte :   │ sommets déformés (cibles animées)
                                                        ▼
   cloth_gather → cloth_predict → cloth_contacts → cloth_solve (couleurs × itérations)
        → cloth_finish → cloth_write ──► table des sommets déformés de 019 ──► rendu (014, 015, 024)
              ▲            ▲                 ▲
   027 §3.17 collisionneurs, champs     024 fenêtre météo (vent)
```

Le tissu est **cosmétique** (classe B, `019` ; `027` §3.17) : il ne lit que la peau, les collisionneurs
d'effets, les champs et le vent ; il n'écrit jamais dans le jeu.

### 3.2 Modules au choix (DEC-101)

| Module | Crate | Pris par défaut ? | Actif par défaut ? | Coût éteint | Requiert |
|---|---|:---:|:---:|---|---|
| `cloth` | `t3dd_cloth` | oui (`027` §3.6.1) | non (`027` §3.6.1) | aucun système ; `physics.effects_colliders` non planifié s'il n'a pas d'autre lecteur (`027` §3.18.2) | `physics` (`027`) ; lit `animation` quand le projet le prend (vêtement porté) ; le tissu du décor s'en passe |
| `material_fuzz` | `t3dd_material_fuzz` | oui | oui | aucun pixel de classe `fuzz` : la classe n'est pas dans la forme des vues (`015` §3.20) ; aucune passe | `material` |

Le statut de `cloth` vient de `027` : cette spec ne le change pas. Un nouveau projet de personnages
l'active par son modèle de projet. Le duvet sert aussi sans tissu simulé (un canapé de velours) : il est
donc un module à part.

Poids : `t3dd_cloth` porte ses noyaux Slang et le repli processeur ; `t3dd_material_fuzz` porte une
bibliothèque de lobes et une table cuite. Le cuiseur `t3dd_cloth_cook` vit dans le programme de
cuisson de `018` : il n'entre jamais dans le jeu livré.

### 3.3 L'asset de vêtement (sorte `garment`)

| Partie | Contenu | Remarque |
|---|---|---|
| maillage de rendu | renvoi à la sorte `mesh` du vêtement, ses niveaux de rendu | le rendu ne change pas de format |
| maillages de simulation | un par niveau de simulation (§3.21) : positions de repos, triangles, arêtes, masses | soudés : un sommet par point de tissu, coutures fermées |
| couleurs | pour chaque niveau : sommets rangés par couleur, plage par couleur | aucun sommet voisin dans la même couleur |
| liaison du rendu | par sommet de rendu et par niveau de simulation utilisé : triangle, deux coordonnées barycentriques, décalage le long de la normale, poids de mélange | 12 octets (§3.7) |
| masques | canaux par sommet de simulation (§3.5) | demi-flottants |
| matière | préréglage et valeurs du tissu, par panneau ou par zone (§3.4) | unités physiques |
| couche | rang, épaisseur, rang par panneau optionnel (doublure) | §3.17 |
| peau du maillage de simulation | poids de peau transférés du corps, à la cuisson | lue par `019` (R-TIS-1) |
| formes de taille | une forme par poids de morphologie du corps (§3.25) | morphs creux de `019` |
| état de départ | positions drapées sur la pose de liaison, vitesses nulles | aucune mise en route au premier pas |
| patrons | panneaux 2D, coutures, si l'asset vient de patrons (§3.25) | gardés pour rouvrir et recuire ; absents du jeu livré |
| proxy de corps | volume de distance cuit, en option (§3.14) | seulement si la recette le demande |

**La tenue** (sorte `outfit`) est une liste de vêtements, avec leurs rangs, pour un même squelette.
Elle ne copie rien : elle nomme des assets `garment`. Une tenue se change par `cloth.outfit.set`.

**Le cache de tissu** (sorte `cloth_cache`) : §3.26.

### 3.4 La matière du tissu

La personne choisit un **préréglage** (coton, lin, soie, jean, laine, cuir, toile de voile, velours,
élasthanne) puis ajuste des **curseurs compris** :

| Curseur | De … à … | Ce que le cuiseur en tire |
|---|---|---|
| souplesse | raide à souple | modules d'étirement et de cisaillement (N/m) |
| tenue du pli | mou à tenu | module de flexion (N·m) |
| poids | léger à lourd | masse surfacique (g/m²) |
| glisse | accroche à glisse | frottement |
| épaisseur | mince à épais | épaisseur de contact (mm) |
| prise au vent | faible à forte | coefficients de traînée et de portance |
| élasticité | inextensible à élastique | rapport entre étirement et flexion, borne d'étirement |

Le mode avancé montre les valeurs physiques : étirement en **chaîne, trame et biais** (anisotropie,
`001` §13), flexion, **flambage** (`buckling_ratio` : l'angle de flexion où le tissu cède, en part de
l'angle de repos ; `buckling_stiffness` : la raideur de flexion au-delà, §3.13), masse surfacique,
frottement, amortissement, traînée, portance, pression d'un vêtement fermé. La direction de la
chaîne vient des UV du patron, ou d'une direction peinte.

**Origine des valeurs des préréglages.** Mesures publiées de tissus réels (par exemple Wang, O'Brien,
Ramamoorthi, « Data-driven elastic models for cloth », SIGGRAPH 2011, dix tissus mesurés ; à lire au
lot `-donnees`), puis réglées par `bench/tissu-matieres`. Chaque valeur porte son origine dans la table
des préréglages, livrée en donnée (`163`). Aucune valeur en dur.

**Une valeur par zone.** Une zone peinte ou un panneau peut porter sa propre matière (col raide,
manche souple). C'est le « remplacement de réglage pour une zone » d'Unreal (`001` §13), en donnée.

### 3.5 Les masques peints

Un **seul outil** de peinture (`TIS-F14`), des **canaux nommés** par sommet de simulation :

| Canal | Sens | Unité |
|---|---|---|
| `max_distance` | distance que le point peut quitter sa position animée ; 0 = suit la peau | m |
| `backstop_distance` | distance de l'arrière-butée, le long de la normale animée, vers l'intérieur | m |
| `backstop_radius` | rayon de la sphère d'arrière-butée | m |
| `anim_drive` | raideur de rappel vers la pose animée | 0 à 1 de la valeur de matière |
| `stiffness_scale` | échelle locale de la matière (étirement, flexion) | 0 à 2 |
| `self_contact` | 0 : ce point ignore le contact contre soi | 0 ou 1 |
| `skin_blend` | mélange final peau et simulé, par sommet | 0 à 1 |
| `zone` | identifiant de zone de matière | entier |
| `pressure_scale` | part locale de la pression d'un vêtement fermé (§3.13) | 0 à 1 |

**Sources d'un masque**, par priorité : peinture de l'éditeur (document `cloth_paint` du projet,
adressé par contenu), attribut de sommet importé par `018` (nom réglable dans la recette),
**texture** (une image en niveaux de gris, ou un canal d'une image, lue aux UV de chaque sommet de
simulation à la cuisson, avec une plage `min`–`max` qui donne l'unité du canal ; recette :
`mask_textures`), valeur de la recette. Une texture suit le patron : un artiste peint un masque dans
son outil de texture et le donne tel quel. Une touche (`cloth.paint.stroke`) change le document ; la recuisson incrémentale ne refait que
les masques et la liaison touchés (D10).

**Le cuiseur vérifie** : un point libre sans `max_distance` ni attache longue portée vers un point fixe
est signalé (`cook.cloth_free_island`, `001` CL-3) ; un vêtement sans corps de collision ni
arrière-butée est signalé (`cook.cloth_no_body`, `001` CL-9). Avertissements, pas des refus.

### 3.6 La cuisson

`t3dd_cloth_cook`, dans le programme de cuisson de `018` (DEC-332). Étapes fixes, dans cet ordre ;
chaque étape a son empreinte, donc sa recuisson propre :

1. **Lire** le maillage de rendu, ou les **patrons** (§3.25).
2. **Construire le maillage de simulation** : soudure des sommets confondus, fermeture des coutures,
   réduction par niveau (effondrement d'arêtes qui garde les bords, les coutures et les frontières de
   masque ; borne `sim_vertices` par niveau dans la recette). Le maillage importé peut aussi être donné
   tel quel (`sim_mesh = imported`).
3. **Colorier** chaque niveau : coloration gloutonne des sommets par ordre de degré, graine tirée du
   contenu ; résultat identique à la recuisson. Huit à neuf couleurs attendues pour un tissu
   triangulé (`002` §2.2). Pour une **tenue**, la coloration se fait sur le **graphe uni** des pièces
   et de leurs attaches (§3.10.1, §3.13) : tous les rangs partagent les mêmes couleurs.
4. **Transférer la peau** du corps au maillage de simulation (plus proche point de surface, poids
   lissés) ; et au maillage de rendu si l'import n'en a pas.
5. **Cuire les masques** (§3.5) sur chaque niveau, par la liaison inverse.
6. **Cuire la liaison** du rendu (§3.7).
7. **Draper** si la recette le demande (§3.25) ; sinon, la forme importée est la forme de repos.
8. **Précharger la gravité** : corriger les longueurs de repos pour que le vêtement ne s'affaisse pas
   au premier pas (méthode courante, même idée que `371` §3.21).
9. **Cuire l'état de départ** : positions drapées sur la pose de liaison.
10. **Cuire les formes de taille** (§3.25) si le corps a des poids de morphologie.
11. **Cuire la foule** si la recette nomme un jeu de clips (§3.24).
12. **Ranger** les données par niveau en pages lisibles sans désérialisation (`017`, D13).

Le cuiseur fait tourner **le même solveur** que le jeu, sur la carte du poste de cuisson, ou sur le
processeur à défaut. Un drapé ou une cuisson de foule est donc reproductible : mêmes entrées, même
appareil, mêmes octets (`cloth_cook_is_byte_identical`). D'un appareil à l'autre, les octets peuvent
différer : `018` sait le dire (DEC-332, livraison incrémentale si la recuisson complète de contrôle
donne les mêmes octets).

**Recette `garment`** (`018` §3.51) : `sim_mesh` (`reduced`, `imported`, `patterns`), `sim_vertices`
par niveau, `fabric`, `zones`, `layer`, `thickness_mm`, `bind_to` (maillage du corps), `body_proxy`
(`capsules`, `distance_volume`), `drape` (`off`, `on`, `contact_exact`), `size_shapes`, `crowd_clips`,
`mask_attributes` (noms des attributs importés), `mask_textures` (images et plages par canal),
`pressure` (vêtement fermé), `render_binding` (`single`, `multi`, §3.7).

**Recette `outfit`** : pièces, rangs, tailles, `attachments` (paires nommées sommet-sommet ou
sommet-face entre deux pièces, raideur, longueur de repos, §3.13).

### 3.7 La liaison du rendu

Le maillage de rendu est plus fin que le maillage de simulation. Deux formes, choisies **par niveau**
(`cloth.render.binding`, §9.7) et cuites selon la recette (`render_binding`).

**Liaison simple** (niveaux `minimal` à `medium`, foule) : chaque sommet de rendu suit **un triangle
de simulation** :

| Champ | Taille |
|---|---|
| index du triangle | 4 octets |
| deux coordonnées barycentriques (la troisième s'en déduit) | 2 × 2 octets (`unorm16`) |
| décalage le long de la normale interpolée | 2 octets (`f16`, m) |
| poids de mélange peau/simulé (`skin_blend`) | 1 octet |
| réservé, aligne à 12 | 1 octet |

**12 octets par sommet de rendu et par niveau de simulation utilisé**, contre environ 60 chez Unreal
(`TIS-F10`). Le repère tangent du rendu tourne avec la rotation du triangle (§3.27). Aucun opérateur
appris (brevet US 8,831,919, §2.9). Le détail fin des plis vient du maillage de rendu et de ses
normales.

**Liaison à trois triangles** (niveaux `high` et `unbounded`) : un sommet de rendu suit les trois
triangles de simulation les plus proches, pondérés. Un seul triangle donne des facettes quand le
maillage de rendu est bien plus fin ; trois triangles lissent la surface et les normales.

| Champ | Taille |
|---|---|
| trois index de triangle | 3 × 4 octets |
| deux coordonnées barycentriques du triangle principal | 2 × 2 octets (`unorm16`) |
| deux coordonnées barycentriques de chacun des deux autres (ils pèsent moins) | 2 × 2 × 1 octet (`unorm8`) |
| deux poids de triangle (le troisième s'en déduit) | 2 × 1 octet (`unorm8`) |
| décalage le long de la normale, commun | 2 octets (`f16`, m) |
| poids de mélange peau/simulé | 1 octet |
| réservé, aligne à 4 | 3 octets |

**28 octets par sommet de rendu**, encore moins de la moitié d'Unreal. Les poids viennent de la
distance de chaque triangle, lissée à la cuisson. La liaison simple reste cuite avec la liaison à trois
triangles : le passage d'un niveau à l'autre ne recuit rien.

**Mesure** : `bench/tissu-niveaux` publie FLIP entre le rendu par liaison simple, le rendu par liaison
à trois triangles et un rendu de référence (maillage de rendu simulé directement, niveau
`unbounded`), en gros plan et à mi-distance. Les seuils de `cloth.render.binding` par niveau en
viennent.

Un sommet de rendu à cheval sur une couture prend ses triangles **du même panneau** : aucune
déchirure visible à la couture.

### 3.8 L'attache

| Porteur | Cible animée de chaque sommet de simulation | Exemple |
|---|---|---|
| personnage à peau | sommet déformé par `019`, à l'image N (R-TIS-1) | chemise, robe, cape |
| os d'un squelette, sans peau | repère de l'os | bannière portée, sac |
| entité quelconque | repère de l'entité (`Placement`) | drapeau, rideau, voile, bâche |

`ClothInstance { asset, bound_to, outfit_slot, flags }` (§4). Une tenue pose une instance par pièce.

**Aucune simulation partagée entre personnages.** Unreal laisse un composant « suiveur » copier la
simulation d'un « chef » au même maillage (`001` §4.5, §6.7). Cette spec ne le reprend pas, pour deux
raisons. D'abord, `019` §3.34 donne à chaque figurant une **phase** tirée de sa graine : deux figurants
n'ont jamais la même pose, et des plis copiés d'une autre pose traverseraient le corps. Ensuite, la
foule passe déjà par les os cuits (§3.24), au coût d'une peau : copier une simulation ne ferait rien
gagner. Aucune donnée ne pointe donc un autre vêtement (D1).
Un vêtement attaché à un personnage est **un maillage de plus** de ce personnage pour `019` : même
squelette, même pose, aucune évaluation de plus.

**Le maillage de simulation passe par la peau de `019`** comme un maillage **non dessiné** (demande
R-TIS-1) : ses sommets animés arrivent dans la table des sommets déformés, positions courantes et
précédentes. Cette spec n'écrit **aucune** peau.

### 3.9 La table des chemins

Choisie au démarrage par les capacités lues (DEC-142, DEC-148) ; jamais un nom de machine. Le
répartiteur de DEC-173 choisit entre carte et processeur à chaque image, sous le budget.

| Capacité lue | Chemin | Ce qui change |
|---|---|---|
| calcul, lancement indirect, atomiques 32 bits | `gpu` | chemin de référence |
| sous-groupes et mémoire partagée de groupe suffisante | `gpu_workgroup` | un groupe de travail par petit vêtement, barrières internes (R10, à mesurer) |
| file de calcul asynchrone | `gpu_async` | simulation sur la file asynchrone, si `012` la porte |
| mémoire unifiée lue au démarrage | `hetero` | partage processeur et carte par couleur (He et coll. 2025) ; **éteint par défaut**, à mesurer (`bench/tissu-hetero`) |
| WebGPU | `web` | calcul sans file asynchrone, borne plus basse, sans contact contre soi |
| pas de calcul utilisable, serveur, essais | `cpu` | même solveur sur le processeur, tâches par couleur, borne `cloth.sim.cpu_vertices_max` ; **visible** (`cloth.status`, `physics.status`) |

Chaque chemin est écrit, compilé et essayé en CI même sans le matériel (`cloth_paths_are_declared`).
Le chemin pris et sa raison sont publiés par l'événement `cloth.path_chosen`.
