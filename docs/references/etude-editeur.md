# Étude — L'éditeur d'un moteur de jeu et d'application 3D

| | |
|---|---|
| **Date** | 2026-11-18 |
| **Auteur** | agent de recherche et développement (DEC-140, DEC-150) |
| **Sujet** | l'éditeur d'un moteur de jeu et d'application 3D, pour une image réaliste à 120 images par seconde sur toutes les plateformes |
| **Specs couvertes** | `editeur.md`, `pilotage-et-automatisation.md` (lues pour cette étude) |
| **Chantiers** | P1 (ce qu'il doit prévoir), P3b, P4, P6c, P6e, P8, P8c, P9c |
| **Marques** | **source** (page ou texte lu), **inférence** (mon raisonnement pour notre moteur), **non vérifié** (résumé de moteur de recherche, page non ouverte ou mémoire) |
| **Limite** | 39 recherches et lectures de pages faites, aucune refusée. Les brevets viennent d'abord. Aucun brevet n'a été lu jusqu'aux revendications, sauf indication contraire : tout brevet ci-dessous est « non tranché ». Ce n'est pas un avis juridique. |

Cette étude ne chiffre rien qui soit une mesure de notre moteur. Les chiffres cités viennent
des pages citées, avec leur matériel quand elles le donnent ; la plupart des pages d'éditeurs
ne donnent aucun chiffre, et l'étude le dit plutôt que d'en inventer.

---

## 1. Ce que le mainteneur a décidé, et la question

Décisions qui encadrent le travail (lues dans `docs/plan/decisions.md`) :

- **DEC-148** : la machine du mainteneur n'est jamais une référence. L'éditeur tourne sur
  Windows, Linux et macOS, et se pilote sans changement depuis tous les matériels. Rien
  n'est supposé : mémoire unifiée, nombre d'écrans, échelle d'affichage, nombre de GPU.
- **DEC-142** : aucune fonction n'est absente. Un chemin sans matériel est écrit, bloqué et
  visible, avec sa raison.
- **DEC-177** : le moteur ne fait pas que du jeu (cinéma et vidéo, architecture et
  industrie, production virtuelle, réalité virtuelle et augmentée) ; il offre les outils des
  grandes applications 3D.
- **DEC-063, DEC-081** : l'éditeur naît en P3b, et grandit avec le moteur ; P8 l'achève. Il
  reprend la disposition et les composants de l'éditeur web du mainteneur.
- **DEC-143, DEC-145, DEC-188** : le travail en équipe passe par git ; la fusion par champ est
  calculée dès P1 ; un conflit se garde dans le fichier ; la session d'édition en direct est
  renvoyée à P8, sans rien en P1.
- **DEC-191, DEC-192** : l'interface en jeu est tranchée (arbre d'interface dans l'ECS, Taffy,
  Parley, deux chemins de texte, accessibilité dans le modèle). Cette étude ne la refait pas.
- **DEC-144** : la console et les outils de débogage sont des modules ; l'éditeur reçoit un
  visionneur de journal visuel à nous.
- **DEC-181 à DEC-184** : temps rationnel, image par image, séquenceur en P6e, un conseil en
  brevets relit le séquenceur avant les designs de P2 et P6e.
- **DEC-135** : les modèles d'IA sont un outil d'éditeur seulement, hors du jeu livré (P8c).
- **Règles 3 et 4** : toute action de l'éditeur est une commande enregistrée, pilotable par
  terminal, MCP et UTCP ; rien n'est en dur.

**Question que l'étude tranche.** Quelle architecture d'éditeur, quels outils de base et de
création, quelles garanties de performance et quelle ouverture aux extensions et à l'IA font de
nous le meilleur éditeur, sans ajouter un seul chemin qui échappe aux commandes, et sans
dépendre d'un brevet actif ou d'une licence hors liste blanche ?

**Ce que P1 offre déjà** (lu dans les designs, en lecture seule) :

- `commandes.md` : un historique d'annulation générique au socle, une entrée par pas avec les
  clés touchées (annulation sélective), la fusion des gestes (`absorb`), un lot atomique en un
  seul pas, un historique joint quand un lot touche deux documents, des travaux longs annulables
  avec progression, un essai à blanc, des classes d'effet par commande. **source** (design,
  §3.7.2, §3.8.1, §3.8.2).
- `ecs.md` : une réflexion statique par type (`TypeDesc`, `FieldDesc` avec documentation,
  bornes, unités), valeur par défaut décrite par la réflexion, instanciation depuis un modèle.
  **source** (§3.14).
- `scene.md` : identités stables, compositions (instance, variante, surcharge champ par champ,
  surcharges orphelines gardées et listées), détacher une instance comme un pas d'annulation,
  fusion à trois voies, un document / un écrivain / plusieurs pistes (§3.15). **source**.

Ces trois blocs couvrent déjà l'essentiel de l'annulation, de l'inspecteur et des préfabriqués.
L'étude cherche ce qu'il manque autour d'eux.

---

## 2. L'état de l'art, technique par technique

### 2.1 Un processus ou deux : l'éditeur, le jeu, et l'éditeur dans le jeu

**Ce que c'est.** Quand on appuie sur « Jouer », le jeu tourne soit dans le processus de
l'éditeur (vite à lancer, mais un plantage emporte l'éditeur et l'état se mélange), soit dans un
processus à part (isolé, plus lent à lancer, il faut un protocole).

**Ce que font les autres.**

