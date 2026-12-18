# interface-de-jeu — 3. Architecture … 3.6 La mise en page
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```
   producteurs d'entrées (presentation.md §3.9)          documents d'écran (scene.md §3.22.2)
   winit, entrées brutes, GameController, injection       réglages, événements de commandes,
        │  passage de routage (§3.7), lot court            lignes changées du monde publié
        │  ├─ vers la boîte d'arrivée ───────┐                     │ abonnements (§3.4)
        │  └─ vers l'anneau routé (frontière du pas)               │
        ▼                                     ▼                     ▼
   ┌────────────── étape « interface » (frame.md §3.17 point 2), sur les workers de l'image ──────────────┐
   │ monde d'interface (un par hôte, hors de la photo) : racines (une par fenêtre, par joueur, par panneau │
   │ du monde), éléments (lien ordonné de ecs.md), aspects sales, état des composants                     │
   │ 1 événements → composants → intentions → commandes      4 texte : cache par contenu ; manque → tâche │
   │ 2 abonnements → propriétés                               5 mise en page (Taffy), jusqu'aux murs       │
   │ 3 ouvertures et fermetures d'écrans, rangées recyclées   6 grille de choix publiée ; sens (a11y)      │
   │ 7 peinture des éléments « dessin sale » → plages d'instances ; régions abîmées                       │
   └──────────────────────────────────────┬───────────────────────────────────────────────────────────────┘
                                          ▼ (rien si aucun aspect n'est sale)
   ┌──────────── t3dd_ui_draw, préparation du rendu et carte ────────────┐       sans carte graphique :
   │ plages d'instances envoyées (RangeBuffer) ; atlas ; courbes         │       dessin de référence sur
   │ tuiles abîmées retracées (une passe par page touchée)               │       le processeur (essais,
   │ liste de composition : vues 3D, tuiles, couche vivante → passe     │       captures, CI)
   │ finale (presentation.md §3.13, chemin compose), au blanc de papier │
   └─────────────────────────────────────────────────────────────────────┘
```

**Les crates** (toutes en couche 4, sans cycle ; D14 : petites, une responsabilité chacune) :

| Crate | Module (`core.md`) | Rôle | Dépend de |
|-------|--------------------|------|-----------|
| `t3dd_ui` | `ui` | monde d'interface, éléments, contrat de composant et registre, écrans, abonnements, aspects, mise en page (adaptateur Taffy), entrées et focus (le routeur des entrées, réalisation d'`InputRouter`, §3.21), origine des entrées, ce qui s'ouvre par-dessus le contenu (la forme unique et ses deux hôtes, §3.15.5), zones d'en-tête de fenêtre, rangées virtuelles, surface libre, édition de texte, glisser-déposer, animations, peinture en instances, tuiles côté processeur, dessin de référence, commandes et réglages `ui.*` | `t3dd_ui_text`, `t3dd_ecs`, `t3dd_reflect`, `t3dd_scene`, `t3dd_frame`, `t3dd_command`, `t3dd_settings`, `t3dd_tasks`, `t3dd_input`, `t3dd_platform`, `t3dd_present` (la liste de composition que remplit le dessinateur de référence, §3.21), `t3dd_math`, `t3dd_collections`, `t3dd_alloc`, `t3dd_module` ; `taffy` (toutes plus bas que lui, ou de sa couche) |
| `t3dd_ui_macros` | — | la dérivation `#[derive(Control)]` qui écrit la table de fonctions d'un composant (§3.5) | `syn`, `quote` (déjà au plan des crates de macros) |
| `t3dd_ui_text` | `ui_text` | polices (système et livrées), repli par écriture, formage et mise en lignes (Parley), cache par contenu, tâches de formage, mesure, tracé des glyphes calés sur la grille, extraction des contours, messages (clés, pluriels), pseudo-langue | `parley` (avec `fontique`, `harfrust`, `skrifa`, ICU4X), `t3dd_tasks`, `t3dd_settings`, `t3dd_collections` |
| `t3dd_ui_draw` | `ui` (sa partie carte) | instances sur la carte, atlas en pages, courbes des glyphes (méthode Slug), tuiles, couche vivante, remplissage de la liste de composition déclarée par `t3dd_present` (§3.21), palette des jetons, shaders | `t3dd_ui`, `t3dd_gpu`, `t3dd_shader`, `t3dd_present` |
| `t3dd_ui_access` | `ui_access` | arbre accessible à la demande (AccessKit), adaptateurs du système, actions d'assistance traduites en commandes `ui.*`, réglages `ui_access.*`, contrôle des minimums | `t3dd_ui`, `accesskit`, `accesskit_winit`, `t3dd_platform` |
| `t3dd_ui_debug` | `ui_debug` | le petit mode immédiat de débogage (compteurs, courbes) et les vues de diagnostic (régions abîmées, tuiles, couche vivante, murs) | `t3dd_ui` |
| `t3dd_ui_vector` (P8) | `ui_vector` | Vello pour les panneaux vectoriels lourds de l'éditeur et les captures, jamais sur le chemin du jeu (T-UI-6) | plus tard |

