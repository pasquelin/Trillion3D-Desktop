# 406 — `fenetre-boites-fichiers`

- **Famille** : P2
- **État** : PAS FAIT ; la part macOS est faite (fusionnée le 2026-12-24), et la part Linux aussi (2026-12-25)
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
   - Windows et Linux sont à servir aussi, chacun avec ses boîtes natives (voir « Attend »).
2. **Les bibliothèques `ashpd` et `zbus` sous Linux : « Oui, les deux (Recommandé) ».** Condition : le contrôle des licences passe, pour elles et pour ce qu'elles tirent. Elles demandent au bureau ses vraies boîtes de fichiers : sous Linux, le moteur ne montre pas la sienne.

## Contenu, tiré de la présentation validée

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

| Partie | Ce que ce lot en fait |
|--------|------------------------|
| 14.1 | Le service vit dans le module `system_ui`. Éteint, il ne coûte rien. |
| 14.6 | macOS : la boîte du système pour ouvrir, enregistrer ou choisir un dossier, en feuille de la fenêtre. Linux : la boîte du portail du bureau, sinon celle de `zenity`. Ailleurs : `blocked`, avec sa raison. Le moteur ne dessine jamais la sienne. |
| 14.7 | Une boîte ouverte ne tient pas le fil principal. Une seule par fenêtre, les autres en file bornée. |
| 14.8 | Commandes `system_ui.file_dialog.create`, `.wait` et `.destroy` ; leurs deux événements ; `system_ui.status` dit le chemin pris. |
| 14.16 | Chaque réponse porte son origine. |

**Fichiers** : `crates/t3dd_system_ui/` (`src/file_dialog.rs`, `src/file_dialog_commands.rs`, `src/test_support.rs`, `src/asked.rs`, `src/bus.rs`, `src/shell/sheet.rs`, `src/shell/appkit.rs`, `src/shell/file_dialog/`, `tests/system_file_dialogs.rs`, `tests/window_file_dialog.rs`) ; `crates/t3dd_metal_bridge/src/system_sheet.rs` ; `docs/help/en/gpu-and-display/system-file-dialogs.md` ; `tools/crates.tsv` et la carte des crates ; `crates/t3dd_editor/src/engine_settings.rs` (l'éditeur suit les réglages communs aux boîtes, page « Général ») ; dans `crates/t3dd_platform/src/`, `header.rs` et `pump.rs` (la ligne du module apprend la fin de chaque fenêtre, même à en-tête du système, et sait si une fenêtre demandée n'est pas encore faite : une feuille part ainsi avant sa fenêtre), et `conformance.rs` (l'essai de cette fin). Part Linux : `src/shell/file_dialog/desktop/` (le portail, `zenity`), dont `look.rs` (le regard sur le bureau), `src/sleeper.rs` (ce qui réveille un fil en attente du bureau), `tests/desktop_file_dialog.rs`, et `HeaderWindow::keep_alive` dans `crates/t3dd_platform/src/header.rs`.

**Dépend de** : `fenetre-alertes-notifications` (spec 405) : les réglages communs, la ligne du fil principal, la file des demandes.

**Essais nommés** (14.7 et 14.12) : `file_dialog_never_blocks_the_main_loop`, `file_dialog_answer_carries_its_origin`.

## Critère de fin

1. Une boîte de fichiers du système s'ouvre en feuille sous macOS (14.12), pour chacune des trois sortes.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien et ne demande aucun réveil.
4. Aucun `unsafe` neuf.
5. Sous Windows, tout compile. Le service répond `blocked` et sa raison.
6. Sous Linux, la boîte du bureau s'ouvre pour chacune des trois sortes, sur une fenêtre X11 et sur une fenêtre Wayland. Chaque fin sans choix dit son nom (précision 20).

## Précisions écrites par ce lot

1. **La boîte est faite par AppKit, sans `rfd`** (14.6 nommait `rfd` ; choix du mainteneur ci-dessus). `rfd` 0.18 ne sait pas fermer une boîte par une commande, ce que 14.8 exige. Les appels sont tous sûrs : aucun `unsafe` neuf.
2. **Une ligne de plus dans les dépendances** : `objc2-uniform-type-identifiers` 0.3.2, qui nomme les sortes de fichiers permises. `rfd` la tire déjà : aucun paquet neuf à télécharger. Licence : Zlib, Apache-2.0 ou MIT.
3. **La file des demandes et la ligne des feuilles servent les alertes et les boîtes de fichiers** (`src/asked.rs`, `src/shell/sheet.rs`), écrites une fois. Les types publics et les commandes des alertes ne changent pas.
4. **Les contrats vivent dans `t3dd_system_ui`**, et non dans `t3dd_platform` (14.1), comme ceux des alertes.
5. **`kind` vaut `open`, `save` ou `folder`.** `many` permet plusieurs fichiers, avec `open` seulement. Sans aucun champ, la commande demande un fichier à ouvrir.
6. **Aucune commande ne choisit un fichier.** Une commande demande une boîte, la lit, l'attend ou la ferme. Des chemins viennent toujours d'une personne. Une IA qui connaît le chemin le donne à la commande qui ouvre ou enregistre, sans boîte.
7. **La boîte ne lit et n'écrit aucun fichier.** Le système demande lui-même l'accord de la personne avant de prendre le nom d'un fichier qui existe.
8. **`system_ui.file_dialog.list`** s'ajoute à la table de 14.8, comme pour les alertes : une IA lit ainsi ce qui attend une personne (PIL-4). Elle rend aussi le premier dossier (`start_dir`) et le premier nom (`name`).
9. **`blocked` ne crée aucune demande.** Le moteur ne dessine pas de boîte à la place : rien ne répondrait. En Rust, `open_file_dialog` rend alors `system_ui.unavailable`.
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
26. **`ashpd` gardé à côté de `zbus`.** Il accepte la version 6.5.0 déjà là, avec le même moteur d'attente, sans `tokio`. Il ajoute un seul paquet (MIT, 136 Ko). L'appel direct suffirait sous X11. Sous Wayland, il demanderait un `unsafe` à nous pour nommer la fenêtre.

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

## Attend

La ligne du plan reste ouverte pour Windows : ses boîtes natives sont à écrire.

- **Windows**, à écrire dans un lot suivant ; la question 12 est tranchée (boutons de Windows, spec 403) et ne retient plus rien ici. Il faut d'abord la ligne du fil principal : sans elle, une boîte n'a pas de fenêtre parente. Le fil `t3dd-os-dialog`, le réglage `system_ui.os_dialog_class` et le refus `system_ui.os_box_not_closable` (14.7, 14.8) arrivent avec cette part.
- **Linux** : un essai à la main sur un vrai bureau GNOME et un vrai bureau KDE. Les essais jouent le portail et `zenity`.
- L'événement `system_ui.os_box_opened` (14.6, demande 26 (g)) appartient à `fenetre-surfaces`.

## Rapport

**Les boîtes de fichiers sont faites sous macOS et sous Linux. La part Windows n'est pas faite** : la ligne du plan reste ouverte pour elle.

Part macOS :

- **Relecture complète** : faite par un agent neuf. Ses défauts sont corrigés : une attente recréée sans fin, un arrêt du moteur retardé, une boîte posée sur la mauvaise fenêtre.
- **Conformité** : aucun écart bloquant. Les écarts relevés sont corrigés, ou écrits dans les précisions.
- **Contrôles sur GitHub** : 51602292248 (macOS et Linux) ; 51584922165 (macOS, Linux et Windows) ; 51580516317 (essais en vraie fenêtre sous macOS, et six fautes vues rouges).

Part Linux :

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
