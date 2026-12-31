# 360 — `editeur-vue-rendu`

- **Famille** : P3b
- **État** : PREMIÈRE PARTIE FAITE (fusionnée le 2026-12-23) ; le reste est sous « Pas encore fait »
- **Ce que c'est** : pas 10

## Ce que le pas apporte

Le module `render` dessine la scène de l'éditeur sur la carte, dans la vue, sous l'interface.
La règle est au §3.10 de l'architecture de l'éditeur et au §3.20 du rendu de la scène.

1. La vue s'ouvre avec le panneau, le suit à chaque image, et se ferme avec lui. La carte reprend alors la
   mémoire de la vue et de la scène.
2. L'éditeur porte ses objets dans le monde du moteur. Un objet qui a une forme est une boîte de sa taille et
   de sa couleur. Un objet caché, supprimé ou annulé suit au pas suivant.
3. La piste principale est en pause. `editor_display` lui fait jouer un pas après un changement, un seul à la
   fois. Un pas refusé parce qu'un autre contrôle tient la piste est redemandé. Au repos, il n'en demande
   aucun.
   Une scène du rendu ne lit le monde que par un pas joué après l'inscription de son consommateur. Le rendu
   donne donc un numéro à chaque publication complète qu'il attend (`SceneReport::publication_asked`).
   `editor_display` doit un seul pas à chaque numéro. La règle vaut pour une vue rouverte, une sortie refaite
   et des enregistrements perdus. Un objet refusé ou une carte pleine ne donne aucun numéro à chaque image.
   La même liste d'objets donnée de nouveau ne doit aucun pas : la fenêtre la redonne quand la vue passe du
   processeur au moteur.
   Le rendu relit la fin de l'image qui porte la scène, car personne ne la lui dit.
   En retard de plus de `render.scene.retry_least_ms`, il croit l'image perdue : il en demande une autre, puis relit
   de plus en plus rarement.
4. Le processeur dessine la vue jusqu'à l'image du moteur qui a tous les objets. Le passage ne montre donc
   aucune image vide.
5. Pendant un changement de taille, la vue est dessinée à la taille de sa place, dans la même image.
   Le repère des axes et la ligne de la caméra n'ont pas de fond : la vue se voit derrière eux. Les barres
   d'outils ont leur ombre et leurs coins ronds sur la vue.
6. `render` éteint ou rallumé change le dessinateur tout de suite.
7. Quand le moteur ne peut pas dessiner, le journal de l'éditeur dit la cause et quoi faire.
8. Le moteur dessine la grille du sol, les axes, le contour de l'objet choisi et les poignées (lot `rendu-aides`,
   402).
9. Le débogage de l'éditeur remplace, dans la vue, le panneau en lettres de pixels (demande 270). Sa règle est
   ci-dessous.

## Le débogage dans l'éditeur

**Une seule source.** Le module `debug_panel` mesure la fenêtre de l'éditeur sans rien y dessiner (variante
« mesure seule », §3.15 des mires). Le débogage lit les commandes du moteur ; il ne refait aucun calcul de mesure.
Hors de l'éditeur, le panneau dessiné par la carte reste le même.

**Une seule vue suivie** (demande 286). Avec plusieurs fenêtres ouvertes, chaque ligne parle de la fenêtre de l'éditeur.
La ligne « Vue suivie » le dit, et `editor.debug.get` rend la fenêtre (`window`).

- `present.status` donne l'étage, sa génération et la sortie du graphe de cette fenêtre. Le panneau demande alors les
  images et les temps de la carte de cet étage seul (`output` de `frame.history.read` et de `gpu.timing.get`).
- Tant que le moteur ne connaît pas la fenêtre de l'éditeur, le panneau lit la première fenêtre mesurée.
  Il la garde tant qu'elle est mesurée. La ligne dit « Fenêtre pas encore reconnue » ; `editor.debug.get` la nomme
  par son identifiant (`window`).
- La fenêtre de l'éditeur qui disparaît laisse « -- » : aucune autre ne prend sa place.
- Une autre fenêtre suivie est lue aussitôt, même quand la vue est au repos.

**Deux tailles.**