`t3dd_ui` ne nomme aucun type de la carte graphique : il écrit des **enregistrements d'instance**
(§3.10) dans des tableaux à lui ; `t3dd_ui_draw` les porte sur la carte et s'inscrit auprès du
module `ui` par un trait objet (`UiDrawer`, §4) à l'installation. Sans carte (hôte sans fenêtre
et sans appareil), le **dessinateur de référence** de `t3dd_ui` sert (§3.10).

### 3.2 Le modèle : monde d'interface, racines, éléments, écrans

**Un monde d'interface par hôte**, à part du monde simulé (`frame.md` §3.17 point 2 : « un monde à
part, hors de la photo ») : ni prédit, ni répliqué, ni rembobiné ; la dérivation refuse `predicted`
sur un type du module `ui` (`ecs.md` §3.22.3). Un seul monde pour toutes les fenêtres : un glisser
d'une fenêtre à l'autre, un focus qui passe d'une fenêtre détachée à la principale, ne traversent
aucune frontière de monde.

**Une racine** (`UiRoot`) est un arbre complet avec sa surface de sortie : une fenêtre du système
(une par fenêtre : la principale, une fenêtre détachée, une fenêtre de réglages ou un dialogue, et
**chaque fenêtre de ce qui s'ouvre par-dessus le contenu** dans l'éditeur, §3.15.5), la part d'écran
d'un joueur en écran partagé, un panneau placé dans le monde (P6b), une capture hors écran. Une
racine ouverte pour une liste ou un menu est une racine comme une autre : sa mise en page, sa grille de
choix, ses tuiles, sa liste de composition ; elle a seulement une **racine propriétaire** (celle de
l'élément qui l'a ouverte), qui lui donne son thème, sa langue et son joueur. Une racine porte ses **entrées de mise en page** :
taille en pixels physiques, échelle (pixels par point, lue de l'écran de la fenêtre, `presentation.md`
§3.8), zone sûre, direction d'écriture, langue, densité, thème. Chacune est une valeur de la racine :
la changer ne salit que ce qui en dépend (EX-10). Chacune peut être posée par commande par-dessus
la valeur de la plateforme (`ui.root.set`, §9), pour simuler une zone sûre ou une échelle sans
changer d'écran.

**L'échelle d'une racine : la densité de l'écran, puis une règle selon la taille** (EX-10, spec §13
« Mise à l'échelle »). L'échelle effective, en pixels par point, est le produit de trois facteurs,
calculé **seulement quand une entrée change** (taille, écran, réglage), jamais à chaque image
(contre CL-18) :

