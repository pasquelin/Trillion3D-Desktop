# 406 — `fenetre-boites-fichiers`

- **Famille** : P2
- **État** : PAS FAIT ; la part macOS est faite (fusionnée le 2026-12-24) ; la part Linux est faite (2026-12-25) ; la part Windows est écrite et relue, et les écarts de sa conformité sont corrigés
- **Ce que c'est** : le temps de la fenêtre pour le service « boîtes de fichiers » de `system_ui` (contenu écrit ci-dessous)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-boites-fichiers`
- **Contenu** : non dit dans le découpage ; écrit ci-dessous. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : boîtes de fichiers.
- **Fichiers** : non dit dans le découpage ; écrit ci-dessous
- **Dépend de** : non dit dans le découpage ; écrit ci-dessous
- **Critère de fin** : non dit dans le découpage ; écrit ci-dessous
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Choix du mainteneur

Choisi par questionnaire, le 2026-12-24.

1. **Les boîtes natives du système, sans `rfd` sous macOS.** Question posée : pour les alertes et les boîtes « Ouvrir / Enregistrer » de macOS, appeler directement macOS (AppKit), sans la bibliothèque `rfd` ? Réponse, mot pour mot : « 1 mais pas uniquement pour mac faut tout gerer comme OS mais l'option native oui 1 ».
   - Sous macOS, le moteur appelle directement le système.
   - Windows et Linux sont à servir aussi, chacun avec ses boîtes natives (voir « La part Linux » et « La part Windows »).
2. **Les bibliothèques `ashpd` et `zbus` sous Linux : « Oui, les deux (Recommandé) ».** Condition : le contrôle des licences passe, pour elles et pour ce qu'elles tirent. Elles demandent au bureau ses vraies boîtes de fichiers : sous Linux, le moteur ne montre pas la sienne.
3. **Pour nommer ces demandes en Rust : « Il ajoute system_ui ».** Choisi le 2026-12-25. Un jeu ajoute le module `system_ui`.

## Contenu, tiré de la présentation validée

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

| Partie | Ce que ce lot en fait |
|--------|------------------------|
| 14.1 | Le service vit dans le module `system_ui`. Éteint, il ne coûte rien. |
| 14.6 | macOS : la boîte du système pour ouvrir, enregistrer ou choisir un dossier, en feuille de la fenêtre. Windows : la boîte du système, au-dessus de la fenêtre. Linux : la boîte du portail du bureau, sinon celle de `zenity`. Ailleurs : `blocked`, avec sa raison. Le moteur ne dessine jamais la sienne. |
| 14.7 | Une boîte ouverte ne tient pas le fil principal. Sous Windows et sous Linux, un fil à elle la tient ou l'attend (précisions 16 et W2). Une seule par fenêtre, les autres en file bornée. |
| 14.8 | Commandes `system_ui.file_dialog.create`, `.wait` et `.destroy` ; leurs deux événements ; `system_ui.status` dit le chemin pris. |
| 14.16 | Chaque réponse porte son origine. |

**Fichiers** : `crates/t3dd_system_ui/` (`src/file_dialog.rs`, `src/file_dialog_commands.rs`, `src/test_support.rs`, `src/asked.rs`, `src/bus.rs`, `src/settings.rs`, `src/module.rs`, `src/module_tests.rs`, `src/commands.rs`, `src/lib.rs`, `src/shell/sheet.rs`, `src/shell/door.rs`, `src/shell/appkit.rs`, `src/shell/file_dialog/`, `tests/system_file_dialogs.rs`, `tests/window_file_dialog.rs`) ; `crates/t3dd_metal_bridge/src/system_sheet.rs` ; `docs/help/en/gpu-and-display/system-file-dialogs.md` et `system-alerts.md` (les réglages communs) ; `tools/crates.tsv`, la carte des crates et `tools/frontieres-autorisees.txt` ; `crates/t3dd_editor/src/engine_settings.rs` (l'éditeur suit les réglages communs aux boîtes, page « Général ») et `crates/t3dd_editor/tests/fixtures/declared-names.txt` ; dans `crates/t3dd_platform/src/`, `header.rs` et `pump.rs` (la ligne du module apprend la fin de chaque fenêtre, même à en-tête du système, et sait si une fenêtre demandée n'est pas encore faite : une feuille part ainsi avant sa fenêtre), et `conformance.rs` (l'essai de cette fin) ; pour Windows, `crates/t3dd_win32_bridge/src/system_file_box.rs`, `box_thread.rs`, `box_owner.rs` et `system_alert.rs`, `crates/t3dd_system_ui/src/shell/win32.rs`, `tests/common/user32.rs`, `tests/window_alert.rs`, et `.github/workflows/lot.yml` (l'essai en vraie fenêtre). Part Linux : `src/shell/file_dialog/desktop/` (le portail, `zenity`), dont `look.rs` (le regard sur le bureau), `src/sleeper.rs` (ce qui réveille un fil en attente du bureau), `tests/desktop_file_dialog.rs`, et `HeaderWindow::keep_alive` dans `crates/t3dd_platform/src/header.rs`.

