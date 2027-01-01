# 405 — `fenetre-alertes-notifications`

- **Famille** : P2
- **État** : PAS FAIT ; la part macOS des alertes est faite (fusionnée le 2026-12-24) ; l'envoi des notifications sous macOS est écrit, son essai sur un vrai Mac reste à faire ; la part Windows est écrite, relue et conforme, l'essai d'une personne reste à faire ; la part Linux des notifications est écrite, son essai devant une personne reste à faire ; les alertes de Linux attendent ses surfaces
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
3. **Les boîtes natives du système, sans `rfd` sous macOS.** Question posée : pour les alertes et les boîtes « Ouvrir / Enregistrer » de macOS, appeler directement macOS (AppKit), sans la bibliothèque `rfd` ? Réponse, mot pour mot : « 1 mais pas uniquement pour mac faut tout gerer comme OS mais l'option native oui 1 ».
   - Sous macOS, le moteur appelle directement le système.
   - Windows et Linux sont à servir aussi, chacun avec ses boîtes natives (voir « Attend »).
4. **Question 19, les surfaces de Linux : « Les nôtres (Recommandé) ».** Sous Linux, l'interface montre l'alerte dans son propre dialogue : `system_ui.alert.create` y rend `absent`. Le moteur n'emprunte pas la bibliothèque d'interface du bureau. Les notifications restent celles du bureau.
5. **Les bibliothèques `ashpd` et `zbus` sous Linux : « Oui, les deux (Recommandé) ».** Condition : le contrôle des licences passe, pour elles et pour ce qu'elles tirent. Elles demandent au bureau ses vraies notifications.
6. **La bibliothèque `windows-registry` 0.100.0 sous Windows : « Oui ».** Choisi le 2026-12-25, à condition que la licence passe. Elle passe : MIT ou Apache-2.0 (`tools/check.sh deny`). Elle ne tire aucun autre paquet neuf : ses trois dépendances étaient déjà dans `Cargo.lock`.
7. **Pour nommer ces demandes en Rust : « Il ajoute system_ui ».** Choisi le 2026-12-25. Un jeu ajoute le module `system_ui`.

## Contenu, tiré de la présentation validée

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

| Partie | Ce que ce lot en fait |
|--------|------------------------|
| 14.1 | Les alertes et les notifications vivent dans le module `system_ui`. Éteint, il ne coûte rien. |
| 14.6, alertes | macOS : une feuille du système, attachée à la fenêtre. Windows : la boîte de message du système (précisions 27 à 31) ; une alerte `person_only` y est `absent`. Ailleurs : `absent`, et l'interface ouvre son dialogue pour la même demande. Entrée ne prend jamais le bouton qui fait perdre le travail. |
| 14.6, notifications | Le refus est dit avec sa raison, jamais remplacé par un dessin. macOS : le centre de notifications du système (précisions 19 à 25). Windows : le centre de Windows (précisions 32 à 37). Linux : le service de notifications du bureau, ou son portail (précisions 43 à 52). |
| 14.7 | Une alerte ouverte ne tient pas le fil principal. Une seule par fenêtre, les autres en file bornée. |
| 14.8 | Commandes `system_ui.alert.create`, `.list`, `.wait`, `.destroy` ; `system_ui.notification.create`, `.list`, `.wait`, `.destroy` et `.status` ; leurs événements et leurs réglages. |

**Fichiers** : `crates/t3dd_system_ui/` (`src/alert.rs`, `src/alert_commands.rs`, `src/asked.rs`, `src/test_support.rs`, `src/notification.rs`, `src/notification_commands.rs`, `src/shell/alert/`, `src/shell/appkit.rs`, `src/shell/sheet.rs`, `src/shell/notification/`, `src/bus.rs`, `src/shell/line.rs`, `tests/system_alerts.rs`, `tests/window_alert.rs`, `tests/desktop_notification.rs`, `tests/common/desktop_asked.rs`) ; `crates/t3dd_metal_bridge/src/system_sheet.rs` et `system_notification.rs` ; pour Windows, `crates/t3dd_win32_bridge/src/system_alert.rs`, `box_owner.rs` et `box_thread.rs`, `crates/t3dd_system_ui/src/shell/win32.rs` (le fil d'une boîte, partagé avec la spec 406), `crates/t3dd_system_ui/src/shell/door.rs` et `tests/window_notification.rs`, `crates/t3dd_platform/src/winit_backend.rs` (le départ de la boucle), `crates/t3dd_editor/src/own_header.rs` et `bundle.rs` (l'identité de l'éditeur), `.github/workflows/lot.yml` (les essais en vraie fenêtre) ; `xtask/src/notification_bundle.rs` et sa commande ; `docs/help/en/gpu-and-display/system-alerts.md` ; `tools/crates.tsv` et la carte des crates ; `crates/t3dd_editor/src/engine_settings.rs` (l'éditeur suit les réglages des boîtes et des notifications, page « Général ») et les deux listes de réglages tenues par ses essais ; dans `crates/t3dd_platform/src/`, `header.rs` et `pump.rs` (la ligne du module apprend la fin de chaque fenêtre, même à en-tête du système, et sait si une fenêtre demandée n'est pas encore faite : une feuille part ainsi avant sa fenêtre), et `conformance.rs` (l'essai de cette fin).

**Dépend de** : `fenetre-en-tete` (spec 403), fusionné : le module, sa ligne sur le fil principal.

## Critère de fin

Le critère de 14.12, mot pour mot : « une alerte en feuille et une notification du système sous macOS ».

| Moitié | État |
|--------|------|
| une alerte en feuille | tenue : `tests/window_alert.rs` la montre sur une vraie fenêtre, à la demande |
| une notification du système | **pas encore tenue** : l'envoi est écrit et essayé sur un double du centre. Aucun essai n'a encore montré une notification sur un vrai Mac (« Attend ») |

La ligne du plan reste ouverte pour la seconde moitié, pour Windows et pour Linux.

## Précisions écrites par ce lot

1. **La feuille est faite par AppKit, sans `rfd`** (14.6 nommait `rfd` ; choix 3 du mainteneur). Trois besoins de 14.6 et 14.8 l'exigent : fermer une alerte par une commande, nommer chaque bouton par son rang, choisir la touche de chaque bouton. `rfd` 0.18 n'offre aucun des trois. Les appels sont tous sûrs : aucun `unsafe` neuf, aucune bibliothèque neuve.
2. **Les contrats vivent dans `t3dd_system_ui`**, et non dans `t3dd_platform` (14.1), comme ceux du menu. La boucle des fenêtres n'en lit aucun.
3. **Un bouton a un rôle et une marque.** Le rôle : `action`, `cancel` ou `destructive`. La marque `enter` dit le bouton que prend Entrée.
4. **Dès deux boutons, un seul est `cancel`.** Un bouton `destructive` en demande un aussi. Fermer une alerte a donc toujours une réponse qui ne perd rien.
5. **Sans marque `enter`**, Entrée prend `cancel` si un bouton fait perdre le travail, ou si l'alerte est `person_only`. Sinon, elle prend le premier bouton.
   Échap prend `cancel`, sauf quand Entrée le prend déjà : un bouton d'AppKit n'a qu'une touche. Mesuré sur la machine macOS de GitHub, le 2026-12-24. Cinq autres voies sûres échouent ou dessinent un bouton de trop :
   - Échap donné au bouton, puis ce bouton nommé bouton par défaut de la feuille : AppKit remet Entrée, Échap ne fait rien ;
   - les deux mêmes appels dans l'ordre inverse : Échap marche, Entrée ne fait plus rien ;
   - un second bouton `cancel` pour Échap, caché avant l'ouverture : Échap ne fait rien ;
   - ce second bouton caché après l'ouverture : Échap ne fait rien ;
   - ce second bouton transparent : les deux touches marchent, mais la feuille garde la place d'un bouton de trop.

   Le code de cette mesure est le commit `fa97e3364` d'une branche de mesure, jamais fusionnée et supprimée depuis. Le passage GitHub 51548565103 donne les résultats.
   Une écoute locale du clavier donnerait les deux touches ; elle demande un `unsafe`, donc son dossier et l'accord de l'agent qui conduit.