1. la **densité** de l'écran de la fenêtre (`presentation.md` §3.8) ;
2. le **facteur de taille**, selon la règle de la racine (`ui.scale.rule`) : `density` (aucun : l'éditeur,
   et toute fenêtre d'outil, dont la taille des choses ne dépend que de la densité, comme une
   application du système) ; `shorter_side` (le plus petit côté de la racine, en points, divisé par
   celui de la **taille de référence** `ui.scale.reference_w` × `ui.scale.reference_h`) ; `width`,
   `height` (un seul côté) ; `fit` (le plus petit des deux rapports : tout l'écran de référence tient) ;
   `fill` (le plus grand) ; `steps` (une table de paliers en données, taille de racine → facteur, avec
   interpolation linéaire entre deux paliers, pour qui veut une courbe) ; le facteur est borné par
   `ui.scale.min` et `ui.scale.max` ;
3. l'**échelle de texte de la personne** (`ui_access.text_scale_permille`), qui ne multiplie que les
   tailles de texte et ce qui en dépend, jamais les marges fixes.

Le défaut d'une racine de **jeu** est `shorter_side` sur une référence de 1 920 × 1 080 points (la
résolution à laquelle XAG 101 donne ses tailles minimales de texte, étude §2.8) ; celui de l'éditeur
est `density`. Un jeu en 4K sur une console à densité 1 a donc une interface deux fois plus grande
qu'en 1080p, et un HUD de téléphone reste lisible. **Mieux que la règle d'un seul facteur** : quand
`ui.scale.snap_steps` vaut plus de 0, l'échelle effective est arrondie au plus proche multiple de
1 / `ui.scale.snap_steps`, pour que les traits d'un pixel et le texte de l'atlas calé restent sur la
grille de pixels (un texte plus net, C-11) ; le changement d'échelle est une entrée de racine comme
une autre : il salit la mise en page des racines, étalée sur plusieurs images (§3.3), et ne reconstruit
aucun écran (EX-10). Une racine par joueur en écran partagé a sa propre taille, donc son propre
facteur.

**Un élément** est une entité du monde d'interface, reliée à son parent par le **lien ordonné** de
`ecs.md` §3.22.3 (l'ordre des frères est celui du lien ; l'index inverse donne les enfants sans
parcours). Ses données sont des composants de l'ECS, en colonnes :

| Composant de l'ECS | Ce qu'il porte | Aspect qu'il pose |
|--------------------|----------------|-------------------|
| `ElementKey` | identité stable dans son écran (`scene.md` §3.22.2), qui donne le **chemin stable** `<écran>/<id>/…` des commandes `ui.*` | — |
| `ControlOf` | le genre du composant (§3.5) et son rôle | — |
| `LayoutRules` | les règles de place (§3.6), en types à nous | mise en page |
| `StyleRefs` | jetons de couleur, de forme, de texte (§3.9) ; états (survol, appui, refusé, choisi) | style |
| `TextBlock` | clé de texte ou texte de données, style de texte, retour à la ligne, coupe | texte |
| `Placed` | rectangle calculé, dans l'espace de la racine (points et pixels), découpe héritée | (écrit par la mise en page) |
| `PaintRange` | la plage de ses enregistrements d'instance, sa couche, sa boîte englobante | (écrit par la peinture) |
| `Interaction` | prend le pointeur, sensible au pointeur (survol, bulle, curseur), demande des mouvements (`moves`, §3.7), propriétaire des entrées d'une vue (`input_owner`), prend le focus, portée de focus et table des touches qu'elle prend, arêtes de navigation, curseur, raccourcis locaux (refusés sur un genre primitif, §3.5), zone de dépôt, **zone de fenêtre** (`window_part` : aucune, zone que l'on tire, bouton réduire, agrandir ou fermer, menu de fenêtre ; §3.15.6), **réservé à une personne** (`person_only` : n'accepte qu'une entrée d'origine personne, §3.7) | choix |
| `Semantics` | rôle, nom (clé de texte), état, valeur, actions offertes (T-UI-7) | sens |
| `Availability` | `Live`, `Refused { reason }` (grisé, la bulle dit pourquoi, charte règle 9), `Inert` (sans aucune réponse) | style, sens |
| état du composant | le type d'état que le composant déclare (§3.5) | selon le composant |

**Un écran est un document** (`scene.md` §3.22.2) : arbre d'éléments à identités stables, textes par
clés (une chaîne littérale est refusée à l'ouverture), règles et jetons par valeurs. Ouvrir un écran,
c'est **projeter** son document compilé en **un** lot de création (`ecs.md` §3.8, EX-8) : aucune
duplication d'objets, aucune recherche de champ par nom ; le fermer est **une** destruction de sa
racine, propagée à l'arbre au même point d'application. Le modèle compilé d'un écran (le document
converti en colonnes prêtes à copier) se garde par empreinte du document : rouvrir un écran ne
recompile rien.

