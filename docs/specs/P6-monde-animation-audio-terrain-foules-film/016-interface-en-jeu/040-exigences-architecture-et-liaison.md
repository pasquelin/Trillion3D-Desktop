# interface en jeu — 2. Exigences, réponses, existant, propriétaires ; 3.1 à 3.8 Architecture ; 5. Modèle d'exécution ; 6. Mémoire
Index : [039-interface-en-jeu-sommaire-et-validation.md](039-interface-en-jeu-sommaire-et-validation.md)

## 2. Exigences reprises des specs

Source : `024-etude-reference.md` (§ 14, § 17, § 18.6, § 19.7). Preuves des recommandations : `038` § 6 et § 7.
« Unreal fait » cite la spec ; « nous » renvoie à la section du design qui répond.

### 2.1 EX-1 à EX-44

| Exigence | Défauts de spec visés | Réponse du design | Section |
|---|---|---|---|
| EX-1 écran immobile : zéro processeur d'interface | GUI-F1, F2, F6, F7, F13 | aucune sous-étape ne tourne sans ligne sale ; aucun curseur synthétique ; tuiles propres ni écrites ni envoyées ; mesure à zéro | §3.3, §3.9 |
| EX-2 coût proportionnel au changement | GUI-F1, F2 | `changed_rows` par aspect ; une tuile par zone touchée | §3.3 |
| EX-3 détection exacte et locale, sans lecture à chaque image | GUI-F5, CL-5, CL-6 | abonnements (§3.4) ; la liaison compare et salit seulement si la valeur diffère | §3.4 |
| EX-4 zéro allocation sur le chemin chaud | GUI-F4, F20, F30 | arènes des workers ; réserves gardées ; tests d'allocation | §6 |
| EX-5 rien ne bloque la simulation ; parallélisme | GUI-F3, F12 | étape « interface » de `002-boucle-d-image` ; sous-étapes en tâches | §5 |
| EX-6 tirages selon les états, pas selon les éléments ; écran statique sauté | GUI-F2, F10 | instances par état ; tuiles propres reposées sans tirage | §3.9 |
| EX-7 écrans en données et en Rust ; aucune liaison par script | GUI-F5 | documents de scène ; liaisons typées ; événements typés | §3.2, §3.4 |
| EX-8 création peu coûteuse | GUI-F11 | un écran = un lot de création de l'ECS depuis son modèle compilé ; aucune recherche par nom | §3.2 |
| EX-9 texte en cache ; un glyphe neuf ne bloque rien ; atlas plein sans invalidation | GUI-F9, F13, CL-7, CL-8 | formation en fond ; repli en courbes ; atlas par pages, éviction par page | §3.10 |
| EX-10 zone sûre, échelle, sens d'écriture : entrées de la mise en page, changement local | CL-17, CL-18 | valeurs de la racine, changées seulement quand elles changent | §3.2 |
| EX-11 choix du pointeur et navigation sur le même placement ; pointeur immobile sans travail | GUI-F6, INV-4 | rectangle `LaidOut` partagé ; grille de choix tenue par la mise en page | §3.6, §3.15 |
| EX-12 interface du monde à coût nul au repos | GUI-F8, F60 | composition à chaque image, peinture si sale (DEC-358) | §3.12 |
| EX-13 focus, capture, navigation en données ; ordre déterministe ; plusieurs joueurs | — | focus par joueur ; liens déclarés ; score à l'entrée ; test par propriétés | §3.15 |
| EX-14 arbre, état et coûts lisibles par commande | GUI-F15 | `ui.tree.get`, `ui.element.get`, `ui.stats.get` | §9 |
| EX-15 tout écran testable sans fenêtre | — | dessinateur de référence (`paint::reference`) ; entrées simulées par `input.event.simulate` | §3.9 |
| EX-16 l'éditeur sur le même socle sans coût pour le jeu | — | `009-editeur` § 3.11 : composants passés en place ; les fonctions de bureau restent dans l'éditeur | §3.1, §3.5 |
| EX-17 touches dans l'ordre, jamais perdues après un menu | GUI-F16, F19 | une entrée après l'autre ; Échap rend le focus d'origine ; touche sans destinataire donnée au jeu par la carte, et comptée | §3.15 |
| EX-18 au plus une image entre l'arrivée et la lecture ; viser zéro | GUI-F17 | lecture au début de l'étape, juste après la lecture tardive de `t3dd_input` (`InputGlance`) ; latence publiée | §3.14 |
| EX-19 trois modes, quatre verrous, cinq captures ; focus par joueur | GUI-F18 | modes par racine de joueur ; verrou et capture par fenêtre (un seul curseur système) ; changement appliqué avant l'entrée suivante | §3.14 |
| EX-20 champ de texte complet, composition partout, champ au repos gratuit | GUI-F20 à F24 | `t3dd_controls::widgets::edit` étendu : annulation par opérations, rectangle de composition, rapport du collage | §3.17 |
| EX-21 presse-papiers du système, jamais fatal, type déclaré | GUI-F25 à F27 | `SystemClipboard` existant (`arboard`, `011-presentation`) ; « coller possible ? » lit le seul type | §3.17 |
| EX-22 listes de 100 000 lignes au coût des lignes visibles | GUI-F28 à F33 | `widgets::scroll::Rows` existant ; sélection en intervalles ; arbre aplati par branche ; lignes réutilisées | §3.17 |
| EX-23 styles nommés avec parent et états ; thème à chaud qui ne recalcule que ce qui en dépend | GUI-F34 à F38 | jetons ; un style ne change que le dessin ; le thème réécrit la palette, aucun élément relu | §3.7 |
| EX-24 sens du texte et miroir distincts ; miroir qui suit la langue | GUI-F39 à F41 | début et fin dans les règles ; miroir de la racine par la langue ; sens par élément, jamais global | §3.11 |
| EX-25 accessibilité sur trois systèmes, coût nul sans lecteur, sans reparcours | GUI-F42 à F47 | AccessKit, mises à jour par morceaux, réponses hors de l'image | §3.18 |
| EX-26 deux passages, trois règles de taille, bornes, alignements, marges, plié, caché | GUI-F48 | Taffy 0.17 fournit les règles ; « plié » et « caché » sont à nous (`038` § 6) | §3.6 |
| EX-27 calcul qui converge sans passes plafonnées | GUI-F48 | la répartition CSS gèle un élément par tour (W3C css-flexbox-1 § 9.7) ; test par propriétés | §3.6 |
| EX-28 aucune mise en page ne lit l'image d'avant | GUI-F49, F56 | la mesure reçoit l'espace disponible au moment de la répartition (`compute_layout_with_measure`) | §3.6 |
| EX-29 quatre découpes ; scissor pour l'aligné ; autre voie pour le tourné ; lots mesurés | GUI-F50 | scissor ; distance dans le nuanceur **sans dérivée** (US 10,628,995) | §3.9 |
| EX-30 primitives et coût par élément ; « grisé » ; « sans calage » | GUI-F54 | instances : boîte à quatre rayons, cadre, neuf cases, dégradé, lignes, pointillés, flou, vue 3D, ombre calculée | §3.9 |
| EX-31 composition HDR réglable, blanc de papier lu | — | passe dédiée après la mise à l'échelle ; blanc lu au démarrage | §3.12 bis |
| EX-32 animations à l'horloge, facilités, inscription au planificateur, durées en réglages | GUI-F57 | pistes évaluées par `t3dd_scene::curve_eval` ; ressort en forme fermée ; bail nommé | §3.8 |
| EX-33 deux curseurs, mode relatif, cumul et dates | GUI-F52, F55 | `t3dd_input` date chaque enregistrement (`038` § 2) ; verrou `Locked` de winit | §3.14 |
| EX-34 molette en valeur continue | GUI-F51 | DEC-291 ; `window.scroll.pixels_per_line` existe déjà (`011-presentation`) | §3.14 |
| EX-35 formation complète par règle testable | GUI-F53 | formation complète par défaut ; la méthode est un réglage global et par texte (`ui.text.shaping`) ; la valeur `fast` n'existe qu'après un banc et un test de parité par écriture | §3.10 |
| EX-36 formes de curseur au moins quinze | — | `CursorIcon` de `t3dd_platform` (quinze noms du web, `011-presentation` décision 022) ; la liste de winit en compte 36 (`038` § 6) | §3.14 |
| EX-37 grille réactive, gouttières justes | GUI-F56 | grille de Taffy et `gap` ; seuils de largeur par enfant | §3.6 |
| EX-38 limiteur qui dit qui le tient | GUI-F57 | bail nommé (`WakeLease`) rendu à sa chute ; `ui.leases.list` ; éteignable (`ui.leases.enabled`, `ui.leases.slow_world_draw`) | §3.8 |
| EX-39 verrou du curseur lié à l'activité de la fenêtre, sans tâche | GUI-F58 | levé sur l'événement « fenêtre sans focus » | §3.14 |
| EX-40 retour à la ligne selon la langue du texte ; justification aux deux bords | GUI-F59 | `icu_segmenter` avec la langue du contenu ; `Alignment::Justify` de Parley (DEC-292 (8)) | §3.10 |
| EX-41 panneau du monde à cadence bornée, vu seulement, pointeur à quatre sources | GUI-F60, F61 | trois modes ; dessiné seulement s'il est vu ; pointeur de visée à quatre sources | §3.12, §3.16 |
| EX-42 le pointeur dit ce qu'il survole ; double-clic généré | — | trois drapeaux ; délai lu du système | §3.16 |
| EX-43 taille du curseur lue du système | GUI-F62 | lue par densité ; aucun 16 × 16 | §3.14 |
| EX-44 tableau à colonnes complet | — | `t3dd_controls::widgets::table` étendu : tri secondaire, quatre largeurs, menu des colonnes, largeurs gardées | §3.17 |

