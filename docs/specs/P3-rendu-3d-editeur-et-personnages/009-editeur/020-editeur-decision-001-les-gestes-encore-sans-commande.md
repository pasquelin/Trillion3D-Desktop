# editeur — amendement 1
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 1 — ce que la finition de l'aperçu a fait (2026-12-05)

| | |
|---|---|
| **Écrit par** | l'architecte, le 2026-12-05, d'après la conformité de la finition (`.claude/worktrees/comptes-rendus/conformite/editeur-finition-2026-12-05.md`, M3 à M8 et m2) et le compte rendu de sa relecture complète (`.claude/worktrees/comptes-rendus/full-review-finition-2026-12-04.md`) |
| **Code lu** | branche `apercu/finition`, tête `90e4c6d5e` (`examples/p2-apercu/src/` : `app.rs`, `command.rs`, `navigation.rs`, `session.rs`, `theme.rs`) |
| **Repris** | le 2026-12-05 après sa conformité (`.claude/worktrees/comptes-rendus/conformite/editeur-amendement-1-conformite-2026-12-05.md` : G1, M1 à M8, m1 à m7, tous versés, mot pour mot sauf où dit ; décisions du conducteur sur G1, M3 et le point 7) |
| **Nature** | amendement de précision : il écrit ce que le code fait et ce que le conducteur a tranché en l'absence du mainteneur (DEC-090, DEC-277) ; **aucune promesse n'est retirée** (DEC-264) : chaque restriction est un écart suivi au §13.1, avec ce qui la lève |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité (l'écart moyen et le mineur de la seconde versés mot pour mot), en l'absence du mainteneur (DEC-090) ; la question du §13.4 lui reste posée |

**Point 1 — un geste abandonné au début de la fabrication d'un monde (M3, M1).** Quand un monde
commence à se faire (`editor.swarm.add`, par la fenêtre, une touche, un menu du système, le terminal), les
commandes qui modifient le monde sont refusées (`editor.making`) jusqu'à sa fin. Ce qui était en cours se
traite selon sa nature :

- (a) **un geste tiré** — la position tirée dans son champ, une poignée de la vue, la couleur tirée dans le
  sélecteur — est **abandonné et remis en place** : l'entité reprend la valeur qu'elle avait au début du
  geste, écrite directement sur le monde (`app.rs` `give_up_edits`, puis `GivenUp::put_back` par
  `swarm.place` et `swarm.paint`), **sans commande, sans pas d'annulation, sans ligne de journal**.
  Décision du conducteur (DEC-090 ; DEC-277, la logique de l'éditeur étudié, non encore lue : `[à vérifier]` par le lecteur-spec,
  spec §18). Pourquoi pas une commande : la fabrication refuse
  justement les commandes qui modifient le monde, et la remise d'un geste jamais validé n'est pas une
  action de la personne ; passer par une commande ferait soit refuser la remise, soit ouvrir une porte
  dans la règle de refus. C'est la **seule écriture sur le monde hors d'une commande** : elle entre à
  l'inventaire du §9 (« Les gestes encore sans commande »), avec ce que le pas 2 en fait (l'essai
  `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` la nomme comme seule exception admise et
  rougit sur toute autre), et à l'écart du §13.1, levé au pas 6, où le geste est une transaction ouverte
  du moteur que le début de la fabrication annule par le moteur lui-même. Les autres remises en place
  (Échap, perte du focus pendant un geste) restent des commandes ;
- (b) **un texte en cours de frappe** — le nom dans les Détails, le renommage d'une ligne de l'arbre, la
  position tapée, la saisie hexadécimale ou par canal de la couleur — **n'est pas jeté** : il est validé au
  moment où la fenêtre appelle la demande du monde, comme quand on quitte le champ (spec §18.5), chacun par
  sa commande ordinaire et pour l'entité pour laquelle il a été tapé, appliqué avant le monde par la même
  frontière ; aucun champ ne reste grisé en saisie. Un sélecteur de couleur où l'on tape se ferme en gardant
  sa couleur. Un texte commencé après cet appel, dans la même image, est abandonné comme un geste. Le
  terminal (pas 3) passera par le même point. Décision du conducteur (DEC-090), précisée le 2026-12-05
  après la relecture de la voie grise, qui perdait ou détournait le texte ; codée sur la branche de la
  finition (`Running::leave_typed_edits`, `Action::asks_world`) ;