| Taille | Ce que l'usager voit | Ce qu'il fait |
|---|---|---|
| Réduite : une pastille sur la vue | images par seconde, temps d'image, petite courbe, signe d'état | clic : ouvrir ; croix : fermer ; glisser : déplacer |
| Ouverte : le panneau « Débogage du moteur » | une phrase, quatre graphiques, 33 lignes en sept sections | plier, défiler, chercher, ranger, détacher |

- La taille ouverte est un panneau rangeable, dans la zone basse du rail de droite. C'est le plus simple pour
  l'usager : il connaît déjà ce geste, et le panneau ne couvre jamais la vue.
- Son icône est un insecte. Elle est sur le rail avec une disposition neuve, et avec une disposition gardée avant
  que le panneau existe.
- La pastille évite les barres et le repère des axes, et ne sort pas de la vue. Sa place est gardée en parts de la
  vue (`editor.debug.pill_x`, `editor.debug.pill_y`).
- La pastille se montre quand `debug_panel.visible` est actif et que le panneau est fermé.

**La phrase du haut** dit ce qui limite l'image : la carte graphique, le processeur, l'attente de l'écran, la mémoire
de la carte, ou rien. Un clic mène à la section. S'il manque une mesure, la phrase le dit et ne nomme aucune cause.

- La phrase compare seulement des mesures prises ensemble. Une valeur gardée d'une lecture passée n'accuse personne.
- Le temps de travail du processeur et son temps d'attente sont deux lignes (`cpu_ms`, `cpu_wait_ms`, demande 285). Le
  travail va du départ de l'image à sa remise à la carte. L'attente va de cette remise au retour de l'image.
- La phrase juge seulement le travail : une longue attente n'accuse pas le processeur. Seul en retard, il est la cause,
  même si la carte ne donne pas ses temps.
- Si le processeur et la carte sont tous deux en retard, la phrase le dit.
- Une vue arrêtée est dite immobile. La phrase garde ce qui limitait son dernier mouvement.
- Certaines cartes graphiques ne donnent pas leurs temps (`gpu.timing.get`, `gives_no_time` à vrai). Au repos, la
  vue est dite immobile quand même, une fois la première image mesurée. La phrase et les deux lignes de
  la carte disent que la carte ne donne pas ses temps. Le panneau ne demande alors jamais de bouger la vue.
- Si le moteur s'arrête, la phrase, chaque ligne et `editor.debug.get` (`stopped`) le disent, jusqu'à ce qu'il
  réponde. Quand le moteur sert de nouveau, le panneau le relit seul, depuis le début.

**La courbe des images** montre les images par seconde de chaque image, avec le rythme de l'écran en travers. Le réglage
`editor.debug.image_unit` la met en millisecondes ; la pastille suit la même unité. Le bouton de la ligne « images par
seconde » ouvre ce réglage. Une image pointée dit ses images par seconde et son temps. `editor.debug.get` rend les deux
pour les dernières images (`editor.debug.step_images`). Où plusieurs images tombent sur une même colonne, la plus lente
est dessinée. Au-delà de deux fois le rythme de l'écran, une image est dessinée en haut : elle n'écrase pas les autres.

**L'échelle.** Chaque graphique du panneau se lit sans pointer : deux à quatre valeurs rondes à gauche, avec leur unité,
et une ligne en travers pour chacune. La pastille n'en a pas : son chiffre est écrit à côté de sa courbe.

**Une vue au repos** dit « au repos », sans signe et sans rouge.

- La moyenne, la pire image, la cause et la courbe ne jugent que des images qui se suivent.
- L'éditeur seul sait si une image en suit une autre : il le dit au moteur avec chaque image (`Lead`). Une image suit la
  précédente si elle vient d'un mouvement (la vue redessinée, un geste) et si elle a été demandée moins de
  `editor.debug.follow_ms` après elle. Le temps que l'image a pris compte en entier : une vraie lenteur reste rouge.
- Taper au clavier n'est pas un mouvement : l'usager se repose entre deux touches, et aucune image n'est lente.
- Une fenêtre cachée est au repos, même si elle est cachée pendant un mouvement.
- La carte graphique donne le temps d'une image quelques images plus tard. Au repos, le panneau relit donc ce temps
  seul, jusqu'à la dernière image, `editor.debug.card_readings` fois au plus. Il ne demande aucune image pour cela.
  L'éditeur ne redessine le panneau que si un chiffre affiché a changé.
