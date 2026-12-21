# Outils de débogage — architecture (1) : dessin, journal visuel, vues, inspection, points d'arrêt

Index : [006-outils-de-debogage-sommaire-et-validation.md](006-outils-de-debogage-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Modules et crates

**Module au choix (DEC-101).** Le débogage est un module, pas le socle. Il porte la marque `test` de P1
(§3.15 de `001-socle`) : présent en développement et en sortie « test », absent de la sortie
« production ». Un nouveau projet le prend par défaut, car tout créateur en a besoin pendant le
développement. Absent, ses macros se compilent en rien, ses commandes répondent « module absent » et ses
réglages n'existent pas. Pris mais éteint, il coûte une lecture atomique par appel de dessin et rien
d'autre (§3.3.2).

| Crate | Couche | Rôle | Dépend de |
|-------|--------|------|-----------|
| `t3dd_debug_draw` | 1 | macros de dessin et de journal visuel ; enregistrements ; tampons par worker ; jeu de bits des catégories | `t3dd_base`, `t3dd_math` |
| `t3dd_debug` | module `debug` | catalogue des vues, journal visuel, abonnements, points d'arrêt, capture après coup, enregistrement, retour dans le temps, branches, divergence, flux de mesures, capture de la carte ; commandes des domaines `debug`, `inspect`, `trace`, `replay` | `t3dd_debug_draw`, `t3dd_ecs`, `t3dd_frame`, `t3dd_command`, `t3dd_profiling`, `t3dd_journal` |
| `t3dd_debug_render` | rendu | la passe de débogage du graphe (012) : magasin des formes persistantes sur la carte, primitives au pixel, tampon d'ajout des shaders, texte | `t3dd_debug_draw`, `t3dd_render_graph`, `t3dd_gpu` |
| `t3dd_debug_overlay` | module `debug_overlay` | surimpression en jeu à la manette, au toucher, au clavier ; lit seulement par commandes | `t3dd_debug`, interface en jeu (016) |
| `t3dd_debug_gpu_capture` | crate-frontière (§10.2) | chargement de RenderDoc et de PIX s'ils sont présents ; appel de Metal | `t3dd_gpu` |

Le module `debug_overlay` dépend du module `debug`. Il est au choix séparé : un serveur sans fenêtre
prend `debug` sans `debug_overlay`.

**Très petite et très grosse machine (DEC-105, DEC-141, DEC-148).** Rien n'est supposé : la mémoire de
la capture est une part de la mémoire lue au démarrage (`memory.total_bytes`), bornée par un plancher et
un plafond. Sur une machine à un cœur, la resimulation d'examen et la compression tournent dans les
familles à budget de P1 ; elles ralentissent, jamais le pas. Sur une grosse machine, la resimulation
d'examen prend les workers libres, et la relecture de plusieurs pas se répartit en tranches entre deux
photos (§3.12.3).

### 3.2 La donnée de débogage

Toute donnée de débogage est un enregistrement de taille fixe, daté, typé. Elle n'est jamais du texte
mis en forme ; la mise en forme se fait à la lecture, comme le journal de P1.

**En-tête commun `DebugStamp`** (16 octets) : numéro de pas (`u64`), piste (`u16`), catégorie (`u16`),
drapeaux (`u16`), réserve. L'heure murale ne figure pas dans chaque enregistrement : le bloc du pas la
porte une fois (§3.9).

**Règles.**

- **R1. Le débogage n'écrit jamais dans un monde.** Les macros prennent des valeurs, pas un accès en
  écriture. Le monde d'examen est une copie ; la piste vivante n'est changée que par une commande datée
  (§3.6.3, §3.12). La preuve est l'essai de P1 `debug_tools_change_nothing`, étendu à tous les outils de
  ce design (§12).
- **R2. Toute mémoire est bornée.** Chaque anneau, magasin ou bloc a un réglage de taille avec défaut.
  Ce qui ne tient pas est perdu et compté (`lost_shapes`, `lost_messages`, `lost_photos`), jamais
  alloué en plus.
- **R3. Tout se lit par commande.** Ce que la vue 3D dessine, ce que le journal visuel montre, ce que
  le profil trace se lit en JSON par les commandes de §9. Une IA vérifie sans voir l'image.
- **R4. Rien ne bloque un pas.** Écriture sur disque, compression, resimulation : familles à budget de
  P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16).

### 3.3 Le dessin de débogage