**Un panneau de l'éditeur** est aussi un document d'écran (ou un modèle écrit en Rust par un
constructeur, §4 `UiBuilder`, qui rend la même chose) : les deux voies donnent le même lot de
création. La disposition, les panneaux ancrables et leurs points d'accroche sont à `editeur.md`.

### 3.3 Les aspects sales, et la règle « rien n'est recalculé »

Un **aspect** est un composant de l'ECS à lui (`ecs.md` §3.22.3 : « la version par type et les
marques de ligne sont alors les drapeaux sales par aspect, sans rien de plus ») : style, mise en
page, texte, dessin, sens, choix. Écrire une propriété marque la ligne de son aspect ; chaque
système de l'étape (§5) ne lit **que** les lignes marquées depuis sa dernière version
(`World::changed_rows`). Les règles de propagation, toutes locales :

| Ce qui change | Ce qui est sali | Jusqu'où |
|---------------|-----------------|----------|
| une couleur, un état de survol ou d'appui, une opacité | le dessin de l'élément | lui seul ; jamais sa mise en page (contre CL-2 : un survol ne remesure rien, les états ne changent pas les marges, règle imposée aux styles, §3.9) |
| un texte, une clé, la langue | le texte de l'élément | son formage (tâche, §3.8) ; sa mise en page seulement si la taille formée change |
| une règle de place, une taille de contenu | la mise en page de l'élément | ses ancêtres jusqu'au premier **mur** (§3.6), et ses frères dans le même conteneur |
| un rectangle placé | le dessin, le choix, le sens de l'élément et de ses descendants déplacés | leurs plages d'instances, la grille de choix, l'arbre accessible s'il est construit |
| le thème, l'accent | la palette (§3.9) | une écriture de palette et le retracé des tuiles ; aucun élément relu |
| la densité, l'échelle du texte | la mise en page des racines | étalée sur plusieurs images (étude §2.12, niveau 5) |

**La fin d'une étape** (INV-5 de la spec). Les sous-étapes tournent une fois chacune, dans l'ordre du
§5 ; un aspect sali **après** la sous-étape qui le lit (un rappel de composant qui change un style
pendant la peinture, une forme arrivée pendant la mise en page) n'est pas repris dans la même étape :
il attend l'étape suivante, et une image est demandée pour elle. L'étape ne boucle jamais jusqu'à
stabilité ; ce qui se salit en chaîne avance d'une image à la fois, et se compte
(`ui.stats.late_dirty`). Essai `dirty_after_its_substep_waits_next_image`.

Il n'y a **aucun** autre mécanisme de réduction du travail : ni mode global, ni boîte locale, ni
volatilité, ni second chemin de texte « simple » (contre `GUI-F14`). Un composant animé n'est pas
« volatil » : son animation est évaluée dans le shader (§3.10), le processeur ne travaille qu'au
début et à la fin.

### 3.4 Les abonnements : la liaison sans sondage

Une **alimentation** (`Feed`) relie une **source** à une propriété d'un élément :

| Source | Comment le changement arrive | Coût sans changement |
|--------|------------------------------|----------------------|
| un champ d'un composant d'une entité d'un monde **publié** (le monde simulé tel que la piste le publie, en lecture seule, `frame.md` §3.9 ; l'état prédit marqué comme tel, étude §2.12) | `changed_rows(type, version)` sur la copie publiée ; seules les lignes qui ont une alimentation sont lues (index par type, `ecs.md` §3.22.3) | zéro lecture |
| un réglage | l'événement `setting.changed` (`commandes.md` §3.11), émis seulement si la valeur effective change | zéro lecture |
| un document (scène, écran, matière…) | les événements d'édition du document (`scene.md`) | zéro lecture |
| le résultat d'une requête de commande (une liste d'entités, un état de module) | l'abonnement à un sujet d'événements (PIL-12), puis la requête rejouée **à l'événement seulement** | zéro lecture |
| l'horloge de l'interface (un compte à rebours) | une demande d'image datée (`request_at`, `frame.md` amendement 22 point 10) | aucune image avant l'heure |

Une alimentation compare la valeur lue à sa dernière copie et ne salit l'élément que si elle
diffère. **Jamais** une propriété n'est lue chaque image pour savoir si elle a changé (contre
`GUI-F5`, `CL-5`, `CL-6`). La liaison typée avec l'état d'un jeu (barre de vie, munitions), et sa
forme dans le code de jeu, sont à P6b et P7 (`code-de-jeu.md`) : ce design en fixe la mécanique.

