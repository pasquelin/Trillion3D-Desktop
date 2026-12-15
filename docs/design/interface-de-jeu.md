# Design — L'interface du moteur : éléments retenus, mise en page, texte, entrées, dessin par la carte

| | |
|---|---|
| **Chantier** | P3b (premier des deux designs ; `editeur.md` en dépend) ; lots propres aux jeux en P6b |
| **Statut** | BROUILLON |
| **Date** | 2026-11-30 |
| **Specs d'entrée** | `docs/specs/interface-en-jeu.md` (toute) ; `docs/specs/editeur.md` §17 (l'éditeur comme application de bureau : fenêtres, en-tête, ce qui s'ouvre par-dessus le contenu, notifications, glisser-déposer ; EX-15 à EX-26, Q-16 à Q-25, EDT-F18 à EDT-F32), le reste de `editeur.md` à connaître ; `docs/specs/pilotage-et-automatisation.md` |
| **Décisions qui encadrent ce design** | DEC-265 (une seule écriture par sorte de champ), DEC-269 (ce design avant les sept grands composants), DEC-270 et DEC-274 (l'accord d'une personne pour ce qui fait perdre du travail, sur le moment, jamais à l'avance), DEC-272 (le menu de l'application est celui du système), **DEC-275** (l'éditeur est une application de bureau qui utilise le système : ce que le système sait faire vient du système ; ce qui s'ouvre par-dessus le contenu est une fenêtre du système ; jamais rien de dessiné flottant dans la fenêtre qui l'ouvre, jamais de voile ; en-tête à nous sur chaque fenêtre), DEC-081 (l'apparence de l'éditeur web), DEC-142 et DEC-148 (tous les chemins écrits, plateformes à égalité) |
| **Études d'entrée** | `docs/references/etude-interface-jeu.md` (verrouillée, DEC-150 : ce design suit sa §3) ; `docs/references/etude-editeur.md` ; `docs/references/trillion3d-interface.md` (charte : ses valeurs sont des défauts de réglages, jamais des constantes) |
| **Crates concernées** | `t3dd_ui` (couche 4, déjà au plan) ; demandées par ce design, couche 4 : `t3dd_ui_macros`, `t3dd_ui_text`, `t3dd_ui_draw`, `t3dd_ui_access`, `t3dd_ui_debug` ; plus tard (P8) : `t3dd_ui_vector` |
| **Designs dont celui-ci dépend** | `core.md` (modules `ui`, `ui_text`, `ui_access`, `ui_debug`, `ui_vector` déjà réservés ; arènes de worker), `ordonnanceur.md` (bandes, tâches de fond), `ecs.md` (§3.22.3 : lien ordonné, aspects, `changed_rows`, création en masse), `scene.md` (§3.22.2 : l'écran est un document), `frame.md` (§3.17 point 2 : l'étape « interface » ; §3.17 point 8 et amendement 22 : dessin à la demande, `ImageRequestHandle`, `OutputActivity`), `commandes.md` (§3.10, §3.18.2 : l'interface est un client, domaine `ui`), `reglages.md` (portée `user`, famille `ui_access.*`), `gpu.md` (`VALIDÉ`, DEC-241 : bandes gardées, `RangeBuffer`, liaison unique, surfaces, chemin `compose`), `presentation.md` (`VALIDÉ`, DEC-251 : enregistrements d'entrée, anneaux, texte et méthode de saisie, faits `platform.a11y.*`, passe finale au blanc de papier) |
| **Designs pas encore écrits dont un lot dépend** | `shaders-et-pipelines.md` (P2 : compiler nos shaders), `render-graph.md` (P2), `renderer.md` (P3 : l'image d'une vue 3D), `image-finale.md` (P3c : la passe finale) ; ce qui en dépend est dit lot par lot (§14) |


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-01-2-exigences-reprises-des-specs.md](interface-de-jeu/02-01-2-exigences-reprises-des-specs.md) | 109 | 2. Exigences reprises des specs … `editeur.md` (spec) §17 : l'éditeur comme application de bureau |
| [03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md) | 294 | 3. Architecture … 3.6 La mise en page |
| [03-02-p1-3-7-les-entrees-le-focus-la-navigati.md](interface-de-jeu/03-02-p1-3-7-les-entrees-le-focus-la-navigati.md) | 89 | 3.7 Les entrées, le focus, la navigation |
| [03-02-p2-suite-une-entree-apres-l-autre-la-ma.md](interface-de-jeu/03-02-p2-suite-une-entree-apres-l-autre-la-ma.md) | 345 | suite : Une entrée après l'autre, la main mise à jour entre deux (DEC-279 ; spec interface-en-jeu.md |
| [03-02-p3-suite-la-capture-du-pointeur-par-l-a.md](interface-de-jeu/03-02-p3-suite-la-capture-du-pointeur-par-l-a.md) | 268 | suite : La capture du pointeur par l'application, et la caméra lue au plus tard (C-7 de presentation.md |
| [03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md) | 335 | suite : Ce que cette reprise a gagné sur le brouillon, sans rouvrir de reste (C) : le passage ne s'arrête |
| [03-03-p2-3-8-le-texte-les-polices-les-glyphes.md](interface-de-jeu/03-03-p2-3-8-le-texte-les-polices-les-glyphes.md) | 293 | 3.8 Le texte, les polices, les glyphes, les icônes, les messages … 3.14 L'interface dans le monde et le multijoueur : les points d'accroche (P6b) |
| [03-04-p1-3-15-ce-qu-il-faut-aux-grands-compos.md](interface-de-jeu/03-04-p1-3-15-ce-qu-il-faut-aux-grands-compos.md) | 242 | 3.15 Ce qu'il faut aux grands composants … 3.15.4 Le glisser-déposer : entre panneaux, entre fenêtres, depuis le système et vers lui |
| [03-04-p2-3-15-5-ce-qui-s-ouvre-par-dessus-le.md](interface-de-jeu/03-04-p2-3-15-5-ce-qui-s-ouvre-par-dessus-le.md) | 292 | 3.15.5 Ce qui s'ouvre par-dessus le contenu : une forme, deux hôtes (DEC-275) |
| [03-04-p3-3-15-6-le-menu-de-l-application-est.md](interface-de-jeu/03-04-p3-3-15-6-le-menu-de-l-application-est.md) | 142 | 3.15.6 Le menu de l'application est celui du système ; l'en-tête des fenêtres de l'éditeur … 3.15.7 Les boîtes de fichiers du système : ouvrir, enregistrer, choisir un dossier |
| [03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md) | 192 | 3.16 La frontière avec editeur.md, et le code de l'éditeur (l'aperçu d'alors) … 3.21 Les contrats déclarés en bas : aucune dépendance vers le haut (D14) |
| [03-05-p2-3-22-ce-qui-se-partage-entre-fils-sa.md](interface-de-jeu/03-05-p2-3-22-ce-qui-se-partage-entre-fils-sa.md) | 50 | 3.22 Ce qui se partage entre fils, sans verrou, sans unsafe, sans allocation |
| [04-01-4-api-publique.md](interface-de-jeu/04-01-4-api-publique.md) | 188 | 4. API publique |
| [09-01-p1-9-surface-de-commande.md](interface-de-jeu/09-01-p1-9-surface-de-commande.md) | 103 | 9. Surface de commande |
| [09-01-p2-reglages.md](interface-de-jeu/09-01-p2-reglages.md) | 142 | Réglages … Dans l'éditeur |
| [13-01-13-ecarts-risques-questions-ouvertes.md](interface-de-jeu/13-01-13-ecarts-risques-questions-ouvertes.md) | 246 | 13. Écarts, risques, questions ouvertes … 13.4 Questions pour le mainteneur |
| [13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md](interface-de-jeu/13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md) | 376 | 13.5 Ce que ce design demande aux autres designs |
| [13-02-p2-suite-frame-md-suite-ses-demandes-11.md](interface-de-jeu/13-02-p2-suite-frame-md-suite-ses-demandes-11.md) | 122 | suite : frame.md, suite (ses demandes 11 et suivantes sont plus haut), sur la voie tranchée par DEC-279 : |
| [13-02-p3-13-6-ce-qu-il-faudrait-verser-a-la-s.md](interface-de-jeu/13-02-p3-13-6-ce-qu-il-faudrait-verser-a-la-s.md) | 184 | 13.6 Ce qu'il faudrait verser à la spec interface-en-jeu.md … 13.10 Ce que la reprise d'accord avec presentation.md a changé (2026-11-30) |
| [13-03-13-11-les-reponses-du-mainteneur-dec-2.md](interface-de-jeu/13-03-13-11-les-reponses-du-mainteneur-dec-2.md) | 291 | 13.11 Les réponses du mainteneur (DEC-276, DEC-277) et la lecture d'Unreal (spec `interface-en-jeu.md` §17, `editeur.md` §18), versées le 2026-11-30 |

## Résumé pour le mainteneur (une page)

**Ce que fait ce système.** C'est la boîte à outils dont toute l'interface est faite, celle de
l'éditeur comme celle de ce que l'on fabrique avec le moteur, un jeu ou une autre application
(menus, barres de vie, fenêtres de réglages). Il garde en mémoire
l'arbre des éléments affichés (un bouton, un texte, une liste), calcule leur place, écrit le texte
dans toutes les langues, reçoit la souris, le clavier, la manette et le toucher, et dessine le tout
par la carte graphique. Sa règle de base : **quand rien ne change, il ne fait rien du tout**, ni
calcul, ni dessin, ni image envoyée à l'écran ; quand une chose change, il ne refait que cette
chose.

**Ce que ça change pour l'éditeur.** Chaque champ, bouton, liste ou ligne n'est écrit **qu'une fois**
(DEC-265), et le moteur le vérifie à chaque contrôle du dépôt : la liste des sortes de champs est
fermée, seuls deux endroits du code ont le droit de dessiner, un panneau ne peut qu'assembler des
champs existants, et un faux bouton fait d'un cadre et d'un texte ne peut pas réagir au clic. Le
système fournit aussi ce dont les grands outils ont besoin : des listes et des arbres de cent mille
lignes où seules les lignes visibles coûtent, et qui ne relisent que ce qui a changé ; une surface
qu'on fait glisser et qu'on zoome (courbes, ligne de temps, graphe de nœuds) ; le texte sur plusieurs
lignes, la saisie du chinois ou du japonais, l'écriture de droite à gauche ; le glisser-déposer entre
panneaux, entre fenêtres, depuis le bureau et vers lui. La vue 3D placée dans l'éditeur ne fait jamais
redessiner l'interface autour d'elle (DEC-039).

**L'éditeur est une application de bureau, pas une page web** (DEC-275). Tout ce qui s'ouvre
par-dessus le contenu suit votre règle, objet par objet (§3.15.5) : le menu du clic droit, les
notifications, les alertes (« voulez-vous vraiment… ») et les boîtes « ouvrir / enregistrer » sont
**ceux du système** ; une liste déroulante, la palette de commandes, le
choix d'un asset du projet s'ouvrent dans **une vraie fenêtre du système, sans bordure**, avec notre
contenu dedans, et peuvent dépasser de la fenêtre qui les ouvre ; le sélecteur de couleur, comme
dans Unreal, est une petite fenêtre à notre en-tête qui reste ouverte quand on clique ailleurs, avec
« valider » et « annuler » ; la fenêtre de réglages, un dialogue,
une fenêtre flottante, un panneau détaché sont des **fenêtres du système avec notre en-tête** (pas de
barre de titre du système), les boutons fermer, réduire et agrandir du système posés dedans, et l'on
déplace la fenêtre en tirant cet en-tête. **Plus rien n'est dessiné flottant dans une fenêtre, et il
n'y a plus de voile.** Les couleurs, les composants, la disposition et les libellés restent ceux de
l'éditeur web. Pour que ce soit rapide : les fenêtres qui servent aux listes et aux menus sont créées
d'avance et réemployées, une liste s'ouvre donc sans attendre la création d'une fenêtre (ce
qu'Unreal fait à chaque ouverture). Tout ce qui touche aux fenêtres elles-mêmes (les créer, les
garder en réserve, le menu du clic droit, les alertes, les notifications, les boîtes de fichiers)
appartient au plan de la fenêtre (`presentation.md`) ; ce plan-ci dit ce qui s'ouvre et le remplit.
Vos réponses du 30 novembre (DEC-276) : **les bulles d'aide sont celles du système** sur Mac et
Windows (les nôtres seulement sous Linux, qui n'en a pas) ; **nos barres de défilement suivent le
réglage de l'ordinateur** ; l'éditeur du moteur est dessiné par le processeur en attendant la carte
graphique ; les bibliothèques se téléchargent lot par lot, chacune redemandée avant avec son nom, sa
source et sa taille ; les sept sujets non lus dans Unreal ont été lus avant la validation (spec
`interface-en-jeu.md` §17, versée au §13.11).

**Une IA ne peut jamais approuver à la place d'une personne.** Quand une action fait perdre du travail
(vider la corbeille), l'accord vient d'une personne, sur le moment (DEC-270, DEC-274). Le design le
tient à la racine : chaque commande jouée par l'interface garde l'auteur et les droits de qui a
donné l'entrée ; un « clic » envoyé par une commande, même au bon endroit, n'approuve jamais ; ce
qu'une IA prépare (un avis à toucher, une boîte de fichiers qu'elle ouvre) joue sous ses droits à
elle, même quand c'est vous qui touchez ; seuls un vrai appui (souris, clavier, manette, toucher), un
lecteur d'écran passé par le système, ou votre réponse à l'alerte du système approuvent (§3.7,
« L'origine d'une entrée »). Et même un vrai appui n'approuve pas par mégarde : dans une telle
confirmation, la touche Entrée choisit toujours « Annuler », et le bouton qui approuve ne s'active
qu'après un court délai. **Une limite, dite franchement** : un programme (une IA comprise) qui pilote
l'ordinateur à votre place par les outils d'accessibilité du système, ou qui imite vos frappes auprès
du système, passe pour vous ; aucun logiciel ne peut le distinguer, c'est la même limite que pour un
programme qui taperait au clavier dans votre terminal.

**Ce que ça change pour ce que l'on fabrique avec le moteur** (un jeu ou une autre application ; dans
ce design, « un jeu » et l'hôte « jeu » désignent tout ce qui n'est pas l'éditeur, DEC-276). Le même
système, sans rien de l'éditeur : un écran immobile ne coûte rien, une barre de vie qui bouge ne coûte
que sa barre, et une application qui ne prend pas l'interface ne l'embarque pas. Ce que l'interface
prend ne va jamais à la scène : faire glisser un curseur du menu ne fait pas tourner la caméra, un clic
sur un bouton ne tire pas. La taille de l'interface suit celle de l'écran (un menu garde ses
proportions en 4K comme en 1080p), et la personne règle la taille du texte, le contraste, les couleurs
pour un daltonien et le mouvement. En plein écran, sur console, sur téléphone ou en casque, il n'y a
pas de fenêtres du système : listes, menus et alertes se dessinent dans l'image, comme dans tous les
jeux ; une application en fenêtre sur un bureau fait de même par défaut (table ci-dessous). La règle
est écrite et réglable par écran, jamais devinée (§3.15.5).

**Ce qui vient du système, jamais redessiné.** Le menu de l'application est celui du système (votre
consigne : « le menu doit etre native ») ; « sur chaque système » est la lecture de l'agent qui conduit
(DEC-272), à confirmer par vous. De même, ouvrir, enregistrer, importer et choisir un dossier passent
par la boîte de fichiers du système. Ce qui reste à nous : choisir un fichier **dans le projet** (le
navigateur de contenu), que la boîte du système ne sait pas montrer ; il s'ouvre dans une fenêtre du
système. Où se place le menu de l'application sous Windows et Linux maintenant que l'en-tête est à
nous (et, sous Linux avec GNOME, qui n'a pas de barre de menus du système), et qui dessine les boutons
de fenêtre sous Windows et Linux, ce sont des questions du plan de la fenêtre (`presentation.md`, ses
questions 12 et 13), posées une seule fois, là-bas.

**Chaque touche et chaque clic vont à ce qui a la main au moment où on les tape, comme chez Unreal :
c'est votre choix du 30 novembre** (DEC-279, « comme Unreal »). L'interface trie chaque entrée, une par
une, dans l'ordre, dans un passage très court juste avant chaque pas de la simulation et chaque image,
seulement quand une entrée qui compte est arrivée (la souris qui bouge sans rien changer à l'écran ne
déclenche rien). Tab puis une lettre très vite : la lettre va au champ où Tab a mis le curseur ; deux
Tab puis une lettre : au second champ ; un clic dans un champ puis une lettre : au champ ; un bouton
qui ouvre une fenêtre, un double clic qui ouvre un éditeur, un raccourci qui ouvre la palette : les
lettres qui suivent y vont ; un dialogue ouvert par une commande ou un minuteur pendant que l'on tape :
les lettres tapées après y vont ; un dialogue qui refuse de se fermer : la lettre suivante y reste ;
Échap qui ferme une liste puis une lettre : à ce qui retrouve la main (là, Unreal la perd) ; une partie
lancée dans l'éditeur et mise en pause, ou une fenêtre réduite, ne bloque jamais un clic ni une touche.
**Plus aucune touche ni aucun clic n'est perdu ni envoyé au mauvais endroit** : la promesse du plan de
la fenêtre (« aucun appui perdu ») est tenue sans exception, même quand le module de l'interface
s'arrête en route, pourvu que le code de chaque bouton et de chaque commande dise vrai sur ce qu'il
peut faire (vous ne pouvez plus marquer vous-même « sans effet » un raccourci qui ouvre quelque chose :
c'est refusé ; si le code d'un module se trompe, la touche qui suit peut aller au mauvais endroit,
compté). **Une chose à trancher : la souris** (§13.11 (1)). Votre décision disait que, pour qu'il ne
reste aucun cas, la souris attendrait aussi ; ce plan ne la fait pas attendre quand une partie la tient,
pour que la caméra garde sa vitesse, et il en reste deux petits cas de mouvement, jamais un appui : un
raccourci venu d'une manette ou d'un programme pendant qu'une partie tient la souris laisse la caméra
tourner encore le temps de le lire (environ 8 millièmes de seconde pour une manette sous Windows sans
la pièce récente de Microsoft pour les manettes, jusqu'à une image quand la simulation est en pause ;
pour un programme, le temps de son appel plus l'heure passée qu'il donne ; Unreal ne fait pas mieux
pour une manette) ; et au pointeur libre, une image peut montrer un mouvement qui ira à un bouton,
reprise à l'image suivante. L'autre voie, la souris qui attend aussi, ne laisse aucun cas mais rend la
caméra plus lente (de la durée de la préparation d'une image, et arrêtée derrière chaque entrée qui
fait attendre) et coûte un tri à chaque pas et à chaque image tant que la souris bouge : la limite de
latence de la caméra deviendrait une seconde exception. **Le prix, que
vous avez accepté** : une touche pour l'application passe par ce tri (un court délai, pas encore
mesuré) ; juste après un clic sur un bouton de l'interface, un raccourci ou Entrée dans un dialogue,
elle attend que l'interface ait fini, au pire environ une image et demie, un peu plus que chez Unreal ;
un clic attend la fin de la mise en page quand l'interface de sa fenêtre bouge (ce n'est pas moins
bien : Unreal attend de toute façon l'image suivante, ce clic part plus tôt que chez lui) ; et la
dernière relecture avant l'envoi de l'image ne rafraîchit plus une touche. Avec la voie
recommandée, la souris qui tourne la caméra garde sa vitesse, souris tenue par la partie comme pointeur
libre sur une vue immobile ; un raccourci de l'éditeur qui rend la souris pendant une partie lancée
arrête la caméra à l'instant, comme Unreal (sous macOS, pourvu que le clavier et la souris arrivent par
la même file, à vérifier au lot des chemins natifs). **Moins bien qu'Unreal** : un raccourci de
l'éditeur qui pourrait rendre la souris et ne la rend finalement pas arrête la caméra un court instant
(au pire environ une image et demie), puis elle rattrape tout ; un bouton de manette qui
commence un raccourci à deux boutons peut aussi l'arrêter pour rien, de même (compté) ; si le lot des chemins
natifs montre que le moteur ne sait pas, à l'arrivée d'une touche, si Ctrl ou une touche de ce genre est tenue,
une touche seule qui sert aussi à un tel raccourci (W, quand Ctrl+W rend la souris) l'arrête aussi, à
chaque appui, de même (compté) ; le point du prix dit « un peu plus que chez Unreal » ;
et l'image du pointeur libre, moins juste que lui sur ce seul mouvement ; la liste complète est au
§13.11 (1). **Ce que vous validez à la porte** sur ce sujet (la liste complète est au §13.11 (1)) : la
règle ; le prix ; la caméra et son exception ; les restes nommés ; les promesses de deux autres plans qui
changent : la simulation et l'image attendent ce court tri quand une entrée arrive, et le moteur fait
le travail de l'interface sans dessiner d'image pour une fenêtre réduite qu'une entrée attend (plan de
la boucle d'image, `frame.md`) ; une commande de l'interface prend effet en une image d'écran au lieu
d'un pas, dans un moment neuf où une commande peut s'appliquer, `ui_stage` (plan des commandes,
`commandes.md`) ; et le banc de la caméra qui gagne deux cas. Le menu de l'application et le menu du clic droit sont
ceux du système : c'est le système qui traite la touche suivante.

