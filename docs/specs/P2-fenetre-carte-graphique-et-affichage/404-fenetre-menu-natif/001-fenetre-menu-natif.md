# 404 — `fenetre-menu-natif`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le temps de la fenêtre pour le service « menus (la barre et le menu du clic droit du système, d'une seule table) » de `system_ui` (contenu écrit ci-dessous)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-menu-natif`
- **Contenu** : non dit dans le découpage ; écrit ci-dessous. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : menus (la barre et le menu du clic droit du système, d'une seule table).
- **Fichiers** : non dit dans le découpage ; écrit ci-dessous
- **Dépend de** : non dit dans le découpage ; écrit ci-dessous
- **Critère de fin** : non dit dans le découpage ; écrit ci-dessous
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Contenu, tiré de la présentation validée (part macOS)

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

| Partie | Ce que ce lot en fait sous macOS |
|--------|----------------------------------|
| 14.1 | Le service vit dans le module `system_ui`. Éteint, il ne coûte rien. |
| 14.4 | La barre de menus du système, faite par `muda`, sans `unsafe`. Les menus de l'application, « Fenêtre » et « Aide » vont aux places attendues du système. |
| 14.6 | Le menu du clic droit du système. Son chemin se dit `system` ou `absent`. Le choix arrive avec son origine. |
| 14.7 | Le menu ouvert tient le fil principal. Les images continuent. Ce temps est compté. |
| 14.8 | Commandes `system_ui.context_menu.create`, `.wait` et `.destroy`. `system_ui.status` dit le chemin de chaque menu. Là où rien n'est servi, `create` répond `absent` et sa raison. |
| 14.10 | L'ouverture d'un menu en un point d'une fenêtre passe par la crate de frontière. |

**Fichiers** : `crates/t3dd_system_ui/` (`src/menu.rs`, `src/menu_commands.rs`, `src/shell/line.rs`, `src/shell/menu/`, `src/test_support.rs`, `tests/system_menus.rs`, `tests/context_menu.rs`) ; `crates/t3dd_metal_bridge/src/system_menu.rs` ; `docs/help/en/gpu-and-display/system-menus.md` ; `tools/crates.tsv` et la carte des crates ; dans l'éditeur, la section des réglages seulement (`src/engine_settings.rs` et les deux listes de `tests/fixtures/`).

**Dépend de** : `fenetre-en-tete` (spec 403), fusionné : le module, sa ligne sur le fil principal.

**Essais nommés** (14.1 et 14.12) : `context_menu_keeps_presenting`, `menu_choice_arrives_as_a_record`, `menu_choice_carries_its_origin`, `system_ui_off_costs_nothing`.

## Critère de fin

1. Un menu du clic droit du système s'ouvre sous macOS (14.12). La barre de menus du système vient de la même table.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien et ne demande aucun réveil.
4. Aucun `unsafe` neuf.
5. Sous Windows et Linux, tout compile. Le service répond « non disponible » par son nom.
6. Une passe en fenêtre vraie ouvre un menu, le ferme et lit un choix, avec l'accord du mainteneur.

## Précisions écrites par ce lot

1. **Les contrats vivent dans `t3dd_system_ui`**, et non dans `t3dd_platform` (14.1). La boucle des fenêtres n'en lit aucun. `t3dd_platform` ne change pas.
2. **La table est plate.** Chaque ligne nomme le menu qui la porte (`under`). Elle sert la barre et le clic droit. Ses sortes : action, coche, trait, titre de groupe, menu, menu « Fenêtre », menu « Aide ».
3. **La table est donnée entière à chaque changement.** Les mêmes lignes dans le même ordre s'écrivent sur place : un menu ouvert ne se ferme pas. Une autre forme, ou un autre raccourci, refait la barre : `muda` ne retire jamais un raccourci d'une ligne déjà faite.
4. **La coche montrée est celle de la table.** Le système coche une ligne de lui-même au clic : le service remet la coche de la table.
5. **La barre d'avant revient** quand la table est retirée ou le module éteint. Si un autre propriétaire a mis la sienne entre-temps, elle reste. Une nouvelle table remontre alors la nôtre, et rend plus tard celle de ce propriétaire. AppKit garde un menu « Fenêtre » inscrit, même sans barre qui le montre : aucune voie publique ne l'en retire (mesuré, macOS 26.7, passage 51589297590).
6. **Un seul menu du clic droit à la fois.** Un nouveau ferme celui d'avant, dit « fermé sans choix ».
7. **Le choix arrive par deux voies** : une file bornée que lit l'interface (`next_menu_choice`), et un événement. L'anneau d'entrée du fil principal (`entrees-porte`) n'existe pas encore : le choix y passera quand il existera.
8. **L'origine** dit une personne ou une commande. Une commande choisit une ligne par `system_ui.menu.simulate`. Une ligne grisée est refusée, comme à une personne.
9. **Les images des lignes** se donnent en Rust seulement. Une commande ne les porte pas. Une image dont les pixels ne remplissent pas le carré est refusée.
10. **Le temps du fil principal** est dit par `system_ui.status` (`context_menu_held_ms`), et non par `window.main_busy_ms` (14.7) : cette mesure n'existe pas, et le module `window` appartient à un autre lot.
11. **Le réglage `system_ui.app_menu.layout`** (14.8) n'est pas déclaré : il ne sert que Windows et Linux, et viendra avec leur part.
12. **Aucun `unsafe` neuf.** `muda` ouvre un menu en un point par un appel `unsafe`. Le service reprend donc le menu à AppKit : il le pose comme barre, le relit, puis remet la barre d'avant, dans le même tour. AppKit l'ouvre ensuite par un appel sûr.
13. **Le menu reste sur l'écran** qui contient le point demandé : son coin est ramené dans la partie visible.
14. **Ouvre le menu au relâcher du bouton.** Le menu du système prend tous les gestes de la souris. Ouvert à l'appui, il garde le relâcher, et l'interface croit le bouton tenu.
15. **Après un menu, la boucle fait un tour de plus.** La bibliothèque des fenêtres perd les réveils envoyés pendant que le menu est ouvert.
16. **Limite : un seul lecteur des clics par processus.** `muda` donne tous les clics à un seul endroit. L'éditeur pose le sien : dans l'éditeur, les clics de ces menus vont chez lui jusqu'à la spec 358.
17. **Quatre réglages** : `system_ui.menu.rows_max`, `.answers_kept`, `.choices_max` et `.wait_max_ms`. L'éditeur les montre dans sa page « Général ».
18. **`context_menu_keeps_presenting` ne présente pas d'image** : la crate est sous le module `present`. Un fil y lit la fenêtre au rythme des images, et mesure l'attente la plus longue pendant que le menu est ouvert. L'image à l'écran se vérifie à l'œil, dans l'essai à la main du rapport.

## Sources (macOS, API publiques seulement ; lues le 2026-12-24)

1. Ouvrir un menu : [`popUp(positioning:at:in:)`](https://developer.apple.com/documentation/appkit/nsmenu/popup(positioning:at:in:)). Rend vrai quand une ligne est choisie, faux quand le menu est fermé sans choix.
2. Fermer un menu : [`cancelTracking()`](https://developer.apple.com/documentation/appkit/nsmenu/canceltracking()). « Dismisses the menu and ends all menu tracking ».
3. La barre : [`mainMenu`](https://developer.apple.com/documentation/appkit/nsapplication/mainmenu), que l'application lit et change.
4. La bibliothèque des menus : [`muda`](https://docs.rs/muda), version 0.21 déjà prise par le dépôt ; un seul lecteur des clics par processus.

## Choix du mainteneur

| Date | Question | Ses mots | Ce que cela fixe |
|------|----------|----------|------------------|
| 2026-12-24 | 13 : où va le menu de l'application sous Windows et Linux | « Icône à gauche (Recommandé) » | Choix (a). Une icône, à gauche de notre en-tête, ouvre le menu de fenêtre de Windows. Fichier, Édition… y sont ajoutés en sous-menus. Sous Linux : la barre du haut de l'écran sur KDE, notre propre menu sur GNOME. |
| 2026-12-24 | 19 : les surfaces du système sous Linux | « Les nôtres (Recommandé) » | Sous Linux, nous dessinons les menus du clic droit. |

Ce lot n'écrit aucun code pour Windows ni pour Linux. Sa ligne du plan reste ouverte pour cette part.

## Attend

- Question 13 : répondue le 2026-12-24 (voir « Choix du mainteneur »). La part Windows et Linux reste à écrire.
- Ce lot et `apple-pont-L1` et `win32-pont-L1` se partagent `src/shell/**` des deux ponts (`002-boucle-d-image` A14, selon le tableau des fichiers possédés).

## Rapport

**La part macOS est codée. Aucun menu ne s'est encore ouvert dans une vraie fenêtre.** Les parts Windows et Linux ne sont pas faites : le mainteneur a choisi leur forme le 2026-12-24 (« Choix du mainteneur »). Là, le service répond « non disponible » par son nom.

| Critère de fin | Résultat |
|----------------|----------|
| 1. Le menu du clic droit et la barre, d'une seule table | en partie : la barre et le menu sont faits et relus dans AppKit (`tests/system_menus.rs`) ; l'ouverture à l'écran n'est pas essayée |
| 2. Essais nommés, faute vue rouge | en partie : trois sur quatre ; `context_menu_keeps_presenting` est écrit, jamais lancé |
| 3. Rien au repos | tenu : `a_menu_at_rest_calls_nothing_and_allocates_nothing` |
| 4. Aucun `unsafe` neuf | tenu |
| 5. Windows et Linux | tenu : tout compile, essai `menus_answer_on_every_system` |
| 6. Passe en fenêtre vraie | non faite : elle attend l'accord du mainteneur |

**Contrôle par GitHub avant la relecture** (2026-12-24, tête `53cdc0eef`, `develop` compris) : Linux et macOS verts (passage 51547008726) ; Linux, macOS et Windows verts (passage 51547015447).

**Fautes vues rouges** (passages 51531873573 et 51547023893, branche jamais fusionnée) : les dix-huit essais neufs qui tournent sans fenêtre, et `system_ui_off_costs_nothing`, étendu aux menus. Les fautes des corrections de la relecture aussi, dans `tests/system_menus.rs` et les essais de la crate (passages 51568406029 et 51577724672). L'attente se prouve maintenant sans dépendre du rythme des fils, par `a_wait_ends_with_the_menu_and_says_pending_at_its_end` et `a_command_waits_until_the_menu_closes`. Le second est neuf et tourne sur tous les systèmes. `a_menu_of_the_right_click_is_awaited_by_a_command` garde le chemin complet, de la demande à la réponse.

**Ce que les essais ont fait corriger** : `muda` ne retire jamais un raccourci d'une ligne déjà faite. Un raccourci changé refait donc la barre.

**Ce que la relecture a fait corriger** :

- Un raccourci sans signe dans le système (`Meta+CapsLock`) refusait toute la barre. La ligne se montre maintenant sans raccourci.
- `app_menu_shown` restait vrai après l'arrêt, et pour une table demandée mais pas encore montrée.
- Avec `answers_kept` à 1, la réponse du menu d'avant se perdait.
- Un menu près du bord entre deux écrans changeait d'écran.
- Une image vide ou incomplète n'était pas refusée.
- La barre d'un autre propriétaire cachait nos tables suivantes. L'ancien menu « Aide » restait inscrit dans AppKit.
- Les essais d'attente ferment maintenant le menu seulement quand l'attente dort.

### L'essai à faire dans une vraie fenêtre

1. Sur un Mac avec un écran, lance `T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test context_menu`.
2. Ne touche ni la souris ni le clavier. Un menu s'ouvre une seconde, se ferme, puis un second s'ouvre et se ferme.
3. Lance ensuite un jeu qui prend `system_ui` et dont l'image bouge. Demande un menu par `system_ui.context_menu.create`.
4. Vérifie à l'œil que l'image bouge encore pendant que le menu est ouvert.
5. Choisis une ligne à la souris, puis une autre au clavier. Vérifie que `system_ui.context_menu.wait` rend la bonne ligne.
6. Ouvre un menu près du bord bas et du bord droit. Vérifie qu'il reste entier à l'écran.
7. Montre une barre par `system_ui.app_menu.set`. Vérifie « Fenêtre », « Aide », un raccourci et une coche, puis rends la barre.
8. Grise un menu dont une ligne active a un raccourci. Vérifie que ce raccourci ne choisit rien.
9. Avec deux écrans, pose la fenêtre à cheval. Vérifie que le menu s'ouvre sous le pointeur, de chaque côté.

**Reste** : la passe en fenêtre vraie ; les parts Windows et Linux, à écrire selon « Choix du mainteneur » ; l'emploi par l'éditeur (spec 358).