### 3.5 Le contrat d'un composant (DEC-265)

Un **composant** est un genre d'élément interactif ou visible écrit **une fois** : un champ de
texte, un champ numérique, un interrupteur, une ligne d'arbre, une liste, un menu. Dans le code, un
composant s'appelle un **contrôle** (`Control`), pour ne pas le confondre avec un composant de l'ECS.
Le contrat reprend la forme que l'aperçu a éprouvée (son en-tête : « `event` rend une intention,
`draw` dessine, l'état vit dans le composant »), en la rendant retenue, mise en page par le moteur
et dessinée par la carte.

**Ce qu'un composant déclare** (une table statique de fonctions, `ControlSpec`, écrite par la
dérivation `#[derive(Control)]` de `t3dd_ui_macros` : aucun générique public entre crates, D14) :

| Partie | Ce qu'elle reçoit | Ce qu'elle rend | Quand elle tourne |
|--------|-------------------|-----------------|-------------------|
| `kind` et `role` | — | un nom stable (`number_field`) et un **rôle** (`field.number`) ; **chaque rôle de la liste fermée déclare son nœud accessible** (son rôle d'accessibilité, son nom, son état), que l'arbre du §3.17 reprend sans rien d'écrit par le composant : aucun élément n'est oublié (spec §17.7, GUI-F44 ; essai `every_role_declares_semantics`) | une fois, à l'inscription |
| `shape` | — | `Leaf` (il peint) ou `Composite` (il assemble d'autres composants et ne peint rien de lui-même) | une fois |
| état | — | un type d'état, composant de l'ECS sur l'élément (sa valeur, son brouillon, son curseur, son survol) ; jamais de `Rc`, jamais d'`Arc`, des poignées seulement (D1) | créé avec l'élément, en mémoire réservée |
| `measure` (feuille) | les contraintes de la mise en page, ses données, le service de texte | sa taille de contenu | quand son aspect mise en page ou texte est sale |
| `paint` (feuille) | son état, son rectangle placé, ses jetons résolus, un **`Painter`** | des enregistrements d'instance (§3.10) | quand son aspect dessin est sale |
| `compose` (composé) | ses données, un **`Composer`** | ses enfants, par genres de composants inscrits | à la création, et quand ses données structurelles changent |
| `event` | un événement d'interface (§3.7), son état, son rectangle | une **intention** (`Intent`) | à chaque événement routé vers lui |
| `semantics` | son état | rôle, nom, valeur, actions (§3.17) | quand son aspect sens est sale et qu'un client d'assistance est branché |
| `apply` | une valeur venue d'une commande (annuler, rétablir, `ui.element.set`, une alimentation) | — (son état change, ses aspects se salissent) | à l'application |

**L'intention et la commande.** Le composant ne connaît pas la commande : il rend une intention
générique (`Changed`, `Committed`, `Cancelled`, `Pressed`, `Toggled`, `Chosen`, `Opened`,
`Closed`, `Scrolled`, `Edited`, `Submitted`, `Reverted`, `Copy`, `Cut`, `Paste`, `DragStarted`,
`Dropped`) ou une intention propre, numérotée dans sa table. **L'élément** porte, en données, ce que
chaque intention devient : une `CommandRef` (`commandes.md` §3.10 : une constante générée, forcément
inscrite) et un gabarit d'arguments. Un geste continu (glisser un nombre, déplacer un nœud) émet le
début, les mises à jour et la fin d'un **geste** que `commandes.md` fusionne en un pas d'annulation
(charte §5.6, Q-19) : c'est le mécanisme de `commandes.md` (une commande `edit` déclarée
`gesture = "drag"`, son argument `phase` ouvrant, nourrissant et fermant le geste ; `gesture.open` et
`gesture.close` pour un geste fait de plusieurs commandes). L'interface n'a pas d'autre voie
d'écriture (PIL-3). **Ce que le rôle dit de la main** (DEC-279, §3.7) : chaque rôle de la liste fermée
déclare, dans sa `ControlSpec`, sa `HandDeclaration` : s'il peut changer la main (`changes_hand`, vrai
par défaut dès qu'une de ses intentions joue une commande non marquée `hand_neutral`, ouvre, ferme,
montre ou cache quelque chose), les entrées qui l'activent (`activates_on`), et, pour un rôle qui ouvre
une surface, si cette surface peut refuser de se fermer (`may_refuse_close`) ; l'inscription refuse un
rôle dont la déclaration contredit ses intentions (essai `role_hand_declaration_matches_its_intents`).