6. **Sans bouton**, le système met le sien (OK, dans la langue de la personne). C'est la forme la plus simple.
7. **Sans fenêtre nommée**, l'alerte s'attache à la fenêtre qui a le focus, sinon à celle de la dernière alerte en attente, puis de la dernière boîte de fichiers, sinon à la première visible. Une boîte ouverte prend le clavier à sa fenêtre : la suivante la rejoint. Le rôle de fenêtre principale (14.2) n'existe pas encore.
8. **La réponse porte son origine** : une personne, une commande, ou le système (la fenêtre s'est fermée, le module s'est éteint). Un accord qui exige une personne n'accepte que la première.
9. **La réponse se lit par le numéro de la demande** (`SystemUi::alert`), et un événement la dit. L'anneau d'entrée du fil principal (`entrees-porte`) n'existe pas encore : la réponse y passera quand il existera.
10. **`create` rend un numéro sur chaque chemin**, `absent` compris. L'interface répond par `SystemUi::answer_absent_alert`, un appel en Rust, avec l'origine de l'événement. Une alerte `person_only` y refuse tout choix qui ne vient pas d'une personne.
11. **Une alerte que le système ne peut pas montrer** (aucune fenêtre du système) devient `absent` : elle ne se perd pas.
12. **Les réglages communs aux boîtes du système** sont `system_ui.os_dialog.queue`, `.answers_kept`, `.wait_max_ms`, `.look_every_ms` et, sous Windows, `.stack_bytes` : la pile du fil d'une boîte (spec 406, W2). Les boîtes de fichiers les suivent aussi (spec 406). `.look_every_ms` borne aussi chaque pas d'une commande `wait` : le fil se libère entre deux pas, et l'arrêt du moteur n'attend personne. L'éditeur les suit, page « Général ». Sous Windows, `system_ui.os_dialog_class` donne la classe du fil d'une boîte. Sous Linux, `system_ui.os_dialog.linux_alert` choisit la voie des alertes (précision 53).
13. **Windows montre une alerte par la boîte du système**, avec les boutons aux mots du système (Oui, Non, Annuler) : elle ne demande aucun manifeste (14.6). Seule une alerte `person_only` y reste `absent` sans manifeste. Des boutons à nos mots exigent ce manifeste (14.13, livraison).
14. **Les raisons d'un refus, dans l'ordre** : réglage éteint, système non servi, programme hors d'un paquet, refus de la personne, notification que le système n'a pas prise. Les trois premières se lisent sans aucun appel au centre de notifications.
15. **Pas encore écrits, promesses gardées** : `system_ui.notification.clear` sous macOS ; le réglage `system_ui.notification.dev_bundle` ; le paquet fait par l'éditeur à la première notification ; les essais `notification_delivered_while_editor_is_behind` et `macos_sheet_ignores_a_press_begun_before_it`. De ce dernier, le lot prouve seulement l'attente du relâché (`a_person_only_alert_waits_for_the_release_of_the_mouse`). Il ne prouve pas qu'AppKit ignore un appui commencé avant la feuille. Pour les notifications, deux promesses de plus restent dues : l'essai `notification_delegate_retained_while_set` ; un refus dit dans la ligne d'état et le journal de l'éditeur (choix 1), car l'éditeur n'envoie encore aucune notification.
16. **Quatre boutons au plus par alerte.** 14.8 ne donne pas de borne. Trois choix et l'abandon suffisent : au-delà, une personne ne lit plus les choix. La boîte de message de Windows n'a que des jeux fixes, de trois boutons au plus (Oui, Non, Annuler). Une alerte de quatre boutons y est donc absente, comme celle qu'une personne seule peut valider.
17. **La feuille vit dans `t3dd_metal_bridge`** (fonction F38), et non dans `t3dd_apple_bridge` (14.10, FA6). La conversion de la poignée en vue d'AppKit y est déjà, avec ses deux lignes d'audit (P169, P170). La feuille la reprend sans `unsafe` neuf.
18. **`modal_alert_keeps_the_simulation_running` compte des tours du fil principal**, et non des pas de simulation (14.7). Il montre que cent tours passent pendant une alerte ouverte, sans attente ni allocation. Compter des pas exige un conducteur de l'image qui tourne à côté de l'alerte. Le banc d'essai de ce conducteur est privé aux essais de `t3dd_frame`. Le compte des pas reste à écrire.
19. **Une notification est une demande gardée**, comme une alerte : un numéro, une attente, un événement à la fin. La même écriture sert les alertes, les boîtes de fichiers et les notifications (`src/asked.rs`).
20. **Le centre de notifications vit dans `t3dd_metal_bridge`** (fonction F40), comme la feuille (précision 17), et non dans `t3dd_apple_bridge` (FA8), qui n'existe pas. Ses cinq lignes d'audit sont P216 à P220. Le dossier est plus bas.
21. **Le paquet se lit avant tout appel.** Un identifiant ne suffit pas : l'éditeur nu porte déjà une liste de propriétés dans son programme. Le service exige l'identifiant et un dossier qui finit par `.app`. Le type `NotificationCenter` n'existe qu'après cette lecture.
22. **La personne est demandée à la première notification**, jamais au démarrage. macOS demande une fois, puis répond d'après ce qu'elle a dit. `system_ui.notification.status` lit l'accord sans rien demander ; la valeur rendue est la dernière lue. La demande porte toujours sur les alertes et le son : macOS ne la refait pas quand une personne allume le son plus tard.
23. **Une notification ignorée n'a pas de fin.** macOS ne dit pas qu'une personne l'a laissée passer. Le réglage `system_ui.notification.kept` borne donc l'attente : au-delà, la plus ancienne part. Une notification remplacée ne compte pas. Elle quitte l'écran quand macOS a pris la nouvelle. Elle part aussi avec sa remplaçante, si de plus récentes poussent celle-ci dehors.
24. **Trois réglages de plus** : `.sound` (éteint), `.while_in_front` (allumé), `.kept` (16). `.while_in_front` éteint, la notification va en silence dans le centre du système : elle ne se perd pas. 14.8 ne prévoit aucun réglage par genre : macOS montre les trois niveaux de la même façon, et la personne règle le reste dans les réglages du système.
25. **Le petit paquet est fait par une commande de l'outillage**, `dev.notification_bundle.create`, et retiré par `dev.notification_bundle.clear`. Il vit dans le dossier de compilation. L'éditeur écrit lui-même son paquet (`--app-bundle`) : la fiche du paquet garde une seule écriture. Le paquet contient aussi l'outil `t3dd`, qui connecte une IA : la commande le construit avec l'éditeur. L'outillage signe le tout sans identité, contrôle la signature, et ne refait rien si ni l'éditeur ni l'outil n'ont changé. Le choix 1 demande en plus que l'éditeur le fasse seul à la première notification : cette part reste due (« Attend »).
26. **Mesuré sur la machine macOS de GitHub, le 2026-12-24** (passage 51661964863, branche de mesure supprimée), avec un petit programme d'essai, non l'éditeur :

