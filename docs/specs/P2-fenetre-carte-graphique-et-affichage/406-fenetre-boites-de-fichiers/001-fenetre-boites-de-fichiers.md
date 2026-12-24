# 406 — `fenetre-boites-fichiers`

- **Famille** : P2
- **État** : PAS FAIT ; la part macOS est faite (fusionnée le 2026-12-24)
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
| 14.6 | macOS : la boîte du système pour ouvrir, enregistrer ou choisir un dossier, en feuille de la fenêtre. Ailleurs : `blocked`, avec sa raison. Le moteur ne dessine jamais la sienne. |
| 14.7 | Une boîte ouverte ne tient pas le fil principal. Une seule par fenêtre, les autres en file bornée. |
| 14.8 | Commandes `system_ui.file_dialog.create`, `.wait` et `.destroy` ; leurs deux événements ; `system_ui.status` dit le chemin pris. |
| 14.16 | Chaque réponse porte son origine. |

**Fichiers** : `crates/t3dd_system_ui/` (`src/file_dialog.rs`, `src/file_dialog_commands.rs`, `src/test_support.rs`, `src/asked.rs`, `src/shell/sheet.rs`, `src/shell/appkit.rs`, `src/shell/file_dialog/`, `tests/system_file_dialogs.rs`, `tests/window_file_dialog.rs`) ; `crates/t3dd_metal_bridge/src/system_sheet.rs` ; `docs/help/en/gpu-and-display/system-file-dialogs.md` ; `tools/crates.tsv` et la carte des crates ; `crates/t3dd_editor/src/engine_settings.rs` (l'éditeur suit les réglages communs aux boîtes, page « Général ») ; dans `crates/t3dd_platform/src/`, `header.rs` et `pump.rs` (la ligne du module apprend la fin de chaque fenêtre, même à en-tête du système, et sait si une fenêtre demandée n'est pas encore faite : une feuille part ainsi avant sa fenêtre), et `conformance.rs` (l'essai de cette fin).

**Dépend de** : `fenetre-alertes-notifications` (spec 405) : les réglages communs, la ligne du fil principal, la file des demandes.

**Essais nommés** (14.7 et 14.12) : `file_dialog_never_blocks_the_main_loop`, `file_dialog_answer_carries_its_origin`.

## Critère de fin

1. Une boîte de fichiers du système s'ouvre en feuille sous macOS (14.12), pour chacune des trois sortes.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien et ne demande aucun réveil.
4. Aucun `unsafe` neuf.
5. Sous Windows et Linux, tout compile. Le service répond `blocked` et sa raison.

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

## Sources (macOS, API publiques seulement ; lues le 2026-12-24)

1. La feuille : [`beginSheetModal(for:completionHandler:)`](https://developer.apple.com/documentation/appkit/nssavepanel/beginsheetmodal(for:completionhandler:)). « The completion handler block runs after the user dismisses the panel ».
2. Ouvrir : [`NSOpenPanel`](https://developer.apple.com/documentation/appkit/nsopenpanel). Le système dessine la boîte dans un autre processus, et donne au programme l'accès au fichier choisi.
3. Les chemins : [`urls`](https://developer.apple.com/documentation/appkit/nsopenpanel/urls) pour ouvrir, [`url`](https://developer.apple.com/documentation/appkit/nssavepanel/url) pour enregistrer.
4. Les sortes de fichiers : [`allowedContentTypes`](https://developer.apple.com/documentation/appkit/nssavepanel/allowedcontenttypes) (macOS 11 et plus).
5. La fermer : [`endSheet(_:returnCode:)`](https://developer.apple.com/documentation/appkit/nswindow/endsheet(_:returncode:)).

## Attend

La ligne du plan reste ouverte pour Windows et pour Linux : leurs boîtes natives sont à écrire.

- **Windows**, à écrire dans un lot suivant ; la question 12 est tranchée (boutons de Windows, spec 403) et ne retient plus rien ici. Il faut d'abord la ligne du fil principal : sans elle, une boîte n'a pas de fenêtre parente. Le fil `t3dd-os-dialog`, le réglage `system_ui.os_dialog_class` et le refus `system_ui.os_box_not_closable` (14.7, 14.8) arrivent avec cette part.
- **Linux**, à écrire dans un lot suivant : le portail du bureau par `ashpd` 0.14.3 et `zbus` 6.5.0 (choix 2), puis `zenity` sans portail. `cargo deny` contrôle d'abord les licences ; une licence hors de la liste blanche arrête le lot et revient au mainteneur.
- L'événement `system_ui.os_box_opened` (14.6, demande 26 (g)) appartient à `fenetre-surfaces`.

## Rapport

**Les boîtes de fichiers sont faites sous macOS. Les parts Windows et Linux ne sont pas faites** : la ligne du plan reste ouverte pour elles.

- **Relecture complète** : faite par un agent neuf. Ses défauts sont corrigés : une attente recréée sans fin, un arrêt du moteur retardé, une boîte posée sur la mauvaise fenêtre.
- **Conformité** : aucun écart bloquant. Les écarts relevés sont corrigés, ou écrits dans les précisions.
- **Contrôles sur GitHub** : 51602292248 (macOS et Linux) ; 51584922165 (macOS, Linux et Windows) ; 51580516317 (essais en vraie fenêtre sous macOS, et six fautes vues rouges).