- Au repos, la ligne « carte graphique » et celle de l'étape la plus lente parlent de la même image : la dernière.
  En mouvement, la première est une moyenne, la seconde dit la dernière image mesurée. Leurs infobulles le disent.
- Au repos, la phrase est refaite à partir des lignes affichées : mêmes nombres, et une cause qui s'accorde avec eux.

**Une fenêtre cachée** dit « en pause, fenêtre cachée », sur la ligne des images par seconde et dans la phrase. Rien
n'y est rouge. `editor.debug.get` rend `limited_by: "hidden"`. Un moteur arrêté reste dit arrêté.
- Le moteur en déduit ses mesures (`debug_panel.status`) et le publie image par image : `after_rest`, dans
  `frame.history.read`. Après un repos, une image de l'interface seule porte aussi `aside` : ses temps ne comptent dans aucun
  chiffre. Une vue redessinée une seule fois, par une commande, compte pour le processeur et la carte.
  Sans parole de qui peint, un rafraîchissement sans nouveauté reste un repos, comme avant.

**Les étapes** portent un nom simple, traduit : « Dessin des formes », « Lumière et matières ». Les passes du moteur
qui font une même chose forment une seule étape. L'infobulle, la recherche et `editor.debug.get` donnent leurs noms
techniques. Une passe inconnue garde son nom, écrit en mots lisibles.

**Les couleurs.** Le processeur, la carte et chaque étape ont chacun leur couleur, la même partout. Une étape
garde la sienne tant que l'éditeur est ouvert. Un état a un signe et une couleur. Aucun signe ne ressemble à un bouton :
le mauvais état est un triangle plein avec un point d'exclamation, jamais une croix. Ses seuils sont des réglages :
`editor.chart.readout_near_budget`, `readout_over_budget`, `readout_late_periods`, et `gpu.memory.warning_permille`.

**L'infobulle d'une ligne** dit son état et sa raison en une phrase : « Trop lent : 24,00 ms, l'écran en donne 8,33 ms. ».
Elle dit d'abord le nom de la ligne, puis la raison, puis ce que la ligne mesure. Elle se place à côté du panneau,
au-dessus de la vue : elle ne cache aucune valeur. `editor.debug.get` rend la raison (`why`).

**Les images perdues** sont à surveiller quand leur nombre monte. Zéro est bon. Des pertes plus anciennes n'ont aucun
signe.

**L'image la plus lente** est celle du dernier instant de mouvement (`debug_panel.window_ms`). La courbe montre plus
d'images : une image plus lente et plus ancienne peut y rester visible.

**Une valeur absente** s'écrit « -- ». Son infobulle dit si le moteur ne la donne pas encore, ou si aucune mesure
n'est arrivée. Elle n'est jamais un zéro. Une commande que le moteur refuse remet ses lignes à « -- ».
Le panneau ouvert sans la pastille demande au moteur de mesurer, puis le laisse se reposer à sa fermeture.
Si une commande cache les mesures (`debug_panel.visibility.set`), la pastille disparaît avec elles.

**La console.** Un clic sur une ligne lance la commande de lecture liée. La commande et sa réponse s'écrivent dans le
journal. Le bouton de réglage ouvre le réglage lié. Un clic sur une ligne ne lance que des commandes de lecture.
Le bouton « Enregistrer l'image » écrit la dernière image de la fenêtre dans le projet (`gpu.surface.export`).
Le journal dit le nom du fichier.

**Les commandes.** `editor.debug.set` prend une taille, une section, une ligne, et « seulement les lignes à
surveiller ». `editor.debug.get` rend la taille, la fenêtre suivie, la cause, la phrase, chaque ligne et chaque étape. Chaque ligne donne
sa commande et ses arguments. Une IA lit donc l'effet, et rejoue la même lecture.

**Le coût.** Peindre le panneau n'alloue rien. Les réponses du moteur sont lues tous les
`editor.debug.refresh_ms`, et cette lecture alloue. Une ligne montre son coût propre : la dernière lecture, et le
dernier dessin du panneau s'il est ouvert.
Une vue immobile n'est pas réveillée par le débogage : seule une image d'un mouvement, ou une commande, demande une
lecture. Les images que l'éditeur peint pour lui-même (une lecture montrée, les chiffres de l'en-tête) n'en demandent
aucune.

