# Étude — L'éditeur d'un moteur de jeu et d'application 3D — partie 4/4
Index : [etude-editeur.md](../etude-editeur.md)

## 3. Ce qui fera de nous les meilleurs

La combinaison recommandée tient en cinq traits ; chacun bat un défaut mesurable des concurrents
cités, sans qu'on mesure encore notre moteur.

1. **Tout est commande, y compris l'éditeur.** Un bouton, un raccourci, un geste de pinceau, un appel
   d'agent, une opération d'extension et une édition à plusieurs sont la même chose : une commande
   avec schéma, classe d'effet, clés touchées, annulation. Résultat : l'annulation est cohérente
   (une pile par document), l'IA et le terminal ont la même puissance que la souris, la session en
   direct n'a qu'un journal à ordonner. Les concurrents lisent encore des centaines de rappels
   d'interface sans nom (P8 le dit de l'app de référence, **source** interne).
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
- l'app de référence : une seule source pour ses outils d'agent ; les détails d'Unity AI viennent de la
  presse et de la documentation de versions anciennes du paquet.
- Aucun chiffre d'éditeur (ouverture de projet, latence d'entrée, mémoire de l'historique) n'a été
  trouvé publié avec son matériel. Les tailles de documents CRDT ci-dessus viennent d'un banc de
  l'équipe de Loro (M2 Max, 2024-10-18) et ne disent rien de notre cas.
- Les anomalies de `winit` sont citées d'après des fils de versions non relevées.
- Rien n'a été trouvé sur : le détail de « Jouer » dans Fyrox, l'éditeur de courbes des grandes
  applications, la recherche d'objets et d'assets, la robustesse de `csgrs`, le coût de
  l'éditeur de Bevy (non sorti), le blockout d'Unity et de Blender.
- Les brevets d'éditeur de graphes (programmation visuelle) n'ont pas été cherchés.
- Je n'ai pas lu `trillion3d-interface.md` ni `docs/specs/000-etudes/009-editeur/etude-reference.md` en entier (la spec fait plus de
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