**Ce que devient le code de l'éditeur (l'aperçu d'alors).** *(Accord du 2026-12-03, §15 : l'aperçu n'est plus
jetable, il est devenu l'éditeur du moteur, avec son design `editeur.md`.)* Le rapport entre ses composants et
ceux de ce design se tranche dans `editeur.md` ; ce qui suit est ce que ce design proposait quand l'aperçu
devait être remplacé, et le §3.16 en garde la table. Pour chaque petit composant de l'aperçu, ce qu'il fait (ce qu'il répond
à un clic ou à une touche, ce qu'il retient, ses essais) passe tel quel ; **son dessin et sa place sont
réécrits** : ici la carte graphique dessine, et seulement ce qui a changé. Le code de dessin de
l'aperçu n'est pas jeté : il devient le dessin de référence qui sert aux essais et aux captures sans
carte graphique (à la place de la bibliothèque de dessin que l'étude prévoyait pour ces captures : un
écart dit au §13.1, parce qu'un seul dessin de référence sert à la fois de juge aux essais). La fenêtre
de réglages, les dialogues et les fenêtres flottantes de l'aperçu, dessinés dans la fenêtre avec un
voile, ne passent pas : ils deviennent des fenêtres du système. Les quinze langues de l'aperçu sont
gardées et deviennent des fichiers de textes. Le menu du système de l'aperçu passe au plan de la
fenêtre. La table complète, fichier par fichier, est au
§3.16.

**Ce qui n'est pas mesuré, ni lu.** Rien de ce design n'est mesuré : aucun banc n'a été écrit ni lancé
(votre consigne). Chaque choix qui attend une mesure garde un défaut écrit, et la mesure le corrigera.
Un chiffre de l'aperçu (environ 13 ms par image) n'est qu'un relevé de son journal, pas une mesure. Et
la lecture d'Unreal n'a pas été complétée avant ce design (DEC-269 : « d'après ce qui est
écrit ») : les menus, les fenêtres surgissantes et le glisser-déposer de son éditeur ont été lus le
2026-11-30 (spec éditeur §17 et §18) ; les sept autres sujets (saisie de texte, copier-coller, qui
reçoit la souris et le clavier, listes et arbres, styles, écritures de droite à gauche, accessibilité)
ont été lus avant la validation, comme vous l'avez demandé (DEC-276 (5) ; spec `interface-en-jeu.md`
§17) : le §13.11 dit, exigence par exigence et défaut par défaut, ce que ce design en fait.

**Ce qui attend d'autres plans.** Le dessin par la carte graphique attend deux plans pas encore
écrits (la compilation de nos programmes de carte graphique, et l'ordre des passes de dessin) ;
d'ici là, l'éditeur se montre par le dessin de référence, dessiné par le processeur (votre réponse à
la question 4, DEC-276 (1)).

**Ce que le design promet, en chiffres à vérifier par les bancs** : au repos, zéro travail et zéro
image ; un changement local coûte autant avec 1 000 éléments qu'avec 100 000 ; le nombre de dessins
envoyés à la carte ne dépend ni du nombre d'éléments ni du nombre d'images ; aucun accroc quand un
texte neuf apparaît ou quand la réserve des lettres est pleine.

**Plus aucune question ouverte dans ce plan-ci** (§13.4) ; le petit cas de la souris de la version
précédente est fermé comme chez Unreal (§13.11 (1)). Vous avez répondu aux questions 4, 12, 14 et 15, et aux téléchargements (DEC-276), puis au
choix sur les entrées (DEC-279, « comme Unreal », ci-dessus) ; la question 5, que vous n'aviez pas
comprise, est réglée par votre règle du 30 novembre (DEC-277 : en cas de doute, la logique d'Unreal, au
moins aussi bien), après lecture d'Unreal : les
boutons, champs et listes vivent dans **un paquet de code à part**, employé par l'éditeur et offert à
ce que l'on fabrique avec le moteur, comme chez Unreal (un module que le projet choisit : non choisi,
il n'est pas dans ce qui est livré). **Ce que vous validez à la porte** est listé au §13.11.

**Ce que ce design retient sans question** (vous pouvez renverser chacun d'un mot ; le détail est au
§13.4, sous le numéro dit) :

| Sujet | Ce qui est retenu | Pourquoi sans question |
|-------|-------------------|------------------------|
| les mesures avant la validation (question 1) | valider sans elles, comme pour le cœur du moteur ; chaque choix garde un défaut écrit que les mesures corrigeront | vous avez déjà dit « sans étude ni banc neufs » pour ce plan |
| deux gestes qui viennent d'Unreal (question 6) | garder le glisser sur un champ de nombre, geste courant ailleurs ; laisser au plan de l'éditeur le bouton « prendre le fichier choisi » | la règle demande de vous les signaler, pas de vous demander |
| les bords des lettres et des ombres (question 7) | comme dans l'éditeur web ; le calcul plus juste existe en réglage | l'apparence de l'éditeur web est votre décision |
| le repère du choix au clavier et à la manette (question 8) | un repère à la couleur d'accent, seulement quand on navigue au clavier ou à la manette, retiré au premier clic | l'accessibilité par défaut est votre décision |
| le glisser-déposer (question 11) | celui du système sous Windows et Mac dès le premier éditeur pour glisser vers le bureau et recevoir des fichiers ; **sous condition** pour glisser un objet de l'éditeur d'une de nos fenêtres à une autre : la prochaine version de la bibliothèque de fenêtres (encore en essai) le fait sans code délicat ; si elle n'est pas sortie au début de ce travail, on vous redemandera avant d'écrire deux petits morceaux de code que le compilateur ne vérifie pas ; d'ici là, le nôtre entre nos fenêtres ; le nôtre sous Linux | votre règle : ce que le système sait faire vient du système |
| les objets copiés (question 16) | par le presse-papiers du système, sous un format à nous et en texte : on les colle dans un autre éditeur ouvert | même règle |
| choisir une police installée (question 17) | la fenêtre du système sur Mac et Windows, notre liste sous Linux ; seulement quand l'éditeur en aura besoin | même règle |
| les menus de ce que l'on fabrique avec le moteur, en fenêtre (question 18) | dessinés dans son image, comme presque tous les jeux ; des fenêtres du système en réglage du projet | votre règle vise l'éditeur |
| les polices livrées avec ce que l'on fabrique avec le moteur (question 9) | plus tard, au lot qui livrera une application faite avec le moteur | aucune police n'est livrée avant |
| le délai avant qu'on puisse approuver une perte de travail | une seconde, dans notre dialogue (« Annuler » toujours choisi par Entrée) | un défaut de sûreté, réglable |

## 1. Objectifs et non-objectifs

**Ce que ce système fait en P3b.** Il est le socle d'interface du moteur (DEC-025, DEC-030, DEC-040,
DEC-063) : un arbre d'éléments **retenu dans l'ECS**, dans un monde à part, hors de la photo du
monde simulé (T-UI-1, `ecs.md` §3.22.3, `frame.md` §3.17 point 2) ; une mise en page par Taffy
derrière nos types, coupée au repos (T-UI-2) ; le texte par la pile de Parley, formé sur des tâches
de fond et gardé par contenu (T-UI-3) ; deux chemins de rendu des lettres (T-UI-4, DEC-191) ; des
formes dessinées par instances, en très peu de dessins, avec une image d'interface gardée en tuiles
et une couche vivante (T-UI-5) ; les entrées (pointeur, clavier, texte et méthodes de saisie,
manette, toucher, stylet), le focus par joueur, la navigation à arêtes puis spatiale (T-UI-9) ;
**ce qui s'ouvre par-dessus le contenu** (menus, listes, sélecteurs, bulles, dialogues, alertes,
notifications) sous **une seule forme**, que l'hôte pose dans le système (éditeur, DEC-275) ou dans
une couche de l'image (jeu) ; l'en-tête des fenêtres de l'éditeur (zones que l'on tire, boutons de
fenêtre) ; le glisser-déposer ; les styles par
jetons, qui sont des réglages ; l'accessibilité d'origine, arbre construit à la demande (T-UI-7) ;
la localisation par clés de texte (T-UI-10) ; et, pour les grands composants de l'éditeur, quatre
mécanismes communs : les rangées virtuelles, la surface libre, l'édition de texte riche en
plusieurs lignes, la session de glisser-déposer.

**Ce qu'il ne fait pas ici, et où c'est traité.**