### 2.2 Q-1 à Q-26

| Question | Réponse | Section |
|---|---|---|
| Q-1 composer à chaque image ou garder une image ? | garder : les instances restent sur la carte, par tuile ; une tuile propre se repose sans tirage ; le choix entre instances gardées et texture gardée se tranche par `prep-ui-couche` (T-UI-5) | §3.9 |
| Q-2 passes séparées, positions gardées ? | oui : mesure puis répartition (Taffy), `LaidOut` gardé, lu par le dessin, le pointeur et la navigation | §3.6 |
| Q-3 liaison sans sondage ; contrat des listes ? | abonnement par source (§3.4) ; une liste se lie à une source de lignes qui dit ses insertions et retraits par intervalles | §3.4, §3.17 |
| Q-4 granularité du changement ? | par aspect et par élément ; la taille remonte jusqu'au premier mur | §3.3 |
| Q-5 quelles primitives, et par instances ? | toutes par instances (EX-30) ; aucun sommet produit par le processeur | §3.9 |
| Q-6 distance signée ou pré-rastérisé ? | les deux voies de DEC-191 : atlas calé, courbes Slug ; pas de MSDF par défaut ; atlas par pages, éviction par page | §3.10 |
| Q-7 description des écrans | document de scène à identités stables ; constructeur Rust qui rend le même lot ; aucun script visuel | §3.2 |
| Q-8 lien avec les commandes | chaque élément a un chemin stable ; `ui.*` lit, active, change ; test de parité | §9 |
| Q-9 mode immédiat de débogage ? | pas dans ce design : module `ui_debug` des outils de débogage (`365`), éteint dans un jeu livré | §1 |
| Q-10 même dessin pour le monde ? | oui : mêmes instances, même nuanceur ; seule la cible change (texture ou couche) | §3.12 |
| Q-11 navigation à la manette ? | liens déclarés rares, puis score spatial calculé à l'entrée (DEC-358) | §3.15 |
| Q-12 que paralléliser ? | formation du texte, mesure des sous-arbres indépendants, écriture des instances par tuile ; le routage reste ordonné | §5 |
| Q-13 même socle éditeur et jeu sans coût croisé | les composants sont communs ; les fenêtres du système, menus natifs et bulles restent dans l'éditeur (`009-editeur`, DEC-275) | §3.1 |
| Q-14 qui reçoit la touche après la fermeture d'un menu ? | l'élément qui avait le focus avant l'ouverture, dans le même traitement ; sans élément, le jeu par la carte d'entrées | §3.15 |
| Q-15 où vivent les pièces de base ? | dans `t3dd_controls`, partagé (`009-editeur` § 3.2) | §3.1 |
| Q-16 même liste éditeur et jeu ? | oui : `Rows` et `Scroller` de `t3dd_controls`, lignes réutilisées | §3.17 |
| Q-17 molette continue | tranchée par DEC-291 : valeur continue | §3.14 |
| Q-18 ombre image ou calculée ? | calculée : une instance, forme fermée par fonction d'erreur (code CC0), ombre intérieure en plus ; aucun brevet relevé (`038` § 7, non vérifié par un juriste) | §3.9 |
| Q-19 formation complète par règle ou par détecteur ? | toujours complète, cache par texte ; aucun détecteur de plages | §3.10 |
| Q-20 dates de la souris dans l'éditeur aussi ? | oui : `t3dd_input` date déjà chaque enregistrement ; coût de plus nul (`038` § 7) | §3.14 |
| Q-21 durées des animations de base | 0,15 s, 0,05 s, 0,1 s, 0,25 s reprises comme défauts de réglages ; « réduire les mouvements » lu de la plateforme ; tout mouvement peut se couper (XAG 117) | §3.8 |
| Q-22 cadence des panneaux du monde | tranchée par DEC-292 (2), précisée par DEC-358 : composés à chaque image, repeints si sales | §3.12 |
| Q-23 justification aux deux bords | tranchée par DEC-292 (8) : offerte | §3.10 |
| Q-24 retour à la ligne selon la langue | tranchée par DEC-292 (8) : la langue du texte | §3.10 |
| Q-25 l'interface au repos arrête-t-elle le rendu ? | dans l'éditeur, oui (déjà le cas, `009-editeur` § 3.9) ; dans un jeu, non par défaut ; une pause du jeu avec interface au repos garde l'image du monde si `ui.pause.hold_world_image` le dit (`038` § 7) | §3.8 |
| Q-26 le limiteur arrête-t-il le monde de l'éditeur ? | tranchée par DEC-292 (3) : le monde continue, seul son dessin ralentit ; le bail dit qui le demande | §3.8 |

### 2.3 Les décisions, à la lettre