| Lancement du programme | Ce que macOS répond |
|------------------------|---------------------|
| nu, appel direct du centre | exception `bundleProxyForCurrentProcess is nil`, le programme s'arrête (code 134) |
| nu, par le service | aucun appel, refus |
| dans le paquet signé sans identité, par son chemin | la demande d'accord rend « non » sans demander ; la notification est refusée ; l'accord reste « jamais demandé » |
| le même paquet, par `open` | l'accord part de « jamais demandé » ; sans personne pour répondre, aucune réponse en 15 s ; la notification est prise ; l'accord se lit ensuite « refusé » |

   La signature sans identité suffit donc pour atteindre le centre. Il faut ouvrir le paquet par `open`. Aucune notification n'a été vue à l'écran.

27. **Windows : l'alerte est `MessageBoxW`, et non `rfd`** (14.6 nommait `rfd` 0.18). `rfd` ne ferme pas sa boîte sur une demande. Elle ne choisit pas non plus le bouton d'Entrée : une alerte destructive prendrait le mauvais. Le dossier est plus bas.
28. **Quel bouton de Windows répond à quelle demande.** Un bouton : OK. Deux : OK, Annuler. Trois : Oui, Non, Annuler. Le bouton `cancel` de la demande devient toujours Annuler, à la fin. Les autres gardent leur ordre. Le numéro rendu est celui de la demande.
29. **Nos mots restent lisibles sous Windows.** « Oui » ne dit pas ce qui est perdu. Dès deux boutons, le texte de la boîte finit donc par nos mots, numérotés dans l'ordre des boutons. Le titre de la demande ouvre ce texte ; la barre de la boîte porte le nom du programme.
30. **Un fil `t3dd-os-dialog` par alerte montrée** (14.7), créé à l'ouverture et fini à la réponse. L'alerte suivante de la même fenêtre attend la fin de ce fil : une boîte qui finit rend sa fenêtre à la personne, et la rendrait sous la boîte suivante. Le fil reçoit le numéro de la fenêtre, pas un porteur qui la garde vivante. `t3dd_platform` n'en donne pas hors de la surface. Windows contrôle ce numéro à chaque appel, et la ligne ferme l'alerte avant sa fenêtre.
31. **Fermer une alerte depuis un autre fil** : `WM_QUIT` va au fil de l'alerte, qui ne sert rien d'autre. Ce message finit toute boucle de Windows et attend dans la file du fil : il ne se perd pas si la boîte n'est pas encore ouverte. Mais une boîte finie ainsi laisse sa fenêtre sourde à la souris et au clavier : l'essai l'a montré. `EnableWindow` rend donc la fenêtre, une fois avant le message, pour qu'elle revienne devant, et une fois après la boîte. La porte de la précision 31 de la spec 404 garde l'ordre, dans la même écriture.
32. **Windows : les notifications passent par un fil à elles**, `t3dd-os-notifier`, créé au premier besoin : la première notification, ou la première lecture du choix de la personne. Le service de Windows répond parfois tard. Le fil principal ne l'attend jamais, sauf à la fin du programme (précision 40). Le fil dort sur sa file et finit avec le module.
33. **Le programme est inscrit à la première notification**, jamais par une lecture de l'état (`system_ui.status`, `system_ui.notification.status`). Une inscription qui échoue est refaite à la notification suivante. L'inscription va dans le registre de la personne : `HKEY_CURRENT_USER\Software\Classes\AppUserModelId\<identité>`, valeur `DisplayName`. La page de Microsoft montre la branche de la machine ; la bibliothèque de Microsoft écrit celle de la personne, qui ne demande aucun droit (source 12).
34. **Quatre réglages de plus** : `system_ui.notification.stop_wait_ms` (500 ; précision 40), `system_ui.app_id` et `system_ui.app_name` (vides par défaut), `system_ui.os_dialog_class` (`prompt`, la priorité normale de Windows). La partie 14.8 validée écrivait `background`, car « le fil ne fait qu'attendre la personne ». Ce n'est pas vrai d'une boîte : son fil la dessine et liste les dossiers, et une personne attend ce travail. Sous Windows, un fil sous la priorité normale n'a presque plus de cœur quand d'autres programmes les occupent tous (spec 003 de l'ordonnanceur, « Les fils qu'une personne attend »). Ce fil n'existe pas au repos, et celui des notifications dort. L'effet n'est pas mesuré. Vide, l'identité est celle que le programme se donne, sinon `Trillion3D.<nom du fichier>`. Un nom de fichier avec d'autres signes que ceux d'une identité y ajoute son empreinte : deux programmes ne partagent jamais une identité. L'éditeur se donne `dev.trillion3d.editor` et « Trillion3D », comme son paquet de macOS. Sous macOS, l'identité vient du paquet : ces deux réglages n'y ont pas d'effet.
35. **Windows ne demande rien à la personne.** Il dit seulement ce qu'elle a choisi dans ses réglages : `granted` ou `denied`. Avant la première notification, il peut ne rien dire : `unknown`. Une identité mal formée donne `system_ui.notification.failed`, jamais `no_bundle`.
36. **Une notification dont le temps passe va dans le centre de Windows.** Elle reste `shown`, comme sous macOS. Seule une personne qui la ferme donne `dismissed` avec l'origine `person`.
37. **Un clic se suit tant que le programme tourne** (14.6). Après la fin du programme, Windows demanderait un composant enregistré en plus : ce lot ne l'écrit pas.
38. **Le contrôle d'une branche `lot/windows-<nom>` montre de vraies alertes et de vraies notifications.** L'étape des menus de `lot.yml` lance aussi `window_alert` et `window_notification`. PowerShell cherche la boîte, lui remet une touche ou un clic, et relit le centre de Windows.
39. **La boucle des fenêtres part tout de suite sous Windows.** `winit` 0.30.13 attend encore un message après `exit()`, demandé dans `about_to_wait` : six minutes, vues sur la machine de GitHub. `t3dd_platform` lui dit donc, au même moment, de ne plus attendre. `window_notification` mesure ce départ.
40. **À la fin, les dernières notifications quittent le centre de Windows.** Leur fil les retire, puis finit. Quand le module s'éteint, la boucle des fenêtres regarde à chaque tour si ce fil a fini, sans se bloquer. Quand la boucle part avant, elle attend ce fil : le programme peut finir juste après, et ses fils avec lui. Les deux attentes durent au plus `system_ui.notification.stop_wait_ms`. La ligne des notifications demande elle-même ces retraits quand la boucle la lâche, sur chaque système. macOS les reçoit donc aussi ; il ne dit pas quand il les a faits (non vu sur un vrai Mac).
41. **Un texte trop long est coupé, et finit par « … ».** La boîte de message ne défile pas : un texte trop long pousserait les boutons hors de l'écran. Trois réglages bornent donc une alerte de Windows. `system_ui.os_dialog.text_lines_most` (20) et `.text_signs_most` (1200) comptent le titre et le message ensemble. `.button_signs_most` (80) compte les signes des mots d'un bouton, sur une ligne. Un signe est ce qu'une personne voit comme un seul : un emoji, une lettre avec ses accents. La coupe tombe entre deux signes, et « … » compte dans la limite. `unicode-segmentation` 1.13.3 (MIT ou Apache-2.0), sans dépendance et déjà tirée par `winit`, trouve ces signes : la bibliothèque standard de Rust ne le fait pas. Windows prend 5 Kio par notification : le titre, le corps et le bouton s'arrêtent avant. Le total est imposé ; le partage (1000, 3000 et 500 octets) est notre choix. Les commandes `list` rendent le texte entier.
42. **macOS : tant que sa question est ouverte, l'accord se dit `asking`.** `system_ui.notification.status` rend ce mot dans `authorization`.
    - **Le défaut, vu sur un vrai Mac** le 2026-12-25 (macOS 27.2) : macOS répondait « refusé » pendant que sa question attendait la personne. Elle n'avait rien refusé, et elle a autorisé ensuite. La mesure de la précision 26 montrait déjà ce « refusé » sans personne pour répondre.
    - **Ce que dit Apple** (source 14) : `notDetermined` vaut tant que la personne n'a pas choisi. Aucune des pages lues ne dit que `denied` se lit pendant la question.
    - **La règle** : une question part avec la demande d'accord, et finit avec la réponse de macOS. Entre les deux, seul un « accordé » lu est cru. Après un « accordé », tout est cru : macOS ne pose sa question qu'une fois. La personne peut donc accorder, puis refuser dans les Réglages, sans répondre à la question. Un « jamais demandé » lu ensuite annule cela : la personne a réinitialisé les notifications, et macOS la questionne de nouveau. Une notification fermée entre-temps ne ferme pas la question : macOS la montre encore.
    - **Le mot** : `not_asked` serait faux, car la personne est interrogée. `pending` est déjà la réponse de `wait` quand le délai passe.
    - **L'effet** : `path` reste `system`, sans raison de refus, tant que la personne n'a pas répondu. Windows ne pose pas de question : il ne dit jamais `asking`.
