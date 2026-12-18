# trillion3d-interface — 7. Organisation de l'éditeur … 7.6bis Autres surfaces
Index : [trillion3d-interface.md](005-etudes-trillion3d-interface.md)

## 7. Organisation de l'éditeur

### 7.1 Menus

Barre de menus (`menus.ts`, `MenuBar`) : **Trillion3D** (À propos, Raccourcis) · **Fichier** (Nouveau…,
Nouveau projet…, Nouveau fichier ▸ [une entrée par sorte de document], Ouvrir un projet, Ouvrir un
dossier du disque, Importer/Exporter un projet (.zip), Fermer, Enregistrer, Enregistrer sous,
Importer des fichiers, Exporter le jeu…) · **Édition** (Annuler, Rétablir, Couper/Copier/Coller,
Dupliquer, Supprimer, Tout sélectionner, Grouper, Séparer en morceaux, Modules…) · **Acteur** (Formes,
Lumières, Jeu, Sélectionner ▸, Attacher…) · **Fenêtre** (une ligne par panneau, grisée avec sa raison si
l'onglet ne l'offre pas ; Afficher ▸ : Icônes, Volumes, Boîtes englobantes, Brouillard, Post-traitement,
Axes de la vue, Statistiques ; Signets ; Réinitialiser la disposition) · **Outils** · **Construire**
(Vérifier les scripts, Exporter le jeu) · **Aide** (Apprendre, Référence de l'API, Exemples, Bac à sable,
Connecter une IA (MCP), Copier la liste des actions, Licences). Un menu ou une ligne n'est affiché que
si l'onglet au premier plan le permet (`requires`) et si son module est allumé (`module`) ; **une ligne
sans effet sur cet onglet est grisée en disant pourquoi** (`menuRefusals`). Les menus ont un seul niveau
de sous-menu.

### 7.2 Barres d'outils

Colonne d'outils verticale **posée sur le viewport** en haut à gauche (`PANE_TOOLBAR_COLUMN`), qui suit le
mode (sélectionner / déplacer / pivoter / échelle / cadrer / isoler / perspective / modes d'affichage :
éclairé, fil de fer, rayons X, éclairage seul, ombres, matériaux, clusters, LOD…) ; **barre d'aimantation**
(§ 5.3) au-dessus avec Jouer/Arrêter ; sélecteur de mode (§ 1.3) ; menus propres au mode
(Paysage, Feuillage). Mêmes barres dans l'éditeur d'image, l'éditeur d'interface, le graphe de matière.

### 7.3 Vues et documents

Le centre est une zone d'**onglets de documents** (Dockview) ; chaque sorte de fichier a son éditeur :
scène (viewport 3D, jusqu'à quatre volets), matière (graphe nodal React Flow + aperçu ; arêtes
pointillées de 3 px `border`, accent quand choisies), instance de matière, système de particules, ressource
physique, table de données, ciel, image (éditeur de pixels à calques), interface (GUI), carte de contrôles,
graphe d'animation, son, séquence (Sequencer), script (éditeur de code, Problèmes, compilation), modèle
ouvert comme scène. Aucun document ouvert : l'**accueil** (bibliothèque de modèles, projets,
`--sc-home-width: 1100px`). Chaque onglet n'a que les panneaux qui lui servent (§ 1.3) ; « Réinitialiser la
disposition » revient à l'ouverture de la vue.

### 7.4 Navigateur de contenu et bibliothèque

- **Navigateur de contenu** (bande basse gauche) : barre `CollectionBar` dans la ligne de titre ; trois
  colonnes : **arbre de dossiers** (la ligne « Ma bibliothèque », puis « Collections » repliable
  avec un « + » qui crée une collection, puis « Favoris », puis le projet et ses dossiers en retrait ; une ligne
  vide est grisée avec la raison), **fichiers** (vue Icônes : vignettes 64 px → `THUMBNAIL_SIZE`, ou
  vue Liste détaillée : Nom, Type, Taille, Modifié, Dossier en recherche), **aperçu/informations**. Vignettes
  **dessinées** pour les images, vidéos (≤ 512 Mo), sons, modèles, matières, ciels (mises en cache dans un dossier
  caché du projet). Sortes de fichier : scène, script, texture, modèle, audio, vidéo, données, texte,
  interface, carte de contrôles, graphe d'animation, séquence, type de feuillage, matière, particules,
  table de données, ciel, couche HLOD, ressource physique, pion, autre (chacune : icône MDI + teinte de domaine).
  Menu `+` : crée un fichier depuis un modèle. Renommage sur place (F2), duplication, suppression,
  renommage en masse, import de fichiers/ZIP.