#### 3.3.1 Les formes

| Forme | Paramètres | Dessin |
|-------|-----------|--------|
| point | position, taille en pixels | primitive au pixel (disque) |
| segment, ligne brisée, flèche | points, épaisseur en pixels ou en mètres, tête | quadrilatère étendu au sommet, bord lissé au pixel |
| repère à trois axes | transformation, longueur | trois segments |
| cercle, arc | centre, normale, rayon, angles | primitive au pixel sur un quadrilatère |
| sphère, capsule, cylindre, cône | centre ou extrémités, rayon, orientation | **une primitive** : boîte englobante tracée, intersection calculée au pixel, profondeur écrite juste |
| boîte alignée ou orientée | centre, demi-tailles, rotation | arêtes en une primitive ; faces facultatives |
| cadre de caméra | projection, transformation | segments |
| grille | plan, pas, étendue | primitive au pixel |
| maillage en fil de fer ou plein | identifiant d'asset ou sommets en tampon | dessin de l'asset avec un matériau de débogage |
| texte dans le monde | ancre `f64`, taille à l'écran ou en mètres, couleur | texte de 016 (même atlas que l'interface) |
| texte en surimpression | position à l'écran, couleur | idem |
| histogramme, courbe | valeurs, bornes | panneau ou surimpression |

Chaque forme porte : couleur RGBA 8 bits par canal (32 bits), mode de profondeur (`tested`,
`always`, `xray` : caché dessiné en transparence), durée en pas (`0` = ce pas seulement), entité liée
facultative (handle générationnel), clé facultative (§3.3.4). Les positions sont en `f64` absolues
(T-MON-1) ; la passe les ramène au repère de la caméra.

#### 3.3.2 L'appel et son coût éteint

```rust
// Esquisse. La macro n'évalue ses arguments que si la catégorie est allumée.
debug_draw!(capsule, Cat::AI_TARGET, a, b, radius, Color::ORANGE; entity = e, steps = 30);
debug_log!(Cat::AI_TARGET, e, "target lost: {}", reason);
```

- La catégorie est obligatoire. Un appel sans catégorie ne compile pas (`DBG-F5`).
- Garde : une lecture atomique `Relaxed` d'un bit dans le jeu de bits des catégories, puis rien si le
  bit est à zéro. Les arguments ne sont pas construits.
- Sans le module `debug`, la macro se développe en rien ; ses arguments ne sont pas compilés en code.
  `project.module.check_presence` prouve qu'aucun symbole ne reste.
- Allumée : la forme s'écrit dans le tampon du worker courant (un écrivain par anneau, sans verrou, comme
  le journal). Le tampon se publie à la frontière du pas par le mécanisme de publication de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.
- Hors d'un système (fil de rendu, outil), la macro écrit dans le tampon du fil avec le dernier pas
  publié, et marque l'enregistrement `off_step`.

#### 3.3.3 Les catégories

Une catégorie est un nom stable à points (`ai.target`, `physics.contacts`, `game.loot`). Elle se déclare
par un module, par le Rust du projet ou par un fichier de données (§3.5). Elle porte un réglage
`debug.draw.<catégorie>.enabled` (faux par défaut, règle de P1), une couleur et une échelle réglables,
une phrase d'explication et un **coût annoncé** (rempli par le banc, §12.2). Le jeu de bits a une place
par catégorie déclarée ; la place se donne à la déclaration et ne change pas pendant la partie.

#### 3.3.4 Le magasin des formes persistantes

Unreal recopie tout le tableau de segments à chaque appel et parcourt toutes les lignes pour décompter
leur durée (`DBG-F4`). Ici :

