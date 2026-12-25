# 359 — `editeur-affichage`

- **Famille** : P3b
- **État** : EN PARTIE FAIT (deuxième partie fusionnée le 2026-12-23) ; le reste est sous « Ce qui n'est pas encore fait »
- **Ce que c'est** : pas 9


## Ce que le pas apporte

L'éditeur présente par le module `present`, sur l'appareil du moteur. Il n'ouvre plus d'appareil à lui.
La fenêtre principale le fait déjà ; le reste est sous « Ce qui n'est pas encore fait ».
Le module `present` est servi par le conducteur, comme dans un jeu : il n'y a pas d'autre voie.

| Ce que faisait `presenter.rs` | Qui le fait |
|---|---|
| l'appareil, ses files, ses réserves | le module `gpu` |
| l'image de sortie gardée d'une image à l'autre | la sortie de la fenêtre (`present`) |
| deux images en vol au plus (T-LAT-2) | `present.images_in_flight` |
| la cadence de l'écran, le repos sans travail | l'étage de la fenêtre et le conducteur |
| la surface, sa taille, plusieurs fenêtres, la reprise après une panne | `present` : une sortie par fenêtre |
| la carte absente ou refusée | les états de `present.status` |
| les rectangles changés seulement | **ce pas** : `t3dd_present`, `src/painted.rs` |
| la vue sous l'interface | **ce pas** : `declare_painted` |

## La couche peinte (`t3dd_present`)

1. **L'interface est une couche.** Le processeur la peint. `PaintedLayer::hand` en remet les rectangles
   changés, sur n'importe quel fil, un seul à la fois par fenêtre.
2. **Aucune image de l'interface à part sur la carte.** La sortie de la fenêtre garde son contenu : elle est
   cette image. Une passe du graphe, `present_painted`, y copie les rectangles par l'anneau d'envoi.
3. **Rien n'est perdu.** Une image envoie tout ce qui a changé depuis la dernière image connue dans la sortie
   (la méthode de l'âge d'un tampon, Khronos, `EGL_EXT_buffer_age`). Une image remplacée ou perdue ne coûte
   que ses rectangles, renvoyés. Une présentation perdue redemande une image, comme
   pour toute fenêtre (spec `011-affichage-a-l-ecran-et-latence`) : une seule règle, espacée quand les pertes durent.
   Hors de vue, rien n'est dessiné : l'image tendue attend le retour de la fenêtre, et le peintre avec elle.
4. **Une sortie refaite ne contient rien** (taille, format, appareil) : `PaintTarget::fresh` le dit, le peintre
   est réveillé, et l'image suivante part entière. Une image d'une autre taille est refusée (`OtherSize`).
5. **Aucune attente, aucune allocation** en régime établi : deux paquets tournent entre le peintre et l'image,
   par échange atomique. Chaque paquet garde la place de la plus grande image envoyée. L'essai
   `an_image_handed_allocates_nothing` compte la remise d'une image et sa prise. **Pas encore prouvé** : les
   allocations de la passe `present_painted` sur la carte, et celles de l'éditeur pour une image entière
   (réveil de la boucle compris).
6. **Au repos, rien.** Sans changement, `hand` rend `Nothing` et aucune image n'est demandée.
7. **La cadence.** `ready` dit si l'image d'avant est prise ; sinon le peintre est réveillé quand elle l'est.
   Il peint donc au plus une image par rafraîchissement.
8. **L'anneau d'envoi trop petit** n'est pas une faute : l'image d'avant reste à l'écran. L'anneau grandit au
   point de service, que le graphe demande de lui-même (spec `012-graphe-de-rendu`, partie 002), et l'image repart. Une sortie neuve n'est montrée qu'une fois remplie.
   La passe déclare sa destination seule : une copie lit l'anneau d'envoi sans le déclarer, sur tous les appareils.
9. **Les réglages** : `present.painted.changed_rects_most` (les rectangles par image) et
   `present.painted.retries_most` (les images redemandées à la suite). **L'état** : `present.status` donne
   `painted_sent`, `painted_bytes` et `painted_refused`.

## La couture de la vue 3D (lot `editeur-vue`)

La vue est une texture du graphe de rendu, placée dans un rectangle, **sous** l'interface. Aucun de ses
pixels ne passe par le processeur.