43. **Sous Linux, le service de notifications du bureau montre la notification** (choix 5 ; sources 15 et 16). Le réglage `system_ui.notification.linux_way` choisit la voie :

    | Valeur | Voies essayées, dans l'ordre |
    |--------|------------------------------|
    | `auto`, par défaut | hors d'un bac à sable : le service ; dans un bac à sable (Flatpak, Snap) : le portail, puis le service |
    | `service` | le service seul |
    | `portal` | le portail seul |

    - Hors d'un bac à sable, le portail ne connaît pas le programme. Il peut prendre une notification et ne rien montrer, sans le dire (source 17). `auto` ne le prend donc pas.
    - Le champ `way` dit la voie prise, dans `wait`, `list` et `status` : `service` ou `portal`.
44. **Le portail est appelé par `zbus`, et non par `ashpd`.** `ashpd` 0.14.3 reconnaît le bac à sable. Il ne sait pas demander une notification sans son. Il rend aussi la version 1 pour un portail qui ne répond pas. Aucune bibliothèque ni option ne s'ajoute.
45. **Deux raisons de refus de plus**, chacune avec son conseil. L'événement `refused` les porte par les mots 5 et 6.
    - `system_ui.notification.no_service` : rien ne montre de notification, ou le programme tourne sans session de bureau.
    - `system_ui.notification.silent` : le bureau ne répond pas à temps.
