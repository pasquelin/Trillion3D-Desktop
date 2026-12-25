# 403 — `fenetre-en-tete`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le lot de la fenêtre qui porte les trois boutons du système dans notre en-tête (contenu non décrit dans le découpage)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 66, pas 8a)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/034-presentation-suite-les-choix.md` (question 19)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md` (questions 12 et 19)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `fenetre-en-tete`
- **Contenu** : non dit dans le découpage ; écrit ci-dessous. Ce que l'éditeur en attend : « l'éditeur passe au service `system_ui` des boutons de fenêtre (`presentation.md` 16.16 (c)) » ; son lot `editeur-boutons-systeme` « part dès que `fenetre-en-tete` est fusionné, quel que soit l'état des autres pas ».
- **Fichiers** : non dit dans le découpage ; écrit ci-dessous
- **Dépend de** : non dit dans le découpage ; écrit ci-dessous
- **Critère de fin** : non dit dans le découpage ; écrit ci-dessous
- **Débloque** : la spec 243 du plan (`editeur-boutons-systeme`), donc la spec 242 (fenêtre principale)

## Contenu, tiré de la présentation validée (part macOS)

Les renvois 14.x, 15.x et 16.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`, `015-…` et `016-…`.

| Partie | Ce que ce lot en fait sous macOS |
|--------|----------------------------------|
| 14.1 | Le module `system_ui`, crate `t3dd_system_ui`, couche 2, requiert `window`. Actif par défaut dans l'éditeur, absent par défaut d'un jeu. Éteint, il ne coûte rien. Les contrats vivent dans `t3dd_platform`. |
| 14.2 | `window.create { header }` : `system` ou `own`. Un désaccord avec `decorations` est refusé. |
| 14.3 | Barre du système transparente, titre caché, contenu dessous. L'interface publie la carte des zones. Un clic dans une zone `drag` déplace la fenêtre. Un double-clic suit le réglage du système. |
| 14.8 | Commandes `system_ui.status` et `system_ui.header.get` ; réglages `system_ui.header.*`. |
| 15.1 à 15.9 | Les vrais boutons du système, centrés sur la ligne que donne l'interface. Commandes `system_ui.buttons.set` et `.get` ; réglages `system_ui.buttons.*`. |
| 16.2 à 16.10, 16.17 | En plein écran, l'en-tête reste entier, avec trois boutons du système et la bande de la barre de menus. Réglages `system_ui.full_screen.*`. |
| 16.16 (c) | Le service passe à la frontière le plan de `t3dd_platform`, écrit une fois. |

**Fichiers** : `crates/t3dd_system_ui/` (neuf) ; `crates/t3dd_platform/` (contrats, crochet du fil principal, `header` d'une fenêtre) ; `docs/help/en/gpu-and-display/window-header.md` (neuf) ; `tools/crates.tsv` et la carte des crates.

**Dépend de** : `metal-pont-boutons` et `metal-pont-plein-ecran`, fusionnés.

## Critère de fin

1. Chaque essai nommé en 14.3, 15.9 et 16.10 pour `fenetre-en-tete` est vert, et sa faute a été vue rouge.
2. La carte des zones et le mouvement du pointeur n'allouent rien en régime établi (14.3).
3. Aucun `unsafe` neuf (15.6).
4. Sous Windows et Linux, tout compile. Le service répond « non disponible » et une fenêtre `own` est refusée par son nom.
5. Une passe en fenêtre vraie sous macOS place les boutons, change la taille et ferme.

## Précisions écrites par ce lot

1. **Le crochet du fil principal.** Le lot `fenetre-systeme`, qui devait l'écrire (14.1), n'existe pas encore. Ce lot en écrit la seule part de l'en-tête : `HeaderLine`, inscrite par `WindowClient::serve_headers`. Une fenêtre au cadre du système ne coûte qu'un test.
2. **La ligne est faite sur le fil principal**, par une fabrique que le module envoie. La place gardée d'AppKit ne change donc jamais de fil (15.5).
3. **`header` absent vaut `system`**, dans tous les hôtes. Le rôle `role` d'une fenêtre (14.2) n'existe pas encore : l'éditeur demande `own` lui-même.
4. **Zones** : `content` et `drag` seulement. Les zones des boutons, du menu et des bords servent Windows et Linux ; elles arrivent avec la part Windows et Linux. Là où deux zones se couvrent, la dernière publiée gagne. Hors de toute zone, c'est du contenu.
5. **Double-clic.** Le compte des clics est celui du système (`NSEvent.clickCount`). La clé `AppleActionOnDoubleClick` vaut `Fill`, `Maximize`, `Minimize` ou `None`. `Fill` agrandit : AppKit n'a pas de fonction publique propre à « Remplir », et l'agrandissement « remplit presque l'écran » (source 2). Une clé absente agrandit. En plein écran, un double-clic ne fait rien.
6. **Deux réglages de la prise d'effet**, `system_ui.header.zones_max` et `.map_slots`, valent à la publication suivante d'un écrivain neuf.
7. **Les règles d'attente du plein écran** (`pointer_recalls`, `settle_looks`, `settle_every_ms`) sont des réglages de `system_ui.full_screen.*` : aucune valeur n'est en dur. L'éditeur les tient aujourd'hui sous `editor.system_buttons.*` ; la spec 357 les retire.
8. **La sortie du plein écran demandée par une commande** passe par le service quand l'en-tête est à nous (16.17) : le message du menu du système, renvoyé à sa borne.
9. **Un système non servi** : une fenêtre `own` est refusée par `window.header_unavailable`. `system_ui.buttons.set` répond `system_ui.unavailable`. `system_ui.status` dit `available: false`.
10. **Un appui pris par une zone `drag`** ne va ni au jeu ni à l'interface. Son relâcher non plus : le système peut garder ce relâcher pendant le déplacement.
11. **La ligne des boutons, par commande** : trois nombres, `top_pt`, `height_pt` et `left_pt`, donnés ensemble ou absents ensemble. `system_ui.buttons.set` rend la ligne d'avant ; la même commande la remet. C'est la forme de `window.set`.
12. **Ce que l'état du module dit du plein écran** (16.17). `system_ui.status` porte neuf totaux : trois refus de placer ou de tenir les boutons, puis ce qu'il advient de la barre du système et des sorties demandées. Il porte aussi la liste `full_screen_exits_asked` : fenêtre, envois, prochaine échéance. L'événement `system_ui.full_screen.exit_given_up` dit qu'une sortie n'a jamais été prise. `window.get` dit alors un mode que la fenêtre n'a pas.
13. **L'essai de la ligne en plein écran** : un refus pendant que le plein écran se pose est essayé de nouveau. Il est compté une fois, à la fin des regards.
14. **Le module dans l'éditeur.** Le manifeste dit « absent par défaut ». La spec 357 l'ajoute à l'éditeur, qui le prend alors actif.
15. **L'événement `system_ui.buttons.changed`** porte la fenêtre seule ; `system_ui.buttons.get` dit le reste.
16. **Le plein écran exclusif** se quitte par la bibliothèque des fenêtres, jamais par le service : elle seule rend l'écran qu'elle a pris. Une sortie demandée pendant qu'une sortie est en cours lui revient aussi : elle garde le dernier mode demandé. Elle dit la fenêtre sortie dès le début de l'animation : le service attend donc la fin des regards (`settle_looks` fois `settle_every_ms`) avant de replacer les boutons. Il attend de même quand une sortie suit un plein écran redemandé pendant la sortie d'avant.
17. **Un pointeur tenu sur place** (`cursor: locked`) n'est pas sur l'en-tête : son clic reste au jeu.
18. **`decorations` d'une fenêtre `own`** : `true` est refusé par la commande ; `false` est accepté et ne change rien. La boucle n'envoie aucun des deux au système.
19. **Un clic sans compte** (un clic fait par un programme) ne déplace pas la fenêtre : la bibliothèque des fenêtres lit l'événement du système en cours, et il n'y en a pas.
20. **Limite : le module éteint alors qu'une fenêtre `own` est ouverte.** La fenêtre garde sa barre transparente et perd ses zones. Si elle est en plein écran, ou en train d'en sortir (jusqu'à la fin des regards), ses boutons peuvent rester sur la dernière ligne. Rallume le module, puis redonne la ligne et les zones : l'ancien service répond `system_ui.unavailable`.
21. **L'essai `window_header` prouve la fin des animations par ce que le module dit déjà.** Les boutons doivent rester 2 s de suite à leur place, plus que l'animation. À la sortie, le module ne dit « posé » qu'après la fin dite par la bibliothèque des fenêtres. Aucun renvoi de la sortie : l'entrée était donc finie. « Rien n'est posé avant la fin de la sortie » reste prouvé par les essais sans fenêtre seulement.

## Ce que la passe en fenêtre vraie a montré (2026-12-22)

L'essai `window_header` a ouvert deux vraies fenêtres, une fois, sous macOS. Il a duré 4,92 s et il est vert.

| Étape | Ce que le module a dit |
|-------|------------------------|
| Fenêtre ouverte, ligne demandée | boutons posés à 20 pt du bord, 19 pt du haut |
| Nouvelle taille | la même place |
| Entrée en plein écran | en-tête tenu 21 ms après la demande, puis 2 s de suite ; barre du système cachée |
| Ligne changée exprès en plein écran | boutons vus 6 pt plus bas : le contrôle sait dire une mauvaise place |
| Sortie du plein écran | boutons posés 566 ms après la demande, puis 2 s de suite, à la même place |
| Sorties renvoyées ou abandonnées | aucune |
| Seconde fenêtre, qui prend le focus puis se ferme | chaque fenêtre garde ses boutons sur sa ligne |
| Ligne retirée | le module dit les boutons rendus au système |

- **La bande de la barre de menus valait 0 pt** sur cette machine, pendant cette passe. Une bande plus haute reste prouvée par les essais sans fenêtre seulement.
- **Non essayé dans une vraie fenêtre** : le clic qui déplace, le double-clic, la langue de droite à gauche, le plein écran exclusif, le changement d'écran et d'échelle, le mode sombre, le lecteur d'écran, le module éteint en marche.
- **À regarder à la souris** : AppKit pourrait aussi traiter un clic dans la bande du haut, sur une zone `content`.

## Sources (macOS, API publiques seulement ; lues le 2026-12-22)

1. Déplacer : [`performDrag(with:)`](https://developer.apple.com/documentation/appkit/nswindow/performdrag(with:)). La vue passe l'appui au serveur de fenêtres, qui garde les espaces et l'ancrage. winit 0.30.13 l'appelle dans `drag_window`.
2. Agrandir : [`zoom(_:)`](https://developer.apple.com/documentation/appkit/nswindow/zoom(_:)). « The default frame nearly fills the current screen ».
3. Le réglage de la personne : [Réglages « Bureau et Dock »](https://support.apple.com/guide/mac-help/change-desktop-dock-settings-mchlp1119/mac), « Window title bar double-click action » (remplir, agrandir, réduire, rien).
4. Barre transparente : [`titlebarAppearsTransparent`](https://developer.apple.com/documentation/appkit/nswindow/titlebarappearstransparent), à employer avec le contenu sur toute la hauteur.
5. Droite à gauche : [`windowTitlebarLayoutDirection`](https://developer.apple.com/documentation/appkit/nswindow/windowtitlebarlayoutdirection). Le côté des boutons suit la langue du système ; le plan le lit sur leurs cadres.
6. Les boutons : [`standardWindowButton(_:)`](https://developer.apple.com/documentation/appkit/nswindow/standardwindowbutton(_:)). Ce sont ceux de la fenêtre : le lecteur d'écran, le clair et le sombre restent au système.

## Attend

- Question 12, répondue le 2026-12-24 : « Ceux de Windows (Recommandé) ». Windows dessine ses vrais boutons dans notre en-tête. Mesure le retard sur une machine Windows avant de coder ; s'il est réel, reviens au mainteneur avec le chiffre. Avec Vulkan, nous dessinons les boutons.
- Question 19, répondue le 2026-12-24 : « Les nôtres (Recommandé) ». Sous Linux, nous dessinons les boutons, à l'ordre et à la place que règle le bureau.

## Rapport

**La part macOS est faite. Les parts Windows et Linux ne sont pas faites** : leurs questions ont une réponse depuis le 2026-12-24. Windows attend la mesure du retard sur une vraie machine (voir plus bas). Là, le service répond « non disponible » et une fenêtre `own` est refusée par son nom.

| Critère de fin | Résultat (macOS) |
|----------------|------------------|
| 1. Essais nommés | verts ; dix fautes posées par la relecture ont fait rougir onze essais |
| 2. Aucune allocation au passage de la souris | tenu, par un essai |
| 3. Aucun `unsafe` neuf | tenu |
| 4. Windows et Linux | refus écrits ; Linux est contrôlé par GitHub à chaque envoi ; Windows n'est pas compilé |
| 5. Passe en fenêtre vraie | verte, voir plus haut |

La relecture complète a fait trois tours. Elle a corrigé surtout :

- la sortie d'un plein écran exclusif, qui ne rendait pas l'écran ;
- une sortie perdue quand plusieurs demandes se suivent pendant l'animation ;
- le clic pris par l'en-tête alors que le pointeur est tenu par le jeu ;
- une ligne demandée juste après la création, refusée à tort ;
- un service gardé après l'arrêt du module, qui ne disait rien ;
- les états de la partie 16.17 qui manquaient à `system_ui.status`, et l'événement d'abandon.

**Reste** : les parts Windows et Linux ; l'emploi par l'éditeur (spec 357).

### Part Windows : la mesure du retard des vrais boutons (2026-12-25)

**Quand Windows assemble les fenêtres, les vrais boutons n'ajoutent aucun retard mesurable : +0,01 ms, pour un bruit de 0,98 ms.** Une image dure 15,6 ms sur la machine de l'essai. La fiche `bench/prep-boutons-windows/README.md` porte le tableau complet, la commande et les limites.

| Forme, comparée à la même fenêtre sans boutons | Fenêtre de 960 × 600 | Fenêtre qui couvre l'écran |
|---|---:|---:|
| Vrais boutons de Windows | +0,01 ms | +0,04 ms |
| Boutons dessinés par nous | +0,08 ms | -0,16 ms |

Tous ces écarts sont dans le bruit. L'essai vient d'une machine de GitHub, sans vraie carte ni vrai écran.

**Prouvé** :

- Windows dessine ses trois boutons dans notre en-tête, à travers un trou transparent de l'image. Une photo de l'écran le montre.
- Il faut pour cela une image posée par DirectComposition, à alpha prémultiplié.
- Ce chemin n'ajoute pas une image d'attente quand DWM, l'assembleur de Windows, compose l'écran.

**Pas prouvé** : le cas où la carte affiche la fenêtre sans passer par DWM. Une fenêtre opaque peut le faire si elle couvre l'écran, ou si la carte offre un plan matériel. Aucune page de Microsoft lue ne dit si une image transparente le peut aussi. Si elle ne le peut pas, la perte serait d'une image environ : 16,7 ms à 60 Hz, 6,9 ms à 144 Hz. C'est un calcul, pas une mesure.

**Reste dû avant le code de la part Windows** : lance le banc sur une vraie machine Windows. La marche est dans sa fiche. Si le retard est réel, la question 12 revient au mainteneur avec le chiffre.

**À savoir pour la part Windows** :

- Windows choisit la taille de ses boutons : 146 × 30 pixels pour les trois, dans un en-tête de 40 pixels.
- Leur fond est à la couleur de Windows, blanc pendant l'essai. `DWMWA_CAPTION_COLOR` la change depuis Windows 11 (build 22000) ; cet effet n'est pas essayé.
- Le menu d'ancrage de Windows 11 s'obtient aussi avec des boutons dessinés par nous, par `HTMAXBUTTON`.