**Dépend de** : `fenetre-alertes-notifications` (spec 405) : les réglages communs, la ligne du fil principal, la file des demandes.

**Essais nommés** (14.7 et 14.12) : `file_dialog_never_blocks_the_main_loop`, `file_dialog_answer_carries_its_origin`.

## Critère de fin

1. Une boîte de fichiers du système s'ouvre en feuille sous macOS (14.12), pour chacune des trois sortes.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien et ne demande aucun réveil.
4. Aucun `unsafe` neuf sous macOS. Sous Windows, chaque `unsafe` est dans la crate-frontière, avec son dossier.
5. Là où aucune boîte n'est servie, tout compile. Le service répond `blocked` et sa raison.
6. Sous Linux, la boîte du bureau s'ouvre pour chacune des trois sortes, sur une fenêtre X11 et sur une fenêtre Wayland. Chaque fin sans choix dit son nom (précision 20).
7. Sous Windows, la boîte du système s'ouvre au-dessus d'une vraie fenêtre, pour chacune des trois sortes. Une personne choisit, abandonne ; une commande ferme.

## Précisions écrites par ce lot

1. **La boîte est faite par AppKit, sans `rfd`** (14.6 nommait `rfd` ; choix du mainteneur ci-dessus). `rfd` 0.18 ne sait pas fermer une boîte par une commande, ce que 14.8 exige. Les appels sont tous sûrs : aucun `unsafe` neuf.
2. **Une ligne de plus dans les dépendances** : `objc2-uniform-type-identifiers` 0.3.2, qui nomme les sortes de fichiers permises. `rfd` la tire déjà : aucun paquet neuf à télécharger. Licence : Zlib, Apache-2.0 ou MIT.
3. **La file des demandes et la ligne des feuilles servent les alertes et les boîtes de fichiers** (`src/asked.rs`, `src/shell/sheet.rs`), écrites une fois. Les types publics et les commandes des alertes ne changent pas.
4. **Les contrats vivent dans `t3dd_system_ui`**, et non dans `t3dd_platform` (14.1), comme ceux des alertes.
5. **`kind` vaut `open`, `save` ou `folder`.** `many` permet plusieurs fichiers, avec `open` seulement. Sans aucun champ, la commande demande un fichier à ouvrir.
6. **Aucune commande ne choisit un fichier.** Une commande demande une boîte, la lit, l'attend ou la ferme. Des chemins viennent toujours d'une personne. Une IA qui connaît le chemin le donne à la commande qui ouvre ou enregistre, sans boîte.
7. **La boîte ne lit et n'écrit aucun fichier.** Le système demande lui-même l'accord de la personne avant de prendre le nom d'un fichier qui existe.
8. **`system_ui.file_dialog.list`** s'ajoute à la table de 14.8, comme pour les alertes : une IA lit ainsi ce qui attend une personne (PIL-4). Elle rend aussi le premier dossier (`start_dir`) et le premier nom (`name`).
9. **`blocked` ne crée aucune demande.** Le moteur ne dessine pas de boîte à la place : rien ne répondrait. En Rust, `open_file_dialog` rend alors `system_ui.unavailable`, ou `system_ui.file_dialog.no_desktop_box` sur un bureau Linux sans boîte (précision 21).
10. **Une boîte que le système ne peut pas montrer** (aucune fenêtre du système) est annulée, avec l'origine « système ». Elle n'attend jamais sans fin. Une boîte que le système retire lui-même reçoit la même réponse : seuls ses deux boutons disent « une personne ».
11. **Le titre s'écrit dans le message de la boîte** : une feuille de macOS n'a pas de barre de titre.
12. **Les filtres s'additionnent sous macOS** : la boîte grise les autres fichiers, et ne montre pas le nom d'un filtre. macOS lit une extension comme un type de fichier : `jpg` accepte aussi `jpeg`.
13. **Les réglages sont ceux des alertes** (`system_ui.os_dialog.*`). Leurs bornes comptent les alertes et les boîtes de fichiers à part.
14. **Une boîte attend la fin d'une alerte de la même fenêtre** : elle s'essaie de nouveau toutes les `look_every_ms`. La boucle ne se réveille pour cela que pendant cette attente.
15. **La réponse se lit par le numéro de la demande** (`SystemUi::file_dialog`), et un événement la dit. L'anneau de texte de l'interface (`FilesChosen`, 14.6) n'existe pas encore : les chemins y passeront quand il existera.