| Décision | Ce qu'elle dit | Où ce design la tient |
|---|---|---|
| DEC-191 | atlas calé pour le texte courant ; courbes exactes (Slug) pour les grandes tailles, les échelles fractionnaires, le monde 3D et la VR ; frontière fixée par `prep-ui-texte` | §3.10 ; réglage `ui.text.curves_from_px` (défaut « à mesurer », §9) |
| DEC-292 (1) | focus clavier visible, écrit une fois ; survol des lignes de liste | §3.15 : la marque de focus est un composant de `t3dd_controls`, jamais redessiné par un panneau |
| DEC-292 (2) | écrans du monde redessinés à chaque image | précisé par DEC-358 : composés à chaque image (§3.12) |
| DEC-292 (3) | le monde de l'éditeur continue pendant un geste | §3.8 : le bail ralentit le dessin du monde, jamais son pas |
| DEC-292 (4) à (7) | suppression, molette en perspective, signets, restauration | sans objet ici : éditeur (`009-editeur`) |
| DEC-292 (8) | justification aux deux bords ; retour selon la langue du texte | §3.10 |
| DEC-356 | portée complète ; une seule table de raccourcis dans `t3dd_input` ; réécriture qui réutilise l'éditeur et `t3dd_controls` | ce design entier ; §3.14 ; lot `interface-raccourcis-uniques` |
| DEC-358 | panneaux composés, repeints si sales ; liens et score, aucune carte (hors US 10,592,070) ; Parley et Skrifa montés au premier lot texte, banc avant et après ; encodeur Slug en Rust, `hb-gpu` oracle seulement ; trait `Speech`, voix des plateformes ; sous-titres actifs, 46 px au moins à 1080p, fond semi-opaque, nom du locuteur | §3.12 ; §3.15 ; lot `interface-texte-montee` ; §3.10 ; §3.19 ; §3.20 |

## Ce qui existe déjà et que ce design réutilise

Relevé dans `crates/` le 2026-12-18, sur la branche de ce dossier. Chaque nom neuf de ce design a été
cherché dans `crates/` (`grep -w`) : aucun n'existe sous une autre forme.

| Ce qui existe | Où | Ce que ce design en fait |
|---|---|---|
| Les composants (champ, nombre, liste, arbre, table, menu, onglets, bulle, défilement…) | `crates/t3dd_controls/src/widgets/` (`009-editeur` § 3.5) | les réutilise tous ; les étend par trois lots (`edit.rs`, `table.rs`, `scroll.rs`) ; ajoute deux composants qui n'existent sous aucune forme : la ligne de sous-titre (`caption.rs`) et la marque de focus (`focus_mark.rs`) |
| Le modèle de menu (`MenuEntry`, `MenuItem`, trait `Lines`) | `crates/t3dd_controls/src/widgets/menu.rs` | sert les menus d'un jeu ; aucun `MenuModel` neuf |
| La bulle (`Tip`, `Tooltip`) | `crates/t3dd_controls/src/widgets/tooltip.rs` | sert les bulles d'un jeu ; aucun `TipModel` neuf |
| Les mots d'une alerte (`DialogWords`) | `crates/t3dd_controls/src/widgets/dialog.rs` | portent les dialogues d'un jeu ; aucun `AlertModel` neuf |
| La marche de Tab entre les champs (`tab_way`) et le pointeur sur une partie de contrôle (`Pointer`) | `crates/t3dd_controls/src/widgets/tab_walk.rs`, `pointer.rs` | la marche de Tab est la règle de l'ordre de focus au clavier (§3.15) ; `Pointer` reste l'état de survol d'une partie |
| Les événements des composants (`Event`, `Key`, `Mods`, `Rect`) | `crates/t3dd_controls/src/widgets.rs` | l'événement routé de `t3dd_ui` se traduit dans ces types : aucun second type d'événement de composant |
| Les icônes (`Icon`, `IconCache`) | `crates/t3dd_controls/src/icons.rs` | **déplacées** dans `t3dd_ui_text` (lot `interface-texte-montee`), dessinées comme glyphes ; aucun `IconId` neuf |
| Le texte (Parley, HarfRust, Skrifa ; cache de lignes et de glyphes au quart de pixel ; ligne directe des chiffres) | `crates/t3dd_controls/src/text.rs`, `text/`, `font.rs` | **déplacé** dans `t3dd_ui_text` (lot `interface-texte-montee`), comme `009-editeur` § 3.11 le dit |
| Le dessin sur le processeur (boîtes arrondies, ombres, découpe) | `crates/t3dd_controls/src/widgets/paint.rs` | ses **primitives** sont déplacées dans `t3dd_ui::paint::reference` (lot `interface-dessin-reference`) : dessinateur des essais, des captures et de l'hôte sans carte ; les pièces de la charte, qui lisent `Look`, restent (§3.1) |
| La charte (`Look`, `theme.rs`, réglages `controls.look.*`) | `crates/t3dd_controls/src/` | ses valeurs deviennent les défauts des jetons (§3.7) ; aucun second thème |
| Le presse-papiers (`SystemClipboard`, `kept_units`) | `crates/t3dd_controls/src/widgets/clipboard.rs` | réutilisé tel quel (EX-21) |
| Les lignes virtuelles (`Rows`, `Scroller`, `revealed`) | `crates/t3dd_controls/src/widgets/scroll.rs` | réutilisées ; la sélection passe en intervalles (EX-22) |
| Les anneaux d'entrées datés, l'état des appareils, l'injection | `crates/t3dd_input/` (`ring.rs`, `board.rs`, `inject.rs`) | l'interface lit les mêmes enregistrements ; aucun anneau de plus |
| La carte d'entrées (`InputMap`, `MapRow`, situations, `input.row.*`) | design validé `011-presentation` § 3.10 (lot `entrees-L2`) | **la** table des raccourcis, pour le jeu, les menus et l'éditeur (DEC-356) |
| « Qui a la main » dans l'éditeur (`Hand`, `Pressed`) | `crates/t3dd_editor/src/hand.rs` | garde sa règle ; elle pose des situations de la carte au lieu de filtrer une table à part (lot `interface-raccourcis-uniques`) |
| La table `KEYS`, `Shortcuts`, `editor.shortcut.set` | `crates/t3dd_editor/src/command.rs` | ses lignes passent dans la carte d'entrées ; la table part (même lot) |
| Les clés de texte (`ValueKind::TextKey`, `#[reflect(text_key)]`, `is_text_key`) | `crates/t3dd_reflect/` | type des textes d'un écran ; aucune clé neuve |
| Les courbes à clés | `t3dd_scene::curve_eval` (lot `animation-evaluateur-de-courbes` de `019`, DEC-349) | pistes d'animation d'interface ; aucun `CurveId` |
| Le format des traductions `T3TX` | `018` § 3.48 | lu par `t3dd_ui_text` ; ce design n'écrit pas de format |
| La forme du curseur (`CursorIcon`, `window.set`) | `t3dd_platform`, `011-presentation` décision 022 | demandée par nom ; aucune liste à nous |
| Le pas de défilement (`window.scroll.pixels_per_line`) | `011-presentation`, réglage déclaré | lu ; aucun réglage de plus |
| Les réglages du joueur (`writer = player`) et leur liste blanche | `163-reglages` ; DEC-343 | tous les réglages de confort et d'accessibilité de ce design sont `writer = player` ; les autres ne le sont pas |
| La poignée d'asset (`AssetHandle`) | `t3dd_ecs` (DEC-342) | polices et images d'un écran |
| L'étape « interface » de l'image | `002-boucle-d-image` § 3.17 point 2, `frame.ui.budget_permille` | l'interface y tourne ; aucun budget de plus |