- Godot sépare le jeu de l'éditeur dans deux processus, pour ne pas partager de ressources et
  pour que l'éditeur survive à un plantage du jeu. Depuis la 4.4 (mars 2025) il peut **afficher
  la fenêtre du jeu dans l'éditeur** par des astuces de gestion de fenêtres, ce qui permet
  d'éditer en direct (sélectionner, déplacer, forcer la caméra) pendant que le jeu tourne.
  Limites : Linux, Windows et Android seulement ; macOS demandera une autre approche ; des
  anomalies de focus et de barre des tâches sont rapportées. **source** : [page de la version
  4.4](https://godotengine.org/releases/4.4) ; [article heise](https://heise.de/-10305042) ;
  [fil du forum](https://forum.godotengine.org/t/why-is-the-embedded-game-window-not-yet-fully-part-of-the-engine/106981).
- Unity ajoute, avec « Multiplayer Play Mode », jusqu'à trois joueurs virtuels en plus du
  principal dans l'éditeur (quatre au total), avec Jouer, Pause et Pas synchronisés ; un billet
  tiers note que c'est plus gourmand que de lancer des exécutables. **source** : [documentation
  Unity](https://docs.unity3d.com/Packages/com.unity.multiplayer.playmode@2.0/manual/virtual-players/virtual-players-enable.html) (date non relevée).
- Un petit moteur Rust (`gizmo-scene`) prend une photo de la scène au clic sur « Jouer » et la
  restaure à l'arrêt, dans le même processus, en protégeant les entités de l'éditeur ; Flax fait
  de même en sauvegardant les scènes ouvertes. **source** : [docs.rs](https://docs.rs/crate/gizmo-scene/0.1.4/source/src/snapshot.rs) ;
  [Flax](https://docs.flaxengine.com/api/FlaxEditor.Utilities.DuplicateScenes.html). Unreal fait jouer
  dans le processus de l'éditeur par défaut (lu par `docs/plan/P8-editeur.md`, **source**
  interne).
- Fyrox : l'éditeur est un programme Rust à plugins ; la 1.0 est sortie le 2026-03-24, le
  rechargement à chaud de plugins existe depuis la 0.34 et ses auteurs avertissent que des
  objets oubliés au rechargement peuvent faire planter ou corrompre la mémoire. **source** :
  [livre Fyrox](https://fyrox-book.github.io/beginning/hot_reloading.html) ;
  [annonce 0.34](https://fyrox.rs/blog/post/fyrox-game-engine-0-34/). Le détail du mode « Jouer »
  de Fyrox n'a pas été vérifié.

**Pièges.** L'affichage « intégré » de Godot repose sur des astuces de fenêtre qui ne passent
pas sur toutes les plateformes (**source**). Nous voulons des images partagées entre processus
(textures exportées) et non des astuces de fenêtre. **inférence** : chaque API a un mécanisme de
partage de surface entre processus (Metal, D3D12, Vulkan) ; leur coût et leur latence ne sont
**non vérifiés** et c'est le premier banc à écrire.

**L'éditeur dans le jeu.** Les éditeurs « dans le jeu » (inspecteurs d'exécution, fenêtres de
débogage) existent surtout comme modules de développement. **inférence** : DEC-144 et DEC-030
disent déjà que les outils de mode immédiat et la console sont des modules éteints du jeu
livré. L'éditeur complet ne doit pas entrer dans un jeu livré ; une **vue de débogage** (arbre
d'entités, inspecteur lecture seule, console) peut vivre dans le processus de jeu des sorties de
test, et l'éditeur la pilote par le même protocole que pour Jouer.

### 2.2 La bibliothèque d'interface native, et ce qui change pour l'éditeur

Le choix de base est fait (DEC-191, DEC-192) : `t3dd_ui`, arbre dans l'ECS, Taffy, Parley, texte
à deux chemins, accessibilité d'origine. On ne le refait pas. L'éditeur ajoute des besoins que le
jeu n'a pas :

| Besoin de l'éditeur | Ce que les autres font | Marque |
|---|---|---|
| Panneaux ancrables, fenêtres détachables | Godot 4.6 (janvier 2026) : les panneaux du bas deviennent des panneaux ordinaires, déplaçables sur les côtés, et la plupart se détachent en fenêtres séparées. `egui_dock` (MIT) permet des onglets, des fractionnements, des « surfaces » multiples, mais n'indique pas si une fenêtre détachée devient une vraie fenêtre du système | **source** ([Godot 4.6](https://godotengine.org/releases/4.6/), [résumé](https://digitalproduction.com/2026/01/28/godot-4-6-arrives-with-major-cg-friendly-updates/), [egui_dock](https://docs.rs/egui_dock/)) ; vraie fenêtre : **non vérifié** |
| Fenêtres multiples, écrans multiples, échelles différentes | `winit` : plusieurs anomalies connues en échelle mixte (placement d'une fenêtre avec l'échelle de l'écran courant et non de l'écran cible ; désaccord de taille sous Windows avec une échelle fractionnaire ; Wayland crée les fenêtres à l'échelle 1 puis les redimensionne ; redimensionnement lent sous macOS pour une application qui redessine sans cesse) | **source** (fils et billets cités par la recherche, pas relus un à un) : [issue 2094](https://github.com/rust-windowing/winit/issues/2094), [billet](https://gridbugs.nfshost.com/daily/winit-makes-windows-the-wrong-size-in-some-cases-i-think/) ; ces anomalies datent de versions non relevées : **non vérifié** pour la version courante |
| Cadre d'éditeur prêt à copier | Bevy a une bibliothèque de composants d'éditeur (Feathers) portée sur son format de scènes BSN (0.19, puis 0.20 le 2026-10-08) ; l'éditeur officiel n'est toujours pas sorti ; un éditeur tiers (Jackdaw) lit et écrit BSN | **source** ([Bevy 0.20](https://bevy.org/news/bevy-0-20/), [feuille de route](https://bevyengine.github.io/bevy_editor_prototypes/roadmap.html)) |
| Interface rapide comme référence | GPUI (Zed) est une bibliothèque Rust pré-1.0, mi-retenue mi-immédiate, Metal sous macOS ; un fork annonce Apache-2.0. La page ne donne aucun chiffre de cadence ou de latence | **source** ([README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md)) ; chiffres : **non vérifié** |
| Bibliothèques à écarter | Slint (GPL ou licence maison) et Blitz (dépendances MPL-2.0) sont déjà écartés | **source** : T-NON-25 de `03-techniques-de-pointe.md` |

**Ce qui change pour l'éditeur, par rapport à l'étude d'interface en jeu** (**inférence**) :

1. **Une fenêtre du système par panneau détaché**, chacune avec son échelle, sa surface de
   présentation et son rythme. Une fenêtre détachée qui ne bouge pas ne coûte aucun rendu (D16).
2. **Listes et arbres de milliers d'éléments** qui ne dessinent que ce qui se voit ; le texte de
   l'éditeur est dense (peu de pixels par ligne), donc le chemin « atlas calé sur la grille »
   de DEC-191 est celui du quotidien, et le chemin « courbes exactes » sert aux grandes tailles.
3. **Glisser-déposer entre fenêtres** (asset vers vue 3D, élément d'arbre vers autre fenêtre),
   avec les formats de presse-papiers du système.
4. **Mise à l'échelle par fenêtre** : la vue 3D garde une résolution indépendante de celle de
   l'interface (P8 le dit déjà) ; l'interface se compose à la résolution de l'écran de
   la fenêtre (T-UI-5).
5. **Latence d'entrée de l'éditeur** : aucune source lue ne publie de latence d'éditeur mesurée.
   Il faut donc un banc nôtre (`prep-editeur-latence-entree`, § 7), par plateforme (DEC-148).

**Pièges.** Les anomalies d'échelle mixte de `winit` sont une raison de prévoir des tests
automatiques à deux écrans simulés ; **inférence**.

### 2.3 Viewport, manipulateurs, sélection, recherche

**Manipulateurs.** `transform-gizmo` (déplacer, tourner, mettre à l'échelle ; MIT ou Apache-2.0 ;
version 0.9.0 vue ; dernier envoi vu en mai 2025 d'après un agrégateur) produit des sommets en
coordonnées de vue et laisse le dessin à l'appelant. **source** : [docs.rs](https://docs.rs/crate/transform-gizmo/0.9.0/source/README.md) ;
[agrégateur](https://awesome.ecosyste.ms/projects/github.com%2Furholaukkarinen%2Ftransform-gizmo). Il respecte DEC-061
(licence), mais il est mince : pas d'accrochage à la grille avancé, pas de choix d'espace
(monde, local, parent, vue) à notre façon. **inférence** : on écrit le nôtre au-dessus de
`t3dd_ui` et du tampon de visibilité, et on le compare au sien dans un banc ; il sert d'étalon.
Blender sépare un manipulateur par outil (déplacer, tourner, échelle) avec des poignées par axe
et une rotation autour de la vue ; **source** : [manuel Blender](https://docs.blender.org/manual/en/2.90/scene_layout/object/editing/transform/control/gizmos.html).

**Sélection.** **inférence** : la sélection d'un clic doit lire un identifiant d'objet au pixel
dans le tampon de visibilité (T-FILM-9 produit déjà des identifiants d'objet), plutôt que lancer
des rayons sur la scène ; la sélection par rectangle lit une région du même tampon, sur le GPU.
Pas de source lue qui compare ; **non vérifié**.

**Recherche.** `command.search` (T-PIL-6) est déjà un moteur de recherche de commandes ; la
recherche d'objets, d'assets et de paramètres dans l'éditeur doit passer par la même surface
(requêtes nommées, filtres par type de composant). Pas de comparaison publiée lue : **non
vérifié**.

**Brevets.** La recherche « manipulateur 3D, poignées de déplacement » n'a renvoyé que des
manuels et des bibliothèques, aucun brevet. Les brevets anciens de manipulateurs 3D (années
1990) sont probablement échus, **non vérifié**. Brevet actif sur les manipulateurs : **non
tranché**.

### 2.4 Annuler et refaire, sur des commandes

**État de l'art.** Le motif standard est celui de la commande : « toute modification est
encapsulée par une commande, et chaque commande change l'état quand on l'empile ou la dépile »
(texte de brevet cité par la recherche, **source** : [US 10304241](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/10304241), contexte terrain, non lu en détail).
`commandes.md` va plus loin que ce motif : annulation sélective par clés, fusion des gestes,
lot atomique.

**Ce qu'il reste à prévoir, par cas** (**inférence**, appuyée par les sources citées) :

- **Gros gestes (pinceau de terrain, peinture de végétation)** : un trait peut toucher plusieurs
  tuiles. Un rapport de bogue Unity montre une annulation qui échoue en silence sur la plupart
  des tuiles d'un trait après un gros trait (**source** : [issue Unity](https://issuetracker.unity3d.com/issues/terrain-undo-silently-fails-for-splatmap-painting-when-heightmap-resolution-is-high)).
  Règle à écrire : l'entrée d'annulation d'un trait porte les **différences par tuile**, jamais une
  copie complète, et elle est **atomique sur toutes les tuiles touchées** : tout ou rien. Une
  méthode « inverser le pinceau » existe (annuler en réappliquant le poids opposé) mais elle ne
  vaut que pour des opérations réversibles (**source** : [blog 3DWorld](https://3dworldgen.blogspot.com/2017/03)).
- **Structures persistantes pour l'historique** : `rpds` et `imbl` sont sous MPL-2.0 d'après la
  recherche, donc **refusées** par DEC-061 (**source** : [rpds](https://github.com/orium/rpds), [imbl](https://dev.materialize.com/api/rust/src/imbl/lib.rs.html)).
  On écrit nos différences par tuile ; aucune structure persistante externe n'est nécessaire.
- **Annuler à plusieurs** (session en direct) : l'annulation d'un utilisateur ne doit défaire que
  ses propres pas. Les brevets LiveLoop couvrent l'annulation en édition collaborative
  (condenser les opérations des autres entre le « faire » et l'« annuler » dans une pile ordonnée
  séquentiellement ; annulation quand les opérations n'ont pas toutes la propriété d'inverse) :
  **source** ([US 10063603](https://patents.justia.com/patent/10063603), provisoire du 2014-12-11,
  revendications non lues). L'annulation sélective par clés de `commandes.md` est un autre
  mécanisme, mais **non tranché** : à faire lire.
- **Annulation et fichiers sur disque** : les assets importés se recalculent ; un pas
  d'annulation ne les rejoue pas, il pointe sur l'état du document source (**inférence**).

### 2.5 L'inspecteur par réflexion, avec édition de plusieurs objets

La réflexion statique de `ecs.md` §3.14 donne tout : nom, type, bornes, unité, documentation,
défaut. Les formulaires sont donc générés (D5, C-9).

**Ce que font les autres.** Unity montre une instance de préfabriqué avec des surcharges
repérées, et une variante garde ses changements comme surcharges au-dessus de la base, à
plusieurs niveaux ; « tout appliquer » ne vise que le préfabriqué extérieur, un menu contextuel
vise un niveau intérieur. **source** : [manuel Unity, variantes de préfabriqués](https://docs.unity3d.com/2019.1/Documentation/Manual/PrefabVariants.html)
(2019, ancien : **non vérifié** pour la version courante).

**Ce qu'on fait mieux** (**inférence**) :

1. Un champ affiche l'un de quatre états : valeur propre, valeur héritée de la source, valeur
   surchargée, **valeur mixte** (plusieurs objets sélectionnés ont des valeurs différentes).
2. Éditer plusieurs objets est **une commande de lot atomique** (`run_batch`, un seul pas), pas
   N commandes séparées ; un champ mixte ne s'écrit que si la personne tape une valeur.
3. « Appliquer à la source » et « rétablir » prennent **toujours une cible explicite** (quel
   niveau de la chaîne) ; la commande existe côté `scene.md` §3.9 pour les surcharges.
4. Les surcharges **orphelines** de `scene.md` s'affichent dans l'inspecteur avec leur raison.

### 2.6 Navigateur d'assets, vignettes, import, ouverture d'un très grand projet

**Ce que font les autres.**

- Unity : l'import est un pipeline avec cache, indexé sur le fichier source, les réglages
  d'import et la version de l'importeur ; le serveur de cache pour la version 2 s'appelle
  Accelerator et sert au réseau local d'une équipe, avec nettoyage automatique du disque.
  **source** : [Unity Accelerator](https://docs.unity3d.com/2022.1/Documentation/UnityAccelerator.html) ;
  [blog Unity](https://blog.unity.com/en/technology/cache-server-6-0-release-and-retrospective-optimizing-import).
  Un message de forum parle d'un temps d'import qui « augmente de façon exponentielle » avec le
  nombre de changements : **source faible**, **non vérifié**.
- Unreal : le registre d'assets collecte de façon asynchrone des informations sur les assets non
  chargés, mais une interrogation de tout le registre est lente ; un appel d'attente de fin
  pendant le démarrage peut rendre la main avant que les assets de modules pas encore chargés
  soient collectés ; un billet de février 2026 raconte que, sur des projets de millions d'assets,
  la cadence de l'éditeur chute tant qu'une notification de réimport est ouverte. **source** :
  [documentation du registre](https://dev.epicgames.com/documentation/unreal-engine/asset-registry-in-unreal-engine) ;
  [billet de Lars Tofus](https://larstofus.com/2026/02/14/the-curios-case-of-unreals-slow-asset-reimport-notification/) (un seul
  témoignage, ses chiffres ne sont pas repris).
- Un greffon tiers de contrôle d'assets travaille sur un **instantané** pris sur le fil principal
  puis lu par un fil de fond sans toucher au registre. **source** : [forum Unreal, AStore++](https://forums.unrealengine.com/t/astore-assetstooling/2717769).

**Ce qu'on fait** (**inférence**, sur la base des études d'assets déjà verrouillées) :

- L'index des assets est un **fichier persistant, incrémental**, clé = empreinte de contenu
  (DEC-145 : identité d'asset indépendante du chemin). À l'ouverture, **le projet s'affiche
  avant la fin de l'indexation** ; ce qui n'est pas encore indexé est marqué « en cours », jamais
  caché (DEC-142). L'ouverture ne bloque pas.
- Les lectures de l'index par l'interface se font sur **un instantané** immuable ; un fil de fond
  met l'index à jour et publie un nouvel instantané.
- **Vignettes** : rendues par le moteur de rendu (le même, pas un second), en tâche de fond de
  basse priorité (DEC-173), mises en cache sur disque par empreinte (source + réglages +
  version du rendu). Liste virtualisée.
- **Import** : travail long annulable avec progression (`commandes.md` §3.7.1), cache partagé
  d'équipe entre postes (même empreinte = même résultat), séparé du fichier de scène (git).

Aucun chiffre d'ouverture de très grand projet n'a été trouvé publié avec son matériel ; le banc
est à écrire (§ 7).

### 2.7 Jouer dans l'éditeur, avec un état isolé

Voir 2.1 pour les moteurs. **Propositions** (**inférence**) :

- Jouer = **processus enfant** lancé à partir d'un instantané du document composé (scènes +
  surcharges), jamais depuis l'état vivant de l'éditeur. L'état de jeu ne revient jamais dans les
  documents, sauf par une commande explicite « garder cet état » (photo sérialisée).
- L'image du jeu arrive par **surface partagée entre processus** ; l'entrée du clavier et de la
  souris traverse le protocole ; la pause, le pas et le ralenti passent par les modes d'horloge
  de `frame.md`.
- Modifier un asset ou une donnée pendant Jouer est une **commande** qui traverse le protocole
  (T-IO-11 : permutation à la frontière d'image) ; le code natif n'est pas rechargé dans le
  processus de jeu livré (T-NON-42).
- Plusieurs joueurs en Jouer (comme Unity MPPM) = plusieurs processus enfants, chacun avec sa
  piste (DEC-136) ; cadence et mémoire par processus à mesurer.
- **Un plantage du jeu laisse l'éditeur intact** (D11, critère P8) et propose le rapport de
  plantage et le rejeu des commandes (T-JEU-25).

**Brevet.** La recherche « jouer dans l'éditeur, photo et restauration de l'état » n'a renvoyé
aucun brevet de ce sujet. Elle a renvoyé une demande Microsoft sur l'**annulation « analogique »**
d'éditions d'un monde virtuel : restaurer le monde à son état à un instant d'édition antérieur
d'après une séquence d'éditions mémorisée, **source** : [US 2015/0165323](https://uspto.report/patent/app/20150165323)
(statut accordé ou non : non vérifié) ; un autre brevet porte sur la conservation de l'état d'un
univers de jeu pour la relecture ([US 9,776,087](https://uspto.report/patent/grant/9776087)).
Rien ne dit qu'ils touchent Jouer-dans-l'éditeur ; **non tranché**.

### 2.8 Édition à plusieurs en temps réel : opérations, CRDT, verrous

**Ce que font les autres.**

- Omniverse (NVIDIA) : les sessions « live » vivent dans une **couche `.live`** de USD sur un
  serveur Nucleus ; quand deux personnes modifient la même propriété, **la plus récente gagne** ;
  25 utilisateurs concurrents au plus dans certaines applications ; la synchronisation de la
  ligne de temps n'était pas prise en charge lors du FAQ ; service de modification en direct par
  gRPC. **source** : [documentation Omniverse](https://docs.omniverse.nvidia.com/dang/latest/guide/live.html) ;
  [FAQ](https://docs.omniverse.nvidia.com/extensions/latest/ext_core/ext_live/faq.html) (non datées).
- Figma (lu par `etude-equipe.md`, **source** interne) : un serveur par document fait autorité,
  pas un CRDT pur ; dernier arrivé gagne sur la même propriété ; deux propriétés différentes ne se
  gênent pas.
- Unreal « édition multi-utilisateur » (`etude-equipe.md`) : session hébergée par un serveur,
  basée sur le même contenu tiré de la gestion de versions, **source** interne.

**Bibliothèques CRDT en Rust.**

- Loro : licence MIT (métadonnées de la crate), arbre déplaçable (`LoroTree`), version 1.13.x
  vue (la recherche donne des versions contradictoires, de 1.10.3 à 1.14.1). Banc du projet sur
  M2 Max, du 2024-10-18 ; une taille de document de 273 517 octets pour Loro contre 292 742 pour
  Automerge et 226 973 pour yrs sur le jeu de données de l'article Automerge. **source** :
  [docs.rs](https://docs.rs/crate/loro/latest), [Loro, tailles](https://loro.dev/docs/performance/docsize),
  [Loro, bancs natifs](https://loro.dev/docs/performance/native). Aucun banc d'arbre déplaçable
  trouvé : **non vérifié**.
- Automerge : MIT d'après un comparateur ; yrs : le comparateur indique GPL-3.0-ou-plus, ce qui
  contredit mon souvenir ; **non vérifié**, à relire sur la page de la crate avant toute décision.
  **source** : [comparateur](https://www.libhunt.com/compare-automerge-vs-y-crdt).
- La question de l'arbre déplaçable est établie par la recherche : un déplacement atomique dans
  un arbre est défini (Kleppmann et al.) et si deux déplacements concurrents visent le même
  élément un seul prend effet. **source** : [article Automerge+déplacement](https://arxiv.org/pdf/1805.04263v2.pdf) (résultat de recherche, non relu).

**Notre cas** (**inférence**) : tout changement d'éditeur est une **commande** (règle 3), avec ses
clés touchées. Un hôte qui **ordonne les commandes** (journal unique), avec « dernier arrivé gagne
par champ » et des identités stables (`scene.md`), suffit pour un projet de dizaines de
personnes ; il est plus simple et plus rapide qu'un CRDT de toute la scène. Un CRDT garde un
sens pour du **texte long** (notes, répliques de dialogue, scripts de quête) où la fusion
caractère par caractère évite de perdre un paragraphe. Les commandes qui ne commutent pas
(déplacer un nœud sous son propre descendant) sont **refusées par l'hôte** avec une raison
lisible.

Les verrous : les asset lourds se verrouillent déjà par LFS (DEC-145). Pour la scène en direct,
on affiche la **présence** (qui édite quoi, caméra, sélection) sans bloquer ; un verrou **conseillé**,
pas bloquant (`etude-equipe.md`).

**Brevets, d'abord.**

| Brevet | Objet (d'après la page lue) | Statut vu | Marque |
|---|---|---|---|
| US 12,211,005 B2 (NVIDIA), famille de US 11,227,448 et US 12,100,112 | plateforme de génération collaborative de contenu 3D ; revendication 1 résumée : base de données de ressources de scène, applications différentes qui s'abonnent à des sous-ensembles et reçoivent les changements, valeurs de propriétés d'un objet synchronisé déterminées par chaque application | actif ; priorité 2018-08-10 ; expiration ajustée 2041-09-11 d'après la page | **source** : [Google Patents](https://patents.google.com/patent/US12211005) ; revendications lues en résumé seulement, **non tranché** |
| US 10,902,684 B2 (Microsoft) | plusieurs utilisateurs éditent une scène 3D immersive ; verrou d'une région de la scène quand quelqu'un demande à l'éditer | actif ; accordé le 2021-01-26 ; priorité 2018-05-18 ; expiration ajustée 2038-07-26 | **source** : [Google Patents](https://patents.google.com/patent/US20190355181A1/en) ; revendication 1 non lue, **non tranché** |
| US 10,063,603 et US 10,171,581 (LiveLoop) | annulation concurrente et collaborative ; annulation quand les opérations ne vérifient pas toutes la propriété d'inverse de la transformation opérationnelle | probablement actifs (priorité 2014) ; statut non vérifié | **source** : [Justia](https://patents.justia.com/patent/10063603) ; **non tranché** |
| US 12,468,682 B2 (Apple, Thimbleby) | graphes sans conflit de structures de données distribuées (modèles de données CRDT pour des appareils séparés, fusion d'identifiants) | publié 2025-11-11 | **source** : [mtec-sc](https://mtec-sc.org/patents/US-12468682-B2) ; revendications non lues, **non tranché** |
| US 10,325,014 | collaboration convergente de documents, arbre et graphe causaux, opération de déplacement | statut non relevé | **source** : [USPTO](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/10325014) ; **non tranché** |
| US 12,038,897 B2 (co-édition par forêt) | arbre pour un segment, racine et index global envoyés à un serveur de co-édition | accordé 2024-07-16 | **source** ; **non tranché** |

**Lecture pour la conception** (**inférence**) : nos choix — un journal de commandes ordonné
par l'hôte, une présence sans verrou de région, un CRDT seulement pour du texte — restent loin
des revendications résumées de Microsoft (verrou de région) et de NVIDIA (abonnement entre
applications distinctes). Ce rapprochement ne vaut pas lecture ; le conseil en brevets de
DEC-184 doit s'élargir à ces trois familles avant le design de P8.

### 2.9 Modélisation légère et blockout

**Ce que c'est.** Poser vite des volumes simples (boîtes, rampes, murs) pour tester un niveau, les
percer par des opérations booléennes, les tirer en volume.

**État de l'art en Rust.** Deux bibliothèques booléennes en Rust pur : `boolmesh` (inspirée de
Manifold, 0.1.9 vue, **MPL-2.0** donc refusée par DEC-061) et `csgrs` (BSP, licence non relevée,
**non vérifié**). **source** : [boolmesh](https://docs.rs/crate/boolmesh/latest), [csgrs](https://docs.rs/crate/csgrs/latest/source/src/lib.rs).
Manifold est en C++ : exclu (aucune dépendance C++, sauf crate-frontière après recherche
d'une alternative, DEC-083).

**Recommandation** (**inférence**) : le blockout est une **fonction du chantier P8** avec
primitives, extrusion, découpe et booléens écrits chez nous ; la robustesse numérique des booléens
est la partie difficile et se mesure par un banc de maillages difficiles. Aucune source lue ne
compare la robustesse de `csgrs` ; si sa licence est admise, il peut servir d'étalon seulement.
Les modeleurs complets (sculpture, retopologie) restent des outils de Blender : le moteur importe
et exporte (USD, glTF) plutôt que de les refaire ; **inférence**.

### 2.10 Peinture de terrain et de végétation

Le contenu (cartes de hauteur, couches, érosion, végétation) est dans `etude-monde-ouvert.md` et
P6c. Ce que l'éditeur y ajoute :

- Les pinceaux sont des **calculs GPU** qui écrivent dans des tuiles ; l'aperçu est immédiat
  (une prototype confirme des pinceaux en calcul GPU annulables par pile d'historique, **source**
  faible : [prototype](https://civica.chances.deno.net/design/terrain/index.html)).
- L'annulation est par **différence de tuiles, atomique** (§ 2.4).
- Houdini traite les cartes de hauteur comme des **volumes**, convertis en polygones pour entrer
  dans son étage USD (Solaris) : un exemple de séparation entre l'édition (volume) et la scène
  (polygones). **source** : [documentation Houdini 21](https://www.sidefx.com/docs/houdini/heightfields/scattersolaris.html).
- Les couches de peinture sont **non destructives** (ordre, masques, mélange) et chaque couche
  est un asset versionnable ; c'est un choix de format, à fixer avec P6c ; **inférence**.
- Chaque trait est une commande (rejouable : la peinture se fait aussi par script ou par agent).

### 2.11 Éditeurs de graphes : matières, effets, dialogues, quêtes, animation

**Bibliothèques Rust.** `egui-snarl` (MIT) et `egui-graph-edit` (MIT, sans `unsafe`, pour egui 0.34) ;
elles sont liées à egui, donc ne servent que de **référence de fonctions** pour notre bibliothèque
d'interface. **source** : [egui-snarl](https://docs.rs/egui-snarl/), [egui-graph-edit](https://docs.rs/crate/egui-graph-edit/0.8.0/source/README.md).

**Ce que font les grandes applications.** Blender 5.0 (2025-11-18) étend les graphes de géométrie
avec **liasses et fermetures** (bundles, closures) et ajoute les zones de répétition aux nœuds
d'ombrage. **source** : [résumé 5.0](https://gigazine.net/gsc_news/en/20251119-blender-5-0) (résumé de presse :
les notes officielles n'ont pas été ouvertes). Houdini traite tout comme graphe procédural et
répartit les tâches par ses graphes de dépendances (TOPs). **source** : [documentation
Houdini](https://www.sidefx.com/docs/houdini/solaris/usd.html).

**Recommandation** (**inférence** sur les décisions existantes : T-JEU-24 graphes de dialogues et de
quêtes dans le format de scène ; T-EFX-23 graphe de valeurs compilé hors image ; DEC-052 graphe de
matière) :

- **Un seul composant de graphe** dans `t3dd_ui` (déplacement, zoom, groupes, commentaires,
  sélection, copier-coller, tracé de câbles, mini-carte), qui ne dessine que ce qui se voit.
- **Un seul modèle de données de graphe** dans le format de document (nœuds, ports typés,
  liens), avec versions et migration (T-DOC-6) ; les cinq éditeurs (matière, effet, dialogue,
  quête, animation) ne diffèrent que par leur dictionnaire de nœuds.
- **Compilation hors de l'image** ; les erreurs se rattachent à un nœud et un port, et se lisent
  par commande (diagnostics), jamais seulement en couleur.
- Chaque geste est une commande (créer un nœud, relier, supprimer), donc annulable et pilotable
  par un agent. Les graphes de matière décrivent une apparence, pas une logique (D9).

### 2.12 Éditeur de courbes

Aucune source lue sur les éditeurs de courbes eux-mêmes ; ce qui suit est **inférence**, appuyée
sur T-FILM-3 (courbes à plusieurs interpolations, bords déclarés, temps en entiers) et `scene.md` :

- Un seul composant de courbes utilisé par l'animation, les effets, le séquenceur, les réglages
  (courbes d'atténuation) et les entrées.
- Clés = données ; déplacer plusieurs clés d'un coup est une commande de lot ; l'accrochage aux
  images se fait sur le temps entier ; modes de tangente par clé (constante, linéaire, Bézier,
  automatique) ; simplification de courbe (réduction de clés) **à bancs** pour les captures de
  mouvement ; courbes de plusieurs milliers de clés dessinées en une passe.
- L'évaluation de la courbe dans l'éditeur est **la même fonction** que celle du moteur (une seule
  implémentation), pour que l'aperçu ne diffère jamais du jeu.

### 2.13 Séquenceur et cinématiques

C'est le sujet où l'éditeur sert le plus d'usages hors jeu (DEC-177, P6e).

**Ce que font les autres.**

- Le séquenceur d'Unreal compile une séquence en gabarits d'évaluation **immuables** (chaque
  méthode d'évaluation est constante), avec une table de recherche (« champ d'évaluation ») qui
  dit quelles pistes évaluer à un instant ; l'exécution a été reconstruite sur le motif ECS à la
  4.26 pour mieux utiliser le cache, avec le mélange dans son propre système. **source** : [notes
  de conception](https://ikrima.dev/ue4guide/editor-extensions/sequencer/design-notes-from-epic/) (page tierce qui reprend des notes d'Epic) ;
  [billet d'Epic, 4.26](https://www.unrealengine.com/tech-blog/performance-at-scale-sequencer-in-unreal-engine-4-26). Des
  rapports de forum décrivent des défauts de pré-roulement et de post-roulement dans les
  sous-séquences et la nécessité de recompiler pour changer un pré-roulement. **source faible** :
  [forum Unreal](https://forums.unrealengine.com/t/subsequence-tracks-with-pre-post-roll-disabled-are-evaluated-in-pre-post-roll-after-evaluating-in-the-main-subsequence-section/2567470).
- Omniverse a un séquenceur de **montage non linéaire**, avec des pistes de plans qui assignent des
  caméras à des moments précis. **source** : [documentation Omniverse](https://docs-prod.omniverse.nvidia.com/extensions/latest/ext_sequencer.html).
- Unity (ligne de temps) : une question de forum décrit la difficulté de « sauter » à un instant
  en simulant jusque-là. **source faible** : [forum Unity](https://discussions.unity.com/t/how-to-jump-to-a-point-in-the-timeline-or-simulate-it-up-to-that-time/801578).

**Échange de montage.** OpenTimelineIO est sous Apache-2.0, noyau C++, liaison officielle Python ;
aucune liaison Rust officielle n'a été trouvée (une crate de 2020 est un espace réservé sous
BSD-3-Clause, la liaison de vfx-rs est ancienne). **source** : [dépôt](https://github.com/AcademySoftwareFoundation/OpenTimelineIO) ;
[crate](https://lib.rs/crates/opentimelineio). Conséquence (**inférence**) : T-FILM-4 se tient en
**écrivant nous-mêmes la lecture et l'écriture du format JSON d'OpenTimelineIO en Rust**, ce qui évite
tout C++ ; le schéma est public.

**Brevet.** La recherche sur les séquenceurs n'a renvoyé qu'un brevet d'Apple, US 7,805,678 B1,
sur une ligne de temps et le montage de clips, dont la page n'a pas montré les revendications
(**source** : [Patsnap](https://eureka.patsnap.com/patent-US7805678B1) ; **non tranché**) ; le
brevet « paires de clés » US 8,134,558 et le brevet Avid US 6,686,918 sont déjà notés par P6e.
Les séquenceurs d'Unity et d'Unreal existent depuis longtemps ; **inférence** que leurs
fonctions de base sont antérieures aux brevets actifs, **non vérifié**.

**Ce qu'on fait mieux** (**inférence**) :

1. **Évaluation sans état** : l'état d'un instant est une **fonction pure** de (séquence, instant
   en ticks entiers). Aller à un instant arbitraire, glisser, rendre image par image donnent le
   même résultat sans « simuler jusque-là » (DEC-181, T-FILM-2).
2. Les choses qui ont un état (particules, tissu, physique) déclarent un **pré-roulement** et un
   **cache** (instantané aux repères) ; la séquence dit lesquelles, l'éditeur affiche ce que
   coûte le saut (jamais un saut silencieux).
3. **Table de recherche compilée** : pour chaque instant, la liste des sections actives, sans
   balayage de toutes les pistes ; recompilée seulement quand une piste change (rien n'est
   recalculé quand rien ne change).
4. Les pistes visent une propriété **par identité stable** (T-FILM-3) ; renommer ou déplacer un
   objet ne casse pas la piste.
5. L'aperçu et le rendu final sont la **même évaluation** à deux qualités ; le rendu image par
   image passe par la file de rendu (T-FILM-11).
6. Caméras de cinéma physiques (T-FILM-12) et plans (caméra, intervalle, surcharges) comme
   données ; le plan est un comportement de la pile de caméra de jeu (T-JEU-14, DEC-206).

### 2.14 Performances de l'éditeur

**Ouverture d'un très grand projet.** Voir § 2.6. Principe supplémentaire (**inférence**) : le
temps de première image utile est un **critère mesuré** (le projet est utilisable avant la fin
de l'indexation et du chargement des scènes) ; tout chargement lourd est paresseux par document
(`scene.md` §3.12 le prépare : une seule copie par document source).

**Recompilation des shaders sans blocage.** Le schéma commun des moteurs : compiler en tâche de
fond, **garder le dernier pipeline correct actif** jusqu'à ce que le nouveau soit prêt, invalider
le cache par empreinte du shader. Unity compile les variantes en arrière-plan avec un shader de
substitution, et prévient que forcer une compilation synchrone peut figer le rendu de l'éditeur.
Bevy a un cache de pipelines avec états en file, en cours de création sur une tâche de fond, et
un drapeau pour désactiver l'asynchrone. Une bibliothèque de rechargement à chaud (Screen-13)
distingue un accès qui surveille le disque d'un accès qui rend le dernier bon. **source** :
[Unity](https://docs.unity3d.com/Manual/AsynchronousShaderCompilation.html) ;
[cache de pipelines Bevy](https://doc.qu1x.dev/bevy_trackball/src/bevy_render/render_resource/pipeline_cache.rs.html) ;
[Screen-13](https://github.com/attackgoat/screen-13/blob/bd08a1c7daa4b613eceb1b8ea9b036112b01c612/contrib/screen-13-hot/README.md).
Slang offre une API de compilation intégrable (**source** : [guide Slang](https://shader-slanggithubio-aidanfnv-wip.readthedocs.io/en/latest/external/slang/docs/user-guide/08-compiling.html)). Rien de lu ne
traite de Slang plus le rechargement à chaud : **non vérifié**. Règles pour nous
(**inférence**) : jamais de compilation sur le fil de la frame ; une erreur de shader laisse le
dernier pipeline correct et s'affiche comme diagnostic rattaché à la ligne ; l'état « en
compilation » est visible (pastille) ; le jeu de variantes compilées est limité à ce que la scène
visible demande (T-GPU, `etude-gpu-shaders.md`).

**Profileur et débogage intégrés.** `etude-debug.md` et DEC-144 couvrent le profileur, le journal
visuel et la console. Pour l'éditeur : un panneau de coûts qui **lit les compteurs du moteur par
commande** (les mêmes que le terminal), l'enregistrement et le rejeu de sessions, le profil de
l'éditeur lui-même (CPU, GPU, mémoire) ouvert par les mêmes outils. Pas de nouvelle source ici.

### 2.15 Extensions écrites en Rust et en WebAssembly

**Ce que fait Zed** : ses extensions sont écrites en Rust, compilées en WebAssembly selon le
modèle de composants, exécutées par Wasmtime ; l'interface est décrite en WIT et versionnée par
version de Zed (de `since_v0.0.1` à `since_v0.8.0` au moment de la lecture) ; la cible est passée
de `wasm32-wasip1` à `wasm32-wasip2` ; l'objectif premier est l'**isolation** (charger des
bibliothèques dynamiques n'empêcherait pas les plantages). Extensions possibles : langages,
thèmes, débogueurs, extraits, serveurs MCP. **source** : [billet « Life of a Zed extension »](https://www.plushcap.com/content/zed/blog/life-of-a-zed-extension-rust-wit-wasm) ;
[blog Zed](https://zed.dev/blog/language-extensions-part-1).

**Horizon de la norme.** WASI 0.3.0 est ratifiée et sortie le 2026-06-11, avec l'asynchrone natif
du modèle de composants ; Wasmtime 46 (2026-06-22) l'active par défaut, d'après une source de
presse ; la page de la feuille de route dit « depuis Wasmtime 43 » : **dates contradictoires,
non vérifié**. **source** : [Bytecode Alliance](https://bytecodealliance.org/articles/WASI-0.3) ;
[guide de migration](https://component-model.bytecodealliance.org/design/migrating-to-p3.html).
La licence de Wasmtime (Apache-2.0 avec exception LLVM) vient de mon souvenir : **non vérifié** ;
T-JEU-10 a déjà retenu Wasmtime pour les mods.

**Fyrox** : plugins statiques depuis la 0.25, plugins d'éditeur ensuite, rechargement à chaud des
plugins dynamiques depuis la 0.34, plus lents que les statiques, avec un risque si la version du
compilateur diffère. **source** : [livre Fyrox](https://fyrox-book.github.io/beginning/hot_reloading.html).

**Unreal 5.9 (aperçu, 2026-11-16)** ajoute un pont de scripts Python vers une bibliothèque d'interface
Qt ; une source unique : [article](https://digitalproduction.com/2026/11/16/unreal-engine-5-9-preview-agents-canvas-and-a-browser-sized-ambition/). Nous n'embarquons pas de Python (tout en Rust).

**Recommandation** (**inférence**) : deux sortes d'extensions, une seule interface.

1. **Extension Rust de confiance** (de l'équipe, compilée avec l'éditeur, module au sens de
   DEC-101) : rapide, accès complet aux commandes et aux composants d'interface.
2. **Extension WebAssembly isolée** (distribuable, d'un tiers) : compilée en composant, avec une
   interface WIT **tirée du registre de commandes** (une extension appelle des commandes et en
   enregistre ; elle ne touche jamais la mémoire de l'éditeur). Limites de CPU, de mémoire et de
   temps lisibles par commande (T-JEU-10), droits déclarés dans son manifeste (écrire
   dans un document, lire le réseau, etc.), refus affiché si non accordé.
3. **Un panneau d'extension est une donnée** (arbre d'interface décrit en valeurs), dessiné par
   l'hôte ; il ne dessine pas lui-même. Cela évite de laisser du code tiers sur le chemin du
   dessin.
4. **L'interface est versionnée** (une version de l'interface WIT par version de l'éditeur,
   plage de compatibilité dans le manifeste), ce que fait Zed.
5. Rien de natif d'un tiers n'est chargé en dynamique (T-NON-43).

### 2.16 Assistants IA dans l'éditeur

**État des lieux** (2025-2026, sources de presse et de documentation ; plusieurs détails
sont contradictoires entre sources) :

- **Unity AI** : bêta ouverte début mai 2026 d'après la presse ; l'assistant a un mode « Poser »
  en lecture seule et un mode « Agent » qui crée, modifie ou supprime des objets et des assets,
  avec **approbation de l'utilisateur** pour les actions qui modifient ; une passerelle pour
  agents tiers et un **serveur MCP officiel**. **source** : [documentation de l'assistant](https://docs.unity3d.com/Packages/com.unity.ai.assistant@1.5/manual/index.html) ;
  [guide](https://buildfastwithai.com/blogs/unity-ai-open-beta-guide-2026) (presse, **non vérifié**).
- **Unreal** : un assistant expérimental en panneau depuis la 5.7 ; l'aperçu 5.9 (2026-11-16)
  décrit un accès gradué aux outils (Poser, Lire, Modifier, Auto, Complet), un serveur MCP **dans
  le processus de l'éditeur** (HTTP local, registre d'ensembles d'outils, ports et origines
  autorisées réglables), des outils pour le séquenceur et le profilage. **source** : [article
  unique](https://digitalproduction.com/2026/11/16/unreal-engine-5-9-preview-agents-canvas-and-a-browser-sized-ambition/)
  (**non vérifié** par une seconde source). Des greffons tiers font la même chose en 5.7/5.8.
- **Godot** : plusieurs serveurs MCP, dont Godot AI, un module MIT qui contrôle l'éditeur vivant
  (scènes, nœuds, scripts, signaux, matières, animation) avec des captures d'écran pour que l'agent
  voie ce qu'il a fait. **source** : [Glama](https://glama.ai/mcp/servers/hi-godot/godot-ai) (annuaire, **non vérifié**).
- **Blender** : modules MCP qui ouvrent un serveur à l'intérieur de Blender ; compte d'outils
  annoncé par des vendeurs, non vérifiable. **source** : [dépôt](https://github.com/emeryporter/blender-mcp).

**Ce qui nous donne l'avantage** (**inférence**) : puisque *toute action* du moteur est une
commande enregistrée avec son schéma, sa classe d'effet et son annulation (règle 3, `commandes.md`
§3.4), l'éditeur n'a pas besoin d'un second jeu d'outils pour l'IA : l'agent utilise les mêmes
commandes que le terminal. Le brief P8 note que les concurrents simulent des clics ; nous n'en
avons pas besoin.

1. **Niveaux d'accès par classe d'effet** : lecture seule ; modification d'état annulable ;
   modification avec confirmation ; destructrice. Le niveau par défaut est lecture seule
   (T-PIL-5, `commandes.md`).
2. **Un appel d'agent = un pas d'annulation** (ou un lot), et la personne voit le journal des appels,
   avec un bouton pour tout défaire.
3. **Texte d'origine non fiable** : les noms d'objets, textes de scène, répliques sont marqués
   `untrusted` (T-PIL-5), jamais dans une description d'outil, contre l'injection d'instructions
   par un contenu de projet.
4. L'agent **voit** par des commandes de capture (vue 3D, interface seule) et par la lecture du
   document, pas par la simulation de clics.
5. Les modèles locaux de P8c tournent dans un processus séparé sans réseau ; un modèle distant
   n'est qu'une option nommée, éteinte par défaut, qui envoie ce que la personne autorise.

---

## 3. Ce qui fera de nous les meilleurs

La combinaison recommandée tient en cinq traits ; chacun bat un défaut mesurable des concurrents
cités, sans qu'on mesure encore notre moteur.

1. **Tout est commande, y compris l'éditeur.** Un bouton, un raccourci, un geste de pinceau, un appel
   d'agent, une opération d'extension et une édition à plusieurs sont la même chose : une commande
   avec schéma, classe d'effet, clés touchées, annulation. Résultat : l'annulation est cohérente
   (une pile par document), l'IA et le terminal ont la même puissance que la souris, la session en
   direct n'a qu'un journal à ordonner. Les concurrents lisent encore des centaines de rappels
   d'interface sans nom (P8 le dit d'Unreal, **source** interne).
2. **Un éditeur qui ne coûte rien au repos et rien à la vue 3D** (D16, DEC-039) : redessin à la
   demande par fenêtre, vue 3D sur le même device sans copie, Jouer dans un autre processus avec
   image partagée.
3. **Un projet utilisable avant la fin de l'indexation**, avec index incrémental, instantané
   immuable pour l'interface, vignettes en tâche de fond, cache d'import partagé par empreinte.
4. **Un séquenceur dont l'état est une fonction pure du temps entier** : aller à un instant,
   rendre image par image, éditer en direct : la même évaluation, avec ses coûts affichés.
5. **Une ouverture à double étage** : extensions Rust de confiance et WebAssembly isolé, sur la
   même interface tirée du registre de commandes ; agents d'IA à droits gradués par classe d'effet.

**Paris, à mesurer avant de choisir** : surface partagée entre processus sans copie sur chaque
API graphique ; coût d'un hôte de commandes ordonnées contre un CRDT sur une scène très modifiée ;
robustesse de nos booléens ; coût d'appel hôte-invité d'une extension WebAssembly à chaque frame.

---

## 4. Par plateforme (DEC-148, DEC-142)

L'éditeur tourne sur les postes de travail : Windows, Linux, macOS. Les consoles, les téléphones et
les casques sont des **cibles de Jouer** : l'éditeur y envoie le projet cuit et pilote le jeu à
distance par le même protocole. Aucune fonction n'est retirée : ce qui manque est bloqué et visible.

| Sujet | macOS (Metal) | Windows (D3D12) | Linux (Vulkan) | Appareils : Android, iOS, consoles, casques |
|---|---|---|---|---|
| Surface partagée processus à processus | mécanisme du système (surface partagée) : **conçu, à mesurer ici** | tampons partagés DXGI : **conçu sans être mesuré** | mémoire exportée entre processus : **conçu sans être mesuré** | sans objet : Jouer distant, image par flux vidéo ou compositeur |
| Fenêtres détachées, plusieurs écrans | échelle par écran, barre de menus du système (DEC-081) | échelle par écran (anomalies connues de `winit` en échelle fractionnaire, **source** ci-dessus) | Wayland et X11 : échelle fractionnaire et rattachement à tester | sans objet |
| Éditeur sans fenêtre (CI, serveur) | oui (T-PIL-2) | oui, pilote logiciel D3D12 | oui, pilote logiciel Vulkan | sans objet |
| Jouer sur un appareil distant | iOS : possible avec le kit du système, **conçu sans être mesuré** | Xbox : kit sous accord ; bloqué et visible tant que le kit manque | Android : débogage par câble ou réseau ; consoles : bloqué | **bloqué** là où le kit est sous licence (DEC-148) |
| Éditeur en réalité virtuelle (poser et déplacer à la main) | visionOS : chemin écrit, bloqué sans appareil (DEC-184) | OpenXR : écrit, bloqué sans casque | OpenXR : idem | **conçu sans être mesuré** |
| Éditeur dans un navigateur | non prévu en P3b ni P8 ; question ouverte, voir § 11 | idem | idem | idem |
| Entrées : IME, glisser-déposer, presse-papiers | spécifique | spécifique | spécifique | sans objet |
| Cœurs et mémoire | aucun trait supposé | idem (DEC-148) | idem | idem |

Le mode intégré de Godot n'existe pas sous macOS, faute de méthode (**source**, § 2.1) : c'est un
avantage à prendre, pas à subir, puisque nous partageons une image entre processus au lieu
d'incruster une fenêtre. **inférence**.

---

## 5. Ce que les designs de P1 doivent prévoir, maintenant

Aucun code d'éditeur n'est écrit en P1, mais les formats et les types qui le rendront possible, si.
Chaque ligne ci-dessous est une **inférence** appuyée par la section citée. Elle est à valider par
l'architecte du design visé.

| Design | Section | À prévoir |
|---|---|---|
| `commandes.md` | §3.4 (classes d'effet), §3.8 | (a) une **classe de commandes « geste »** : début, mises à jour, fin, fusionnées en un pas par `absorb`, avec un indicateur « geste en cours » lisible ; (b) une **entrée d'annulation par différences par tuile** possible dans le trait `UndoEntry` (les clés suffisent pour la sélectivité, mais une entrée doit pouvoir porter un tampon de différences sans copie complète) ; (c) un **identifiant d'auteur** (personne, agent, extension) dans le contexte de commande, pour l'annulation de chacun et pour le journal ; (d) un **niveau d'accès par classe d'effet** consultable (lecture seule, annulable, confirmation, destructrice), déjà utile pour MCP, indispensable pour l'agent et les extensions ; (e) l'annulation sélective par clés est notée comme **à faire lire** avec les brevets de § 2.8. |
| `commandes.md` | §3.7.1 (travaux longs) | l'import, la cuisson, les vignettes, l'indexation et le rendu de film sont des travaux de ce type ; un **rang de priorité** et une **file de fond** (DEC-173) ; un travail annulable laisse un état valide. |
| `commandes.md` | §3.15 de `scene.md` et piste | la **piste d'édition d'un autre pair** : un journal ordonné par l'hôte, avec reprise après coupure ; le design dit déjà « une piste, un écrivain » ; il doit dire qu'un **hôte distant ordonne** et qu'une commande peut être **refusée par l'hôte** avec raison (cycle de parenté, objet supprimé). |
| `ecs.md` | §3.14 (réflexion) | pour l'inspecteur : un **drapeau « édition à plusieurs »** par champ (peut-on écrire une valeur commune à N objets ?), l'**ordre d'affichage** et le **groupe** (section repliable) dans `FieldDesc`, une **catégorie** de composant ; pour les extensions : des descripteurs de type **sérialisables** hors processus (c'est ce qui fera la liaison WIT). |
| `ecs.md` | monde | un **second monde** (aperçu : matière, effet, personnage, vignette) vivant à côté du monde de la scène, sans partage d'identités : le design dit déjà qu'un monde ne contient pas tout un document (DEC-181). Il faut dire que l'éditeur en crée plusieurs. |
| `scene.md` | §3.9, §3.12 | l'**état de chaque champ pour l'inspecteur** (propre, hérité, surchargé) doit se **lire par commande** pour N objets en un appel, sans charger la source entière ; la **vignette et l'empreinte d'un document** sont une donnée du document ou de son index, pas un fichier à part ; la **présence** (caméra, sélection) n'est jamais écrite dans un document. |
| `scene.md` | §3.14 (éditions) | la **sélection** n'est pas un document mais un état de l'éditeur ; les identités stables y servent de clés ; un geste de pinceau de terrain est une édition de **données lourdes** (tuiles) hors du texte du document (T-DOC-7). |
| `reglages.md` | état local / partagé | **disposition des panneaux, raccourcis, thèmes, échelles par écran** sont des réglages de la portée « utilisateur » ou « poste », jamais du projet versionné (DEC-145 le dit pour les réglages ; confirmer pour la disposition). |
| `frame.md` | modes d'horloge | l'éditeur est **un consommateur de la boucle** : un rythme par fenêtre, « redessiner à la demande », cadence réduite hors premier plan (réglable, non codée en dur), image par image et pas pour Jouer ; confirmer qu'**aucun rythme de l'éditeur** n'est en dur. |
| `core.md` | types | type de **version d'interface d'extension** (plage), type de **droit d'extension** ; l'identifiant d'**auteur** de commande. |
| `ordonnanceur.md` | classes de tâche | une classe « éditeur / interface » à priorité propre, sans jamais prendre le temps de la frame du jeu. |

Aucun de ces points ne demande d'écrire un éditeur : ce sont des champs, des classes et des règles
qui seraient coûteux à ajouter après la validation.

---

## 6. Où le reste se range, chantier par chantier

| Chantier | Ce que l'étude lui donne |
|---|---|
| **P2** (GPU et présentation) | surface de présentation **par fenêtre** avec rythme propre ; export et import de surfaces partagées entre processus sur les trois API (Metal, D3D12, Vulkan) ; lecture du tampon d'identifiants pour la sélection ; file de calcul de fond pour les vignettes. |
| **P3b** (premier éditeur) | architecture à processus ; fenêtres détachables ; viewport, manipulateurs, sélection, recherche ; arbre de scène ; inspecteur par réflexion avec multi-édition et surcharges ; historique avec fusion des gestes ; commandes d'éditeur et test de parité ; extension Rust de confiance (points d'accroche déjà demandés par le brief). Les conventions du manipulateur et de l'accrochage sont à écrire en P3b. |
| **P4** (assets) | index persistant incrémental par empreinte, cache d'import partagé, vignettes ; ouverture progressive ; import CAO et USD (déjà prévu). |
| **P6c** (terrain, végétation) | pinceaux GPU, annulation par différences de tuiles, couches non destructives. |
| **P6e** (séquenceur et film) | évaluation sans état, table de recherche compilée, pré-roulement et cache des choses à état, lecture et écriture d'OpenTimelineIO en Rust, caméras, plans, éditeur de courbes partagé. |
| **P8** (éditeur complet) | Jouer en processus enfant à image partagée ; session d'édition en direct ; éditeurs de graphes (un composant, un modèle) ; blockout ; navigateur d'assets complet ; profileur de l'éditeur ; extensions WebAssembly isolées ; panneaux d'IA. |
| **P8c** (modèles d'IA) | niveaux d'accès par classe d'effet, journal d'appels, un pas d'annulation par appel d'agent ; commandes de capture pour que l'agent voie. |
| **P9c** (production virtuelle) | commandes de l'éditeur pour piloter des grappes ; la session partagée peut servir de modèle à la distribution de scène (à examiner). |

---

## 7. Bancs de préparation à écrire avant de choisir

Machine de mesure du moment : MacBook Pro M2 Max (Metal). Ce que cette machine n'exécute pas (D3D12,
Vulkan) est **conçu sans être mesuré** et le banc le dit (DEC-142, DEC-148). Aucun résultat n'existe
encore ; tous les chiffres sont à produire.

| Banc | Question | Mesure |
|---|---|---|
| `prep-editeur-image-partagee` | Une surface partagée entre processus coûte-t-elle quelque chose par rapport à la même vue dans le même processus ? | temps de frame de la vue, latence image-à-image, mémoire ; Metal ici, D3D12 et Vulkan écrits et validés par pilote logiciel |
| `prep-editeur-fenetres` | Plusieurs fenêtres natives, plusieurs échelles, glisser-déposer, repos | coût CPU et GPU au repos pour N fenêtres, saut d'échelle, redimensionnement sans accroc ; deux écrans simulés |
| `prep-editeur-latence-entree` | Délai de l'entrée à l'image affichée dans l'interface et dans la vue 3D | par plateforme (DEC-148), caméra rapide si disponible, sinon horodatages ; publie la méthode |
| `prep-editeur-historique` | Mémoire par pas, fusion de gestes, pas de terrain par tuiles | 10⁶ pas, un trait couvrant N tuiles ; atomicité d'annulation sur toutes les tuiles |
| `prep-editeur-inspecteur-multi` | Édition de 10⁵ objets sélectionnés | temps de la commande de lot, un seul pas, mémoire ; affichage de l'état hérité / surchargé / mixte |
| `prep-editeur-index-assets` | Ouverture d'un projet synthétique de 10⁶ assets | temps de la première image utile, mémoire, indexation incrémentale après 10³ changements, lecture sur instantané pendant la mise à jour |
| `prep-editeur-vignettes` | Débit et coût des vignettes de fond | vignettes par seconde sans toucher la cadence de la vue (DEC-173), cache par empreinte |
| `prep-editeur-graphe` | Composant de graphe | 10⁴ nœuds, mouvement et zoom, coût au repos, câbles |
| `prep-editeur-session-commune` | Hôte de commandes ordonnées contre CRDT sur du texte | N pairs simulés, latence de convergence, taille du journal ; Loro (MIT) comme étalon du texte long seulement |
| `prep-editeur-jouer-demarrage` | Temps de lancement de Jouer depuis un instantané | de la commande à la première image du jeu ; avec et sans cache de shaders |
| `prep-editeur-shaders-rechargement` | Recompilation sans blocage | temps de frame de l'éditeur pendant N compilations ; dernier pipeline correct gardé en cas d'erreur |
| `prep-sequenceur-evaluation` | Évaluation sans état d'un instant arbitraire | 10⁴ pistes, saut quelconque, coût du pré-roulement ; complète `prep-pistes` de DEC-181 |
| `prep-extension-wasm` | Coût d'une extension WebAssembly | appel hôte-invité par commande et par frame, mémoire, démarrage ; Wasmtime derrière notre interface |
| `prep-editeur-booleens` | Robustesse des booléens du blockout | une collection de maillages difficiles, taux de réussite et temps ; étalon : une bibliothèque tierce hors dépendance |

Les bancs `bench/editeur-au-repos` et `bench/editeur-vue-3d` du brief P3b restent les critères
de livraison ; ces bancs-ci préparent le choix.

---

## 8. Brevets et licences

### 8.1 Brevets (aucun n'est tranché)

Rappel : la recherche a trouvé de quoi **nommer** des brevets actifs, pas de quoi **juger** leurs
revendications. Aucune revendication n'a été lue en entier.

| Domaine | Ce qui a été trouvé | Statut | Ce qu'on en retient |
|---|---|---|---|
| Édition collaborative en temps réel | NVIDIA US 12,211,005 B2 (famille US 11,227,448, US 12,100,112) ; Microsoft US 10,902,684 B2 (verrou de région) ; LiveLoop US 10,063,603 et US 10,171,581 (annulation collaborative) ; Apple US 12,468,682 B2 ; US 10,325,014 ; US 12,038,897 B2 | actifs ou publiés ; **non tranché** | pas de verrou de région ; présence sans blocage ; annulation de chacun à relire ; conseil en brevets avant le design de P8 |
| Jouer dans l'éditeur | aucun brevet de ce sujet trouvé ; demande Microsoft US 2015/0165323 (annulation analogique d'un monde virtuel) ; US 9,776,087 (conservation d'état de jeu) | demande dont l'issue n'est pas connue ; **non tranché** | la photo et la restauration sont une pratique ancienne des moteurs (Unity, Flax, petits moteurs Rust), **non vérifié** comme art antérieur daté |
| Séquenceurs | Apple US 7,805,678 B1 (ligne de temps, montage) ; US 8,134,558 et US 6,686,918 déjà notés par P6e | **non tranché** | le conseil de DEC-184 les relit ; rien d'écrit qui dépende d'une édition par paires de clés (T-NON-21) |
| Manipulateurs | aucun brevet trouvé | **non tranché** (aucun brevet ancien vérifié) | écrire le nôtre ; relire avant de figer l'accrochage |
| Préfabriqués et variantes | aucun brevet trouvé (la recherche n'a renvoyé que la documentation d'Unity) | **non tranché** | notre modèle de compositions est dans `scene.md` |

### 8.2 Licences

| Bibliothèque | Version vue | Licence (source) | `deny.toml` (DEC-061) | Usage proposé |
|---|---|---|---|---|
| `transform-gizmo` | 0.9.0 | MIT ou Apache-2.0 | admise | étalon seulement |
| `egui_dock` | 0.19.0 vue (0.12 à la lecture de la licence) | MIT | admise | référence ; non utilisée (notre interface) |
| `egui-snarl`, `egui-graph-edit` | 0.12 ; 0.8 | MIT | admise | référence de fonctions |
| `loro` | 1.13.x (versions contradictoires) | MIT | admise | étalon du texte long, après banc |
| `automerge` | non relevée | MIT (comparateur) | admise sous réserve | étalon éventuel ; non vérifié |
| `yrs` | non relevée | GPL-3.0-ou-plus selon un comparateur, **contredit mon souvenir** | **à vérifier** avant tout usage | non utilisée |
| `rpds`, `imbl` | 1.1.0 ; non relevée | MPL-2.0 | **refusées** | non utilisées (historique par différences à nous) |
| `boolmesh` | 0.1.9 | MPL-2.0 | **refusée** | non utilisée |
| `csgrs` | 0.20.1 | non relevée | **à vérifier** | étalon éventuel |
| OpenTimelineIO (noyau) | non relevée | Apache-2.0 | admise | schéma public ; lecture et écriture en Rust chez nous, sans le noyau C++ |
| Wasmtime | 46 (selon presse) | Apache-2.0 avec exception LLVM (souvenir) | **non vérifié** | déjà retenu par T-JEU-10 |
| GPUI (Zed) | 0.2.2 (docs.rs), pré-1.0 | Apache-2.0 selon un fork ; non relevée sur la page officielle | **à vérifier** | référence de conception seulement |
| Bevy Feathers | 0.20 | MIT ou Apache-2.0 (licence de Bevy, souvenir) | **non vérifié** | référence |

---

## 9. Ce qui n'est pas vérifié

- Aucune revendication de brevet n'a été lue en entier : tous les brevets sont « non tranché ».
  Le statut des brevets LiveLoop, Apple, US 10,325,014 et US 12,038,897 n'est pas confirmé.
- Les propriétés de plateformes pour les surfaces partagées entre processus (coût, latence,
  contraintes) sont du raisonnement sur les API, pas des mesures.
- La licence de `yrs` (une source la dit GPL, ce qui me paraît faux) ; celles de Wasmtime, de
  `csgrs`, de GPUI et de Feathers ; la version exacte de la crate `loro`.
- Les dates de Wasmtime et de WASI 0.3 sont contradictoires entre sources de presse.
- Unreal 5.9 : une seule source pour ses outils d'agent ; les détails d'Unity AI viennent de la
  presse et de la documentation de versions anciennes du paquet.
- Aucun chiffre d'éditeur (ouverture de projet, latence d'entrée, mémoire de l'historique) n'a été
  trouvé publié avec son matériel. Les tailles de documents CRDT ci-dessus viennent d'un banc de
  l'équipe de Loro (M2 Max, 2024-10-18) et ne disent rien de notre cas.
- Les anomalies de `winit` sont citées d'après des fils de versions non relevées.
- Rien n'a été trouvé sur : le détail de « Jouer » dans Fyrox, l'éditeur de courbes des grandes
  applications, la recherche d'objets et d'assets, la robustesse de `csgrs`, le coût de
  l'éditeur de Bevy (non sorti), le blockout d'Unity et de Blender.
- Les brevets d'éditeur de graphes (programmation visuelle) n'ont pas été cherchés.
- Je n'ai pas lu `trillion3d-interface.md` ni `docs/specs/editeur.md` en entier (la spec fait plus de
  47 Ko) ; j'ai lu le brief de P3b, de P8, de P6e, de P8c, les en-têtes des specs et des études, et les
  sections des designs de P1 citées par recherche de texte.

---

## 10. Les dix recommandations

1. **L'éditeur est un processus du moteur bâti sur `t3dd_ui`, Jouer est un processus enfant à
   partir d'un instantané, l'image revient par surface partagée entre processus** (jamais par fenêtre incrustée) ;
   l'éditeur complet n'entre jamais dans un jeu livré, seule une vue de débogage lecture seule
   reste en module de test. (P2, P3b, P8)
2. **Toute action de l'éditeur est une commande**, y compris le geste de pinceau, l'appel d'agent
   et l'opération d'extension ; un auteur est inscrit dans le contexte de commande ; le test de parité
   couvre chaque bouton. (P1, P3b)
3. **Un historique d'annulation par document**, fusion de gestes, lot atomique, et **entrées par
   différences de tuiles, atomiques sur toutes les tuiles** ; structures persistantes à nous (MPL
   exclu). (P1, P3b, P6c)
4. **Inspecteur par réflexion avec édition de plusieurs objets en un lot atomique**, quatre états
   de champ (propre, hérité, surchargé, mixte), cible explicite pour appliquer ou rétablir. (P1,
   P3b)
5. **Un seul composant de graphe et un seul modèle de données** pour matière, effets, dialogues,
   quêtes, animation, **un seul composant de courbes** partout ; erreurs de compilation rattachées
   à un nœud. (P3b, P6b, P8)
6. **Un index d'assets persistant et incrémental, lu sur instantané**, projet utilisable avant la fin
   de l'indexation, vignettes de fond, cache d'import partagé par empreinte. (P4, P8)
7. **Fenêtres natives détachables, une surface et un rythme par fenêtre**, aucun rendu au repos,
   recompilation des shaders en fond avec conservation du dernier pipeline correct, latence d'entrée
   mesurée par plateforme. (P2, P3b)
8. **Session en direct : un hôte qui ordonne les commandes, dernier arrivé gagne par champ, présence
   sans verrou de région**, CRDT seulement pour le texte long si un banc le justifie ; conseil en
   brevets avant le design de P8. (P8)
9. **Séquenceur à évaluation sans état et à table compilée, échange OpenTimelineIO écrit en Rust** ;
   les choses à état déclarent pré-roulement et cache. (P6e)
10. **Extensions à deux étages (Rust de confiance, WebAssembly isolé) sur une interface tirée du
    registre de commandes, versionnée ; agents d'IA à droits gradués par classe d'effet, lecture
    seule par défaut, un pas d'annulation par appel.** (P8, P8c)

---

## 11. Questions pour le mainteneur (recommandation en premier)

1. **Jouer dans l'éditeur.** (a) Processus enfant à image partagée, seul chemin (recommandé,
   conforme à P8 et à D11). (b) Processus enfant, plus un mode « simuler » dans le processus de l'éditeur pour les
   physiques seulement. (c) Processus enfant, avec l'option d'incruster la fenêtre sur les systèmes où l'image partagée manque.
2. **Édition à plusieurs en direct.** (a) Hôte qui ordonne les commandes, présence sans verrou
   (recommandé). (b) Un CRDT pour toute la scène (plus de brevets à lire, plus lourd). (c) Rien en P8,
   git seul.
3. **Extensions.** (a) Rust de confiance et WebAssembly isolé (recommandé). (b) WebAssembly seulement.
   (c) Rust seulement.
4. **Brevets.** (a) Élargir le conseil de DEC-184 aux familles NVIDIA, Microsoft, LiveLoop, Apple
   et à l'annulation collaborative avant le design de P8, et aux manipulateurs avant P3b
   (recommandé). (b) Le faire seulement au design de P8.
5. **Manipulateurs.** (a) Écrire les nôtres, `transform-gizmo` en étalon de banc (recommandé).
   (b) Prendre `transform-gizmo` comme dépendance.
6. **Blockout et booléens.** (a) Écrire les nôtres en P8, la robustesse mesurée par banc
   (recommandé). (b) Importer le modelage de Blender et ne rien écrire.
7. **Agent d'IA, niveau d'accès par défaut.** (a) Lecture seule, chaque modification confirmée
   (recommandé). (b) Modifications annulables sans confirmation, destructrices confirmées.
8. **Éditeur dans un navigateur** (export web, P8b). (a) Non prévu, question rouverte en P8b
   (recommandé). (b) Prévu comme cible dès P8.

Les sources sont citées en ligne, à côté de chaque affirmation ; toutes ont été consultées le 2026-11-18.
