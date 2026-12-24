# 405 — `fenetre-alertes-notifications`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le temps de la fenêtre pour le service « alertes et notifications (les notifications du système, jamais dessinées) » de `system_ui` (contenu non décrit dans le découpage)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-alertes-notifications`
- **Contenu** : non dit dans le découpage. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : alertes et notifications (les notifications du système, jamais dessinées).
- **Fichiers** : non dit dans le découpage
- **Dépend de** : non dit dans le découpage
- **Critère de fin** : non dit dans le découpage
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Choix du mainteneur

Choisis par questionnaire, le 2026-12-24.

1. **Question 15, les notifications pendant le développement : « Petit paquet local ».** À la première notification, l'éditeur crée une petite application locale. macOS demande l'accord une fois. Une commande retire le paquet (`system_ui.notification.clear`, 14.8). Un refus se dit dans la ligne d'état et dans le journal, jamais par un dessin.
2. **La bibliothèque `objc2-user-notifications` 0.3.2 : « Oui ».** Source : crates.io, 12 257 octets. Licence : Zlib, Apache-2.0 ou MIT.

## Contenu, tiré de la présentation validée

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

| Partie | Ce que ce lot en fait |
|--------|------------------------|
| 14.1 | Les alertes et les notifications vivent dans le module `system_ui`. Éteint, il ne coûte rien. |
| 14.6, alertes | macOS : une feuille du système, attachée à la fenêtre. Ailleurs : `absent`, et l'interface ouvre son dialogue pour la même demande. Entrée ne prend jamais le bouton qui fait perdre le travail. |
| 14.6, notifications | Le refus est dit avec sa raison, jamais remplacé par un dessin. L'envoi au système n'est pas écrit (voir « Attend »). |
| 14.7 | Une alerte ouverte ne tient pas le fil principal. Une seule par fenêtre, les autres en file bornée. |
| 14.8 | Commandes `system_ui.alert.create`, `.list`, `.wait`, `.destroy` ; `system_ui.notification.create` et `.status` ; leurs événements et leurs réglages. |

**Fichiers** : `crates/t3dd_system_ui/` (`src/alert.rs`, `src/alert_commands.rs`, `src/asked.rs`, `src/test_support.rs`, `src/notification.rs`, `src/notification_commands.rs`, `src/shell/alert/`, `src/shell/appkit.rs`, `src/shell/sheet.rs`, `src/shell/bundle.rs`, `src/shell/line.rs`, `tests/system_alerts.rs`, `tests/window_alert.rs`) ; `crates/t3dd_metal_bridge/src/system_sheet.rs` ; `docs/help/en/gpu-and-display/system-alerts.md` ; `tools/crates.tsv` et la carte des crates ; les deux listes de réglages tenues par les essais de l'éditeur.

**Dépend de** : `fenetre-en-tete` (spec 403), fusionné : le module, sa ligne sur le fil principal.

## Précisions écrites par ce lot

1. **La feuille est faite par AppKit, sans `rfd`** (14.6 nommait `rfd`). Trois besoins de 14.6 et 14.8 l'exigent : fermer une alerte par une commande, nommer chaque bouton par son rang, choisir la touche de chaque bouton. `rfd` 0.18 n'offre aucun des trois. Les appels sont tous sûrs : aucun `unsafe` neuf, aucune bibliothèque neuve.
2. **Les contrats vivent dans `t3dd_system_ui`**, et non dans `t3dd_platform` (14.1), comme ceux du menu. La boucle des fenêtres n'en lit aucun.
3. **Un bouton a un rôle et une marque.** Le rôle : `action`, `cancel` ou `destructive`. La marque `enter` dit le bouton que prend Entrée.
4. **Dès deux boutons, un seul est `cancel`.** Un bouton `destructive` en demande un aussi. Fermer une alerte a donc toujours une réponse qui ne perd rien.
5. **Sans marque `enter`**, Entrée prend `cancel` si un bouton fait perdre le travail, ou si l'alerte est `person_only`. Sinon, elle prend le premier bouton.
   Échap prend `cancel`, sauf quand Entrée le prend déjà : un bouton d'AppKit n'a qu'une touche. Mesuré sur la machine macOS de GitHub, le 2026-12-24. Cinq autres voies sûres échouent ou dessinent un bouton de trop. Une écoute locale du clavier donnerait les deux touches ; elle demande un `unsafe`, donc son dossier et l'accord de l'agent qui conduit.