- **Bibliothèque de modèles** (bande basse) : 1 453 modèles au 8 novembre 2026 (particules 758, matières
  273, séquences 156, interfaces 85, scènes 51…) ; trois colonnes comme le Navigateur ; « aucune apparence
  nouvelle ».

### 7.5 Mode Jouer

Bouton **Jouer** au bout de la barre d'aimantation (⌘↩), pas dans l'en-tête. Le jeu se construit **sur
la scène telle qu'elle est maintenant, modifications non enregistrées comprises**, dans un `<canvas>` posé
**sur le viewport** (`PlayOverlay`, `bg-viewport`, `z-30`, `inset-0`), avec un calque DOM pour l'interface
de jeu et un panneau `PlayDebug`. Pendant le jeu la colonne d'outils est inerte (`inert`). Au démarrage :
`EmptyState` « Démarrage… » (échec : « Le jeu n'a pas pu démarrer »). Une **aide de touches** (6 s) dit comment
prendre et quitter la souris. **Arrêter** revient à la scène telle qu'avant. Pause, dilatation du temps,
journal de la partie dans le Journal de sortie. Réglages de jeu par le panneau **Mode de jeu** (scène de
départ, pion joué, vue première/troisième personne/dessus, interface affichée au départ, carte de touches,
réglages du personnage par sections Marche, Saut et chute, Corps, Vue, Accroupi, Nage et vol, Simulation ;
« Cette scène » surcharge le projet, ↺ rend au projet).

### 7.6 Modules activables

Les fonctions du moteur sont des **modules**, allumés ou éteints **pour tout un projet**
(Édition › Modules…). La liste vient du moteur (`schema.modules` : nom, phrase, `requires`, parties,
allumé par défaut ou non). Au commit lu de l'éditeur (`c44c2e38`, 16 novembre 2026), le schéma généré en
liste **dix** : ciel, statistiques, physique, paysage, particules, audio, animation, effets d'image,
mesure de la machine et repères de travail. Le feuillage est suivi par l'éditeur par son nom, avec le
paysage pour l'herbe, mais **n'est pas dans cette liste du schéma** `[à vérifier : si le moteur le déclare
ailleurs]`. Le commit `c44c2e38` fait suivre à l'éditeur l'audio, l'animation, les effets d'image et le
feuillage ; à l'export, le dossier moteur du jeu laisse de côté les fichiers que seuls les modules éteints
du projet demandent. La vue d'édition garde toujours les repères et la mesure de la machine, quoi qu'en dise
le projet : ce sont les outils de l'éditeur. L'état vit dans `Project.modules` (un nom à `false` =
éteint ; absent = allumé). La fenêtre Modules liste chaque module avec sa phrase, ce qu'il demande, ce qui
le demande, un interrupteur et une recherche. Allumer un module allume ses dépendances ; l'éteindre éteint
ses dépendants **après une question** qui dit ce que le projet en utilise (« 3 corps, 1 contrainte »)
et enregistre les onglets touchés. **Rien n'est supprimé** des fichiers. Un module éteint fait disparaître :
ses panneaux, lignes de menu, sections de Détails, éléments de Placer des acteurs, pages de réglages,
documents de sorte, actions (refusées). Mécanisme unique : champ `module` sur chaque surface, lu par
`moduleOn` ; **jamais un second mécanisme**. Le choix est enregistré dans le projet et **non annulable**.

### 7.6bis Autres surfaces

Réglages (fenêtre : Apparence — thème sombre/clair/système, densité confortable/compacte, accent
personnalisé, échelle de texte 0,85–1,4, réduction de mouvement —, Navigation, Raccourcis, Rendu, Moteur,
Compte, MCP) ; Qualité du rendu (préréglage + groupes) ; Statistiques ; Génération par IA cloud ;
Sequencer (pistes de `--sc-track-header` 140 px) ; éditeur de code.

---