- (c) **une touche qui modifie le monde ne fait rien pendant une fabrication** (décision du conducteur,
  DEC-090) : sa commande, refusée, laisse remonter la touche (EX-42) ; la ligne du menu qui la porte est grisée et dit pourquoi
  (« monde en fabrication »), comme les contrôles de la vue, la palette, l'Historique et les champs ;
  une seule règle les grise, `Editor::edits_refused`, qui vaut aussi pour un monde demandé plus tôt dans
  la même image.

**Point 2 — les touches du vol (M4, m2).**

- (a) **Une direction du vol ne prend qu'une touche seule** : une lettre qui a une majuscule, ou une
  touche nommée (flèche, Espace) ; sans modificateur. Les six directions (W/↑, S/↓, A/←, D/→, E, Q) sont
  des raccourcis déclarés, portée « vol » (`KeyContext::Flight`), qu'on change à la page des raccourcis,
  par `editor.shortcut.set` et dans le fichier ; une combinaison avec un modificateur, ou un signe que Maj
  change (`1` qui tape `!`), y est refusée et le refus est dit en quinze langues (`command.rs` `may_hold`,
  `BAD_KEYS` ; `config.rs`, la capture). **Pourquoi** : Maj (accélérer) et Option restent tenus pendant un
  vol, et l'aperçu lit la touche par le signe qu'elle tape (`logical_key`), que ces deux touches changent ;
  une direction donnée avec un modificateur ne serait plus reconnue, ou ferait aller dans un autre sens
  (V1, V2 de la relecture). Le vol n'est jamais pris avec ⌘ ou Contrôle. C'est une **restriction de la
  promesse validée** d'EX-32 (« toute touche », spec §18.4 : une combinaison avec ou sans modificateurs est
  acceptée) : EX-32 passe à « en partie » (§2) et l'écart est suivi au §13.1. **Ce qui la lève, au pas 2**
  (la table des raccourcis en données de commandes) : une direction se lit par sa **touche physique**
  (`KeyEvent::physical_key` de winit, la place de la touche sur le clavier, que ni la disposition ni Maj ni
  Option ne changent ; documentation de winit 0.30.13, https://docs.rs/winit/latest/winit/event/struct.KeyEvent.html,
  lue le 2026-12-05) et par ses modificateurs autres que la touche d'accélération ; toute combinaison sans ⌘ ni Contrôle est alors acceptée, sauf une qui tient la touche
  d'accélération (elle serait la vitesse, pas une direction) ; ces deux refus restent, dits à la page et par
  `editor.bad_keys` : **une restriction durable d'EX-32, soumise au mainteneur à la validation de cet
  amendement (DEC-264)** ; elle est posée en question au §13.4, à son retour (DEC-090), l'écart restant
  suivi au §13.1. L'éditeur web lit déjà ses directions par la touche physique, sans
  modificateur (`shared/domain/shortcut.ts`, `DEFAULT_MOTION`, commit `7a9fe9d0`) : le moteur fera plus ;