**Noms demandés par la consigne et absents du code.** `TipModel`, `MenuModel`, `AlertModel` et `IconId`
n'existent dans aucune crate à cette date ; ils n'existent que dans l'ancien brouillon. Ce design n'en
crée aucun : il prend `Tip`, `MenuEntry`, `DialogWords` et `Icon`, qui existent. Si un lot de l'éditeur
(`009-editeur`, pas 8b) les fait naître dans `t3dd_controls`, ce design les emploie sans changement de
promesse.

## Qui possède quoi

| Chose | Propriétaire | Les autres |
|---|---|---|
| composants (écriture unique), charte, presse-papiers, lignes virtuelles | `t3dd_controls` (`009-editeur`) | `t3dd_ui` leur donne mise en page, focus, dessin ; jamais l'inverse |
| monde d'interface, racines, aspects, liaisons, focus, navigation, mise en page, jetons, animations, baux, sous-titres (file) | `t3dd_ui` (ce design) | — |
| formation, polices, glyphes, atlas, encodeur des courbes, lecteur des messages, coupure des lignes | `t3dd_ui_text` (ce design) | `t3dd_controls` le lit |
| instances, tuiles, nuanceurs d'interface, composition, panneaux du monde (cible) | `t3dd_ui_draw` (ce design) | — |
| arbre accessible, adaptateurs, voix `Speech`, contrôles XAG | `t3dd_ui_access` (ce design) | — |
| appels natifs de la voix (Apple, Android, Xbox) | `t3dd_speech_bridge` (crate-frontière demandée, §10) | `t3dd_ui_access` seul l'appelle |
| table des raccourcis, situations, remappage | `t3dd_input` (`011-presentation`) | l'interface et l'éditeur posent des situations |
| fenêtres, menus du système, bulles et alertes du système, curseur, IME | `t3dd_platform` (`011-presentation`) ; l'éditeur (`009-editeur`) pour ce qu'il ouvre | l'interface demande, ne crée rien |
| courbes à clés | `t3dd_scene` (DEC-349) | l'interface évalue ses pistes par elles |
| fichiers de traduction, cuisson des polices | `018` | l'interface lit |
| lecture des sons, réplique d'un personnage | `020-audio` | l'interface reçoit l'événement de réplique |
| passe finale, tonalité, blanc de papier | `024-ombres-ciel-et-image` (`t3dd_final_image`) | l'interface s'y compose après la mise à l'échelle |
| panneau « Interface » et page « Touches » de l'éditeur | `t3dd_editor` (`009-editeur`) | appelle les commandes de ce design |

## 3. Architecture

### 3.1 Les crates, et le sens des dépendances

| Crate | Couche | Module (DEC-101) | Contenu | Dépend de |
|---|:---:|---|---|---|
| `t3dd_ui` | 4 | `ui` | monde d'interface, racines, éléments, aspects sales, liaisons, mise en page (Taffy derrière nos types), jetons de style, animations et baux, routage des entrées, focus, navigation, file des sous-titres, logique des panneaux du monde, commandes `ui.*`, réglages `ui.*` ; **`paint::reference`**, les primitives du dessin sur le processeur déplacées depuis `t3dd_controls` ; le contrat `UiControl` en types neutres (§3.5) | `t3dd_ecs`, `t3dd_scene`, `t3dd_command`, `t3dd_settings`, `t3dd_reflect`, `t3dd_tasks`, `t3dd_frame`, `t3dd_input`, `t3dd_math`, `t3dd_ui_text`, `taffy` ; **aucune** crate de composants |
| `t3dd_ui_text` | 4 | `ui_text` | la base du dessin sur le processeur et du texte, **déplacée** de `t3dd_controls` : l'image du processeur (`canvas`), les nombres nommés de la géométrie (`numbers`), les icônes tracées (`icons`, dessinées comme glyphes, T-UI-5), le texte (`text`, `text/`), la police à points (`font`), les réglages du texte (`TextValues`, domaine `controls.text` gardé tel quel : les fichiers de réglages des personnes restent valides) ; l'encodeur des courbes de glyphes (Slug, en Rust) ; les pages d'atlas ; la coupure des lignes par langue ; le lecteur de la forme des messages (`T3TX`) | `parley`, `skrifa`, `icu_segmenter`, `ab_glyph_rasterizer`, `t3dd_base`, `t3dd_settings`, `t3dd_reflect`, `t3dd_math` ; aucune crate d'interface |
| `t3dd_ui_draw` | 4 | `ui` | instances sur la carte, tuiles, nuanceurs d'interface, passe de composition, cibles des panneaux du monde, couche du compositeur VR | `t3dd_ui`, `t3dd_ui_text`, `t3dd_gpu`, `t3dd_render_graph`, `t3dd_shader` |
| `t3dd_ui_access` | 4 | `ui_access` | arbre accessible (AccessKit), adaptateurs, actions d'assistance changées en commandes, voix `Speech`, contrôles XAG, commandes et réglages `ui_access.*` | `t3dd_ui`, `accesskit` et ses adaptateurs, `t3dd_audio` (flux de narration), `t3dd_speech_bridge` (Apple, Android, Xbox) |
| `t3dd_speech_bridge` | 0 | — (crate-frontière) | les appels natifs de la voix d'Apple, d'Android et de Xbox (§10, partie 042) | `objc2-avf-audio`, `dispatch2`, `jni` ; aucune crate du moteur |
| `t3dd_controls` | 4 | `controls` | **inchangé dans son rôle** (`009-editeur` § 3.2) : les composants, la charte (`Look`, `theme`), les intentions (`Intent` et les enums par famille), les événements (`Event`, `Key`, `Mods`), son `Rect`, la traduction vers le contrat neutre (`widgets/ui_bridge.rs`, neuf) | + `t3dd_ui`, `t3dd_ui_text` |

**Aucun cycle.** Le sens est unique : `t3dd_ui_text` ← `t3dd_ui` ← `t3dd_ui_draw`, `t3dd_ui_access` ←
`t3dd_controls` ← `t3dd_editor`. `t3dd_ui` ne lit **aucun** type de `t3dd_controls` : ni `Event`, ni
`Intent`, ni `Look`, ni son `Rect`. Ce qu'il en emploie prend l'une des formes suivantes :

| Ce que `t3dd_ui` emploie | Forme | Où vit l'écriture unique |
|---|---|---|
| l'image du processeur, les nombres nommés, les icônes (`Icon`, `IconCache`), le texte, `TextValues` | déplacés **sous** `t3dd_ui` | `t3dd_ui_text` |
| l'entrée routée | l'enregistrement de `t3dd_input` (`InputRecord`), plus le point dans la racine (`RoutedInput`, une référence et un point, §4) | `t3dd_input` ; la traduction en `Event` est écrite une fois dans `t3dd_controls::widgets::ui_bridge` |
| l'intention rendue | `IntentOut` : une case d'action de l'élément et une valeur neutre (§3.5) | `t3dd_ui` ; chaque enum d'intention de `t3dd_controls` se traduit dans son propre fichier |
| le rectangle | `t3dd_math::Rect`, écrit une fois pour toutes les crates | `t3dd_math` ; le `Rect` de `t3dd_controls` y passe au pas 5 de `009-editeur` (§ 3.2) |
| la charte | des jetons et une palette (§3.7) ; `t3dd_controls` inscrit sa charte comme jeu de styles par défaut | `t3dd_controls` (valeurs) ; `t3dd_ui` (mécanisme) |