### La part Linux

16. **Une boîte, un fil, une connexion au bureau.** Le fil principal lance la boîte et la ferme. Il ne l'attend jamais. Le fil de la boîte dort jusqu'à la réponse, puis finit. Il garde la fenêtre en vie pendant ce temps, car le bureau lit son identifiant. La fenêtre de `winit` 0.30.13 garde elle-même la connexion à l'écran, sous Wayland aussi (`WindowState::connection`) : le moteur peut s'arrêter pendant la demande. L'essai sur une vraie fenêtre nomme donc la fenêtre après la fin de la boucle.
17. **L'ordre : le portail, puis `zenity`.** Le réglage `system_ui.os_dialog.linux_file_box` vaut `auto` (cet ordre), `portal` ou `zenity`. Le moteur passe au second seulement si le premier n'a montré aucune boîte. Une boîte déjà montrée n'est jamais demandée deux fois.
18. **Le portail a un délai pour chaque question avant la boîte** : `system_ui.os_dialog.portal_answer_ms`, 5 000 ms par défaut. La personne a ensuite tout son temps. Le même délai borne la connexion au bus : `zbus` ne borne que les questions. Un bus muet rend donc `portal_silent`. Un fil de `zbus` lit le bus, un seul pour toutes les boîtes ouvertes.
19. **Fermer une boîte du portail, c'est quitter le bus.** `ashpd` 0.14.3 ne donne la demande, et son appel `Close`, qu'après la réponse de la personne. Le portail retire les boîtes d'un programme qui quitte le bus : chaque boîte a donc sa connexion. Une boîte de `zenity` se ferme par la fin de son programme et de tout ce qu'il a lancé : `zenity` est parfois un script qui lance le vrai programme. `rustix`, déjà dans le dépôt, finit ce groupe : aucun paquet neuf.
20. **Chaque fin a son nom**, dans le champ `reason` de `system_ui.file_dialog.wait` :

    | Cas | Origine | `reason` |
    |-----|---------|----------|
    | La personne ferme la boîte | personne | aucune |
    | Une commande ferme la boîte | commande | aucune |
    | La fenêtre se ferme, ou le module s'éteint | système | aucune |
    | Ni portail, ni `zenity`, vu seulement à la demande | système | `system_ui.file_dialog.no_desktop_box` |
    | Le portail ne répond pas à temps | système | `system_ui.file_dialog.portal_silent` |
    | Le portail refuse, ou rend autre chose qu'un chemin | système | `system_ui.file_dialog.portal_refused` |
    | Le portail finit la boîte sans le dire, ou s'arrête | système | `system_ui.file_dialog.portal_ended` |
    | `zenity` échoue | système | `system_ui.file_dialog.zenity_failed` |
    | Un nom choisi n'est pas un texte : la commande ne le rend pas, l'API Rust si | personne | `system_ui.file_dialog.path_not_text` |
    | Le fil de la boîte ne peut pas partir | système | `system_ui.file_dialog.not_started` |

