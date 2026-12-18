# interface-de-jeu — 13. Écarts, risques, questions ouvertes … 13.4 Questions pour le mainteneur
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Ce qui le lève |
|-------|------|----------------|
| **Les bancs `prep-ui-*` ne sont pas faits avant la porte**, contrairement à l'étude (§7), à DEC-191 et DEC-192 et au brief de P3b (consigne du mainteneur pour ce design, « aucun banc » ; DEC-223 l'a fait pour P1) | six choix reposent sur une hypothèse (§13.2) | la question 1 ; les bancs avec les premiers lots ; un amendement après chaque mesure |
| **Deux fils créés par des bibliothèques** : `arboard` sous X11 et `accesskit_unix` sous Linux `[à vérifier]` | deux fils hors de l'ordonnanceur, nés hors de l'image, jamais sur son chemin (§10, table des fils) ; le fil des boîtes de Windows n'est plus un fil de bibliothèque (`t3dd-os-dialog` de `presentation.md`) | la validation de ce design les liste ; plus tard, un client du bus d'accessibilité sur notre ordonnanceur |
| **Une chose que le système offre et que ce design garde à nous, accordée par le mainteneur** (DEC-275, DEC-276 (3)) : les barres de défilement (question 15 : les nôtres, qui suivent le réglage de l'ordinateur) ; les bulles d'aide (question 14) sont celles du système sous macOS et Windows (DEC-276 (2)) ; le sélecteur de couleur suit la logique de l'app de référence (il reste ouvert quand on clique ailleurs, §3.15.5 ; DEC-277) ; et **quatre défauts retenus sans question, qui suivent le système** (le glisser-déposer, les objets copiés, le choix d'une police, les menus d'un jeu en fenêtre : questions 11, 16, 17, 18), dits au mainteneur dans le résumé | d'ici les réponses, chaque chose a un défaut écrit et ce qui manque est bloqué et visible (DEC-142) | questions 14 et 15 ; un mot du mainteneur pour renverser un défaut |
| **Les services de texte du système** (correction orthographique, dictionnaire, lecture du texte choisi) ne sont pas offerts par nos champs en P3b (§3.15.5, table) | un manque face aux champs du système (DEC-275, ligne 1) | une suite : brancher le champ sur l'interface de texte du système, par plateforme, dans la couche du système |
| **La couche du système** est écrite en brouillon (`presentation.md` amendement [`014-les-surfaces-du-systeme-dec-275`](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/amendements/014-les-surfaces-du-systeme-dec-275.md)), pas encore validée ; ce design en dépend pour toute la colonne « éditeur » du §3.15.5 et pour l'en-tête | sans elle, l'éditeur n'a ni menu du clic droit du système, ni liste hors de sa fenêtre, ni alerte, ni notification, ni en-tête servi au système | la validation de l'amendement 14 et ses lots (`presentation.md` 14.12) ; les lots `ui-surfaces-systeme` et `ui-en-tete` attendent leur fusion (§14) |
| **Le glisser entre fenêtres sous Wayland** | bloqué et visible : le glisser de l'interface n'y a aucune position globale, et l'appareil de données du système est à winit, hors de portée (`presentation.md` 14.6) | une version de winit qui l'offre |
| **La barre de menus de Windows reste claire sur un éditeur sombre** : aucune interface documentée ne l'assombrit (§3.15.6) | un écart visible à l'éditeur web (DEC-081) | **question 3** |
| **Pas de menu d'application sur un bureau Linux sans menu global** (GNOME) | les menus restent jouables par raccourcis, menus contextuels et commandes, mais aucune barre ne les montre | question 10 |
| **La lecture qui manque à la spec n'a pas été faite avant ce design**, alors que le Déroulé du brief (étape 1), l'exigence EX-16 et la §15 de la spec la demandent ; l'étude `trillion3d-interface.md` n'a pas non plus été remise à jour sur l'éditeur web (T3D-11) | sur neuf sujets (la saisie de texte et la méthode de saisie, le presse-papiers et le curseur, le mode d'entrée et la capture, les menus et surgissants, le glisser-déposer, les arbres et tables, les styles et thèmes, le texte bidirectionnel, l'accessibilité), le design est conçu sur l'état de l'art et **« mieux que l'app de référence » n'y est pas établi** par une lecture : il n'est établi que là où la spec a lu (§1) | DEC-269 (« le design avant les grands composants », « d'après ce qui est écrit, sans étude ni banc neufs ») couvre l'ordre ; la lecture se fait après la validation si le mainteneur l'accorde (**question 12**), et ce qu'elle trouve vient par amendement (§13.6) |
| **T-UI-6 et l'étude §4 (verrouillée, DEC-150) retiennent `vello_cpu` pour les captures et la CI sans carte graphique** ; ce design les fait par son **dessinateur de référence** | aucun téléchargement de Vello en P3b ; `vello_cpu` reste le moteur du module `ui_vector` (P8) | la raison : le dessinateur de référence trace **les mêmes enregistrements d'instance** que la carte, avec les mêmes formules (§3.10), ce qui fait de lui l'oracle des essais d'or ; `vello_cpu` tracerait une autre description (des chemins), avec d'autres formules : une capture sans carte ne montrerait plus ce que montre la carte. À valider avec ce design ; s'il est refusé, `vello_cpu` entre pour les captures à côté de l'oracle |
| **Une exception au partage des fichiers entre lots** (règle 07 : « deux lots ne modifient jamais le même fichier ») : `crates/t3dd_ui/Cargo.toml`, `src/lib.rs` et `src/module.rs` appartiennent à `ui-modele` ; chaque lot suivant de `t3dd_ui` y **ajoute une ligne** (sa dépendance, la déclaration de son module, l'inscription de ses sous-étapes, de ses commandes et de ses réglages), sans en changer aucune | des conflits de fusion d'une ligne, résolus en gardant les deux lignes | la même exception que `presentation.md` §14 pour `src/module.rs` (validé) ; tous ces lots partent après la fusion de `ui-modele` ; `stage.rs` n'est **pas** partagé : il tient une table de sous-étapes et de points d'accroche du routage, que chaque lot remplit par sa ligne d'inscription (§14) |
| **Une exception à une promesse de `presentation.md` (`VALIDÉ`, EX-11 : « l'âge d'une entrée ne dépend pas de son genre »), acceptée par le mainteneur (DEC-279)** : avec l'interface installée, une touche, un bouton et un mouvement non capturé destinés à l'application attendent le passage de routage (§3.7) ; EX-14 est tenue sans exception | pour la personne, à sa vraie taille (§3.7, « Ce que coûte la voie choisie ») : (i) un saut de lot et un passage court avant un pas ou une image où une entrée qui compte est arrivée (non mesuré ; le réveil du conducteur seul : 43 à 53 µs au p99 sur la machine de mesure) ; (ii) derrière une entrée de l'interface qui fait attendre, de s + w à T + s + w, soit au pire **environ une image et demie** à 60 images par seconde si l'étape publie sa main avant la moitié de l'image ; (iii) arrivée autour du début d'une image (après la borne de lecture du dernier passage d'avant la borne), au plus s + w et la durée de ce passage, et un pas de plus si une frontière tombe dans cet intervalle ; (iv) dans un lot de rattrapage, l'entrée arrivée pendant le lot attend le suivant ; (v) à la relecture d'avant l'envoi, une touche n'apporte plus rien de neuf (jusqu'à la durée de la préparation de l'image) ; la souris capturée garde son âge, et le curseur libre aussi dans le cas prouvé (C-7 tenue par construction, à vérifier par le banc) ; (vi) la caméra capturée s'arrête derrière un raccourci qui peut retirer la capture et finalement la garde, de s + w à T + s + w, puis rattrape (moins bien que l'app de référence ; un raccourci marqué `keeps_capture` ne l'arrête pas) ; (vii) un clic dans une fenêtre dont l'interface bouge à cette image attend la fin de sa mise en page (g au lieu de s), et ce qui le suit avec lui ; quand l'interface bouge à chaque image, la relecture du curseur libre ne sert plus ; (viii) une entrée qui fait attendre vers une fenêtre réduite est servie par un lot d'étape sans image | **tranchée par le mainteneur le 2026-11-30 (DEC-279), à valider à la porte avec ce design** ; écrite à la ligne `EX-11` du §2 de `presentation.md` et dans sa demande 1 ; mesurée par les scénarios « touche de l'application », « touche après un clic d'interface », « caméra capturée », « caméra au curseur libre » et « caméra suspendue » de `bench/latence` (§12) |
| **Une promesse de `frame.md` (`VALIDÉ`, §3.6) change : « aucun étage n'attend l'autre »** (demande 30 ; DEC-264 : un retrait se demande au mainteneur) | le pas et l'image n'attendent toujours ni l'un l'autre ni l'étape d'interface ; mais chacun attend, quand une entrée qui compte est arrivée, **un passage court** (un saut de lot, de l'ordre de 50 µs au p99 pour le réveil du conducteur sur la machine de mesure, et le passage), et l'image attend en plus la fin d'un passage déjà en vol ; jamais pendant une partie à la souris capturée sans touche, ni pour un mouvement dans une zone calme | le mainteneur le valide à la porte (§13.11 (1)) ; sans routeur installé, rien ne change ; la variante sans saut de lot est pire (§11) |
| **Une promesse de `commandes.md` (`VALIDÉ`) change : l'aller-retour d'une commande `ui.*`** (demande 31 ; DEC-264) | une commande `ui.*` n'est plus jouée à la frontière d'un pas (au plus un pas plus 500 µs au p99, 8,8 ms à 120 pas par seconde) mais par l'étape d'interface : au plus une période de l'écran plus le temps jusqu'à la sous-étape 1 (environ 17 ms à 60 Hz) ; elle demande une image, si bien qu'au repos elle n'attend jamais plus | le mainteneur le valide à la porte (§13.11 (1)) |
| **EX-19 : les règles de verrouillage et de capture du pointeur ne sont pas conçues** (spec `interface-en-jeu.md` §17.1) | les quatre règles de verrouillage et les cinq règles de capture manquent au lot `ui-entrees` | « Les quatre règles de verrouillage et les cinq règles de capture du pointeur (EX-19) ne sont pas conçues ici : un amendement de ce design les conçoit (réglages `ui.pointer.lock_rule` et `ui.pointer.capture_rule` déclarés au §9 avec défauts, bornes et raison lue dans la spec §17.1 ; commande `ui.pointer.set` au §9 ; essais), relu en conformité et validé (DEC-233) avant tout code de cette part du lot `ui-entrees` ; le reste du lot n'en dépend pas. » |
| **L'instantané de choix est une possession partagée d'infrastructure par fenêtre** (§3.22), alors que DEC-115 dit « une par monde » | une par fenêtre ouverte (fenêtres de la réserve comprises), prise hors de l'image, visible par `ui.root.get` | le précédent de `WindowKeepAlive` de `presentation.md` (§3.7, une par fenêtre, validé avec DEC-251) la rend acceptable ; elle tiendrait aussi « une par monde » avec un seul tableau pour toutes les fenêtres, si la validation le préfère ; aucune question n'est nécessaire |
| **Une mise en page qui dépasse le budget est reprise en tête de l'image suivante**, alors que `frame.md` §3.17 point 2 (validé) l'envoie « en tâches de fond » | le même effet pour la personne (l'image part avec l'interface d'avant, l'étape n'attend jamais, `frame.ui_over_budget` compté) ; le formage du texte, lui, part bien en tâches de fond | une tâche de fond qui écrirait le monde d'interface entre deux étapes en serait un second écrivain ; la demande 25 du §13.5 précise la phrase de `frame.md` sans en retirer la promesse |
| **Deux gestes de composants que la charte rapporte à l'app de référence sont gardés** (charte §9.3, T3D-10) : glisser la valeur sur le champ numérique lui-même, et le bouton « prendre le fichier choisi dans le navigateur » du champ de fichier | signalés à la porte, comme DEC-081 le demande pour ce qui vient encore de l'app de référence | **question 6** ; le glisser sur le champ est un geste courant ailleurs (Blender le fait sur ses champs de nombre), décidé ici pour cette raison ; le bouton est à décider par `editeur.md` |
| **Le presse-papiers qui tient autre chose que du texte** (une image, des fichiers) : `ui.clipboard.set` ne garde pour son retour que du texte ; un agent est alors refusé ; la copie d'une personne le remplace comme toute application | aucune perte que la personne n'ait faite elle-même | les formats d'image et de fichiers du presse-papiers (question 16) |
| ~~Deux textes du dépôt disaient encore « Windows et Linux : ligne haute »~~ (T3D-6, DEC-081) | levé : accordés à DEC-272 par l'agent qui conduit (`20d131ba`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md` du 2026-11-30, 16 h 15) | — |
| **La charte `trillion3d-interface.md` décrit des fenêtres dessinées dans la page** (dialogues, fenêtres flottantes, voile, pile d'avis, sélecteur de fichiers en colonnes) | une contradiction d'écrit avec DEC-275 | DEC-275 l'emporte là où elle décrit une fenêtre (`docs/specs/A-FAIRE-DANS-L-ORDRE.md`, 2026-11-30, 16 h 15) ; ce design n'en reprend que l'apparence |
| **Le lot GPU attend deux designs non écrits** (`shaders-et-pipelines.md`, `render-graph.md`) et la vue attend `renderer.md` | le dessin par la carte arrive après eux | question 4 (le dessinateur de référence d'ici là) |
| **Les lots `ui-plateforme-*` écrivent dans des crates de `presentation.md`** | des fichiers d'un autre design ; leurs dossiers DEC-083 sont faits dans ces lots | l'accord de `presentation.md` (§13.5, demande 9) |
| Le jeu d'icônes, les thèmes à fort contraste, les raccourcis par défaut | laissés à `editeur.md` | `editeur.md` |

### 13.2 Ce qui n'est pas mesuré

**Rien de ce design n'est mesuré.** Aucun banc n'a été écrit ni lancé (consigne du mainteneur) ; aucun
chiffre de ce design ne vient de notre moteur. Les seuils du §1 et du §12 sont proposés. Les bancs que
l'étude demandait avant la porte (DEC-191, DEC-192) :

| Banc | Ce qu'il tranche | Hypothèse prise sans lui | Si le banc dit autre chose |
|------|------------------|--------------------------|----------------------------|
| `prep-ui-mise-en-page` | Taffy avec nos murs contre une mise en page maison à arène ; 10³, 10⁴, 5·10⁴ éléments ; 0, 1, 10 % changés ; budget de 1 ms pour 10⁴ éléments à 1 % ; zéro allocation ; et la taille de cellule de la grille de choix | Taffy 0.16.1 derrière `LayoutRules`, cache par élément, murs structurels ; `ui.hit.cell_px` = 64 | l'intérieur de `t3dd_ui::layout` change ; ni les règles ni les composants ne bougent (DEC-102, réversible) |
| `prep-ui-texte` | atlas calé contre courbes exactes contre MSDF contre Vello : netteté à 12, 14, 16, 24, 48 px et 100, 150, 200 %, temps de carte pour 5 000 glyphes en 1080p et 4K, mémoire, premier affichage | deux chemins ; `ui.text.atlas_max_px` = 48 ; quart de pixel ; calage léger | si les courbes seules suffisent : l'atlas sort, un seul chemin (DEC-191) ; sinon la frontière se règle |
| `prep-ui-ecritures` | coût et exactitude de la mise en forme en arabe, hébreu, hindi, thaï, chinois, japonais, coréen, emoji, texte mélangé | HarfRust par Parley suffit ; `ui.text.sync_budget_us` = 200 | une écriture fausse se signale en amont et se contourne derrière `TextService` |
| `prep-ui-couche` | tuiles et couche vivante contre instances seules contre texture entière ; HUD clairsemé, menu plein, éditeur ; 1080p et 4K ; temps de carte, écriture mémoire, énergie par image (T-CPU-22) | `ui.layer.mode = auto` (§3.11) ; tuiles de 256 px ; 3 et 30 images pour passer et quitter la couche vivante | le défaut de `ui.layer.mode` change (`live` ou `tiles`), sans toucher au reste |
| `prep-ui-reactivite` | abonnements sur `changed_rows` contre signaux ; 10⁴ liaisons, 1 % changent ; zéro lecture à vide | abonnements | l'index des alimentations change, pas leur forme |
| `prep-ui-a11y` | coût de l'arbre accessible, client branché ou non ; 10⁴ éléments ; poussée complète et incrémentale | zéro sans client | si l'adaptateur coûte au repos, il ne se crée qu'au premier signe d'un client (là où le système le dit) |
| `prep-ui-vecteurs` | Vello GPU et CPU, maillages en cache, courbes ; 10² à 10⁴ chemins | sans objet en P3b | P8 |
| `prep-ui-monde` | panneaux du monde : texture sale seulement contre courbes directes ; 1, 16, 64 panneaux | sans objet en P3b | P6b |

Ne sont pas mesurés non plus, et sont dits « à mesurer » dans la table des réglages : l'inertie du
défilement, le poids de la navigation sur l'axe croisé, la cellule de la surface libre, la vitesse du
zoom à la molette, la marge de défilement des rangées, le bord qui fait défiler pendant un glisser.

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| Le cache de Taffy recalcule plus que nos murs ne le laissent prévoir (sa clé de cache dépend des contraintes connues) | `prep-ui-mise-en-page` ; au pire, nos murs court-circuitent Taffy au-dessus d'eux (une racine partielle par mur) |
| Les courbes exactes coûtent cher sur une carte intégrée quand beaucoup de petits glyphes y passent (petits triangles) | l'atlas porte le texte courant ; les courbes ne servent qu'en attendant l'atlas et aux grandes tailles ; `prep-ui-texte` sur la machine de mesure |
| La mémoire des tuiles d'un éditeur à plusieurs fenêtres en 4K | plafond `ui.tiles.budget_bytes`, éviction hors de vue, mode `live` en repli |
| Les entrées qui attendent derrière l'interface (§3.7) sont plus fréquentes qu'on ne le pense (un HUD cliqué souvent pendant qu'on joue au clavier), et le retard d'une touche de l'application se sent | `route.held` et le scénario « touche après un clic d'interface » de `bench/latence` le disent ; seule l'entrée qui **active** fait attendre ; un rôle qui ne change jamais la main et un raccourci `hand_neutral` le déclarent et ne font plus attendre ; la table de la main s'enrichit des effets connus d'avance (un bouton qui ouvre une surface déclarée, dont le focus de départ est connu : le passage peut l'appliquer lui-même) |
| Le saut de lot du passage de routage coûte plus que prévu (le réveil du conducteur, puis d'un worker) | le scénario « touche de l'application » le mesure avec et sans interface ; les entrées qui ne comptent pas en retirent déjà la plus grande part (la souris) ; repli à demander alors à `frame.md` : que l'ordonnanceur lance le lot de pas ou d'image à la fin du lot de routage sans repasser par le conducteur (un départ chaîné), s'il l'offre ; la variante « premier nœud du pas et de l'image » est pire (§11) |
| Une déclaration fausse d'un composant (un rôle ou un raccourci dit neutre qui change la main) | `route.declared_neutral_changed_hand` le compte et le journal le nomme ; les rôles de la liste fermée sont vérifiés à l'inscription (`role_hand_declaration_matches_its_intents`) ; un composant d'un tiers (P8) déclare ses rôles par la même liste |
| `presentation.md` ou `frame.md` n'acceptent pas leur demande (1 et 30) | aucun repli qui tienne DEC-279 sans eux : le design reviendrait au mainteneur |
| L'éditeur de texte de Parley (avant sa version 1) change d'une version à l'autre | tout passe par `TextDraft` ; les essais d'acceptation tirés de l'aperçu gardent le comportement |
| La chaîne de dépendances d'`accesskit_unix` et d'`arboard` sous Linux porte une licence refusée | `cargo deny` au départ du lot ; à défaut, Linux sans adaptateur (bloqué, visible) le temps d'écrire le client du bus |
| Les designs de shaders, de graphe de rendu, de rendu et d'image finale arrivent tard | le dessinateur de référence (question 4) ; le contrat de composition est écrit ici et demandé dès maintenant (§13.5) |
| Le mélange en sRVB et le mélange linéaire ne donnent pas le même texte que l'éditeur web | question 7 ; capture côte à côte avec l'éditeur web |
| La barre de menus de Win32 reste claire sur un éditeur sombre (le thème sombre des menus n'a pas d'interface documentée) ; une rangée grisée n'y a pas de bulle | à vérifier au lot du pont ; la raison d'une grisure se lit toujours par `ui.menu.get` ; la teinte de la barre est la question 3 |
| AppKit sert l'équivalent clavier d'une rangée avant que winit voie la touche : un raccourci partirait deux fois | la table des raccourcis marque « servi par le système » les accords du menu de l'application sous macOS (§3.15.6) ; essai `app_menu_chord_fires_once` au lot du pont |
| Un composant de l'aperçu cache une hypothèse de dessin par pixels (un pixel de bordure compté à la main) | essais d'or par le dessinateur de référence, et comparaison au pixel avec les captures de l'aperçu pendant le passage |
| Un menu du clic droit ou une alerte du système tient le fil principal dans sa propre boucle (`[à vérifier par presentation.md]`) : les événements de fenêtre et les demandes de l'interface attendent pendant ce temps | rien de l'interface n'attend le fil principal (§5) ; les images partent des fils de présentation ; ce qui doit continuer pendant ce temps est dit par `presentation.md` 14.7 ; `modal_keeps_engine_and_other_windows_running` le mesure |
| La réserve de fenêtres coûte trop de mémoire de carte sur une petite machine, ou une fenêtre réveillée met trop longtemps à présenter | la réserve et ses réglages sont à `presentation.md` 14.5 (`system_ui.popup.pool`, `.keep_ms`, `.pool_bytes`), mesurés par B11 ; côté interface, une racine de la réserve est bornée (`ui.raised.instances_initial`, instantané à la taille d'une surface) |
| Une fenêtre sans bordure transparente (coins arrondis et ombre de la charte) n'est pas possible partout | coins et ombre du système là où il les donne à une fenêtre opaque, coins droits ailleurs, dit (`presentation.md` 14.5) |
| La personne refuse les notifications de l'éditeur (macOS demande son accord), ou le bureau n'a pas de service de notifications | la ligne d'état et le journal gardent tout avis ; `ui.status` le dit (`[notification]` bloquée) ; aucun avis n'est perdu |
| Les essais de l'hôte `system` dépendent d'un pont réel | un pont d'essai qui joue le système (mêmes demandes, mêmes enregistrements de réponse) sert à la CI ; le pont réel se vérifie par plateforme au lot de `presentation.md` |

### 13.4 Questions pour le mainteneur

**État au 2026-11-30, après le questionnaire de DEC-276 et la règle de DEC-277 : plus aucune question
ouverte dans ce design.** Tranchées par le mainteneur (DEC-276) : **4** (l'éditeur dessiné par le
processeur), **12** (les sept sujets lus avant la validation : fait, spec `interface-en-jeu.md` §17,
§13.11), **14** (les bulles du système sous macOS et Windows, contre notre recommandation ; les nôtres
sous Linux ; §3.15.5), **15** (nos barres, qui suivent le réglage de l'ordinateur), et la **2** par la
question 17 de `presentation.md` (oui, lot par lot, chaque bibliothèque redemandée avant son
téléchargement avec son nom, sa source et sa taille). **Sorties de la liste, réglées par DEC-277 et la
lecture (spec §17)** : **13**, tranchée ensuite par le mainteneur lui-même le
2026-11-30 (DEC-279, « comme l'app de référence ») : chaque entrée est livrée une par une, dans l'ordre, à ce qui a
la main à cet instant, et c'est l'interface qui le dit (§3.7) ; EX-14 tenue sans exception ; un seul
reste, l'ordre entre deux fils d'écriture, à sa taille au §3.7, pas moins bien que l'app de référence ; une exception
à EX-11, qu'il a acceptée, à valider à la porte avec deux promesses d'autres plans qui changent
(§13.11 (1)) ; et **5** (les pièces de base dans un paquet à part, employé par
l'éditeur et offert à ce que l'on fabrique avec le moteur, comme chez l'app de référence ; module choisi par le
projet, DEC-101). Le texte des questions ci-dessous est gardé tel qu'il a été posé.

**L'état d'avant** (accord avec `presentation.md`, 14.16 ; la conformité
voulait onze questions au lieu de vingt-cinq). Les numéros de ce design sont gardés pour que les
renvois du texte tiennent ; **six questions étaient posées au mainteneur par ce design** :
les questions **4, 5, 12, 13, 14 et 15**, dans cet ordre d'importance : 13, 14, 4, 5, 15, 12. Les autres
sont, sous leur numéro :
- **fondues dans une question de `presentation.md`** : 2 (dans sa question 17, une seule question sur
  les téléchargements), 3 et 10 (dans sa question 13, le menu sous Windows et Linux) ;
- **un défaut retenu, sans question**, dit dans le résumé (table « Ce que ce design retient sans
  question »), que le mainteneur peut renverser d'un mot : 1, 6, 7, 8, 11, 16, 17, 18 ;
- **plus tard** : 9, au lot qui livrera une application faite avec le moteur.

Chaque question posée dit ce qu'elle change, puis les options, la recommandation en premier, et ce que
coûte chacune. Ce que la règle du 30 novembre (DEC-275) tranche déjà n'est pas posé : le menu du clic
droit, les notifications, les alertes, les boîtes « ouvrir / enregistrer » sont ceux du système ; les
listes, le sélecteur de couleur et la palette s'ouvrent dans une fenêtre du système.

**Question 1. Défaut retenu : valider ce plan sans ses mesures préalables, comme pour le cœur du
moteur** (dit au mainteneur dans le résumé, qu'il peut renverser). DEC-269 a déjà dit « sans étude ni
banc neufs » ; huit choix gardent un défaut écrit, que les mesures corrigeront après, chacun dans une
seule partie du code (§13.2).

**Question 2. Fondue dans la question 17 de `presentation.md`** (une seule question sur les
téléchargements, pour les deux designs). Ce design y demande les bibliothèques qu'il emploie et ce
qu'elles tirent à leur tour (§10) ; la liste de 14.11 doit les nommer toutes (§13.5, demande 28).

**Question 3. Fondue dans la question 13 de `presentation.md`** (où va le menu de l'application sous
Windows et Linux sous notre en-tête) : la couleur de la barre de menus de Windows n'a de sens que si
la réponse garde cette barre ; si elle la garde, le défaut est de la laisser claire (aucun code non
vérifié par le compilateur, dont la règle n'admet l'usage que faute d'autre moyen).

**Question 4. En attendant que la carte graphique sache dessiner l'interface (deux plans ne sont pas
encore écrits), que voyez-vous ?** Ce que ça change : quand vous voyez le nouvel éditeur.
1. **(recommandé)** L'éditeur dessiné par le processeur, à peu près à la vitesse de l'aperçu, plus vite
   pour les petits changements, rien au repos, **sans vue 3D** d'ici là ; ses listes, ses fenêtres de
   dialogue et de réglages aussi, chacune dans sa fenêtre du système ; la carte graphique prend la
   suite sans rien jeter. Coût : plus lent qu'à la fin pendant cette période.
2. Attendre le dessin par la carte graphique. Coût : l'éditeur visible plus tard.
3. Garder l'aperçu jusque-là. Coût : deux interfaces à tenir en même temps.

*(Accord du 2026-12-03, §15.)* La question est répondue (DEC-276 (1), §13.11). Elle supposait un aperçu
remplacé par un nouvel éditeur ; ce n'est plus le cas : l'aperçu est devenu l'éditeur. Ce que le dessin de
référence change au dessin de l'éditeur se tranche dans `editeur.md` (§3.16).

**Question 5. Les boutons, champs et listes de l'éditeur : un jeu peut-il s'en servir tels quels, et
où les range-t-on ?** Ce que ça change : un jeu a les mêmes boutons que l'éditeur, écrits une seule
fois, sans rien de l'éditeur.
1. **(recommandé)** Oui, dans un paquet de code à part, partagé par l'éditeur et les jeux. Coût : un
   paquet de code de plus.
2. Oui, dans le cœur de l'interface, comme le prévoyait le plan du premier éditeur. Coût : un cœur
   plus long à reconstruire après chaque changement ; tout jeu embarque tous les composants.

**Question 6. Défaut retenu : garder le glisser sur un champ de nombre** (un geste qui vient de l'app de référence
d'après la charte, courant ailleurs, que Blender emploie aussi), **et laisser au plan de l'éditeur le
bouton « prendre le fichier choisi dans le navigateur »** d'un champ de fichier (le dépôt depuis le
navigateur et la recherche dans le champ existent déjà). DEC-081 demande de signaler ces gestes, pas de
poser une question : c'est dit dans le résumé, et le mainteneur peut renverser.

**Question 7. Défaut retenu : le bord des lettres et des ombres mélangé comme dans l'éditeur web**
(`ui.blend_space = srgb`), le calcul plus juste en réglage. DEC-081 veut l'apparence de l'éditeur web,
que le mainteneur compare côte à côte.

**Question 8. Défaut retenu : un repère à la couleur d'accent sur l'élément choisi, seulement quand on
navigue au clavier ou à la manette, retiré au premier clic.** L'accessibilité par défaut (DEC-192, la
règle de Microsoft pour les jeux, XAG 112) le demande ; à la souris, rien ne change par rapport à la
charte.

**Question 9. Plus tard, au lot qui livrera un jeu.** L'éditeur prend les polices du système, comme
l'éditeur web ; aucune police n'est livrée en P3b ; le choix des polices livrées avec un jeu, leur poids
et leur licence se demanderont au lot qui livre un jeu.

**Question 10. Fondue dans la question 13 de `presentation.md`** (le menu de l'application sous Windows
et Linux, sous notre en-tête), qui traite aussi le bureau GNOME, sans barre de menus du système.

**Question 11. Défaut retenu : le glisser-déposer du système** sous Windows et macOS dès le premier
éditeur (son curseur et son image, le dépôt d'un asset sur le bureau ou dans un autre logiciel), le
glisser de l'interface entre nos fenêtres sous Linux (§3.15.4). C'est la règle du 30 novembre (le
système d'abord), et le plan de la fenêtre le prévoit déjà. **Sous condition** pour **recevoir** nos
objets dans nos fenêtres (accord avec `presentation.md` 14.16, passe courte, MP2) : la prochaine
version de la bibliothèque de fenêtres, encore en essai, le fait sans code délicat ; si elle n'est pas
publiée au départ du lot, deux morceaux de code que le compilateur ne vérifie pas (un sous Windows, un
sous Mac) seraient demandés **à ce moment-là**, avec leur dossier, et pas validés aujourd'hui ;
commencer un glisser n'en demande aucun. Dit dans le résumé ; le mainteneur peut demander de garder le
glisser de l'interface partout jusqu'à l'éditeur complet.

**Question 12. Sept sujets n'ont pas été lus dans le code de l'app de référence avant ce plan : la saisie de texte,
le copier-coller, qui reçoit la souris et le clavier (l'interface, le jeu, ou les deux), les listes et les arbres, les
styles, l'écriture de droite à gauche, l'accessibilité. Les faire lire ?** (Les menus, les fenêtres
qui s'ouvrent et le glisser-déposer de son éditeur ont été lus le 30 novembre.) Ce que ça change :
savoir si l'on fait vraiment mieux que l'app de référence sur ces sept sujets.
1. **(recommandé)** Oui, après la validation, pendant les premiers lots ; ce qui est trouvé vient
   corriger le plan. Coût : une place d'agent ; le plan peut bouger un peu.
2. Non. Coût : on ne sait pas si l'on fait mieux que l'app de référence sur ces sept sujets.
3. Oui, avant la validation. Coût : la validation attend.

**Question 13. Une touche peut-elle se perdre, très rarement, quand un menu se ferme ?** Quand un menu
se ferme (par Échap, par exemple), une touche tapée dans la même fraction de seconde (un soixantième
environ) peut n'arriver ni au menu ni au jeu ; elle est comptée. Le plan de la fenêtre, que vous avez
validé, promettait qu'aucun appui n'est jamais perdu : je ne retire pas cette promesse sans vous. Ce
que ça change : rarement, une lettre ou une commande du jeu perdue juste après la fermeture d'un menu.
1. **(recommandé)** L'accepter, comptée et mesurée ; si la mesure montre qu'elle arrive souvent,
   passer à l'option 3. Coût : très rarement, une touche perdue.
2. La rendre au jeu après coup. Coût : l'ordre des touches peut changer (une touche arrive après une
   autre tapée plus tard) ; le plan de la fenêtre doit être refait sur ce point.
3. Réduire encore le risque : la touche qui ferme un menu change tout de suite où vont les touches
   suivantes, sans attendre l'image suivante. Coût : un peu de travail de plus à chaque frappe, une table
   de plus à tenir ; la perte devient beaucoup plus rare sans disparaître tout à fait.

**Question 14. Les bulles d'aide : celles du système, ou les nôtres ?** Quand la souris reste sur un
bouton, une petite bulle dit ce qu'il fait. macOS et Windows ont leurs propres bulles ; Linux non.
Votre règle veut le système d'abord, sauf si vous en décidez autrement. Ce que ça change : ce que
montre la bulle, et si elle est la même partout.
1. **(recommandé)** Les nôtres, comme dans l'éditeur web, chacune dans une petite fenêtre du système (rien
   de dessiné dans la fenêtre de l'éditeur) : le nom, une explication, le raccourci clavier bien
   présenté, et la raison quand un bouton est grisé ; les mêmes sur les trois systèmes. Coût : on garde
   à nous une chose que macOS et Windows savent faire.
2. Celles du système sur macOS et Windows. Coût : sur Mac, du texte simple seulement ; sous Windows,
   un titre et quelques lignes de texte ; dans les deux cas, sans le raccourci mis en forme ni l'image
   d'un bouton grisé ; des bulles différentes d'un système à l'autre et de l'éditeur web ; et, sur
   chacun des deux systèmes, un petit morceau de code que le compilateur ne vérifie pas (aucune
   bibliothèque ne donne ces bulles sans lui), dans la pièce à part qui en tient déjà d'autres. Sous
   Linux, qui n'a pas de bulles à lui, la réponse est celle de la question 19 du plan de la fenêtre
   (les nôtres, ou celles du bureau GNOME).

**Question 15. Les barres de défilement : nous les dessinons nous-mêmes ; doivent-elles au moins suivre
le réglage de l'ordinateur ?** Le système a ses propres barres, mais il ne les prête pas à une liste
dessinée par nous : les prendre voudrait dire refaire chaque liste avec les pièces du système, et
perdre l'apparence de l'éditeur web et ce qu'une IA ou un script peut faire par commandes. Garder les nôtres, c'est garder à
nous une chose que le système offre, et votre règle veut alors que je vous le demande. Mac et Windows
ont une préférence : barres toujours visibles, ou seulement pendant qu'on fait défiler. Ce que ça
change : l'apparence des barres, et si elles se voient au repos.
1. **(recommandé)** Nos barres, à l'apparence de l'éditeur web, qui se montrent ou se cachent selon la
   préférence de l'ordinateur. Coût : sur un ordinateur réglé « pendant le défilement », les barres ne se
   voient pas au repos, contrairement à l'éditeur web.
2. Nos barres, toujours visibles, comme l'éditeur web. Coût : on ne suit pas la préférence de la
   personne.

**Question 16. Défaut retenu : un objet copié dans l'éditeur (un nœud d'un graphe, des objets de la
scène, une image) passe par le presse-papiers du système**, sous un format à nous et aussi sous forme
de texte : on le colle dans une autre fenêtre, dans un second éditeur ouvert, le texte dans un éditeur
de texte, l'image dans un logiciel de dessin. C'est la règle du 30 novembre (le système d'abord). Si
une bibliothèque de plus est nécessaire, elle passera par la question unique des téléchargements.

**Question 17. Défaut retenu : pour choisir une police installée sur l'ordinateur, la fenêtre du
système** sur Mac et Windows, notre liste dans une fenêtre du système sous Linux, qui n'en a pas ; et
seulement le jour où le plan de l'éditeur en a besoin. Choisir une police déjà dans le projet passe par
le navigateur du projet.

**Question 18. Défaut retenu : un jeu qui tourne dans une fenêtre dessine ses menus et ses listes dans
son image**, comme presque tous les jeux, et comme en plein écran ; un jeu qui veut des fenêtres du
système le règle dans son projet (et prend alors le module des fenêtres du système, absent par défaut
d'un jeu). La règle du 30 novembre vise l'éditeur.