6. **Sans bouton**, le système met le sien (OK, dans la langue de la personne). C'est la forme la plus simple.
7. **Sans fenêtre nommée**, l'alerte s'attache à la fenêtre qui a le focus, sinon à celle de la dernière alerte en attente, puis de la dernière boîte de fichiers, sinon à la première visible. Une boîte ouverte prend le clavier à sa fenêtre : la suivante la rejoint. Le rôle de fenêtre principale (14.2) n'existe pas encore.
8. **La réponse porte son origine** : une personne, une commande, ou le système (la fenêtre s'est fermée, le module s'est éteint). Un accord qui exige une personne n'accepte que la première.
9. **La réponse se lit par le numéro de la demande** (`SystemUi::alert`), et un événement la dit. L'anneau d'entrée du fil principal (`entrees-porte`) n'existe pas encore : la réponse y passera quand il existera.
10. **`create` rend un numéro sur chaque chemin**, `absent` compris. L'interface répond par `SystemUi::answer_absent_alert`, un appel en Rust, avec l'origine de l'événement. Une alerte `person_only` y refuse tout choix qui ne vient pas d'une personne.
11. **Une alerte que le système ne peut pas montrer** (aucune fenêtre du système) devient `absent` : elle ne se perd pas.
12. **Les réglages communs aux boîtes du système** sont `system_ui.os_dialog.queue`, `.answers_kept`, `.wait_max_ms` et `.look_every_ms`. Les boîtes de fichiers les suivent aussi (spec 406). `.look_every_ms` borne aussi chaque pas d'une commande `wait` : le fil se libère entre deux pas, et l'arrêt du moteur n'attend personne. L'éditeur les suit, page « Général ». `system_ui.os_dialog_class` et `system_ui.alert.linux` arrivent avec Windows et Linux.
13. **Windows répond `absent` pour toute alerte.** Des boutons à nos mots exigent un manifeste de l'exécutable (14.13, livraison). La ligne du fil principal n'y est pas servie non plus (question 12).
14. **Une notification est toujours refusée aujourd'hui**, sous macOS aussi. Les raisons, dans l'ordre : réglage éteint, programme hors d'un paquet, système non servi. Aucun appel au centre de notifications n'est écrit.
15. **Pas encore écrits, promesses gardées** : `system_ui.notification.list`, `.wait`, `.destroy` et `.clear` ; les champs `replaces` et `action` ; l'autorisation dans `.status` ; les réglages `system_ui.app_id` et `system_ui.notification.dev_bundle` ; les essais `notification_delivered_while_editor_is_behind`, `dev_bundle_removed_by_clear` et `person_only_alert_never_uses_zenity`.

## Sources (macOS, API publiques seulement ; lues le 2026-12-24)

1. Les boutons : [`addButton(withTitle:)`](https://developer.apple.com/documentation/appkit/nsalert/addbutton(withtitle:)). Le premier bouton reçoit Entrée ; seul un bouton nommé « Cancel », en anglais, reçoit Échap ; `tag` choisit le code rendu.
2. La feuille : [`beginSheetModal(for:completionHandler:)`](https://developer.apple.com/documentation/appkit/nsalert/beginsheetmodal(for:completionhandler:)) et [`beginSheet(_:completionHandler:)`](https://developer.apple.com/documentation/appkit/nswindow/beginsheet(_:completionhandler:)). « The runloop does not enter any special mode to accomplish this ».
3. La fermer : [`endSheet(_:returnCode:)`](https://developer.apple.com/documentation/appkit/nswindow/endsheet(_:returncode:)) et [`sheetParent`](https://developer.apple.com/documentation/appkit/nswindow/sheetparent).
4. Le bouton qui fait perdre : [`hasDestructiveAction`](https://developer.apple.com/documentation/appkit/nsbutton/hasdestructiveaction).
5. La souris tenue : [`pressedMouseButtons`](https://developer.apple.com/documentation/appkit/nsevent/pressedmousebuttons).
6. Le paquet : [`bundleIdentifier`](https://developer.apple.com/documentation/foundation/bundle/bundleidentifier).

## Attend

- L'envoi des notifications sous macOS, à écrire après la fusion de ce lot : le paquet local, la commande qui le retire, et la bibliothèque. Les deux choix du mainteneur (ci-dessus) le permettent. La ligne du plan reste ouverte pour lui.
- La crate de frontière du délégué des notifications (`apple-pont-L2`, FA8) : elle reçoit le clic, et montre la notification quand le programme est devant.
- Question 19 (ouverte, Linux seulement) : les alertes du système sous Linux.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