21. **Un fil court regarde le bureau au départ du module**, puis finit. Il demande au bus si un portail tourne ou peut partir, sans le lancer. Il cherche aussi le programme `zenity`. Le fil principal n'attend rien.
    - **Ni portail, ni `zenity`** : `create` répond `blocked` et sa raison, comme 14.8 le promet. Aucune demande ne part. `system_ui.status` le dit aussi (`file_dialog`, `file_dialog_reason`). Le réglage `linux_file_box` compte : `portal` seul ne regarde que le portail.
    - **Un refus fait regarder de nouveau.** Une boîte installée entre-temps sert donc à la demande suivante.
    - **`system` ne promet pas la voie.** Avant la fin du premier regard, `create` répond `system`. Un portail peut aussi être là sans boîte de fichiers : seule la demande le montre. La boîte est alors annulée, avec sa raison (précision 20).
    - **Chaque demande dit sa voie** : `way` vaut `portal` ou `zenity` dans `.wait` et `.list`. C'est la dernière voie essayée. `system_ui.status` dit celle de la dernière boîte (`file_dialog_way`). `create` ne peut pas la dire : le portail peut encore refuser.
22. **La fenêtre parente** se nomme par son numéro sous X11, et par un nom que Wayland donne (`xdg-foreign`). Si le bureau ne sait pas la nommer, la boîte s'ouvre sans parente. `zenity` ne reçoit de parente que sous X11 ; sa version 4 l'ignore.
23. **Un dossier demande la version 3 du portail.** Un portail plus ancien ferait choisir un fichier : le moteur passe alors à `zenity`.
24. **Les filtres se choisissent un à la fois sous Linux**, par leur nom. Une extension vaut en minuscules et en majuscules. Un filtre sans nom prend ses extensions pour nom (`*.png, *.jpg`) : le portail refuse un nom vide.
25. **Le nom `zenity` n'est pas un réglage** : une commande qui l'écrirait lancerait n'importe quel programme. Le système le trouve comme tout programme de la personne.
26. **`ashpd` gardé à côté de `zbus`.** Il accepte la version 6.10.0 déjà là, avec le même moteur d'attente, sans `tokio`. Il ajoute un seul paquet (MIT, 136 Ko). L'appel direct suffirait sous X11. Sous Wayland, il demanderait un `unsafe` à nous pour nommer la fenêtre.

### La part Windows