| Hors de ce design | Où |
|-------------------|----|
| Les composants eux-mêmes (bouton, champ numérique, arbre de scène, champ de fichier, éditeur de courbes, ligne de temps, graphe de nœuds, éditeur de code…), les panneaux, la disposition, les menus de l'éditeur, les raccourcis par défaut | `editeur.md` (P3b), sur le contrat du §3.5 ; la crate où vivent les composants est la question 5 (§13.4) |
| Les panneaux placés dans le monde 3D (trois modes, T-UI-11), la liaison typée avec l'état d'un jeu (barre de vie liée à un composant répliqué), le lecteur d'écran intégré des consoles (T-UI-8), les sous-titres, les contrôles automatiques XAG sur chaque écran de jeu | P6b, lots `ui-monde-*` et `ui-jeu-*` (§14, seconde table) ; ce design pose leurs points d'accroche |
| La conversion vers le web (T-UI-12) | `export-web.md` (P8b) ; table « Export web » (§8) |
| Le dessin vectoriel général (Vello, T-UI-6) | module `ui_vector`, P8 ; rien de ce design n'en dépend |
| Le rendu de la vue 3D, sa tonalité | `renderer.md` (P3), `image-finale.md` (P3c) ; ce design en reçoit une image (§3.11) |
| **La couche du système** (DEC-272, DEC-275) : comment le moteur ouvre une fenêtre du système à notre en-tête, une fenêtre sans bordure par-dessus le contenu, le menu de l'application, le menu du clic droit, une alerte, une notification, une boîte de fichiers, un glisser-déposer du système, plateforme par plateforme ; où va la barre de menus de Windows sous un en-tête à nous ; les boutons de fenêtre sous Linux. Le menu de l'application est le menu du système (« le menu doit etre native » ; « sur chaque système » est la lecture de l'agent qui conduit, DEC-272, à confirmer) ; **jamais une barre dessinée dans l'en-tête** | `presentation.md` (module `window` et ses crates-frontière ; son amendement 14, écrit en ce moment par un autre architecte). Ce design **déclare** ce qui s'ouvre (la forme unique du §3.15.5 et le modèle de menu du §3.15.6), **demande** à la couche du système ce qu'il lui faut (demandes 1, 23, 24, 26 et 27 du §13.5) et **remplit** le contenu ; il ne nomme aucun type natif. Le contenu des menus de l'éditeur est à `editeur.md` |

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069). Les chiffres
ci-dessous sont des **seuils proposés**, à mesurer (§12) ; aucun n'est encore mesuré (§13.2).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Au repos, rien** : aucune étape d'interface, aucune lecture de liaison, aucun sommet, aucun envoi à la carte, **aucune image présentée** ; un pointeur immobile ou qui bouge sur une zone sans effet ne réveille rien | `GUI-F1`, `GUI-F2`, `GUI-F6`, `GUI-F7`, Flux A (§4 de la spec : dix étapes refaites chaque image, même immobile) ; EX-1, EX-11 | C-5 : `bench/interface-au-repos` et `bench/editeur-au-repos` : 0 passage de l'étape, 0 image, temps processeur du processus sous le bruit de l'inactivité ; `bench/cmp-interface` (§12) contre Unreal **dans son meilleur réglage** (invalidation globale allumée) |
| **Un changement coûte ce qui change** : un texte modifié parmi N éléments coûte le même temps pour N = 10³ et N = 10⁵ (pente sous le bruit) ; ni tri, ni recopie, ni envoi des éléments inchangés | `GUI-F2` (même en mode global, recopie et envoi de tout), `GUI-F13` ; EX-2 | `bench/interface-charge` : temps processeur et carte par image en fonction de N, 1 % et 10 % modifiés |
| **Peu de dessins, fixes** : le nombre d'appels de dessin dépend des pages de tuiles touchées et des couches, jamais du nombre d'éléments, de textures ni de découpes (liaison unique, découpe dans le shader) | `GUI-F10`, CL-11, CL-12, CL-13 ; EX-6 | compteur `ui.stats` (`draws`, `instances`) ; `bench/interface-charge` ; `bench/cmp-interface` |
| **Aucun accroc dû au texte** : une lettre neuve se dessine d'abord en courbes exactes pendant que l'atlas se remplit en tâche de fond ; un atlas plein rend ses pages les moins servies, jamais toutes | `GUI-F9`, CL-7, CL-8 ; EX-9 | `bench/interface-charge`, scénario « langue » : passage à des écritures chinoise, japonaise, arabe à cinq tailles ; pire image et écart-type (C-6) |
| **L'éditeur ne coûte rien à la vue 3D** : la vue est lue sans copie à la composition ; quand seule la vue bouge, l'étape d'interface ne tourne pas et aucune tuile n'est redessinée | `EDT-F3` (une vue temps réel fait repeindre tous les panneaux) ; DEC-039 | `bench/editeur-vue-3d` : écart de temps d'image dans le bruit ; compteur `ui.stats.stage_runs` = 0 pendant l'animation seule de la vue |
| **Une liste ou un menu s'ouvre sans créer de fenêtre** : dans l'éditeur, ce qui s'ouvre par-dessus le contenu est une fenêtre du système (DEC-275) prise dans une réserve créée d'avance et réemployée ; la règle « fenêtre du système ou couche de l'image » est écrite par racine et réglable, jamais devinée d'après un ancêtre | `EDT-F21` (une fenêtre du système et sa chaîne d'images créées à chaque ouverture de menu, de liste, de notification), `EDT-F32` (la règle tient à un composant ancêtre, sans réglage), `CL-24` ; EX-18, EX-19 de la spec éditeur | compteur `raised_created_beyond_pool` de la couche du système nul après l'échauffement, et B11 (`bench/surgissantes` de `presentation.md`) ; scénario « ouvrir une liste cent fois » de `bench/interface-charge` : la liste visible à l'image qui suit le clic à taille égale (une image plus tard à une autre taille, compté), zéro allocation de l'interface ; essais `raised_open_creates_no_window_after_warmup`, `raised_root_lives_with_its_pool_window` |
| **Une boîte modale n'arrête rien** : le moteur, la vue 3D et les autres fenêtres continuent ; la fenêtre bloquée l'est par le système, comme dans toute application | `EDT-F24` (le moteur ne tourne plus tant qu'une boîte est ouverte, boucle imbriquée à 60 passes figées) ; EX-21 | essai `modal_keeps_engine_and_other_windows_running` ; `bench/editeur-vue-3d` avec une alerte ouverte : écart dans le bruit |
| **Une image plus belle (C-11)** : texte calé sur la grille de pixels aux tailles courantes, exact à toute échelle, en perspective et zoomé ; interface composée à la résolution de l'écran, après la mise à l'échelle, au blanc de papier en HDR | spec §13 (texte bien fait) à dépasser ; T-UI-4, T-UI-5, T-LAT-12 | `prep-ui-texte` (erreur contre un rendu de référence, à 12, 14, 16, 24, 48 px et 100, 150, 200 %) ; capture HDR de `examples/p3b-editeur` |

**Ce que cela apporte à C-10.** L'interface n'emprunte plus de temps à l'image du jeu : au repos rien,
en jeu le coût d'un HUD est celui de ce qui bouge dedans, et l'étape tourne sur les workers, hors
de la simulation (D2, D3). Chaque milliseconde que l'interface d'Unreal prend à chaque image (spec
§10 : prepass, peinture, regroupement, envoi des sommets, chaque image) est rendue au jeu. **Seuils
proposés**, à la taille d'une fenêtre d'éditeur plein écran sur la machine de mesure (3 400 × 2 080
pixels) : au repos 0 ms ; pour une interaction courante (survol qui change, frappe dans un champ, menu
qui s'ouvre), au plus 0,5 ms de processeur et 0,5 ms de carte (médiane, `bench/interface-charge`).
Pour ordre de grandeur seulement, et **sans valeur de mesure** : le journal de l'aperçu, pendant les
deux minutes où le mainteneur l'a eu en main (commit `6097f23a`), a relevé environ 13 ms par image en
moyenne et 18 ms au pire à cette taille, l'image entière composée sur le processeur ; ce relevé n'est
pas un banc de `bench/` (ni commande rejouable, ni état de la machine, 05 « Règles de mesure »), et ce
qui en est la cause n'a pas été profilé.

## 2. Exigences reprises des specs
[02-01-2-exigences-reprises-des-specs.md](interface-de-jeu/02-01-2-exigences-reprises-des-specs.md)
### `interface-en-jeu.md` : les seize exigences
[02-01-2-exigences-reprises-des-specs.md](interface-de-jeu/02-01-2-exigences-reprises-des-specs.md)
### Les treize questions
[02-01-2-exigences-reprises-des-specs.md](interface-de-jeu/02-01-2-exigences-reprises-des-specs.md)
### Défauts locaux de la spec
[02-01-2-exigences-reprises-des-specs.md](interface-de-jeu/02-01-2-exigences-reprises-des-specs.md)
### Ce que `editeur.md` (spec), `etude-editeur.md` et la charte demandent à ce socle
[02-01-2-exigences-reprises-des-specs.md](interface-de-jeu/02-01-2-exigences-reprises-des-specs.md)
### `editeur.md` (spec) §17 : l'éditeur comme application de bureau
[02-01-2-exigences-reprises-des-specs.md](interface-de-jeu/02-01-2-exigences-reprises-des-specs.md)
## 3. Architecture
[03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md)
### 3.1 Vue d'ensemble
[03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md)
### 3.2 Le modèle : monde d'interface, racines, éléments, écrans
[03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md)
### 3.3 Les aspects sales, et la règle « rien n'est recalculé »
[03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md)
### 3.4 Les abonnements : la liaison sans sondage
[03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md)
### 3.5 Le contrat d'un composant (DEC-265)
[03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md)
### 3.6 La mise en page
[03-01-3-architecture.md](interface-de-jeu/03-01-3-architecture.md)
### 3.7 Les entrées, le focus, la navigation
[03-02-p1-3-7-les-entrees-le-focus-la-navigati.md](interface-de-jeu/03-02-p1-3-7-les-entrees-le-focus-la-navigati.md)
### 3.8 Le texte, les polices, les glyphes, les icônes, les messages
[03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md)
### 3.9 Les styles par jetons, les thèmes, les densités
[03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md)
### 3.10 Le dessin : des instances calculées dans le shader
[03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md)
### 3.11 La couche gardée : tuiles, couche vivante, composition
[03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md)
### 3.12 Le repos et le réveil
[03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md)
### 3.13 Module au choix ou socle (DEC-101)
[03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md)
### 3.14 L'interface dans le monde et le multijoueur : les points d'accroche (P6b)
[03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md](interface-de-jeu/03-03-p1-suite-ce-que-cette-reprise-a-gagne-s.md)
### 3.15 Ce qu'il faut aux grands composants
[03-04-p1-3-15-ce-qu-il-faut-aux-grands-compos.md](interface-de-jeu/03-04-p1-3-15-ce-qu-il-faut-aux-grands-compos.md)
### 3.16 La frontière avec `editeur.md`, et le code de l'éditeur (l'aperçu d'alors)
[03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md)
### 3.17 L'accessibilité d'origine
[03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md)
### 3.18 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md)
### 3.19 Table des chemins (DEC-142, DEC-148)
[03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md)
### 3.20 Ce qui dépend de designs pas encore écrits
[03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md)
### 3.21 Les contrats déclarés en bas : aucune dépendance vers le haut (D14)
[03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md)
### 3.22 Ce qui se partage entre fils, sans verrou, sans `unsafe`, sans allocation
[03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md](interface-de-jeu/03-05-p1-3-16-la-frontiere-avec-editeur-md-et.md)
## 4. API publique
[04-01-4-api-publique.md](interface-de-jeu/04-01-4-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Dépendances, parallélisme |
|---------|----|-------|---------------------------|
| passage de routage (DEC-279) | le lot de routage, un seul nœud exclusif sur un worker, bande `Urgent` (`frame.md`, demande 30) | avant le lot de pas de la piste des entrées et avant le lot d'image, seulement si une entrée qui compte est arrivée depuis le passage d'avant ; aussitôt après une publication de l'étape quand il reste à router (à la fin du lot de routage en vol s'il y en a un : le réveil est retenu, sans condition d'arrivée) ; au repos, au plus un par `ui.route.rest_min_interval_us` | applique d'abord les demandes de main publiées ; **ne route rien du tout** tant que la main de l'étape lancée n'est pas publiée (`image_started > hand_published`), ni, s'il est arrêté, tant que la publication qui répond à son arrêt n'est pas là (la marque de boîte de la main qui atteint l'entrée qui l'a arrêté, la géométrie attendue) : il garde alors « reste à router » ; sinon il lit les anneaux des producteurs dans l'ordre de la fusion jusqu'à sa borne, et route chaque enregistrement à l'anneau routé (plein : versé dans les sommes, jamais d'arrêt) ou, par le routeur, à la boîte d'arrivée, la main mise à jour entre deux (§3.7) ; s'arrête après une entrée qui active un élément qui peut changer la main, avant une cellule pleine, un élément inconnu, une boîte pleine, et pose alors « reste à router » ; publie la zone du pointeur, `routed_until` et son relevé ; lectures sans verrou de l'instantané et de la main (§3.22) ; aucune allocation ; jamais deux passages à la fois (l'état du routeur est l'entrée possédée du lot) ; demande une image de la fenêtre si l'interface reçoit ce qui change ce qu'elle montre, et toujours pour une entrée qui fait attendre ; les producteurs n'y font qu'avancer les sommes capturées sous le mot posé, baisser le mot après un accord qui suspend, et tester les positions contre la zone |
| étape « interface » | les workers de l'image (`frame.md` §3.17 point 2), après la prise des emplacements publiés, avant la préparation du rendu ; dans le monde d'interface | à une image demandée, pour les racines qui ont du travail (§3.12) ; dans un lot d'image sans travail pour elle, le nœud ne fait que publier `hand_published` et finit sur place ; **sans image** (fenêtre réduite ou cachée, hôte sans sortie), dans un lot d'étape sans image que le conducteur lance quand une entrée attend sa réponse, jamais pendant un lot qui porte déjà l'étape (son état est une seule entrée possédée ; §3.7, « Quand l'étape ne tourne pas » ; demande 30 (d)) : sous-étapes 1 à 7 seulement | à son départ, prend la **marque** de sa boîte (sa position d'écriture), et, si rien ne peut changer la main d'après ce qui est avant elle, **publie la main** avec cette marque ; sous-étapes en ordre : (1) la boîte d'arrivée **jusqu'à la marque** (ce qui vient après attend l'étape suivante), **un seul nœud pour toutes les racines** (m8), lue dans l'ordre, chaque entrée livrée à l'élément que le routeur a marqué → intentions → commandes, les questions de choix répondues, et les commandes `ui.*` remises à l'étape (demande 31 à `commandes.md`) ; (2) alimentations ; (3) ouvertures, fermetures, rangées recyclées, puis **publication de la main** si elle n'est pas déjà faite, avec la marque et les demandes de main (dont la réponse à chaque entrée qui a fait attendre, même si son élément ou sa racine n'existe plus) (aucune sous-étape suivante ne change la main) ; (4) styles ; (5) texte (résultats des tâches, formage immédiat sous budget, tâches neuves) ; (6) mise en page, **un nœud par mur sali, en parallèle**, et par racine ; (7) grille de choix et voisins des flèches : **publication de la géométrie** (faite même quand la mise en page est reportée, avec les places d'avant) ; (8) peinture des éléments au dessin sale, **par plages, en parallèle** (chaque élément écrit sa plage) ; (9) régions abîmées, répartition par tuile ; (10) sens (si un client est branché). À chaque publication, si « reste à router » est posé, l'étape réveille le conducteur. Une minuterie qui dépend de l'absence d'une entrée attend `routed_until` (§3.7) |
| formage, tracé des glyphes, chargement des polices, presse-papiers | bande `Deferred` de l'ordonnanceur | à la demande | jamais attendus par l'étape ; résultats pris à l'étape suivante ; un résultat arrivé demande une image de sa racine |
| envoi des plages, tracé des tuiles, liste de composition | préparation du rendu de la sortie (`t3dd_ui_draw`), sur un worker de l'image | à une image où l'étape a produit du travail, ou où une vue a changé | une bande de copie (plages), une bande de rendu par page de tuiles touchée, gardée tant qu'elle ne change pas (`CommandTape::keep`, `gpu.md` §3.10) ; aucune lecture de la carte vers le processeur |
| composition | la passe finale de la sortie (`presentation.md` §3.13), sur le fil de présentation | à chaque image présentée | lit la liste de composition |
| adaptateur d'assistance | le fil principal (rappels du système), et, sous Linux, le fil de bus d'AccessKit (§10, fils de bibliothèques) | quand un client parle | les demandes du client deviennent des commandes `ui.*` ; l'arbre se pousse depuis l'étape |
| ce qui s'ouvre, côté système (fenêtres de la réserve, menus du clic droit, alertes, avis, glisser-déposer du système) | le fil principal, par la couche du système (`system_ui`) ; l'étape ne fait qu'appeler ses commandes | à l'ouverture et à la fermeture, jamais à une image sans changement | l'étape n'attend jamais le fil principal ; ce qui se passe quand une boucle du système tient le fil principal est dit par `presentation.md` 14.7 (`window.main_busy_ms`) : l'étape, la simulation et les fils de présentation continuent, et les demandes de l'interface attendent dans la file, sans rien bloquer |
| carte des zones de l'en-tête | l'étape d'interface, à la mise en page, publie ; le fil principal lit (couche du système) | à chaque mise en page qui change les zones d'une fenêtre | une carte neuve par publication, jamais au repos (§3.22) |

**Pipelining** (D3) : l'interface de l'image N se prépare pendant que la simulation avance au pas
suivant et que la carte rend l'image N−1 ; elle ne lit que des copies publiées du monde simulé. Aucun
point de synchronisation avec la simulation. **Aucun verrou** sur le chemin de l'image (contre
`GUI-F12`) : la ressource de rendu n'est jamais tenue pendant la peinture (la peinture n'écrit que des
tableaux du processeur ; l'envoi suit). **Rien n'attend** : budget de l'étape avec report, tâches non
attendues, presse-papiers et polices hors de l'image, aucune lecture de la carte.

## 6. Mémoire

| Donnée | Disposition | Durée de vie | Budget |
|--------|-------------|--------------|--------|
| éléments | colonnes de l'ECS (structure de tableaux), une colonne par aspect | de l'ouverture à la fermeture de l'écran ; rangées virtuelles recyclées | quelques centaines d'octets par élément (à mesurer, `prep-ui-mise-en-page`) |
| état d'un composant | un composant de l'ECS, tailles fixes ; texte d'un champ dans une réserve faite à la création | celle de l'élément | `ui.edit.reserve_bytes` par champ |
| enregistrements d'instance | un tableau par racine, découpé en plages par élément (un allocateur de plages réservé, comme le `RangeBuffer` de la carte) | celle de l'élément ; une plage se rend à la fermeture | 64 octets par primitive ; 20 000 primitives = 1,25 Mio |
| plages sur la carte | `RangeBuffer` (`gpu.md`) : seules les plages écrites depuis le dernier envoi partent | idem | idem |
| grille de choix, instantané publié | un tableau de mots atomiques par fenêtre (§3.22), réservé à l'ouverture de la racine pour le plus grand écran connu, possession partagée d'infrastructure entre l'étape et le passage de routage | celle de la racine | par cellule de `ui.hit.cell_px` : un numéro de séquence et `ui.hit.cell_entries` entrées de deux mots (16 octets) ; un écran de 3 840 × 2 160 en cellules de 64 px et 16 entrées ≈ 0,5 Mio ; plus la table de la main, `ui.focus.map_slots` lignes de quatre mots (16 Kio aux défauts), la table des accords qui suspendent la capture (2 Kio : un bit par accord possible, §3.7 (i)), les demandes de main, `ui.route.hand_requests` × 16 octets, et, une fois pour le module, la boîte d'arrivée, `ui.route.inbox_records` × 80 octets (320 Kio aux défauts) (§3.7, §3.22) |
| état du routeur (la main du moment, DEC-279) | un seul, entrée possédée du lot de routage, de taille fixe (réservé à l'installation du module, par joueur et par fenêtre) | celle du module `ui` | quelques mots par joueur et par fenêtre, plus les boutons tenus |
| sommes et boutons tenus de l'application, sommes capturées, mot du pointeur, mot et relevé de zone, bornes et relevé du passage (`InputStateBoard`, `RouteBounds`, demande 1) | à côté des mots d'origine : une case par appareil (les sommes), une par fenêtre (le mot du pointeur, la zone, son relevé), un jeu par étage de sortie (les bornes, le relevé du passage) ; réservés à l'installation du module `input` | celle de la table des appareils et des fenêtres | par appareil : deux sommes de 8 octets de chaque sorte et les mots de bits des boutons ; par fenêtre : quatre mots ; les bornes et le relevé : quelques dizaines d'octets plus deux mots par appareil |
| cache de formes | table bornée, clés comparées en entier | jusqu'à éviction (jamais une forme tenue) | `ui.text.cache_bytes` |
| atlas | pages de texture (8 bits ; une page RVBA pour la couleur) | page rendue entière quand elle est la moins servie | `ui.atlas.page_px`² × `ui.atlas.pages_max` |
| magasin de courbes | un tampon de la carte, contours en bandes | par glyphe, rendu avec sa page de courbes | `ui.curves.budget_bytes` |
| tuiles | pages de la carte (sRVBA 8 bits) ; tuiles pleines sans pixels | jusqu'à éviction (hors de vue, budget) | `ui.tiles.budget_bytes` ; une fenêtre pleine de 3 400 × 2 080 pixels ≈ 28 Mio |
| palette | un tampon de la carte, une entrée par jeton | celle du thème | quelques Kio |
| racines des fenêtres de la réserve (éditeur) | une racine par fenêtre que la couche du système tient en réserve (`system_ui.popup.pool`, `presentation.md` 14.5) ; ses colonnes, son instantané borné à `ui.raised.max_work_share_permille` de la zone de travail, son tableau d'instances de `ui.raised.instances_initial` | de la première prise de la fenêtre à sa rendue par la couche | par racine : l'instantané d'une surface au plus (et non d'un écran entier), plus `ui.raised.instances_initial` × 64 octets ; la mémoire de carte des fenêtres est comptée et bornée par la couche (`system_ui.popup.pool_bytes`) |
| demandes de ce qui s'ouvre | tables fixes de la racine (une entrée par surface ouverte, au plus `ui.raised.max_depth`) ; la réserve de rangées résolues des menus du système (`ui.menu.resolved_bytes`) | de l'ouverture à la fermeture ; la réserve de rangées, de l'installation à l'arrêt | quelques dizaines d'octets par surface ; `ui.menu.resolved_bytes` |
| mémoire de travail d'une étape | arènes des workers (`core.md` §3.16), remises à zéro à la fin de l'étape | une étape | — |

**Allocations par image : zéro** après l'échauffement (C-2, EX-4) : tout est réservé à l'ouverture
d'une racine, d'un écran ou d'un champ, ou pris dans les arènes. Les exceptions sont des événements, pas
des images, et sont comptées : un champ qui dépasse sa réserve (`ui.edit_grow`), un cache ou une page
qui grandit jusqu'à son plafond (`ui.cache_grow`), et la **première ouverture** d'un écran ou de ce
qui s'ouvre par-dessus le contenu (son modèle compilé et ses colonnes, faits une fois puis gardés par empreinte, §3.2 ;
comptée par `ui.cache_grow`). Essai `ui_stage_allocates_nothing` (allocateur qui
compte, `t3dd_alloc`) sur une étape qui survole, frappe dans un champ réservé, défile une liste de
cent mille rangées et ouvre un menu déjà ouvert une fois. **Rien ne change → rien n'est touché** :
aucune page, aucune ligne, aucun tampon relu ni écrit.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Les éléments sont des entités de l'ECS, reliées par le lien ordonné et des poignées générationnelles ; l'état d'un composant est un composant de l'ECS ; aucun `Rc`, aucun `Arc`, aucun ramasse-miettes ; un écran est un document projeté, jamais un graphe d'objets dupliqué ; aucun second ou troisième arbre (contre `GUI-F11`) | essai `ui_types_hold_no_shared_pointer` (lecture des types d'état par la réflexion : aucun champ de pointeur partagé) ; relecture de conformité |
| D2 | oui | L'étape tourne sur les workers de l'image, hors de la simulation ; murs et racines en parallèle ; formage, glyphes, polices, presse-papiers en tâches de fond ; peinture par plages en parallèle ; ce qui se partage entre fils a un seul écrivain et une forme sûre (§3.22) | essais `ui_stage_parallel_walls` (deux murs salis tournent sur deux workers à 2 workers), `router_reads_snapshot_while_published`, `paint_ranges_are_disjoint` ; profil de `bench/interface-charge` |
| D3 | oui | L'interface de l'image N se prépare pendant le pas suivant et pendant que la carte rend N−1 ; elle ne lit que des copies publiées (`frame.md` §3.9) | essai `ui_reads_only_published_state` ; `bench/editeur-vue-3d` |
| D4 | oui | Réserves à l'ouverture, arènes de worker, aucune chaîne copiée par image, aucun tableau d'enfants alloué (contre `GUI-F4`) ; le passage de routage, ses anneaux, sa boîte, ses tables, ses bornes, ses relevés et ses zones sont réservés à l'installation du module et à l'ouverture d'une racine | `ui_stage_allocates_nothing` (C-2), `routing_allocates_nothing` (un passage qui route, s'arrête, verse dans les sommes un anneau routé plein et publie sa zone : zéro allocation après l'échauffement) |
| D5 | oui | Les composants se déclarent par une dérivation qui écrit une table statique ; les écrans se lisent par la réflexion à la compilation de `ecs.md` ; aucune édition par texte intermédiaire ; aucune recherche de champ par nom à l'exécution | essai `screen_open_does_no_name_lookup` ; relecture |
| D6 | oui | Une pipeline d'instances (variantes par format de cible), une de courbes, leur part de la passe finale : toutes créées au chargement (C-3) ; aucun shader par composant | compteur de pipelines de `gpu.md` après chargement = constant pendant `bench/interface-charge` |
| D7 | oui | Aucun dessin par élément : un dessin par page de tuiles touchée, un par couche vivante, la composition ; textures par liaison unique, découpe dans le shader (contre `GUI-F10`) | compteur `ui.stats.draws` ; essai `draws_do_not_grow_with_elements` (10³ et 10⁵ éléments, un changement : même nombre de dessins) |
| D8 | oui | Accès déclarés dans l'en-tête de chaque bande (`gpu.md` §3.10) ; les barrières entre tracé des tuiles et composition viennent du graphe de rendu quand il existe (§3.20) | vérificateur strict de `gpu.md` en CI sur les bandes de l'interface |
| D9 | oui | Aucun script, aucune liaison interprétée : composants en Rust, intentions vers des commandes typées, alimentations par abonnement (contre `GUI-F5`) | relecture ; essai `ui_intents_resolve_commands` |
| D10 | oui | Un écran est un document : rechargé à chaud comme tout document (`scene.md`), recompilé par empreinte, sans redémarrer ; les jetons sont des réglages à chaud | essai `screen_hot_reload_keeps_focus_and_scroll` |
| D11 | non | sans objet : le processus enfant de « Jouer » est à P8 (`mode-play.md`) ; ce design n'y ajoute rien (l'image du jeu entre dans l'éditeur comme une vue, genre `View`) | — |
| D12 | oui | Plusieurs joueurs locaux, focus par joueur, racines par joueur ; l'interface hors de la photo, lisant l'état publié ou prédit, agissant par commandes datées (DEC-136) ; positions des panneaux du monde en `f64` côté monde (P6b) | essai `two_players_have_two_focuses` ; `ecs.ui_type_predicted` |
| D13 | oui | Polices, formes, glyphes, presse-papiers : jamais sur le fil de l'image ; une forme ou un glyphe absent se remplace (taille provisoire, courbes) sans attendre | `ui_stage_never_waits` (une police lente simulée : l'image part à l'heure) |
| D14 | oui | Six petites crates ; aucun générique public entre crates : tables de fonctions de composants, traits objets aux frontières froides (`UiDrawer`, `RowSource`) ; les contrats que lit la couche 2 (le routeur des entrées, la liste de composition, le menu natif et les boîtes de fichiers) sont déclarés dans la couche 2 et réalisés ici (§3.21) : aucune dépendance vers le haut | `dev.crate_graph.check` (et ses arêtes refusées, §3.5) ; temps de build C-1 |
| D15 | oui, **avec l'exception à EX-11 que le mainteneur a acceptée** (DEC-279), à sa taille du §3.7 | Le passage de routage court tourne avant chaque lot de pas et chaque lot d'image où une entrée qui compte est arrivée, et aussitôt après une publication qui le libère : l'application reçoit ses entrées au pas qui suit, l'interface à l'image suivante ; la caméra à la souris capturée garde la relecture d'avant l'envoi (le mouvement capturé est sommé par son producteur, sans lot de routage tant qu'aucune touche n'arrive), et la caméra au curseur libre aussi dans le cas prouvé ; la capture se retire à l'arrivée de la touche qui la retire ; l'étape publie sa main à son départ quand rien ne peut la changer ; ce que l'interface prend n'atteint jamais l'application (anneau routé, sommes, boutons tenus) ; un relâché suit son appui ; curseur du système, jamais dessiné ; aucun lissage des entrées ; une liste s'ouvre sans créer de fenêtre (la réserve) ; ce qui reste de retard pour une touche de l'application est dit au §3.7 (« Ce que coûte la voie choisie ») | `bench/latence` : C-7 (souris capturée et curseur libre), un clic sur un bouton, une touche de l'application avec et sans interface, une touche après un clic d'interface (§12) ; `ui_drag_does_not_move_game_camera`, `release_follows_its_press`, `routed_ring_keeps_one_writer`, `captured_motion_reaches_camera_before_routing`, `break_chord_stops_camera_at_once`, `free_cursor_camera_rereads_what_a_pass_would_route`, `input_age_with_router` ; comptes `ui.input_unclaimed`, `route.held` et `route.bound_waits` publiés par le banc |
| D16 | oui | Rien quand rien ne change : aucune étape, aucune lecture, aucune écriture de la carte, aucune image ; un changement ne coûte que ses aspects, sa plage et ses tuiles ; la vue 3D seule ne fait tourner aucune étape d'interface ; une fenêtre de la réserve cachée ne présente rien et rend sa surface après `system_ui.popup.keep_ms` (la réserve de `presentation.md` 14.5) ; aucune fenêtre créée à l'ouverture d'une liste après l'échauffement ; la carte de l'en-tête n'est publiée que quand elle change ; **le routage au repos** : aucun lot quand rien qui compte n'arrive ; une souris qui bouge dans la zone calme du pointeur (à l'intérieur d'un même élément sensible, ou sur ce qui ne réagit pas) ne fait partir aucun lot, ni réveil du conducteur ; un lot quand elle sort de la zone (elle change d'élément sensible), au plus un par `ui.route.rest_min_interval_us` (la période de l'écran), et un quand un anneau de producteur est à moitié plein d'entrées qui ne comptent pas (contre `GUI-F1`, `GUI-F2`, `GUI-F6`, `GUI-F7`, `EDT-F3`, `EDT-F4`, `EDT-F21`) | C-5 : `bench/interface-au-repos`, `bench/editeur-au-repos` (avec un scénario « souris qui bouge sur une liste sans survol » : zéro lot de routage, zéro image) ; `ui_at_rest_runs_nothing`, `view_only_change_runs_no_ui_stage`, `raised_open_creates_no_window_after_warmup`, `hidden_pool_window_presents_nothing`, `header_map_published_only_on_change`, `calm_motion_starts_no_routing_lot` |

Défauts locaux de la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `GUI-F1` aucun cache par défaut | il n'y a pas de mode « sans cache » : l'arbre est retenu, les aspects sont des drapeaux exacts, les tuiles gardent l'image (§3.3, §3.11) | `ui_at_rest_runs_nothing` |
| `GUI-F2` le cache ne couvre pas la fin du pipeline | seules les plages écrites partent ; seules les tuiles abîmées se retracent ; aucun tri, aucune recopie des lots inchangés ; aucun tampon créé par image (§3.10, §3.11) | `bench/interface-charge` (pente en N) |
| `GUI-F3` tout sur le fil de jeu | étape sur les workers, tâches de fond, passage de routage sur un worker, dans un lot à lui (§5) | D2, D3 |
| `GUI-F4` allocations dans la boucle chaude | §6 | `ui_stage_allocates_nothing` |
| `GUI-F5` liaisons évaluées chaque image par du script | abonnements, aucun script (§3.4) | `feed_reads_nothing_when_unchanged` ; `prep-ui-reactivite` |
| `GUI-F6` choix et survol hors entrée | aucun mouvement synthétique ; le passage ne transmet qu'un changement d'élément sous le pointeur, et un mouvement dans la zone calme ne fait partir aucun lot ; un changement de disposition sous un pointeur immobile se traite **une fois**, à la mise en page qui l'a causé (§3.7) | `pointer_over_dead_zone_requests_nothing` ; `relayout_under_still_pointer_updates_hover_once` |
| `GUI-F7` mise à jour permanente de la couche de jeu | les entrées de racine (taille, échelle) ne changent que sur un avis de la fenêtre (§3.2) | `ui_at_rest_runs_nothing` |
| `GUI-F8` interface du monde redessinée en permanence | point d'accroche §3.14 : texture rafraîchie seulement si une tuile est abîmée (P6b) | `prep-ui-monde` (P6b) |
| `GUI-F9` glyphes synchrones, vidage global | tracé en tâche de fond, courbes en attendant, pages rendues une à une (§3.8) | scénario « langue » de `bench/interface-charge` |
| `GUI-F10` lots fragmentés | liaison unique, découpe dans le shader, pas de couches numérotées (§3.10) | `draws_do_not_grow_with_elements` |
| `GUI-F11` triple arbre | un seul arbre, dans l'ECS ; un écran est un document compilé (§3.2) | D1 |
| `GUI-F12` verrous larges | aucun verrou sur le chemin de l'image ; aucune attente d'un tampon de dessin (§5) | relecture ; `ui_stage_never_waits` |
| `GUI-F13` texte non mémorisé | forme gardée par contenu, jamais recalculée sans changement (§3.8) | `text_shaped_once_per_content` |
| `GUI-F14` mécanismes empilés et exclusifs | un seul mécanisme, sans réglage global qui change les règles (§3.3) | relecture |
| `GUI-F15` observation limitée aux outils d'éditeur | arbre, états, compteurs, régions abîmées, tuiles par commande, sans fenêtre (§9) | test de parité ; `ui.tree.get` sur un hôte sans fenêtre |
| `EDT-F3` (spec éditeur) un viewport temps réel repeint tout | §3.11 | `bench/editeur-vue-3d` |
| `EDT-F4` (spec éditeur) panneaux qui sondent leurs objets | alimentations par événements de document (§3.4) | `feed_reads_nothing_when_unchanged` |
| `EDT-F18` à `EDT-F32` (spec éditeur §17) | table « Défaut de la spec éditeur » du §2 | essais nommés au §3.15.5 et au §3.15.6 |

## 8. Techniques appliquées

Le chemin de chaque plateforme est à la table du §3.19.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-UI-1` arbre retenu dans l'ECS, aspects, abonnements, hors de la photo ; immédiat en module de débogage | MUST | oui | §3.2, §3.3, §3.4 ; `ui_debug` (§3.13) | à mesurer (`prep-ui-reactivite`) |
| `T-UI-2` Taffy derrière nos types, murs, coupée au repos, budget, tâches de fond | MUST | oui | §3.6 | à mesurer (`prep-ui-mise-en-page`) |
| `T-UI-3` pile Parley, formage en tâche de fond, cache par contenu, jeu minimal de polices | MUST | oui | §3.8 ; polices livrées : question 9 | à mesurer (`prep-ui-ecritures`) |
| `T-UI-4` texte à deux chemins (atlas calé, courbes Slug), frontière par banc | MUST | oui | §3.8 | à mesurer (`prep-ui-texte`) |
| `T-UI-5` formes par instances, icônes comme glyphes, composition à la résolution de l'écran au blanc de papier, couche gardée tranchée par banc | MUST | oui, la couche gardée en **hypothèse** (tuiles + couche vivante), tranchée par le banc | §3.10, §3.11, §3.8 | à mesurer (`prep-ui-couche`) |
| `T-UI-6` Vello en module, jamais sur le chemin du jeu ; `vello_cpu` pour les captures et la CI sans carte | SHOULD | plus tard (P8, `ui_vector`) ; **écart déclaré** pour les captures (§13.1) : le dessinateur de référence les fait en P3b, parce qu'il trace les mêmes enregistrements que la carte | §3.10 | conçu |
| `T-UI-7` accessibilité dans le modèle, arbre à la demande, portée utilisateur, minimums XAG, contrôles | MUST | oui | §3.17 | à mesurer (`prep-ui-a11y`) |
| `T-UI-8` lecteur d'écran intégré des consoles | SHOULD | plus tard (P6b) | point d'accroche : l'arbre `Semantics` | conçu sans être mesuré |
| `T-UI-9` navigation à arêtes puis spatiale, focus par joueur, IME, tactile, manette, chemins stables, actions par commandes `ui.*` | MUST | oui | §3.7, §9 ; iOS, Android : lot mobile | macOS à mesurer ; autres conçus sans être mesurés |
| `T-UI-10` localisation Fluent et ICU4X, début et fin, pseudo-langue | SHOULD | oui | §3.8, §3.6 | conçu ; essai de pseudo-langue |
| `T-UI-11` panneaux du monde à trois modes | MUST | **sa part** : le mécanisme (tuiles abîmées, courbes) ; les trois modes en P6b | §3.14 | conçu |
| `T-UI-12` conversion web | NICE | non (P8b) | table « Export web » | — |
| `T-GPU-4` un seul appareil pour la scène et l'interface | MUST | oui | l'interface vit sur l'appareil principal ; la vue 3D lue sans copie (§3.11) | à mesurer (`bench/editeur-vue-3d`) |
| `T-GPU-1` liaison unique | MUST | oui (sa part) | images nommées par indice ; aucun lot cassé par une texture (§3.10) | à mesurer |
| `T-PIL-1` registre unique | MUST | oui | commandes `ui.*` déclarées par le module `ui` (§9) | essais |
| `T-PIL-2` sans fenêtre | MUST | oui | dessinateur de référence, entrées simulées, `ui.capture` (§3.10) | essais en CI |
| `T-PIL-3` parité des surfaces | MUST | oui | parité des commandes `ui.*` ; `ui_intents_resolve_commands` ; `ui_assistive_actions_are_commands` | essais en CI |
| `T-REG-1` registre unique de réglages | MUST | oui | jetons et réglages `ui.*` déclarés une fois (§9, « Réglages ») | C-9 |
| `T-LAT-12` interface au blanc de papier ; écran de calibration | SHOULD | oui | §3.11 ; écran de calibration au lot `ui-ecrans-moteur` | conçu ; à vérifier à l'écran de la machine de mesure |
| `T-CPU-22` énergie par image | SHOULD | oui (mesure) | troisième mesure de `prep-ui-couche` | à mesurer |
| `T-ECS-2`, `T-ECS-3` relation de première classe, création en masse | MUST | employées | lien ordonné ; un écran = un lot de création | `prep-ecs-masse` (cas 10 000 éléments) |
| `T-EDI-9` un seul composant de graphe et de courbes | MUST | **sa part** : la surface libre commune (§3.15.2) ; les composants à `editeur.md` | §3.15.2 | `prep-editeur-graphe` |
| `T-EDI-6` fenêtres détachables, redessin à la demande, aucun rendu au repos | MUST | **sa part** : une racine par fenêtre, aucune image au repos | §3.2, §3.12 | `bench/editeur-au-repos` |
| `T-EDI-7` manipulateurs écrits par nous au-dessus de `t3dd_ui`, sélection par le tampon de visibilité | MUST | **sa part** : ce que ce socle leur fournit, soit le tracé par-dessus une vue (genre `Stroke` dans la couche vivante, au-dessus d'un élément `View`), le survol par `moves = over` et la vue « à l'interface » (`input_owner = ui`, §3.7), le geste (début, mises à jour, fin) ; les manipulateurs eux-mêmes et la lecture du tampon de visibilité sont à `editeur.md` | §3.7, §3.10 | conçu |
| `T-EDI-3` toute action de l'éditeur est une commande enregistrée, l'auteur inscrit | MUST | **sa part** : chaque intention d'élément devient une commande (§3.5), aucune autre voie d'écriture ; l'auteur (personne, agent) vient du contexte de commande de `commandes.md` | §3.5, §9 | `ui_intents_resolve_commands` |
| `T-EDI-19` un panneau d'extension est une donnée dessinée par l'hôte | MUST | **sa part** : un panneau est un document d'écran (§3.2), qui ne peut nommer que des genres inscrits et ne peint jamais (§3.5) ; l'extension elle-même est à P8 | §3.2, §3.5 | conçu |
| `T-EDI-1`, `T-EDI-2`, `T-EDI-4`, `T-EDI-5`, `T-EDI-8`, `T-EDI-11`, `T-EDI-15`, `T-EDI-18` (jouer dans un processus enfant ; l'éditeur absent du jeu livré ; historique et fusion des gestes ; inspecteur ; recherche ; recompilation des shaders en fond ; séquenceur sans état ; extensions) | MUST, SHOULD pour T-EDI-8 | **à `editeur.md`** ; ce socle y contribue par la vue lue sans copie (T-EDI-1), un module `ui` sans rien de l'éditeur (T-EDI-2), le geste fusionné par `commandes.md` (T-EDI-4), les formulaires tirés d'un schéma (T-EDI-5), la ligne de temps sur la surface libre (T-EDI-15) | §3.11, §3.13, §3.5, §3.15.2 | — |
| `T-RND-21`, `T-RND-29`, `T-PHY-16`, `T-EFX-23` (aperçu de matière et import, visualisations des ombres, affichage de débogage physique, outil d'auteur des effets) | MUST, SHOULD pour T-PHY-16 | **à `editeur.md`** et à leurs chantiers ; ce socle leur donne ses composants, la surface libre (graphe de valeurs des effets) et les vues | §3.15 | — |
| `T-LAT-6`, `T-CPU-5` rien de bloquant, pas de verrou | MUST | oui | §5, §3.22 | essais ; `router_reads_snapshot_while_published` |

Aucune technique MUST du chantier n'est en écart : T-UI-5 prend une hypothèse pour sa couche gardée,
que le banc tranche (§13.2), T-UI-11 n'a ici que sa part (le reste est à P6b, comme le brief le
dit), et les T-EDI, T-RND-21, T-RND-29, T-PHY-16 et T-EFX-23 du brief de P3b sont à `editeur.md` pour
ce qui n'est pas la part de ce socle (lignes ci-dessus). Une SHOULD est en écart déclaré : T-UI-6 pour
les captures (§13.1).

### État de l'art

Recherches du 2026-11-30 (registre des crates, documentation des crates, pages des projets), en plus
des sources de l'étude, consultées le 2026-11-18. Aucun nom ni détail du projet n'a été donné aux
services interrogés.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Glyphes en courbes exactes sur la carte, avec dilatation dynamique ; brevet versé au domaine public, shaders de référence MIT | E. Lengyel, « A Decade of Slug », terathon.com, 2026-03-17 ; JCGT 6(2), 2017 (étude §2.4) | texte net à toute échelle, en perspective, zoomé ; aucun accroc au premier affichage d'un glyphe | oui (DEC-191) | `prep-ui-texte` |
| Encodage compact des contours pour la carte | HarfBuzz, module `hb-gpu`, PR n° 5878, fusionnée le 2026-03-28 (étude §2.4) | idées d'encodage des bandes | lu, pas pris (C) | — |
| Éditeur de texte de Parley : composition de la méthode de saisie, déplacements visuels, lignes dures | docs.rs, `parley` 0.13.0 (`editing::PlainEditorDriver`), publié le 2026-11-12, lu le 2026-11-30 | saisie composée et droite à gauche sans écrire un moteur d'édition | oui (§3.15.3) | essais d'acceptation de `edit.rs` de l'aperçu ; `prep-ui-ecritures` |
| Mise en page sur un stockage à soi, avec le cache de Taffy | docs.rs, `taffy` 0.16.1 (publié le 2026-11-30 ; interface de bas niveau, trait de cache, `compute_cached_layout`), lu le 2026-11-30 | aucun second arbre ; recalcul partiel | oui (§3.6) | `prep-ui-mise-en-page` |
| Arbre accessible poussé, incrémental, à la demande | crates.io, `accesskit` 0.25.2 et `accesskit_winit` 0.34.2, 2026-10-25, lus le 2026-11-30 | accessibilité par défaut à coût nul sans client | oui (§3.17) | `prep-ui-a11y` |
| Image gardée en tuiles, tuiles pleines sans pixels ; et ce qu'il ne faut pas faire : invalider en comparant les primitives à l'image d'avant (invalidations fausses d'écran entier, bogues Mozilla 1642308, 1667500, 1519667) | sources de WebRender (Firefox), `tile_cache`, et bogues Mozilla, consultés le 2026-11-30 | un écran immobile n'est plus retracé ; un défilement ne retrace que ce qui entre | oui, avec des **drapeaux exacts**, jamais de comparaison de listes | `prep-ui-couche` |
| Interface en primitives instanciées calculées dans le shader, redessinée entière à chaque changement | Zed, « Leveraging Rust and the GPU to render user interfaces at 120 FPS » (2023) ; étude éditeur §2.2 (GPUI, 2026) | la forme des primitives (rectangles arrondis, ombres, glyphes) | oui pour les primitives ; **dépassé** par les tuiles et la couche vivante (rien retracé au repos, ni hors de la région abîmée) | `bench/interface-charge` |
| Ombre de rectangle arrondi en forme close (flou gaussien approché sans passe) | E. Wallace, « Fast Rounded Rectangle Shadows », madebyevan.com (2016), pratique courante | ombres de ce qui flotte sans passe de flou | oui (genre `Shadow`) | essai d'or contre le dessinateur de référence |
| Interface dans l'ECS avec Taffy, Parley et AccessKit | Bevy 0.20, 2026-10-08 (étude éditeur §2.2) ; Linebender, bilan du premier trimestre 2026 | confirme la pile | oui (la pile) ; **dépassé** : redessin à la demande et couche gardée | — |
| Présenter seulement les régions changées ; vue 3D en couche du compositeur du système | Khronos, `VK_KHR_incremental_present` (registre, révision 2, consulté le 2026-11-30) ; DXGI `Present1` à rectangles changés ; sous-couches de Core Animation, DirectComposition, sous-surfaces de Wayland | quand seule la vue 3D bouge, l'interface n'est même plus relue par la composition | **plus tard** : demande à `presentation.md` pour P8 (§13.5) | `bench/editeur-vue-3d` (P8) |
| Vello hybride : chemins préparés sur le processeur, peints sur la carte, sans calcul | Linebender, bilan du premier trimestre 2026 ; `vello_hybrid` 0.2.0 (août 2026), « qualité bêta » (étude §2.5) | panneaux vectoriels lourds de l'éditeur | plus tard (P8, `ui_vector`) | `prep-ui-vecteurs` |
| Lots limités par le nombre de textures et les masques | documentation Unity 6, « Optimizing performance » (étude §2.1) | — | **dépassé** : liaison unique, découpe dans le shader | `draws_do_not_grow_with_elements` |
| Mise en page dans une arène sans allocation | Clay, README (étude §2.2, non daté) | la voie « maison » comparée à Taffy | à trancher | `prep-ui-mise-en-page` |
| Lisibilité et contrastes minimaux | Microsoft Learn, Xbox Accessibility Guidelines 101, 102, 112, page mise à jour le 2026-11-13 (étude §2.3, §2.8) | défauts de taille et de contraste | oui (réglages `ui_access.*`) | `access_check_every_example_screen` |
| Réduire ou arrêter ce qui bouge, clignote ou défile seul | Microsoft Learn, Xbox Accessibility Guideline 117, « Visual distractions and motion settings », consultée le 2026-11-30 | `ui_access.reduce_motion` : caret fixe, animations à zéro, inertie coupée | oui | `reduce_motion_stops_all_motion` |
| Demander au système de déplacer, redimensionner une fenêtre et d'ouvrir son menu de fenêtre depuis un en-tête dessiné par le programme | documentation de `winit` 0.30.13 (docs.rs, consultée le 2026-11-30) : `drag_window`, `drag_resize_window`, `show_window_menu` ; `with_parent_window` y est marqué `unsafe` (une fenêtre fille). **Correction** (source de winit 0.30.13 lu par la troisième conformité et par `presentation.md` 14.3) : `show_window_menu` ne fait rien sous X11 (la couche y passe par une demande au gestionnaire de fenêtres) et sert sous Wayland, malgré la documentation | l'en-tête à nous garde ce que le système fait de la barre de titre (EX-16) | oui, par la couche du système (`presentation.md` 14.3 ; la réponse au test de zone de Windows n'est pas dans winit) | `window_header_drags_and_keeps_system_buttons` |
| Une fenêtre du système par menu ou liste, créée à chaque ouverture ; une règle « fenêtre ou couche » tenue par un composant ancêtre | spec éditeur §17.4, §17.5 (l'éditeur d'Unreal, lu le 2026-11-30) | — | **dépassé** : réserve de fenêtres réemployées, règle écrite par racine (§3.15.5) | `raised_open_creates_no_window_after_warmup` ; scénario « ouvrir une liste cent fois » |
| Boîtes de fichiers du système par une bibliothèque : boîte commune sous Windows et panneaux d'AppKit par `rfd` ; sous Linux, le portail du bureau en Rust pur par `ashpd` (`rfd` y chargerait la bibliothèque D-Bus du système, sous une licence hors de notre liste) | documentation et manifeste de `rfd` 0.18.0 (docs.rs, consultés le 2026-11-30) ; `presentation.md` 14.6 | aucune boîte dessinée (EDT-F23) | oui, par `presentation.md` (14.6, 14.7) | `file_dialog_never_blocks_an_image` |

### Notions tirées de Trillion3D

Règle : `docs/regles/11-trillion3d.md`. L'étude `trillion3d-interface.md` a été lue en entier ; le
source de l'éditeur web n'a pas été relu pour ce design (T3D-11 : sa mise à jour est la première étape
du chantier, par un lecteur).

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Tout vient de jetons ; aucune couleur hors de la table ; contrastes mesurés par des essais | retenu : jetons = réglages, défauts de la charte ; essais de contraste (§3.9) | `theme_contrasts_meet_minimums` ; `dev.hardcoded.check` |
| Accent calibré et dérivés recalculés quand l'utilisateur change l'accent | retenu : `derive_accent`, une règle écrite une fois | `accent_derivation_keeps_contrast` |
| Le contrôle grisé garde sa bulle et dit quoi activer (`aria-disabled`, jamais `disabled`) | retenu : `Availability::Refused` distinct d'`Inert` (§3.5) | `refused_control_keeps_its_tooltip` |
| Une seule bulle globale, délai de 1 000 ms, grâce de 100 ms, fermeture à Échap et au défilement | retenu ; valeurs en réglages (indices, T3D-9) | `tooltip_opens_after_delay_without_images_before` |
| Listes virtualisées : 20 000 fichiers aussi vite que 20 | **dépassé** : 10⁵ rangées, hauteurs variables, aucune allocation au défilement (§3.15.1) | `rows_scroll_100k_allocates_nothing` ; `bench/interface-charge` |
| « Une liste qui avait repris un survol » (défaut corrigé) | retenu : une rangée de liste n'a pas de survol, règle du composant | `list_row_has_no_hover` (au lot du composant, `editeur.md`) |
| Sections repliées démontées (un corps replié ne coûte rien) | retenu : un composé ne crée les enfants d'un corps qu'ouvert | `folded_section_has_no_children` |
| Un geste continu = un seul pas d'annulation | retenu : début, mises à jour, fin d'un geste (§3.5) | `number_drag_is_one_undo_step` (avec `commandes.md`) |
| Aucun texte en dur ; quinze langues ; pseudo-langue ; garde automatique | retenu : clés de texte (`scene.md` refuse le littéral), pseudo-langue en contrôle (§3.8) | `pseudo_locale_every_screen` ; `ui_screen_literal_text_refused` |
| Solveur de mise en page pur ; choix sous le pointeur par le solveur, jamais par le système de fenêtres | retenu : mise en page à part, grille de choix tirée des mêmes rectangles (§3.6, §3.7) | `hit_uses_layout_rects` |
| Ancre, pivot, décalage ; tailles fixes, en part, selon le contenu, remplir | retenu dans `LayoutRules` (§3.6), sous nos noms | essais de mise en page |
| Les résolutions de composition sont une référence d'édition, jamais un facteur | retenu : la racine se résout contre sa vraie taille | `root_resize_does_not_rebuild` |
| En jeu, les liaisons sont relues à chaque image | **dépassé** : abonnements (§3.4) | `feed_reads_nothing_when_unchanged` |
| Format `.ui.json` à schéma | **dépassé** : un écran est un document de scène ; la conversion se fait à l'export (DEC-060) | — |
| Aucun anneau de focus | **à décider** (question 8) : l'état « focus visible » existe ; le mainteneur choisit ce qu'il dessine | `focus_visible_only_after_keys` |
| Écarts au modèle traités comme des défauts (barres refaites à la main dans des panneaux) | retenu et **imposé** : contrôle « une seule écriture » (§3.5) | `dev.ui.single_writing` |
| Hauteur de ligne de 1,25 × la taille dans l'interface de jeu | indice (origine non établie dans l'étude) : défaut de `ui.text.line_height_permille`, à mesurer | essais de mise en page du texte |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| arbre d'éléments, écrans, composants | gardée | chemin 1 (Trillion3D) : l'arbre se convertit en éléments de page avec ARIA (T-UI-12, P8b) ; chemin 2 : notre moteur dessine lui-même (DEC-215) |
| dessin par instances, tuiles, couche vivante | réduite | chemin 1 : le navigateur dessine les éléments de page ; chemin 2 : WebGPU, tuiles gardées |
| texte en courbes exactes, atlas calé | réduite | chemin 1 : polices du navigateur, polices livrées embarquées ; chemin 2 : gardé |
| saisie composée, presse-papiers | gardée | par le navigateur (presse-papiers sous permission) |
| accessibilité | gardée | chemin 1 : ARIA ; chemin 2 : à décider en P8b |
| plusieurs fenêtres, glisser entre fenêtres | perdue | une page : l'export dit ce qu'il retire |
| ce qui s'ouvre par-dessus le contenu (hôte `layer` d'un jeu) | gardée | chemin 1 : éléments de page posés au-dessus ; chemin 2 : la couche, comme en natif. Un jeu exporté n'a pas l'hôte `system` |
| dépôt de fichiers depuis le système | gardée | glisser-déposer du navigateur |
| HDR, blanc de papier | réduite | selon le navigateur ; repli SDR dit |

## 9. Surface de commande
[09-01-p1-9-surface-de-commande.md](interface-de-jeu/09-01-p1-9-surface-de-commande.md)
### Réglages
[09-01-p1-9-surface-de-commande.md](interface-de-jeu/09-01-p1-9-surface-de-commande.md)
### Dans l'éditeur
[09-01-p1-9-surface-de-commande.md](interface-de-jeu/09-01-p1-9-surface-de-commande.md)
## 10. Stack et dépendances

Le brief et `04-stack-imposee.md` donnent la pile (DEC-192) : Taffy, Parley et sa famille,
AccessKit ; egui et egui_dock sont sortis de la stack (DEC-040) ; Slint et Blitz sont écartés
(T-NON-25). Les choix suivent les trois critères de DEC-102.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| mise en page flexbox, grille, bloc, sur notre stockage, avec cache partiel (P3b) ; ancres libres (P3b) ; direction début et fin (P3b) | **Taffy 0.16.1** : offert (interface de bas niveau, trait de cache) ; ancrage libre : par la position absolue de Taffy ; direction : à porter par notre conversion (retourner début et fin selon la racine) | mise en page maison à arène (à la manière de Clay) : tout à écrire | A : la conversion de direction et les murs (quelques centaines de lignes à nous) ; B : flexbox et grille complets (des milliers de lignes). Le banc `prep-ui-mise-en-page` compare ; l'adaptateur rend le changement local (réversible) |
| mise en forme de toutes les écritures, bidirectionnel, repli de polices, édition avec saisie composée (P3b) ; propriétés de texte accessibles (P3b) ; polices variables, emoji en couleur (P3b) | **Parley 0.13.0** (Fontique, HarfRust, Skrifa, ICU4X) : offert ; déjà employé par l'aperçu (DEC-262) | cosmic-text 0.19 : offert, sans éditeur à saisie composée équivalent `[à vérifier]` | A : la coloration en plages et la virtualisation des grands textes (§3.15.3), à nous dans les deux cas |
| arbre accessible poussé, adaptateurs Windows, macOS, Linux, Android, iOS (P3b) ; lecteur intégré des consoles (P6b) | **AccessKit 0.25.2**, `accesskit_winit` 0.34.2 : offert ; consoles : `accesskit_consumer` prévu pour cela (étude §2.8) | nos propres adaptateurs par plateforme : tout à écrire, avec des frontières `unsafe` | B coûte cinq adaptateurs et leurs dossiers DEC-083 : rejeté |
| presse-papiers texte de bureau (P3b) ; images et formats du moteur (question 16) ; mobiles (P3b, lot mobile) | **arboard 3.7.0** : bureau offert ; mobiles absents | appels natifs à nous dans les crates-frontière de `presentation.md` | les mobiles passent par le lot `ui-plateforme-saisie-mobile` dans tous les cas |
| messages, pluriels, genres (P3b, P4) | **fluent-bundle** 0.16 `[à vérifier : dernière version]` et ICU4X pour les pluriels | un format de messages à nous | B : réécrire pluriels et sélecteurs ; MessageFormat 2 remplacera A derrière nos types |
| glyphes en courbes exactes (P3b) | **nos shaders**, d'après l'algorithme publié (DEC-191) | `wgpu-font-renderer` 0.1.0 (« instable », lié à wgpu : étude §2.4) | A : à écrire, c'est la décision |
| dessin vectoriel général (P8) | `vello_hybrid`, `vello_cpu` (module `ui_vector`) | — | plus tard ; au départ de son lot de P8, chacune redemandée au mainteneur avant son téléchargement, avec son nom, sa source et sa taille (DEC-276 (4)) |
| tout ce que la couche du système réalise (menu de l'application et du clic droit, alertes, boîtes de fichiers, notifications, réserve de fenêtres, en-tête, glisser du système), **dépendances de `presentation.md`, pas de ce design** | **la liste unique est celle de `presentation.md` 14.11** (accord, 14.16 (9)) : `muda`, `rfd` (Windows et macOS seulement), `ashpd` et `zbus` (Linux), `drag`, `objc2-user-notifications`, `windows-registry`, `x11rb`, `winsafe`, et `arboard` et `accesskit_unix`, que ce design demandait et que cette liste porte désormais | — | les choix, les licences, les fils et les dossiers DEC-083 sont à `presentation.md` (14.10, 14.11, 14.7) ; les affirmations des passes d'avant sur `rfd` sous Linux (`libdbus-1` « rangée » par analogie avec `libudev`) et sur son fil sous Windows sont **retirées** |

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). **Rien n'est
téléchargé par ce design** ; la colonne « Verdict » dit ce que le mainteneur doit accorder.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `taffy` | 0.16.1 (2026-11-30) | `default-features = false` ; `std`, `flexbox`, `grid`, `block_layout`, `content_size` ; **jamais** `parse` ni `parse_faster` (elles tirent `cssparser`, MPL-2.0, refusée) ; **pas** `taffy_tree` (pas d'arbre tenu par Taffy, donc ni `slotmap` ni `rustc-hash`) | MIT | `smallvec` (MIT OR Apache-2.0, déjà dans `Cargo.lock` en 1.16.5) par `grid` ; aucune autre dépendance normale avec ces options (docs.rs, page des options, lue le 2026-11-30) | admise ; **pas dans `Cargo.lock` : téléchargement à accorder** |
| `parley` | 0.13.0 (2026-11-12) | celles de l'aperçu (système de polices par Fontique) | Apache-2.0 OR MIT | `fontique` 0.13.0, `harfrust` 0.15.0, `skrifa` 0.49.0, `read-fonts` 0.46.0, `font-types` 0.12.7, `icu_*` 2.3 et 2.4 (Unicode-3.0), `linebender_resource_handle`, `hashbrown`, `smallvec`, `unicode-segmentation` : relevés dans le verrou de l'aperçu et comparés à la liste de `deny.toml` sous DEC-262 | admise ; **déjà sur la machine** (accord DEC-262, donné pour l'aperçu seulement) : son entrée dans les crates du moteur se valide avec ce design |
| `accesskit` | 0.25.2 (2026-10-25) | par défaut | MIT OR Apache-2.0 | chaîne non résolue ici `[à vérifier par cargo deny au départ du lot]` | **téléchargement à accorder** |
| `accesskit_winit` | 0.34.2 (2026-10-25) | `rwh_06` ; adaptateurs : `accesskit_windows` 0.35.2, `accesskit_macos` 0.27.2, `accesskit_unix` 0.24.1, `accesskit_android` 0.9.1, `accesskit_ios` 0.2.2 ; demande `winit` ^0.30.5, compatible avec 0.30.13 de `presentation.md` | Apache-2.0 | `windows` (MIT OR Apache-2.0, déjà demandé par `presentation.md`), `objc2*` (MIT), `zbus` et sa pile asynchrone sous Linux `[à vérifier : toute la chaîne]` | **téléchargement à accorder** ; la chaîne de Linux à contrôler avant |
| `arboard` | 3.7.0 (2026-10-15) | `default-features = false` (sans `image-data`, qui tire `image`) ; `wayland-data-control` sous Linux `[à vérifier : licence de wl-clipboard-rs]` | MIT OR Apache-2.0 | `clipboard-win` (BSL-1.0, admise), `objc2*` (MIT), `x11rb` `[à vérifier]` | **téléchargement à accorder** |
| `fluent-bundle` (avec `fluent-syntax`, `unic-langid`, `intl-memoizer`) | 0.16 `[à vérifier]` | par défaut | Apache-2.0 OR MIT | `self_cell` (Apache-2.0 OR GPL-2.0 : la branche permissive passe, étude §2.3) `[à vérifier : reste de la chaîne]` | **téléchargement à accorder**, dès P3b : les quinze langues de l'éditeur sont dues en P3b (DEC-260) et le lot `ui-texte` en dépend |
| `icu_plurals` | 2.x, la même série que les `icu_*` de Parley | données compilées | Unicode-3.0 (liste blanche) | celles d'ICU4X, déjà là | téléchargement de ce seul paquet à accorder |

**Une seule liste pour les deux designs** (accord, `presentation.md` 14.11 et 14.16 (9)) : `arboard`
et `accesskit_unix` (que tire `accesskit_winit` sous Linux) sont portées par la liste de
`presentation.md` 14.11, avec **une seule version de `zbus`** pour tout le dépôt ; leurs lignes
ci-dessus restent seulement pour dire leurs options et ce que ce design en attend. **Les cinq autres**
(`taffy`, `accesskit`, `accesskit_winit`, `fluent-bundle` et ce qu'elle tire, `icu_plurals`) ne sont pas
encore dans la liste de 14.11 : ce design demande qu'elles y entrent (§13.5, demande 28), pour que la
question unique des téléchargements (question 17 de `presentation.md`, où la question 2 de ce design se
fond) les nomme toutes, chacune avec ce qu'elle tire. DEC-275 n'en retire et n'en ajoute aucune à ce
design. Le défaut retenu pour la question 16 (les formats du moteur au presse-papiers du système) peut
demander plus qu'`arboard` 3.7.0 (formats propres à une application `[à vérifier]`, `presentation.md`
14.6) : le lot le dira et la bibliothèque entrera alors dans la même liste, par la même question.

**Les fils créés par des bibliothèques** (règle : « pas de thread créé hors de l'ordonnanceur, sauf
threads dédiés listés dans un design validé ») :

| Fil | Bibliothèque | Plateforme | Quand il naît et meurt | Sur le chemin de l'image ? |
|-----|--------------|------------|------------------------|:---:|
| propriétaire du presse-papiers | `arboard` `[à vérifier dans la version retenue]` | Linux (X11) | à l'allumage du presse-papiers, jusqu'à l'arrêt | non |
| exécuteur du bus d'accessibilité | `accesskit_unix` `[à vérifier]` ; s'il emploie `zbus`, il partage le choix de `presentation.md` (le fil de `zbus`, son §13.1) | Linux | au premier client d'assistance | non |

Ce design les **liste** ; ce sont des écarts au §13.1. Les boîtes de fichiers n'ont plus de fil d'une
bibliothèque : sous Windows elles passent par le fil `t3dd-os-dialog` de `presentation.md`, créé par
l'ordonnanceur (14.7), et sous Linux par `ashpd` ; la ligne de `rfd` des passes d'avant est retirée.
L'autre voie, écrire nous-mêmes le client du bus d'accessibilité sur notre ordonnanceur, est notée
comme suite possible.

### Frontières non Rust

**Aucune crate-frontière nouvelle** n'est demandée par ce design. Les appels natifs qu'il fait passer
viennent de lots que `presentation.md` lui a remis (§13.6 de `presentation.md`) : saisie de texte et
presse-papiers sous iOS et Android, stylet, faits d'accessibilité sous Android ; ils s'écrivent **dans
les crates-frontière déjà prévues par `presentation.md`** (`t3dd_apple_bridge`, `t3dd_android_bridge`,
`t3dd_win32_bridge`), avec, **dans le lot**, le dossier de DEC-083 de chaque fonction (la recherche sur
le web d'une voie sans `unsafe`, ses sources datées, pourquoi rien ne convient, l'appel enveloppé), comme
l'annexe du §10 de `presentation.md` le prévoit. Pistes déjà connues, à vérifier par ces lots :
l'état de saisie de texte de GameActivity par `android-activity` (interface sûre) pour Android ; les
liaisons `objc2-ui-kit` pour le protocole de saisie de texte d'UIKit et `UIPasteboard`. Les faits
d'accessibilité de Linux passent par le portail du bureau sur D-Bus, en Rust sûr (`zbus`), sans
frontière.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| aucune | — | — | — | — |

**Bibliothèques tierces avec du `unsafe`**, et ce qui les rend dignes de confiance : Parley, Fontique,
Skrifa, HarfRust (Linebender et Google Fonts ; Fontique appelle CoreText et DirectWrite ; employés par
Bevy, Masonry, Blitz ; l'aperçu les fait tourner) ; AccessKit et ses adaptateurs (appels aux API
d'accessibilité de chaque système ; employés par egui, Bevy et Godot 4.5) ; `arboard` (appels aux
presse-papiers des systèmes ; très employé) ; Taffy (aucun `unsafe` dans le chemin employé, d'après sa
documentation `[à vérifier par lecture du source au lot]`).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Mode immédiat (egui ou un équivalent à nous) comme système principal | simple à écrire ; repeint seulement sur entrée | il refait tout par construction à chaque image qui change ; il ne peut garantir « coût d'un changement = ce qui change » ; DEC-030, DEC-040 ; il reste en module de débogage (§3.13) |
| Un moteur de page web embarqué (Blitz, Servo, une vue du système) | mise en page et texte complets | licences MPL de la chaîne (DEC-061, T-NON-25) ; un moteur de page entier en mémoire ; HTML dans le moteur natif refusé |
| Slint | retenu, liaisons réactives | GPL ou licence maison (DEC-061) ; un langage à part, contraire à « tout en Rust » |
| Un arbre retenu à part, hors de l'ECS (à la manière de Masonry) | une structure dédiée, sans le coût d'un monde | il faudrait réécrire ce que l'ECS donne déjà : suivi des changements par colonne, création en masse, réflexion, commandes, poignées ; deux mondes à tenir d'accord |
| Des liaisons réactives par signaux (graphe de dépendances) | expressif | un graphe de plus à garder cohérent entre fils ; l'ECS suit déjà les changements par ligne ; `prep-ui-reactivite` les compare, l'hypothèse est l'abonnement |
| Redessiner toutes les instances à chaque image qui change (sans tuiles) | simple ; coût de carte proportionnel aux pixels des éléments | une interface d'éditeur couvre la moitié de l'écran : la vue 3D animée la ferait retracer à chaque image ; gardé comme repli `live` |
| Une seule texture de toute l'interface, rafraîchie entière quand elle change | simple | un clic retrace tout l'écran ; un défilement aussi ; les tuiles ne retracent que l'abîmé |
| Invalider l'image en comparant la liste de dessin à celle de l'image d'avant (à la manière de WebRender) | aucun drapeau à tenir | les comparaisons donnent des invalidations fausses d'écran entier (bogues de WebRender cités au §8) ; nos aspects sont exacts |
| Sommets générés sur le processeur (quatre à seize par rectangle) | partout disponible | contraire à Q-5 et à « rien recalculé » ; les instances sont calculées dans le shader |
| Découpe par pochoir ou par ciseau | classique | casse les lots, ajoute une passe (CL-13) ; la découpe arrondie se calcule dans le shader |
| Un atlas d'images de l'interface, empaqueté à l'exécution | réduit les liaisons sur les vieilles API | la liaison unique (T-GPU-1) nomme chaque image par un indice ; l'empaquetage est un travail et un vidage de plus |
| MSDF comme chemin de texte par défaut | une texture à toutes les échelles | moins net aux petites tailles, contours qui se croisent mal rendus (étude §2.4) ; DEC-191 |
| Un cache de glyphes vidé d'un coup quand il est plein (le choix de l'aperçu) | simple | c'est `GUI-F9` : accroc et retracé global ; pages rendues une à une |
| Écrire nos propres adaptateurs d'accessibilité | aucune dépendance | cinq frontières `unsafe` de plus pour ce qu'AccessKit fait déjà (DEC-083) |
| **La porte au producteur** (la voie « tout de suite » du choix du 2026-11-30) : chaque producteur décide seul, à l'écriture, à qui va l'enregistrement, sur des prises publiées par l'étape | une touche de l'application n'attend jamais l'interface ; aucun lot de plus | **écartée par le mainteneur** (DEC-279, « comme Unreal ») : quand la main change sans que la porte le prévoie (une commande, une minuterie, une fermeture refusée), une entrée écrite avant qu'elle le voie était perdue ou donnée à l'application ; le producteur ne peut pas connaître ce que décidera un composant ; sa mécanique (prises et transitions publiées, mot partagé entre fils, traces) est retirée |
| Router dans l'étape d'interface, et faire attendre l'application derrière elle | aucun lot de plus | l'étape tourne après la simulation (`frame.md` §3.17 point 2) : une entrée de l'application attendrait souvent une image entière ; le passage court avant chaque pas la lui donne au pas qui suit |
| Router dans la frontière du pas même (un seul lecteur, déjà là) | aucun lot de plus | un hôte sans piste des entrées en marche (l'éditeur au repos, une piste en pause ou endormie) n'aurait plus d'entrées pour son interface ; la frontière tourne sur la piste pendant que l'étape de l'image précédente tourne encore : la main aurait deux écrivains ; le lot de routage, lancé avant le pas **et** avant l'image, garde un seul écrivain par possession |
| Un second lecteur des anneaux pour l'interface | entrée fraîche à l'image | un anneau à un écrivain n'a qu'un lecteur (`presentation.md` §11) |
| Rendre à l'application, après coup, une touche que l'interface ne prend pas (l'étape la réécrit dans l'anneau routé) | une touche qu'une portée déclare sans l'employer irait quand même à l'application | l'étape deviendrait un second écrivain de l'anneau routé ; la touche rendue arriverait après celles que le passage a routées depuis : l'ordre ne tiendrait plus ; la règle « ce qu'une portée déclare prendre, elle le prend », avec le compte `ui.input_unclaimed`, garde tout |
| Faire attendre aussi le mouvement capturé au passage | le mouvement sous capture suivrait l'ordre même après un raccourci de l'interface qui retire la capture | la caméra perdrait la relecture d'avant l'envoi : C-7 tomberait ; le producteur des touches qui baisse lui-même le mot après un accord publié (§3.7, (i)) tient le même ordre sans ce prix |
| Baisser le mot de capture au passage qui route le raccourci (le brouillon) | aucun producteur n'écrit le mot | le mouvement arrivé entre le raccourci et ce passage, jusqu'à un pas, tournait encore la caméra : moins bien qu'Unreal, qui libère la capture avant l'évènement suivant ; remplacé par (i) |
| Le passage en premier nœud du graphe du pas et de celui de l'image, l'état du routeur passant de l'un à l'autre par possession (la variante de la demande 30 du brouillon) | aucun lot de plus, aucun réveil du conducteur entre le passage et le pas | **pire** : le pas et l'image tournent en même temps, et l'état du routeur ne peut être qu'à l'un d'eux ; l'image attendrait la fin d'un lot de pas entier (plusieurs pas en rattrapage), ou l'inverse, au lieu d'un passage court (non mesuré) |
| Laisser un passage de pas router pendant l'étape, sur la main de l'image d'avant (le brouillon) | aucune attente de plus pour l'application | une lettre arrivée pendant que l'étape ouvre un dialogue allait à l'ancienne main, ou était jetée quand l'étape fermait son champ après avoir lu sa boîte : le cas même de DEC-279 ; la borne de l'image le ferme (§3.7) |
| Arrêter le passage quand l'anneau routé est plein (le brouillon) | rien ne se verse dans les sommes | une partie en pause figeait l'éditeur et faisait perdre ses clics par débordement des anneaux des producteurs ; le passage verse et continue (B2) |
| Router au fil de l'arrivée, dans un lot lancé par le producteur, sans que le pas ni l'image n'attendent | le pas et l'image n'attendraient jamais | un lot et un réveil par arrivée (une souris à 1 000 Hz : mille lots par seconde) ; une entrée arrivée pendant le lot manquerait la frontière qui suit ; les entrées qui ne comptent pas et la zone calme donnent l'essentiel du gain (aucun lot pendant une partie à la souris capturée, aucun au repos dans une zone calme) sans ce coût |
| Laisser le producteur des mouvements sommer lui-même, sous un mot de survol, le mouvement d'un curseur libre au-dessus d'une vue | la caméra au curseur libre comme la capturée | le mouvement relatif et la position viennent de deux fils sous Windows et de deux chemins sous macOS : un mouvement passé sur le HUD serait donné à l'application ; la relecture prouvée par les relevés (§3.7) garde la caméra sans ce reste |
| Une situation `ui_capture` de la carte d'entrées, posée tant que l'interface tient le pointeur ou le clavier | aucune somme de plus dans le tableau | les situations ne disent que « doit être vrai » (`presentation.md` §3.10) : il faudrait une ligne de plus par élément de chaque carte de jeu pour taire ce qu'on veut taire ; une situation s'applique à la frontière suivante, trop tard pour la lecture du début de l'image ; les sommes du jeu, écrites par le producteur, sont exactes dès l'enregistrement |
| Des sommes par route lues par soustraction (somme d'origine moins somme de l'interface) | un seul mot de plus | deux mots lus à deux instants ne se soustraient pas sans une relecture sous numéro ; les sommes du jeu se lisent comme les sommes d'origine, d'un seul mot |
| Des contrôles natifs du système (boutons, champs du système) | accessibilité et saisie gratuites | aucun style commun, rien de pilotable, coût d'une vue native par contrôle, aucune console ; DEC-081 veut le style de l'éditeur web |
| Vello comme moteur de dessin de toute l'interface | un seul moteur de chemins | bêta, compute exigé par la variante principale ; jamais sur le chemin du jeu (DEC-192) |
| Un composant qui dessine pour un panneau, faute du composant voulu | rapide sur le moment | c'est le doublon que DEC-265 interdit ; le composant se demande |
| Un sélecteur de fichiers et de dossiers dessiné par nous (le sélecteur en colonnes de l'éditeur web), pour ouvrir, enregistrer, importer et exporter | une seule apparence au style de la charte, sur tous les systèmes, sans pont | ce que le système offre ne se redessine pas (consigne du mainteneur, même veine que DEC-272) ; la boîte du système connaît les favoris, les disques, les services de fichiers en ligne, l'accessibilité et le bac à sable de chaque système, qu'un sélecteur dessiné referait mal ; le sélecteur en colonnes de l'éditeur web répond à une limite du navigateur (T3D-3), pas à un besoin du natif ; le choix **dans le projet** reste dessiné (§3.15.7) |
| Dans l'éditeur, une pile de surcouches dessinées dans chaque fenêtre, avec un voile derrière les dialogues (le choix de la passe précédente) | un seul chemin pour l'éditeur et les jeux ; aucun pont par système | **refusée par le mainteneur** (DEC-275 : « pop up = window », « c'est de l'app pas du web ») ; une liste ne sort pas de sa fenêtre, une boîte « dialogue » n'est pas une fenêtre qu'on déplace, le menu du clic droit et les avis ne sont pas ceux du système. Elle reste l'hôte des jeux (§3.15.5) |
| Une fenêtre du système créée à chaque ouverture de menu ou de liste, détruite à la fermeture (ce que fait Unreal, `EDT-F21`) | simple ; aucune mémoire tenue au repos | le temps de création d'une fenêtre et de sa chaîne d'images à chaque clic, et des risques de pilote sur des surfaces créées et détruites sans cesse ; la réserve (§3.15.5) ouvre sans créer, et rend la mémoire de carte après `ui.raised.pool_keep_ms` |
| Décider « fenêtre ou couche » d'après le composant ancêtre de ce qui s'ouvre (ce que fait Unreal, `EDT-F32`) | chaque endroit décide pour lui | implicite, non réglable, pris en défaut par un écran de jeu montré dans l'éditeur (CL-24) ; la règle par racine est écrite, réglable et lisible |
| Une boucle imbriquée pour les boîtes modales (le moteur attend la réponse) | le code qui ouvre la boîte lit la réponse tout de suite | elle arrête la simulation et le rendu des autres fenêtres (`EDT-F24`) ; ici la réponse est un enregistrement, et la modalité vient du système |
| Garder notre propre pile d'avis dans l'éditeur, à côté des notifications du système | même apparence que l'éditeur web | DEC-275 (« notification = notif system ») ; il n'en reste que la ligne d'état, qui est du contenu |
| Notre glisser simulé entre nos fenêtres (ce que fait Unreal, `EDT-F31`) | aucun pont par système | aucune position globale sous Wayland, pas de glisser vers le bureau ni vers un autre programme, ni curseur ni image du système ; c'est garder à nous ce que le système offre : seulement si le mainteneur le veut (question 11) |
| Laisser une entrée simulée ou une commande approuver une perte de travail si la session appelante a le droit `approve` | une seule règle de droits, celle de `commandes.md` | l'interface interne a `approve` : un agent qui « clique » obtiendrait l'accord à la place d'une personne (DEC-270, DEC-274) ; l'origine de l'entrée tranche (§3.7) |
| Afficher les fenêtres de la ligne 2 en leur donnant l'activation (la fenêtre clé) | le clavier arrive directement à la liste | la fenêtre propriétaire perd son état actif à chaque liste ouverte (son en-tête change, ses menus aussi) ; le clavier passe par la portée du propriétaire (§3.15.5). Sous macOS, la fenêtre sans bordure de winit devient tout de même clé au clic : la règle de la chaîne le rend sans effet |
| Une barre de menus dessinée dans l'en-tête de la fenêtre, identique sur les trois systèmes | une seule apparence, au style de la charte ; aucun pont par système | **refusée par le mainteneur** (« le menu doit être natif ») ; un menu natif sert aussi l'accessibilité et les habitudes du système |
| Garder la barre de titre du système sous Windows et Linux (le choix de la passe précédente) | le système fait tout, rien à servir | **contraire à DEC-275** (« on gere nous meme le header, je veux pas la barre de header native ») ; l'en-tête est à nous, et le système fait de ses zones ce qu'il sait faire (§3.15.6) |
| Relancer le passage tant que « reste à router » est posé (T1 de la troisième lecture) | aucune relance ne peut se perdre | le conducteur tournerait en rond quand le passage attend une réponse que l'étape n'a pas encore publiée ; le réveil retenu jusqu'à la fin du lot en vol suffit, au plus un lot par publication (§3.7) |
| Une règle à part pour « deux images en vol » (la borne suivante après la main précédente) | la seule faille visée | l'état de l'étape tenu comme une seule entrée possédée couvre ce cas, le lot d'étape sans image et tout lancement futur, par une seule règle (§3.7, T2) |
| Une liste bornée d'accords qui suspendent la capture, suspendue du côté sûr quand elle déborde (la passe précédente) | petite (64 accords) | la caméra pouvait s'arrêter pour rien, moins bien qu'Unreal et évitable ; un bit par accord possible (2 Kio par racine) ne déborde jamais, sans réglage ni compte (§3.7 (i), t6) |
| Retirer une racine dès `ui.root.close`, au point de service (la passe précédente) | l'effet de la commande tout de suite | une lettre déjà routée vers un champ de la racine était comptée « non prise », là où Unreal la livre ; la racine marquée n'est fermée qu'après la lecture de la boîte (§3.7, t5) |
| Laisser la personne marquer `hand_neutral` n'importe quel raccourci (la passe précédente) | la liberté de rendre neutre un raccourci de son choix | une marque posée à tort envoyait la lettre suivante au mauvais endroit ; seule une commande de la liste des neutres, que remplit le code d'un module, l'accepte (§3.7, « Les raccourcis », T3) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 interface immobile | un écran de 2 000 éléments affiché, aucune entrée, 60 s : passages de l'étape, images présentées, temps processeur du processus, temps de carte | `bench/interface-au-repos` | 0 passage, 0 image ; processeur sous le bruit d'un processus endormi (seuil proposé, à valider avec `frame.md`) |
| C-5 éditeur immobile | idem sur `examples/p3b-editeur`, scène ouverte | `bench/editeur-au-repos` (partagé avec `editeur.md`) | idem |
| coût d'un changement local | un texte change parmi N = 10³, 10⁴, 10⁵ éléments ; 1 % et 10 % changent ; survol qui balaie une liste ; défilement d'une liste de 10⁵ rangées ; changement de thème ; passage à des écritures chinoise, japonaise, arabe à cinq tailles | `bench/interface-charge` | pente en N sous le bruit ; une interaction courante ≤ 0,5 ms de processeur et ≤ 0,5 ms de carte à 3 400 × 2 080 (proposés) ; pire image du scénario « langue » sans saut au-delà de C-6 |
| coût de l'éditeur sur la vue 3D (DEC-039) | la même scène animée, seule puis dans l'éditeur | `bench/editeur-vue-3d` (avec `editeur.md`) | écart dans le bruit ; `ui.stats.stage_runs` = 0 pendant que seule la vue bouge |
| C-10 contribution, contre Unreal | les mêmes écrans dans Unreal 5.8 (interface de jeu, réglée au mieux : invalidation globale allumée, fiche du banc) et chez nous : un menu de 300 contrôles, une liste de 10⁴ rangées, un HUD de 50 éléments sur une scène animée ; au repos et avec un changement par seconde | `bench/cmp-interface` (à écrire par un agent de mesures ; Unreal lancé seulement pour lui, DEC-068) | strictement moins de temps processeur et de carte d'interface par image ; zéro au repos de notre côté |
| C-11 contribution | netteté du texte contre un rendu de référence ; capture HDR au blanc de papier | `prep-ui-texte` (nos chemins et les bibliothèques, contre un rendu de référence, sans Unreal) ; `bench/cmp-interface` (le même texte, aux mêmes tailles, capturé dans Unreal réglé au mieux et chez nous) ; capture de `examples/p3b-editeur` en HDR | erreur moyenne de nos chemins, contre le rendu de référence, sous celle du texte d'Unreal capturé par `bench/cmp-interface` (proposé) |
| C-7 pour l'interface | un clic sur un bouton jusqu'à l'image où il apparaît enfoncé, marqueurs du moteur ; un clic sur une liste déroulante jusqu'à l'image où sa fenêtre montre la liste | `bench/latence` (scénarios de plus) | le seuil de C-7 (DEC-251) ; la liste à l'image qui suit le clic, sans création de fenêtre après l'échauffement |
| **le prix de la voie choisie** (DEC-279 ; l'exception à EX-11, §3.7) | une touche et un bouton de manette lus par l'application, de l'heure de l'appui au pas qui le consomme et à l'image qui en montre l'effet, **avec et sans le module `ui` installé**, avec et sans un champ ouvert dans l'interface ; à 60, 120 et 240 Hz | `bench/latence` (scénario « touche de l'application ») | l'écart avec et sans interface, médiane et p99, publié par cadence : c'est le retard qui reste face à la voie écartée (le passage et son saut de lot) ; seuil proposé : la moitié des touches sous un dixième d'image de plus, 99 sur 100 sous un quart d'image de plus ; au-delà, le lancement du lot de routage est revu (`frame.md`, demande 30) |
| l'attente derrière une entrée de l'interface (§3.7) | un clic sur un bouton de l'interface (activé au relâché) suivi, dans la même image, d'une touche de l'application, l'entrée placée avant puis juste après la borne d'une image ; une validation refusée suivie d'une lettre ; un raccourci qui ouvre la palette suivi de lettres | `bench/latence` (scénario « touche après un clic d'interface ») | l'attente de la touche (médiane, p99, par cadence), jugée contre la formule du §3.7 (au pire T + s + w) ; s publié ; la lettre toujours à sa cible (zéro entrée mal dirigée, vérifié aussi par les essais du §3.7) ; `route.held`, `route.bound_waits` publiés |
| C-7 avec l'interface installée | le protocole de `presentation.md` §12, joué deux fois quand l'exemple installe le module `ui` : la scène tenant la capture du pointeur (une caméra à la souris), puis au curseur libre, le pointeur sur une partie libre de la vue, l'interface immobile (demande 32 à `presentation.md`) ; plus, publiés à côté sans seuil, le curseur libre avec une touche tenue (la relecture désarmée), le curseur libre avec une interface qui bouge à chaque image, et la caméra capturée derrière un raccourci qui peut retirer la capture et finalement la garde | `bench/latence` (scénarios « caméra capturée », « caméra au curseur libre », « caméra suspendue ») | le seuil de C-7, sur les deux premiers ; `route.free_rereads` et `route.free_rereads_disarmed` publiés |
| le routage au repos (D16) | l'éditeur ouvert, la souris qui bouge 60 s sur une liste sans survol, puis sur une barre d'outils | `bench/editeur-au-repos` (scénario « souris qui bouge ») | zéro lot de routage et zéro image sur la liste ; sur la barre, au plus un lot par élément traversé ; réveils du conducteur publiés |
| C-2 | allocateur qui compte, sur une étape de survol, frappe, défilement de 10⁵ rangées, menu ouvert | `ui_stage_allocates_nothing` | 0 |
| C-3 | compteur de pipelines après chargement pendant `bench/interface-charge` | compteur de `gpu.md` | 0 création |
| C-6 | régularité pendant `bench/interface-charge` | idem | seuil de C-6 |
| C-8 | parité des commandes `ui.*` ; chaque intention d'élément, chaque action d'assistance, chaque bouton de l'éditeur | `parity_ui_bindings`, `ui_intents_resolve_commands`, `ui_assistive_actions_are_commands`, `editor_buttons_are_commands` | 100 % |
| C-9 | chaque réglage du §9 déclaré, borné, décrit, lisible et écrivable par les trois surfaces | test de C-9 de `reglages.md` | 100 % |
| module éteint | `ui` pris sans écran ouvert : aucun nœud lancé, aucune mémoire de carte ; non pris : poids du jeu livré avec et sans | `ui_module_idle_costs_nothing` ; `bench/build-application` | 0 nœud ; écart de poids publié |

**Essais unitaires et d'intégration**, par lot (§14) : contrat et registre (`ui.control_role_taken`,
`painter_only_for_registered_leaves`, `dev.ui.single_writing`), écrans (`screen_open_is_one_batch`,
`screen_open_does_no_name_lookup`, `screen_hot_reload_keeps_focus_and_scroll`), aspects et repos
(`ui_at_rest_runs_nothing`, `hover_dirties_paint_only`, `layout_stops_at_wall`), alimentations
(`feed_reads_nothing_when_unchanged`), texte (`text_shaped_once_per_content`,
`missing_glyph_drawn_as_curves_then_atlas`, `atlas_full_evicts_one_page`, `pseudo_locale_every_screen`),
entrées (`router_routes_by_published_hits`, `pointer_over_dead_zone_requests_nothing`,
`relayout_under_still_pointer_updates_hover_once`, `spatial_navigation_is_deterministic`,
`two_players_have_two_focuses`, `shortcut_conflict_refused_at_load`, `paste_arrives_next_image`,
`ime_preedit_then_commit`), dessin (`draws_do_not_grow_with_elements`,
`gpu_matches_reference_within_tolerance`, `only_damaged_tiles_retraced`, `view_only_change_runs_no_ui_stage`),
grands (`rows_scroll_100k_allocates_nothing`, `variable_heights_find_row_in_log_n`,
`surface_pan_writes_one_constant`, `text_document_edit_relayouts_one_paragraph`,
`drag_between_windows`, `drop_on_vanished_target_refused`, `overlay_flips_when_no_room`,
`escape_closes_topmost_overlay`, `refused_control_keeps_its_tooltip`, `insert_in_middle_is_log_n`),
ce qui s'ouvre (`raised_host_follows_root_rule`, `editor_root_never_falls_back_to_layer`,
`same_component_two_hosts`, `raised_open_creates_no_window_after_warmup`,
`hidden_pool_window_presents_nothing`, `system_context_menu_from_menu_model`,
`list_opens_in_borderless_window_beyond_owner`, `notice_goes_to_system`,
`alert_answer_is_a_person_record`, `no_scrim_in_editor`, `raised_closes_on_app_deactivation`,
`modal_keeps_engine_and_other_windows_running`, `window_header_drags_and_keeps_system_buttons`),
l'origine et l'accord (`simulated_input_cannot_approve`, `ui_played_command_keeps_session_grants`,
`file_dialog_reply_keeps_caller_author`, `real_press_approves_only_once`,
`notice_action_keeps_poster_session`, `command_written_answer_is_session`,
`enter_never_approves_loses_work`, `approve_button_arms_after_delay`, `person_only_dialog_opens_on_cancel`,
`replay_runs_under_the_replaying_session`), ce qui s'ouvre sur l'hôte `system` (`click_in_list_keeps_it_open`,
`combo_text_stays_in_field`, `raised_root_lives_with_its_pool_window`, `header_map_published_only_on_change`,
`game_system_host_refused_without_system_ui`), une seule écriture
(`leaf_crate_line_without_amendment_refused`, `editor_panel_refuses_game_kind`,
`primitive_kinds_take_no_shortcut`), le routage (`release_follows_its_press`,
`grid_regrowth_seen_by_readers`, `held_entries_wait_for_the_stage_never_misrouted`, et tous ceux de la
table « Chaque cas, rejoué » du §3.7 et du §3.22), accessibilité
(`a11y_tree_built_only_on_client`, `ui_assistive_actions_are_commands`,
`access_check_every_example_screen`, `focus_visible_only_after_keys`), réglages
(`theme_contrasts_meet_minimums`, `accent_derivation_keeps_contrast`, `theme_change_rewrites_palette_only`).

**Exemple exécutable** : `examples/p3b-interface` (lot `ui-exemple`) : une racine de jeu (menu, HUD qui
lit un compteur, une liste et une alerte dans sa couche) et une racine d'outil (une liste de 10⁵
rangées, un champ en plusieurs lignes, une surface libre de 10⁴ objets, un menu du clic droit du
système, une liste déroulante dont la fenêtre dépasse de la fenêtre principale, une notification du
système, un dialogue dans une fenêtre à notre en-tête, un glisser-déposer), avec et sans fenêtre,
entièrement pilotable par `ui.*` ; `examples/p3b-editeur` (de `editeur.md`) s'appuie dessus.

## 13. Écarts, risques, questions ouvertes
[13-01-13-ecarts-risques-questions-ouvertes.md](interface-de-jeu/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.1 Écarts au brief ou aux règles
[13-01-13-ecarts-risques-questions-ouvertes.md](interface-de-jeu/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.2 Ce qui n'est pas mesuré
[13-01-13-ecarts-risques-questions-ouvertes.md](interface-de-jeu/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.3 Risques, et ce qui les lève
[13-01-13-ecarts-risques-questions-ouvertes.md](interface-de-jeu/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.4 Questions pour le mainteneur
[13-01-13-ecarts-risques-questions-ouvertes.md](interface-de-jeu/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.5 Ce que ce design demande aux autres designs
[13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md](interface-de-jeu/13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md)
### 13.6 Ce qu'il faudrait verser à la spec `interface-en-jeu.md`
[13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md](interface-de-jeu/13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md)
### 13.7 Ce qui n'a pas pu être vérifié
[13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md](interface-de-jeu/13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md)
### 13.8 Ce que la conformité du 2026-11-30 a trouvé (seconde passe, 2026-11-30)
[13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md](interface-de-jeu/13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md)
### 13.9 Ce que la troisième passe a changé (2026-11-30)
[13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md](interface-de-jeu/13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md)
### 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30)
[13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md](interface-de-jeu/13-02-p1-13-5-ce-que-ce-design-demande-aux-au.md)
### 13.11 Les réponses du mainteneur (DEC-276, DEC-277) et la lecture d'Unreal (spec `interface-en-jeu.md` §17, `editeur.md` §18), versées le 2026-11-30
[13-03-13-11-les-reponses-du-mainteneur-dec-2.md](interface-de-jeu/13-03-13-11-les-reponses-du-mainteneur-dec-2.md)
## 14. Découpage en lots

**Règles de ce découpage.** Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux
lots ne possèdent jamais le même fichier, à une exception dite et déclarée au §13.1 :
`crates/t3dd_ui/Cargo.toml`, `src/lib.rs` et `src/module.rs` appartiennent à `ui-modele` ; chaque lot
suivant de `t3dd_ui` y **ajoute une ligne** (sa dépendance, sa déclaration de module, l'appel qui
inscrit ses sous-étapes, ses points d'accroche, ses commandes et ses réglages), sans en changer aucune,
et tous ces lots partent après la fusion de `ui-modele` (la manière de `presentation.md` §14 pour
`src/module.rs`). **Les points d'accroche** : `ui-modele` écrit dans `src/stage.rs` une table fixe des
sous-étapes du §5 et des points d'accroche du routage (modalité, ce qui s'ouvre, session de glisser,
zones de fenêtre), chacun vide tant que son lot ne l'a pas rempli ; un lot remplit sa case depuis ses
propres fichiers, par sa ligne d'inscription dans `src/module.rs`, et ne touche jamais `stage.rs`. Ainsi
`ui-entrees` route la capture et le chemin sous le pointeur, et `ui-surfaces`, `ui-surfaces-systeme`,
`ui-en-tete` et `ui-glisser-deposer` branchent leurs cases quand ils arrivent. Les champs de données
d'`Interaction` (dont `window_part` et `person_only`) et le type de `RootInputs` (dont `raised_host`)
sont écrits par `ui-modele` dès le départ, pour qu'aucun lot suivant n'ait à toucher ses fichiers. Les
commandes et réglages d'un lot vivent dans ses fichiers à lui (`src/commands/<lot>.rs`,
`src/settings/<lot>.rs`). Chaque consigne d'agent nomme la spec `interface-en-jeu.md`, l'étude
`etude-interface-jeu.md`, la charte `trillion3d-interface.md` et ce design (DEC-260).

**L'ordre est celui dont l'éditeur a besoin** : le modèle et le texte, la place, un premier dessin et
les entrées (de quoi écrire les petits composants de `editeur.md`), puis ce qui s'ouvre et l'en-tête des
fenêtres (DEC-275), puis les mécanismes des grands composants, puis le dessin par la carte dès que les
shaders se compilent, puis le reste. **DEC-269** : les sept grands composants de l'éditeur (G1 à G7)
attendent la validation de ce design et la fusion des lots de leurs mécanismes (`ui-rangees`,
`ui-surface-libre`, `ui-saisie-texte`, `ui-glisser-deposer`, `ui-surfaces`, et `ui-surfaces-systeme`
pour G2 et G3, qui s'ouvrent par-dessus le contenu dans l'éditeur) ; d'ici là, l'éditeur (l'aperçu d'alors)
ne leur donne que leur emplacement. **Les lots de `presentation.md`** que ce design attend sont ceux de son point
14.12, **retenus** (accord, 14.16 (8)) : `entrees-porte`, `fenetre-accessibilite`, `fenetre-systeme`,
`win32-pont-L2`, `apple-pont-L2`, `fenetre-en-tete`, `fenetre-surfaces`, `fenetre-menu-natif`,
`fenetre-alertes-notifications`, `fenetre-boites-fichiers`, `fenetre-glisser-systeme`,
`fenetre-bulles-systeme` (ferme sous macOS et Windows, DEC-276 (2)) ; leurs fichiers
sont les siens ; un lot d'ici qui en dépend ne part qu'après leur fusion.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `ui-modele` | module `ui` (déclaration, préparation, installation, arrêt) ; monde d'interface, racines, éléments sur le lien ordonné, composants de l'ECS du §3.2, aspects (§3.3) ; contrat de composant, `ControlSpec`, registre des rôles, `Painter` prêté aux seules feuilles, `Composer` ; dérivation `#[derive(Control)]` ; écrans : compilation par empreinte, ouverture en un lot de création, fermeture ; alimentations (index par type, sources réglage, document, champ publié, requête, compte à rebours) ; jetons, palette côté processeur, `derive_accent` ; ossature de l'étape : la table fixe des sous-étapes du §5 et des points d'accroche du routage, chaque case vide jusqu'à son lot ; liste fermée des rôles (`src/control/roles.rs`) ; règle de l'échelle d'une racine (§3.2) ; réserve des brouillons des fermetures ; images par pixels (`UiImages`) ; les champs de données d'`Interaction` (`window_part`, `person_only` compris) et `RootInputs` (`raised_host` compris) ; `ControlSpec::raises` (la déclaration, vide jusqu'à `ui-surfaces`) ; refus des genres `game.*` dans un panneau de l'éditeur et des raccourcis locaux sur un genre primitif ; commandes `ui.status`, `ui.root.*` (ouvrir, fermer, poser et rendre les entrées), `ui.screen.*`, `ui.tree.get`, `ui.element.get`, `ui.element.prop.set`, `ui.control.list`, `ui.feed.list`, `ui.image.*` ; réglages des jetons, `ui.scale.*`, `ui.drafts.*`, `ui.image.keep_bytes` ; le contrôle `dev.ui.single_writing`, sa liste `tools/ui-leaf-crates.txt` à trois colonnes (crate, design, repère d'amendement) et le refus d'une ligne sans amendement validé ; la première écriture du fichier de la liste est faite par l'agent qui conduit, pas par le lot | `crates/t3dd_ui/{Cargo.toml,src/lib.rs,src/module.rs,src/world.rs,src/element.rs,src/aspects.rs,src/stage.rs,src/control/**,src/template/**,src/feed/**,src/theme/**,src/commands/model.rs,src/settings/model.rs,tests/model.rs}` ; `crates/t3dd_ui_macros/**` ; le fichier du contrôle `dev.ui.single_writing` dans l'outillage des contrôles (emplacement fixé au départ avec `workspace.md`) | ce design `VALIDÉ` ; la porte de P1 ; `ecs.md` (lien ordonné, `changed_rows`, création en masse), `scene.md` (`ui_screen`), `commandes.md`, `reglages.md`, `core.md` (modules) et `frame.md` (`frame-L4` : l'étape d'interface) fusionnés ; demandes 17, 18, 20, 21 du §13.5 tenues | `control_role_taken_refused`, `control_role_unknown_refused`, `game_role_refused_to_engine_crate`, `primitive_kinds_bind_no_intent`, `composite_gets_no_raw_pointer`, `painter_only_for_registered_leaves`, `screen_open_is_one_batch`, `screen_close_keeps_drafts_and_round_trips`, `root_scale_rule_by_size`, `dirty_after_its_substep_waits_next_image`, `ui_actions_have_commands`, `screen_open_does_no_name_lookup`, `ui_types_hold_no_shared_pointer`, `feed_reads_nothing_when_unchanged`, `theme_contrasts_meet_minimums`, `accent_derivation_keeps_contrast`, `theme_change_rewrites_palette_only`, `ui_intents_resolve_commands`, `ui_module_idle_costs_nothing`, `leaf_crate_line_without_amendment_refused`, `editor_panel_refuses_game_kind`, `primitive_kinds_take_no_shortcut`, `every_role_declares_semantics` ; `dev.ui.single_writing` passe sur le dépôt et échoue sur un doublon d'essai ; `tools/check.sh` passe |
| `ui-texte` | crate `t3dd_ui_text` : module `ui_text` ; polices du système (Fontique) et livrées, chargement en tâche de fond, repli par écriture ; formage et mise en lignes (Parley), clé de forme, cache par contenu borné, formage immédiat sous budget, tâches de formage (un contexte par worker, résultats par une file, §3.22) ; mesure par emprunt partagé ; réserve de tampons de tracé ; tracé calé des glyphes en couverture vers des pages du processeur ; extraction des contours en quadratiques ; messages (clés, pluriels, quinze langues, chargement par langue), pseudo-langue ; commandes `ui.text.get`, `ui.locale.check` ; réglages `ui.text.*`, `ui.locale*` | `crates/t3dd_ui_text/**` | ce design `VALIDÉ` ; `core.md`, `ordonnanceur.md` (bande `Deferred`), `reglages.md` ; **départ : `fluent-bundle` et ce qui l'accompagne, `icu_plurals`, redemandés au mainteneur avant leur téléchargement, avec leur nom, leur source et leur taille (DEC-276 (4) ; Parley déjà là)** ; **parallèle à `ui-modele`** | `text_shaped_once_per_content`, `shape_cache_never_evicts_held`, `shaping_never_blocks`, `fifteen_languages_shape` (les langues de la charte, droite à gauche comprise), `glyph_raster_on_background`, `outline_to_quadratics_within_tolerance`, `pseudo_locale_grows_and_mirrors`, `message_plurals_per_locale`, `measures_share_text_service_read_only`, `raster_slabs_move_never_shared` |
| `ui-mise-en-page` | adaptateur Taffy (traits de bas niveau sur nos colonnes, `Cache` par élément), conversion de `LayoutRules`, directions début et fin, ancrage libre, murs, nœuds par mur en parallèle, budget et report, arrondi au pixel, taille provisoire d'un texte pas encore formé ; réglages de mise en page | `crates/t3dd_ui/src/layout/**`, `src/settings/layout.rs`, `tests/layout.rs` | `ui-modele`, `ui-texte` ; **départ : `taffy` redemandé au mainteneur avant son téléchargement, avec son nom, sa source et sa taille (DEC-276 (4))** | `layout_stops_at_wall`, `rtl_mirrors_without_touching_rules`, `layout_over_budget_reports_and_keeps_old_rects`, `root_resize_does_not_rebuild`, `ui_stage_parallel_walls`, `hover_dirties_paint_only` ; zéro allocation sur une mise en page de 10⁴ éléments à 1 % |
| `ui-dessin-reference` | enregistrements d'instance, les huit genres, `Painter` complet, plages par élément, table des découpes, animations de peinture (table et évaluation de référence), régions abîmées, couches et tuiles côté processeur, répartition des instances par tuile, couche vivante (règle de passage), animations déclarées en données et jouées par commande, peinture parallèle par tranches disjointes, liste de composition ; **dessinateur de référence** (formes, ombres, glyphes de l'atlas et en courbes, images, traits) repris de `widgets/paint.rs` et de `text/glyphs.rs` de l'aperçu ; `ui.capture`, `ui.layer.get`, `ui.stats`, `ui.cache.trim`, `ui.animation.*` ; réglages `ui.layer.*`, `ui.tiles.*`, `ui.live.*`, `ui.blend_space`, `ui.instances.initial` | `crates/t3dd_ui/src/paint/**`, `src/commands/paint.rs`, `src/settings/paint.rs`, `tests/paint.rs`, `tests/golden/**` | `ui-mise-en-page` | `only_damaged_tiles_retraced`, `solid_tile_has_no_pixels`, `promote_and_demote_live`, `capture_headless_matches_golden`, `ui_at_rest_runs_nothing`, `ui_stage_allocates_nothing` (sans entrées), `paint_ranges_are_disjoint`, `animation_play_stop_round_trip`, `image_freed_after_last_image_in_flight`, `rtl_flips_directional_icons` |
| `ui-entrees` | **le routeur** (DEC-279 ; `UiRouter`, la réalisation d'`InputRouter` de `t3dd_input`) : la main du moment (focus, historique, prises du pointeur, boutons tenus, mot du pointeur), l'attente derrière une entrée qui active un élément qui peut changer la main (les déclarations `changes_hand`, `activates_on`, `may_refuse_close`, `hand_neutral` des rôles et des raccourcis), la borne de l'image, « reste à router » et la relance, les demandes de main appliquées avant de router, la boîte d'arrivée et la question de choix, la zone du pointeur et le relevé de la relecture du curseur libre, la table des accords qui suspendent la capture et la baisse du mot par l'étape ; la main publiée au départ de l'étape ou à la fin de sa sous-étape 3, la géométrie à la fin de la sous-étape 7, sous numéro de séquence (§3.22) ; `moves` et `input_owner` ; `UiEvent` ; routage (capture, chemin sous le pointeur, focus, raccourcis ; la surcouche modale et la session de glisser par leurs points d'accroche) ; focus par joueur, portées, tabulation ; navigation à arêtes puis spatiale ; gestes (clic, double, long, glisser, molette, doigt avec inertie, pincement) ; table des raccourcis ; saisie de texte allumée par champ, zone du curseur ; service du presse-papiers (bureau, par `arboard`) ; curseur ; minuteries par demandes datées ; commandes `ui.element.activate`, `ui.element.set`, `ui.element.focus`, `ui.element.scroll`, `ui.focus.*`, `ui.input.simulate`, `ui.hit.get`, `ui.shortcut.*`, `ui.clipboard.*` ; réglages `ui.pointer.*`, `ui.caret.*`, `ui.scroll.*`, `ui.nav.*`, `ui.hit.*`, `ui.focus.map_slots`, `ui.route.*`, `ui.clipboard.max_bytes` | `crates/t3dd_ui/src/input/**`, `src/commands/input.rs`, `src/settings/input.rs`, `tests/input.rs` | `ui-dessin-reference` ; `presentation.md` amendé (demandes 1 à 4 et 7) et son lot **`entrees-porte`** fusionné (lui-même après `entrees-L1` et `fenetre-L1`) ; demande 11 de `frame.md`, et **sa demande 30 (le lot de routage) tenue par un lot de `frame.md` fusionné** ; demande 31 de `commandes.md` ; demande 19 de `commandes.md` (un appel interne au nom d'une session) ; **départ : `arboard` redemandé au mainteneur avant son téléchargement, avec son nom, sa source et sa taille (DEC-276 (4))** | `router_routes_by_published_hits`, `pointer_over_dead_zone_requests_nothing`, `relayout_under_still_pointer_updates_hover_once`, `spatial_navigation_is_deterministic`, `two_players_have_two_focuses`, `shortcut_conflict_refused_at_load`, `paste_arrives_next_image`, `ime_preedit_then_commit`, `caret_stops_blinking_after_idle`, `injected_and_real_events_take_one_path`, `router_reads_snapshot_while_published`, `routing_allocates_nothing`, `release_follows_its_press`, `ui_drag_does_not_move_game_camera`, `hud_press_is_not_a_game_press`, `simulated_input_routes_like_real`, `surface_over_moves_reach_ui`, `grid_regrowth_seen_by_readers`, `ui_played_command_keeps_session_grants`, `real_press_approves_only_once`, `simulated_input_cannot_approve` (sur un élément `person_only` d'essai), `replay_runs_under_the_replaying_session`, `combo_text_stays_in_field` ; et ceux du §3.7 et du §3.22 (DEC-279) : `tab_then_letter_same_image_goes_to_field`, `two_tabs_then_letter_goes_to_the_second_field`, `click_in_field_then_letter_same_image_goes_to_field`, `tab_out_of_field_then_letter_goes_to_game`, `capture_end_then_click_goes_under_pointer`, `escape_closes_then_letter_goes_to_the_returning_focus`, `refused_close_then_letter_stays_in_dialog`, `button_opens_window_then_letter_goes_to_it`, `held_entries_wait_for_the_stage_never_misrouted`, `focus_map_overflow_holds_never_misroutes`, `command_opens_field_then_letter_goes_to_field`, `timer_opens_dialog_then_letter_goes_to_dialog`, `root_open_changes_hand_at_next_stage`, `key_nobody_takes_is_counted_never_twice`, `stats_report_unclaimed_entries`, `captured_motion_reaches_camera_before_routing`, `capture_given_and_taken_only_by_interface`, `app_key_and_click_keep_system_order`, `hand_requests_applied_before_routing`, `hand_request_waits_for_its_table`, `inbox_full_stops_routing_never_drops` ; et ceux de la reprise sur la conformité DEC-279 : `key_repeat_follows_its_press`, `release_activates_then_letter_goes_to_new_window`, `shortcut_opens_palette_then_letters_go_to_it`, `double_click_opens_editor_then_letter_goes_to_it`, `escape_on_refusing_surface_waits`, `long_press_menu_then_letter_goes_to_it`, `drop_then_letter_goes_to_the_opened_dialog`, `hand_neutral_shortcut_never_holds`, `undeclared_role_holds_on_press_and_release`, `role_hand_declaration_matches_its_intents`, `pass_during_stage_waits_for_its_publication`, `letter_before_close_is_read_before_the_close`, `bound_published_even_without_stage_work`, `hand_final_after_substep_3`, `hand_published_at_stage_start_when_nothing_can_change_it`, `click_waits_for_geometry_of_its_image`, `held_pass_resumes_without_new_arrival`, `held_entry_always_requests_an_image`, `exact_hit_question_answered_by_next_publication`, `answer_place_always_kept`, `nav_repeat_never_fires_past_a_pending_release`, `long_press_timer_waits_for_routed_until`, `paused_app_never_blocks_ui_routing`, `marked_motion_never_reaches_ui`, `break_chord_stops_camera_at_once`, `stage_lowers_capture_at_decision`, `captured_wheel_follows_capture_word`, `capture_lowered_by_producer_never_reposed_blindly`, `capture_after_break_counted`, `free_cursor_camera_rereads_what_a_pass_would_route`, `free_cursor_excursion_over_hud_never_reaches_camera`, `free_cursor_reread_disarmed_by_a_key`, `calm_motion_starts_no_routing_lot`, `calm_zone_exit_wakes_once`, `captured_look_starts_no_routing_lot`, `routing_allocates_nothing`, `stats_report_route_counters` ; et ceux de la seconde lecture : `stage_reads_inbox_up_to_its_start_mark`, `held_pass_resumes_only_on_its_answer`, `pending_set_after_publication_is_never_missed`, `captured_or_held_pointer_never_waits_for_geometry`, `keeps_capture_shortcut_never_stops_camera`, `keeps_capture_refused_on_capture_command`, `break_table_holds_every_chord`, `hand_neutral_refused_on_unlisted_command`, `hand_published_after_every_root`, `letter_routed_before_root_close_reaches_its_field`, `held_entry_with_hidden_window_is_answered`, `held_entry_without_output_is_answered`, `stage_only_lot_touches_no_output`, `router_removed_while_held_delivers_in_order` (ces trois derniers avec le lot de routage de `frame.md`, qui lance le lot d'étape sans image ; le dernier aussi avec `entrees-porte`, qui écrit la lecture de la frontière au retrait du routeur), `router_removed_when_ui_fails_while_held` (avec `entrees-porte`, qui retire le routeur à l'arrêt du module), `pad_chord_suspends_on_the_safe_side` (avec `entrees-porte` : le producteur des boutons lit la table), `no_routing_lot_between_bound_and_launch`, `publication_during_routing_lot_relaunches_at_its_end` et `stage_only_lot_never_overlaps_image_lot` (au lot de routage de `frame.md`) ; troisième lecture. Les essais qui ne demandent que `t3dd_input` (le passage, l'anneau routé, les sommes, le mot du pointeur, la zone et son relevé) sont au lot `entrees-porte` de `presentation.md` ; ceux qui demandent le conducteur, au lot de routage de `frame.md`. **La part « verrouillage et capture du pointeur » d'EX-19** n'est pas conçue : un amendement de ce design la conçoit (réglages `ui.pointer.lock_rule` et `ui.pointer.capture_rule`, commande `ui.pointer.set`, essais), relu en conformité et validé (DEC-233) avant tout code de cette part ; le reste du lot n'en dépend pas (§13.1, §13.11) |
| `ui-surfaces` | **la forme unique de ce qui s'ouvre** (§3.15.5) : `RaisedSpec`, `RaisedAsk`, `ControlCtxMut::raise` et `lower`, les modèles (`MenuModel` avec libellé, raccourci, grisure et raison, marque « ne peut pas être annulée » lus du registre ; `AlertModel` ; `NoticeModel` ; `TipModel`), la règle par racine (`raised_host`, `ui.raised.game_host`), **l'hôte `layer`** (pile de couches par racine, placement par `place_raised` de `t3dd_platform`, fermeture légère, Échap, piège de focus et voile au choix du jeu, retour du focus, bulle unique avec délai, grâce et fermeture, pile d'avis), **l'hôte sans fenêtre** (racines hors écran, modèles lisibles par commande), les racines `RootTarget::Raised` (une racine par surface, sa racine propriétaire) ; la modalité dans le monde d'interface (racine « bloquée ») ; la boîte de confirmation de `commandes.md` §3.9.2 en contenu `alert`, son bouton `person_only`, « Annuler » par défaut et focalisé, l'armement après `ui.alert.arm_delay_ms` ; les avis et la session qui les pose ; la règle de la chaîne dans `CloseRules` ; `RaisedKeys::Shares` ; le menu de l'application résolu en `NativeMenuRows` dans la réserve de rangées et remis à la couche par différences (§3.15.6) ; les actions gardées pour les boîtes de fichiers, par identifiant de demande, jouées sous la session qui a ouvert (§3.15.7) ; le refus de l'hôte `system` à la configuration d'un jeu sans `system_ui` ; commandes `ui.raised.*`, `ui.menu.get`, `ui.menu.open`, `ui.menu.choose`, `ui.notice.*` ; réglages `ui.tooltip.*`, `ui.menu.*`, `ui.notice.*`, `ui.alert.arm_delay_ms`, `ui.raised.max_depth`, `ui.raised.max_work_share_permille`, `ui.raised.instances_initial`, `ui.raised.game_host` | `crates/t3dd_ui/src/raised/**` (hors `src/raised/system/**`), `src/commands/raised.rs`, `src/settings/raised.rs`, `tests/raised.rs` | `ui-entrees` ; pour le menu de l'application, les avis et les boîtes de fichiers : les types de `t3dd_platform` (lot `fenetre-systeme` de `presentation.md`, qui déclare les contrats) ; sans eux, le reste du lot part et ces parties attendent | `overlay_flips_when_no_room`, `overlay_scrolls_when_too_tall`, `escape_closes_topmost_overlay`, `modal_traps_focus_and_returns_it`, `refused_control_keeps_its_tooltip`, `tooltip_opens_after_delay_without_images_before`, `click_in_list_keeps_it_open`, `enter_never_approves_loses_work`, `approve_button_arms_after_delay`, `person_only_dialog_opens_on_cancel`, `notice_action_keeps_poster_session`, `task_end_notice_plays_under_launching_session`, `game_system_host_refused_without_system_ui`, `menu_model_reads_availability`, `app_menu_rows_resolve_commands`, `app_menu_sends_only_changed_rows`, `no_control_role_draws_a_menu_bar`, `edit_menu_row_follows_focus`, `no_way_back_mark_shown_before_acting`, `file_dialog_reply_plays_its_command`, `file_dialog_reply_keeps_caller_author`, `file_dialog_never_blocks_an_image`, `raised_host_follows_root_rule`, `same_component_two_hosts`, `simulated_input_cannot_approve` (sur la boîte de confirmation), `no_scrim_in_editor`, `list_outside_click_reaches_its_target`, `list_button_click_closes_without_choosing` ; zéro allocation à l'ouverture d'une surface déjà ouverte une fois |
| `ui-surfaces-systeme` | **ce qui est à l'interface dans l'hôte `system` de l'éditeur** (§3.15.5 ; accord, `presentation.md` 14.16 (8)) : appeler les commandes `system_ui.popup.*`, `.context_menu.*`, `.alert.*`, `.notification.*` ; poser sa racine dans la fenêtre que la couche rend et la garder avec elle (instantané borné, `ui.raised.instances_initial`) ; la pile ; le clavier par la portée du propriétaire ; la fermeture sur les événements de la couche, avec la règle de la chaîne ; les replis que l'interface ouvre quand la couche rend `absent` (menu dans une fenêtre de la réserve, dialogue dans une fenêtre `Dialog`, sa réponse écrite d'origine `Person` sur la même demande) ; la réserve de rangées résolues (`ui.menu.resolved_bytes`) ; un pont d'essai qui joue la couche pour la CI. La réserve, le placement, la modalité du système et leurs réglages sont à `presentation.md` | `crates/t3dd_ui/src/raised/system/**`, `src/commands/raised_system.rs`, `src/settings/raised_system.rs`, `tests/raised_system.rs` | `ui-surfaces` ; lots `fenetre-surfaces`, `fenetre-menu-natif` et `fenetre-alertes-notifications` de `presentation.md` fusionnés (14.12) | `raised_open_creates_no_window_after_warmup`, `raised_root_lives_with_its_pool_window`, `ui_stage_allocates_nothing` (rejoué sur l'hôte `system`), `command_written_answer_is_session`, `fallback_answer_copies_event_origin`, `hidden_pool_window_presents_nothing`, `editor_root_never_falls_back_to_layer`, `system_context_menu_from_menu_model`, `list_opens_in_borderless_window_beyond_owner`, `notice_goes_to_system`, `alert_answer_is_a_person_record`, `raised_closes_on_app_deactivation`, `modal_keeps_engine_and_other_windows_running` ; à l'écran de la machine de mesure (macOS) : une liste qui dépasse de la fenêtre, un menu du clic droit du système, une alerte et une notification du système ; Windows et Linux par le pont d'essai et la CI |
| `ui-en-tete` | les zones de fenêtre (§3.15.6) : la carte `WindowPartMap` de chaque fenêtre, tirée de `window_part` à la mise en page et **publiée** par `WindowPartWriter` seulement quand elle change, dans une des cartes recyclées (carte trop longue refusée et dite ; publication différée comptée quand toutes sont lues) ; le rectangle des boutons du système et l'ordre des boutons du bureau lus de la couche et offerts à la mise en page de l'en-tête ; le rôle `window.button` et ce qu'il déclare, son dessin (un composant de `editeur.md`) selon la question 12 de `presentation.md` | `crates/t3dd_ui/src/window_part/**`, `tests/window_part.rs` | `ui-mise-en-page`, `ui-entrees` ; lot `fenetre-en-tete` de `presentation.md` fusionné (14.3) | `header_map_published_only_on_change`, `window_header_drags_and_keeps_system_buttons` (par plateforme de bureau, avec la couche), `maximize_zone_declared_as_such`, `ui_stage_allocates_nothing` joué pendant un redimensionnement (l'en-tête republié à chaque image) |
| `ui-rangees` | `RowWindow`, `CellWindow`, `RowSource`, réservoir de rangées recyclées par clé, hauteurs fixes et variables (arbre équilibré de blocs de hauteurs, §3.15.1 ; réglage `ui.rows.block`), ancre de défilement, sélection par clés et clavier, arbre aplati par clés dépliées, grille à colonnes et en-têtes figés, couche de défilement à tuiles, têtes collantes ; réglages `ui.rows.*` | `crates/t3dd_ui/src/rows/**`, `src/settings/rows.rs`, `tests/rows.rs` | `ui-entrees` | `rows_scroll_100k_allocates_nothing`, `variable_heights_find_row_in_log_n`, `insert_in_middle_is_log_n`, `estimated_heights_corrected_without_jump`, `selection_survives_sort_and_filter`, `select_all_100k_touches_no_row`, `tree_unfold_inserts_only_children`, `grid_virtualises_both_axes`, `scroll_traces_only_entering_tiles`, `row_source_change_reads_only_changed_rows`, `row_window_reads_nothing_without_change` |
| `ui-saisie-texte` | `TextDraft` sur l'éditeur de Parley (une ligne, plusieurs lignes, sélection, mots, lignes, ordre visuel, préédition, collage, champ secret, annulation locale, un pas à la validation, réserve) ; `TextDocument` (paragraphes, mise en lignes virtualisée, plages de style du dehors, gouttière, sélection à travers les paragraphes) ; réglages `ui.edit.*` | `crates/t3dd_ui/src/edit/**`, `src/settings/edit.rs`, `tests/edit.rs` | `ui-entrees` ; `ui-texte` | essais d'acceptation de `edit.rs` de l'aperçu portés ; `rtl_caret_moves_visually`, `ime_preedit_then_commit`, `edit_session_is_one_undo_step`, `text_document_edit_relayouts_one_paragraph`, `secret_field_refuses_copy`, `edit_grow_counted_never_per_image`, `escape_in_field_then_surface`, `outside_text_waits_for_the_draft`, `multiline_paste_joins_and_says_so`, `outside_press_commits_the_field` |
| `ui-dessin-carte` | crate `t3dd_ui_draw` : `UiDrawer` par la carte ; plages envoyées par `RangeBuffer` ; atlas en pages (étagères, éviction d'une page) et envoi des glyphes tracés ; magasin de courbes en bandes ; shaders (instances, courbes exactes avec dilatation dynamique, part de la passe finale) en Slang ; tracé des tuiles abîmées (un dessin par page touchée), bandes gardées ; couche vivante et animations évaluées dans le shader ; palette ; liste de composition remise à la passe finale ; genre `View` (avec une image de vue d'essai) | `crates/t3dd_ui_draw/**` (shaders compris) | `ui-dessin-reference` ; `gpu.md` (`gpu-L1` à `gpu-L4`, `metal-L1`, `metal-L2`) ; **`shaders-et-pipelines.md` validé et son lot de compilation** ; demande 8 tenue par `presentation.md` ; `render-graph.md` (sinon accès déclarés, §3.20) | `gpu_matches_reference_within_tolerance`, `draws_do_not_grow_with_elements`, `atlas_full_evicts_one_page`, `missing_glyph_drawn_as_curves_then_atlas`, `view_only_change_runs_no_ui_stage`, `no_pipeline_created_after_load` (C-3) ; une capture de `examples/p3b-interface` à l'écran de la machine de mesure |
| `ui-glisser-deposer` | `DragSession`, charge typée (jeton, notre type, chemins), zones de dépôt et retours dans la cible (contour, filet), ouverture au survol, défilement au bord, dépôt en un pas, dépôt sur cible disparue refusé ; **dans l'éditeur, le glisser-déposer du système** (§3.15.4) : image de la source tracée par le dessinateur de référence (`ui.drag.image_max_px`), demande au pont, enregistrements d'entrée, survol, sortie, dépôt et fin sans cible lus par le passage de routage ; **dans un jeu et en repli**, le glisser simulé (fantôme dans la couche vivante d'un jeu, ou dans une fenêtre de la réserve dans l'éditeur ; entre fenêtres par les positions d'écran, bloqué sous Wayland) et les fichiers déposés par winit ; `ui.drag.simulate` ; réglages `ui.drag.*` | `crates/t3dd_ui/src/drag/**`, `src/commands/drag.rs`, `src/settings/drag.rs`, `tests/drag.rs` | `ui-surfaces`, `ui-rangees` ; demandes 4 et 7 de `presentation.md` (lot `entrees-porte`) ; pour le glisser du système : lot `fenetre-glisser-systeme` (demande 26 f), selon la réponse à la question 11 ; sans lui, la partie « jeu et repli » part seule | `drop_is_one_undo_step`, `drop_on_vanished_target_refused`, `drag_between_windows` (par le système, Wayland compris, avec le pont d'essai), `drag_to_desktop_offers_file_paths`, `os_files_drop_opens_session`, `simulated_drag_between_windows_by_screen_positions`, `cross_window_blocked_visibly_on_wayland_without_system_drag` |
| `ui-surface-libre` | `FreeSurface` : transformation de vue (`f64`), zoom par axe, molette, pincement, touches, barre de zoom commune ; sous-arbres posés dans le contenu ; traits ; index spatial, choix, sélection par rectangle ; transformation en constante du shader pendant le geste, tuiles au repos ; mini-carte ; niveau de détail du texte ; réglages `ui.surface.*` | `crates/t3dd_ui/src/surface/**`, `src/settings/surface.rs`, `tests/surface.rs` | `ui-entrees`, `ui-dessin-reference` | `surface_pan_writes_one_constant`, `surface_draws_only_visible_items` (10⁴ objets), `rubber_band_selects_by_index`, `zoom_keeps_point_under_pointer`, `minimap_adds_no_memory`, `surface_strokes_only_through_painter` |
| `ui-accessibilite` | crate `t3dd_ui_access` : module `ui_access` ; adaptateurs par `accesskit_winit` (crochet de création de fenêtre), arbre construit à la demande, mises à jour par aspect « sens », actions traduites en commandes `ui.*`, état « focus visible », lecture des faits `platform.a11y.*` vers la racine, échelle de texte, contraste, correction de la palette pour la vision des couleurs, réduction du mouvement, `ui.check.access`, `ui.a11y.tree.get` ; réglages `ui_access.*` (§9) | `crates/t3dd_ui_access/**` | `ui-entrees` ; demande 5 de `presentation.md` (lot `fenetre-accessibilite`) ; **départ : `accesskit`, `accesskit_winit` et `accesskit_unix` redemandés au mainteneur avant leur téléchargement, avec leur nom, leur source et leur taille (DEC-276 (4))** | `a11y_tree_built_only_on_client`, `ui_assistive_actions_are_commands`, `focus_visible_only_after_keys`, `access_check_every_example_screen`, `color_vision_rewrites_palette_only`, `text_scale_bounds_of_the_chart` |
| `ui-debogage` | crate `t3dd_ui_debug` : module `ui_debug` (marque `test`) ; compteurs en mode immédiat (dans l'éditeur, dans une fenêtre du système à eux ; dans un jeu, dans la couche de débogage) ; teintes des régions abîmées, tuiles, couche vivante, murs, grille, peintes dans le contenu ; réglages `ui_debug.show.*` | `crates/t3dd_ui_debug/**` | `ui-dessin-reference` ; `ui-surfaces-systeme` (sa fenêtre dans l'éditeur) | `debug_module_absent_from_production`, `debug_views_read_commands_only`, `debug_counters_float_in_no_editor_window` |
| `ui-exemple` | `examples/p3b-interface` (§12), avec et sans fenêtre, piloté par `ui.*` ; sa racine d'outil montre le menu du clic droit du système, une liste dont la fenêtre dépasse, une notification du système, un dialogue à notre en-tête | `examples/p3b-interface/**` | `ui-surfaces`, `ui-surfaces-systeme`, `ui-en-tete`, `ui-rangees`, `ui-saisie-texte`, `ui-surface-libre`, `ui-glisser-deposer` (et `ui-dessin-carte` pour la fenêtre par la carte) | l'exemple se lance, se pilote par le terminal, passe `pseudo_locale_every_screen` et `access_check_every_example_screen` ; à l'écran, rien n'y flotte dans une fenêtre et il n'y a aucun voile (comparaison faite par l'agent qui conduit, DEC-275) |
| `ui-plateforme-saisie-mobile` | saisie de texte et méthode de saisie sous iOS (protocole de saisie d'UIKit) et Android (connexion de saisie de la vue) ; presse-papiers d'iOS et d'Android ; dossiers DEC-083 de chaque fonction native | fichiers neufs de `t3dd_apple_bridge` et `t3dd_android_bridge`, et de `t3dd_platform` pour leur branchement (noms fixés au départ avec `presentation.md`) | `ui-saisie-texte` ; les lots de frontière Apple et Android de `presentation.md` ; demande 9 ; **départ : chaque bibliothèque prise (`objc2-ui-kit`, `android-activity`, s'ils sont retenus) redemandée au mainteneur avant son téléchargement, avec son nom, sa source et sa taille (DEC-276 (4))** | `ime_preedit_then_commit` rejoué sous iOS et Android (simulateurs) ; capacité `[text]` passée de bloquée à prise |
| `ui-plateforme-stylet` | pression, inclinaison, genre d'outil : messages de pointeur de Windows, evdev, Android, AppKit, UIKit ; enregistrements de stylet ; dossiers DEC-083 | fichiers neufs des trois crates-frontière et de `t3dd_input` | `ui-entrees` ; demande 9 | `pen_pressure_reaches_control` (injection), capacité `[pen]` prise là où le lot l'écrit |
| `ui-plateforme-a11y-faits` | faits `platform.a11y.*` sous Linux (portail du bureau par D-Bus, Rust sûr) et Android | fichiers neufs de `t3dd_platform` et `t3dd_android_bridge` | `ui-accessibilite` ; demande 9 ; **départ : `zbus`, s'il n'est pas déjà pris, redemandé au mainteneur avant son téléchargement, avec son nom, sa source et sa taille (DEC-276 (4))** | faits lus et relus sur l'avis du système ; capacité `[accessibility]` prise |
| `ui-ecrans-moteur` | l'écran de calibration du blanc de papier (écrit `present.hdr.paper_white_nits`), le menu de remappage (sur les commandes `input.*`) ; `ui.calibration.open`, `ui.remap.open` | les deux documents d'écran (emplacement fixé avec `editeur.md`) ; `crates/t3dd_ui/src/commands/screens.rs` | `ui-exemple` ; **aucune dépendance de code** vers la crate des composants : un document d'écran nomme ses genres par leur nom, résolus à l'ouverture par le registre ; ses essais attendent seulement que les composants de `editeur.md` (question 5) soient inscrits | les deux écrans s'ouvrent et se pilotent par commandes, sans fenêtre ; la calibration écrit le réglage |
| `ui-bancs` (agent de mesures) | `bench/interface-au-repos`, `bench/interface-charge` (dont « ouvrir une liste cent fois »), `bench/cmp-interface`, scénarios « clic », « liste ouverte », « touche de l'application » (avec et sans le module `ui`), « touche après un clic d'interface », « caméra capturée », « caméra au curseur libre » et « caméra suspendue » de `bench/latence`, et « souris qui bouge » de `bench/editeur-au-repos` (avec `editeur.md`) ; les `prep-ui-*` gardent leur défaut écrit (question 1, défaut retenu : ils viennent après la validation) | `bench/interface-au-repos/**`, `bench/interface-charge/**`, `bench/cmp-interface/**`, `bench/prep-ui-*/**` | `ui-dessin-carte`, `ui-exemple` (les `prep-ui-*` de bibliothèques seules peuvent partir plus tôt) | fiches de banc, résultats JSON avec machine, commande et commit |

**Parallélisme possible.** `ui-modele` et `ui-texte` ensemble ; après `ui-entrees`, `ui-surfaces`,
`ui-en-tete`, `ui-rangees`, `ui-saisie-texte`, `ui-surface-libre`, `ui-accessibilite` ensemble ;
`ui-surfaces-systeme` dès que `ui-surfaces` et les lots `fenetre-surfaces`, `fenetre-menu-natif`,
`fenetre-alertes-notifications` de `presentation.md` sont fusionnés ;
`ui-dessin-carte` dès que ses designs amont existent, en parallèle de tout ce qui suit
`ui-dessin-reference`.
**Le premier visible** : après `ui-dessin-reference` et `ui-entrees`, `editeur.md` peut écrire ses
petits composants et les montrer (question 4).

**Lots de P6b** (pour mémoire ; ils se découpent dans le design de P6b) : `ui-monde-texture`,
`ui-monde-courbes`, `ui-monde-compositeur` (T-UI-11) ; `ui-jeu-liaisons` (alimentations typées sur
l'état du jeu, avec `code-de-jeu.md`) ; `ui-lecteur-console` (T-UI-8) ; `ui-sous-titres` ;
`ui-controles-xag` (contrôles automatiques sur chaque écran d'un jeu, sur `ui.check.access`).
`ui-vecteurs` (module `ui_vector`) est à P8.

## 15. Amendements

Aucun amendement : ce design est un brouillon. L'accord qui suit est noté ici parce qu'il suit une décision du
mainteneur prise après son écriture.

**Accord du 2026-12-03 — l'aperçu devient l'éditeur (décision du mainteneur, questionnaire du 2026-12-03).**
Écrit par l'architecte ; aucun bloc « Validation » n'est touché. La décision, dans ses mots : « on le jete pas
on a travailler dessus et il est en review logiquement on a remplacé l'etat apercu par l'editeur directement
et sont design, fini le moteur et place les mires apres (au plus vite) du moins la base du moteur, on fera les
modules ensuite step by step », puis « et vire les spec de l'apercu vu qu'on a remplacé l'apercu directement
par l'interface editor ». Elle est écrite au plan (`P2-lots.md`, « L'éditeur » ; `P3b-premier-editeur.md`,
« L'éditeur existe déjà » ; `plan-action.md` ; `ETAT.md`, entrée du 2026-12-03). `examples/p2-apercu` n'est plus
un aperçu jetable : c'est l'éditeur du moteur, qui reçoit son design `editeur.md` et se fusionne par lots relus.
Ce design en tire, sans rien trancher à la place d'`editeur.md` :

1. **Résumé pour le mainteneur (« Ce que devient le code de l'éditeur »), §3.16** : le rapport entre les composants de l'éditeur et
   ceux de ce design se tranche dans `editeur.md` ; la table du §3.16 reste l'inventaire relu à `ef428199` et
   la proposition de ce design ;
2. **§3.10** : que le code de dessin de l'éditeur devienne la base du dessinateur de référence est une
   proposition, tranchée avec ce rapport ;
3. **§13.4, question 4** : répondue par DEC-276 (1) ; une note dit que son troisième choix supposait un aperçu
   remplacé ;
4. **§13.5, demande 22 à `editeur.md`, et §14** : la demande à `editeur.md` devient « trancher ce rapport », au lieu de
   « reprendre de l'aperçu ce que la table garde » ; « l'aperçu » y est nommé l'éditeur ;
5. **ailleurs** (le résumé, §1, §3.5, §3.8, §3.10, §3.15, §3.19, §8, §9 et ses réglages, §10, §11, §13.3, §13.8,
   §13.11) : « l'aperçu » désigne
   le code de l'éditeur tel qu'il était lu à la date de chaque passage ; il s'y lit « l'éditeur » ; ces passages
   restent tels quels, comme les branches `apercu/*`, qui sont des noms de branches réels ;
6. **rien d'autre n'est retiré** (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