1. Le lot de la vue dépose **une** contribution sur la sortie de la fenêtre (`OutputRecord::graph`). Ses
   passes dessinent la vue ; `declare_painted(set, shared, Some(vue))` vient en dernier.
2. `declare_painted` importe seul la sortie sous `DRAWN_OUTPUT` : une seule écriture remplit l'image.
   **Un second écrivain est admis** : un module qui pose quelque chose sur la vue (`debug_panel`). Il prend la
   sortie par `overlay_texture`, dans une contribution de rang plus haut, et reste dans la place de la vue. La
   vue est recopiée quand sa place ou ses couvertures changent, et dans le graphe refait quand ce module se
   retire. Il ne laisse donc aucun reste (essai `what_lies_over_the_view_leaves_no_trace`).
3. La texture de la vue a le **format de la sortie** (`OutputShared::output_format`), déjà encodée pour
   l'écran. La passe finale du moteur écrit donc dans cette texture, et non dans la sortie.
4. Elle est dessinée depuis son coin, à la taille que donne `OutputShared::view_area`. Cette réponse ne change
   pas pendant une image. Une texture plus petite que sa place laisse une bande que rien ne peint : le lot de la
   vue refait donc sa texture avant de déplacer `ViewPlace`.
   Précision du lot de la vue : la texture a la taille de la sortie. La tête de chaque image dessine la vue à la
   taille de sa place, dans la même image : aucune bande ne reste.
   Le rendu dépose lui-même cette contribution. Il retire d'abord celle de l'interface seule (`painted_alone`,
   `PAINTED_CONTRIBUTION`), et la redépose quand la vue se ferme.
5. Importée comme une texture courante gardée par le lot de la vue, elle ne se redessine pas quand seule
   l'interface change. Une texture passagère du graphe est permise ; elle est redessinée à chaque copie.
6. L'éditeur place la vue par `ViewPlace` à chaque `hand`. Il la place **une fois sa texture publiée** ; avant,
   l'interface peint ce rectangle.
7. Les barres d'outils et le repère des axes, posés sur la vue, sont ses **couvertures** (`ViewPlace::cover`) :
   seize rectangles au plus. L'interface y peint sur du vide. Chaque pixel porte son opacité, et sa couleur
   est multipliée par elle.
8. Le graphe copie la vue avec ses couvertures (`present_view`), puis l'interface autour
   (`present_painted`). Les deux passes n'écrivent jamais le même pixel.
9. Le rectangle qu'une vue quitte et celui qu'une couverture prend sont envoyés sans que l'éditeur les dise
   changés.

**Le mélange de l'interface et de la vue** (lot `editeur-vue-finitions`) :

1. **Où.** La passe finale (`present_final`) mélange, juste après la vue, dans la même cible. Il n'y a ni
   passe de dessin, ni copie de la vue, ni sortie de plus. Un pixel hors des couvertures ne coûte rien.
2. **Ce qui part.** La passe `present_covers` envoie les morceaux changés des couvertures dans une texture du
   graphe, gardée d'une image à l'autre. Cette texture a la taille de la fenêtre : 4 octets par pixel de
   mémoire de la carte, tant qu'une vue est ouverte. Une caméra qui tourne sous une barre immobile n'envoie rien de la barre.
3. **Le calcul.** `couleur peinte + (1 - opacité) × vue`, sur les couleurs encodées pour l'écran. Le bord d'un
   coin, une ombre et le texte lissé sortent donc comme si le processeur les avait posés sur la vue.
4. **Une texture refaite.** Le graphe la refait avec sa forme (`ImageFacts::form`). Chaque paquet garde les
   couvertures entières : elles repartent sans rien demander au peintre. Aucune image ne montre une barre absente.
5. **Un envoi refusé.** Sans place dans l'anneau pour les couvertures, le paquet entier compte comme non reçu :
   il repart. L'image dessinée sans elles ne se montre pas : l'écran garde celle d'avant.
   Après `present.painted.retries_most` images de suite, elle se montre : la fenêtre ne se fige pas.
6. **Les pipelines du mélange** ne sont dans aucun jeu livré : seule une fenêtre peinte par le processeur les
   demande. S'ils manquent, le processeur dessine la vue, et le journal de l'éditeur le dit.

**Ce que la couture ne fait pas encore** : les rectangles changés donnés au système (`Present1`,
`VK_KHR_incremental_present`), que `t3dd_gpu` n'offre pas encore. Ils ne changent pas la couture.