`t3dd_ui` ne nomme aucun type de la carte graphique : il écrit des **enregistrements d'instance** dans
des réserves à lui ; `t3dd_ui_draw` les porte sur la carte et s'inscrit au module `ui` par un trait
objet (`UiDrawer`, §4). Sans carte (essais, captures, hôte sans fenêtre), `paint::reference` dessine les
mêmes enregistrements sur le processeur (EX-15). `dev.crate_graph.check` vérifie l'absence de cycle à
chaque lot.

**Les fichiers déplacés**, table complète (un déplacement, jamais une copie ; DEC-265, `009-editeur`
§ 3.11) :

| Aujourd'hui | Demain | Ce qui reste à l'ancienne place | Lot |
|---|---|---|---|
| `crates/t3dd_controls/src/canvas.rs` | `crates/t3dd_ui_text/src/canvas.rs` | rien | `interface-texte-montee` |
| `crates/t3dd_controls/src/numbers.rs` | `crates/t3dd_ui_text/src/numbers.rs` | rien | `interface-texte-montee` |
| `crates/t3dd_controls/src/icons.rs`, `src/icons/**` | `crates/t3dd_ui_text/src/icons.rs`, `src/icons/**` ; le traceur privé `struct Painter` renommé `IconTracer`, pour libérer le nom `Painter` du contrat (`009-editeur` § 3.11) | rien | `interface-texte-montee` |
| `crates/t3dd_controls/src/text.rs`, `src/text/**` | `crates/t3dd_ui_text/src/text.rs`, `src/text/**` | rien | `interface-texte-montee` |
| `crates/t3dd_controls/src/font.rs` | `crates/t3dd_ui_text/src/font.rs` | rien | `interface-texte-montee` |
| `TextValues` et son `impl` (`crates/t3dd_controls/src/settings.rs`) | `crates/t3dd_ui_text/src/settings.rs` | `LookValues` reste ; la ligne `TextValues::DECL` de `SETTING_SETS` part dans la liste de `t3dd_ui_text` | `interface-texte-montee` |
| les essais du texte et des icônes (`text/tests.rs`, essais d'`icons.rs`) | avec leur module ; l'aide d'essai `filled_canvas` de `test_kit.rs` les suit dans `crates/t3dd_ui_text/src/test_kit.rs` | `test_kit.rs` garde les aides des composants et lit la neuve | `interface-texte-montee` |
| les primitives de `crates/t3dd_controls/src/widgets/paint.rs` : `rounded`, `dashed`, `disc`, `segment`, `Shadow`, `clip`, et leurs essais | `crates/t3dd_ui/src/paint/reference.rs`, sur `t3dd_math::Rect` | `widgets/paint.rs` garde les pièces de la charte qui lisent `Look` (`field_frame`, `surface_frame`, `bubble_frame`, `floating`, `chosen`, `chosen_line`, `grey`) : elles appellent les primitives déplacées | `interface-dessin-reference` |
| `crates/t3dd_editor/src/command.rs` : `KEYS`, `Shortcuts`, `editor.shortcut.set` | lignes de la carte d'entrées du projet de l'éditeur ; `input.row.*` | rien | `interface-raccourcis-uniques` |

Précision à `009-editeur` § 3.11 : « `paint` déplacé dans `t3dd_ui::paint::reference` » se lit « ses
primitives » ; les pièces de la charte, qui lisent `Look`, restent dans `t3dd_controls`, sinon `t3dd_ui`
lirait la charte et le cycle reviendrait.

### 3.2 Le modèle : monde d'interface, racines, éléments, écrans

**Un monde d'interface par hôte**, à part du monde simulé (`002-boucle-d-image` § 3.17 point 2 : « un monde à
part, hors de la photo ») : ni prédit, ni répliqué, ni rembobiné. La dérivation refuse `predicted` sur
un type du module `ui`. Un seul monde pour toutes les fenêtres d'un hôte : un focus qui passe d'une
fenêtre à l'autre ne traverse aucune frontière.

**Une racine** (`UiRoot`) est un arbre avec sa sortie. Ses genres :

| Genre (`RootKind`) | Ce qu'il est | Sortie |
|---|---|---|
| `Window` | une fenêtre du système | la surface de la fenêtre, après la mise à l'échelle |
| `PlayerView` | la part d'écran d'un joueur local en écran partagé | la même surface, rectangle du joueur |
| `Overlay { owner }` | ce qui s'ouvre par-dessus un jeu (menu, liste, bulle, dialogue) ; tient la langue, le thème et le joueur de sa racine propriétaire | la couche de sa racine propriétaire ; dans l'éditeur, ce que `009-editeur` § 3.3 ouvre dans le système (DEC-275) |
| `WorldPanel` | un panneau posé dans le monde 3D (§3.12) | une texture, des courbes directes ou une couche du compositeur |
| `Offscreen` | une capture, un essai | une image du dessinateur de référence |

Une racine porte ses **entrées de mise en page** : taille en pixels, échelle, zone sûre, sens de la
mise en page, langue, thème, joueur. Chacune est une valeur de la racine ; la changer salit seulement ce
qui en dépend (EX-10). `ui.root.set` pose une valeur par-dessus celle de la plateforme, pour simuler une
zone sûre ou une échelle sans changer d'écran.

**L'échelle d'une racine** se calcule **seulement quand une entrée change** (contre CL-18). Elle est le
produit de trois facteurs :

1. la densité de l'écran de la fenêtre (`011-presentation` § 3.8) ;
2. le facteur de taille, selon `ui.scale.rule` : `density` (aucun ; l'éditeur), `shorter_side` (petit côté
   de la racine divisé par celui de `ui.scale.reference_w` × `ui.scale.reference_h`), `width`, `height`,
   `fit`, `fill`, ou `steps` (paliers en données) ; borné par `ui.scale.min` et `ui.scale.max` ;
3. l'échelle de texte de la personne (`ui_access.text_scale_permille`), sur les tailles de texte seules.

Défaut d'une racine de jeu : `shorter_side` sur 1 920 × 1 080, la référence à laquelle XAG 101 donne ses
tailles minimales (`038` § 3.8). Quand `ui.scale.snap_steps` > 0, l'échelle se cale au plus proche
multiple de 1/`snap_steps` : les traits d'un pixel et le texte de l'atlas restent sur la grille (C-11).

**Un élément** est une entité du monde d'interface, reliée à son parent par le **lien ordonné** de
l'ECS (l'ordre des frères est celui du lien ; l'index inverse donne les enfants sans parcours). Ses
données sont des composants de l'ECS, en colonnes :

