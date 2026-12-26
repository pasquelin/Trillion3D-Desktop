# 408 — `fenetre-bulles-systeme`

- **Famille** : P2
- **État** : EN COURS (part macOS écrite ; part Windows à écrire)
- **Ce que c'est** : le temps de la fenêtre pour le service « bulles (celles du système sous macOS et Windows, les nôtres sous Linux) » de `system_ui`

## Contenu, tiré de la présentation validée

Le texte est celui des parties 14.6, 14.8, 14.10, 14.12, 14.16 et 14.18 de la présentation (« les surfaces du système »). Pour le lire : `git show 6e98e0341^:docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/amendements/014-les-surfaces-du-systeme-dec-275.md`.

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
4. Sous Windows et Linux, tout compile. Le service refuse par `system_ui.unavailable`, et `system_ui.status` dit qui dessine.
5. La part Windows reste à écrire : le lot n'est pas fini avant elle.

## Précisions écrites par ce lot

1. **Aucun `unsafe` neuf.** 14.18 prévoyait un dossier pour FA9. La mesure confirme sa piste : `toolTip` de la vue suffit, et sa méthode est sûre dans `objc2-app-kit` 0.3.2. Aucune ligne n'est donc ajoutée aux crates-frontières.
2. **Le pont est `t3dd_metal_bridge`.** 14.12 nommait `t3dd_apple_bridge`, qui n'existe pas.
3. **Le contrat est `SystemUi::set_tip(window, rect_px, text)` et `clear_tip(window)`**, à la place d'un objet `SystemTips` à tenir. Une bulle par fenêtre suffit : une personne n'a qu'un pointeur. La fin de la fenêtre et l'arrêt du module retirent la bulle.
4. **Le service lit la place du pointeur**, à chaque tour de la boucle, tant qu'une bulle est demandée. Un programme qui garde pour lui les événements de ses fenêtres a donc ses bulles aussi. L'éditeur est dans ce cas.
5. **Un clic, la molette ou une touche mettent la bulle de côté** jusqu'à ce que le pointeur quitte le contrôle. C'est la règle de la bulle de l'éditeur.
6. **Le délai est celui du système** : environ 1,55 s sous macOS 26.7.3. Mesure du 2026-12-25, sur une machine de GitHub (`macos-26-arm64`), passage 51813444001 : 1,54 s, 1,56 s et 1,58 s entre la pose du texte, ou l'entrée du pointeur, et la bulle. Le programme de mesure est au commit `c806d8e2d` ; il n'est pas gardé dans ce lot. L'essai `window_tip` prouve la bulle, pas son délai. `controls.look.tooltip_delay_ms` ne règle que la bulle de l'éditeur. Pour régler le délai, on choisit `own`. L'aide des deux réglages le dit à la personne (REG-14).
7. **La capacité a trois réponses** dans `system_ui.status` : `system` sous macOS ; `interface` sous Linux, où le système n'a pas de bulle ; `blocked` sous Windows, qui a des bulles et dont la part est à écrire. Tout autre système répond comme Linux. Le mot suit celui des autres capacités. Le refus de `system_ui.tooltip.set` dit la raison : « part à écrire » ou « ce système n'a pas de bulle ». `TipPath::HERE` porte ce fait une seule fois ; l'éditeur le lit.
8. **Le défaut de `editor.tooltip.host` est `system` là où le moteur le sert** : macOS aujourd'hui. Windows garde `own` jusqu'à sa part : passer avant ôterait ses bulles à la personne.
9. **Module `system_ui` éteint : l'éditeur dessine sa bulle**, même avec `system`. Un débutant garde ses bulles sans rien régler. Il la dessine aussi dans une exécution sans personne (essai automatique, image demandée) : le système ne montre ses bulles que dans l'application au premier plan. Il la dessine enfin sur une fenêtre que le module `window` ne tient pas : chaque fenêtre garde ses bulles.
10. **Commandes** : `system_ui.tooltip.set`, `.clear` et `.list`. La liste dit le texte et l'état de chaque bulle : `waiting`, `given`, `put_away` ou `refused`.

## Ce qui reste

| Système | Reste |
|---------|-------|
| Windows | `TipDesk` par le contrôle de bulle du système (FW12), son dossier d'`unsafe`, et le défaut `system`. |
| Linux | Rien ici : la bulle est la nôtre (spec 409). |
| Wayland | Rien ici. La question 16 porte sur les listes et les petites fenêtres. Le mainteneur y a répondu le 2026-12-26 (spec 407). |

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

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