- Une forme **à clé** (catégorie, entité, clé de l'appelant) est persistante : on la pose, on la change,
  on la retire. Seul l'écart monte vers la carte.
- La passe garde sur la carte un magasin par sorte de primitive, en emplacements libres réutilisés.
  Chaque pas, elle reçoit la liste des écarts : posées, changées, retirées. Une forme immobile ne coûte
  ni octet monté ni calcul du processeur.
- Une forme **sans clé** avec une durée de `N` pas entre dans un anneau de durée : un seau par pas
  d'échéance. Au pas d'échéance, le seau entier se libère, sans parcours des autres formes.
- Les formes de ce pas seulement (durée 0) montent dans un tampon d'image recyclé.

#### 3.3.5 Les formes écrites par les shaders

Un nœud de calcul (culling, particules, lumière) peut écrire des formes : un tampon d'ajout sur la carte,
un compteur atomique, puis un dessin indirect dont la carte lit elle-même le compte. Le tampon a une taille
réglable ; un dépassement est compté et lu une image plus tard, sans attente. La catégorie est un
paramètre du nœud ; éteinte, le nœud ne lie pas le tampon.

#### 3.3.6 La passe de dessin

Une seule passe dans le graphe de rendu (012), après la scène et la composition, avant l'interface.
Elle est absente du graphe quand aucune catégorie n'est allumée et que le magasin est vide. Les lignes
ont un bord lissé au pixel et une épaisseur stable à l'écran : nettes à toute distance. Le mode `xray`
lit la profondeur de la scène et dessine la partie cachée en pointillé transparent.

**Ce qui est mieux.** Une capsule est une primitive au lieu de dizaines de segments, avec une silhouette
exacte à toute distance. Le coût suit ce qui change. **Mesure** : `bench/debogage-dessin` (§12.2).

#### 3.3.7 Le texte et les valeurs écrits par un shader

Un créateur veut lire une valeur calculée **sur la carte** : la luminance d'un pixel, l'indice d'une
lumière choisie, le niveau de détail d'une maille. Unreal a pour cela une aide d'impression dans ses
shaders ; Vulkan a `debugPrintf`, mais seulement sous une couche de validation et sur Vulkan (étude
`005` §8 bis). Ici :

- **Une fonction des shaders du moteur** (`debug_print`, Slang) écrit un enregistrement : catégorie,
  pixel ou fil, format court, jusqu'à 8 valeurs (`f32`, `i32`, `u32`, vecteurs). Hors du module `debug`,
  la fonction est retirée à la compilation des shaders (variante sans débogage) : le jeu livré n'en a
  aucune trace.
- **Le filtre.** Par défaut, seul le **pixel sous le curseur** (ou le centre de l'écran à la manette)
  écrit ; un test d'égalité sur deux entiers, le reste du shader ne paie rien. Autres filtres : un
  rectangle, un fil de calcul, une entité (identifiant au pixel).
- **Le tampon.** Tampon d'ajout sur la carte avec compteur atomique, taille réglable
  (`debug.shader_print.max_records`). Un débordement est compté, jamais attendu.
- **La lecture.** La copie vers le processeur se lit **une image plus tard**, sans attente (règle : rien
  ne bloque une image). Chaque enregistrement porte le pas de l'image qui l'a produit (§3.9).
- **L'affichage.** Le texte s'affiche près du curseur dans la vue 3D ; les valeurs entrent dans le
  journal visuel (colonne des valeurs) et se lisent par `debug.shader_print.read`.
- **Sur toutes les cartes**, Metal compris : le moteur lie son propre tampon, aucune couche tierce.
- **Coût éteint** : le tampon n'est pas lié ; la variante de shader sans débogage tourne.

### 3.4 Le journal visuel par entité

#### 3.4.1 Ce qu'il est

Le journal visuel montre, pour chaque entité, ce qu'elle a dessiné et écrit au fil des pas : formes,
messages, valeurs choisies. On le relit sur une frise, une ligne par entité. Il répond à la question
« qu'a pensé cet objet au pas k ? », comme le journal visuel d'Unreal, avec quatre différences :

1. **L'axe est le numéro de pas** de la piste, jamais des secondes (`DBG-F12`).
2. **Il est borné** et dit ses pertes (`DBG-F13`).
3. **Il se complète après coup** : une catégorie éteinte au moment du bogue se rallume au pas k, et la
   relecture rétroactive (§3.13) recrée ses formes par resimulation.
4. **Tout se lit par commande** (`debug.log.read`), donc par une IA.

#### 3.4.2 Les données

| Donnée | Source | Rangement |
|--------|--------|-----------|
| formes liées à une entité | `debug_draw!` avec `entity` | colonne des formes du bloc du pas, index par entité |
| messages liés à une entité | `debug_log!`, ou le journal de P1 avec un sujet (entité, pas) | colonne des messages ; texte mis en forme à la lecture |
| valeurs choisies | vue de champs (§3.5) avec `record = true` | colonne des valeurs, binaire, par réflexion |
| événements nommés | `debug_event!` (nom, entité, charge typée) | colonne des événements ; marque sur la frise |
| propriétaire | réglage `debug.log.owner.<type>` (« un enfant écrit dans la ligne de son parent ») | index par propriétaire |

Les messages du journal de P1 qui portent un sujet (entité, pas) entrent dans le journal visuel sans
second appel. Le journal de P1 reste la source ; il n'y a pas de seconde file.

#### 3.4.3 Où il vit

- **En direct** : un anneau de blocs par pas en mémoire (`debug.log.ring_bytes`), rempli seulement par
  les catégories allumées.
- **Après coup** : la capture (§3.11) ne garde pas les formes ; elle garde de quoi les recréer. Le
  panneau mêle les deux sans que la personne le voie : un pas présent dans l'anneau se lit tout de suite ;
  un pas absent se recrée par la relecture rétroactive.
- **Sur disque** : `debug.log.export` écrit les blocs dans le format `t3dd.debug.rec.v1` (§3.10).

#### 3.4.4 La lecture

`debug.log.read` prend une plage de pas, une liste d'entités ou une requête, des catégories, un niveau,
un texte à chercher, une zone (boîte ou sphère dans le monde). Il rend les enregistrements dans l'ordre
des pas. L'index « dernière valeur au pas k » par (entité, catégorie) répond en temps logarithmique. Le
panneau dessine les formes du pas sous le curseur et va vers l'entité au double clic (`editor.view.frame`
de P3b).

**Zones de filtre.** Une zone se pose comme un composant de débogage dans la scène d'édition, ou se passe
en argument. Elle ne change jamais le monde du jeu : c'est un filtre de lecture.

### 3.5 Le catalogue des vues

Une **vue** est ce qu'on allume dans le menu « Débogage » : « formes de collision », « cible de l'IA »,
« cellules chargées ». Le catalogue est la source du menu de l'éditeur, de la surimpression en jeu et de
`debug.view.list`.

**`DebugViewDecl`** : nom stable ; phrase d'explication ; catégories de dessin liées ; panneau lié
facultatif ; réglages et défauts ; coût annoncé allumée et éteinte (valeurs du banc, ou « à mesurer ») ;
mode requis (jeu, éditeur, les deux) ; présence par sortie ; intervalle de collecte en pas
(`collect_every_steps`, défaut 1) ; portée (une entité choisie, toutes, une zone).

**Trois façons de déclarer.**

| Façon | Pour qui | Recompiler le moteur ? |
|-------|----------|:---:|
| `declare` d'un module (Rust du moteur) | modules du moteur (027, 028, 019, IA…) | — (code du moteur) |
| Rust du projet, dans le code de jeu (029) | logique propre au jeu | non : le jeu se compile, pas le moteur |
| fichier de données `debug/*.toml` du projet | vue de champs : liste de champs réfléchis à montrer en texte, en flèche (vecteur), en cercle (rayon), en couleur ; formes simples liées à un champ | non ; rechargé à chaud |

Une **vue de champs** n'a aucun code : « pour le type `Guard`, montrer `alert` en texte et `sight_range`
en cercle ». Elle se lit par réflexion, au pas, seulement pour les entités dans sa portée. Elle tient la
promesse d'EX-7 sans recompilation.

Le test de parité (PIL-11) échoue si une vue n'a pas de commande. Le coût annoncé apparaît dans le menu à
côté de chaque vue.

### 3.6 L'inspection vivante

#### 3.6.1 Le chemin

Le jeu tourne dans un processus enfant (T-EDI-1). L'inspecteur de l'éditeur (P3b) le lit par `link`, au
travers des commandes `inspect.*`. Le jeu lit son monde par la vue « au pas k » (`StepView`, DEC-364),
sur l'état publié du dernier pas : aucune lecture ne prend de verrou sur le pas en cours.

#### 3.6.2 Lire et suivre

- `inspect.entity.list` : liste des entités d'un monde, recherche par nom, identifiant, composant, requête.
- `inspect.get` : les composants et champs d'une entité, par réflexion, avec unités et bornes.
- `inspect.subscribe` : abonnement sur une entité, une requête ou un champ. Il repose sur la détection de
  changement (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6). **Au plus un message par pas et par abonné**, groupé. Rien ne part quand
  rien ne change. Un abonné lent reçoit le dernier état et le compte des pas sautés, jamais une file qui
  grossit.
- Plusieurs mondes (DEC-136) : chaque commande prend une piste. Serveur et client locaux s'inspectent
  côte à côte.

#### 3.6.3 Modifier, et garder dans la scène

- `inspect.set` est une **commande de jeu datée du pas** : elle passe par les transactions et le journal
  des actions, s'annule, et se rejoue (`EX-18`). Une valeur changée à la main se retrouve donc à
  l'identique quand on revient en arrière puis qu'on rejoue.
- `inspect.change.save` reporte une liste de modifications dans le document de scène d'édition, comme
  une transaction de l'éditeur (P3b). L'historique la montre. Unreal perd ces changements à l'arrêt, sauf
  geste explicite, et n'en garde aucune trace datée (CL-13).

#### 3.6.4 Tricheries et caméra libre

Les gestes de test (invincible, traverser les murs, téléporter, détruire, donner un objet) sont des
**commandes de jeu** déclarées par le projet ou par un module, avec la marque `test`. Elles sont datées,
annulables, rejouées. `debug.free_camera.enable` donne une caméra libre de l'éditeur ou de la surimpression ;
elle ne touche pas la simulation (la caméra du joueur reste ce qu'elle est dans le monde).

### 3.7 Le choix de l'objet

Unreal parcourt tous les personnages toutes les 10 ms (`DBG-F10`). Ici, aucun balayage :

- **Au pixel** : l'identifiant d'objet lu dans le tampon de visibilité (T-EDI-7), sous le pointeur ou au
  centre de l'écran pour la visée. Une lecture par geste, rendue une image plus tard, sans attente.
- **Par requête** : `inspect.entity.list` avec un filtre ; `debug.selection.set` prend un handle.
- **Par la sélection de l'éditeur** : la sélection de P3b se transmet au jeu par `debug.selection.set`.

Tout objet se choisit, pas seulement ceux qu'un joueur contrôle. Le coût ne dépend pas du nombre d'objets.

### 3.8 Les points d'arrêt sur une valeur

#### 3.8.1 Ce qu'on peut poser

| Sorte | Condition | Exemple |
|-------|-----------|---------|
| valeur | un champ réfléchi d'une entité, d'une requête ou d'un type ; opérateur `==`, `!=`, `<`, `>`, `dans [a, b]`, `hors de`, `change`, `devient NaN` | « la vie du joueur passe sous 0 » |
| structure | naissance, destruction d'une entité ; ajout, retrait d'un composant | « une entité `Projectile` meurt » |
| événement | un événement nommé (§3.4.2) ou un message de journal de niveau donné | « message `error` de l'IA » |
| divergence | l'empreinte de deux mondes liés diffère (§3.14) | « serveur et client divergent » |
| budget | la durée d'un pas ou d'un système dépasse un seuil | « pas de plus de 8 ms » |
| pas | un numéro de pas atteint | « arrêter au pas 12 000 » |

Chaque point d'arrêt a un compte de passages avant l'arrêt, une action (`pause`, `mark` = marque sur la
frise sans arrêt, `capture` = écrire la capture après coup) et un état actif ou non.

#### 3.8.2 Quand et comment il se teste

- Le test se fait **à la frontière du pas**, après le dernier système, avant la publication (DEC-364).
- Il ne lit que les colonnes que la détection de changement a marquées pendant le pas. Un point d'arrêt
  sur la vie du joueur ne coûte rien tant que la vie ne change pas. Le coût suit les changements, pas le
  nombre d'entités.
- Les chemins de champ sont résolus une fois, quand on pose le point d'arrêt.
- Les tests de plusieurs colonnes se répartissent sur les workers.
- Touché : la piste se met en pause par `frame.pause`, au pas exact. L'éditeur reste vivant (processus
  enfant). L'événement `debug.break.hit` part avec le pas, l'entité, l'ancienne et la nouvelle valeur.

#### 3.8.3 Le système fautif

« Quel système a écrit cette valeur ? » Unreal ne le dit qu'avec un point d'arrêt dans le code. Ici,
`debug.culprit.search` refait le pas touché dans le monde d'examen, depuis la photo du pas précédent, en
testant la condition **après chaque système**. Le premier système après lequel la condition est vraie est
le fautif. Le rejeu exact garantit que le pas refait est le même. Coût : un pas resimulé avec un test par
système, hors du jeu vivant. Aucune écriture n'est instrumentée pendant la partie.

#### 3.8.4 En sortie « test » et à distance

Les points d'arrêt existent en sortie « test », sur un appareil ou dans un navigateur, posés par `link`
ou par la surimpression. En production : absents (module absent).