| Composant de l'ECS | Ce qu'il porte | Aspect qu'il salit |
|---|---|---|
| `ElementKey` | identité stable dans son écran ; donne le chemin `<écran>/<id>/…` des commandes `ui.*` | — |
| `ControlOf` | le genre de composant de `t3dd_controls` et son état | selon le composant |
| `LayoutRules` | les règles de place (§3.6), en types à nous | mise en page |
| `StyleRefs` | les jetons et les états (§3.7) | style |
| `TextBlock` | une clé de texte (`ValueKind::TextKey`) ou un texte de données ; style ; coupure ; langue du contenu | texte |
| `LaidOut` | le rectangle calculé dans l'espace de la racine, la découpe héritée | (écrit par la mise en page) |
| `PaintRange` | la plage de ses instances, sa tuile, sa couche | (écrit par la peinture) |
| `Interaction` | prend le pointeur, prend le focus, portée de focus, liens de navigation déclarés, forme du curseur | choix |
| `Semantics` | rôle, nom (clé), état, valeur, rang, actions offertes (T-UI-7) | sens |
| `Availability` | `Live`, `Refused { reason }` (grisé ; la bulle dit pourquoi), `Inert` | style, sens |

**Un écran est un document de scène** (`006-scenes-et-sauvegarde`) : arbre d'éléments à identités stables, textes par
clés (une chaîne littérale est refusée à l'ouverture : `ui.screen.literal_text`), règles et jetons par
valeurs. Ouvrir un écran, c'est **projeter** son modèle compilé en **un** lot de création de l'ECS :
aucune copie d'objets, aucune recherche de champ par nom (contre GUI-F11 ; EX-8). Le fermer, c'est une
destruction de sa racine, propagée au même point d'application. Le modèle compilé se garde par
empreinte du document. Un constructeur en Rust (`UiBuilder`) rend le même lot : un écran écrit en code et
un écran écrit dans l'éditeur ne diffèrent pas.

### 3.3 Les aspects sales : rien n'est recalculé

Un **aspect** est un composant de l'ECS : style, mise en page, texte, dessin, sens, choix. Écrire une
propriété marque la ligne de son aspect ; chaque sous-étape (§5) ne lit **que** les lignes marquées
depuis sa dernière version (`World::changed_rows`).

| Ce qui change | Ce qui est sali | Jusqu'où |
|---|---|---|
| une couleur, un survol, un appui, une opacité | le dessin de l'élément | lui seul ; jamais sa mise en page (règle des styles, §3.7 ; contre CL-2) |
| un texte, une clé, la langue | le texte de l'élément | sa formation ; sa mise en page seulement si la taille formée change |
| une règle de place, une taille de contenu | la mise en page | les ancêtres jusqu'au premier **mur** (§3.6), et les frères du même conteneur |
| un rectangle placé | dessin, choix et sens de l'élément et de ses descendants déplacés | leurs plages d'instances, la grille de choix, l'arbre accessible s'il existe |
| le thème | la palette (§3.7) | une écriture de la palette ; aucun élément relu |
| la densité, l'échelle du texte | la mise en page des racines | étalée sur plusieurs images si elle dépasse le budget |

**Un aspect sali trop tard attend.** Une sous-étape ne reprend jamais ce qui se salit après elle dans
la même image : elle demande une image et le compte (`ui.stats.late_dirty`). L'étape ne boucle jamais
jusqu'à stabilité (contre INV-5 de la spec).

Il n'y a **aucun autre mécanisme** : ni mode global, ni boîte locale, ni volatilité, ni second chemin de
texte « simple » (contre GUI-F14). Un composant animé n'est pas volatil : ses pistes salissent son
dessin à chaque image où elles jouent, et rien d'autre (§3.8).

### 3.4 La liaison avec l'état du jeu, sans sondage

Une **veille** (`UiWatch`) relie une source à une propriété d'un élément. Elle compare la valeur lue à
sa dernière copie et ne salit l'élément que si elle diffère. **Jamais** une propriété n'est lue à chaque
image pour savoir si elle a changé (contre GUI-F5, CL-5, CL-6).

| Source | Comment le changement arrive | Coût sans changement |
|---|---|---|
| un champ d'un composant d'une entité du monde **publié** (copie en lecture seule de `002-boucle-d-image` § 3.9 ; l'état prédit est marqué comme tel, DEC-136) | `changed_rows(type, version)` sur la copie publiée ; seules les lignes veillées sont lues (index par type) | zéro lecture |
| un réglage | l'événement `setting.changed`, émis si la valeur effective change | zéro lecture |
| un document (scène, écran) | les événements d'édition du document | zéro lecture |
| le résultat d'une requête de commande (une liste, un état de module) | l'abonnement à un sujet d'événements, puis la requête rejouée **à l'événement seulement** | zéro lecture |
| l'horloge (un compte à rebours) | une demande d'image datée (`request_at` de `002-boucle-d-image`) | aucune image avant l'heure |

**Une liste liée** reçoit une source de lignes qui dit ses changements en intervalles (inséré, retiré,
changé) ; la liste ne relit que les lignes visibles touchées (Q-3, EX-22).

**La forme dans le code de jeu.** Le jeu déclare une veille en Rust, typée par le champ :
`watch(element, Prop::Value, Source::component_field::<Health>(entity, "current"))`. Le nom du champ
est vérifié par la réflexion à l'ouverture de l'écran, jamais à l'exécution (D5). L'interface **n'écrit
jamais** le monde simulé : un bouton joue une commande (`play = input` pour une action de jeu), datée,
estampillée, rejouée comme toute entrée (DEC-132, DEC-136). Un mod WebAssembly déclare ses veilles par la
même voie (DEC-352, DEC-353 : aucun état propre au mod).

### 3.5 Le contrat d'un composant : le passage en place

Les composants de `t3dd_controls` passent d'un contrat à l'autre **en place**, famille par famille
(`009-editeur` § 3.11). Ce design en fixe la cible :

| Aujourd'hui (`t3dd_controls`) | Après le passage | Ce qui reste tel quel |
|---|---|---|
| `draw(canvas, rect)` écrit des pixels | `paint(&mut Painter)` écrit des enregistrements d'instance | les formules, dont les primitives déplacées dans `paint::reference` |
| le rectangle donné à la main | `measure(&MeasureAsk) -> Size` et des `LayoutRules` | les tailles de la charte, devenues défauts des jetons |
| `event(event, rect, …)` rend **toujours** une intention : `Intent` (`widgets.rs`, avec `Intent::None` pour « rien à faire ») ou l'enum de sa famille (`TableIntent`, `TreeIntent`, `RowIntent`, `TabIntent`, `NavIntent`, `ColorIntent`, `VectorIntent`, `AssetIntent`, `TileIntent`, `ShelfIntent`, `ModelIntent`, `ToolIntent`, `FormIntent`, `CaptureIntent`, `BarIntent`, `LogIntent`, `SplitIntent`, `NameIntent`) | inchangé : la même fonction, sur l'`Event` que le pont traduit de l'entrée routée | les comportements, les enums et **leurs essais** |
| `Look::chart` | les jetons résolus (§3.7) | les valeurs |
| rien | `semantics(&mut SemanticsOut)` : rôle, nom, état, valeur, rang | — |

**Comment le contrat neutre couvre les intentions.** `t3dd_ui` déclare le trait objet `UiControl` (§4)
en types neutres : il reçoit un `RoutedInput` et rend un `IntentOut`, jamais `Option`. `IntentOut` dit
une **case d'action** de l'élément (`ActionSlot`) et une valeur neutre (`ActionValue` : rien, nombre,
indice, paire d'indices, booléen, texte lu dans l'état du composant). « Rien à faire » est
`IntentOut::NONE`, image de `Intent::None`. Le pont de `t3dd_controls` (`widgets/ui_bridge.rs`) réalise
`UiControl` pour chaque composant : il traduit `RoutedInput` en `Event` (une écriture), appelle la
fonction `event` existante, puis traduit l'intention rendue. Chaque enum garde **une seule** traduction,
écrite dans son propre fichier (`impl From<TableIntent> for IntentOut` dans `table.rs`, etc.). Le
document de l'écran lie chaque case d'action à une commande (`on_pressed = "game.jump"`) ; `t3dd_ui`
joue cette commande. Aucun enum d'intention n'est copié dans `t3dd_ui`.

**Le collage réduit** étend les enums existants, sans type neuf : `Edited` (`edit.rs`) gagne
`Trimmed(usize)` (le nombre de retours remplacés), et `Intent` gagne `PasteTrimmed(usize)`, que le champ
rend à la place d'`Intent::Edited` dans ce seul cas (§3.17).

**Un composant muet ne se construit pas.** Un genre de composant qui ne remplit pas `semantics` est
refusé à l'inscription (`ui_access.mute_control`), sauf s'il se déclare décoratif (`role = none`) avec
sa raison (contre GUI-F44). L'enveloppe de l'ancien contrat vit dans `t3dd_controls`
(`widgets/pixel_contract.rs`) : elle prête un rectangle et une image à un composant pas encore passé,
et part avec le dernier. `t3dd_ui` ne connaît pas l'ancien contrat.

### 3.6 La mise en page

**Taffy 0.17 derrière nos types** (T-UI-2 ; `038` § 3.4). `LayoutRules` dit, en types à nous : pile
(rangée, colonne), grille, superposition, ancres ; les trois règles de taille de la spec (automatique,
part de l'espace restant, part à partir du contenu avec poids de croissance et de rétrécissement) ;
minimum, maximum ; quatre alignements par axe ; quatre marges ; débordement ; défilement. `t3dd_ui` les
traduit en styles de Taffy ; aucun type de Taffy ne sort de la crate (D14).

**Deux états à nous.** `Collapsed` : aucune place, aucun dessin, retiré de l'arbre de Taffy. `Hidden` :
place gardée, aucun dessin, aucun choix, aucun sens. Deux réglages de choix en plus : `pass_through`
(l'élément et ses enfants laissent passer le pointeur) et `pass_through_self` (l'élément seul).

**Convergence sans plafond** (EX-27). La répartition d'une pile CSS gèle au moins un élément par tour et
s'arrête quand tous le sont (W3C css-flexbox-1 § 9.7) : elle se termine en au plus *n* tours. Test par
propriétés `stack_split_fits_or_overflows` : sur 10 000 piles tirées au hasard, la somme tient dans
l'espace ou déborde sans erreur.

**Aucune lecture de l'image d'avant** (EX-28, contre GUI-F49, GUI-F56). La mesure reçoit l'espace
disponible au moment de la répartition (`compute_layout_with_measure`) ; le texte s'y mesure par
`t3dd_ui_text` dans la largeur reçue.

**Les murs.** Un conteneur à taille fixée par ses règles (ou par sa racine) est un **mur** : un
changement de taille dans ses descendants ne remonte pas au-delà. Un panneau, une ligne de liste, une
racine sont des murs par défaut. Taffy reçoit `mark_dirty` sur l'élément sali et calcule depuis le mur
le plus proche.

**La grille réactive** (EX-37). Grille de Taffy, gouttières par `gap` (entre les colonnes, jamais
doublées). Chaque enfant porte des seuils de largeur → (étendue, décalage) ; l'étendue 0 replie
l'enfant. Le seuil se lit à la répartition, jamais sur l'image d'avant.

**La découpe** (EX-29) : `Inherit`, `Bounds` (aux bords, en intersection), `Barrier` (aucun enfant ne la
perce), `OnDemand` (seulement si le contenu déborde). Un rectangle aligné se découpe par scissor arrondi
au pixel ; un rectangle arrondi ou tourné par la distance dans le nuanceur, **sans dérivée** (§3.9).

**Arrondi au pixel.** `enable_rounding` de Taffy est actif ; un élément qui demande « sans calage »
(EX-30) garde sa position fractionnaire dans son instance.

### 3.7 Les styles et les jetons

**Un jeu de styles** est une table nommée de valeurs (couleurs, formes, textes, marges) avec un **parent**
(EX-23, contre GUI-F36). Un style d'élément peut dériver d'un autre avec des surcharges champ par
champ : aucune copie entière. Les noms se résolvent **au chargement** ; un nom absent est une erreur
nommée (`ui.style.unknown_token`) au chargement, jamais à l'exécution (contre GUI-F37).

**Quatre sortes de couleur** : fixe, héritée de l'avant-plan du parent, case de la palette du thème,
atténuée. **Les états** : repos, survolé, pressé, refusé, choisi, focus visible. Le focus visible ne
paraît que si le focus vient du clavier ou de la manette (DEC-292 (1), XAG 113).

**Règle imposée** : un état ne change jamais une règle de place. Un style qui le tente est refusé au
chargement (`ui.style.state_changes_layout`). Un survol ne remesure donc rien (contre CL-2).

**Le thème** est une palette : un tableau de cases de couleur dans un tampon de la carte. Les instances
nomment une case, pas une couleur. Changer de thème réécrit la palette et salit les tuiles qui l'emploient
: **aucun élément n'est relu ni remesuré** (contre GUI-F34). Un style changé prévient seulement les
éléments qui le nomment (index inverse style → éléments ; contre GUI-F35).

**Les défauts** sont la charte de `t3dd_controls` (`Look`, réglages `controls.look.*`) : un seul jeu de
base, pas trois qui se recouvrent (contre GUI-F38). Un jeu fournit ses jeux de styles comme assets.

### 3.8 Les animations, les baux, le repos

**Les pistes** (EX-32). Une animation d'interface est une piste de courbe à clés sur une **propriété de
dessin** : translation, échelle, rotation, opacité, couleur. Elle ne touche jamais la mise en page
(une animation de mise en page coûte le plus cher, `038` § 6). Les courbes sont celles de
`t3dd_scene::curve_eval` (DEC-349 : genres `step`, `linear`, `hermite`, `bezier`) ; aucun évaluateur à
nous. Les facilités CSS `cubic-bezier` sont des courbes `bezier` à deux clés. Un **ressort amorti
critique** se calcule en forme fermée (`038` § 6, inférence ; essai contre une intégration fine).

**Le temps** est celui de l'horloge réelle de l'image, jamais un compte d'images. Une piste qui joue
salit le dessin de son élément à chaque image, et seulement lui ; elle demande l'image suivante tant
qu'elle joue.

**Les durées de base** (Q-21) sont des réglages : `ui.motion.drawer_s` = 0,15, `ui.motion.tab_drag_s` =
0,05 et 0,1, `ui.motion.frame_s` = 0,25 (valeurs lues dans la spec, § 18.3, reprises comme départs).
`ui_access.reduce_motion` (lu de la plateforme, `writer = player`) remplace chaque mouvement par un fondu
court ou par rien (XAG 117).

**Le bail** (EX-38, contre GUI-F57). Tout ce qui veut des images (une piste, un défilement inertiel, un
geste, une vue en temps réel) prend un `WakeLease` nommé ; le bail rend sa demande à sa chute (RAII).
`ui.leases.enabled` l'éteint (l'interface redessine alors à chaque image, pour un essai ou une mesure) ;
`ui.leases.slow_world_draw` éteint le ralentissement du dessin du monde pendant un geste.
`ui.leases.list` dit qui le tient et depuis quand. **Au repos**, aucun bail : aucune image n'est
demandée par l'interface. Dans l'éditeur, un bail de geste ralentit le dessin du monde, jamais son pas
(DEC-292 (3), Q-26).

**Le repos d'un jeu** (Q-25). Le jeu n'arrête pas son rendu par défaut. En pause, interface au repos et
`ui.pause.hold_world_image` vrai, la vue du monde garde son image et ne la redessine pas ; la boucle dort
(`002-boucle-d-image` § 3.10).

### 3.8 bis Module au choix ou socle (DEC-101)

`ui` (crates `t3dd_ui`, `t3dd_ui_draw`) et `ui_text` sont des **modules au choix**, actifs par défaut dans
un jeu neuf : presque tout jeu a un menu. `ui_access` est actif par défaut (`001-socle-du-moteur-et-reglages` § 3.2 le réserve
« pris par défaut »). Sans `ui`, l'étape « interface » n'a pas de nœud (`002-boucle-d-image` § 3.17 point 2) ; une
scène qui nomme un composant d'interface le voit refusé par le chargeur de scène comme tout composant
inconnu. **Pris mais éteint pendant le jeu** (aucune racine ouverte) : aucune sous-étape ne tourne,
aucune réserve n'est faite, aucun tirage. Les panneaux du monde, les sous-titres et la voix sont des
parties de ces modules à réglage propre ; éteints, ils ne coûtent rien (test
`switched_off_parts_cost_nothing`).

### 3.8 ter Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé : le nombre de workers, la taille des pages, la taille maximale d'une texture et la
cadence de l'écran se lisent au démarrage.

| Machine | Ce que la règle donne |
|---|---|
| un cœur, peu de mémoire | les sous-étapes tournent sur le seul worker ; le budget reste une fraction de l'image ; la formation déborde en tâches de fond et l'image part avec l'interface d'avant ; pages d'atlas à la taille lue |
| beaucoup de cœurs | mise en page par mur en parallèle, écriture des instances par tuile en parallèle, formation en lots |
| plusieurs cartes | l'interface est composée sur la carte qui présente la fenêtre ; aucune copie entre cartes |
| écran à haute cadence | les pistes suivent la période de l'écran ; au repos, rien |
| VR | deux vues partagent les textures des panneaux ; la couche du compositeur quand le casque l'offre (§3.12) |

## 5. Modèle d'exécution

L'interface tourne dans l'**étape « interface »** de l'image (`002-boucle-d-image` § 3.17 point 2), après la prise
des emplacements publiés et avant la préparation du rendu. Son budget est `frame.ui.budget_permille`.
Ses sous-étapes, dans l'ordre :

| # | Sous-étape | Sur quel fil | Lit | Écrit |
|---|---|---|---|---|
| a | lire les entrées (lecture tardive `InputGlance` de `t3dd_input`) et les router **une après l'autre**, chaque réponse appliquée avant la suivante (DEC-279) | un worker, en ordre | anneaux, `LaidOut`, focus | intentions, commandes, focus, situations de la carte |
| b | appliquer les veilles | workers, par type veillé | `changed_rows` des sources | propriétés des éléments (si différentes) |
| c | évaluer les pistes en cours | workers | pistes, horloge | dessin des éléments animés |
| d | résoudre les styles sales | workers | jetons | style, dessin |
| e | prendre les formations finies ; lancer les neuves | tâches de fond (bande `Deferred`) | textes sales | glyphes formés, tailles |
| f | mettre en page les murs sales | un worker par mur sale | `LayoutRules` | `LaidOut`, grille de choix |
| g | peindre : chaque élément au dessin sali écrit ses instances | un worker par tuile sale | `LaidOut`, styles, glyphes | instances, tuiles sales |
| h | mettre à jour l'arbre accessible, **si un client écoute** | un worker | aspect « sens » sali | une mise à jour AccessKit par morceaux |
| i | remettre au dessin les plages des tuiles sales | passe du graphe de rendu | tuiles sales | tampons de la carte |

**Au-delà du budget**, (e) et (f) continuent en tâches ; l'image part avec l'interface d'avant ;
`frame.ui_over_budget` le compte. **Rien n'attend** : ni la simulation, ni le rendu, ni le système.

**Les requêtes d'un lecteur d'écran** arrivent sur les fils du système. AccessKit garde l'arbre dans son
adaptateur et y répond seul (`038` § 3.7) : le fil du système n'attend jamais le passage de l'étape
(contre GUI-F43). Une **action** d'assistance (activer, donner le focus, changer une valeur) devient une
commande `ui.*` mise en file, jouée en (a) de l'image suivante.

**Le dessin** (i) est une passe du graphe de rendu ; elle ne copie que les plages des tuiles sales,
puis compose toutes les tuiles visibles (§3.9).

## 6. Mémoire

| Donnée | Disposition | Durée de vie | Par image |
|---|---|---|---|
| éléments | colonnes de l'ECS (SoA), par archétype | celle de l'écran | aucune allocation ; ouvrir un écran = un lot de création réutilisé |
| instances | une réserve par racine, découpée en plages par tuile ; enregistrement de taille fixe, cible ≤ 64 octets (une ligne de cache), fixée au lot `interface-dessin-carte` | celle de la racine ; une plage grandit par paliers hors du chemin chaud | zéro allocation ; une plage pleine se déplace dans la réserve au point de service suivant |
| tuiles | un mot de bits sales par tuile ; grille fixe de l'écran (§3.9) | celle de la racine | aucune |
| glyphes formés | cache de lignes de `t3dd_ui_text` (clé : style et octets, comparés entiers ; existant) | éviction par âge | aucune |
| atlas | pages de taille lue au démarrage ; éviction **par page**, la plus ancienne | celle du module | aucune ; une page neuve se crée hors du chemin chaud |
| courbes de glyphes | tampons de courbes et de bandes par police (§3.10) | celle de la police | aucune |
| veilles | une table par type veillé | celle de l'écran | aucune |
| pistes | une réserve par racine | celle de l'animation | aucune |
| arbre accessible | **absent** sans client ; avec client, la copie vit dans l'adaptateur d'AccessKit | celle du client | une mise à jour par morceaux, dans une réserve gardée |

**Ce qui se passe quand rien ne change** : aucune ligne sale, donc aucune sous-étape b à h ne lit ni
n'écrit ; aucune tuile sale, donc aucun envoi ; la composition des tuiles propres ne demande aucun
travail du processeur. Essai `idle_screen_reads_nothing` (compteurs de lectures et d'envois à zéro sur
600 images).