- (b) **Maj accélère, et reste une touche fixe d'ici le lot E2** (choix du conducteur au tour 1 de la
  relecture, tranché ici). L'éditeur web garde lui aussi Maj gauche, fixe (`shared/domain/shortcut.ts`, `DEFAULT_MOTION`, commit
  `7a9fe9d0` : les touches du vol n'y ont aucune surcharge), avec un facteur 3 réglable de 1 à 10.
  **Tranché : une touche en dur (règle 10), pas un raccourci du vol.** Raison : la spec §18.4 fait valider une capture par la
  première touche qui n'est **pas** un modificateur ; un raccourci ne peut donc pas tenir Maj seule, et en
  faire un demanderait une capture à part pour une touche tenue, que la spec ne décrit pas. La touche qui
  accélère n'est pas une action jouée à l'appui mais un état tenu : elle devient **un réglage**,
  `editor.navigation.boost_key` (choix `shift`, `alt`, Option sous macOS ; défaut `shift`, l'une ou
  l'autre touche Maj ; ni Contrôle ni ⌘, qui ne prennent jamais le vol), avec son facteur `editor.navigation.boost_factor` (défaut 3, bornes 1 à 10, du web), tous
  deux au lot E2 (§9 « Réglages ») ; l'écart à la règle 10 se ferme alors ; le moteur fera plus que le web. Lu dans `navigation.rs` (`Flight::step`, la Maj lue sur les modificateurs de
  l'image) et `theme.rs` (`FLY_BOOST`).

**Point 3 — la surface de commande (M5).** Six commandes neuves de la finition entrent au tableau du §9,
sous leur nom d'après le pas 2 : `editor.camera.move_head`, `editor.camera.step` (erreur
`editor.no_way`), `editor.camera.move_across`, `editor.camera_speed.set`, `editor.visibility.set_chosen`
(erreurs `editor.none_chosen`, `editor.making`, `editor.gone`), `editor.history_step.set` (erreurs
`editor.no_history`, `editor.making`, `editor.unknown`, `editor.gone`), avec leurs arguments ; et
`editor.shortcut.set` (erreur `editor.bad_keys`), qui existait avant la finition et manquait au tableau.
Les bornes de leurs arguments viennent des réglages du point 4. **Marque destructive** (PIL-9 ; DEC-270, DEC-274) : `editor.history.clear`, qui ne se défait pas par
nature, prend la classe `destroy` (`commandes.md` §3.4, la marque de DEC-270), si bien qu'un appel par nom
(terminal et MCP au pas 3) demande l'accord comme l'alerte de la fenêtre ; sa réponse et le journal disent
« cette action ne peut pas être annulée ». `editor.entity.remove` reçoit `destructive` avec son retour
`way_back = step` dès que `t3dd_command` admet `destructive` hors de `external`, comme `commandes.md` §3.3
l'écrit (amendement 43, point 60 (a)) ; d'ici là, l'écart est au §13.1 et la demande au §13.5. (Décision du
conducteur, 2026-12-05 : `destroy` pour `editor.history.clear`, en cours de code sur la branche de la
finition ; `editor.entity.remove` reste sans marque dans ce lot.)

**Point 4 — les réglages (M6).** `editor.tooltip.delay_ms` passe à **1 000 ms** (DEC-287, sans nouvelle
mesure ; §3.3 et la ligne de la table). Dix réglages neufs entrent à la table « Réglages » du §9, chacun
avec son défaut et sa provenance (le web, `stores/bindings.ts`, `engine/navigationMath.ts`,
`engine/navigation.ts`, commit `7a9fe9d0` ; l'aperçu, `theme.rs:371-410`) : `editor.navigation.fly_speed`
(4 m/s, bornes 0,5 à 200), `editor.navigation.boost_factor` (3), `editor.navigation.boost_key` (`shift`),
`editor.navigation.orbit_turn_per_height` (2π), `editor.navigation.look_turn_per_point` (0,005 rad),
`editor.navigation.walk_seconds_per_point` (0,01 s), `editor.navigation.dolly_points_per_step` (60),
`editor.navigation.fly_step_most_ms` (100 ms), `editor.camera.travel_most_m` (10⁶ m) ; et, après la
conformité de l'amendement (m7), `editor.navigation.speed_choices` (les douze vitesses du web), la liste
« Vitesse » de l'aperçu n'en offrant que cinq (écart au §13.1, lot E2). Les bornes
marquées « choix de l'architecte » ne viennent d'aucune source : elles encadrent largement le défaut et se
changent par amendement si un usage le demande. Aujourd'hui ce sont des constantes nommées de `theme.rs` :
c'est l'écart B déjà déclaré (« les valeurs sont des constantes ou des options de lancement »), qui se
ferme au lot E2 avec les autres réglages `editor.*` (§13.1, une ligne à part pour la navigation).

**Point 5 — le suivi (M7, M8).** Les quatre décisions prises en l'absence du mainteneur (point 1 (a), point
2 (a), point 2 (b), point 1 (c)) et la liste des écarts C restants, un par un avec ce qui les ferme, sont
écrites en tête de « Où on en est » de `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, le 2026-12-05 (DEC-090, DEC-266).

**Ce que l'amendement touche** : §2 (EX-32), §3.3 (la bulle), §3.6 (le nombre de commandes), §9 (le tableau
des commandes, l'inventaire des gestes sans commande, la table « Réglages », les constantes gardées),
§13.1 (six lignes), §13.4 (une question au mainteneur), §13.5 (`commandes.md`), §14.1 (E0, E2), §14.2
(pas 2, 5 et 6). Rien d'autre ne change ; le statut
et le bloc « Validation » ne changent pas.