**La marque avant d'agir** (DEC-270, DEC-274 ; `commandes.md` amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](../../P1-coeur-du-moteur/007-commandes-et-pilotage/amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md), points 67 et 69). Le
contrôle qui lance une commande lit sa déclaration (`way_back`) dans le registre, comme il lit sa
disponibilité : une commande marquée « ne peut pas être annulée » le montre **avant** d'agir, sur le
contrôle même (son libellé porte la marque, sa bulle dit la raison ; une rangée de menu dessiné ou
natif de même), et le résultat le redit après. Une commande qui fait perdre le travail d'une personne
(`loses_work`) ouvre d'abord la **boîte de confirmation** de `commandes.md` §3.9.2. Dans l'éditeur,
c'est **l'alerte du système** (DEC-275, ligne 1), et là où le système n'en a pas, une fenêtre modale du
système avec notre contenu (§3.15.5) ; dans un jeu, une couche modale de son image. Seule une personne
l'approuve, sur le moment : jamais un agent, jamais un accord donné à l'avance (DEC-274). Ce qui tient
cette promesse, chemin d'entrée par chemin d'entrée, est au §3.7 (« L'origine d'une entrée, et l'accord
d'une personne »). Le libellé de la marque est une clé de texte, traduite dans les quinze langues.
Essais `no_way_back_mark_shown_before_acting`, `simulated_input_cannot_approve`.

**Composer, jamais redessiner.** Un composant composé (une ligne de propriété, un champ vecteur fait
de trois champs numériques, un panneau) reçoit un `Composer`, qui ne sait que créer des enfants
**par genre inscrit** et poser leurs règles, jetons, textes, alimentations et intentions. Il n'a pas
de `Painter`. Un panneau de l'éditeur est un composé, ou un document d'écran : **il ne peut donc pas
dessiner un champ à la main**, faute de l'outil qui dessine.

**Comment le design impose « une seule écriture par sorte ».** Neuf voies permettraient d'écrire une
seconde fois un champ, un bouton, une liste ou une ligne ; chacune est fermée par le code ou par un
contrôle qui fait échouer `tools/check.sh`, et chacune a son essai :

| Voie ouverte | Ce qui la ferme | Essai |
|--------------|-----------------|-------|
| deux genres pour un même rôle, ou un même rôle sous un autre nom (`editor.number_input` à côté de `field.number`) | **une liste fermée des rôles**, déclarée dans un seul fichier (`crates/t3dd_ui/src/control/roles.rs`, une énumération) : `field.text`, `field.number`, `field.vector`, `field.color`, `field.file`, `field.key_capture`, `button`, `button.tool`, `toggle`, `choice.list`, `choice.segmented`, `choice.menu_button`, `choice.combo`, `list.row`, `tree.row`, `table`, `table.head`, `menu`, `tooltip`, `dialog`, `alert`, `notice`, `window.header` (l'en-tête de toute fenêtre de l'éditeur, une seule écriture), `window.button` (un bouton de fenêtre, là où le système ne le pose pas, §3.15.6), `tabs`, `nav.pages`, `section`, `slider`, `slider.span`, `scroll`, `sash`, `progress`, `chip`, `crumbs`, `text.multiline`, `surface.curve`, `surface.graph`, `surface.timeline`, `view`, et les genres primitifs (`text.label`, `box`, `image`, `icon`, `rule`, `spacer`) ; le registre refuse un rôle hors de la liste (`ui.control_role_unknown`) et un second genre sur un rôle pris (`ui.control_role_taken`, avec les deux genres) ; un rôle neuf s'ajoute à cette liste par un amendement de ce design ou de `editeur.md`, donc par une relecture ; une **variante** (un champ de recherche, un nombre à bande d'axe) est un paramètre déclaré du genre (`ControlSpec::variants`), jamais un rôle | `control_role_unknown_refused`, `control_role_taken_refused` |
| une feuille (`Leaf`, qui peint) écrite hors de la crate des composants : dans `t3dd_editor/src/widgets/`, dans un panneau, n'importe où | le contrôle `dev.ui.single_writing` (étape de `tools/check.sh`, lot `ui-modele`) liste toutes les dérivations `Control` du dépôt et **refuse tout `Leaf` hors de deux crates** : `t3dd_ui` (ses genres primitifs et les feuilles des mécanismes du §3.15) et la crate des composants (question 5) ; la liste de ces crates est un seul fichier, lu par le contrôle (`tools/ui-leaf-crates.txt`) ; pour un projet de jeu, l'outil du projet (`project.module.check`) applique la même règle à ses crates, qui ne peuvent inscrire que des rôles `game.*` | `dev.ui.single_writing` échoue sur un `Leaf` d'essai posé dans `t3dd_editor` |
| une ligne ajoutée à `tools/ui-leaf-crates.txt`, qui ouvrirait le dessin à une crate de plus | le fichier ne change **que par un amendement validé** de ce design ou de `editeur.md`, et seul l'agent qui conduit le chantier l'écrit, comme `tools/frontieres-autorisees.txt` (DEC-086) ; chaque ligne porte trois colonnes : la crate, le design, et le repère de l'amendement (ou du paragraphe) qui l'autorise ; `dev.ui.single_writing` lit le design nommé, refuse une ligne dont le repère n'y est pas, ou dont le design ou l'amendement n'est pas marqué validé (`ui.leaf_crate_unapproved`) ; les deux premières lignes (`t3dd_ui` et la crate des composants) renvoient à ce paragraphe | `leaf_crate_line_without_amendment_refused` |
| un genre de jeu (`game.*`, inscrit par une crate d'un projet ou d'une extension d'éditeur, T-EDI-18) employé dans un panneau de l'éditeur comme un second champ | un document d'écran de l'éditeur (but `editor_panel`) et un composé dont l'origine est une crate du moteur refusent un genre `game.*` à la compilation et dans `Composer::child` (`ui.game_kind_in_editor`) ; une extension d'éditeur se sert des genres inscrits du moteur, ou demande un composant | `editor_panel_refuses_game_kind` |
| des raccourcis locaux posés sur un genre primitif (une boîte qui répond à Entrée), qui en feraient un bouton au clavier sans intention déclarée | `Interaction.shortcuts` est refusé sur un genre primitif, à la compilation d'un écran et dans `Composer` (`ui.shortcut_on_primitive`) ; un raccourci local ne vise que les intentions que le genre déclare | `primitive_kinds_take_no_shortcut` |
| le préfixe `game.<nom>` pris par une crate du moteur | la dérivation inscrit l'origine du genre (le nom de sa crate, `ControlSpec::origin`) ; le registre refuse `game.*` à un genre venu d'une crate du moteur (préfixe `t3dd_`), et refuse à un genre de jeu tout rôle qui n'est pas `game.*` (`ui.control_role_reserved`) | `game_role_refused_to_engine_crate` |
| un faux bouton ou un faux champ assemblé de primitives (une boîte et un libellé auxquels on lie `Pressed` ou `Changed`), par un composé ou par un document d'écran | les **genres primitifs ne rendent aucune intention** (leur table d'intentions est vide) ; `Composer::on` et la compilation d'un écran refusent de lier une intention qu'un genre ne déclare pas (`ui.intent_not_declared`) ; un composé ne reçoit jamais le pointeur ni une touche brute : son `event` ne voit que les intentions de ses enfants (le pointeur et les touches ne vont qu'aux feuilles) | `primitive_kinds_bind_no_intent`, `composite_gets_no_raw_pointer` |
| le mode immédiat de débogage employé par l'éditeur pour dessiner à la main | `ui_debug` porte la marque `test` (`core.md`) et sa crate est **interdite** comme dépendance de `t3dd_editor` et de la crate des composants : `dev.crate_graph.check` lit une liste d'arêtes refusées (`tools/crates.tsv`, demande 18 à `core.md`) ; le mode immédiat n'écrit que dans sa couche de débogage, jamais dans une racine d'éditeur | `dev.crate_graph.check` échoue sur une dépendance d'essai |
| les traits d'une surface libre dessinés hors du peintre | la surface libre est une **feuille** de `t3dd_ui` (rôles `surface.*`) : ses traits sont des **données** (`StrokeItem` : genre, points, épaisseur, jeton, motif) que le composant lui donne ; seule sa `paint` les trace, par son `Painter` ; aucune autre fonction ne trace un trait | `surface_strokes_only_through_painter` |

Deux règles de plus : `Painter` n'a pas de constructeur public, l'étape le prête à `paint` d'un genre
`Leaf` inscrit et à lui seul (`painter_only_for_registered_leaves`) ; et chaque intention qu'un élément
déclare résout une commande inscrite (`ui_intents_resolve_commands`, le test de parité de
`commandes.md` §3.10). Un composant qui manque se demande : il ne se réécrit pas dans un panneau.

**Ce qui est permis à un jeu.** Un jeu peut écrire ses propres composants (une mini-carte, une
boussole) : il les inscrit avec un rôle à lui (`game.<nom>`), dans ses crates ; les mêmes règles
valent, contrôlées par l'outil du projet.

### 3.6 La mise en page

**Taffy derrière nos types** (T-UI-2, DEC-192). `LayoutRules` est à nous : direction de pile,
retour à la ligne, grille (lignes, colonnes, aires), écarts, alignements, tailles (`Fixed(points)`,
`Share(‰ du parent)`, `Content`, `Fill`), minimum et maximum, rapport, marges et retraits en
**début, fin, haut, bas** (jamais gauche et droite : l'écriture de droite à gauche retourne la
racine sans toucher aux règles, charte §3.3), ancrage libre (ancre du parent, pivot, décalage :
la notion de l'éditeur web, charte §8.1), superposition, défilement, découpe. Une conversion
sans allocation donne le style de Taffy ; changer de bibliothèque ne toucherait que l'adaptateur
(DEC-102, critère réversible).

**Notre stockage, le cache de Taffy.** Taffy est employé par son interface de bas niveau, sur nos
colonnes : les traits de parcours et de mise en page partielle, et le trait de cache, implémentés
sur le monde d'interface ; chaque élément garde son `Cache` de Taffy dans une colonne à lui ; le calcul
passe par `compute_cached_layout` et les fonctions de flexbox, de grille et de bloc (documentation
de `taffy` 0.16.1, lue le 2026-11-30, §8 « État de l'art »). Aucun arbre tenu par Taffy : pas de
second arbre à garder d'accord.

**Les murs de recalcul.** Un élément dont la taille ne dépend pas de son contenu (taille fixe, part
du parent, remplissage d'un conteneur fixe, défilement) est un **mur** : un changement en dessous ne
remonte pas au-dessus. C'est la règle « on ne remonte au parent que si la taille souhaitée change »
(spec §13), rendue **structurelle** : la remontée s'arrête au mur sans même comparer, et une taille
qui ne change pas arrête la remontée avant lui. Une racine entière ne repasse jamais d'un bloc pour
un changement local (contre CL-1).

**En parallèle, et sous budget.** Les murs salis d'une image sont des tâches indépendantes, réparties
sur les workers de l'image (D2) ; deux racines aussi. L'étape a le budget `frame.ui.budget_permille`
(`frame.md`) ; ce qui ne tient pas est repris en tête de l'étape suivante, l'élément garde son ancien
rectangle, et une image de plus est demandée : **l'étape n'attend jamais** (`frame.ui_over_budget`).
`frame.md` §3.17 point 2 envoie ce reste « en tâches de fond » : pour la mise en page, ce serait un
second écrivain du monde d'interface ; l'écart et la précision demandée sont au §13.1 et au §13.5
(demande 25). Les
rectangles sont arrondis au pixel physique au placement (fonction d'arrondi de Taffy), une fois.

**Le texte dans la mise en page.** La mesure d'un texte vient du cache de formage (§3.8) ; un texte
pas encore formé prend une **taille provisoire** (largeur en caractères moyens de sa police, hauteur
d'une ligne) et sera remesuré quand sa forme arrive : pas d'attente, et un saut de taille d'une image
au plus, dit par `ui.text_late` (compté).