- **W1. La boîte est celle du système (`IFileDialog`), sans `rfd`** (14.6 nommait `rfd`). `rfd` 0.18 rend la même réponse vide pour un abandon et pour un échec du système : l'origine de la réponse serait fausse (14.16). Le dossier est plus bas.
- **W2. Un fil `t3dd-os-dialog` par boîte montrée**, comme une alerte, par le même code (`src/shell/win32.rs`). Le fil principal lance la boîte et la ferme. Il ne l'attend jamais. Le fil dessine la boîte et liste les dossiers. Il dort entre deux gestes de la personne, et finit à la réponse. Sa classe est `system_ui.os_dialog_class` : `prompt`, la priorité normale de Windows, car une personne attend ce travail (spec 405, précision 34 : la partie validée écrivait `background`). Sa pile est `system_ui.os_dialog.stack_bytes` : 1 Mio, celle que Windows donne à un programme qui n'en demande pas. Les ajouts des autres programmes (nuage, archives, aperçus) tournent sur ce fil. Une pile qui déborde arrête le programme : le réglage ne descend pas sous 1 Mio. Les alertes suivent le même réglage.
- **W3. Une boîte à la fois par fenêtre, alertes comprises.** La suivante attend que la précédente ait rendu la fenêtre. Elle s'essaie de nouveau toutes les `look_every_ms` (précision 14).
- **W4. Windows ferme une boîte sur une commande.** 14.8 le croyait impossible, et prévoyait le refus `system_ui.os_box_not_closable`. Le message des alertes, `WM_QUIT`, ferme aussi une boîte de fichiers. Il ferme même la question « remplacer le fichier ? » ouverte au-dessus. Mesuré sur la machine Windows de GitHub. `system_ui.file_dialog.destroy` fait donc la même chose sur chaque système servi. Le refus n'a aucun cas : le code ne l'écrit pas. Il reviendra si un système servi ne sait pas fermer une boîte.
- **W5. La fenêtre qui se ferme et le module qui s'éteint ferment la boîte** par la même voie. La réponse porte l'origine « système ».
- **W6. L'origine dit la vérité.** Le bouton qui choisit, « Annuler », Échap et la croix disent « une personne ». Un échec du système dit « système ». Un chemin que Windows ne sait pas rendre est un échec, jamais un choix à moitié.
- **W7. Des fichiers et des dossiers du disque seulement** : la boîte ne laisse pas choisir un lieu sans chemin, comme « Ce PC ». Le dossier de travail du programme ne change pas : c'est le défaut de Windows, et un essai le lit dans les options de la boîte.
- **W8. Les filtres se choisissent un à la fois**, par leur nom. Un filtre sans nom montre ses fichiers (`*.png;*.jpg`). Sans filtre, la boîte montre tous les fichiers, sans liste.
- **W9. Un nom écrit sans extension prend celle du filtre choisi**, pour enregistrer seulement.
- **W10. Le premier dossier passe avant le dernier de la personne.** Un dossier qui n'existe pas est laissé de côté. Un chemin écrit avec `/`, ou commencé par `\\?\` (`canonicalize`), est récrit : la boîte le refuserait.
- **W11. Le titre va dans la barre de titre.** Les mots des boutons sont ceux du système, dans la langue de la personne.
- **W12. La commande `list` rend toujours la demande entière** (précision 8), et `status` dit `system` sous Windows.
- **W13. Un premier dossier sur un ordinateur muet retarde la boîte.** Windows cherche ce dossier avant de montrer la boîte, et rien n'arrête cette recherche. Mesuré sur la machine Windows de GitHub : 21 s, puis 10 s (51867752705). La demande se lit déjà `open`. Une commande, la fenêtre ou le module la ferment sans attendre. La fin du programme n'attend pas non plus. Mais une autre boîte ou une alerte de la même fenêtre attend la fin de cette recherche. Le module éteint puis rallumé pendant cette recherche peut être refusé (`module.earlier_thread_alive`) : demande-le de nouveau.
- **W14. Aucune voie à dire.** Windows et macOS ont une seule façon de montrer une boîte : `way` y est absent, comme `file_dialog_way`. Un échec de Windows dit « système », sans `reason`.

## Dossier de l'`unsafe` des boîtes de Windows

1. **Recherche, le 2026-12-25.** Mots cherchés : « IFileDialog close from another thread », « IFileDialog::Close WM_QUIT PostThreadMessage », « Rust crate safe IFileOpenDialog ». Sources : liste plus bas.
2. **Pourquoi rien ne convient.**

   | Voie | Pourquoi elle ne suffit pas |
   |------|------------------------------|
   | `rfd` 0.18, déjà dans le dépôt | Voie sûre, et la fermeture par `WM_QUIT` lui irait. Mais son source rend `None` pour un abandon et pour tout échec. Pour plusieurs fichiers, il remplace les options du système : la boîte n'exige plus que les fichiers existent. Il ne demande pas un lieu du disque. Sans filtre, il écrit « All Files », en anglais. |
   | `winsafe` | Boîte sûre, erreurs dites. Paquet neuf, non accordé, et seconde écriture des liaisons de Windows. |
   | `wfd`, `rustydialogs`, `native-dialog` | Paquets neufs, non accordés. Les pages lues ne montrent aucune fermeture. |
   | `Windows.Storage.Pickers`, projection sûre de `windows` | Ne prend ni dossier par son chemin, ni titre. Lui donner sa fenêtre demande un appel `unsafe`. |
   | `windows` 0.62.2, déjà dans le dépôt | Chaque appel de la boîte y est `unsafe`. C'est la voie prise. |

