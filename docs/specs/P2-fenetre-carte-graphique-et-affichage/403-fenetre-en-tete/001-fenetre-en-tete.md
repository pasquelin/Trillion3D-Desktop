# 403 — `fenetre-en-tete`

- **Famille** : P2
- **État** : EN COURS. Les parts macOS et Linux sont faites. La part Windows est écrite, avec les manques dits plus bas. La ligne 405 du plan reste ouverte.
- **Ce que c'est** : le lot de la fenêtre qui porte les trois boutons du système dans notre en-tête (contenu non décrit dans le découpage)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 66, pas 8a)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/034-presentation-suite-les-choix.md` (question 19)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md` (questions 12 et 19)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `fenetre-en-tete`
- **Contenu** : non dit dans le découpage ; écrit ci-dessous. Ce que l'éditeur en attend : « l'éditeur passe au service `system_ui` des boutons de fenêtre (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16.16 (c)) » ; son lot `editeur-boutons-systeme` « part dès que `fenetre-en-tete` est fusionné, quel que soit l'état des autres pas ».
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
4. Sous Windows, tout compile (Linux et Windows ont leur part, plus bas). À la livraison de la part macOS, le service répond « non disponible » et une fenêtre `own` est refusée par son nom.
5. Une passe en fenêtre vraie sous macOS place les boutons, change la taille et ferme.

## Précisions écrites par ce lot

1. **Le crochet du fil principal.** Le lot `fenetre-systeme`, qui devait l'écrire (14.1), n'existe pas encore. Ce lot en écrit la seule part de l'en-tête : `HeaderLine`, inscrite par `WindowClient::serve_headers`. Une fenêtre au cadre du système ne coûte qu'un test.
2. **La ligne est faite sur le fil principal**, par une fabrique que le module envoie. La place gardée d'AppKit ne change donc jamais de fil (15.5).
3. **`header` absent vaut `system`**, dans tous les hôtes. Le rôle `role` d'une fenêtre (14.2) n'existe pas encore : l'éditeur demande `own` lui-même.
4. **Zones** : `content` et `drag` seulement. La part Linux ajoute `window_menu`, et calcule elle-même les boutons et les bords (« La part Linux », précision 6). Là où deux zones se couvrent, la dernière publiée gagne. Hors de toute zone, c'est du contenu.
5. **Double-clic.** Le compte des clics est celui du système (`NSEvent.clickCount`). La clé `AppleActionOnDoubleClick` vaut `Fill`, `Maximize`, `Minimize` ou `None`. `Fill` agrandit : AppKit n'a pas de fonction publique propre à « Remplir », et l'agrandissement « remplit presque l'écran » (deuxième source). Une clé absente agrandit. En plein écran, un double-clic ne fait rien.
6. **Deux réglages de la prise d'effet**, `system_ui.header.zones_max` et `.map_slots`, valent à la publication suivante d'un écrivain neuf.
7. **Les règles d'attente du plein écran** (`pointer_recalls`, `settle_looks`, `settle_every_ms`) sont des réglages de `system_ui.full_screen.*` : aucune valeur n'est en dur. L'éditeur les tient aujourd'hui sous `editor.system_buttons.*` ; la spec 357 les retire.
8. **La sortie du plein écran demandée par une commande** passe par le service quand l'en-tête est à nous (16.17) : le message du menu du système, renvoyé à sa borne.
9. **Un système non servi** : une fenêtre `own` est refusée par `window.header_unavailable`. `system_ui.buttons.set` répond `system_ui.unavailable`. `system_ui.status` dit `available: false`.
10. **Un appui pris par une zone `drag`** ne va ni au jeu ni à l'interface. Son relâcher non plus : le système peut garder ce relâcher pendant le déplacement.
11. **La ligne des boutons, par commande** : trois nombres, `top_pt`, `height_pt` et `left_pt`, donnés ensemble ou absents ensemble. `system_ui.buttons.set` rend la ligne d'avant ; la même commande la remet. C'est la forme de `window.set`.
12. **Ce que l'état du module dit du plein écran** (16.17). `system_ui.status` porte onze totaux : trois refus de placer ou de tenir les boutons, puis ce qu'il advient de la barre du système, des entrées et des sorties demandées. Il porte aussi la liste `full_screen_exits_asked` : fenêtre, envois, prochaine échéance. L'événement `system_ui.full_screen.exit_given_up` dit qu'une sortie n'a jamais été prise. `window.get` dit alors un mode que la fenêtre n'a pas.
    **Une entrée en plein écran demandée par une commande est suivie comme une sortie.** macOS anime un seul changement d'espace à la fois. Il refuse une entrée qui vient pendant une autre animation, ou ne lui répond pas. Le module la redemande après `system_ui.full_screen.entry_answer_wait_ms` (1 500 ms), pendant `entry_resend_span_ms` (6 000 ms). L'entrée est prise pour de bon quand la fenêtre garde le plein écran `entry_taken_after_ms` (500 ms). macOS retire une entrée refusée en quelques millisecondes. Une sortie qui vient ensuite est celle de la personne. Une sortie demandée par une commande arrête aussi le suivi. Dans les deux cas, le module ne redemande rien. Il compte les entrées redemandées, puis celles que le système n'a jamais prises. Un plein écran exclusif reste à la couche du système. Une fenêtre à l'en-tête du système n'a pas ce suivi, comme pour la sortie.
