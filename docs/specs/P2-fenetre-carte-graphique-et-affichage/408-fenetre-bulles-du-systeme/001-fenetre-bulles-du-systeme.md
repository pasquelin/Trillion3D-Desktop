# 408 — `fenetre-bulles-systeme`

- **Famille** : P2
- **État** : EN COURS. Les parts macOS et Windows sont écrites. Reste l'essai devant une personne.
- **Ce que c'est** : le temps de la fenêtre pour le service « bulles (celles du système sous macOS et Windows, les nôtres sous Linux) » de `system_ui`

## Contenu, tiré de la présentation validée

Le texte est celui des parties 14.6, 14.8, 14.10, 14.12, 14.16 et 14.18 de la présentation (« les surfaces du système »). Pour le lire : `git show 6e98e0341^:l'ancien texte `014-les-surfaces-du-systeme-dec-275` (archive)`.

| Partie | Ce que ce lot tient |
|--------|---------------------|
| 14.6 | La bulle d'aide est celle du système sous macOS et Windows, et la nôtre sous Linux (question 19). |
| 14.8 | `system_ui.status` dit la capacité `[tooltip]` : le chemin pris, ou bloquée et sa raison (précision 7). |
| 14.10 | Une bulle a un rectangle et un texte. Le texte est copié avant l'appel. Une seule fin rend tout. |
| 14.12 | Une bulle du système se pose et se retire sous macOS, à la place de la nôtre, sans fuite. |
| 14.16 | La capacité est à `system_ui`. Le choix (`editor.tooltip.host`) et le contenu sont à l'interface. |
| 14.18 | La piste à essayer d'abord : une seule bulle par vue, changée quand le survol change. |
| Spec de l'éditeur | Le défaut de `editor.tooltip.host` passe de `own` à `system` sous macOS et Windows. La bulle du compteur, qui a des courbes, reste la nôtre. |

**Limite avec les lots voisins.** La bulle dessinée par l'interface est une surface de la spec 407. La spec 409 en porte le dessin. Ce lot n'écrit pas de seconde bulle : l'éditeur garde un seul composant, qui dit sur quel contrôle et avec quels mots.

**Fichiers** : `crates/t3dd_metal_bridge/src/system_tip.rs` (F41) ; `crates/t3dd_system_ui/` (`src/tip.rs`, `src/tip_commands.rs`, `src/shell/tips/`, `tests/window_tip.rs`) ; `crates/t3dd_editor/` (`src/app/system_tip.rs`, `src/settings.rs`, `src/config.rs`) ; `crates/t3dd_controls/src/widgets/tooltip.rs` ; `docs/help/en/gpu-and-display/system-tooltips.md`.

**Dépend de** : `fenetre-surfaces` (spec 407).

**Essais nommés** (14.12) : `system_tip_follows_its_rect`, `system_tip_released_with_its_window`.

## Critère de fin

1. Sous macOS, une bulle du système se pose et se retire, à la place de la nôtre, sans fuite.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Sans bulle demandée, le service n'appelle pas le système, n'alloue rien et ne demande aucun réveil.
4. Sous Linux, tout compile. Le service refuse par `system_ui.unavailable`, et `system_ui.status` dit qui dessine.
5. Sous Windows, le système dessine la bulle (2026-12-31).

## Précisions écrites par ce lot