46. **Chaque question au bureau a un délai** : `system_ui.os_dialog.portal_answer_ms`, déjà là pour les boîtes de fichiers. La connexion au bus, son délai et la lecture d'un refus vivent une seule fois, dans `src/bus.rs`. Un service qui répond après ce délai peut encore montrer une notification dite refusée : le bureau ne permet pas de la reprendre sans son numéro. Le portail la connaît par notre nom : elle lui est retirée. Un délai changé sert à la notification suivante, dès que le bureau n'en montre plus aucune du programme : une connexion garde le sien.
47. **Un fil à part sert les notifications**, le même code sous Windows et sous Linux (`asker.rs`). Il dort entre deux appels et entre deux signaux du bureau. Une question en cours est abandonnée quand la fin a trop attendu (`system_ui.notification.stop_wait_ms`).
    - **Sa classe est `system_ui.os_dialog_class`, `prompt` par défaut, sous Linux aussi** : une gentillesse de 0, celle d'un programme ordinaire. Une personne attend la notification. Le fil dort au repos : cette classe n'y coûte rien.
    - Avec `economy`, il aurait une gentillesse de 10. Sur une machine chargée, sa part serait 110 contre 1 024 (spec 003 de l'ordonnanceur). La fin du programme, bornée à 500 ms, pourrait alors laisser une notification au bureau.
    - Un seul réglage garde ainsi un seul défaut sur les deux systèmes. L'effet n'est pas mesuré.
48. **Ce que dit la fin d'une notification** :

    | Ce qui arrive | Réponse |
    |---------------|---------|
    | un clic sur le corps ou sur le bouton | `activated`, origine `person` |
    | la personne la ferme (raison 2 du service) | `dismissed`, origine `person` |
    | son temps passe, ou une autre raison du service | `dismissed`, origine `system` |
    | le service ou le portail part, ou le bus tombe | `dismissed`, origine `system` |

    - Le portail ne dit pas qu'une personne ferme une notification : elle reste `shown`.
    - Un signal arrivé avant la réponse qui donne un numéro parle d'une autre notification : il est ignoré. Un signal d'un autre service que celui qui l'a prise aussi : un service qui prend la place d'un autre redonne les mêmes numéros.
49. **Les mots de la personne restent des mots.** Un service qui lit du balisage reçoit un corps échappé. Un autre reçoit le texte simple. Un bouton est envoyé seulement à un service qui sait en montrer.
50. **Le son et la notification silencieuse.** `suppress-sound` part toujours avec la notification. Le nom du son est `message-new-instant`. Avec `.while_in_front` éteint et le programme devant, l'urgence est basse et sans son. GNOME la met dans sa liste seule (source 18) ; un autre bureau peut la montrer. Le portail reçoit `display-hint: tray` à partir de sa version 2.
51. **Linux ne dit pas ce que la personne a choisi** : `authorization` vaut `unknown`. Il vaut `denied` quand le portail refuse au nom de la personne. `bundle` est `system_ui.app_id`, sinon l'identité tirée du nom du programme. Le bureau la reçoit comme nom du fichier `.desktop`.
52. **`status` ne lance aucun service.** Il demande au bus si une voie est présente ou peut être lancée. La première lecture peut encore dire `system` : la réponse arrive après elle.

## Suite du 2026-12-31

- **53. La voie `zenity` des alertes de Linux.** Le réglage est `system_ui.os_dialog.linux_alert`, et non `system_ui.alert.linux` : il est à côté de `linux_file_box`. Il vaut `absent` par défaut, ou `zenity`. Une alerte `person_only` ne va jamais au programme. Entrée presse le bouton que dit la demande. Échap et la fermeture donnent le bouton qui ne perd rien. Un programme absent, ou qui ne montre rien, laisse l'alerte à l'interface (`absent`).
- **54. `system_ui.notification.clear` sous Windows** retire les notifications, puis le nom du registre. Il rend l'identité et le nom. Il ôte la clé seulement si rien d'autre n'y est. La notification suivante inscrit le programme de nouveau. Ailleurs, la commande refuse.
- **55. `system_ui.notification.list`** dit aussi les dernières notifications finies (`over`), et si une personne les a touchées (`by_person`).
- **56. `.while_in_front` éteint sous Windows** compte aussi une boîte du programme qui a le clavier.

## Dossier de l'`unsafe` des alertes de Windows

1. **Recherche, le 2026-12-25.** Mots cherchés : « MessageBox close from another thread », « timed message box WM_QUIT modal loop », `rfd message dialog`, `winsafe MessageBox`. Sources : 9 à 11 et 13 de la liste plus bas.
2. **Pourquoi rien ne convient.**

   | Voie | Pourquoi elle ne suffit pas |
   |------|------------------------------|
   | `rfd` 0.18, déjà dans le dépôt | Aucun appel ne ferme la boîte. Le bouton d'Entrée ne se choisit pas : le premier est pris, même s'il fait perdre le travail. |
   | `winsafe` | Ouvrir la boîte y est sûr. Poster un message y est `unsafe` (dossier de la spec 404). Paquet neuf, et seconde écriture des liaisons de Windows. |
   | `windows` 0.62.2, déjà dans le dépôt | Chaque appel de `user32` y est `unsafe`. C'est la voie prise. |

3. **Les appels**, dans `crates/t3dd_win32_bridge/src/system_alert.rs` (`MessageBoxW`) et `box_thread.rs` (les autres, partagés avec la spec 406), un par bloc :

   | Appel | Ce qui le rend juste |
   |-------|-----------------------|
   | `MessageBoxW` | Les deux textes finissent par un zéro et vivent jusqu'au retour. Windows contrôle le numéro de la fenêtre : une fenêtre partie ne montre rien. |
   | `PeekMessageW` sans retrait | Le pointeur est celui d'une valeur locale, valide pendant l'appel. L'appel crée la file du fil (source 10). |
   | `GetCurrentThreadId` | Ne prend rien, n'échoue jamais. |
   | `EnableWindow` | Prend un numéro de fenêtre, que Windows contrôle : celui d'une fenêtre partie ne change rien. Il se demande de tout fil. |
   | `PostThreadMessageW` avec `WM_QUIT` | Le message ne porte aucun pointeur. Windows contrôle le numéro du fil. La porte ne poste rien après la fin de la boîte : le numéro ne peut pas être celui d'un autre fil. |

Les notifications de Windows n'ont aucun `unsafe` : les projections de `windows` et `windows-registry` sont sûres.

## Dossier de l'`unsafe` des notifications

1. **Recherche, le 2026-12-24, reprise le 2026-12-25.** Quatre questions ont été posées.
   - Une bibliothèque offre-t-elle déjà ces appels sans `unsafe` chez nous ? Mots cherchés sur crates.io : `UNUserNotificationCenter` et `macos notification`. Cinq bibliothèques sont dans le tableau du point 2. Les autres réponses n'ont été lues que par leur résumé.
   - Une version plus récente existe-t-elle ? Non : 0.3.2, du 2025-10-04, est la dernière d'`objc2-user-notifications`. `objc2` 0.6.5 et `block2` 0.6.2 sont aussi les dernières.
   - `objc2` permet-elle de réaliser un protocole sans `unsafe` ? Non : `define_class!` demande un `unsafe` pour la classe mère, pour chaque méthode et pour chaque protocole.
   - Les pages d'Apple donnent-elles le texte des deux constantes de P219 ? Non : elles donnent leur nom et leur type, jamais leur valeur.

   Sources lues :
   - [`objc2-user-notifications` 0.3.2](https://crates.io/crates/objc2-user-notifications), et les en-têtes de la liaison dans ses fichiers ;
   - [`objc2`](https://crates.io/crates/objc2), [`block2`](https://crates.io/crates/block2), et la page de [`define_class!`](https://docs.rs/objc2/0.6.5/objc2/macro.define_class.html), partie « Safety » ;
   - [`user-notify`](https://crates.io/crates/user-notify), [`notify-rust`](https://crates.io/crates/notify-rust) et [`mac-notification-sys`](https://crates.io/crates/mac-notification-sys) : fiche et dépendances ;
   - [`mac-usernotifications`](https://crates.io/crates/mac-usernotifications), sa [documentation](https://docs.rs/mac-usernotifications/0.3.1/mac_usernotifications/) et son [délégué](https://docs.rs/mac-usernotifications/0.3.1/src/mac_usernotifications/delegate.rs.html) ;
   - [`usernotifications-rs`](https://crates.io/crates/usernotifications-rs), ses [fonctions rappelées](https://docs.rs/usernotifications-rs/0.6.0/usernotifications/center/struct.UserNotificationCenterCallbacks.html) et son [script de construction](https://docs.rs/crate/usernotifications-rs/0.6.0/source/build.rs) ;
   - les pages d'Apple : [`UNUserNotificationCenterDelegate`](https://developer.apple.com/documentation/usernotifications/unusernotificationcenterdelegate), [`getNotificationSettings`](https://developer.apple.com/documentation/usernotifications/unusernotificationcenter/getnotificationsettings(completionhandler:)), [`UNNotificationDefaultActionIdentifier`](https://developer.apple.com/documentation/usernotifications/unnotificationdefaultactionidentifier), [`UNNotificationDismissActionIdentifier`](https://developer.apple.com/documentation/usernotifications/unnotificationdismissactionidentifier).
2. **Pourquoi rien ne convient.** Le mainteneur a accordé `objc2-user-notifications`, et aucune autre bibliothèque neuve.

| Piste | Raison qui l'écarte |
|-------|---------------------|
| `user-notify` 0.4.2 | licence LGPL-3.0, refusée par `deny.toml` ; tire `tokio` |
| `notify-rust` 4.19.1 | sous macOS, passe par `mac-notification-sys` ou `mac-usernotifications` ; dépendance non accordée |
| `mac-notification-sys` 0.6.16 | dépendance non accordée ; enveloppe `NSUserNotificationCenter`, l'ancien centre, d'après la page de `mac-usernotifications` |
| `mac-usernotifications` 0.3.1 | interface sûre, licence MIT ou Apache-2.0. Devant, elle montre toujours la bannière et le son : `.sound` et `.while_in_front` ne pourraient rien changer. Elle ajoute un fil d'exécution. Dépendance non accordée |
| `usernotifications-rs` 0.6.0 | interface sûre, licence MIT ou Apache-2.0, clic et affichage devant compris. Sa construction compile du Swift et demande Xcode 16. Dépendance non accordée |
| `objc2-user-notifications` seule, sans `unsafe` | l'envoi et le retrait sont sûrs. Le clic exige un objet qui réalise un protocole : `objc2` ne le permet que par `unsafe`. L'accord se lit par un pointeur |

   `usernotifications-rs` est donc la seule piste sans `unsafe` chez nous qui semble couvrir tout le besoin. Elle n'a pas été essayée. Son `unsafe` existe aussi, mais dans son propre code. L'agent qui conduit a tranché le 2026-12-25 : elle n'est pas retenue. Chaque construction du moteur compilerait du Swift et demanderait Xcode 16. Le mainteneur a accordé la liaison, et rien d'autre.

3. **Ce que le code enveloppe, et ce qui le tient.**

| Ligne | Appel | Ce qui le tient |
|-------|-------|-----------------|
| P216 | la classe qui reçoit le clic, et son `init` | classe mère `NSObject`, un seul constructeur |
| P217 | les deux protocoles réalisés | toutes les méthodes du second sont facultatives |
| P218 | les deux méthodes appelées par le système | champs `Send` et `Sync`, rien de gardé |
| P219 | deux chaînes constantes du système | posées au chargement, jamais récrites |
| P220 | les réglages reçus par un pointeur | emprunt fini dans le bloc |

   **Raison de P219.** Le code compare l'identifiant reçu aux deux constantes du système, et non à un texte recopié. Apple ne publie pas ce texte. S'il changeait, une copie ne reconnaîtrait plus le clic, sans aucune erreur. Lire une constante d'une bibliothèque du système demande un `unsafe` en Rust.

La crate est déjà dans la liste des crates-frontière. L'agent qui conduit y a ajouté le nom de la bibliothèque le 2026-12-25.

## Sources (macOS, API publiques seulement ; lues le 2026-12-24)

1. Les boutons : [`addButton(withTitle:)`](https://developer.apple.com/documentation/appkit/nsalert/addbutton(withtitle:)). Le premier bouton reçoit Entrée ; seul un bouton nommé « Cancel », en anglais, reçoit Échap ; `tag` choisit le code rendu.
2. La feuille : [`beginSheetModal(for:completionHandler:)`](https://developer.apple.com/documentation/appkit/nsalert/beginsheetmodal(for:completionhandler:)) et [`beginSheet(_:completionHandler:)`](https://developer.apple.com/documentation/appkit/nswindow/beginsheet(_:completionhandler:)). « The runloop does not enter any special mode to accomplish this ».
3. La fermer : [`endSheet(_:returnCode:)`](https://developer.apple.com/documentation/appkit/nswindow/endsheet(_:returncode:)) et [`sheetParent`](https://developer.apple.com/documentation/appkit/nswindow/sheetparent).
4. Le bouton qui fait perdre : [`hasDestructiveAction`](https://developer.apple.com/documentation/appkit/nsbutton/hasdestructiveaction).
5. La souris tenue : [`pressedMouseButtons`](https://developer.apple.com/documentation/appkit/nsevent/pressedmousebuttons).
6. Le paquet : [`bundleIdentifier`](https://developer.apple.com/documentation/foundation/bundle/bundleidentifier).
7. Les notifications : [`UNUserNotificationCenter`](https://developer.apple.com/documentation/usernotifications/unusernotificationcenter), [`requestAuthorization(options:completionHandler:)`](https://developer.apple.com/documentation/usernotifications/unusernotificationcenter/requestauthorization(options:completionhandler:)) (« Subsequent calls to this method don't prompt the person again »), [`add(_:withCompletionHandler:)`](https://developer.apple.com/documentation/usernotifications/unusernotificationcenter/add(_:withcompletionhandler:)), [`UNUserNotificationCenterDelegate`](https://developer.apple.com/documentation/usernotifications/unusernotificationcenterdelegate).
8. Le retrait par la personne : [`UNNotificationDismissActionIdentifier`](https://developer.apple.com/documentation/usernotifications/unnotificationdismissactionidentifier). « Ignoring a notification or flicking away a notification banner doesn't trigger this action ».

Sources de la part Windows, lues le 2026-12-25 :

9. [`MessageBoxW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-messageboxw) : les jeux de boutons, le bouton par défaut, Échap.
10. [`PostThreadMessageW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postthreadmessagew) : la file du fil doit exister, et `PeekMessage` la crée.
11. Raymond Chen, Microsoft, [« Modality, part 3 »](https://devblogs.microsoft.com/oldnewthing/20050222-00/?p=36393) : « a WM_QUIT message always breaks the modal loop ». Sa [partie 7](https://devblogs.microsoft.com/oldnewthing/20050301-00/?p=36333) ferme une boîte de message par ce moyen.
    [`EnableWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enablewindow) : la fenêtre se rend avant que la boîte parte, sinon une autre passe devant.
12. L'inscription d'un programme sans paquet : la bibliothèque de Microsoft, [`ToastNotificationManagerCompat`](https://github.com/CommunityToolkit/WindowsCommunityToolkit/blob/main/Microsoft.Toolkit.Uwp.Notifications/Toasts/Compat/ToastNotificationManagerCompat.cs). La page de Microsoft de la source DS9 de 14.x ne répond plus à son adresse.
13. Les pages de [`ToastNotification`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.notifications.toastnotification) (`Tag`, `Group`, `SuppressPopup`, `Activated`, `Dismissed`) et de [`ToastNotifier.Setting`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.notifications.toastnotifier.setting).

Source ajoutée après l'essai sur un vrai Mac :

14. L'accord (lues le 2026-12-26) : [`UNAuthorizationStatus.notDetermined`](https://developer.apple.com/documentation/usernotifications/unauthorizationstatus/notdetermined) (« The user hasn't yet made a choice about whether the app is allowed to schedule notifications »), [`denied`](https://developer.apple.com/documentation/usernotifications/unauthorizationstatus/denied), [`getNotificationSettings(completionHandler:)`](https://developer.apple.com/documentation/usernotifications/unusernotificationcenter/getnotificationsettings(completionhandler:)) et la page [« Asking permission to use notifications »](https://developer.apple.com/documentation/usernotifications/asking-permission-to-use-notifications).

Sources de la part Linux (lues le 2026-12-26) :

15. [Protocole des notifications de freedesktop.org](https://specifications.freedesktop.org/notification-spec/latest/protocol.html) : `Notify`, `replaces_id`, les capacités, les quatre raisons de `NotificationClosed`.
16. [Portail des notifications](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Notification.html), version 2 : `sound`, `display-hint`, `ActionInvoked`. Aucun signal ne dit une fermeture par la personne.
17. `xdg-desktop-portal` 1.20.0, `src/notification.c` : un refus de la personne donne `NotAllowed` ; une erreur du bureau derrière le portail ne remonte pas.
18. GNOME Shell, `messageTray.js` et `notificationDaemon.js` : une urgence basse n'a pas de bannière ; `desktop-entry` et `sound-name` sont lus.

## Attend

- **La fin de l'essai sur un vrai Mac.** La première part est faite (« Rapport »). Restent à voir :
  - le résultat d'un clic sur le bouton (`by_action: true`) : le clic a eu lieu, la réponse n'a pas été lue ;
  - le son ;
  - le refus de la personne ;
  - `authorization: asking` pendant que la question de macOS est ouverte (précision 42) ;
  - la question ignorée, puis l'accord changé dans les Réglages : macOS rend-il sa réponse à la demande ? Sinon, un refus fait là se lit `asking`, et une notification demandée avant l'accord reste `asked` ;
  - la notification montrée quand l'éditeur est derrière. Elle donnera `notification_delivered_while_editor_is_behind`.
- **Le paquet fait par l'éditeur seul** à la première notification (choix 1), avec `system_ui.notification.clear` et `system_ui.notification.dev_bundle`. Un programme déjà lancé hors du paquet ne peut pas y entrer : il faut le rouvrir depuis le paquet. L'outil de la précision 25 sert d'ici là.
- **Trois promesses de la spec 011 sur ce paquet** (14.9, défaut D10) restent dues :
  - Le paquet ne copie pas le programme : il contient un lien. Il reste à vérifier que la signature locale admet un lien. Aujourd'hui, l'éditeur copie son programme dans le paquet.
  - Le paquet se refait seulement quand une notification est demandée. Aujourd'hui, une commande le demande. L'outil compare l'empreinte du contenu du programme (2026-12-31).
  - Le temps de la pose du paquet se publie. La commande le dit (`took_ms`, 2026-12-31). Aucun chiffre n'est encore publié.
- La notification reçue avant le démarrage : Apple demande l'objet qui reçoit le clic avant la fin du lancement. Ici, il est posé au premier besoin. Un clic sur une notification d'une session finie n'est donc pas suivi.
- **Windows** : la part est écrite. Restent dus :
  - L'essai sur un vrai Windows, devant une personne : la notification à l'écran, le clic sur elle et sur son bouton, le clic depuis le centre, le son, et `.while_in_front` éteint.
  - Les boutons à nos mots, et l'alerte `person_only` : ils attendent le manifeste (14.13, livraison).
  - L'icône du programme sur ses notifications : elle attend l'icône du programme.
- **Linux** : la part des notifications est écrite. Restent dus :
  - Alertes : le dialogue de l'interface, dans sa propre fenêtre (choix 4). Le service répond déjà `absent`. La voie `zenity` est écrite (précision 53).
  - L'essai sur un vrai bureau (GNOME, KDE Plasma), devant une personne : la notification à l'écran, le clic sur elle et sur son bouton, le son, et `.while_in_front` éteint.
  - L'essai dans un vrai bac à sable (Flatpak) : l'essai de GitHub choisit le portail par le réglage.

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
| **Avis de fin de travail** | signaler dans le système la fin d'un travail long | oui | personne | oui | tout | spec 405 (issue 333) |

## Rapport

**Suite du 2026-12-31**

- **Fautes vues rouges** sous Linux (52967550040) : `person_only_alert_never_uses_zenity`, `each_button_of_the_program_is_one_of_the_alert`, `a_clear_goes_before_the_next_notification`. Sous Windows (52967588136), avec une vraie notification : `window_notification` dit « the registry keeps the program ».
- **Contrôle complet du lot** sous Linux : vert (52966253468). `alerts_by_the_program` y joue le programme `zenity` par un script, sur une vraie fenêtre.
- **Non prouvé** : le vrai programme `zenity`. Ses options, ses numéros de fin et ce qu'il écrit sont lus dans son code, versions 3.44.0 et 4.0.1 (2026-12-31) : <https://gitlab.gnome.org/GNOME/zenity/-/tree/4.0.1/src>. Aucune personne n'a pressé une de ses alertes.
- **Défaut trouvé par cette lecture, corrigé** : un signe `\` était écrit deux fois. Avec `--no-markup`, `zenity` montre le texte tel quel. L'essai `each_button_of_the_program_is_one_of_the_alert` le garde.
- **Défaut trouvé par la revue, corrigé** : sans programme `zenity`, son fil pouvait rendre l'alerte avant la fin du tour. Le tour écrivait alors « ouverte » : personne ne voyait l'alerte. Essai : `an_alert_its_thread_leaves_at_once_is_the_interface_s`, vu rouge sous Linux (52983922913).
- **Limite** : la version 3 ne lit pas la marque `_` sur le bouton qu'Entrée presse. Un signe `_` dans les mots de ce bouton y paraît deux fois.

**Les alertes sont faites sous macOS. L'envoi des notifications sous macOS est écrit, et essayé en partie sur un vrai Mac. La part Windows est écrite, et attend l'essai d'une personne pour le clic. La part Linux des notifications est écrite, et essayée contre un bureau joué par l'essai ; ses alertes vont à l'interface, ou à `zenity` si le projet le choisit (précision 53)** : la ligne du plan reste ouverte.

- **Relecture complète** : faite par un agent neuf. Ses défauts sont corrigés : une attente recréée sans fin, un arrêt du moteur retardé, une boîte posée sur la mauvaise fenêtre.
- **Conformité** : aucun écart bloquant. Les écarts relevés sont corrigés, ou écrits dans les précisions.
- **Contrôles sur GitHub** : 51602292248 (macOS et Linux) ; 51584922165 (macOS, Linux et Windows) ; 51580516317 (essais en vraie fenêtre sous macOS, et six fautes vues rouges).
- **Notifications sous macOS, contrôles sur GitHub** : 51680496132 (macOS et Linux) ; 51680500173 (macOS, Linux et Windows) ; 51661964863 et 51664822061 (mesures de la précision 26, outil du paquet lancé sur l'éditeur, dix-sept fautes posées). Après la relecture : 51701382956 (macOS et Linux) ; 51701387863 (macOS, Linux et Windows).
- **Fautes** : quinze ont été vues rouges du premier coup ou après la correction de l'outil. Deux sont d'abord restées vertes : une notification remise avant l'accord, et la marche à suivre oubliée. Les deux essais ont été renforcés, puis vus rouges.
- **Fautes reposées après la relecture**, le 2026-12-25 : passage 51724133232, sur la machine macOS de GitHub, branche de mesure jamais fusionnée. Quatorze essais passent sur le code sain. Dix-huit fautes ont été posées, dix-huit ont été vues rouges. Elles couvrent :
  - les six essais ajoutés par la relecture, et ceux qu'elle a récrits ;
  - la plus ancienne gardée, l'arrêt du module, l'affichage devant, l'indication oubliée ;
  - la lecture du dossier `.app` (identifiant juste, dossier faux) ;
  - les mots des événements `activated` et `dismissed` ;
  - le titre fait de signes invisibles, refusé par la commande, pour une notification et pour une alerte.
- **Notifications, relecture complète** : faite par des agents neufs. Ses défauts sont corrigés :
  - une notification remplacée partait avant la nouvelle, et en poussait une autre dehors ;
  - une notification pouvait rester à l'écran après l'arrêt du module ;
  - une notification arrivée devant, `.while_in_front` éteint, se perdait sans un mot ;
  - un titre fait de signes invisibles passait, pour une notification comme pour une alerte ;
  - l'état lu après un refus ne se relisait pas.
- **Notifications, conformité de la part macOS** : le contrôle a relevé des écarts de texte et d'essais. Ils sont corrigés : le dossier de l'`unsafe`, trois promesses non dites, les fautes à reposer, deux essais manquants, un commentaire faux. Restent dues les promesses des précisions 15 et 25, celles du paquet (« Attend »), et l'essai sur un vrai Mac. La relecture de l'état après un refus n'a pas d'essai propre.
- **Part Windows, contrôles sur GitHub**, le 2026-12-25 : 51809047478 (Windows) et 51809047666 (macOS et Linux). Un seul essai y échoue, et `develop` l'a sans ce lot : les synonymes de l'éditeur (demande 393). Les vraies alertes et les vraies notifications passent sur la machine Windows.
- **Part Windows, fautes vues rouges** : six pour les alertes (51805950611), cinq pour les notifications et le départ de la boucle (51801409393), cinq pour les essais unitaires, sur le Mac : identité non contrôlée, son inversé, nom du programme avant le réglage, mots des boutons dans le mauvais ordre, bouton d'Entrée faux. Une faute reste verte : deux boîtes à la fois sur une fenêtre, car le recouvrement dure trop peu.
- **Part Windows, deux défauts trouvés par ces essais et corrigés** : une alerte fermée par une commande laissait sa fenêtre sourde (précision 31) ; la boucle des fenêtres partait six minutes trop tard (précision 39).
- **Part Windows, relecture complète**, le 2026-12-25 : faite par des agents neufs, en quatre tours. Le dernier ne trouve aucun défaut. Défauts corrigés :
  - la lecture de l'état inscrivait le programme dans le registre, et disait « accordé » sans réponse de Windows ;
  - une inscription échouée n'était jamais refaite ;
  - les dernières notifications pouvaient rester dans le centre après la fin du programme ;
  - un texte trop long faisait refuser la notification ; un message trop long pouvait pousser les boutons d'une alerte hors de l'écran ;
  - deux programmes au nom sans signe simple partageaient une identité ;
  - une alerte ouverte pendant l'arrêt du module pouvait rester à l'écran.
- **Part Windows, après la relecture** : 51818710618 (Windows). Les vraies alertes et les vraies notifications passent ; seul l'essai de la demande 393 échoue.
- **Part Windows, fautes de la relecture vues rouges** : l'inscription par une lecture (51814498159), le texte non coupé (51819021619). Une faute reste verte : la fenêtre rendue seulement sans bouton (51819021619). Windows répond donc sans bouton à une boîte fermée par `WM_QUIT`.
- **Part Windows, contrôles de la tête relue** (`11e19fbb2`) : 51834336998 (macOS et Linux) et 51834337414 (Windows), rouges pour la demande 393 seule. Le passage précédent sur macOS et Linux, 51818710531, échouait aussi à `fmt` et à `dev.hardcoded.check` ; les deux sont corrigés dans cette tête.
- **Part Windows, une correction sans essai** : l'alerte ouverte pendant l'arrêt du module. L'arrêt doit tomber entre l'ouverture du fil et le contrôle de la vie du module, quelques instructions plus loin : aucun essai ne sait le provoquer. L'essai de la porte prouve seulement qu'une boîte fermée avant de s'ouvrir ne se montre pas.
- **Part Windows, fautes des corrections vues rouges** : l'inscription refusée jamais refaite (51841461800, Windows) ; sur le Mac, les mots d'un bouton non coupés, le titre non compté, les lignes non comptées.
- **Part Windows, conformité**, le 2026-12-25 : verdict « fusionnable », avec neuf écarts mineurs, corrigés ensuite.
- **Part Windows, relecture des corrections**, le 2026-12-25 : faite par des agents neufs. Défauts corrigés :
  - la coupe pouvait tomber dans un emoji ou entre une lettre et son accent ;
  - « … » dépassait d'un signe la limite d'une alerte ;
  - un bouton dont les mots commencent par une fin de ligne montrait seulement « … » ;
  - l'aide disait encore les limites fixes ;
  - l'essai de l'inscription refusée gardait le refus dans le registre s'il s'arrêtait avant sa fin.
- **Notifications, essai sur un vrai Mac**, le 2026-12-25 (macOS 27.2, tête `0c0e73f45`), dans un vrai paquet d'application :

| Geste | Résultat |
|-------|----------|
| la personne autorise les notifications | réussi : la demande devient `shown`, l'accord se lit `granted` |
| la notification s'affiche | réussi |
| `system_ui.notification.destroy` la retire | réussi : `dismissed`, origine `command` |
| une notification en remplace une autre (`replaces`) | réussi |
| le programme se ferme | réussi, sans plantage |
| la personne clique sur le bouton « Montrer » | **non prouvé** : le clic a eu lieu, puis la personne a fermé la fenêtre. Le programme s'est fermé avant la lecture de la réponse. Personne n'a lu `by_action: true`. |
| le son | non essayé |
| la personne refuse | non essayé |

- **Notifications, second essai sur un vrai Mac**, le 2026-12-27 (macOS, éditeur compilé à `34863c4ae`) :

| Geste | Résultat |
|-------|----------|
| le mainteneur clique sur le corps de la notification | réussi : `activated`, `by_action: false`, `origin: person` |
| le mainteneur ferme une notification | **écart** : la demande est restée `pending`, sans `dismissed`. Cause non cherchée. L'aide dit que macOS ne le signale pas toujours. |
| la personne clique sur le bouton « Montrer » | non essayé |

- **Le défaut trouvé par le premier essai** : à 22 h 49, l'accord se lit `not_asked`, puis la notification est demandée. À 22 h 50, la question de macOS attend encore, et l'accord se lit `denied`. À 23 h 07, la personne autorise, et l'accord se lit `granted`. La précision 42 donne la correction.
- **Les essais de la correction** : `an_open_question_is_no_refusal`, `a_no_of_the_person_is_a_refusal`, `a_refusal_after_a_yes_is_said_with_the_question_open` et `a_program_reset_is_asked_about_as_the_first_time`. Quatre fautes ont été vues rouges, sur le Mac : le « refusé » de macOS cru pendant la question, la question jamais fermée, un refus fait dans les Réglages après un accord, lu `asking`, et la question d'un programme réinitialisé, lue `denied`. Ils jouent les réponses de macOS sans l'appeler. L'appel vrai (`SystemCenter::ask`) n'a pas d'essai : seul un vrai Mac le prouvera.
- **Part Linux des notifications**, le 2026-12-26 : `tests/desktop_notification.rs` joue le service de notifications du bureau, puis son portail, sur un vrai bus de session, avec de vraies fenêtres de X11. L'étape des boîtes de fichiers de `lot.yml` le lance.

| Cas | Ce que l'essai prouve |
|-----|-----------------------|
| `service` | sans service : refus `no_service` ; les mots envoyés ; le bouton, le corps, la fermeture par la personne, la fin du temps ; le remplacement à la même place ; un service muet : refus `silent` ; un délai baissé pendant la marche ; un autre service qui redonne le même numéro ; un service qui part, puis un autre ; la fin de la boucle avec un bureau muet |
| `quiet` | le son ; l'urgence basse et le silence quand le programme est devant ; l'arrêt du module retire tout |
| `portal` | le portail absent alors que le service est là ; les mots envoyés, le bouton ; le refus `NotAllowed` ; le portail qui répond trop tard, et la notification retirée ; le portail qui part |
| `end` | la fin du programme retire la notification du bureau |

- **Part Linux, Wayland** : une notification ne connaît aucune fenêtre, et la voie est la même. Le Wayland de GitHub ne met aucune fenêtre devant : l'essai y serait sans objet.
- **Part Linux, fautes vues rouges** (51912086654) : le balisage non échappé, le remplacement sans le numéro, la fermeture d'une personne dite du système, le départ du service ignoré, le délai trop long, l'absence de service tue, le programme devant ignoré, le refus du portail mal lu, la dernière notification laissée au bureau, la fin qui n'attend pas le retrait. Deux autres (51914633766) : une question gardée après la fin, la boucle qui attend trop un bureau muet. Trois à la relecture (51920279332) : le signal d'un autre service cru, le délai de la première connexion gardé, la notification prise trop tard laissée au portail. Sans faute, cette boucle finit en 0,5 s, le réglage `stop_wait_ms`.