**Vérification du débogage, 2026-12-28 (demande 287).** Chaque demande du mainteneur a son essai.

| Demande | Essai |
|---|---|
| une icône à lui, vue aussi avec une disposition déjà enregistrée | `the_debugging_has_its_icon_on_a_new_layout_and_on_one_kept_before_it` |
| les images par seconde de chaque image ; une image pointée dit son chiffre et son temps | `the_chart_of_the_images_reads_in_images_a_second`, `a_peak_pointed_says_its_image_and_its_steps` |
| une vue au repos se dit au repos, sans rouge, et le débogage ne la réveille pas | `a_view_at_rest_says_so_and_a_slow_movement_stays_bad`, `a_still_view_is_read_no_more` |
| un état a sa raison, dans l'infobulle | `every_line_says_what_its_source_answers` |
| l'infobulle d'une ligne ne cache pas les valeurs voisines | `the_bubble_of_the_settings_sits_at_their_left_a_rail_s_at_its_side_another_under_it` |
| chaque ligne lue sur un vrai moteur, l'étape la plus lente comprise | `every_line_says_what_its_source_answers` |
| un moteur arrêté se dit arrêté, et reprend seul | `an_engine_stopped_is_said_and_read_again_when_it_answers` |

Seules les parties changées de l'interface partent vers la carte : un mouvement de caméra ne renvoie plus toute la fenêtre.

### Le web et le moteur Rust

| Valeur | Sur le web | Source dans le moteur Rust | État |
|---|---|---|---|
| images par seconde, rythme de l'écran | oui | `debug_panel.status` | affichée |
| temps d'image moyen et pire | oui | `debug_panel.status`, `frame.history.read` | affichés |
| retard d'affichage | attente seule | `frame.history.read` | affiché ; « -- » quand la dernière image ne montre aucun pas de simulation : l'infobulle le dit |
| images perdues, images en préparation | à-coups seuls | `present.status` | affichées |
| processeur (travail, puis attente), carte graphique | oui | `debug_panel.status`, `frame.history.read` | affichés |
| étapes sur la carte | oui | `gpu.timing.get` | affichées |
| étapes sur le processeur | oui | aucune | à venir (192) |
| mémoire de l'éditeur | non | `debug_panel.status` | affichée |
| mémoire de la carte, budget, textures, blocs | en partie | `gpu.memory.status` | affichés |
| objets, formes en préparation | en partie | `render.status` | affichés |
| triangles de la scène | dessinés | `render.mesh.list` | ceux de la scène entière |
| appels de dessin | oui | aucune | « -- » |
| lumières | oui | aucune | « -- » |
| pages d'ombre | oui | aucune | « -- » |
| réserves de formes et de textures | oui | aucune | « -- » |
| fils de travail, fils au repos | non | `task.status` | affichés |
| carte, langage, mode, taille, dernière erreur | en partie | `gpu.adapter.list`, `present.status`, `render_graph.status` | affichés |
| roues du véhicule | oui | aucune | hors de ce lot |

## Pas encore fait

Ces promesses restent dues. Aucune n'est retirée.

- **Les valeurs « -- » du débogage** : appels de dessin, lumières, pages d'ombre et réserves. Le rendu doit les publier.
- **Les étapes du processeur** et l'ouverture d'un enregistrement dans le panneau : spec 192, ligne 276 du plan.
- **La console avec la commande déjà écrite** : le journal n'a pas de champ pour écrire une commande ; il a seulement
  une recherche. Spec 365, ligne 389 du plan.
- **La capture détaillée d'une image** (chaque dessin, chaque ressource) : le moteur sait écrire l'image finale et le
  temps des passes, pas ce détail. Spec 365, ligne 389 du plan.
- **Les lumières de la scène** : la vue prend la lumière simple des réglages du rendu.
- **`--self-test` et `--snapshot`** : ils lisent l'image de l'interface, donc encore la vue du processeur.
- **La mémoire rendue à la fermeture** : une image compilée remplacée reste tenue par la boucle d'image, donc ses
  tableaux aussi. Le rendu les redemande de plus en plus rarement (`render.scene.retry_least_ms` à
  `retry_most_ms`). C'est la demande 242.