1. **Aucun `unsafe` neuf.** 14.18 prévoyait un dossier pour FA9. La mesure confirme sa piste : `toolTip` de la vue suffit, et sa méthode est sûre dans `objc2-app-kit` 0.3.2. Aucune ligne n'est donc ajoutée aux crates-frontières.
2. **Le pont est `t3dd_metal_bridge`.** 14.12 nommait `t3dd_apple_bridge`, qui n'existe pas.
3. **Le contrat est `SystemUi::set_tip(window, rect_px, text)` et `clear_tip(window)`**, à la place d'un objet `SystemTips` à tenir. Une bulle par fenêtre suffit : une personne n'a qu'un pointeur. La fin de la fenêtre et l'arrêt du module retirent la bulle.
4. **Le service lit la place du pointeur**, à chaque tour de la boucle, tant qu'une bulle est demandée. Un programme qui garde pour lui les événements de ses fenêtres a donc ses bulles aussi. L'éditeur est dans ce cas.
5. **Un clic, la molette ou une touche mettent la bulle de côté** jusqu'à ce que le pointeur quitte le contrôle. C'est la règle de la bulle de l'éditeur.
6. **Le délai est celui du système** : environ 1,55 s sous macOS 26.7.3. Mesure du 2026-12-25, sur une machine de GitHub (`macos-26-arm64`), passage 51813444001 : 1,54 s, 1,56 s et 1,58 s entre la pose du texte, ou l'entrée du pointeur, et la bulle. Le programme de mesure est au commit `c806d8e2d` ; il n'est pas gardé dans ce lot. L'essai `window_tip` prouve la bulle, pas son délai. `controls.look.tooltip_delay_ms` ne règle que la bulle de l'éditeur. Pour régler le délai, on choisit `own`. L'aide des deux réglages le dit à la personne (REG-14).
7. **La capacité a deux réponses** dans `system_ui.status` : `system` sous macOS et Windows ; `interface` ailleurs, où le système n'a pas de bulle. `blocked` a disparu avec la part Windows. `TipPath::HERE` porte cette réponse pour l'éditeur.
8. **Le défaut de `editor.tooltip.host` est `system` là où le moteur le sert** : macOS et Windows.
9. **Module `system_ui` éteint : l'éditeur dessine sa bulle**, même avec `system`. Un débutant garde ses bulles sans rien régler. Il la dessine aussi dans une exécution sans personne (essai automatique, image demandée) : le système ne montre ses bulles que dans l'application au premier plan. Il la dessine enfin sur une fenêtre que le module `window` ne tient pas : chaque fenêtre garde ses bulles.
10. **Commandes** : `system_ui.tooltip.set`, `.clear` et `.list`. La liste dit le texte et l'état de chaque bulle : `waiting`, `given`, `put_away` ou `refused`.
11. **Une bulle redemandée dès que l'ancienne part** (2026-12-31). AppKit perd parfois un texte posé quelques millisecondes après le retrait du précédent. Ni un mouvement du pointeur ni d'autres mots ne ramènent cette bulle. Mesure sur une machine de GitHub, 30 essais par délai : 22 bulles perdues au tour suivant, 6 après 2 ms, 1 après 5 ms, 0 dès 10 ms. Le pont pose donc le texte, le retire et le repose dans le même tour : aucune perte sur 30 essais après 2 ms. Aucun délai n'est ajouté. L'essai `window_tip` redemande la bulle quinze fois de suite.

## Ce qui reste

| Système | Reste |
|---------|-------|
| Windows | L'essai devant une personne : la place, l'aspect et le délai de la bulle. |
| Linux | Rien ici : la bulle est la nôtre (spec 409). |
| Wayland | Rien ici. La question 16 porte sur les listes et les petites fenêtres. Le mainteneur y a répondu le 2026-12-26 (spec 407). |

## Part Windows (2026-12-31)

- **W1.** Le module crée le contrôle de bulle du système (`tooltips_class32`) à la première bulle d'une fenêtre. Il le détruit quand la bulle est reprise. Il y a une bulle au plus par fenêtre.
- **W2.** L'outil de la bulle est la fenêtre entière. Le module commun sait déjà quelle part est sous le pointeur, et reprend la bulle quand il la quitte.
- **W3.** Windows attend un mouvement avant de compter son délai. Le module lui redit donc la place du pointeur une fois, dès la pose.
- **W4.** Sans largeur, Windows écrit tout le texte sur une ligne. La largeur est au plus le quart de l'écran.
- **W5.** Windows choisit l'aspect, la place et le délai. Aucun réglage du moteur ne les change.
- **W6.** Le module ne regarde pas le pointeur quand une autre fenêtre est entre les deux.