## Le passage de la fenêtre principale au moteur (`t3dd_editor`)

1. L'hôte à conducteur fait tourner `gpu`, `render_graph` et `present`, et un module de l'éditeur,
   `editor_display` (`src/display.rs`). Ce module dépose les passes de la couche peinte et donne la sortie à la
   fenêtre.
2. L'éditeur montre sa première image par `presenter.rs`, comme avant. Il n'attend pas la carte du moteur.
3. Quand la sortie existe, chaque image part aux deux affichages. La surface du moteur est dessous : elle se
   remplit avant d'être vue. Une image que le moteur n'a pas pu prendre est redemandée.
4. La sortie est montrée (`PaintedLayer::shown`) quand une image **commencée après** sa première
   présentation est présentée à son tour : la première est alors à l'écran, et non seulement demandée au
   système. `present` demande seul cette deuxième image, une fois par sortie. L'ancien affichage se ferme
   alors, si le moteur a pris la dernière image composée ; son rafraîchissement suivant la montre. La
   fenêtre principale n'utilise ensuite que l'appareil du moteur.
5. Si la sortie disparaît (moteur arrêté, `present` éteint, carte absente), l'affichage de l'éditeur
   revient, avec une image entière. Sa surface se place au-dessus de celle du moteur, qui peut vivre encore.
   Une sortie qui repart après une panne est reprise. Si le moteur ne démarre pas avec ces modules, l'hôte
   redémarre sans eux.

Une image peinte passe par le même graphe que les autres images de `present`. Elle remplit donc les mêmes
notes (`ImageEvents`), et la première image partie finit le repos.

**Le panneau de mesures** (`debug_panel`, lot `editeur-vue-finitions`) tourne dans l'éditeur. Il se pose dans la
vue 3D, en haut à droite, sous la barre d'outils qui s'y trouve, et par-dessus elle quand la place manque.
Sa ligne `IMAGE` donne la taille de la vue. Fenêtre › Afficher › Statistiques du moteur le montre ou le cache :
cette ligne écrit `debug_panel.visible` pour la personne, dans ce projet. Il ne demande pas d'image pour un
chiffre qui change : une vue immobile reste au repos. Tant que le processeur dessine la vue, il n'a pas de panneau.

**Ce qui retient `presenter.rs`** : les fenêtres flottantes. Le module `window` ne tient que la fenêtre
principale, et une surface de `t3dd_gpu` ne laisse pas voir ce qui est sous ses pixels transparents. Le fichier
disparaît quand ces deux manques sont comblés ; le repli sans carte demande alors un autre chemin.

**Ce qui n'est pas encore fait** (promis par le pas 9, rien n'en est retiré) :

- les fenêtres flottantes, les réglages, les fenêtres de l'éditeur et les panneaux détachés présentés par
  `present`, par leurs seuls rectangles changés ;
- le repli sans carte sans `presenter.rs`, puis le retrait de ce fichier et de l'appel direct au pont ;
- les rectangles changés donnés au système (`Present1`, `VK_KHR_incremental_present`) ;
- Windows et Linux ouverts ;
- le retrait des réglages `editor.present.*` que `present.*` remplace ;
- la mesure `editor-cadence` sur le nouveau chemin.

**Ce que la fenêtre principale ne mesure plus une fois passée au moteur** : l'heure de chaque image à l'écran
(le journal des images) et les attentes de l'écran. `present.status` et les mesures de latence de `present` les
remplacent ; `editor-cadence` doit les lire avant sa prochaine mesure.

## Rapport

**Transparence et panneau des mesures, 2026-12-23.** La carte mélange l'interface avec la vue du moteur : les ombres,
les coins ronds et le texte lissé laissent voir la scène. Le panneau des mesures se montre dans la vue de l'éditeur.

- **Relecture complète** : faite par un agent neuf, avec corrections. Le même agent a relu la réunion avec `develop`.
- **Contrôle du lot** : vert sous Linux, macOS et Windows, conformité et valeurs en dur comprises.
- **Sur une vraie carte (Metal)** : `sealed-draw`, 135 essais réussis, aucun échec, dont
  `the_covers_are_blended_over_the_view_on_the_card`. Cet essai échoue avec chacune de ses quatre fautes.
- **Pas encore vu à l'écran** : l'éditeur n'a pas encore été ouvert avec cette version.