- **L'image perdue par une faute** : la boucle d'image demande alors une publication complète sans le dire à
  personne. Sur une piste en pause, le dernier changement attend le suivant. C'est la demande 250.
- **Le retrait de la vue provisoire** (§3.10) : elle attend les lumières de la scène, `--self-test` et `--snapshot`.
- **L'essai « aucune allocation » sur l'image complète de l'éditeur** : seuls ses morceaux ont leur essai (la
  caméra tenue et ses images, la liste des objets, leur suivi).


## Rapport

**Première partie, 2026-12-23.** Le moteur dessine la scène dans la vue de l'éditeur, sous l'interface.

- **Relecture complète** : faite deux fois par un agent neuf, sur le lot puis sur sa correction.
- **Défaut trouvé à l'essai** : la vue restait vide. Le rendu s'inscrivait après le dernier pas joué de la piste en
  pause. Le numéro de publication demandée (point 3) le corrige.
- **Contrôle du lot** : vert sous Linux, macOS et Windows. Conformité, verrous des bancs et valeurs en dur : verts.
- **Sur une vraie carte (Metal)** : `sealed-draw`, 129 essais réussis, aucun échec. L'éditeur, ouvert six fois, a dessiné
  la scène six fois. Au repos, il ne présente aucune image.
- **Défauts connus** : demande 242 et demande 250.

**La vue suit son module, sa scène et ses pas, 2026-12-28 (demande 251).** La vue se ferme avec le module
`editor_display` : le module la ferme à son arrêt, et la fenêtre ferme celle qu'elle ouvrirait au même moment. La
scène donnée se reconnaît par son rang de naissance et son nombre de modifications. Un pas fini sans être joué reste
dû : une pause venue d'ailleurs ne laisse plus un objet à son ancienne place.

**L'interface mélangée sur la vue, 2026-12-23.** Le rapport est dans la spec 359 : même lot, mêmes contrôles.

**Le débogage de l'éditeur, 2026-12-23 (demande 270).** Écrit et relu, pas encore essayé dans une fenêtre.

- **Fait** : la pastille, le panneau, quatre graphiques, 31 lignes, la phrase de cause, les deux commandes.
- **Composants neufs partagés** : `LiveChart`, `MeasureLine`, `MeasurePill` et `ChartLegend` (`t3dd_controls`).
- **Essais du code changé** : 418 réussis pour les composants, 300 pour l'éditeur, 35 pour `t3dd_debug_panel`.
- **Défaut trouvé par un essai** : une réponse donnée tout de suite par le moteur était perdue. La lecture la prend.
- **Pas vérifié** : le dessin dans la vraie fenêtre, le coût mesuré sur une vraie scène, la vue immobile réelle.

**Le débogage plus juste, 2026-12-25 (lot des fenêtres et du projet).** Écrit et relu, pas encore essayé dans une fenêtre.

- **Fait** : l'échelle de chaque graphique ; les images par seconde ou le temps de l'image, au choix ; la vue au
  repos et la fenêtre cachée dites en mots ; les étapes nommées simplement ; la console.
- **Un repos n'est plus une image lente** : l'éditeur dit au moteur ce qui précède chaque image. L'historique porte
  `after_rest`, et `aside` pour une image de l'interface seule.
- **Trouvé à la relecture, corrigé** : au repos, redessiner l'interface changeait les chiffres du dernier
  mouvement ; survoler le panneau comptait comme un mouvement ; au retour d'une fenêtre cachée, l'interface seule
  aurait compté.
- **Essais vus rouges** : `the_work_of_an_image_aside_counts_in_no_figure`, `the_card_is_read_until_the_last_image`,
  `a_rest_of_the_window_lets_its_painter_say_more`.
- **`editor.capture`** : l'essai `a_capture_takes_the_view_or_the_window_and_nothing_old` tient la partie choisie et
  les refus. La lecture de l'image par la commande entière demande une carte et une fenêtre : elle n'a pas d'essai.
- **Reste** : le graphique des images par seconde plafonne au-delà de deux fois le rythme de l'écran.
- **Pas vérifié** : le panneau dans une vraie fenêtre, le coût sur une vraie scène.