### Dossier de l'`unsafe` des bulles de Windows

1. **Cherché** (web et paquets, 2026-12-31) : une bulle du système sans `unsafe` chez nous.

| Piste | Pourquoi elle ne convient pas |
|-------|-------------------------------|
| `winit` 0.30.13 | aucune bulle d'aide |
| `native-windows-gui` 1.0.13 | sa bulle vit avec sa propre boucle et ses contrôles ; dernière version en septembre 2022 |
| `winsafe` 0.0.29 | paquet neuf, non accordé ; tirer la fenêtre de sa poignée y est `unsafe` |
| Nos surfaces (spec 407) | sûres, mais ce n'est pas la bulle du système : promesse 14.6 |
| `windows` 0.62.2, déjà dans le dépôt | chaque appel y est `unsafe`. C'est la voie prise |

2. **Ce que l'`unsafe` enveloppe**, dans `crates/t3dd_win32_bridge/src/system_tip.rs` : la création et la destruction du contrôle, ses messages, la place du pointeur et la fenêtre sous lui.
3. **Les garde-fous** : `SystemTip` reste sur le fil de sa fenêtre. Il détruit son contrôle en sortant. Windows copie le texte pendant l'appel. La taille de la structure s'arrête avant son dernier champ : la version des contrôles sans manifeste refuse la taille entière.
4. **Sources**, lues le 2026-12-31 : <https://learn.microsoft.com/en-us/windows/win32/controls/tooltip-controls>, <https://learn.microsoft.com/en-us/windows/win32/api/commctrl/ns-commctrl-tttoolinfow>, <https://learn.microsoft.com/en-us/windows/win32/controls/ttm-relayevent>, <https://learn.microsoft.com/en-us/windows/win32/controls/ttm-setmaxtipwidth>, <https://docs.rs/native-windows-gui/latest/native_windows_gui/struct.Tooltip.html>.

## Sources (macOS, API publiques seulement)

Les signatures ont été lues dans le paquet `objc2-app-kit` 0.3.2 du dépôt.

1. Le texte de la bulle d'une vue : [`toolTip`](https://developer.apple.com/documentation/appkit/nsview/tooltip). La page a été lue : « nil » retire la bulle.
2. La place du pointeur : [`mouseLocationOutsideOfEventStream`](https://developer.apple.com/documentation/appkit/nswindow/mouselocationoutsideofeventstream).

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-bulles-systeme`
- **Contenu** : non dit dans le découpage ; voir plus haut. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : bulles (celles du système sous macOS et Windows, les nôtres sous Linux).
- **Fichiers** : non dit dans le découpage
- **Dépend de** : non dit dans le découpage
- **Critère de fin** : non dit dans le découpage
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Attend

- Aucune question propre : la question des bulles d'aide est posée une seule fois, par la spec de l'interface (sa question 14) ; la réponse du mainteneur du 2026-12-03 est citée par le découpage de l'éditeur (le défaut d'`editor.tooltip.host` passe de `own` à `system` sous macOS et Windows).
- Question 19, répondue le 2026-12-24 : « Les nôtres (Recommandé) ». Sous Linux, nous dessinons les bulles, chacune dans une petite fenêtre à part.

## Rapport

- **Part Windows**, essayée avec une vraie fenêtre : `window_tip` lit la bulle montrée, change son texte et la reprend. La faute posée (le contrôle n'écoute pas la fenêtre) la rend rouge : 52967588136, branche de mesure jamais fusionnée.
- **Part macOS** : `window_tip` était rouge, « the system shows the bubble again ». Cause et correction : précision 11.
- **Non prouvé** : ce que voit une personne, sous macOS et sous Windows.
- **Relecture complète et conformité** : (à écrire à la fusion)