13. **L'essai de la ligne en plein écran** : un refus pendant que le plein écran se pose est essayé de nouveau. Il est compté une fois, à la fin des regards.
14. **Le module dans l'éditeur.** Le manifeste dit « absent par défaut ». La spec 357 l'ajoute à l'éditeur, qui le prend alors actif.
15. **L'événement `system_ui.buttons.changed`** porte la fenêtre seule ; `system_ui.buttons.get` dit le reste.
16. **Le plein écran exclusif** se quitte par la bibliothèque des fenêtres, jamais par le service : elle seule rend l'écran qu'elle a pris. Une sortie demandée pendant qu'une sortie est en cours lui revient aussi : elle garde le dernier mode demandé. Elle dit la fenêtre sortie dès le début de l'animation : le service attend donc la fin des regards (`settle_looks` fois `settle_every_ms`) avant de replacer les boutons. Il attend de même quand une sortie suit un plein écran redemandé pendant la sortie d'avant.
17. **Un pointeur tenu sur place** (`cursor: locked`) n'est pas sur l'en-tête : son clic reste au jeu.
18. **`decorations` d'une fenêtre `own`** : `true` est refusé par la commande ; `false` est accepté et ne change rien. La boucle n'envoie aucun des deux au système.
19. **Un clic sans compte** (un clic fait par un programme) ne déplace pas la fenêtre : la bibliothèque des fenêtres lit l'événement du système en cours, et il n'y en a pas.
20. **Limite : le module éteint alors qu'une fenêtre `own` est ouverte.** La fenêtre garde sa barre transparente et perd ses zones. Si elle est en plein écran, ou en train d'en sortir (jusqu'à la fin des regards), ses boutons peuvent rester sur la dernière ligne. Rallume le module, puis redonne la ligne et les zones : l'ancien service répond `system_ui.unavailable`.
21. **L'essai `window_header` prouve la fin des animations par ce que le module dit déjà.** Les boutons doivent rester 2 s de suite à leur place, plus que l'animation. À la sortie, le module ne dit « posé » qu'après la fin dite par la bibliothèque des fenêtres. macOS peut ignorer un ordre de sortie, même longtemps après l'entrée (vu une fois, le 2026-12-30). Le module le renvoie alors, comme le point 12 le dit. L'essai accepte ce renvoi, mais jamais avant la fin de son attente. Si un ordre est ignoré, l'essai refait une fois l'entrée et la sortie. Il échoue si le second passage est ignoré aussi : un premier ordre toujours perdu est un défaut, que le renvoi cacherait (précision du 2026-12-31). Une sortie prise par le système n'est pas comptée comme ignorée : un essai sans fenêtre le prouve. « Rien n'est posé avant la fin de la sortie » reste prouvé par les essais sans fenêtre seulement.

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

## La part Linux (2026-12-25)

Choix du mainteneur (question 19) : « Les nôtres (Recommandé) ». Nous dessinons les boutons, à l'ordre et à la place que règle le bureau.

### Ce qui est partagé

| Morceau | Où | Qui l'emploie |
|---------|----|---------------|
| Contrats : zones, appuis, moments | `t3dd_platform/src/header.rs` | macOS, Linux, Windows |
| Plan pur : boutons, places, bords | `t3dd_platform/src/drawn_buttons.rs` | Linux ; Windows, quand l'interface dessine |
| Ligne des boutons dessinés, sans appel au système | `t3dd_system_ui/src/drawn/line.rs` | Linux ; Windows |
| Dessin d'un bouton | `WindowButton::draw` de `t3dd_controls` | toute interface qui dessine l'en-tête |
| Choix du bureau, lus par le portail | `t3dd_system_ui/src/drawn/portal.rs` | Linux seulement |

### Précisions

1. **Le module dit, l'interface dessine.** `system_ui.buttons.get` donne chaque bouton : côté, place, survol, appui, focus, « rend sa taille ». L'événement `system_ui.buttons.changed` dit chacun de ces changements.
2. **Un bouton agit au relâcher**, si le pointeur est encore dessus. L'appui finit avec le focus. Le premier appui d'un double-clic lui survit : sous X11, un gestionnaire peut prendre le focus tant que le bouton est tenu.
3. **Un bord agit à l'appui.** Le gestionnaire de fenêtres prend alors le pointeur, et le relâcher ne revient pas toujours. **Une zone `drag` agit quand le pointeur, bouton tenu, dépasse la distance d'un double-clic** (`double_click_distance_pt`). Demandé dès l'appui, le déplacement donnait le pointeur au gestionnaire entre les deux appuis d'un double-clic. Un gestionnaire en retard gardait alors le second appui, et la fenêtre ne s'agrandissait pas. Le module remet d'abord la fenêtre sous le point que le pointeur tenait, puis demande le déplacement. Sous X11, il attend que le gestionnaire l'ait remise, au plus le temps d'un double-clic (`double_click_ms`). Un déplacement demandé avant garderait l'écart entre la fenêtre et le pointeur.
4. **Priorité** : un bouton, puis un bord, puis les zones. Une fenêtre agrandie ou en plein écran n'a pas de bord.
5. **Plein écran.** Les boutons restent sur leur ligne. Le bouton d'agrandissement quitte le plein écran.
6. **Zone neuve `window_menu`** : un appui y ouvre le menu de la fenêtre. Les boutons et les bords ne sont pas des zones publiées : le module les calcule, et l'interface ne peut pas se tromper de place.
7. **Double-clic.** winit ne compte pas les clics. Le module les compte, par deux réglages : temps et distance. La distance se mesure sur l'écran : un programme peut déplacer la fenêtre entre les deux appuis. Un appui qui a déplacé la fenêtre n'est pas le premier d'un double-clic. Le temps du bureau n'est pas lu.
8. **Clé lue d'abord** : `button-placement` du portail, commune aux bureaux (source 7). Ensuite `button-layout`. Un réglage de la personne passe avant les deux. Sans réponse, `system_ui.buttons.fallback_layout` vaut. Un portail qui vient plus tard est lu dès son arrivée sur le bus. S'il laisse une clé sans réponse, les choix déjà connus restent, et le module relit tout au message suivant du bureau.
9. **Un fil de service**, `system_ui.desktop`. L'ordonnanceur le crée au premier tour de la boucle, même sans fenêtre `own` : le bureau dit aussi comment se cachent les barres de défilement. Il dort sur le bus de la session et finit avec le module.
10. **`zbus` seul, sans `ashpd`** : `ashpd` dépend de `zbus`, et nous lisons un seul portail. La spec 406 prend `ashpd` pour les boîtes de fichiers.
11. **Menu de la fenêtre.** Sous Wayland, winit le demande au compositeur. Sous X11, winit n'a pas cet appel : le module envoie `_GTK_SHOW_WINDOW_MENU` par `x11rb`, au relâcher. Si le gestionnaire n'annonce pas ce message, le refus est `window.menu_unavailable`. `system_ui.status` le compte et le nomme.
12. **`system_ui.status.available`** dit maintenant qu'une fenêtre `own` est possible. Le champ `buttons` dit qui dessine : `system`, `interface` ou `absent`. Les alertes, les boîtes et les surfaces gardent leurs champs.
13. **Le curseur d'un bord** passe avant celui que l'interface demande. Le module rend ce dernier dès que le pointeur quitte le bord.
14. **Un pointeur au repos sous une fenêtre qui bouge.** Sous X11, le système ne dit rien quand la fenêtre change de place ou de taille sous le pointeur. Au clic suivant, le module demande donc la place du pointeur au serveur. Après un changement de taille, aucun bouton n'est survolé avant le prochain mouvement.
15. **« Agrandie » et « plein écran » se lisent seulement quand il le faut.** Sous X11, la première lecture attend le serveur, et la seconde copie la description de l'écran. Le module lit ces états aux moments de la fenêtre, à l'arrivée du pointeur sur un bouton ou un bord, et à l'appui sur un bord.
16. **Une fenêtre à taille fixe** n'a ni bord actif, ni bouton d'agrandissement. Le double-clic ne l'agrandit pas.
17. **Le module éteint pendant qu'une fenêtre `own` est ouverte.** La fenêtre reprend le cadre du système : la personne peut la déplacer et la fermer. Le module rallumé retire ce cadre. Quand la fermeture d'une fenêtre arrête le programme, le cadre ne revient pas. `window.get` dit toujours `decorations: false`.

### Les réglages, la commande et les champs neufs

Les douze réglages ont la portée utilisateur, sauf `system_ui.header.desktop_answer_ms`, global. Seule l'interface qui dessine les boutons les emploie : sous Linux, et sous Windows quand les nôtres servent.

| Réglage | Type | Défaut | Bornes ou choix | Prise d'effet |
|---------|------|--------|-----------------|---------------|
| `system_ui.buttons.layout` | texte | vide : le bureau décide | 0 à 64 octets | tout de suite |
| `system_ui.buttons.fallback_layout` | texte | `:minimize,maximize,close` | 0 à 64 octets | tout de suite |
| `system_ui.buttons.drawn_size_pt` | nombre à virgule, en points | 24 | 12 à 64 | tout de suite |
| `system_ui.buttons.drawn_gap_pt` | nombre à virgule, en points | 6 | 0 à 32 | tout de suite |
| `system_ui.header.second_click` | choix | `system` | ceux de `double_click` | tout de suite |
| `system_ui.header.middle_click` | choix | `system` | ceux de `double_click` | tout de suite |
| `system_ui.header.follow_system` | oui ou non | oui | — | tout de suite ; Windows seulement |
| `system_ui.header.double_click_ms` | entier, en millisecondes | 400 | 100 à 2000 | tout de suite |
| `system_ui.header.double_click_distance_pt` | nombre à virgule, en points | 5 | 0 à 32 | tout de suite |
| `system_ui.header.resize_border_pt` | nombre à virgule, en points | 6 | 1 à 32 | tout de suite |
| `system_ui.header.resize_corner_pt` | nombre à virgule, en points | 16 | 1 à 64 | tout de suite |
| `system_ui.header.desktop_answer_ms` | entier, en millisecondes | 5000 | 100 à 60000 | au prochain démarrage du module |

La présentation 14.8 dit pour `resize_border_pt` : « `auto` ou entier », 1 à 32. **Précision (2026-12-31)** : `system_ui.header.follow_system` porte ce choix `auto`, pour les bords et pour le temps du double-clic. Allumé, Windows donne les deux valeurs. Éteint, les réglages servent. Linux ne dit pas ces valeurs : les réglages y servent toujours.

- **Commande** `system_ui.desktop.get` : elle dit la source (`not_asked`, `followed`, `refused`) et la raison d'un refus. Elle dit aussi l'ordre lu et employé, le double-clic, le clic du milieu et le clic droit employés, le thème sombre, et si les barres de défilement se cachent.
- **Événement** `system_ui.desktop.changed` : il dit que le choix du bureau a changé.
- **Champs de `system_ui.status`** : `header_presses_refused` compte les appuis refusés par le système. `header_press_refusal` donne le code du dernier refus.

### Les deux paquets

| Paquet | Version | Licence | Alternative |
|--------|---------|---------|-------------|
| `zbus` (Linux) | 6.12.0, fixée (6.5.0 a la faille RUSTSEC-2026-0724 ; 6.9.0, la faille RUSTSEC-2026-0740 ; 6.10.0, la faille RUSTSEC-2026-0752) | MIT | `ashpd`, non pris (précision 10) |
| `x11rb` (Linux et BSD) | 0.13.2 | MIT ou Apache-2.0 | aucune dans `winit`, qui n'a pas cet appel sous X11 (précision 11) |

- `Cargo.lock` gagne 14 paquets, tous avec `zbus`. Huit sont sous MIT, six sous « MIT ou Apache-2.0 ».
- `x11rb` n'ajoute aucun paquet : `winit` le tire déjà.
- **Le temps de compilation en plus n'est pas mesuré.**

### Ce qui n'est pas tenu

- Le doigt ne tire aucun bord. Sous Wayland, il ne déplace pas la fenêtre : `winit` n'y donne pas ce déplacement. Le stylet n'est pas essayé.
- L'action « mettre derrière » (`lower`) sous Wayland, qui n'a pas cette demande, et sous macOS.
- L'échange des deux bouts attend une interface écrite de droite à gauche : elle le dit par `say_runs_right_to_left`. Aucune ne le fait encore.
- Les boutons que le compositeur Wayland ne sait pas servir : winit ne donne pas cette liste. Ils restent dessinés.
- L'ombre d'une fenêtre sans cadre.
- L'éditeur sous Linux n'est pas vu à l'écran : il se compile seulement sous macOS. Son en-tête est prêt (« L'emploi par l'éditeur »).
- **Wayland n'est pas essayé dans une vraie fenêtre.** Une fenêtre sans image n'y est pas montrée, et le compositeur sans écran n'a pas de pointeur.
- **Aucun vrai bureau KDE ou GNOME n'a servi.** L'essai joue lui-même le portail.
- Les BSD : le module y répond « non disponible ».

### L'emploi par l'éditeur (2026-12-28, demande 388)

L'éditeur choisit selon le module, et non selon le système. Là où le module dit que l'interface dessine les boutons, l'éditeur les dessine.

| Sujet | Règle |
|-------|-------|
| Dessin | `WindowButton::draw`, la seule écriture. L'en-tête garde libre la place des boutons de droite. |
| Fermeture | Le bouton « fermer » demande à l'éditeur, comme celui du système. L'éditeur pose sa question d'enregistrement (`NativeWindows::header_closes`). |
| Clic droit | Il suit la garde du clic gauche : rien n'arrive sous une boîte du système. S'il est pris, il ferme aussi un menu ouvert. |
| Curseur d'un bord | Il passe avant celui de l'éditeur, qui revient ensuite (`NativeWindows::header_cursor`). |
| Cadre du système | Il part quand le module prend la fenêtre. Il revient quand le module la rend (`NativeWindows::header_frame`). |
| Bords | Une seule règle : `edge_at` de `t3dd_platform`, réglée par `system_ui.header.resize_border_pt` et `.resize_corner_pt`. Le réglage `controls.look.window_grip`, sans effet, est retiré. |

Une commande ne change ni le cadre ni le curseur de la fenêtre de l'éditeur : `window.set` les refuse toujours.

### L'essai en vraie fenêtre

`drawn_header` ouvre une vraie fenêtre sous un serveur X11 sans écran, sur la machine de GitHub. Le serveur lui-même bouge et presse le pointeur. Un portail joué par l'essai répond sur le bus. Le contrôle d'un lot qui touche les fenêtres le lance deux fois : avec `xfwm4`, qui a un menu de fenêtre, puis avec `openbox`, qui n'en a pas.

`openbox` démarre en même temps que l'essai (précision du 2026-12-31). Il lit la demande d'une fenêtre montrée pendant son démarrage, puis il dort jusqu'au prochain événement. Sur un bureau, le pointeur suffit. L'essai, lui, attendait 60 s pour rien : il envoie maintenant au gestionnaire un mot sans effet tant que la fenêtre n'est pas dans sa liste. Une fenêtre que le module ne montre pas reste un échec.

Résultat du 2026-12-25 : l'essai passe avec les deux gestionnaires. Il voit, sur la vraie fenêtre :

- un portail absent au démarrage, puis les boutons à son ordre dès qu'il vient, puis leur échange quand le portail dit un changement ;
- le survol et l'appui, l'agrandissement, puis la taille et la place rendues ;
- l'agrandissement par un double-clic, puis la taille rendue par un second ;
- les deux mêmes, le gestionnaire de fenêtres arrêté pendant le premier clic ;
- la fenêtre déplacée de 60 pixels par son en-tête, et agrandie de 60 pixels par son coin ;
- la fenêtre placée par le programme sous un pointeur immobile, puis déplacée par un appui ;
- le menu ouvert par `xfwm4` ; le refus `window.menu_unavailable` compté sous `openbox` ;
- le cadre du système rendu quand le module s'éteint, puis retiré quand il se rallume ;
- la demande de fermeture par le bouton.

Onze fautes posées une à une dans le code rendent cet essai rouge : place du pointeur gardée, cadre non rendu, cadre non retiré, déplacement non demandé, menu ouvert à l'appui, premier appui oublié avec le focus, bord oublié, bouton qui agit à l'appui, changement du bureau ignoré, portail tardif ignoré, clé sans réponse jamais redemandée.

Un fait a été vu une seule fois. Sous `openbox`, un appui fait juste après le retour de taille a redimensionné la fenêtre par son coin haut gauche, au lieu de la déplacer. Le journal montre que le serveur avait déjà rendu la taille, alors que le module disait encore l'ancienne. Le module agissait donc avec une place du pointeur périmée. La précision 14 corrige cette cause. L'enchaînement exact de ce jour-là n'a pas été reproduit.

Un autre défaut se voit seulement avec un vrai gestionnaire. `openbox` prend le pointeur et le focus dès le premier appui d'un double-clic. Le module oubliait alors cet appui, et le double-clic n'agrandissait jamais la fenêtre.

### Sources (Linux ; lues le 2026-12-25)

7. Portail des réglages : [`org.freedesktop.portal.Settings`](https://raw.githubusercontent.com/flatpak/xdg-desktop-portal/main/data/org.freedesktop.portal.Settings.xml), clés `button-placement` et `color-scheme`.
8. Le bureau KDE sert `button-placement` et dit ses changements : [source du portail de KDE](https://github.com/KDE/xdg-desktop-portal-kde), dossier `src`, fichier des réglages.
9. Le bureau GNOME la tire de `button-layout` : [`settings.c`](https://raw.githubusercontent.com/GNOME/xdg-desktop-portal-gnome/main/src/settings.c).
10. Clés du bureau GNOME : [`org.gnome.desktop.wm.preferences`](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/raw/master/schemas/org.gnome.desktop.wm.preferences.gschema.xml.in).
11. Déplacer et redimensionner : source de winit 0.30.13 (`_NET_WM_MOVERESIZE` sous X11, `xdg_toplevel` sous Wayland).
12. `zbus` 6.12.0 : [documentation de la version](https://docs.rs/zbus/6.12.0/zbus/), `block_on` fait tourner la connexion sur le fil appelant.

## La part Windows (2026-12-25)

### Choix du mainteneur

| Date | Choix |
|------|-------|
| 2026-12-24 (question 12) | « Ceux de Windows (Recommandé) » : Windows dessine ses vrais boutons dans notre en-tête |
| 2026-12-25 | « Écrire, avec réglage (Recommandé) » : un réglage choisit les boutons de Windows, par défaut, ou les nôtres |

Le menu d'ancrage du système s'ouvre au survol d'« agrandir ». Sous Vulkan, les nôtres servent.

**Le retard mesuré** est de 0,01 ms en fenêtre et de 0,04 ms en plein écran, avec un bruit de 0,98 ms. Le passage GitHub 51714959362 l'a mesuré, sur une machine sans vraie carte graphique. Le banc est `bench/prep-boutons-windows`, mesuré au commit `ff940d6c9`.

**Limite de ce chiffre** : il vaut seulement quand Windows assemble lui-même les fenêtres. Sur un vrai PC, une fenêtre opaque peut s'afficher sans cet assemblage. Les boutons de Windows l'empêcheraient : le calcul du banc donne alors une perte possible d'une image environ. Ce cas n'est pas mesuré.

**Mesure due** : la même, sur un vrai PC, affichage direct compris. Si elle montre un retard, le défaut du réglage change.

### Qui dessine les boutons

`system_ui.buttons.get` dit la raison dans `interface_because`. Elle est absente quand Windows dessine.

| Raison | Cas |
|--------|-----|
| `chosen` | le réglage dit `interface` |
| `full_screen` | Windows ne dessine aucun bouton en plein écran |
| `image_opaque` | l'image cache ce qui est dessous ; c'est le cas de Vulkan, et le défaut |
| `system_refused` | Windows ne donne pas encore de place |
| `system_has_none` | Linux |

Windows dessine ses boutons sous l'image. L'image doit être transparente à leur place. Celui qui présente l'image le dit par `SystemUi::say_image_lets_through`.

### Précisions

1. Le changement du réglage prend effet en marche, dans les deux sens. Aucune fenêtre n'est recréée.
2. Les nôtres sont ceux de Linux : même plan, même ligne, même composant (DEC-265).
3. La taille et la place des boutons de Windows viennent de Windows. La ligne demandée donne seulement la hauteur de l'en-tête.
4. Notre bouton « agrandir » répond à Windows qu'il est « agrandir ». Windows 11 y offre donc aussi son menu d'ancrage.
5. La fenêtre garde l'ombre et les coins ronds du système. Une bande d'un pixel en bas demande l'ombre.
6. `system_ui.status` dit `buttons: per_window` : chaque fenêtre a sa réponse.
7. Dans une fenêtre de taille fixe, « agrandir » de Windows est inactif. Les nôtres n'y ont pas ce bouton.

| Réglage | Type | Défaut | Lecteur |
|---------|------|--------|---------|
| `system_ui.buttons.drawn_by` | `system` ou `interface` | `system` | la ligne des boutons, sous Windows seulement |

### Le dossier de l'`unsafe` (DEC-083, DEC-086)

`winit` 0.30.13 déplace, redimensionne et ouvre le menu de la fenêtre sans `unsafe` de notre part. Il ne donne ni les boutons de Windows, ni la réponse qui ouvre le menu d'ancrage.

| Voie cherchée | Pourquoi elle ne convient pas |
|---------------|-------------------------------|
| `winsafe` | paquet neuf ; ses appels de sous-classe sont `unsafe` ; `DwmDefWindowProc` n'y a pas été trouvé |
| `tauri-plugin-frame`, `tauri-plugin-snap-layout` | liés à Tauri |
| `slint_borderless_windows` | lié à Slint ; pas de menu d'ancrage |
| `iced-window-chrome` | lié à iced |

La crate-frontière `t3dd_win32_bridge` emploie donc `windows` 0.62.2, déjà dans le dépôt.

| Appel | Ce qui le rend sûr |
|-------|--------------------|
| `SetWindowSubclass`, `RemoveWindowSubclass`, `DefSubclassProc` | sur le fil de la fenêtre ; aucun pointeur donné au système ; l'état part à la destruction de la fenêtre |
| `DwmDefWindowProc` | reçoit le message tel quel ; la réponse vit pendant l'appel |
| `DwmExtendFrameIntoClientArea`, `DwmGetWindowAttribute` | la valeur vit pendant l'appel ; sa taille est celle de son type |
| `GetWindowRect`, `ClientToScreen`, `ScreenToClient`, `IsZoomed`, `TrackMouseEvent` | la valeur vit pendant l'appel ; Windows vérifie le numéro de la fenêtre |

L'aide aux essais emploie aussi `FindWindowW`, `SendMessageTimeoutW`, `SendInput`, `SetCursorPos`, `SetForegroundWindow`, `GetDC`, `GetPixel` et `ReleaseDC`. Elle est absente de toute version livrée.

### L'essai en vraie fenêtre

`caption_buttons` ouvre une vraie fenêtre sur la machine Windows de GitHub. Il déplace le pointeur du système et clique. Il est vert de bout en bout (passages GitHub 51780860174 et 51800146641).

| Étape | Ce qui est vérifié |
|-------|--------------------|
| Nos boutons | survol, appui, relâchement ailleurs, agrandir et retour ; Windows reçoit « agrandir » sur ce bouton seul |
| Changement sous le pointeur | Windows prend les boutons, puis les rend ; le pointeur sorti entre-temps n'est plus sur notre bouton |
| L'en-tête, sous les deux sortes de boutons | déplacer, tirer un coin, double-clic, menu de la fenêtre |
| Les boutons de Windows | place, parts, signe dessiné, agrandir et retour, réduire, fermer |
| Plein écran | les nôtres, puis ceux de Windows au retour |
| Module éteint, puis rallumé | barre de titre du système, puis notre en-tête |

L'essai a montré trois défauts, corrigés ici :

1. Fenêtre agrandie, Windows dit ses boutons 8 pixels trop haut. Il ne répond pas non plus à la question « quelle part est sous ce point ? ». La crate-frontière corrige la place et répond.
2. `window.get` ne disait pas `maximized` quand le système agrandit la fenêtre lui-même. Il le dit maintenant sous tous les systèmes de bureau (demande 390).
3. `window.get` ne disait pas `minimized` pour une fenêtre sans cadre, car elle garde une taille sous Windows.

**Fautes posées** : 21, chacune seule, toutes vues rouges (passages GitHub 51782099449, 51786165638, 51793877290 et 51800146641).

| Où | Fautes |
|----|--------|
| Ligne des boutons (9) | image, plein écran ou réglage non lus ; refus pris pour un dessin ; appui gardé ; fenêtre ou crochet non rendus ; raison non dite ; en-tête muet |
| État de la fenêtre (2) | `maximized` du système perdu ; « agrandir » laissé actif dans une fenêtre de taille fixe |
| Vraie fenêtre (10) | départ de notre bouton perdu quand Windows prend les boutons ; mouvement, départ ou part de notre bouton non dits ; départ du contenu non retenu ; place et parts d'une fenêtre agrandie ; Windows non consulté ; `maximized` et `minimized` non lus |

Les essais nommés en 14.3 `window_header_drags_and_keeps_system_buttons`, `snap_menu_hit_is_the_maximize_button` et `double_click_follows_the_system_preference` sont des étapes de `caption_buttons`. Du troisième, seul l'agrandissement est essayé.

Alt+Espace (14.3) ouvre le menu de la fenêtre. Un essai en vraie fenêtre le prouve (spec 404, précision 46).

### Ce qui n'est pas tenu sous Windows

- **Les signes et les tailles que Windows publie** pour nos boutons (14.3, voie B). Les nôtres sont aujourd'hui ceux de Linux, en plein écran aussi. La promesse reste due.
- **Les bords au doigt** : un doigt déplace la fenêtre et ne tire aucun bord.
- **Une image transparente.** Aucun afficheur du moteur ne la donne : `t3dd_gpu_d3d12` est vide. Aujourd'hui, l'interface dessine donc les boutons de toute fenêtre qui montre une image.
- **Le menu d'ancrage vu par une personne.** L'essai prouve la réponse donnée à Windows, pas le menu.
- **L'accessibilité de nos boutons.** Seul « agrandir » est déclaré à Windows.
- **Le stylet** sur l'en-tête, sans essai.
- **L'emploi par l'éditeur** sous Windows.
- **La sortie de la boucle** : sous Windows, elle attend le prochain message du système (demande 391). Ce défaut précède ce lot.

### Sources (Windows ; lues le 2026-12-25)

- <https://learn.microsoft.com/en-us/windows/win32/dwm/customframe>
- <https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-snap-layout-menu>
- <https://docs.rs/winsafe/latest/winsafe/struct.HWND.html>
- <https://docs.rs/crate/tauri-plugin-frame/1.1.8>, <https://docs.rs/crate/tauri-plugin-snap-layout/1.0.5>
- <https://docs.rs/crate/slint_borderless_windows/0.1.0>, <https://docs.rs/crate/iced-window-chrome/0.1.0>

## Suite du 2026-12-31

Écrit pour les trois systèmes, sauf mention :

1. **Un seul type de choix pour les trois clics** (`HeaderClick`) : `system`, `maximize`, `minimize`, `lower`, `window_menu`, `none`. Le clic du milieu suit `action-middle-click-titlebar` du bureau. Sans action, il va à l'interface.
2. **`lower`** met la fenêtre sous les autres, sous Windows et X11. Sous Windows, les niveaux de `winit` le font, pour une fenêtre agrandie aussi. `caption_buttons` l'essaie sur une vraie fenêtre.
3. **Bords inactifs sous une liste ouverte** (14.3). Une bulle, qui laisse passer le pointeur, ne les arrête pas. Une surface qui reste ouverte non plus.
4. **Le doigt** presse un bouton et déplace la fenêtre. Le moteur déplace la fenêtre lui-même : le système ne prend pas ce geste d'un doigt. Sous X11, la place du doigt et celle de la fenêtre sont lues ensemble : le serveur annonce un déplacement après coup.
5. **De droite à gauche** : `SystemUi::say_runs_right_to_left` échange les deux bouts des boutons.
6. **`window_menu`** est dit par `system_ui.status` et `system_ui.header.get` : `system`, `absent` ou `unknown`. Wayland ne le dit pas.
7. **L'état du fil qui suit le bureau** est dit par `system_ui.status` (`desktop_follower`).
8. **Windows** : le moteur lit le temps du double-clic, la largeur des bords et le choix clair ou sombre.
9. **Les droits du projet** (`window.allow_*`) valent pour le cadre du système et pour notre en-tête. Une commande passe outre. Une fenêtre qui a une fenêtre parente n'est pas touchée. Le bouton qui quitte le plein écran reste. Une limite sous Linux : `winit` n'y retire aucun bouton du cadre du système. Le bouton de fermeture y reste sans effet ; ceux qui agrandissent et réduisent agissent encore.

### Dossier de l'`unsafe` de la main de la personne (Windows)

- **Cherché** : une voie sûre pour `GetDpiForWindow`, `GetSystemMetricsForDpi` et `GetDoubleClickTime`. `winit` 0.30.13 donne l'échelle, mais ni la largeur des bords ni le temps du double-clic. `winsafe` 0.0.29 est un paquet neuf, non accordé ; tirer la fenêtre de sa poignée y est aussi `unsafe`. `windows` 0.62.2, déjà dans le dépôt, marque chaque appel `unsafe`.
- **Choix** : quatre appels de lecture, dans `crates/t3dd_win32_bridge/src/pointer_hand.rs`. Aucun ne reçoit d'adresse. Windows vérifie le numéro de la fenêtre.
- **Sources**, lues le 2026-12-31 : <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsystemmetricsfordpi>, <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getdoubleclicktime>, <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getdpiforwindow>.

## Sources (macOS, API publiques seulement ; lues le 2026-12-22)

1. Déplacer : [`performDrag(with:)`](https://developer.apple.com/documentation/appkit/nswindow/performdrag(with:)). La vue passe l'appui au serveur de fenêtres, qui garde les espaces et l'ancrage. winit 0.30.13 l'appelle dans `drag_window`.
2. Agrandir : [`zoom(_:)`](https://developer.apple.com/documentation/appkit/nswindow/zoom(_:)). « The default frame nearly fills the current screen ».
3. Le réglage de la personne : [Réglages « Bureau et Dock »](https://support.apple.com/guide/mac-help/change-desktop-dock-settings-mchlp1119/mac), « Window title bar double-click action » (remplir, agrandir, réduire, rien).
4. Barre transparente : [`titlebarAppearsTransparent`](https://developer.apple.com/documentation/appkit/nswindow/titlebarappearstransparent), à employer avec le contenu sur toute la hauteur.
5. Droite à gauche : [`windowTitlebarLayoutDirection`](https://developer.apple.com/documentation/appkit/nswindow/windowtitlebarlayoutdirection). Le côté des boutons suit la langue du système ; le plan le lit sur leurs cadres.
6. Les boutons : [`standardWindowButton(_:)`](https://developer.apple.com/documentation/appkit/nswindow/standardwindowbutton(_:)). Ce sont ceux de la fenêtre : le lecteur d'écran, le clair et le sombre restent au système.

## Attend

- Question 12, répondue le 2026-12-24 : « Ceux de Windows (Recommandé) ». Windows dessine ses vrais boutons dans notre en-tête. Avec Vulkan, nous dessinons les boutons. La mesure demandée avant le code est remplacée par le choix du 2026-12-25 : écrire, avec un réglage. La mesure sur un vrai PC reste due.
- Question 19, répondue le 2026-12-24 : « Les nôtres (Recommandé) ». Sous Linux, nous dessinons les boutons, à l'ordre et à la place que règle le bureau.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Boutons de la fenêtre** | permettre fermer, agrandir, réduire et changer de taille | tous permis | projet | oui | rien : `window.allow_close`, `window.allow_minimize`, `window.allow_maximize`, `window.allow_resize` | spec 403 (issue 338) |

## Rapport

### Suite du 2026-12-31

- **Fautes vues rouges** sous Linux, sur des branches de mesure jamais fusionnées : 52967550040 et 52971385036. Neuf essais : `the_middle_button_asks_what_the_header_says`, `a_finger_presses_and_pulls_the_header`, `the_middle_button_does_what_the_desktop_says`, `an_edge_is_not_pulled_under_a_list`, `the_buttons_change_ends_from_right_to_left`, `a_button_the_project_refuses_is_neither_drawn_nor_asked`, `the_hand_of_the_person_is_read_of_the_system`, `a_finger_presses_a_button_and_pulls_the_window`, `the_look_and_the_menu_are_read_of_the_window`.
- **Non prouvé** : un vrai doigt, un vrai bureau de Linux, et la valeur lue sur un Windows réglé par une personne.

### Avant le 2026-12-31

**La part macOS est faite. La part Linux est écrite, avec les manques dits plus haut. La part Windows est écrite, avec ses manques** (« Ce qui n'est pas tenu sous Windows »).

| Critère de fin | Résultat (macOS) |
|----------------|------------------|
| 1. Essais nommés | verts ; dix fautes posées par la relecture ont fait rougir onze essais |
| 2. Aucune allocation au passage de la souris | tenu, par un essai |
| 3. Aucun `unsafe` neuf | tenu |
| 4. Windows | refus écrit ; Windows n'est pas compilé |
| 5. Passe en fenêtre vraie | verte, voir plus haut |

La relecture complète a fait trois tours. Elle a corrigé surtout :

- la sortie d'un plein écran exclusif, qui ne rendait pas l'écran ;
- une sortie perdue quand plusieurs demandes se suivent pendant l'animation ;
- le clic pris par l'en-tête alors que le pointeur est tenu par le jeu ;
- une ligne demandée juste après la création, refusée à tort ;
- un service gardé après l'arrêt du module, qui ne disait rien ;
- les états de la partie 16.17 qui manquaient à `system_ui.status`, et l'événement d'abandon.

### La mesure du retard des boutons de Windows (2026-12-25)

**Quand Windows assemble les fenêtres, les vrais boutons n'ajoutent aucun retard mesurable : +0,01 ms, pour un bruit de 0,98 ms.** Une image dure 15,6 ms sur la machine de l'essai (passage GitHub 51714959362, commit `ff940d6c9`). La fiche `bench/prep-boutons-windows/README.md` porte le tableau complet, la commande et les limites.

| Forme, comparée à la même fenêtre sans boutons | Fenêtre de 960 × 600 | Fenêtre qui couvre l'écran |
|---|---:|---:|
| Vrais boutons de Windows | +0,01 ms | +0,04 ms |
| Boutons dessinés par nous | +0,08 ms | -0,16 ms |

Tous ces écarts sont dans le bruit. L'essai vient d'une machine de GitHub, sans vraie carte ni vrai écran.

**Prouvé** :

- Windows dessine ses trois boutons dans notre en-tête, à travers un trou transparent de l'image. Une photo de l'écran le montre.
- Le banc les obtient avec une image posée par DirectComposition, à alpha prémultiplié.
- Ce chemin n'ajoute pas une image d'attente quand DWM, l'assembleur de Windows, compose l'écran.

**Pas prouvé** : le cas où la carte affiche la fenêtre sans passer par DWM. Une fenêtre opaque peut le faire si elle couvre l'écran, ou si la carte offre un plan matériel. Aucune page de Microsoft lue ne dit si une image transparente le peut aussi. Si elle ne le peut pas, la perte serait d'une image environ : 16,7 ms à 60 Hz, 6,9 ms à 144 Hz. C'est un calcul, pas une mesure.

**Reste dû** : lance le banc sur un vrai PC sous Windows. La marche est dans sa fiche. Si le retard est réel, la question 12 revient au mainteneur avec le chiffre, et le défaut de `system_ui.buttons.drawn_by` change.

**Vu pendant l'essai** :

- Windows choisit la taille de ses boutons : 146 × 30 pixels pour les trois, dans un en-tête de 40 pixels.
- Leur fond est à la couleur de Windows, blanc pendant l'essai. `DWMWA_CAPTION_COLOR` la change depuis Windows 11 (build 22000) ; cet effet n'est pas essayé.

### La relecture de la part Linux

La relecture porte sur la tête `3e39549aa`.

| Contrôle | Résultat |
|----------|----------|
| Passage GitHub 51755880831 | vert sous macOS et sous Linux ; `drawn_header` passe avec `xfwm4` puis avec `openbox` |
| Passage GitHub 51755880883 | tâche Windows verte ; le passage entier dit « annulé », car sa tâche macOS l'a été |
| Fautes posées | 17 vues rouges, dont 11 dans une vraie fenêtre (voir « L'essai en vraie fenêtre ») |

### La relecture de la part Windows

La relecture complète a pris deux tours. Elle porte sur le code de la tête `08447889f`.

| Contrôle | Résultat |
|----------|----------|
| Passages GitHub 51797338452 et 51797338053, avant la réunion de `develop` | verts sur les trois systèmes, vraies fenêtres X11 et Windows comprises |
| Passage GitHub 51801586547, sur la tête | vraie fenêtre Windows verte ; un seul essai rouge, étranger au lot (demande 393) |
| Fautes posées | 21 vues rouges |

### Ce qui reste

- Les manques de la part Windows (« Ce qui n'est pas tenu sous Windows »), et sa mesure due sur un vrai PC.
- Les manques de la part Linux (« Ce qui n'est pas tenu »).
- L'essai de l'éditeur sous Linux et sous Windows, dès qu'il s'y compile.

La ligne 405 du plan reste ouverte. Les quatre promesses des parties 14.3 et 14.8 qui manquaient sont écrites (« Suite du 2026-12-31 »).