3. **Fermer la boîte.** `IFileDialog::Close` s'appelle depuis la boîte elle-même (source W2). Chromium envoie `WM_CLOSE` à la fenêtre de la boîte (source W3). Firefox a renoncé : une question ouverte au-dessus ne s'y ferme pas (source W4). `WM_QUIT` passe d'une boucle à l'autre (source 11 de la spec 405) : il ferme la question, puis la boîte. Aucun `unsafe` neuf pour cela : le code des alertes sert (`box_thread.rs`).
4. **Les appels**, dans `crates/t3dd_win32_bridge/src/system_file_box.rs`, un par bloc :

   | Appel | Ce qui le rend juste |
   |-------|-----------------------|
   | `CoInitializeEx`, `CoUninitialize` | Un type entre et sort, sur le même fil : il ne change pas de fil. Une entrée réussie a une seule sortie. Les objets de la boîte finissent avant elle. |
   | `CoCreateInstance` | Le fil est entré. La classe est celle du système ; l'objet est de la sorte demandée, ou l'appel échoue. |
   | `GetOptions`, `SetOptions`, `SetTitle`, `SetFileTypes`, `SetDefaultExtension`, `SetFileName`, `SetFolder` | L'objet vit, sur le fil qui l'a fait. Chaque texte finit par un zéro et vit pendant l'appel, qui le copie. |
   | `SHCreateItemFromParsingName` | Le texte finit par un zéro et vit pendant l'appel. |
   | `Show` | Windows contrôle le numéro de la fenêtre, qui peut être d'un autre fil. |
   | `GetResult`, `GetResults`, `GetCount`, `GetItemAt`, `GetDisplayName` | Appelés après un choix, sur le fil de l'objet. Windows contrôle la place demandée. |
   | la lecture du chemin, puis `CoTaskMemFree` | Le texte rendu finit par un zéro. Il est lu, puis libéré une fois. |

## Sources (macOS, API publiques seulement ; lues le 2026-12-24)

1. La feuille : [`beginSheetModal(for:completionHandler:)`](https://developer.apple.com/documentation/appkit/nssavepanel/beginsheetmodal(for:completionhandler:)). « The completion handler block runs after the user dismisses the panel ».
2. Ouvrir : [`NSOpenPanel`](https://developer.apple.com/documentation/appkit/nsopenpanel). Le système dessine la boîte dans un autre processus, et donne au programme l'accès au fichier choisi.
3. Les chemins : [`urls`](https://developer.apple.com/documentation/appkit/nsopenpanel/urls) pour ouvrir, [`url`](https://developer.apple.com/documentation/appkit/nssavepanel/url) pour enregistrer.
4. Les sortes de fichiers : [`allowedContentTypes`](https://developer.apple.com/documentation/appkit/nssavepanel/allowedcontenttypes) (macOS 11 et plus).
5. La fermer : [`endSheet(_:returnCode:)`](https://developer.apple.com/documentation/appkit/nswindow/endsheet(_:returncode:)).

## Sources (Linux ; lues le 2026-12-25)

1. Le portail : [`org.freedesktop.portal.FileChooser`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.FileChooser.html), [`Request`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html) et [les noms de fenêtre](https://flatpak.github.io/xdg-desktop-portal/docs/window-identifiers.html).
2. La fermeture par le départ du bus : source de `xdg-desktop-portal` 1.14.4, 1.18.4 et 1.20.0, `close_requests_for_sender`.
3. [`ashpd` 0.14.3](https://docs.rs/ashpd/0.14.3/ashpd/) : `WindowIdentifier::from_raw_handle` et `FileChooserProxy`, lus dans la source.
4. `zenity` 3 et 4 : leurs options `--file-selection`, lues dans la source.

## Sources (Windows ; lues le 2026-12-25)

- W1. Les options : [`FILEOPENDIALOGOPTIONS`](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/ne-shobjidl_core-_fileopendialogoptions), et [`SetDefaultExtension`](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifiledialog-setdefaultextension) : l'extension suit le filtre choisi.
- W2. [`IFileDialog::Close`](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifiledialog-close) : « An application can call this method from a callback method or function while the dialog is open ».
- W3. Chromium, [`auto_close_dialog_event_handler_win.cc`](https://chromium.googlesource.com/chromium/src/+/main/ui/shell_dialogs/auto_close_dialog_event_handler_win.cc).
- W4. Firefox, [bug 1870660](https://bugzilla.mozilla.org/show_bug.cgi?id=1870660).
- W5. [`winsafe`](https://docs.rs/winsafe/latest/winsafe/struct.IFileOpenDialog.html), [`wfd`](https://docs.rs/wfd) ; le source local de `rfd` 0.18.0 et de `windows` 0.62.2.

## Attend

Les trois parts sont écrites. Ce qui suit reste dû.

- **Windows** : l'essai devant une personne : la langue des boutons, un lecteur réseau lent, une boîte au-dessus d'un jeu en plein écran.
- **Linux** : un essai à la main sur un vrai bureau GNOME et un vrai bureau KDE. Les essais jouent le portail et `zenity`.
- **L'éditeur hors de macOS.** Il se compile seulement sous macOS. Sous Linux, il lui faudra son propre dialogue : les alertes y sont `absent`. Sous Windows, ses alertes à trois boutons attendent le manifeste (14.13).
- L'événement `system_ui.os_box_opened` (14.6, demande 26 (g)) appartient à `fenetre-surfaces`.

### Les boîtes de l'éditeur (2026-12-28, demande 378)

L'éditeur prend les boîtes du module : `rfd` est retiré du dépôt.

1. **Une seule écriture.** `ProgramBoxes` (`crates/t3dd_system_ui/src/boxes.rs`) montre les alertes et les boîtes de fichiers d'un programme qui conduit sa boucle. Il emploie les mêmes demandes, les mêmes contrôles et les mêmes appels au système que `system_ui.alert.*` et `system_ui.file_dialog.*`.
2. **Une boîte à la fois.** Le service et l'éditeur se disent s'ils montrent une boîte. Celle qui arrive attend que l'autre soit fermée. Elle s'ouvre ensuite toute seule.
3. **Qui passe d'abord.** Une boîte ouverte reste. Si les deux attendent, celle de l'éditeur passe d'abord : un jeu qui pose une question après l'autre ne retient jamais la question d'enregistrement.
4. **Une IA le lit.** `system_ui.status` dit `boxes_held` : le programme montre sa boîte, ou va la montrer, et les suivantes du module attendent.
5. **Sans moteur, l'éditeur garde ses boîtes.** Elles ne dépendent pas du module : la question d'enregistrement s'ouvre aussi quand le moteur est arrêté.
6. **Une fenêtre qui se ferme ferme ses boîtes.** La réponse est alors celle qui ne perd rien.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Dossiers de départ des boîtes de fichiers** | garder un dossier par usage : ouvrir, enregistrer, importer | dernier dossier | personne | oui | boîtes présentes ; enregistrer s'ouvre sur le dossier du projet, ouvrir sur le dernier dossier du système ; aucun dossier gardé par usage | spec 406 (issue 333) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Dossiers d'import et d'export gardés** | garder un dossier par sorte | gardés | personne | oui | tout | spec 406 (issue 360) |

## Rapport

**Les boîtes de fichiers sont faites sous macOS, sous Linux et sous Windows.**

### macOS

- **Relecture complète** : faite par un agent neuf. Ses défauts sont corrigés : une attente recréée sans fin, un arrêt du moteur retardé, une boîte posée sur la mauvaise fenêtre.
- **Conformité** : aucun écart bloquant. Les écarts relevés sont corrigés, ou écrits dans les précisions.
- **Contrôles sur GitHub** : 51602292248 (macOS et Linux) ; 51584922165 (macOS, Linux et Windows) ; 51580516317 (essais en vraie fenêtre sous macOS, et six fautes vues rouges).

### Linux

- **Licences** : `cargo deny` passe. Un seul paquet neuf : `ashpd` 0.14.3 (MIT).
- **Essai sur une vraie fenêtre**, sous X11 puis sous Wayland : `desktop_file_dialog`. Il joue le portail et `zenity`, et passe sur GitHub à chaque lot qui touche ces boîtes.
- **Relecture complète** : faite par des agents neufs. Ses défauts sont corrigés : `create` disait `system` sur un bureau sans boîte ; un filtre sans nom faisait refuser la boîte ; un bus parti faisait demander la boîte une seconde fois ; un `zenity` lancé par un script restait à l'écran ; un nom qui n'est pas un texte était rendu faux.
- **Contrôles sur GitHub** : 51860024911 (macOS et Linux) ; 51860024880 (macOS, Linux et Windows). L'essai sur une vraie fenêtre y passe sous X11 et sous Wayland.
- **Douze fautes vues rouges**, une par une (51851408763, sous X11) : la fermeture ne réveille pas le fil ; le programme `zenity` n'est pas arrêté ; la fenêtre parente manque ; le départ du portail n'est pas vu ; le délai du portail ne compte pas ; l'annulation d'une personne est dite au système ; une fin du portail est dite à une personne ; `zenity` n'est pas essayé ; l'adresse d'un fichier n'est pas décodée ; les majuscules sont oubliées ; la raison manque ; le fil principal attend la boîte.
- **Neuf autres fautes vues rouges**, une par une (51860028976), par les essais courts ou par l'essai sur une vraie fenêtre X11 : `blocked` n'est jamais dit ; un refus ne fait pas regarder de nouveau ; un portail trop ancien reçoit la demande d'un dossier ; le refus du portail perd son nom ; un fil qui ne part pas perd sa raison ; un filtre reste sans nom ; seul le programme lancé est arrêté ; un nom altéré n'est pas dit ; le choix d'une seule voie compte les deux.
- **Après la conformité**, trois points :
    - Le délai borne aussi la connexion au bus, et chaque demande dit sa voie.
    - La mémoire rendue sous Wayland n'était pas un défaut : la fenêtre de `winit` garde la connexion. L'essai sur une vraie fenêtre le vérifie après la fin de la boucle.
    - Trois fautes vues rouges sous Wayland : la connexion sans délai et la voie non gardée (51869630911) ; la fenêtre rendue trop tôt, qui finit en faute de mémoire (51871164824).
- **Sans essai** : le départ du bus pendant une boîte, la fermeture des boîtes quand la boucle part sur une faute, et l'arrêt du module à l'instant où un fil part.

### Windows

- **Relecture complète** : faite par des agents neufs. La pile du fil était de 256 Kio. L'essai y passe, mais les ajouts des autres programmes ne sont pas prouvés : elle passe à 1 Mio. Trois essais sont ajoutés : un lieu sans chemin, un ordinateur muet, les options de la boîte.
- **Conformité** : faite le 2026-12-26. Ses écarts sont corrigés : la classe du fil d'une boîte ; le sens de l'état `open` ; la liste des fichiers ; la pile, absente de la spec 405 ; les passages ci-dessous.
- **Contrôles sur GitHub, après la relecture et avant les corrections de la conformité** (`0c8648913`) : 51876373598 (Windows, avec l'essai en vraie fenêtre) et 51876373645 (macOS et Linux).
- **Essai en vraie fenêtre** : 51853764480 et 51858462016, sur la machine Windows de GitHub. L'essai ouvre, enregistre et choisit un dossier. Il prend un ou deux fichiers, abandonne, et ferme la boîte par la commande, par la fenêtre et par le module.
- **Quatorze fautes vues rouges sur dix-sept** : 51854574032, 51857188073 et 51858462016.
  - En vraie fenêtre : la fenêtre n'est pas rendue ; aucun message ne ferme la boîte ; le dossier garde l'écriture de `canonicalize` ; le filtre ne donne pas son extension ; l'abandon dit « système » ; un seul fichier est rendu sur deux ; aucune question avant de remplacer un fichier ; la boîte s'ouvre sur le fil des fenêtres ; le module éteint la laisse ouverte ; `status` dit `blocked` ; la boîte n'attend pas l'alerte.
  - Sans fenêtre : un filtre sans nom, les séparateurs, un dossier partagé.
- **Fautes de la relecture vues rouges** : un lieu sans chemin accepté, et une pile de 64 Kio, qui déborde (51865228220) ; une fenêtre dont la fermeture attend l'ordinateur muet (51869271972). Sans cette faute, la fenêtre se ferme en 20 ms et le module s'arrête en 23 ms.
- **Essai commun rejoué sous macOS**, en vraie fenêtre : vert (51865228548).
- **Deux fautes restées vertes, code retiré** :
  - `FOS_OVERWRITEPROMPT` ne changeait rien : Windows la met par défaut. Le code ne l'écrit plus.
  - `FOS_NOCHANGEDIR` ne changeait rien : Windows la met aussi par défaut (options lues : 6152 et 34826). Le code ne l'écrit plus ; l'essai des options la contrôle.
