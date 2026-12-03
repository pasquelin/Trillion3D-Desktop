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

### `interface-en-jeu.md` : les seize exigences

| Exigence (source de chaque ligne : la spec `interface-en-jeu.md`, §14) | Prise en compte |
|----------|-----------------|
| `EX-1` écran immobile : aucun temps de processeur | §3.12 (aucune image demandée sans changement), §5 (l'étape n'a pas de nœud sans demande) ; essai `ui_at_rest_runs_nothing` ; C-5 |
| `EX-2` coût proportionnel au changement | §3.3 (aspects sales), §3.6 (murs de recalcul), §3.10 (instances écrites par plages, tuiles abîmées seules) ; `bench/interface-charge` |
| `EX-3` détection exacte et locale, aucun sondage | §3.4 (abonnements sur `changed_rows`, événements de commandes, réglages) ; §3.15.1 (une liste apprend ses changements par `RowChange`, jamais par relecture) ; essais `feed_reads_nothing_when_unchanged`, `row_source_change_reads_only_changed_rows` |
| `EX-4` aucune allocation sur le chemin chaud | §6 (réserves à la création, arènes de worker) ; essai `ui_stage_allocates_nothing` (C-2) |
| `EX-5` sans bloquer la simulation ; parallèle | §5 : étape d'interface sur les workers de l'image, sous-arbres en parallèle, formage et tracé des lettres en tâches de fond |
| `EX-6` dessins par combinaisons d'état ; écran statique : dessin sauté | §3.10, §3.11 : une seule pipeline d'instances, liaison unique ; tuiles gardées ; rien envoyé au repos |
| `EX-7` écrans en données et en Rust, événements typés | §3.5 (contrat de composant), §3.7 (intentions → commandes typées) ; aucun script |
| `EX-8` création peu coûteuse | §3.2 : un écran est un document compilé, projeté en un lot de création (`ecs.md` §3.8) ; `prep-ecs-masse` cas 10 000 éléments |
| `EX-9` texte formé et gardé par contenu ; lettre neuve sans blocage ; atlas plein sans invalidation globale | §3.8 |
| `EX-10` zone sûre, échelle, direction d'écriture : entrées de la mise en page, changement localisé | §3.2 (entrées de la racine, **règle d'échelle selon la taille**, simulation par `ui.root.set`) ; §3.6 (directions début et fin) |
| `EX-11` le même placement pour le dessin, le choix sous le pointeur et la navigation ; pointeur immobile sans travail | §3.6 (rectangles placés), §3.7 (grille de choix publiée, lue par le passage de routage) |
| `EX-12` interface dans le monde : coût nul sans changement | point d'accroche §3.14 ; lots P6b |
| `EX-13` focus, capture, navigation par données ; ordre déterministe ; plusieurs joueurs | §3.7 (focus par joueur, arêtes explicites puis recherche spatiale) ; essai `spatial_navigation_is_deterministic` |
| `EX-14` arbre, état, compteurs lisibles par commande, sans fenêtre | §9 (`ui.tree.get`, `ui.element.get`, `ui.stats`) |
| `EX-15` tout écran testable sans fenêtre | §3.10 (dessin de référence sur le processeur), §3.7 (entrées simulées par le même chemin) ; `ui.root.open` sur une cible hors écran, `ui.screen.open`, `ui.capture`, `ui.hit.get` |
| `EX-16` le socle sert l'éditeur sans que le jeu en paie le coût | §3.13 (le jeu ne paie que ce qu'il prend : listes, surface libre, glisser-déposer sont des parties sans coût tant qu'aucun élément ne les emploie) ; la lecture préalable que l'exigence demande n'est pas faite : écart au §13.1, question 12 |

### Les treize questions

| Question | Réponse |
|----------|---------|
| `Q-1` composer par-dessus la scène chaque image, ou garder une texture ? | Les deux, chacun là où il gagne (DEC-102) : **tuiles gardées** pour ce qui ne bouge pas, **couche vivante** redessinée chaque image pour ce qui bouge, choix par règle (§3.11) ; la règle par défaut se tranche par `prep-ui-couche` (§13.2) |
| `Q-2` passes séparées, positions gardées ? | Oui : mise en page à part, rectangles gardés (`Placed`), lus par le dessin, le choix sous le pointeur, la navigation et l'accessibilité (§3.6) |
| `Q-3` liaison sans sondage, contrat des listes | Abonnements (`Feed`) sur `changed_rows` et sur les événements ; listes par une source de rangées (`RowSource`) : compte, clé, hauteur, remplissage d'une rangée recyclée (§3.4, §3.15.1) |
| `Q-4` granularité | Par **aspect** d'un élément (style, mise en page, texte, dessin, sens, choix) ; une taille ne remonte qu'au premier **mur** (§3.3, §3.6) |
| `Q-5` primitives | Huit genres d'instances, toutes calculées dans le shader (§3.10) ; aucun sommet généré sur le processeur |
| `Q-6` texte : distance signée, glyphes tracés, les deux ? | Atlas calé sur la grille pour le texte courant, courbes exactes (méthode Slug) pour le reste ; pas de MSDF par défaut (DEC-191) ; pages rendues une à une, jamais de vidage global (§3.8) |
| `Q-7` description des écrans | Documents de scène (`scene.md` §3.22.2) ; composants en Rust ; styles par jetons ; aucune logique dans les données (§3.2) |
| `Q-8` lien avec les commandes | Chaque intention déclarée par l'élément devient une commande `CommandRef` ; toute action d'interface est une commande `ui.*` (§3.7, §9) |
| `Q-9` mode immédiat de débogage | Oui, module `ui_debug`, éteint par défaut, marque `test` (`core.md`) ; il écrit dans une couche vivante à part, jamais dans l'arbre retenu (§3.13) |
| `Q-10` interface dans le monde : même dessin ? | Le même format d'instances et les mêmes shaders, une autre cible (texture gardée, courbes directes, couche du compositeur) : P6b (§3.14) |
| `Q-11` navigation à la manette | Arêtes explicites dans les données d'abord, puis recherche spatiale déterministe sur les rectangles placés, par portée de focus (§3.7) |
| `Q-12` quelle part en parallèle | Les sous-arbres de murs différents, les racines (fenêtres) différentes, le formage du texte, le tracé des lettres, l'écriture des instances par plages (§5) ; le seuil qui vaut un découpage se mesure (`prep-ui-mise-en-page`) |
| `Q-13` un socle pour l'éditeur et le jeu sans coût croisé | Mécanismes de l'éditeur dans des parties qu'aucun élément de jeu ne touche, sans système ordonnancé tant qu'aucun élément ne les emploie ; aucune option globale qui change le comportement selon l'hôte (§3.13) |

### Défauts locaux de la spec

Traités un par un au §7, seconde table (`GUI-F1` à `GUI-F15`).

### Ce que `editeur.md` (spec), `etude-editeur.md` et la charte demandent à ce socle

| Demande | Source | Prise en compte |
|---------|--------|-----------------|
| Éditeur au repos sans processeur ni carte | spec éditeur `EX-2`, `EDT-F3`, `EDT-F4` | §3.12 ; aucun panneau ne relit son objet : il est abonné (§3.4) |
| Rendu de l'interface retenu à coût quasi nul avec animations locales | spec éditeur `Q-6`, `Q-7` | §3.11 (couche vivante), §3.12 (réveil par demande d'image, par racine) |
| Vue 3D composée sans copie, à sa propre résolution | spec éditeur `Q-8` ; DEC-039 | §3.11 (genre `View`, lu à la composition) |
| Fenêtres détachables, une échelle et un rythme par fenêtre | étude éditeur §2.2 (1), (4) ; T-EDI-6 | §3.1 (une racine par fenêtre, un seul monde d'interface) |
| Milliers de lignes, ne dessiner que ce qui se voit | étude éditeur §2.2 (2) ; charte §3.4, Q-10 | §3.15.1 |
| Glisser-déposer entre fenêtres, formats du système | étude éditeur §2.2 (3) ; charte §5.5, Q-20 | §3.15.4 |
| Un seul composant de graphe, un seul de courbes, ne dessinant que ce qui se voit | étude éditeur §2.11, §2.12 ; T-EDI-9 | §3.15.2 (la surface libre commune ; les composants : `editeur.md`) |
| Bulle sur un contrôle grisé, survol gardé | charte §3.1 règle 9, Q-21, EX-19 | §3.5 : l'état « refusé avec sa raison » est une donnée de l'élément, distinct de « inerte » |
| Icônes nettes, teintes par état et par domaine, cinq tailles | charte §2.9, Q-9 | §3.8 (les icônes sont des glyphes de notre jeu d'icônes, mêmes deux chemins) |
| Écritures de droite à gauche, saisie composée, polices de repli | charte Q-13, Q-14 | §3.8, §3.15.3 |
| Clés de texte, pluriels, pseudo-langue, aucun texte en dur | charte Q-15, EX-29 | §3.8 (messages) ; `scene.md` refuse déjà une chaîne littérale dans un champ `text_key` |
| Jetons et contrastes testés, aucune couleur hors table | charte Q-26, EX-2 | §3.9 (jetons = réglages) ; essai `theme_contrasts_meet_minimums` |
| Page zoomable de l'éditeur d'interface de jeu avec le même solveur | charte Q-23 | §3.15.2 (une surface libre peut porter une racine d'interface entière, mise en page par le même solveur) |
| Pas de fusion des gestes ici | charte Q-19 | `commandes.md` (une commande `edit` déclarée `gesture = "drag"`, son argument `phase` ; `gesture.open`, `gesture.close`) ; ce design émet le début, les mises à jour et la fin (§3.5) |
| Le presse-papiers, la saisie par champ, les faits d'accessibilité, la zone sûre, l'écran de calibration du blanc, le menu de remappage, trois lots de plateforme | `presentation.md` §13.6 | §3.7, §3.17, §14 (lots `ui-plateforme-*`, `ui-ecrans-moteur`) |

### `editeur.md` (spec) §17 : l'éditeur comme application de bureau

La section 17 de la spec éditeur (ajoutée le 2026-11-30, après DEC-275) dit ce que fait l'éditeur
d'Unreal pour ses fenêtres. Ses exigences se partagent entre trois designs : **ce socle** (la forme
de ce qui s'ouvre, la règle par racine, les zones de l'en-tête, l'origine d'une entrée), **la couche
du système** (`presentation.md` : ouvrir les fenêtres, les menus, les alertes, les notifications, le
glisser-déposer du système, plateforme par plateforme ; demandes 26 et 27 du §13.5) et **`editeur.md`**
(la disposition, les fenêtres que l'éditeur ouvre, leur mémoire).

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `EX-15` en-tête, boutons, déplacement, redimensionnement, double clic, clic droit, bords : ceux du système, identiques d'une fenêtre à l'autre | §3.15.6 (« L'en-tête des fenêtres de l'éditeur ») : une seule écriture de l'en-tête pour toutes les fenêtres (le composé de `editeur.md`), zones déclarées par `Interaction.window_part`, carte publiée par l'interface ; ce que le système fait de ces zones : `presentation.md` 14.3 |
| `EX-16` le système apprend la zone sous le pointeur, garde le déplacement, le redimensionnement, le double clic, le menu système, l'ancrage de bord et l'ancrage au survol du bouton agrandir | l'interface publie la carte des zones de chaque fenêtre (`WindowPartMap`, §3.15.6) à chaque mise en page qui la change ; la couche du système la sert au système (`presentation.md` 14.3) ; « agrandir » y est déclaré comme tel, ce qui garde le menu d'ancrage de Windows 11 |
| `EX-17` menu de l'application du système sur chaque plateforme | §3.15.6, demande 23 ; sa place sous Windows et Linux avec un en-tête à nous : question 13 de `presentation.md` |
| `EX-18` règle explicite et réglable « fenêtre du système ou couche », cas du plein écran et de la réalité virtuelle | §3.15.5 : `raised_host` par racine (éditeur `system`, jeu `layer`), lisible par `ui.root.get` ; `ui.raised.game_host` pour un jeu en fenêtre (défaut retenu, question 18) |
| `EX-19` pas de focus du clavier sauf demande ; fermeture sur Échap, perte de focus, perte d'activation, ouverture d'une boîte du système ; placement dans la zone de travail de l'écran de l'ancre, bascule de côté | §3.15.5 (`RaisedKeys`, `CloseRules` et la règle de la chaîne, placement par `place_raised`) ; ce que le système dit (perte d'activation, zone de travail) : `presentation.md` 14.5, 14.6 |
| `EX-20` alertes, boîtes de fichiers, notifications du système, avec un repli défini ; une notification ne dépend pas de la fenêtre demandeuse | §3.15.5 (alerte : celle du système, repli notre dialogue dans une fenêtre `Dialog` ; notification : celle du système, repli la ligne d'état), §3.15.7 ; `presentation.md` 14.6 |
| `EX-21` une modale n'arrête ni le moteur ni le rendu des autres fenêtres | §3.15.5 (« La modalité ») : modalité du système, aucune boucle imbriquée, l'étape continue ; essai `modal_keeps_engine_and_other_windows_running` |
| `EX-22` position, taille, état et écran de chaque fenêtre enregistrés et restaurés | `editeur.md` (la disposition) et `presentation.md` (l'identité d'un écran) ; ce socle n'enregistre rien |
| `EX-23` l'échelle d'une fenêtre suit son écran ; un surgissant tient compte de l'écran où il s'ouvre | §3.2 : une racine par fenêtre, son échelle lue de son écran ; une fenêtre de ce qui s'ouvre est une racine, avec l'échelle de **son** écran |
| `EX-24` toutes les valeurs de la section 17 en réglages | §9 « Réglages » : `ui.raised.*`, `ui.metric.*.title_bar` (hauteur de notre en-tête), `ui.tooltip.*`, `ui.notice.*` ; tolérance des bords et tailles minimales de fenêtre : `presentation.md` et `editeur.md` |
| `EX-25` comportement de fenêtre pilotable | §9 : `ui.raised.*`, `ui.notice.*`, `ui.menu.open` ; ouvrir, placer, lister les fenêtres, lire et annuler une alerte, ouvrir une boîte de fichiers : `window.*` et `system_ui.*` de `presentation.md` |
| `EX-26` Wayland sans placement absolu, ou le dire | §3.15.5 : une surface s'ouvre par une **ancre et des côtés préférés**, jamais par une position absolue ; sous Wayland natif, la voie suit la question 16 de `presentation.md`, et ce qui ne s'ouvre pas est dit, jamais dessiné flottant |
| `Q-16` à `Q-17` (en-tête dessiné, menu natif sous Windows et Linux) | la part de ce socle : §3.15.6 ; le reste est la couche du système, posé par `presentation.md` à son mainteneur |
| `Q-18` coût d'une fenêtre par ouverture | §3.15.5 « La réserve » : la réserve de `presentation.md` 14.5 (rien de créé à l'ouverture après l'échauffement, une fenêtre cachée ne présente rien, mémoire bornée par `system_ui.popup.pool_bytes`) ; côté interface, la racine vit avec sa fenêtre et rien n'est alloué à la seconde ouverture |
| `Q-19` règle dans un jeu en plein écran, sur un seul écran, en réalité virtuelle | §3.15.5 « La règle par racine » : couche de l'image ; en réalité virtuelle, la couche du panneau (P6b) |
| `Q-20` modale sans arrêter le moteur | §3.15.5 « La modalité » |
| `Q-21`, `Q-22` fenêtres flottantes sous Wayland, identité d'un écran | `presentation.md` et `editeur.md` |
| `Q-23` notifications du système, repli, ce qui reste de la pile d'avis | §3.15.5 « Les notifications » : plus aucune pile dessinée dans l'éditeur ; la ligne d'état garde le dernier avis |
| `Q-24` glisser vers l'extérieur, retour du système pendant un glisser interne | §3.15.4 : le glisser-déposer du système (question 11) |
| `Q-25` fenêtre à cheval sur deux écrans | §3.2 (une échelle par racine, celle de l'écran que le système donne à la fenêtre) ; le choix de cet écran est à `presentation.md` |

| Défaut de la spec éditeur | Réponse de ce design |
|---------------------------|----------------------|
| `EDT-F18` en-tête, boutons et menu redessinés alors que le système les offre | l'en-tête reste à nous par DEC-275, mais le système fait tout ce qu'il sait faire de ses zones (`presentation.md` 14.3) et ses propres boutons sont gardés là où il les pose (sous Windows et Linux, selon sa question 12) ; le menu est celui du système (DEC-272 ; sa place sous Windows et Linux : sa question 13) |
| `EDT-F19` trois façons de déplacer selon le système | une seule déclaration (`Interaction.window_part`), publiée dans une carte ; chaque système la lit à sa façon, au moment du clic, jamais en réglant un état à chaque mouvement (`presentation.md` 14.3) |
| `EDT-F21` une fenêtre créée à chaque ouverture | la réserve (§3.15.5) |
| `EDT-F22` avis sans lien avec le système | notifications du système (§3.15.5) |
| `EDT-F24` la modale arrête le moteur | modalité du système, sans boucle imbriquée (§3.15.5) |
| `EDT-F28` valeurs figées | toutes en réglages (§9) |
| `EDT-F31` pas de glisser vers l'extérieur | glisser-déposer du système (§3.15.4, question 11) |
| `EDT-F32` la règle fenêtre ou couche ne se règle pas | `ui.raised.host` par racine (§3.15.5) |
| `EDT-F20`, `EDT-F23`, `EDT-F25` à `EDT-F27`, `EDT-F29`, `EDT-F30` | couche du système (`presentation.md`) ou disposition (`editeur.md`) ; les libellés d'une alerte du système viennent de nos messages, dans la langue de l'éditeur (§3.15.5), contre `EDT-F30` |

## 3. Architecture

### 3.1 Vue d'ensemble

```
   producteurs d'entrées (presentation.md §3.9)          documents d'écran (scene.md §3.22.2)
   winit, entrées brutes, GameController, injection       réglages, événements de commandes,
        │  passage de routage (§3.7), lot court            lignes changées du monde publié
        │  ├─ vers la boîte d'arrivée ───────┐                     │ abonnements (§3.4)
        │  └─ vers l'anneau routé (frontière du pas)               │
        ▼                                     ▼                     ▼
   ┌────────────── étape « interface » (frame.md §3.17 point 2), sur les workers de l'image ──────────────┐
   │ monde d'interface (un par hôte, hors de la photo) : racines (une par fenêtre, par joueur, par panneau │
   │ du monde), éléments (lien ordonné de ecs.md), aspects sales, état des composants                     │
   │ 1 événements → composants → intentions → commandes      4 texte : cache par contenu ; manque → tâche │
   │ 2 abonnements → propriétés                               5 mise en page (Taffy), jusqu'aux murs       │
   │ 3 ouvertures et fermetures d'écrans, rangées recyclées   6 grille de choix publiée ; sens (a11y)      │
   │ 7 peinture des éléments « dessin sale » → plages d'instances ; régions abîmées                       │
   └──────────────────────────────────────┬───────────────────────────────────────────────────────────────┘
                                          ▼ (rien si aucun aspect n'est sale)
   ┌──────────── t3dd_ui_draw, préparation du rendu et carte ────────────┐       sans carte graphique :
   │ plages d'instances envoyées (RangeBuffer) ; atlas ; courbes         │       dessin de référence sur
   │ tuiles abîmées retracées (une passe par page touchée)               │       le processeur (essais,
   │ liste de composition : vues 3D, tuiles, couche vivante → passe     │       captures, CI)
   │ finale (presentation.md §3.13, chemin compose), au blanc de papier │
   └─────────────────────────────────────────────────────────────────────┘
```

**Les crates** (toutes en couche 4, sans cycle ; D14 : petites, une responsabilité chacune) :

| Crate | Module (`core.md`) | Rôle | Dépend de |
|-------|--------------------|------|-----------|
| `t3dd_ui` | `ui` | monde d'interface, éléments, contrat de composant et registre, écrans, abonnements, aspects, mise en page (adaptateur Taffy), entrées et focus (le routeur des entrées, réalisation d'`InputRouter`, §3.21), origine des entrées, ce qui s'ouvre par-dessus le contenu (la forme unique et ses deux hôtes, §3.15.5), zones d'en-tête de fenêtre, rangées virtuelles, surface libre, édition de texte, glisser-déposer, animations, peinture en instances, tuiles côté processeur, dessin de référence, commandes et réglages `ui.*` | `t3dd_ui_text`, `t3dd_ecs`, `t3dd_reflect`, `t3dd_scene`, `t3dd_frame`, `t3dd_command`, `t3dd_settings`, `t3dd_tasks`, `t3dd_input`, `t3dd_platform`, `t3dd_present` (la liste de composition que remplit le dessinateur de référence, §3.21), `t3dd_math`, `t3dd_collections`, `t3dd_alloc`, `t3dd_module` ; `taffy` (toutes plus bas que lui, ou de sa couche) |
| `t3dd_ui_macros` | — | la dérivation `#[derive(Control)]` qui écrit la table de fonctions d'un composant (§3.5) | `syn`, `quote` (déjà au plan des crates de macros) |
| `t3dd_ui_text` | `ui_text` | polices (système et livrées), repli par écriture, formage et mise en lignes (Parley), cache par contenu, tâches de formage, mesure, tracé des glyphes calés sur la grille, extraction des contours, messages (clés, pluriels), pseudo-langue | `parley` (avec `fontique`, `harfrust`, `skrifa`, ICU4X), `t3dd_tasks`, `t3dd_settings`, `t3dd_collections` |
| `t3dd_ui_draw` | `ui` (sa partie carte) | instances sur la carte, atlas en pages, courbes des glyphes (méthode Slug), tuiles, couche vivante, remplissage de la liste de composition déclarée par `t3dd_present` (§3.21), palette des jetons, shaders | `t3dd_ui`, `t3dd_gpu`, `t3dd_shader`, `t3dd_present` |
| `t3dd_ui_access` | `ui_access` | arbre accessible à la demande (AccessKit), adaptateurs du système, actions d'assistance traduites en commandes `ui.*`, réglages `ui_access.*`, contrôle des minimums | `t3dd_ui`, `accesskit`, `accesskit_winit`, `t3dd_platform` |
| `t3dd_ui_debug` | `ui_debug` | le petit mode immédiat de débogage (compteurs, courbes) et les vues de diagnostic (régions abîmées, tuiles, couche vivante, murs) | `t3dd_ui` |
| `t3dd_ui_vector` (P8) | `ui_vector` | Vello pour les panneaux vectoriels lourds de l'éditeur et les captures, jamais sur le chemin du jeu (T-UI-6) | plus tard |

`t3dd_ui` ne nomme aucun type de la carte graphique : il écrit des **enregistrements d'instance**
(§3.10) dans des tableaux à lui ; `t3dd_ui_draw` les porte sur la carte et s'inscrit auprès du
module `ui` par un trait objet (`UiDrawer`, §4) à l'installation. Sans carte (hôte sans fenêtre
et sans appareil), le **dessinateur de référence** de `t3dd_ui` sert (§3.10).

### 3.2 Le modèle : monde d'interface, racines, éléments, écrans

**Un monde d'interface par hôte**, à part du monde simulé (`frame.md` §3.17 point 2 : « un monde à
part, hors de la photo ») : ni prédit, ni répliqué, ni rembobiné ; la dérivation refuse `predicted`
sur un type du module `ui` (`ecs.md` §3.22.3). Un seul monde pour toutes les fenêtres : un glisser
d'une fenêtre à l'autre, un focus qui passe d'une fenêtre détachée à la principale, ne traversent
aucune frontière de monde.

**Une racine** (`UiRoot`) est un arbre complet avec sa surface de sortie : une fenêtre du système
(une par fenêtre : la principale, une fenêtre détachée, une fenêtre de réglages ou un dialogue, et
**chaque fenêtre de ce qui s'ouvre par-dessus le contenu** dans l'éditeur, §3.15.5), la part d'écran
d'un joueur en écran partagé, un panneau placé dans le monde (P6b), une capture hors écran. Une
racine ouverte pour une liste ou un menu est une racine comme une autre : sa mise en page, sa grille de
choix, ses tuiles, sa liste de composition ; elle a seulement une **racine propriétaire** (celle de
l'élément qui l'a ouverte), qui lui donne son thème, sa langue et son joueur. Une racine porte ses **entrées de mise en page** :
taille en pixels physiques, échelle (pixels par point, lue de l'écran de la fenêtre, `presentation.md`
§3.8), zone sûre, direction d'écriture, langue, densité, thème. Chacune est une valeur de la racine :
la changer ne salit que ce qui en dépend (EX-10). Chacune peut être posée par commande par-dessus
la valeur de la plateforme (`ui.root.set`, §9), pour simuler une zone sûre ou une échelle sans
changer d'écran.

**L'échelle d'une racine : la densité de l'écran, puis une règle selon la taille** (EX-10, spec §13
« Mise à l'échelle »). L'échelle effective, en pixels par point, est le produit de trois facteurs,
calculé **seulement quand une entrée change** (taille, écran, réglage), jamais à chaque image
(contre CL-18) :

1. la **densité** de l'écran de la fenêtre (`presentation.md` §3.8) ;
2. le **facteur de taille**, selon la règle de la racine (`ui.scale.rule`) : `density` (aucun : l'éditeur,
   et toute fenêtre d'outil, dont la taille des choses ne dépend que de la densité, comme une
   application du système) ; `shorter_side` (le plus petit côté de la racine, en points, divisé par
   celui de la **taille de référence** `ui.scale.reference_w` × `ui.scale.reference_h`) ; `width`,
   `height` (un seul côté) ; `fit` (le plus petit des deux rapports : tout l'écran de référence tient) ;
   `fill` (le plus grand) ; `steps` (une table de paliers en données, taille de racine → facteur, avec
   interpolation linéaire entre deux paliers, pour qui veut une courbe) ; le facteur est borné par
   `ui.scale.min` et `ui.scale.max` ;
3. l'**échelle de texte de la personne** (`ui_access.text_scale_permille`), qui ne multiplie que les
   tailles de texte et ce qui en dépend, jamais les marges fixes.

Le défaut d'une racine de **jeu** est `shorter_side` sur une référence de 1 920 × 1 080 points (la
résolution à laquelle XAG 101 donne ses tailles minimales de texte, étude §2.8) ; celui de l'éditeur
est `density`. Un jeu en 4K sur une console à densité 1 a donc une interface deux fois plus grande
qu'en 1080p, et un HUD de téléphone reste lisible. **Mieux que la règle d'un seul facteur** : quand
`ui.scale.snap_steps` vaut plus de 0, l'échelle effective est arrondie au plus proche multiple de
1 / `ui.scale.snap_steps`, pour que les traits d'un pixel et le texte de l'atlas calé restent sur la
grille de pixels (un texte plus net, C-11) ; le changement d'échelle est une entrée de racine comme
une autre : il salit la mise en page des racines, étalée sur plusieurs images (§3.3), et ne reconstruit
aucun écran (EX-10). Une racine par joueur en écran partagé a sa propre taille, donc son propre
facteur.

**Un élément** est une entité du monde d'interface, reliée à son parent par le **lien ordonné** de
`ecs.md` §3.22.3 (l'ordre des frères est celui du lien ; l'index inverse donne les enfants sans
parcours). Ses données sont des composants de l'ECS, en colonnes :

| Composant de l'ECS | Ce qu'il porte | Aspect qu'il pose |
|--------------------|----------------|-------------------|
| `ElementKey` | identité stable dans son écran (`scene.md` §3.22.2), qui donne le **chemin stable** `<écran>/<id>/…` des commandes `ui.*` | — |
| `ControlOf` | le genre du composant (§3.5) et son rôle | — |
| `LayoutRules` | les règles de place (§3.6), en types à nous | mise en page |
| `StyleRefs` | jetons de couleur, de forme, de texte (§3.9) ; états (survol, appui, refusé, choisi) | style |
| `TextBlock` | clé de texte ou texte de données, style de texte, retour à la ligne, coupe | texte |
| `Placed` | rectangle calculé, dans l'espace de la racine (points et pixels), découpe héritée | (écrit par la mise en page) |
| `PaintRange` | la plage de ses enregistrements d'instance, sa couche, sa boîte englobante | (écrit par la peinture) |
| `Interaction` | prend le pointeur, sensible au pointeur (survol, bulle, curseur), demande des mouvements (`moves`, §3.7), propriétaire des entrées d'une vue (`input_owner`), prend le focus, portée de focus et table des touches qu'elle prend, arêtes de navigation, curseur, raccourcis locaux (refusés sur un genre primitif, §3.5), zone de dépôt, **zone de fenêtre** (`window_part` : aucune, zone que l'on tire, bouton réduire, agrandir ou fermer, menu de fenêtre ; §3.15.6), **réservé à une personne** (`person_only` : n'accepte qu'une entrée d'origine personne, §3.7) | choix |
| `Semantics` | rôle, nom (clé de texte), état, valeur, actions offertes (T-UI-7) | sens |
| `Availability` | `Live`, `Refused { reason }` (grisé, la bulle dit pourquoi, charte règle 9), `Inert` (sans aucune réponse) | style, sens |
| état du composant | le type d'état que le composant déclare (§3.5) | selon le composant |

**Un écran est un document** (`scene.md` §3.22.2) : arbre d'éléments à identités stables, textes par
clés (une chaîne littérale est refusée à l'ouverture), règles et jetons par valeurs. Ouvrir un écran,
c'est **projeter** son document compilé en **un** lot de création (`ecs.md` §3.8, EX-8) : aucune
duplication d'objets, aucune recherche de champ par nom ; le fermer est **une** destruction de sa
racine, propagée à l'arbre au même point d'application. Le modèle compilé d'un écran (le document
converti en colonnes prêtes à copier) se garde par empreinte du document : rouvrir un écran ne
recompile rien.

**Un panneau de l'éditeur** est aussi un document d'écran (ou un modèle écrit en Rust par un
constructeur, §4 `UiBuilder`, qui rend la même chose) : les deux voies donnent le même lot de
création. La disposition, les panneaux ancrables et leurs points d'accroche sont à `editeur.md`.

### 3.3 Les aspects sales, et la règle « rien n'est recalculé »

Un **aspect** est un composant de l'ECS à lui (`ecs.md` §3.22.3 : « la version par type et les
marques de ligne sont alors les drapeaux sales par aspect, sans rien de plus ») : style, mise en
page, texte, dessin, sens, choix. Écrire une propriété marque la ligne de son aspect ; chaque
système de l'étape (§5) ne lit **que** les lignes marquées depuis sa dernière version
(`World::changed_rows`). Les règles de propagation, toutes locales :

| Ce qui change | Ce qui est sali | Jusqu'où |
|---------------|-----------------|----------|
| une couleur, un état de survol ou d'appui, une opacité | le dessin de l'élément | lui seul ; jamais sa mise en page (contre CL-2 : un survol ne remesure rien, les états ne changent pas les marges, règle imposée aux styles, §3.9) |
| un texte, une clé, la langue | le texte de l'élément | son formage (tâche, §3.8) ; sa mise en page seulement si la taille formée change |
| une règle de place, une taille de contenu | la mise en page de l'élément | ses ancêtres jusqu'au premier **mur** (§3.6), et ses frères dans le même conteneur |
| un rectangle placé | le dessin, le choix, le sens de l'élément et de ses descendants déplacés | leurs plages d'instances, la grille de choix, l'arbre accessible s'il est construit |
| le thème, l'accent | la palette (§3.9) | une écriture de palette et le retracé des tuiles ; aucun élément relu |
| la densité, l'échelle du texte | la mise en page des racines | étalée sur plusieurs images (étude §2.12, niveau 5) |

**La fin d'une étape** (INV-5 de la spec). Les sous-étapes tournent une fois chacune, dans l'ordre du
§5 ; un aspect sali **après** la sous-étape qui le lit (un rappel de composant qui change un style
pendant la peinture, une forme arrivée pendant la mise en page) n'est pas repris dans la même étape :
il attend l'étape suivante, et une image est demandée pour elle. L'étape ne boucle jamais jusqu'à
stabilité ; ce qui se salit en chaîne avance d'une image à la fois, et se compte
(`ui.stats.late_dirty`). Essai `dirty_after_its_substep_waits_next_image`.

Il n'y a **aucun** autre mécanisme de réduction du travail : ni mode global, ni boîte locale, ni
volatilité, ni second chemin de texte « simple » (contre `GUI-F14`). Un composant animé n'est pas
« volatil » : son animation est évaluée dans le shader (§3.10), le processeur ne travaille qu'au
début et à la fin.

### 3.4 Les abonnements : la liaison sans sondage

Une **alimentation** (`Feed`) relie une **source** à une propriété d'un élément :

| Source | Comment le changement arrive | Coût sans changement |
|--------|------------------------------|----------------------|
| un champ d'un composant d'une entité d'un monde **publié** (le monde simulé tel que la piste le publie, en lecture seule, `frame.md` §3.9 ; l'état prédit marqué comme tel, étude §2.12) | `changed_rows(type, version)` sur la copie publiée ; seules les lignes qui ont une alimentation sont lues (index par type, `ecs.md` §3.22.3) | zéro lecture |
| un réglage | l'événement `setting.changed` (`commandes.md` §3.11), émis seulement si la valeur effective change | zéro lecture |
| un document (scène, écran, matière…) | les événements d'édition du document (`scene.md`) | zéro lecture |
| le résultat d'une requête de commande (une liste d'entités, un état de module) | l'abonnement à un sujet d'événements (PIL-12), puis la requête rejouée **à l'événement seulement** | zéro lecture |
| l'horloge de l'interface (un compte à rebours) | une demande d'image datée (`request_at`, `frame.md` amendement 22 point 10) | aucune image avant l'heure |

Une alimentation compare la valeur lue à sa dernière copie et ne salit l'élément que si elle
diffère. **Jamais** une propriété n'est lue chaque image pour savoir si elle a changé (contre
`GUI-F5`, `CL-5`, `CL-6`). La liaison typée avec l'état d'un jeu (barre de vie, munitions), et sa
forme dans le code de jeu, sont à P6b et P7 (`code-de-jeu.md`) : ce design en fixe la mécanique.

### 3.5 Le contrat d'un composant (DEC-265)

Un **composant** est un genre d'élément interactif ou visible écrit **une fois** : un champ de
texte, un champ numérique, un interrupteur, une ligne d'arbre, une liste, un menu. Dans le code, un
composant s'appelle un **contrôle** (`Control`), pour ne pas le confondre avec un composant de l'ECS.
Le contrat reprend la forme que l'aperçu a éprouvée (son en-tête : « `event` rend une intention,
`draw` dessine, l'état vit dans le composant »), en la rendant retenue, mise en page par le moteur
et dessinée par la carte.

**Ce qu'un composant déclare** (une table statique de fonctions, `ControlSpec`, écrite par la
dérivation `#[derive(Control)]` de `t3dd_ui_macros` : aucun générique public entre crates, D14) :

| Partie | Ce qu'elle reçoit | Ce qu'elle rend | Quand elle tourne |
|--------|-------------------|-----------------|-------------------|
| `kind` et `role` | — | un nom stable (`number_field`) et un **rôle** (`field.number`) ; **chaque rôle de la liste fermée déclare son nœud accessible** (son rôle d'accessibilité, son nom, son état), que l'arbre du §3.17 reprend sans rien d'écrit par le composant : aucun élément n'est oublié (spec §17.7, GUI-F44 ; essai `every_role_declares_semantics`) | une fois, à l'inscription |
| `shape` | — | `Leaf` (il peint) ou `Composite` (il assemble d'autres composants et ne peint rien de lui-même) | une fois |
| état | — | un type d'état, composant de l'ECS sur l'élément (sa valeur, son brouillon, son curseur, son survol) ; jamais de `Rc`, jamais d'`Arc`, des poignées seulement (D1) | créé avec l'élément, en mémoire réservée |
| `measure` (feuille) | les contraintes de la mise en page, ses données, le service de texte | sa taille de contenu | quand son aspect mise en page ou texte est sale |
| `paint` (feuille) | son état, son rectangle placé, ses jetons résolus, un **`Painter`** | des enregistrements d'instance (§3.10) | quand son aspect dessin est sale |
| `compose` (composé) | ses données, un **`Composer`** | ses enfants, par genres de composants inscrits | à la création, et quand ses données structurelles changent |
| `event` | un événement d'interface (§3.7), son état, son rectangle | une **intention** (`Intent`) | à chaque événement routé vers lui |
| `semantics` | son état | rôle, nom, valeur, actions (§3.17) | quand son aspect sens est sale et qu'un client d'assistance est branché |
| `apply` | une valeur venue d'une commande (annuler, rétablir, `ui.element.set`, une alimentation) | — (son état change, ses aspects se salissent) | à l'application |

**L'intention et la commande.** Le composant ne connaît pas la commande : il rend une intention
générique (`Changed`, `Committed`, `Cancelled`, `Pressed`, `Toggled`, `Chosen`, `Opened`,
`Closed`, `Scrolled`, `Edited`, `Submitted`, `Reverted`, `Copy`, `Cut`, `Paste`, `DragStarted`,
`Dropped`) ou une intention propre, numérotée dans sa table. **L'élément** porte, en données, ce que
chaque intention devient : une `CommandRef` (`commandes.md` §3.10 : une constante générée, forcément
inscrite) et un gabarit d'arguments. Un geste continu (glisser un nombre, déplacer un nœud) émet le
début, les mises à jour et la fin d'un **geste** que `commandes.md` fusionne en un pas d'annulation
(charte §5.6, Q-19) : c'est le mécanisme de `commandes.md` (une commande `edit` déclarée
`gesture = "drag"`, son argument `phase` ouvrant, nourrissant et fermant le geste ; `gesture.open` et
`gesture.close` pour un geste fait de plusieurs commandes). L'interface n'a pas d'autre voie
d'écriture (PIL-3). **Ce que le rôle dit de la main** (DEC-279, §3.7) : chaque rôle de la liste fermée
déclare, dans sa `ControlSpec`, sa `HandDeclaration` : s'il peut changer la main (`changes_hand`, vrai
par défaut dès qu'une de ses intentions joue une commande non marquée `hand_neutral`, ouvre, ferme,
montre ou cache quelque chose), les entrées qui l'activent (`activates_on`), et, pour un rôle qui ouvre
une surface, si cette surface peut refuser de se fermer (`may_refuse_close`) ; l'inscription refuse un
rôle dont la déclaration contredit ses intentions (essai `role_hand_declaration_matches_its_intents`).

**La marque avant d'agir** (DEC-270, DEC-274 ; `commandes.md` amendement 43, points 67 et 69). Le
contrôle qui lance une commande lit sa déclaration (`way_back`) dans le registre, comme il lit sa
disponibilité : une commande marquée « ne peut pas être annulée » le montre **avant** d'agir, sur le
contrôle même (son libellé porte la marque, sa bulle dit la raison ; une rangée de menu dessiné ou
natif de même), et le résultat le redit après. Une commande qui fait perdre le travail d'une personne
(`loses_work`) ouvre d'abord la **boîte de confirmation** de `commandes.md` §3.9.2. Dans l'éditeur,
c'est **l'alerte du système** (DEC-275, ligne 1), et là où le système n'en a pas, une fenêtre modale du
système avec notre contenu (§3.15.5) ; dans un jeu, une couche modale de son image. Seule une personne
l'approuve, sur le moment : jamais un agent, jamais un accord donné à l'avance (DEC-274). Ce qui tient
cette promesse, chemin d'entrée par chemin d'entrée, est au §3.7 (« L'origine d'une entrée, et l'accord
d'une personne »). Le libellé de la marque est une clé de texte, traduite dans les quinze langues.
Essais `no_way_back_mark_shown_before_acting`, `simulated_input_cannot_approve`.

**Composer, jamais redessiner.** Un composant composé (une ligne de propriété, un champ vecteur fait
de trois champs numériques, un panneau) reçoit un `Composer`, qui ne sait que créer des enfants
**par genre inscrit** et poser leurs règles, jetons, textes, alimentations et intentions. Il n'a pas
de `Painter`. Un panneau de l'éditeur est un composé, ou un document d'écran : **il ne peut donc pas
dessiner un champ à la main**, faute de l'outil qui dessine.

**Comment le design impose « une seule écriture par sorte ».** Neuf voies permettraient d'écrire une
seconde fois un champ, un bouton, une liste ou une ligne ; chacune est fermée par le code ou par un
contrôle qui fait échouer `tools/check.sh`, et chacune a son essai :

| Voie ouverte | Ce qui la ferme | Essai |
|--------------|-----------------|-------|
| deux genres pour un même rôle, ou un même rôle sous un autre nom (`editor.number_input` à côté de `field.number`) | **une liste fermée des rôles**, déclarée dans un seul fichier (`crates/t3dd_ui/src/control/roles.rs`, une énumération) : `field.text`, `field.number`, `field.vector`, `field.color`, `field.file`, `field.key_capture`, `button`, `button.tool`, `toggle`, `choice.list`, `choice.segmented`, `choice.menu_button`, `choice.combo`, `list.row`, `tree.row`, `table`, `table.head`, `menu`, `tooltip`, `dialog`, `alert`, `notice`, `window.header` (l'en-tête de toute fenêtre de l'éditeur, une seule écriture), `window.button` (un bouton de fenêtre, là où le système ne le pose pas, §3.15.6), `tabs`, `nav.pages`, `section`, `slider`, `slider.span`, `scroll`, `sash`, `progress`, `chip`, `crumbs`, `text.multiline`, `surface.curve`, `surface.graph`, `surface.timeline`, `view`, et les genres primitifs (`text.label`, `box`, `image`, `icon`, `rule`, `spacer`) ; le registre refuse un rôle hors de la liste (`ui.control_role_unknown`) et un second genre sur un rôle pris (`ui.control_role_taken`, avec les deux genres) ; un rôle neuf s'ajoute à cette liste par un amendement de ce design ou de `editeur.md`, donc par une relecture ; une **variante** (un champ de recherche, un nombre à bande d'axe) est un paramètre déclaré du genre (`ControlSpec::variants`), jamais un rôle | `control_role_unknown_refused`, `control_role_taken_refused` |
| une feuille (`Leaf`, qui peint) écrite hors de la crate des composants : dans `t3dd_editor/src/widgets/`, dans un panneau, n'importe où | le contrôle `dev.ui.single_writing` (étape de `tools/check.sh`, lot `ui-modele`) liste toutes les dérivations `Control` du dépôt et **refuse tout `Leaf` hors de deux crates** : `t3dd_ui` (ses genres primitifs et les feuilles des mécanismes du §3.15) et la crate des composants (question 5) ; la liste de ces crates est un seul fichier, lu par le contrôle (`tools/ui-leaf-crates.txt`) ; pour un projet de jeu, l'outil du projet (`project.module.check`) applique la même règle à ses crates, qui ne peuvent inscrire que des rôles `game.*` | `dev.ui.single_writing` échoue sur un `Leaf` d'essai posé dans `t3dd_editor` |
| une ligne ajoutée à `tools/ui-leaf-crates.txt`, qui ouvrirait le dessin à une crate de plus | le fichier ne change **que par un amendement validé** de ce design ou de `editeur.md`, et seul l'agent qui conduit le chantier l'écrit, comme `tools/frontieres-autorisees.txt` (DEC-086) ; chaque ligne porte trois colonnes : la crate, le design, et le repère de l'amendement (ou du paragraphe) qui l'autorise ; `dev.ui.single_writing` lit le design nommé, refuse une ligne dont le repère n'y est pas, ou dont le design ou l'amendement n'est pas marqué validé (`ui.leaf_crate_unapproved`) ; les deux premières lignes (`t3dd_ui` et la crate des composants) renvoient à ce paragraphe | `leaf_crate_line_without_amendment_refused` |
| un genre de jeu (`game.*`, inscrit par une crate d'un projet ou d'une extension d'éditeur, T-EDI-18) employé dans un panneau de l'éditeur comme un second champ | un document d'écran de l'éditeur (but `editor_panel`) et un composé dont l'origine est une crate du moteur refusent un genre `game.*` à la compilation et dans `Composer::child` (`ui.game_kind_in_editor`) ; une extension d'éditeur se sert des genres inscrits du moteur, ou demande un composant | `editor_panel_refuses_game_kind` |
| des raccourcis locaux posés sur un genre primitif (une boîte qui répond à Entrée), qui en feraient un bouton au clavier sans intention déclarée | `Interaction.shortcuts` est refusé sur un genre primitif, à la compilation d'un écran et dans `Composer` (`ui.shortcut_on_primitive`) ; un raccourci local ne vise que les intentions que le genre déclare | `primitive_kinds_take_no_shortcut` |
| le préfixe `game.<nom>` pris par une crate du moteur | la dérivation inscrit l'origine du genre (le nom de sa crate, `ControlSpec::origin`) ; le registre refuse `game.*` à un genre venu d'une crate du moteur (préfixe `t3dd_`), et refuse à un genre de jeu tout rôle qui n'est pas `game.*` (`ui.control_role_reserved`) | `game_role_refused_to_engine_crate` |
| un faux bouton ou un faux champ assemblé de primitives (une boîte et un libellé auxquels on lie `Pressed` ou `Changed`), par un composé ou par un document d'écran | les **genres primitifs ne rendent aucune intention** (leur table d'intentions est vide) ; `Composer::on` et la compilation d'un écran refusent de lier une intention qu'un genre ne déclare pas (`ui.intent_not_declared`) ; un composé ne reçoit jamais le pointeur ni une touche brute : son `event` ne voit que les intentions de ses enfants (le pointeur et les touches ne vont qu'aux feuilles) | `primitive_kinds_bind_no_intent`, `composite_gets_no_raw_pointer` |
| le mode immédiat de débogage employé par l'éditeur pour dessiner à la main | `ui_debug` porte la marque `test` (`core.md`) et sa crate est **interdite** comme dépendance de `t3dd_editor` et de la crate des composants : `dev.crate_graph.check` lit une liste d'arêtes refusées (`tools/crates.tsv`, demande 18 à `core.md`) ; le mode immédiat n'écrit que dans sa couche de débogage, jamais dans une racine d'éditeur | `dev.crate_graph.check` échoue sur une dépendance d'essai |
| les traits d'une surface libre dessinés hors du peintre | la surface libre est une **feuille** de `t3dd_ui` (rôles `surface.*`) : ses traits sont des **données** (`StrokeItem` : genre, points, épaisseur, jeton, motif) que le composant lui donne ; seule sa `paint` les trace, par son `Painter` ; aucune autre fonction ne trace un trait | `surface_strokes_only_through_painter` |

Deux règles de plus : `Painter` n'a pas de constructeur public, l'étape le prête à `paint` d'un genre
`Leaf` inscrit et à lui seul (`painter_only_for_registered_leaves`) ; et chaque intention qu'un élément
déclare résout une commande inscrite (`ui_intents_resolve_commands`, le test de parité de
`commandes.md` §3.10). Un composant qui manque se demande : il ne se réécrit pas dans un panneau.

**Ce qui est permis à un jeu.** Un jeu peut écrire ses propres composants (une mini-carte, une
boussole) : il les inscrit avec un rôle à lui (`game.<nom>`), dans ses crates ; les mêmes règles
valent, contrôlées par l'outil du projet.

### 3.6 La mise en page

**Taffy derrière nos types** (T-UI-2, DEC-192). `LayoutRules` est à nous : direction de pile,
retour à la ligne, grille (lignes, colonnes, aires), écarts, alignements, tailles (`Fixed(points)`,
`Share(‰ du parent)`, `Content`, `Fill`), minimum et maximum, rapport, marges et retraits en
**début, fin, haut, bas** (jamais gauche et droite : l'écriture de droite à gauche retourne la
racine sans toucher aux règles, charte §3.3), ancrage libre (ancre du parent, pivot, décalage :
la notion de l'éditeur web, charte §8.1), superposition, défilement, découpe. Une conversion
sans allocation donne le style de Taffy ; changer de bibliothèque ne toucherait que l'adaptateur
(DEC-102, critère réversible).

**Notre stockage, le cache de Taffy.** Taffy est employé par son interface de bas niveau, sur nos
colonnes : les traits de parcours et de mise en page partielle, et le trait de cache, implémentés
sur le monde d'interface ; chaque élément garde son `Cache` de Taffy dans une colonne à lui ; le calcul
passe par `compute_cached_layout` et les fonctions de flexbox, de grille et de bloc (documentation
de `taffy` 0.16.1, lue le 2026-11-30, §8 « État de l'art »). Aucun arbre tenu par Taffy : pas de
second arbre à garder d'accord.

**Les murs de recalcul.** Un élément dont la taille ne dépend pas de son contenu (taille fixe, part
du parent, remplissage d'un conteneur fixe, défilement) est un **mur** : un changement en dessous ne
remonte pas au-dessus. C'est la règle « on ne remonte au parent que si la taille souhaitée change »
(spec §13), rendue **structurelle** : la remontée s'arrête au mur sans même comparer, et une taille
qui ne change pas arrête la remontée avant lui. Une racine entière ne repasse jamais d'un bloc pour
un changement local (contre CL-1).

**En parallèle, et sous budget.** Les murs salis d'une image sont des tâches indépendantes, réparties
sur les workers de l'image (D2) ; deux racines aussi. L'étape a le budget `frame.ui.budget_permille`
(`frame.md`) ; ce qui ne tient pas est repris en tête de l'étape suivante, l'élément garde son ancien
rectangle, et une image de plus est demandée : **l'étape n'attend jamais** (`frame.ui_over_budget`).
`frame.md` §3.17 point 2 envoie ce reste « en tâches de fond » : pour la mise en page, ce serait un
second écrivain du monde d'interface ; l'écart et la précision demandée sont au §13.1 et au §13.5
(demande 25). Les
rectangles sont arrondis au pixel physique au placement (fonction d'arrondi de Taffy), une fois.

**Le texte dans la mise en page.** La mesure d'un texte vient du cache de formage (§3.8) ; un texte
pas encore formé prend une **taille provisoire** (largeur en caractères moyens de sa police, hauteur
d'une ligne) et sera remesuré quand sa forme arrive : pas d'attente, et un saut de taille d'une image
au plus, dit par `ui.text_late` (compté).

### 3.7 Les entrées, le focus, la navigation

**Le routage des entrées par l'interface, dans un passage court avant chaque pas et chaque image**
(DEC-279 ; demande 1 à `presentation.md`, demande 30 à `frame.md`, §13.5). Le mainteneur a tranché le
2026-11-30, « comme Unreal », contre la recommandation de ce design : **chaque entrée (touche, bouton
de manette, clic, molette, mouvement, toucher, texte) est livrée une par une, dans l'ordre où le
système l'a donnée, à ce qui a la main à cet instant, et c'est l'interface qui le dit.** Les
producteurs (le fil principal de winit, le fil des entrées brutes, les gestionnaires de
GameController, le fil des manettes, l'injection) écrivent leurs enregistrements dans leurs anneaux
comme `presentation.md` le décrit, **sans rien décider**. Un **passage de routage** les lit tous, dans
l'ordre de la fusion de la frontière (heure, producteur, numéro d'ordre), et donne chaque
enregistrement à l'interface ou à l'application d'après **la main du moment**, qu'il tient seul et met
à jour entrée après entrée. Il tourne dans **le lot de routage** (un lot est une exécution du travail
sur les fils de calcul du moteur ; celui-ci n'a qu'une tâche), que le conducteur lance avant le lot de
pas de la piste des entrées et avant le lot d'image, seulement quand une entrée **qui compte** est
arrivée depuis le passage d'avant (« Ce qui ne réveille rien », plus bas), et aussitôt après une
publication de l'étape quand le passage d'avant s'est arrêté (« Qui relance le passage ») (demande 30 à
`frame.md`). L'application reçoit donc ses entrées au pas qui suit, comme sans interface, au prix d'un
passage ; ce qui reste de retard est dit plus bas (« Ce que coûte la voie choisie »). Le contrat est
déclaré par `t3dd_input` (le trait `InputRouter`, couche 2) et réalisé par le module `ui`, qui
l'installe (§3.21 : aucune dépendance vers le haut). **Le mot « porte » ne nomme plus rien de vivant
dans ce design** : il désignait la voie écartée, où chaque producteur décidait seul à l'écriture ; elle
laissait une entrée perdue ou donnée à l'application quand la main changeait sans qu'il le prévoie, et
elle sort de ce design (§11) ; ce qui en restait dans le texte dit désormais « le passage ». Ce que le passage garde de `presentation.md` (`VALIDÉ`) : **EX-14 est tenue
sans exception** ; EX-11 reçoit une exception, acceptée par le mainteneur (DEC-279), dite à sa vraie
taille plus bas :

| Ce que `presentation.md` garantit | Comment cela reste vrai avec le passage de routage |
|-----------------------------------|----------------------------------------|
| un anneau, un écrivain : son producteur (§3.9, `SpscRing`) | inchangé : chaque producteur écrit son anneau comme aujourd'hui ; quand un routeur est installé, le passage de routage en est le **seul lecteur**, à la place de la frontière ; il écrit deux anneaux : l'**anneau routé** de l'application (un `SpscRing` de `input.routed_ring_records`, un écrivain, le passage ; un lecteur, la frontière ; plein, il n'arrête jamais le passage : « Ce qui ne bloque jamais l'interface », plus bas) et, par le routeur de l'interface qu'il appelle sur son worker, la **boîte d'arrivée** de l'interface (un `SpscRing` de `ui.route.inbox_records` entrées, un écrivain, le routeur ; un lecteur, la sous-étape 1 de l'étape) ; l'étape n'écrit jamais dans un anneau de l'application |
| l'ordre des enregistrements, et la fusion de la frontière (heure, producteur, numéro d'ordre) | le passage fusionne par cette même règle ; l'anneau routé et la boîte d'arrivée gardent cet ordre ; la frontière lit l'anneau routé, déjà dans l'ordre ; **une touche et un clic pour l'application gardent leur ordre** (Maj puis un clic arrivent Maj puis le clic, ce que la voie écartée ne garantissait pas) |
| l'injection, à plusieurs écrivains (`BoundedQueue`) | la file d'injection est lue par le passage comme un anneau de plus ; aucune seconde file ; `input.event.simulate` et `ui.input.simulate` suivent donc le chemin d'une entrée réelle (PIL-13) |
| le texte voyage en morceaux dans la charge des enregistrements (`presentation.md` amendement 8, point 5) | un morceau de texte suit son enregistrement là où le passage l'envoie ; aucun anneau de texte de plus |
| un appui donne un front, jamais deux ; aucune touche ne reste enfoncée (EX-3, EX-14) | **un relâché suit son appui** : le passage tient lui seul, sans partage, les **boutons tenus de l'interface** et les **boutons tenus de l'application**, et envoie le relâché d'une touche, d'un bouton ou d'un doigt là où est allé son appui, jamais d'après la main du moment ; une touche appuyée pendant que l'interface la prenait reste à l'interface jusqu'à son relâché : l'application ne la voit jamais, même si un menu se ferme entre-temps (aucune touche qui « fuit » vers l'application quand on valide un dialogue par Entrée). **Une répétition du système suit aussi son appui** (m5) : une touche tenue pour l'application dont le focus passe entre-temps à un champ continue de se répéter pour l'application, jamais dans le champ, qui n'a pas vu l'appui ; la spec ne dit pas ce que fait Unreal de ce cas (§17.1 : « le jeu voit appui puis répétition »), DEC-277 ne tranche donc rien, et la règle est celle du relâché ; essai `key_repeat_follows_its_press` (faute : router la répétition d'après la main du moment) |
| `InputStateBoard` : la lecture du début de l'image et la frontière lisent sans consommer les sommes et les boutons tenus | le tableau gagne, par appareil, les **sommes et les boutons tenus de l'application**, écrits par le seul passage pour ce qu'il lui donne, et les **sommes capturées**, que les producteurs du mouvement relatif et de la molette, et l'injection, avancent eux-mêmes par addition atomique pendant que l'application tient la capture du pointeur (« La capture du pointeur par l'application », plus bas ; qui écrit quoi : §3.22) ; la lecture du début de l'image, la relecture d'avant l'envoi et la resynchronisation de la frontière après débordement lisent les deux sortes de sommes et les ajoutent : chaque mouvement est compté dans l'une **ou** l'autre, jamais les deux (l'enregistrement sommé par son producteur porte la marque « déjà sommé », va toujours à l'application, et le passage ne l'ajoute pas) ; les sommes et les boutons d'origine restent l'état vrai de l'appareil, et ne servent à l'application que dans le cas prouvé du curseur libre (plus bas). Glisser un curseur d'interface n'avance donc pas les sommes de l'application, et un appui sur un bouton du HUD n'est pas un bouton tenu pour elle |
| le rejeu exact (`input_replay_is_exact`), PIL-13 | un rejeu rejoue des **commandes** : celles que la frontière émet pour le jeu, et celles que l'interface émet par les intentions de ses éléments ; les unes et les autres sont relevées et rejouées à l'identique, quel que soit le routage d'origine, et en rejeu les appareils se taisent pour l'interface comme pour le jeu ; aucun enregistrement d'avant le passage de routage n'est relevé. **Une commande rejouée part sous la session qui lance le rejeu, avec l'origine `Session`**, jamais sous l'origine relevée : une confirmation `loses_work` se redemande donc (essai `replay_runs_under_the_replaying_session`). Une suite d'entrées brutes injectée par `ui.input.simulate` passe par le passage de routage : elle est routée de même tant que l'interface affichée est la même, et son option `settle` attend la publication de l'étape avant chaque événement (essai `simulated_input_routes_like_real`) |
| sans module `ui`, rien ne change | sans `ui`, aucun routeur n'est installé : pas de lot de routage, la frontière lit les anneaux des producteurs comme aujourd'hui, aucun anneau de plus, et les sommes et boutons de l'application sont ceux de l'appareil (un test de pointeur nul par lot, pas par enregistrement) |

**Ce que lit le passage : l'instantané de choix et la table de la main**, que l'étape publie (leur
forme et leur partage sans verrou ni `unsafe` : §3.22), et **la main du moment**, qu'il tient seul.
Pour chaque fenêtre :

| Ce que le passage lit | Ce qu'il en fait |
|-----------------------|------------------|
| la cellule de la **grille de choix** sous le point (cellules de `ui.hit.cell_px`, chacune la courte liste des éléments qui prennent le pointeur : rectangle, drapeaux, numéro, le plus haut dessiné d'abord) | le premier rectangle qui contient le point est l'**élément sous le pointeur** ; un appui, un relâché, une molette, un toucher sur un élément qui prend le pointeur → interface ; aucun élément, ou une vue dont le propriétaire est l'application (ci-dessous) → application ; une cellule pleine (§3.22) → le passage **attend** (plus bas) : il s'arrête avant cet enregistrement (`HoldBefore`), le laisse dans son anneau et pose dans la boîte d'arrivée une **question de choix** (la fenêtre, le point, le numéro de l'arrêt), qui demande une image ; l'étape y répond à sa sous-étape 1 en cherchant l'élément exact en ce point dans son arbre, et publie la réponse avec la main, en demande de main « choix exact » (§3.22 : une place de la file lui est toujours gardée) ; le passage que cette publication relance route l'enregistrement sur la réponse ; rien après lui n'est routé avant ; une seule question est en vol, puisque le passage est arrêté (compté, `ui.hit_cell_full`) |
| l'élément sous le pointeur au dernier mouvement (gardé par le passage) | un mouvement qui reste sur le même élément → rien pour l'interface, **sauf** si cet élément demande les mouvements (`moves = over`, ci-dessous) ; un mouvement qui change d'élément → interface **seulement si l'un des deux est sensible au pointeur** (un style de survol, une bulle, une forme de curseur à lui, ou la demande des mouvements), et alors une demande d'image ; sinon rien, et aucune image (une rangée de liste n'a pas de survol) |
| la **prise du pointeur** (capture d'un glisser de curseur ou de nombre, session de glisser dans un jeu, couche modale d'un jeu ; dans l'éditeur, une fenêtre bloquée par une modale l'est par le système, §3.15.5) | tout le pointeur → interface, mouvements relatifs compris ; les sommes de l'application n'avancent pas |
| la **capture du pointeur par une vue de l'application** (`input_owner = game`, souris capturée ou verrouillée : une caméra à la souris) | tout le pointeur → application ; le mouvement est déjà dans ses sommes capturées (« La capture du pointeur par l'application », plus bas) |
| la **main du clavier** de chaque joueur : l'élément focalisé, et, dans la table de la main, les touches que prend sa portée (toutes, pour un champ de texte ou une couche modale ; ses raccourcis et ses touches de navigation, pour une autre portée), plus les raccourcis marqués `global` | une touche prise → interface ; une touche que la portée ne prend pas → application ; le texte suit la même règle ; **ce qu'une portée déclare prendre, elle le prend** : une touche déclarée et que le composant n'emploie pas est abandonnée et comptée (`ui.input_unclaimed`), jamais rendue plus tard |
| la portée de manette d'un joueur (un menu de jeu ouvert) | ses boutons de navigation → interface ; les autres → application |
| la position du pointeur de la fenêtre, **dans l'ordre de la fusion** | la position d'un appui est la dernière position que le passage a lue avant lui dans l'ordre des heures, même quand le bouton vient d'un autre producteur que le mouvement (sous Windows et Apple, les boutons viennent des entrées brutes ou de GameController et la position de winit, `presentation.md` §3.9) : la position de l'instant de l'appui, sans mot partagé entre fils |

Le pointeur immobile ne produit rien ; un pointeur qui traverse une zone sans effet coûte **une
lecture de cellule par enregistrement**, dans le passage, sans écriture ni image (EX-11, contre
`GUI-F6` et CL-14) ; au repos, sans pas ni image dus, les arrivées qui comptent se regroupent en un
passage au plus par `ui.route.rest_min_interval_us` (défaut : la période de l'écran de la fenêtre), qui
ne demande une image que si l'interface reçoit quelque chose qui change ce qu'elle montre.

**Ce qui ne réveille rien : les entrées qui ne comptent pas** (D16). Certaines entrées ne peuvent rien
changer tant qu'une autre n'arrive pas ; elles sont écrites dans leur anneau comme toutes, mais ne
comptent pas comme arrivées : elles ne réveillent pas le conducteur et ne font partir aucun lot de
routage ; le passage suivant, lancé pour une autre raison, les route dans l'ordre. Ce sont : (1) le
mouvement relatif et la molette **déjà sommés** sous la capture d'une vue de l'application (ils vont à
l'application quoi qu'il arrive, ci-dessous) ; (2) le mouvement et la position **dans la zone calme**
de la fenêtre : un rectangle de cellules autour du pointeur où un mouvement ne change rien, ni pour
l'interface (un seul élément, ou aucun, sans survol, sans bulle, sans forme de curseur à lui, sans
`moves = over`, sans prise) ni pour l'application (aucune vue `game` dessous), que le passage calcule à
la fin de son tour (au plus `ui.route.free_zone_cells` cellules) et publie dans le **mot de zone** de la
fenêtre (§3.22). Le producteur des positions de la fenêtre teste chaque position contre ce rectangle
(un test géométrique, rien d'autre) ; une position qui en sort compte, et réveille. Un anneau de
producteur qui dépasse `input.routed_wake_fill_permille` de sa taille compte aussi, pour qu'aucune
entrée qui attend ne le fasse déborder. Ainsi, **au repos, une souris qui bouge sur une liste sans
survol, ou à l'intérieur d'un même bouton, ne fait partir aucun lot** ; un lot part quand elle change
d'élément sensible. Et **pendant une partie à la souris capturée, sans touche, aucun lot de routage ne
part** : le pas et l'image n'attendent aucun passage. Ce que ce report demande : que la frontière tire
le déplacement d'un pas des sommes, non des enregistrements (`presentation.md` §3.10, genre `motion`,
« un déplacement relatif sommé sur le pas ») `[à vérifier au lot entrees-porte ; sinon le mouvement
déjà sommé compte comme une arrivée, et seul le cas (2) reste]`. Essais
`calm_motion_starts_no_routing_lot` (faute : compter chaque mouvement), `calm_zone_exit_wakes_once`,
`captured_look_starts_no_routing_lot`, `uncounted_records_wake_only_when_half_full`.

La cible d'un appui est
l'élément **affiché** sous le pointeur, donc celui de la dernière image présentée, ce qui est ce que
voit la personne (INV-4 de la spec, assumé). Une entrée simulée (`input.event.simulate`,
`ui.input.simulate`) passe par le même passage (PIL-13).

**Une entrée après l'autre, la main mise à jour entre deux** (DEC-279 ; spec `interface-en-jeu.md`
§17.1, EX-17). Le passage route un enregistrement, applique son effet sur la main, puis passe au
suivant : l'entrée qui suit va à la main que la précédente a laissée, deux changements de suite compris.
**La règle qui tient tout : le passage n'avance seul que sur ce qu'il sait ne pas changer la main ;
tout le reste le fait attendre la publication de l'étape.** Au doute, il attend : une attente coûte du
temps, jamais une entrée. Trois sortes d'effets :

- **Ce que le passage connaît lui-même, appliqué tout de suite.** L'étape publie, avec l'instantané de
  choix, la **table de la main** de chaque racine (au plus `ui.focus.map_slots` éléments
  focalisables) : pour chacun, sa portée et les touches qu'elle prend, ses voisins de Tab et de
  Maj+Tab, ses voisins des quatre flèches (calculés à la mise en page par la recherche spatiale,
  « La navigation », ci-dessous), la cible d'Échap s'il ouvre une surface (la portée qui l'a ouverte),
  la marque « peut changer la main » et les entrées qui l'activent (point suivant). Chaque entrée de la grille de choix dit si un clic
  sur cet élément y prend le focus, l'élément qui le reçoit (lui-même, ou son plus proche ancêtre sous
  le pointeur qui sait le recevoir, « Le focus », ci-dessous), et s'il prend le pointeur à l'appui (un
  curseur, un nombre qu'on glisse), avec le bouton qui finit cette prise. Le passage tient seul, par
  joueur, l'élément focalisé, l'historique du focus, les prises du pointeur et les boutons tenus. Tab,
  Maj+Tab, une flèche, un clic dans un champ, un clic hors d'un champ, Échap qui ferme une surface (le
  focus rendu par l'historique), le relâché qui finit une prise du pointeur, la perte d'activation de
  l'application : le passage met la main à jour avant l'entrée suivante. Essais
  `tab_then_letter_same_image_goes_to_field`, `two_tabs_then_letter_goes_to_the_second_field`,
  `click_in_field_then_letter_same_image_goes_to_field`, `tab_out_of_field_then_letter_goes_to_game`,
  `capture_end_then_click_goes_under_pointer`, `escape_closes_then_letter_goes_to_the_returning_focus`.
- **Ce qui fait attendre : l'entrée qui active** (M1). Le passage ne sait pas ce que fera un composant ;
  il sait seulement, par sa déclaration, **quelle entrée l'active**. Chaque rôle (§3.5) déclare, et la
  table de la main et la grille de choix publient par élément : **peut changer la main**
  (`changes_hand` : vrai par défaut pour tout rôle dont une intention joue une commande, ouvre, ferme,
  montre ou cache quelque chose ; faux seulement pour les rôles de la liste fermée qui ne le font
  jamais : une case, un curseur, un nombre qu'on glisse, un champ en saisie, une rangée sans intention
  d'ouverture) et **les entrées qui l'activent** (`activates_on` : l'appui, le relâché d'un bouton de
  la souris ou d'un doigt commencé sur lui, Entrée, Espace au relâché, le bouton de validation ou
  d'annulation d'une manette, le second appui d'un double clic, le clic droit qui ouvre son menu, le
  dépôt d'un glisser sur lui, l'heure d'un appui long ; un rôle qui ne dit rien est activé par l'appui
  **et** par le relâché). Le passage donne à l'interface, et **s'arrête après elle** (`HoldAfter`) :
  (a) toute entrée qui active, selon sa déclaration, un élément qui peut changer la main (un bouton à la
  souris s'active au **relâché** : c'est le relâché qui fait attendre, et l'appui passe) ; (b) un second
  appui qui **peut** faire un double clic (dans `ui.pointer.double_ms` et `ui.pointer.drag_threshold_px`
  du premier) sur un élément qui a une intention de double clic, comme la rangée du navigateur de
  contenu qui ouvre un éditeur ; le passage n'a pas à savoir si l'étape y verra un double clic, il
  suffit qu'il puisse en être un ; (c) toute touche ou combinaison liée à une commande dans la table des
  raccourcis de la portée du focus ou parmi les `global`, sauf celles que la table marque `hand_neutral`
  (une commande qui ne peut ni ouvrir, ni fermer, ni déplacer le focus : annuler, rétablir, copier ; la
  marque n'est acceptée que sur une commande de la **liste des commandes neutres** que tient le module
  `ui`, « Les raccourcis », plus bas : la personne ne peut pas la poser à tort) ;
  (d) Entrée dans un champ (sa validation peut fermer un dialogue par son bouton par défaut) et Échap
  dans un champ (qui rend d'abord la valeur d'avant, EX-29) ; (e) Échap, ou le bouton d'annulation d'une
  manette, sur une surface marquée `may_refuse_close` (une surface qui peut refuser de se fermer, m6) ;
  sur une surface qui ne refuse jamais, Échap reste appliqué tout de suite par le passage (le focus
  rendu par l'historique) ; (f) le relâché qui finit un glisser (le dépôt joue une commande), et un
  dépôt venu du système ; (g) une action d'assistance (lecteur d'écran, voix), qui active toujours ;
  (h) une demande de fermeture d'une de nos fenêtres ; (i) un appui tenu sur un élément qui déclare un
  appui long qui change la main : le passage s'arrête **avant** la première entrée dont l'heure dépasse
  celle de l'appui plus `ui.pointer.long_press_ms`, si le relâché n'est pas venu avant (l'étape décide
  si l'appui long a eu lieu ; mieux qu'Unreal, où une entrée arrivée avant la minuterie de l'image suit
  encore l'ancienne main) ; (j) une entrée vers un élément que le passage ne connaît pas (au-delà de
  `ui.focus.map_slots`) ou une cellule pleine (`HoldBefore`, plus haut). **Passent sans attendre** :
  une lettre dans un champ, Tab, une flèche, un clic qui donne le focus à un champ ou à une rangée, un
  appui sur une case ou un curseur, le mouvement, la molette, et tout ce que la portée ne prend pas.
  Ainsi une validation refusée laisse le focus au dialogue et la lettre suivante y va ; un bouton qui
  ouvre une fenêtre à son relâché donne la lettre suivante à cette fenêtre ; un raccourci qui ouvre la
  palette lui donne les lettres tapées aussitôt ; un double clic qui ouvre un éditeur lui donne la
  lettre suivante. Les entrées qui suivent restent dans les anneaux des producteurs, intactes, jusqu'à
  la publication de la main qui en résulte (ci-dessous) ; le passage relancé reprend là. **Aucune entrée
  n'est routée sur une main que l'interface n'a pas encore décidée.** **Qui déclare, et ce qui reste**
  (T3 de la troisième lecture) : les rôles sont ceux d'une liste fermée, vérifiés à l'inscription
  (`role_hand_declaration_matches_its_intents` : un rôle dont une intention joue une commande hors de
  la liste des commandes neutres et qui se dit `changes_hand = false` est refusé) ; un raccourci n'est
  neutre que si sa commande est dans la liste des commandes neutres, que seul le code d'un module
  remplit (refus nommé à l'enregistrement sinon, `ui.shortcut_neutral_mark_refused`). Une déclaration
  fausse ne peut donc venir que du **code d'un module** qui inscrit comme neutre une commande qui change
  pourtant la main : un défaut de code, que l'étape voit (la main a changé à cause d'une entrée qui n'a
  pas fait attendre) et compte (`route.declared_neutral_changed_hand`, `ui.stats`, et un message du
  journal qui nomme la commande) ; **dans ce seul cas, la touche qui suit peut aller au mauvais
  endroit**, et c'est compté. Les entrées qui ont
  attendu sont comptées avec leur attente (`route.held`, `ui.stats`). Essais
  `refused_close_then_letter_stays_in_dialog`, `button_opens_window_then_letter_goes_to_it`,
  `release_activates_then_letter_goes_to_new_window` (faute : s'arrêter sur l'appui d'un bouton qui
  s'active au relâché), `shortcut_opens_palette_then_letters_go_to_it` (faute : laisser passer un
  raccourci lié à une commande), `double_click_opens_editor_then_letter_goes_to_it`,
  `escape_on_refusing_surface_waits`, `long_press_menu_then_letter_goes_to_it`,
  `drop_then_letter_goes_to_the_opened_dialog`, `hand_neutral_shortcut_never_holds`,
  `undeclared_role_holds_on_press_and_release`, `held_entries_wait_for_the_stage_never_misrouted`,
  `focus_map_overflow_holds_never_misroutes`.
- **Ce que l'étape change d'elle-même, et la borne de l'image** (B1). Une commande `ui.*` d'une
  session, une minuterie échue, la logique d'un composant (une alimentation qui rend un élément inerte,
  une surface qui s'ouvre avec son focus de départ), le choix exact d'une cellule pleine, la réponse à
  une entrée qui a fait attendre : l'étape le publie avec la main, en **demandes de main** (une file à
  un écrivain, l'étape, et un lecteur, le passage, de `ui.route.hand_requests` places ; §3.22) ; le
  passage suivant les applique **avant** de router quoi que ce soit. **La règle d'Unreal, et la borne
  de l'image** : chez lui, les messages arrivés avant le début d'une image sont traités au début de
  cette image, un par un, avant ce que l'image fait d'elle-même (minuteries, commandes, logique), et
  ceux qui arrivent après vont à la main que cette image a laissée (spec §17.1). Ici, le début de
  l'image est la **borne de l'image** : le conducteur ne la pose qu'une fois aucun lot de routage en
  vol, et n'en lance aucun entre la pose et le lancement de l'étape ; il pose alors le numéro n de ce
  lancement dans le mot `image_started` (`RouteBounds`, §3.22 ; un écrivain, le conducteur ; le numéro
  compte les lancements de l'étape, une image ou une étape sans image, « Quand l'étape ne tourne pas »,
  plus bas), puis lance le lot ; l'étape n publie sa main avec `hand_published = n`. **Tant que
  `image_started > hand_published`, un passage ne route rien du tout** (S1 de la seconde lecture DEC-279) :
  il applique les demandes de main, ne lit aucun anneau de producteur, se compte vide
  (`route.bound_waits`), pose « reste à router », et la publication de la main le relance (« Qui relance
  le passage »). Ce que l'étape lit dans sa boîte à sa sous-étape 1 est donc exactement ce que les
  passages finis avant la borne y ont écrit, et rien n'y entre pendant qu'elle la lit ; tout ce qui
  n'était pas routé à la borne, arrivé avant elle (pendant le dernier passage, ou entre sa fin et la
  borne) ou après, attend la main de cette étape et va là où elle la met. **La limite entre « avant » et
  « après » le début de l'image** est donc l'instant où le dernier passage d'avant la borne a pris sa
  borne de lecture, non l'heure de la borne : une entrée arrivée dans ce court intervalle (la durée de ce
  passage plus un saut de lot w, de l'ordre de 50 µs) va à la main que l'étape décide, là où Unreal, qui
  vide sa file au début de l'image, la donnerait à la main d'avant ; elle n'est ni perdue, ni donnée à
  une main que l'interface n'a pas décidée : seule la limite tombe un peu plus tôt. **Rejoué** (60
  images et 120 pas par seconde ; t en ms depuis le départ du passage R qui précède l'image N) : t = 0, R
  prend sa borne de lecture ; t = 0,02, une lettre « a » arrive, destinée au champ X par la main de N−1 ;
  t = 0,05, R finit sans l'avoir vue ; t = 0,1, le conducteur pose `image_started = N` et lance l'image ;
  t = 0,3, l'étape N part, lit sa boîte (sans « a »), et une minuterie y ferme X et ouvre le dialogue D ;
  t = 1, un passage de pas part : `image_started = N > hand_published = N−1`, il ne route rien et pose
  « reste à router » ; t = 1,5, l'étape publie la main N (fin de sa sous-étape 3) et réveille le
  conducteur ; t ≈ 1,55, le passage relancé route « a » sur la main N, donc à D, et l'étape N+1 la lit.
  La règle d'avant (« rien d'arrivé après la borne ») laissait le passage de t = 1 router « a », arrivée
  avant la borne, vers X après la sous-étape 1 : lue par N+1, X fermé, « a » jetée. Le mot n'est écrit
  qu'au lancement d'une étape (rien au repos) ; un lot d'image dont l'étape n'a rien à faire publie
  `hand_published = n` dès son départ, d'une écriture ; pour un lot d'image qui ne part pas (sa sortie
  retirée), le conducteur ramène la borne à la dernière main publiée (aucune étape n'a rien changé, et
  chaque mot garde un seul écrivain) ; **le conducteur ne pose la borne qu'en tenant l'état de
  l'étape** (une seule entrée possédée, que porte le lot d'image ou le lot d'étape sans image, « Quand
  l'étape ne tourne pas », plus bas) : deux lancements de l'étape ne se recouvrent jamais, même si un
  jour deux images étaient en vol, et la borne suivante suit toujours la publication de la main
  précédente (l'étape publie sa main avant de finir) ; s'il y avait un jour
  **plusieurs étages de sortie** portant chacun une étape d'interface (un seul aujourd'hui, `frame.md`
  §3.17 point 2), chacun aurait ses bornes, et un passage ne routerait rien tant qu'une seule d'entre
  elles est ouverte (la main du clavier passe d'une fenêtre à l'autre). Ce qu'une commande fait hors de
  l'étape (`ui.root.open` et `ui.root.close`, jouées au point de service) ne touche pas la main : le
  focus et l'état « bloquée » qu'elle change sont posés par l'étape suivante et publiés avec elle
  (demande 31 à `commandes.md`). **`ui.root.close` ne retire la racine qu'après la lecture de la
  boîte** (t5 de la troisième lecture) : au point de service, elle ne fait que la marquer « à fermer » ;
  l'étape suivante lit d'abord sa boîte (sous-étape 1 : une lettre routée vers un champ de cette racine
  par un passage fini avant sa borne y est livrée, comme chez Unreal, où la touche arrivée avant la
  fermeture est traitée avant elle), puis la ferme à sa sous-étape 3 (une fermeture en attente : la
  main est publiée là, jamais au départ), et ses tables sont rendues au point de service qui suit
  (aucune libération dans l'image) ; une lettre arrivée entre la commande et la borne de cette étape va
  donc à ce que la personne voit encore, la racine affichée (INV-4), et une lettre arrivée après la
  borne attend la main qui la ferme. Essai `letter_routed_before_root_close_reaches_its_field` (faute :
  retirer la racine au point de service, ce qui compte la lettre « non prise »). Essais `pass_during_stage_waits_for_its_publication` (une minuterie
  ouvre un dialogue à l'étape de l'image N ; une lettre arrive pendant le dernier passage d'avant la
  borne, après sa borne de lecture, une autre après le lancement de l'image N ; un lot de routage de pas
  part pendant l'étape : il ne route rien, et les deux lettres vont au dialogue, dans l'ordre ;
  **faute** qui le fait tomber : laisser ce passage router quoi que ce soit avant la publication de la
  main N, ce qui route la première lettre sur la table de N−1 et l'écrit dans la boîte après la
  sous-étape 1), `letter_before_close_is_read_before_the_close` (une lettre routée par un passage fini
  avant la borne, son champ fermé par l'étape : lue avant la fermeture ; faute : la router après la
  lecture de la boîte), `no_routing_lot_between_bound_and_launch` (faute : lancer entre la borne et le
  lancement le lot de routage voulu par une arrivée, qui route sur la main d'avant),
  `bound_published_even_without_stage_work`, `command_opens_field_then_letter_goes_to_field`,
  `timer_opens_dialog_then_letter_goes_to_dialog`, `root_open_changes_hand_at_next_stage`.
- **La main publiée au plus tôt** (C). L'étape publie en deux temps, chacun sous son numéro (§3.22) :
  **la main** (focus, portées et leurs tables de touches, prises, capture, état « bloquée », voisins de
  Tab, table des accords qui suspendent la capture, demandes de main) dès que plus rien ne peut la
  changer dans l'étape : **à son départ**, si rien de ce qui peut la changer n'est en attente (aucune
  entrée qui a fait attendre dans sa boîte, aucune question de choix, aucune commande `ui.*`, aucune
  minuterie échue d'un élément qui peut changer la main, aucune ouverture ni fermeture, aucune
  alimentation en attente sur un élément de la table de la main ; l'étape le sait à son départ : elle
  lit sa boîte, ses commandes et ses minuteries, et ses alimentations sont celles des emplacements pris
  au départ de l'image, rien n'en arrive pendant l'étape, §3.4 ; une commande `ui.*` arrivée pendant
  l'étape attend l'étape suivante), sinon **à la fin de sa sous-étape 3**
  (ouvertures et fermetures), après laquelle aucune sous-étape ne change la main (essai
  `hand_final_after_substep_3`) ; **la géométrie** (cellules de la grille de choix, voisins des
  flèches) à la fin de la sous-étape 7, ou à la main si rien n'a bougé. Une touche, un texte, un bouton
  de manette se routent dès la main ; une entrée du pointeur, une flèche ou une navigation à la
  manette dans une fenêtre dont la géométrie change à cette étape attend la géométrie (`HoldBefore`) :
  chez Unreal, la grille d'un clic est celle de la dernière image peinte. Un pointeur **capturé** par
  une vue de l'application ou **pris** par une prise de l'interface n'attend jamais la géométrie : il ne
  lit aucune cellule. Ce que l'attente de la géométrie coûte est au prix, plus bas (vii). **La boîte lue
  jusqu'à la marque du départ** (S2 de la seconde lecture DEC-279) : en partant, l'étape lit une fois la
  position d'écriture de sa boîte, la **marque** m (la dernière place écrite) ; elle décide « rien ne peut changer la main » sur ce
  qui est avant m, et sa sous-étape 1 ne lit la boîte que jusqu'à m ; ce qu'un passage y écrit après
  (il route dès la main publiée) attend l'étape suivante. La main publiée porte m, sous son numéro
  (`inbox_mark`, §3.22). **Plusieurs racines sur un même étage** (t3) : la boîte est une pour toutes ;
  la marque, le choix « au départ ou après la sous-étape 3 » et les mots `inbox_mark`,
  `hand_published` et `geometry_published` valent pour l'étape entière : chaque racine écrit sa table
  sous son propre numéro, puis **un seul nœud** pose `inbox_mark` et `hand_published` une fois par
  lancement, après la main de toutes les racines (au départ, le nœud de la sous-étape 1 ; sinon, le
  nœud qui suit les sous-étapes 3 de toutes les racines), et de même `geometry_published` après la
  géométrie de toutes ; un passage ne route donc jamais sur la table d'une racine pas encore
  publiée. Essai `hand_published_after_every_root` (faute : poser `hand_published` à la main de la
  première racine). Quand la main est publiée à la fin de la sous-étape 3, aucun passage n'a rien
  écrit depuis la borne (ci-dessus) : m est tout ce qui était routé avant elle. Rejoué : l'étape N part,
  rien n'attend, elle prend m et publie la main N ; un passage route le relâché d'un bouton qui ouvre
  une fenêtre (une entrée qui fait attendre) à la place m + 1 et s'arrête ; la sous-étape 1 de N s'arrête
  à m ; la géométrie de N relance le passage, qui lit `inbox_mark = m < m + 1` : il ne reprend pas,
  se recompte (`route.relaunch_before_answer`) et garde « reste à router » ; l'entrée a demandé une
  image : l'étape N+1 lit m + 1, ouvre la fenêtre, publie la main N+1 avec une marque qui atteint m + 1, et le
  passage relancé donne la suite à la fenêtre. Sans la marque, N lisait m + 1 après avoir publié, la main
  changeait sans publication, et la géométrie relançait le passage sur la main d'avant : la lettre
  suivante allait à l'ancien focus. Essais `hand_published_at_stage_start_when_nothing_can_change_it`,
  `stage_reads_inbox_up_to_its_start_mark` (faute : lire la boîte jusqu'au bout pendant la sous-étape 1,
  après une main publiée au départ), `click_waits_for_geometry_of_its_image`,
  `captured_or_held_pointer_never_waits_for_geometry` (faute : faire attendre la géométrie à un clic
  sous capture, qui ne lit aucune cellule).
- **Qui relance le passage** (B3). Un passage qui s'arrête (après une entrée qui fait attendre, avant
  une cellule pleine, une boîte pleine, un élément inconnu, ou vide pendant une étape) pose **« reste à
  router »** (`RouteBounds::pending`, écrit par le passage seul). **L'entrée qui fait attendre demande
  toujours une image** de sa racine, même si elle ne change rien à ce que l'interface montre (sans
  cela, au repos, l'étape ne tournerait pas) ; la question de choix en demande une ; une boîte pleine
  en a déjà demandé une. À chacune de ses publications (la main, la géométrie), l'étape lit « reste à
  router » et, s'il est posé, réveille le conducteur (`WakeHandle`, une fois par publication), qui
  lance **aussitôt** un lot de routage, sans attendre de nouvelle arrivée ni l'intervalle du repos
  (demande 30) ; **si un lot de routage est alors en vol, le réveil est retenu** et lance un lot à la
  fin de celui-ci, **sans condition d'arrivée** (T1 de la troisième lecture : le passage en vol peut
  avoir lu la main d'avant et finir sans reprendre ; aucune entrée n'arrivant, rien ne le relancerait) ;
  le conducteur **ne relance jamais sur le seul « reste à router »**, qui reste posé tant que la réponse
  attendue n'est pas publiée : il ne tourne donc jamais en rond, et chaque publication fait partir au
  plus un lot (au plus deux par étape, la main et la géométrie). Rejoué (au repos, un passage Q, une
  étape N) : Q part pendant N, ne route rien, pose « reste à router », passe sa barrière et lit
  `hand_published = N−1` ; N publie sa main, passe sa barrière, lit « reste à router », réveille le
  conducteur ; Q est encore en vol : le réveil est retenu ; Q finit ; le lot retenu part, son passage lit
  la main N et route. Si Q avait vu la publication, il aurait tout routé, et le lot retenu passe à vide
  (un passage, rien de plus). Essai `publication_during_routing_lot_relaunches_at_its_end` (faute :
  appliquer au réveil retenu la condition d'arrivée). Si aucune image ne peut partir, l'étape tourne
  dans un lot d'étape sans image (« Quand l'étape ne tourne pas », plus bas). **Aucune relance perdue entre le passage et l'étape** : le passage
  pose « reste à router », puis relit la publication qu'il attend ; l'étape publie, puis lit « reste à
  router » ; chacun avec une barrière d'ordre séquentiel (`SeqCst`) entre son écriture et sa lecture, si
  bien qu'au moins l'un voit l'autre : ou le passage voit la publication et reprend sur-le-champ (il
  efface alors « reste à router »), ou l'étape voit « reste à router » et réveille le conducteur. Sans
  cela, un passage qui lit la main d'avant, puis pose « reste à router » juste après la dernière
  publication de l'étape, attendrait au repos la prochaine arrivée. Essai
  `pending_set_after_publication_is_never_missed` (faute : poser « reste à router » sans relire la
  publication, ou sans la barrière). **Un passage arrêté ne reprend que sur la publication qui répond à son arrêt** (S2) : il
  garde dans son état, sans partage, ce qu'il attend ; après une entrée qui fait attendre ou une
  question de choix écrite à la place k de la boîte, une main publiée dont `inbox_mark` atteint k (la marque est la dernière place que la sous-étape 1 lit : l'entrée a été lue par cette étape) ;
  après une boîte pleine, une marque qui atteint la dernière entrée qu'il y a écrite ; devant une entrée
  du pointeur qui attend la géométrie, la géométrie de la main publiée ; vide pendant une étape, la main
  de cette étape (`hand_published ≥ image_started`) ; après `ui.hit.read_retries` épuisé, la
  publication suivante. Relancé avant, il ne route rien, garde « reste à router » et se recompte
  (`route.relaunch_before_answer`) : au plus deux relances par étape (la main, la géométrie). L'étape
  publie la réponse même quand l'élément de l'entrée ou sa racine n'existe plus (fermée entre-temps) :
  l'entrée est alors comptée (`ui.input_unclaimed`), et le passage reprend. Essai
  `held_pass_resumes_only_on_its_answer` (faute : reprendre sur la géométrie d'une étape qui n'a pas lu
  l'entrée). Plus aucune attente sans fin : Entrée enfoncée, Entrée relâchée, « a » enfoncé et
  relâché dans la même milliseconde, puis plus rien : le passage route l'appui d'Entrée et s'arrête ;
  l'étape le traite et publie ; la publication relance le passage, qui route le relâché (à l'interface,
  où est allé l'appui) puis « a », sur la main nouvelle. **Une minuterie de l'étape qui dépend de
  l'absence d'une entrée** (la répétition à la tenue `ui.nav.repeat_*`, l'appui long, la fin d'un
  double clic, la bulle au survol) ne part, pour une heure h, que si le passage a tout routé jusqu'à h
  (`RouteBounds::routed_until ≥ h` : l'heure de sa borne quand il a tout vidé, celle de la première
  entrée laissée quand il s'est arrêté) ou si rien qui compte n'est arrivé depuis le dernier passage ;
  sinon elle attend la publication suivante. Une touche tenue ne se répète donc jamais par-dessus son
  relâché en attente, et ne valide jamais deux fois. Essais `held_pass_resumes_without_new_arrival`
  (faute : ne relancer le passage qu'à une arrivée), `held_entry_always_requests_an_image` (au repos,
  un bouton sans changement visible), `exact_hit_question_answered_by_next_publication`,
  `nav_repeat_never_fires_past_a_pending_release` (faute : compter la tenue sur l'heure de l'étape),
  `long_press_timer_waits_for_routed_until`.
- **Quand l'étape ne tourne pas** (S6). Une entrée qui fait attendre demande une image, mais l'étage de
  sortie qui porte l'étape peut n'en lancer aucune : sa fenêtre réduite ou cachée (`frame.md` EX-7 :
  aucun lot d'image ne part tant qu'elle l'est), ou aucun étage de sortie (un hôte sans fenêtre, une
  racine `offscreen` jouée par `ui.input.simulate`). **La règle** : tant que « reste à router » est posé
  et qu'aucun lot d'image **ne peut** partir pour la racine qui doit répondre (sa fenêtre réduite ou
  cachée, ou aucun étage de sortie ; t2 : pas « aucune image due », l'état ordinaire du repos entre deux
  rafraîchissements, où l'image demandée part au rafraîchissement suivant), le conducteur lance un **lot
  d'étape sans image** (demande 30, (d)) : le nœud de l'étape seul, avec sa borne et son numéro comme
  une image, ses sous-étapes 1 à 7 (la boîte, les alimentations, les ouvertures et fermetures, la main,
  la géométrie), sans peinture, sans préparation du rendu ni présentation, au plus un par
  `ui.route.rest_min_interval_us` ; il ne touche ni à la carte graphique ni à la sortie, et n'est pas un
  lot d'image : la promesse de `frame.md` pour une fenêtre réduite (aucun lot d'image, aucune attente
  de la carte) reste vraie ; ce qu'il salit (styles, mise en page, dessin) reste sale et se peint à la
  première image qui part. **Deux étapes ne tournent jamais à la fois** (T2 de la troisième lecture) :
  l'état de l'étape (son monde d'interface, sa boîte, les mots qu'elle publie) est **une seule entrée
  possédée**, que porte le lot d'image ou le lot d'étape sans image, et que rend le port de fin (comme
  l'état du routeur, demande 30) ; le conducteur ne lance un lot d'étape sans image, et ne pose une
  borne, qu'en la tenant, donc jamais tant qu'un lot qui porte l'étape est en vol, et relit « reste à
  router » quand elle lui revient ; la boîte garde ainsi un lecteur, et `hand_published` un écrivain.
  Rejoué (une fenêtre réduite pendant que l'étape N tourne dans un lot d'image ; un passage de pas
  pendant N) : le passage ne route rien et pose « reste à router » ; l'étage ne lancera plus d'image ;
  le conducteur voit la demande sans image possible, mais l'entrée de l'étape est dans le lot de N : il
  attend ; N publie sa main, ce qui relance le passage (« Qui relance le passage ») ; le lot de N finit
  et rend l'entrée ; le conducteur relit « reste à router » : effacé si le passage a tout routé (rien ne
  part), posé s'il attend une réponse (le lot d'étape sans image part, borne N+1). Il ne part que si une
  entrée attend : une fenêtre réduite sans entrée ne coûte rien. Le passage pose « reste à router »
  **avant** de demander l'image (écriture en libération ; le conducteur, réveillé par la demande, lit en
  acquisition) : le conducteur qui voit la demande sans image possible voit aussi « reste à router », et
  ne laisse jamais l'entrée sans étape. Compté (`route.stage_only_lots`, `ui.stats`). Ainsi une manette,
  un programme ou un essai qui joue une entrée vers une fenêtre réduite ou sans sortie est servi, et les
  entrées suivantes de l'application ne restent pas derrière. **La pause** : une piste en pause ou tenue
  n'arrête pas l'étape, qui tourne dans le lot d'image ou d'étape, hors des pistes (et l'anneau routé
  plein ne l'arrête pas, ci-dessous). **L'arrêt du moteur pendant une attente** : le passage n'est plus
  relancé, et ce qui reste dans les anneaux des producteurs part avec eux, comme sans interface (il n'y
  a plus de destinataire). **L'arrêt du module `ui`, quelle qu'en soit la cause** (T4 de la troisième
  lecture : retiré du projet, éteint par une commande, son installation défaite, arrêté par l'hôte
  parce qu'un module dont il dépend s'arrête, ou arrêté sans rendre lui-même ce qu'il a posé) : **le
  routeur est retiré à ce point de service**, avec son état, sans rien attendre de `ui` ; la pose du
  routeur est liée à la vie du module qui l'a faite, et l'hôte des modules, qui ferme lui-même ce qu'un
  module arrêté laisse (contrat de `t3dd_module`, `stop`), la défait `[à vérifier au lot entrees-porte :
  la forme de cette pose dans le contrat de t3dd_module]`. **Où vont alors les entrées** : la frontière
  lit l'anneau routé jusqu'au bout, puis les anneaux des producteurs, où rien n'a été pris : tout ce qui
  attendait, et tout ce qui suit, va à l'application, dans l'ordre, comme sans interface (demande 1) ;
  ce que la boîte d'arrivée tenait encore avait été donné à l'interface et part avec elle (il n'y a plus
  de destinataire, comme à l'arrêt du moteur), **compté** (`input.router_removed_dropped`, lu par
  `input.status` ; demande 1) ; un relâché dont l'appui était allé à l'interface arrive
  à l'application sans son appui (aucune touche ne reste enfoncée). **La caméra ne saute pas** : les
  lectures passent des sommes de l'application aux sommes d'origine de l'appareil, et chaque lecture
  par différence repart de la valeur des sommes d'origine à cet instant, moins ce que les sommes de
  l'application et les sommes capturées ont reçu depuis sa dernière lecture, jamais de sa dernière valeur
  des sommes de l'application (demande 1) ; essai `router_removed_camera_does_not_jump` (faute : garder
  l'ancienne valeur, la caméra tourne d'un coup de tout le mouvement donné à l'interface) ; essai
  `router_removed_counts_what_the_box_held` (faute : retirer sans compter). Sans routeur, ni borne, ni lot de routage, ni lot d'étape sans image : un
  passage arrêté n'attend plus rien. Essais `held_entry_with_hidden_window_is_answered` (fenêtre réduite,
  une entrée injectée qui fait attendre, puis une touche de l'application : la touche arrive à
  l'application après un lot d'étape sans image ; faute : attendre une image qui ne vient pas),
  `held_entry_without_output_is_answered` (hôte sans fenêtre, `ui.input.simulate` ; faute : ne lancer
  le lot d'étape sans image que pour une fenêtre réduite), `stage_only_lot_touches_no_output` (faute :
  y préparer le rendu ou demander la sortie), `stage_only_lot_never_overlaps_image_lot` (faute : lancer
  le lot d'étape sans image dès la demande, sans tenir l'entrée de l'étape),
  `router_removed_while_held_delivers_in_order` (faute : lire les anneaux des producteurs avant le bout
  de l'anneau routé), `router_removed_when_ui_fails_while_held` (`ui` arrêté par l'hôte sans son propre
  arrêt pendant qu'un passage attend : la touche suivante arrive à l'application ; faute : ne retirer le
  routeur que dans l'arrêt de `ui` lui-même).
- **Ce qui ne bloque jamais l'interface** (B2). L'interface n'attend jamais l'application. Quand
  l'anneau routé est plein (une piste des entrées en pause ou endormie ne le vide pas, une application
  lente non plus), **le passage ne s'arrête pas** : l'enregistrement pour l'application qui ne tient
  plus est versé dans ses sommes et ses boutons tenus (ce que le passage fait déjà pour tout ce qu'il
  lui donne), marqué débordé, **compté** (`input.routed_full`, lu par `input.status`), et le passage
  continue ; la frontière suivante voit le débordement et resynchronise les fronts de l'application sur
  ses boutons tenus, par la règle que `presentation.md` §3.9 applique déjà à un anneau de producteur
  plein : aucune touche ne reste enfoncée, aucun relâché n'est perdu ; ce qui peut se perdre pour
  l'application, et se compte, est un appui plus bref que le débordement, exactement ce qu'elle
  perdrait sans interface quand son anneau déborde pendant la même pause. Les anneaux des producteurs
  sont vidés à chaque passage : ils ne débordent plus à cause de l'application. **Aucun clic de
  l'éditeur n'attend derrière l'application, ni ne se perd par elle.** Les seuls arrêts du passage sont
  ceux de l'interface, chacun levé par la prochaine publication de l'étape, qu'il demande : leur durée
  est bornée (« Ce que coûte la voie choisie »), bien en deçà de ce que tient un anneau de producteur
  (`input.ring_span_ms` à la cadence la plus haute de l'appareil, `presentation.md` §9). Essai
  `paused_app_never_blocks_ui_routing` (une partie lancée dans l'éditeur mise en pause, la souris qui
  bouge sur sa vue dix secondes à 8 000 Hz, puis un clic sur « reprendre » : le clic est routé au
  passage suivant, rien n'est perdu pour l'interface, `input.routed_full` compte, aucune touche de
  l'application ne reste enfoncée ; **faute** : arrêter le passage sur l'anneau routé plein).
- **L'étape livre dans le même ordre** : la sous-étape 1, **un seul nœud pour toutes les racines**
  (la boîte d'arrivée a un lecteur, m8), lit la boîte dans l'ordre ; chaque entrée y porte l'élément qui
  la reçoit et sa sorte (une entrée, ou une question de choix), écrites par le routeur de l'interface
  lui-même (`Routed::Ui` ne dit au passage que « pris », m7) ; l'étape ne choisit plus de cible
  elle-même, sauf la réponse à une question de choix, qu'elle publie.
- **Une touche que personne ne prend** (aucun focus, dans un hôte sans application comme l'éditeur ;
  une touche qu'une portée déclare et que son composant n'emploie pas) est abandonnée et **comptée**
  (`ui.input_unclaimed`, dans `ui.stats`), jamais donnée deux fois ni à une surface fermée ; Unreal la
  perd sans trace. Essais `key_nobody_takes_is_counted_never_twice`, `stats_report_unclaimed_entries`.

**La capture du pointeur par l'application, et la caméra lue au plus tard** (C-7 de `presentation.md`
et sa promesse « caméra relue juste avant l'envoi de l'image », §3.11). Quand une vue de l'application
(`input_owner = game`) tient le pointeur, capturé ou verrouillé (une caméra à la souris), le passage pose
le **mot du pointeur** de la fenêtre (un `AtomicU64` par fenêtre dans `InputStateBoard` : la vue qui
tient la capture, le bit « posée », le bit « zone calme », une génération ; qui l'écrit et comment :
§3.22). Tant qu'il est posé, chaque producteur du mouvement relatif et de la molette, et l'injection,
avance lui-même, à l'arrivée, les **sommes capturées** de l'application (addition atomique), sans
question de cible, et marque l'enregistrement « déjà sommé ». **Un enregistrement marqué va toujours à
l'application, quelle que soit la main** : il est déjà dans ses sommes ; le passage ne l'ajoute pas une
seconde fois et ne le donne jamais à l'interface (M5 ; essai `marked_motion_never_reaches_ui`, faute :
le router d'après la main du moment, qui le donnerait deux fois). Un clic, une touche, un bouton
passent toujours par le passage, dans l'ordre. **La capture n'est donnée que par l'interface** : le
passage la pose (le clic qui la donne dans une vue qui la demande ; une demande de main « capture
donnée » que l'étape publie pour une commande de l'application qui prend la souris), par un échange
comparé contre la génération qu'il a lue à sa borne : si un autre écrivain l'a baissée depuis, la pose
échoue, et la capture ne revient que par une décision publiée (essai
`capture_lowered_by_producer_never_reposed_blindly`). **Elle se retire à l'instant où ce qui la retire
arrive, comme chez Unreal**, où la réponse d'un élément (libérer la capture) est appliquée avant
l'évènement suivant (spec §17.1) (M3) :

- **(i) par une entrée de l'interface** (un raccourci de l'éditeur pendant une partie lancée : arrêter
  la partie, rendre la souris, ouvrir une fenêtre par-dessus) : l'interface publie avec sa main la
  **table des accords qui suspendent la capture** (`CaptureBreakChords`, sous le numéro de la main),
  qui **ne peut jamais être pleine** (t6 de la troisième lecture) : un champ de bits par combinaison
  des quatre modificateurs logiques (Ctrl ou ⌘, Maj, Alt, la touche du système : 16 combinaisons) et
  par code (`BUTTON_CODES`, 512), pour le clavier et pour les boutons de manette, soit 2 × 16 × 512 bits
  (2 Kio par racine), réservé à l'ouverture de la racine ; chaque accord d'une touche et de modificateurs y a son bit, le
  producteur en lit un seul mot, et l'étape ne réécrit que les mots qui changent. Cela suppose que le
  producteur des touches connaisse les modificateurs tenus à l'arrivée d'une touche `[à vérifier au lot
  entrees-L4]`. **Le repli** (q5 de la quatrième lecture) : un accord qui n'a pas de bit (deux boutons de
  manette tenus ensemble) suspend la capture du côté sûr sur chacun de ses deux boutons, l'autre tenu ou non ;
  si les modificateurs ne sont pas connus, une touche suspend pour toutes ses combinaisons (W seul
  suspend, à chaque appui, quand Ctrl+W rend la souris). La caméra peut alors s'arrêter pour rien, au
  pire environ une image et demie, puis rattrape ; c'est le seul cas où un accord hors de la table arrête
  la caméra, compté
  (`route.capture_break_fallback`, `ui.stats`). Essai `pad_chord_suspends_on_the_safe_side` (un
  raccourci à deux boutons de manette qui rend la souris : le mouvement écrit après le second bouton
  n'entre pas dans les sommes capturées ; faute : ignorer l'accord qui n'a pas de bit). **N'y entrent que les raccourcis dont la commande peut retirer la capture** (S4) :
  ceux qui sont actifs pendant la capture (`global`, ou d'une portée qui prend des touches pendant la
  capture), font attendre le passage, et ne portent pas la marque **`keeps_capture`**. Cette marque,
  posée sur la liaison comme `hand_neutral` (« Les raccourcis », plus bas), dit que la commande peut
  changer la main, mais jamais celle de la vue qui tient la capture : elle n'ouvre rien qui prenne le
  focus, ne déplace pas le focus hors de la vue, ne bloque pas sa racine, ne rend pas le pointeur
  (montrer ou cacher un panneau sans y mettre le focus, lancer un enregistrement). Un raccourci marqué
  fait attendre le passage comme tout raccourci non neutre, **mais la caméra continue**, comme chez
  Unreal, où un raccourci est traité dans l'ordre des messages sans toucher la capture ; l'étape le
  traite à sa place. La marque est **contrôlée à l'enregistrement** (chargement de la table,
  `ui.shortcut.set`) : refusée avec `hand_neutral` (sans objet : un raccourci neutre ne fait jamais
  attendre), et refusée sur une commande de la **liste des commandes qui touchent la capture**, que le
  module `ui` tient : ses propres commandes qui ouvrent, ferment, déplacent le focus ou donnent et
  retirent le pointeur, et celles qu'un autre module y inscrit avec ses raccourcis par défaut (l'arrêt
  d'une partie lancée, par `editeur.md`) ; refus nommé (`ui.shortcut_capture_mark_refused`). À l'usage,
  une liaison marquée dont la commande retire pourtant la capture est une faute de déclaration, comptée
  et nommée au journal (`route.declared_keeps_capture_released`) : l'étape baisse alors le mot à sa
  décision, (ii), et le mouvement d'entre-temps a tourné la caméra. Le producteur des touches (et celui
  des boutons de manette, et l'injection) lit la table à l'arrivée d'une touche quand le mot est posé ;
  si l'accord y est, **il écrit d'abord l'enregistrement de la touche, puis baisse lui-même le mot**
  (une seule opération atomique entière : un échange comparé qui efface le bit « posée » et avance la
  génération). Il ne décide rien d'autre : la touche va au passage comme toute touche. Le mouvement et la
  molette qui la suivent sur le même fil ne sont plus sommés pour la vue : ils attendent le passage, qui
  les route dans l'ordre, après la touche, à la main que l'étape décide. **Si l'étape garde la capture**
  (un raccourci non marqué dont la commande, cette fois, ne la retire pas : une commande qui n'ouvre sa
  fenêtre que sous condition, une liaison de la personne qu'elle n'a pas marquée), sa publication la
  repose, et ce mouvement, routé alors à l'application, rattrape la caméra : rien n'est perdu, mais la
  caméra est arrêtée entre-temps, de s + w à T + s + w (prix, plus bas) : **là, nous faisons moins bien
  qu'Unreal**, dont la caméra ne s'arrête pas ; la marque réduit ce cas aux raccourcis qui auraient pu
  retirer la capture. La table tenant chaque accord d'une touche et de modificateurs, aucune caméra ne s'arrête pour un accord
  qui n'y est pas, hors du repli dit plus haut (le brouillon d'avant, à liste bornée, suspendait du côté sûr quand elle débordait :
  ce cas n'existe plus). Essais `break_chord_stops_camera_at_once` (pendant une partie
  lancée, la souris tourne la caméra à 8 000 Hz ; le raccourci qui arrête la partie : aucun mouvement de
  même fil écrit après lui n'entre dans les sommes capturées ; faute : baisser le mot au passage qui route
  la touche, comme le faisait le brouillon), `keeps_capture_shortcut_never_stops_camera` (un raccourci
  marqué qui montre un panneau : aucune baisse du mot ; faute : le mettre dans la table),
  `keeps_capture_refused_on_capture_command` (faute : accepter `keeps_capture` sur une commande de la
  liste qui touche la capture), `break_table_holds_every_chord` (Ctrl+P suspend, P seul et Maj+P ne
  suspendent pas, et deux cents accords qui suspendent sont tous tenus ; faute : ranger l'accord sous sa touche
  seule).
- **(ii) par l'étape** (une commande de l'application qui rend la souris, une minuterie, une couche
  modale ou une fenêtre qui s'ouvre par-dessus) : l'étape baisse le mot **à l'instant où elle le
  décide**, par la même opération, puis le publie en demande de main. Le mouvement sommé avant cet
  instant est celui qu'Unreal donne encore au jeu : chez lui, une demande du jeu est appliquée après la
  simulation, et les entrées de la même image suivent l'ancien mode (GUI-F18) ; une minuterie de
  l'interface part dans le travail de l'image, après les messages de son début. Ici aussi, ni plus tôt
  ni plus tard. Essai `stage_lowers_capture_at_decision`.
- **(iii) la molette** suit la même règle que le mouvement : sommée sous le mot posé, plus après sa
  baisse. Essai `captured_wheel_follows_capture_word`.
- **La perte d'activation** de la fenêtre : le passage la connaît (un enregistrement du fil principal)
  et baisse le mot en la routant ; le système ne livre plus de mouvement à une fenêtre inactive.

**Ce qui reste de la capture, à sa vraie taille** (S3 de la seconde lecture DEC-279). Pour le clavier et
la souris réels, **rien**, sous une règle : sur chaque plateforme de bureau, les touches, les boutons,
le mouvement relatif et la molette d'une souris et d'un clavier viennent du même fil (`t3dd-input-raw`
sous Windows au chemin natif ; le fil principal, par GameController et winit, sous macOS ; winit sous
Linux : `presentation.md` §3.9, « Un genre d'entrée, un seul producteur ») ; le mouvement qui suit la
touche sur ce fil est traité après qu'elle a baissé le mot : l'ordre du système est tenu, comme chez
Unreal sous Windows, qui lit une seule file du système. **La règle, demandée au lot `entrees-L4` de
`presentation.md` et acceptée par lui** (n2, t4 ; `presentation.md` 14.16, « La file commune du
clavier et de la souris ») : sous macOS, les gestionnaires du clavier et de la souris de GameController
sont posés sur la même file, celle du fil principal `[à vérifier à ce lot ; sinon le reste ci-dessous
vaut aussi pour le clavier réel, à sa taille, compté de même]`. Reste **un cas**, qui ne touche aucun
appui (EX-14 tient) ; c'est le reste (1) de la liste unique de la fin du §3.7 (« Ce qui reste, et rien
d'autre », t11) :

1. **Un accord venu d'un autre fil que la souris** : un bouton de manette, ou une injection
   (`input.event.simulate`, `ui.input.simulate`), qui suspend la capture pendant que la souris réelle
   bouge sur son fil. Le mouvement écrit sur le fil de la souris entre l'appui et l'instant où le fil de
   l'accord l'écrit, puis baisse le mot, est encore sommé pour la vue : **la caméra tourne encore pendant
   le délai de lecture du fil de l'accord**. Sa taille : pour une manette lue à son arrivée (GameInput
   sous Windows, GameController sous Apple), le délai de réveil de son fil, non mesuré ; **en repli sous
   Windows** (GameInput absent), l'intervalle entre deux lectures : jusqu'à 8 ms par gilrs, qui interroge
   toutes les 8 ms, et jusqu'à un pas (8,3 ms à 120 pas par seconde) par XInput, lu juste avant chaque
   frontière de pas et chaque départ d'image (`presentation.md` §3.9, ligne « Manettes par gilrs » et
   schéma des fils), soit **environ 8 ms, et jusqu'à une image (environ 17 ms à 60 images par seconde)
   quand la simulation est en pause**, XInput n'étant plus lu qu'au départ de chaque image (T5 de la
   troisième lecture) ; sous Linux, le délai de gilrs `[à vérifier au lot entrees-L3]` ; **pour un
   programme** (l'injection), le temps de son appel, de l'acceptation à l'écriture de l'accord, non
   mesuré, **plus l'heure passée qu'il donne lui-même** par `at_ns` (un rejeu), au plus
   `input.inject.time_window_ms` (10 s par défaut). Le passage, qui voit dans l'ordre de la fusion un
   mouvement marqué après un accord qui suspend, le compte (`route.capture_after_break`, `ui.stats` ;
   essai `capture_after_break_counted`) ; le délai de lecture d'une manette sans heure à elle (gilrs,
   XInput, datés à leur lecture) ne se voit pas dans cet ordre et n'est pas compté, il est dit ici.
   **Face à Unreal : pas moins bien pour la manette** : il lit les manettes à part de la file des
   messages, une fois par image, avant la simulation (spec `presentation-et-latence.md` §4.1, étape 3),
   et sa caméra tourne donc encore jusqu'à une image après l'appui (simulation en pause, par XInput :
   comme lui, pas mieux) ; **pour l'injection, il n'a rien
   d'équivalent** (aucune injection par le chemin des appareils) : il n'y a rien à comparer.
**Ce qui n'est pas un reste, mais un coût moins bon qu'Unreal** (rien n'y est mal dirigé ni perdu) :
derrière **un raccourci non marqué `keeps_capture` dont la commande ne retire finalement pas la
capture** (ci-dessus, (i)), la caméra s'arrête de s + w à T + s + w, puis rattrape tout ; compté avec la
durée de l'arrêt (`route.capture_suspended_then_kept`, `ui.stats`).

**La « seconde chose à trancher » du brouillon disparaît** : le cas qu'elle nommait (le raccourci de
l'éditeur pendant une partie lancée, la caméra qui tourne encore jusqu'à un pas) est fermé par (i), et
C-7 n'y perd rien, puisque le mouvement capturé reste sommé à l'arrivée jusqu'à la touche.

**Que devient C-7.** **La caméra capturée** garde son âge et la relecture d'avant l'envoi : C-7 **reste
tenue par construction, à vérifier par le banc** (§12), sauf derrière un raccourci non marqué
`keeps_capture` dont la commande ne retire finalement pas la capture, où la caméra s'arrête jusqu'à la
publication de l'étape puis rattrape (le coût ci-dessus, moins bien qu'Unreal ; prix ci-dessous). Et
pendant une partie à la souris capturée sans
touche, aucun lot de routage ne part (« Ce qui ne réveille rien ») : le pas et l'image n'attendent rien.

**La caméra au curseur libre garde aussi sa relecture, quand rien ne peut la mal diriger** (M4). Le
mouvement d'un curseur libre au-dessus d'une vue de l'application va à l'application par le passage
(le pointeur peut quitter la vue, passer sur un bouton du HUD) ; la position d'un pointeur est un état,
et la relecture d'avant l'envoi la reprend pourtant, sans rien router, quand elle peut prouver qu'un
passage lancé à cet instant donnerait tout ce mouvement à l'application : (1) le dernier passage a
laissé le pointeur dans la **zone libre** d'une vue `game` (un rectangle d'au plus
`ui.route.free_zone_cells` cellules autour du pointeur, sans élément qui prend le pointeur, sans
capture ni prise), publiée dans le mot de zone de la fenêtre avec sa génération ; (2) le producteur
des positions de la fenêtre teste chaque position contre la zone publiée et tient son **relevé de
zone** (la génération qu'il teste, et le nombre de positions sorties) ; (3) le passage a publié à sa
borne, sous numéro de séquence, son **relevé** : le relevé de zone qu'il a lu, le compte des arrivées
qui ne sont ni un mouvement ni une position, la main et la géométrie qu'il a lues, qu'il ne s'est pas
arrêté, et la part des sommes d'origine qu'il a consommée. La relecture lit ces relevés et ajoute aux
sommes de l'application ce que les sommes d'origine ont reçu depuis la borne du passage **seulement
si** aucune position n'est sortie de la zone depuis, aucune touche ni aucun clic n'est arrivé, la main
et la géométrie n'ont pas changé, et le producteur teste bien la zone que le passage a notée ; sinon,
elle garde les sommes du passage (le cas d'avant, sans gain). Ce qu'elle ajoute est ce qu'un passage
lancé à cet instant donnerait à l'application sur les mêmes enregistrements visibles, **à un décalage
près** (n1) : le mouvement relatif vient d'un fil (les entrées brutes sous Windows, GameController sous
Apple) et la position d'un autre (winit) ; quand le pointeur sort de la zone à cet instant, la position
qui le dit peut n'être pas encore écrite, et la relecture peut montrer pour une image un mouvement que
le passage donnera ensuite au HUD : **la caméra fausse au plus une image, de ce seul mouvement**, que
l'image suivante, faite sur les sommes du passage, reprend ; aucune entrée n'en est mal routée (la
relecture n'écrit rien). La lecture du début de l'image suit la même règle. Coût : au producteur des
positions, une lecture sous numéro et une écriture par position, seulement quand une zone est publiée ;
au passage, au plus `ui.route.free_zone_cells` lectures de cellules quand le pointeur libre est sur une
vue `game` ; à la relecture, quelques lectures. **C-7 reste donc tenue par construction aussi au curseur
libre** quand le pointeur reste sur une partie libre de la vue, qu'aucune touche ni aucun clic n'arrive
et que l'interface de la fenêtre ne bouge pas (la scène du banc de C-7, demande 32) ; une touche ou un
passage sur le HUD désarme la relecture jusqu'au passage suivant (au plus un pas), et la caméra revient
alors au cas de la lecture du début de l'image, juste après le passage. **Quand l'interface bouge à
chaque image** (S5 : une barre qui glisse, une mise en page animée), la géométrie change à chaque image,
et la relecture est désarmée à chaque image : la caméra au curseur libre revient à la lecture du début
de l'image, qui reste celle d'avant ce design et au moins aussi fraîche qu'Unreal (sa caméra est mise à
jour à la fin du travail du monde) ; ce cas est publié sans seuil par le banc (§12). Essais
`free_cursor_camera_rereads_what_a_pass_would_route` (souris libre sur la vue, aucune autre entrée : la
relecture voit le dernier mouvement ; faute : ne pas relire), `free_cursor_excursion_over_hud_never_reaches_camera`
(le pointeur passe sur un bouton du HUD et revient entre deux passages : la relecture n'ajoute rien, le
passage ne donne à l'application que le mouvement au-dessus de la vue ; faute : ajouter les sommes
d'origine sans le relevé de zone), `free_cursor_reread_disarmed_by_a_key`. Essais de la capture déjà
écrits : `captured_motion_reaches_camera_before_routing`, `captured_motion_summed_once`,
`capture_given_and_taken_only_by_interface`, `app_key_and_click_keep_system_order`. **Une souris
injectée par commande** (`input.event.simulate`, la série A du protocole de C-7) suit le même chemin
qu'une souris réelle : sous capture, l'injection avance elle-même les sommes capturées (§3.22) ; au
curseur libre, elle avance les sommes d'origine que lit le relevé : les séries A et B mesurent le même
chemin (PIL-13).

**Ce que coûte la voie choisie, et ce qui reste de retard face à la voie écartée** (DEC-279 ; mesure :
`bench/latence`, scénarios « touche de l'application » avec et sans le module `ui`, et « touche après
un clic d'interface », §12 ; rien n'est mesuré à ce jour) :

Les mots : T est la période d'une image (16,7 ms à 60 images par seconde), P celle d'un pas
(8,3 ms à 120 pas par seconde), **s** le temps que met l'étape d'une image à publier sa main, compté du
lancement de l'image (du lancement au départ de l'étape quand rien ne peut changer la main, jusqu'à la
fin de sa sous-étape 3 sinon ; borné par le budget de l'étape ; non mesuré), **g** le temps qu'elle met à
publier sa géométrie, compté de même (jusqu'à la fin de sa sous-étape 7, la mise en page comprise ;
g ≥ s ; borné par le budget de l'étape ; non mesuré), **w** un saut de lot (le
réveil du conducteur, de l'ordre de 50 µs au p99 sur la machine de mesure, mesuré pour le seul réveil :
43 à 53 µs, `frame.md` §3.5 ; puis un worker, et le passage, non mesurés).

- **par entrée** : une lecture de cellule ou de la table de la main, et la copie de l'enregistrement
  (64 octets) dans l'anneau routé ou dans la boîte d'arrivée ; aucune allocation (anneaux et tables
  réservés à l'installation du module et à l'ouverture de la racine) ; aucun verrou ; **rien ne bloque
  une image** : le passage ne lit de l'étape que ce qu'elle a publié, et ne l'attend jamais ;
- **par lot** : rien quand aucune entrée qui compte n'est arrivée (le conducteur lit un compte
  atomique) ; sinon, un saut de lot w avant le lot de pas et avant le lot d'image ; **l'image part donc
  plus tard de w** chaque fois qu'une entrée qui compte est arrivée depuis le passage d'avant, et d'un
  passage de plus si un passage de pas est déjà en vol quand elle est due ; jamais pendant une partie à
  la souris capturée sans touche, ni pour un mouvement dans une zone calme ;
- **le retard d'une entrée de l'application, face à la voie écartée** : (i) w, à chaque pas et à
  chaque image où une entrée qui compte arrive (le scénario « touche de l'application », avec et sans
  interface, en donne le chiffre) ; (ii) **derrière une entrée de l'interface qui fait attendre** :
  au mieux s + w (l'entrée arrive avant la borne d'une image, le passage qui précède cette image la
  route, l'étape la lit et publie) ; **au pire T + s + w** (elle arrive juste après la borne de lecture
  du dernier passage d'avant la borne, ou est routée après une main publiée au départ de l'étape : elle
  attend la main de cette image, puis est lue par l'étape de l'image suivante, qui publie la main qui
  en résulte), soit, si l'étape publie sa main avant la moitié de l'image (s ≤ T/2), **environ une
  image et demie au pire** (≤ 25 ms à 60 images par seconde) ; au pire, s + w de plus qu'Unreal, qui
  lit les deux au début de l'image suivante et applique la réponse du bouton avant la touche (au plus T
  chez lui) : **moins bien que lui de s + w dans ce pire cas** (au mieux, s + w ici contre une attente jusqu'au début de l'image suivante chez lui ; rien n'est mesuré) ; l'entrée de l'application, routée,
  attend ensuite le pas suivant, comme sans interface ; (iii) **arrivée autour du début d'une image**
  (après la borne de lecture du dernier passage d'avant la borne, et avant la publication de la main) :
  elle attend au plus s + w, plus la durée de ce passage, et ne perd un pas que si une frontière tombe
  dans cet intervalle (au plus P de plus) ; quand rien ne peut changer la main, la main est publiée au
  départ de l'étape et l'intervalle se réduit au début du lot d'image ; (iv) dans un
  lot de rattrapage de plusieurs pas, une entrée arrivée pendant le lot attend le lot suivant ; (v) à la
  relecture d'avant l'envoi (`presentation.md` §3.11), une touche et un bouton sont ceux du passage du
  début de l'image : la relecture ne leur apporte plus rien, soit jusqu'à la durée de la préparation de
  l'image ; le mouvement capturé garde la relecture, et le curseur libre aussi tant que le pointeur
  reste dans la zone libre de la vue, qu'aucune touche n'arrive et que l'interface ne bouge pas ; (vi) au
  repos, un passage au plus par `ui.route.rest_min_interval_us` ; (vii) **un clic qui attend la mise en
  page** (S5) : un clic, une molette, une flèche ou une navigation à la manette, dans une fenêtre dont
  l'interface bouge à cette image, routé après la publication de la main et avant celle de la géométrie,
  attend **jusqu'à g + w au lieu de s + w**, et ce qui le suit attend derrière lui, dans l'ordre ; un
  clic pour l'application ne perd un pas que si une frontière tombe dans cet intervalle (au plus P de
  plus) ; un clic pour l'interface n'y perd rien de visible (l'étape suivante le lit de toute façon) ;
  Unreal lit ce clic au début de l'image suivante, sur la grille peinte à cette image : la même grille
  qu'ici, où il part au plus g + w après la borne, donc plus tôt : **pas moins bien que lui** (q1 de la
  quatrième lecture ; t7 le disait à tort) ;
  **quand l'interface bouge à chaque image** (une animation de mise en page), cela vaut pour chaque clic
  arrivé entre la borne et la fin de la mise en page, soit à peu près une part g/T des clics, et la
  relecture du curseur libre est désarmée à chaque image ; un pointeur capturé par une vue de
  l'application ou pris par l'interface n'attend jamais la géométrie ; (viii) **une fenêtre réduite ou
  sans sortie** : une entrée qui fait attendre y est servie par un lot d'étape sans image, au plus un par
  `ui.route.rest_min_interval_us`. C'est l'**exception à EX-11** (« l'âge d'une entrée ne dépend
  pas de son genre ») que le mainteneur a acceptée (DEC-279), écrite à la ligne `EX-11` de
  `presentation.md` ; l'essai `input_age_same_for_every_kind` garde sa borne sans module `ui`, et
  l'essai `input_age_with_router` (lot `entrees-porte`) borne l'âge avec lui, à la formule ci-dessus.
  Elle remet, pour une touche de l'application, une part du défaut GUI-F17 d'Unreal (une entrée lue une
  fois par image), que la spec demande d'éviter (§17.1) : derrière une entrée de l'interface qui fait
  attendre, et à la relecture d'avant l'envoi ;
- **la caméra capturée derrière un raccourci non marqué `keeps_capture` dont la commande ne retire
  finalement pas la capture** (l'éditeur pendant une partie lancée) : arrêtée de s + w à T + s + w,
  puis elle rattrape tout le mouvement d'un coup, rien n'est perdu ; **moins bien qu'Unreal**, dont la
  caméra ne s'arrête pas (S4) ; un raccourci marqué, ou neutre, ne l'arrête jamais ;
- **une commande `ui.*`** prend effet à l'étape d'interface suivante : au plus une période de l'écran
  plus le temps jusqu'à la sous-étape 1 (environ 17 ms à 60 Hz), au lieu d'un pas plus 500 µs (demande
  31 à `commandes.md`) ;
- **au repos** : aucun lot tant que la souris bouge dans une zone calme ; un lot quand elle change
  d'élément sensible, au plus un par période de l'écran ; un lot quand un anneau de producteur est à
  moitié plein d'entrées qui ne comptent pas (à 1 000 Hz et `input.ring_span_ms` à sa valeur, une
  fois toutes les quelques secondes).

**Ce que cette reprise a gagné sur le brouillon, sans rouvrir de reste** (C) : le passage ne s'arrête
que pour une entrée qui **active** un élément qui peut changer la main, selon sa déclaration, et jamais
pour un raccourci marqué `hand_neutral` ni pour un rôle qui ne change jamais la main ; l'étape publie
sa main **à son départ** quand rien ne peut la changer, sinon après sa sous-étape 3 au lieu de la
sous-étape 7 (s plus court : la mise en page, le texte et la grille sortent de l'attente) ; la
publication **relance** le passage aussitôt (le brouillon attendait le passage suivant, jusqu'à un pas
de plus : l'attente au pire passe d'environ 1,6 image à environ 1,5) ; les entrées qui ne comptent pas
ne font partir aucun lot (zéro lot pendant une partie à la souris capturée sans touche, zéro lot au
repos tant que la souris ne change pas d'élément sensible, là où le brouillon en lançait un par
période de l'écran) ; la caméra au curseur libre garde sa relecture dans le cas prouvé. **Le prix qui
reste** est celui de la liste ci-dessus ; rien n'en est mesuré.

- **ce que ce routage fait mieux qu'Unreal** (règle 2 ; seulement ce qui est vrai et a sa mesure ou
  son essai, m3) : il ne tourne pas quand rien n'arrive, ni quand la souris bouge sans rien changer,
  là où Unreal relève ses messages à chaque image (`ui.stats`, passages à zéro au repos,
  `bench/interface-au-repos`) ; une entrée sans destinataire est comptée et lisible
  (`ui.input_unclaimed`, essai `stats_report_unclaimed_entries`), là où Unreal la perd sans trace ;
  Échap qui ferme une surface rend la lettre suivante au focus de l'historique, là où Unreal la perd
  (essai `escape_closes_then_letter_goes_to_the_returning_focus`) ; une entrée arrivée après l'heure
  d'un appui long attend que l'étape ait décidé de lui (essai `long_press_menu_then_letter_goes_to_it`) ;
  la caméra à la souris capturée garde la relecture d'avant l'envoi, qu'Unreal n'a pas (sa caméra est
  mise à jour à la fin du travail du monde, `frame.md` §3.12 ; `bench/latence`, scénario « caméra
  capturée », contre la borne calculée d'Unreal que publie le protocole de C-7) ; l'âge de chaque
  entrée, porté par son enregistrement jusqu'à la commande de l'application, se lit dans le relevé de
  la frontière (`presentation.md` §3.10). Garder l'ordre d'une touche et d'un clic n'est **pas** un
  gain sur Unreal, qui traite aussi ses messages un par un : c'en est un sur la voie écartée.

**Chaque cas, rejoué** (la liste de la conformité DEC-279, point 1, et les cas de même famille ; « la
main » : la table publiée ; « attend » : jusqu'à la publication nommée, que le passage relance) :

| Cas | Qui décide | Où attend la suite | Essai |
|-----|------------|--------------------|-------|
| Tab, puis une lettre ; deux Tab, puis une lettre | le passage (voisins de Tab) | rien n'attend | `tab_then_letter_same_image_goes_to_field`, `two_tabs_then_letter_goes_to_the_second_field` |
| un clic dans un champ, puis une lettre ; Tab hors d'un champ vers l'application | le passage (la grille : prend le focus) | rien n'attend | `click_in_field_then_letter_same_image_goes_to_field`, `tab_out_of_field_then_letter_goes_to_game` |
| Échap qui ferme une surface qui ne refuse jamais, puis une lettre | le passage (l'historique du focus) | rien n'attend | `escape_closes_then_letter_goes_to_the_returning_focus` |
| Échap sur une surface qui peut refuser ; une validation refusée | l'étape | la main de l'image qui traite Échap | `escape_on_refusing_surface_waits`, `refused_close_then_letter_stays_in_dialog` |
| le relâché qui finit une prise, puis un clic | le passage | rien n'attend | `capture_end_then_click_goes_under_pointer` |
| un relâché, une répétition, un appui tenu pendant que la main change | le passage (boutons tenus) | rien n'attend | `release_follows_its_press`, `key_repeat_follows_its_press` |
| un bouton activé au relâché, à l'appui, à Espace, à Entrée, puis une lettre | l'étape | la main de l'image qui le traite | `release_activates_then_letter_goes_to_new_window`, `button_opens_window_then_letter_goes_to_it` |
| un double clic sur une rangée qui ouvre, puis une lettre | l'étape | idem | `double_click_opens_editor_then_letter_goes_to_it` |
| un raccourci qui joue une commande, puis des lettres ; un raccourci `hand_neutral` | l'étape ; le passage pour le neutre | idem ; rien n'attend pour le neutre | `shortcut_opens_palette_then_letters_go_to_it`, `hand_neutral_shortcut_never_holds` |
| la personne marque `hand_neutral` un raccourci qui ouvre une palette (T3) | le registre des raccourcis, à l'enregistrement | refusé (`ui.shortcut_neutral_mark_refused`) : le raccourci fait attendre, la lettre suivante va à la palette | `hand_neutral_refused_on_unlisted_command` |
| un appui long, un dépôt, une action d'assistance, une fermeture de fenêtre | l'étape | idem | `long_press_menu_then_letter_goes_to_it`, `drop_then_letter_goes_to_the_opened_dialog` |
| un rôle qui ne déclare rien | l'étape | à l'appui et au relâché | `undeclared_role_holds_on_press_and_release` |
| un élément au-delà de la table ; une cellule pleine | l'étape (question de choix) | la réponse publiée avec la main | `focus_map_overflow_holds_never_misroutes`, `exact_hit_question_answered_by_next_publication` |
| une minuterie ou une commande qui ouvre un dialogue pendant l'étape ; une lettre arrivée après le lancement de l'image, ou pendant le dernier passage d'avant la borne sans qu'il l'ait vue ; un passage de pas qui part pendant l'étape | l'étape | la main de cette image : le passage ne route rien du tout avant elle | `pass_during_stage_waits_for_its_publication`, `timer_opens_dialog_then_letter_goes_to_dialog`, `command_opens_field_then_letter_goes_to_field` |
| un passage en vol quand l'image est due | le conducteur | la borne attend sa fin ; aucun lot de routage entre la borne et le lancement | `image_bound_set_before_image_lot`, `no_routing_lot_between_bound_and_launch` |
| une lettre routée par un passage fini avant la borne, son champ fermé par l'étape | le passage d'avant l'image | lue par l'étape avant la fermeture | `letter_before_close_is_read_before_the_close` |
| la main publiée au départ de l'étape, puis une entrée qui fait attendre routée pendant que la sous-étape 1 lit | l'étape suivante (la boîte lue jusqu'à la marque du départ) | la main qui porte une marque au-delà de cette entrée ; une relance plus tôt ne route rien | `stage_reads_inbox_up_to_its_start_mark`, `held_pass_resumes_only_on_its_answer` |
| un passage qui lit la main d'avant et pose « reste à router » juste après la dernière publication de l'étape, au repos | le passage (il relit) ou l'étape (elle voit « reste à router ») | jamais la prochaine arrivée : l'un des deux relance | `pending_set_after_publication_is_never_missed` |
| une publication de l'étape pendant qu'un lot de routage est en vol, le passage de ce lot ayant lu la main d'avant (T1) | le conducteur (réveil retenu) | un lot part à la fin de celui en vol, sans condition d'arrivée ; jamais de relance sur le seul « reste à router » | `publication_during_routing_lot_relaunches_at_its_end` |
| deux images en vol ; deux étages de sortie avec une étape chacun | le conducteur (il ne pose une borne qu'en tenant l'état de l'étape) | la borne suivante après la main précédente ; aucun routage tant qu'une borne est ouverte | `image_bound_set_before_image_lot` (variante à deux étages, quand ils existeront) |
| la fenêtre réduite pendant que l'étape tourne dans un lot d'image, un passage arrêté pendant elle (T2) | le conducteur (l'état de l'étape, une seule entrée possédée) | le lot d'étape sans image attend la fin du lot d'image, puis part si « reste à router » est encore posé | `stage_only_lot_never_overlaps_image_lot` |
| plusieurs racines sur un même étage (t3) | un seul nœud de l'étape | `hand_published` posé après la main de toutes | `hand_published_after_every_root` |
| `ui.root.open` ; une racine fermée par l'interface pendant qu'une entrée l'attend | l'étape suivante | sa main ; la réponse est publiée, l'entrée comptée non prise | `root_open_changes_hand_at_next_stage`, `held_pass_resumes_only_on_its_answer` |
| `ui.root.close` par une commande, une lettre déjà routée vers un champ de la racine (t5) | l'étape suivante (boîte lue, puis fermeture) | la lettre livrée au champ, puis la racine fermée | `letter_routed_before_root_close_reaches_its_field` |
| un clic dans une fenêtre dont la géométrie change à cette étape ; l'interface qui bouge à chaque image | le passage, sur la géométrie de cette image | la géométrie de cette image (prix (vii)) | `click_waits_for_geometry_of_its_image` |
| un clic sous une capture de l'application ou une prise de l'interface | le passage | rien n'attend la géométrie | `captured_or_held_pointer_never_waits_for_geometry` |
| une partie en pause, la souris sur sa vue, un clic de l'éditeur | le passage (anneau routé plein versé) | rien n'attend l'application | `paused_app_never_blocks_ui_routing` |
| Entrée enfoncée et relâchée, « a », puis plus rien | l'étape, puis le passage relancé | une publication, jamais plus | `held_pass_resumes_without_new_arrival`, `held_entry_always_requests_an_image` |
| une entrée qui fait attendre vers une fenêtre réduite, ou sans sortie (essais, `ui.input.simulate`) | l'étape, dans un lot d'étape sans image | sa main | `held_entry_with_hidden_window_is_answered`, `held_entry_without_output_is_answered` |
| l'arrêt du moteur pendant une attente | personne | rien à router | — |
| l'arrêt du module `ui` pendant une attente, quelle qu'en soit la cause, son propre arrêt compris ou non (T4) | l'hôte des modules retire le routeur ; la frontière | tout ce qui attendait et tout ce qui suit va à l'application, dans l'ordre, comme sans interface ; la boîte part avec l'interface | `router_removed_while_held_delivers_in_order`, `router_removed_when_ui_fails_while_held` |
| une touche tenue dont le relâché attend derrière un arrêt | la minuterie de l'étape, sur `routed_until` | la publication suivante | `nav_repeat_never_fires_past_a_pending_release` |
| un raccourci de l'éditeur qui reprend la souris pendant une partie lancée | le producteur des touches baisse le mot (même fil que la souris) ; l'étape décide de la touche | le mouvement qui suit attend le passage | `break_chord_stops_camera_at_once` |
| un raccourci marqué `keeps_capture` pendant une partie lancée ; un raccourci non marqué qui garde finalement la capture ; un accord qui ne suspend pas (P seul quand Ctrl+P suspend) | l'étape ; le producteur ne suspend pas, suspend, ne suspend pas (la table tient chaque accord d'une touche et de modificateurs, t6), sauf si le producteur ne connaît pas les modificateurs tenus (`[à vérifier au lot entrees-L4]`) : il suspend alors, par le repli | la caméra continue ; s'arrête puis rattrape (moins bien qu'Unreal, compté) ; continue, ou, par le repli, s'arrête à chaque appui puis rattrape (compté, `route.capture_break_fallback`) | `keeps_capture_shortcut_never_stops_camera`, `keeps_capture_refused_on_capture_command`, `break_table_holds_every_chord` |
| une capture retirée par une commande, une minuterie, une couche modale | l'étape, à l'instant | le mouvement d'après attend le passage | `stage_lowers_capture_at_decision` |
| la molette sous capture ; un clic ou une touche pendant la capture | le producteur (sous le mot) ; le passage | dans l'ordre | `captured_wheel_follows_capture_word`, `app_key_and_click_keep_system_order` |
| un accord injecté, ou un bouton de manette, qui suspend la capture pendant que la souris réelle bouge | le fil de l'accord, puis le passage | **le reste (1) ci-dessous** | `capture_after_break_counted` |
| le curseur libre sur une vue, à la relecture ; le pointeur qui sort de la zone à cet instant | les relevés, prouvés | rien, ou le cas d'avant ; **le reste (2) ci-dessous** | `free_cursor_camera_rereads_what_a_pass_would_route`, `free_cursor_excursion_over_hud_never_reaches_camera` |
| une touche que personne ne prend | le passage | comptée, jamais donnée | `key_nobody_takes_is_counted_never_twice` |

**Ce qui reste, et rien d'autre.** Une entrée n'est jamais perdue faute de destinataire sans être
comptée, jamais donnée deux fois, jamais à une surface fermée, jamais à une autre main que celle que
l'interface a décidée pour elle, dans l'ordre de la fusion : la promesse EX-14 de `presentation.md`
(« un appui plus bref qu'une image n'est jamais perdu ; ordre gardé ») est tenue **sans exception**,
l'interface installée comme sans elle (l'application, elle, perd ce qu'elle perdrait sans interface
quand son anneau déborde : `input.routed_full`). **Pour chaque touche, chaque bouton, chaque clic, la
molette hors capture et le texte, il n'y a aucun reste** : chacun attend que l'interface dise à qui il
va, quand un passage tourne pendant une étape (il ne route rien), quand la main est publiée au départ
de l'étape (la boîte lue jusqu'à la marque), quand l'étape ne tourne pas (le lot d'étape sans image),
quand l'application ne lit plus (l'anneau routé plein versé), quand un passage est relancé trop tôt (il
ne route rien), quand une publication arrive pendant un lot de routage (le réveil retenu), quand la
fenêtre se réduit pendant une étape (une seule étape à la fois), quand le module `ui` s'arrête (tout
va à l'application, dans l'ordre). **La liste unique des restes** (t11 ; « Ce qui reste de la capture »
et la relecture du curseur libre, plus haut, y renvoient) : **deux cas, qui ne touchent que le
mouvement de la souris, jamais un appui**, chacun à sa vraie taille et compté, et **tous deux propres
à la voie choisie pour la souris**, que le mainteneur tranche (§13.11 (1), T6 : si la souris attend
elle aussi, il n'en reste aucun) : (1) **sous capture, un accord qui la suspend venu d'un autre fil
que la souris** (une manette, une injection) : la caméra tourne encore pendant le délai de lecture du
fil de l'accord, environ 8 ms pour une manette en repli sous Windows, jusqu'à une image quand la
simulation est en pause, et, pour un programme, le temps de son appel plus l'heure passée qu'il donne
lui-même (« Ce qui reste de la capture », plus haut, avec la comparaison : Unreal, qui lit les manettes
une fois par image, ne fait pas mieux pour la manette ; il n'a pas d'injection) ; c'est l'incertitude
que la fusion a, pour toute entrée, entre deux fils (`presentation.md` §3.10) ; (2) **au curseur libre,
la relecture d'avant l'envoi** peut montrer pour une image un mouvement que le passage donne ensuite au
HUD, quand le pointeur sort de la zone à cet instant, sur le décalage des deux fils du mouvement et de
la position ; l'image suivante le reprend, et aucune entrée n'en est mal routée : **moins juste
qu'Unreal sur ce seul mouvement** (il n'a pas cette relecture, donc pas ce décalage), mais une caméra
plus fraîche. **Ce qui n'est pas un reste mais un coût moins bon qu'Unreal**, rien n'y étant mal dirigé :
la caméra arrêtée derrière un raccourci non marqué `keeps_capture` dont la commande garde finalement
la capture, de s + w à T + s + w (S4), et de même derrière un accord qui n'a pas de bit dans la table,
ou derrière une touche seule d'un tel raccourci quand le producteur ne connaît pas les modificateurs
tenus (le repli de q5, `route.capture_break_fallback`) ; les autres sont au prix (« Ce que coûte la voie
choisie »).
Enfin, **la règle suppose un code qui dit vrai** : les rôles (une liste fermée, vérifiée à l'inscription,
`role_hand_declaration_matches_its_intents`) et les listes des commandes neutres et des commandes qui
touchent la capture, que seul le code d'un module remplit ; la personne ne peut rien déclarer à tort
(ses marques sont refusées hors de ces listes, `hand_neutral_refused_on_unlisted_command`,
`keeps_capture_refused_on_capture_command`) ; un module dont le code inscrit à tort une commande est en
défaut : compté et nommé au journal (`route.declared_neutral_changed_hand`,
`route.declared_keeps_capture_released`), et **dans ce seul cas une touche qui suit peut aller au
mauvais endroit**. Hors de cela, ni pour le clavier et la souris réels, qui partagent leur fil (sous la
règle acceptée par `entrees-L4`, `[à vérifier à ce lot]`), ni pour rien de ce que décide l'interface,
il n'y a de reste.

**Ce que l'application ne voit pas, et les vues 3D.** La règle, écrite une fois :
ce que le passage donne à l'interface n'atteint jamais l'application, ni par l'anneau routé, ni par ses
sommes, ni par ses boutons tenus ; essais `ui_drag_does_not_move_game_camera` (un glisser de curseur d'interface
pendant qu'une commande de caméra lit le mouvement de la souris : la caméra ne bouge pas) et
`hud_press_is_not_a_game_press`. `Interaction` porte deux réglages d'entrée par élément :

- `moves` : `none` (défaut : l'interface ne voit que l'entrée et la sortie du pointeur), `over` (chaque
  mouvement sur l'élément va à l'interface, avec une demande d'image : une surface libre dont les
  câbles, les clés de courbe et les ports se survolent, alors que ce sont des traits et non des
  éléments ; une ligne de temps dont la tête suit le pointeur ; une vue de l'éditeur dont les poignées
  d'un manipulateur s'allument au survol, T-EDI-7), `captured` (seulement pendant une prise). Une
  surface libre qui demande `over` fait son propre choix sous le pointeur par son index spatial
  (§3.15.2) ; l'étape ne lit, pour le survol, que le dernier mouvement de chaque pointeur d'une image
  (les mouvements intermédiaires ne servent qu'au glisser), et les demandes d'image se fondent en une
  par image (`ImageRequestHandle`) : une souris à 8 000 Hz sur une surface ne coûte qu'une image par
  image affichée ;
- pour un élément `View` (une vue 3D posée dans l'interface), `input_owner` : `ui` (la vue de
  l'éditeur : caméra, sélection et manipulateurs sont des outils de l'éditeur, joués par ses commandes ;
  défaut d'une vue posée par un composant de l'éditeur) ou `game` (l'image d'un jeu montrée dans
  l'interface, et toute vue d'un jeu : sous elle, le pointeur va au jeu comme hors de l'interface ;
  défaut d'une vue d'un jeu) ; une vue `game` qui a le focus (on a cliqué dedans) laisse le clavier au
  jeu : sa table de touches prises est vide. Le propriétaire se change par `ui.element.prop.set`
  (`input_owner`). Les entrées de l'éditeur vers sa vue suivent ainsi le même chemin que tout autre
  élément ; ce que l'éditeur en fait (navigation, manipulateurs, choix par le tampon de visibilité)
  est à `editeur.md`.

**Le routage : dans le passage, puis la livraison dans l'étape.** Le passage décide la cible, dans cet
ordre : la prise du pointeur d'abord (par l'interface ou par une vue de l'application), puis la
modalité (une racine bloquée par une modale ne reçoit rien ; dans un jeu, la couche modale d'abord),
puis l'élément sous le pointeur ; touches et texte au focus du joueur, puis aux raccourcis de la portée
(ci-dessous). L'étape lit sa boîte d'arrivée dans l'ordre et livre chaque enregistrement à l'élément
marqué, puis le long du chemin vers la racine, chaque composant pouvant répondre « pris » par son
intention ; une touche que ni le focus ni la portée n'emploient est abandonnée et comptée, jamais
réécrite pour l'application. Les rappels des composants tournent ici, jamais dans la peinture
(INV-9). Le passage, la capture et le chemin sous le pointeur sont écrits au lot `ui-entrees` ; la
modalité, ce qui s'ouvre par-dessus le contenu et la session de glisser s'y branchent par des points
d'accroche du routage, remplis par leurs lots (§14). Une liste ou un menu ouvert dans une fenêtre du
système est une racine à part : le système envoie le pointeur à la fenêtre qui est dessous, chaque
fenêtre a son instantané, et le passage route chaque enregistrement par la fenêtre qu'il nomme.

**L'origine d'une entrée, et l'accord d'une personne** (DEC-270, DEC-274 ; `commandes.md` §3.9.2).
Chaque événement de l'interface porte son **origine** (`InputOrigin`), posée par le producteur qui
l'écrit, jamais par l'étape, et que rien ne réécrit ensuite :

- `Person` : un enregistrement venu d'un appareil réel (souris, clavier, manette, toucher, stylet), par
  le fil principal, le fil des entrées brutes, les gestionnaires de manettes ; une **action
  d'assistance** remise par l'adaptateur du système (un lecteur d'écran, un contrôle par la voix, passés
  par l'interface d'accessibilité du système, §3.17) ; la réponse du système à un **geste d'une
  personne** sur ce qu'il a montré lui-même (rangée choisie dans un menu du système, bouton d'une alerte
  du système, boîte de fichiers validée, notification touchée), écrite par la couche du système
  (`SystemUiAnswer`, `presentation.md` 14.1) ;
- `Session(id)` : tout ce qui est injecté par une commande (`input.event.simulate`, `ui.input.simulate`,
  `ui.drag.simulate`) ou joué par une commande `ui.*` qui agit sur un élément (`ui.element.activate`,
  `ui.element.set`, `ui.menu.choose`, `ui.raised.open`) ; **et toute réponse que la couche du système
  écrit à cause d'une commande** (une alerte fermée par `system_ui.alert.destroy`, un menu fermé par
  `system_ui.context_menu.destroy`, une boîte annulée par `system_ui.file_dialog.destroy`) :
  `presentation.md` 14.16 le tient de son côté (« une réponse écrite par une commande porte toujours
  `Session`, jamais `Person` »), et aucune commande ne répond une alerte (14.6). L'identifiant est celui
  de la **session qui a appelé** la commande (une connexion MCP, HTTP, le terminal, un essai, un rejeu).

Trois règles en découlent :

1. **Une commande jouée par l'interface garde l'auteur et les droits de l'origine.** L'intention d'un
   élément devient une commande jouée sous la session de l'interface (celle de la personne devant
   l'éditeur, `commandes.md` §3.9.2) **seulement** si l'événement est d'origine `Person` ; sinon, sous la
   session qui l'a injecté, avec ses portées à elle : un agent MCP qui « clique » sur un bouton obtient
   ce qu'il aurait obtenu en appelant la commande du bouton lui-même, ni plus ni moins (classe sous
   confirmation, `needs_confirmation`, refus). L'étape ne copie que l'identifiant de session, un mot :
   aucune allocation.
2. **Ce qu'une session a préparé joue sous elle, même si c'est une personne qui le déclenche.** Une
   personne qui touche une notification, valide une boîte de fichiers ou choisit une rangée ne prête pas
   ses droits à la session qui a posé la notification, ouvert la boîte ou fourni la rangée : **l'action
   d'un avis joue sous la session qui l'a posé** (`NoticeModel` garde son identifiant, un mot ; un avis
   posé par la personne ou par l'éditeur lui-même joue sous la session de l'interface ; **mais l'avis
   de fin d'une tâche lancée par une session** (un import lancé par un agent, par exemple), même posé
   par l'éditeur, **joue sous la session qui a lancé la tâche** : la tâche garde l'identifiant de sa
   session, et l'avis le reprend (m3 de la conformité ciblée ; essai
   `task_end_notice_plays_under_launching_session`) ; **la réponse
   d'une boîte de fichiers joue sous la session qui l'a ouverte** (§3.15.7) ; la rangée d'un menu fourni
   par une session (un panneau d'extension, P8) joue sous elle. Ainsi un agent en lecture seule qui pose
   un avis dont l'action est une commande `edit` n'obtient, au toucher de la personne, que
   `needs_confirmation`.
3. **L'accord d'une perte de travail n'accepte que `Person`, sans exception.** La confirmation d'une
   commande `loses_work` (§3.5) s'approuve par l'alerte du système, dont aucune commande n'écrit la
   réponse d'approbation, ou, là où l'alerte manque, par le bouton d'approbation de notre dialogue de
   repli, un élément marqué `person_only` : il ignore tout événement d'origine `Session`, et
   `ui.element.activate`, `ui.element.set`, `ui.input.simulate` et toute injection qui le visent sont
   refusés (`ui.needs_a_person`) ; même une session qui a `approve` (le terminal) n'approuve pas par un
   clic simulé : elle a son propre chemin, `t3dd confirm`, que `commandes.md` tient. Le droit `approve`
   de la session de l'interface ne sert donc qu'à un geste réel. **Et même un geste réel n'approuve pas
   par mégarde** : le bouton par défaut (celui qu'Entrée choisit) n'est jamais celui qui fait perdre le
   travail, le focus s'ouvre sur « Annuler », et le bouton qui approuve ne s'arme qu'après
   `ui.alert.arm_delay_ms` (§3.15.5, « Les alertes ») : une touche Entrée déjà en route quand une
   confirmation s'ouvre à cause d'un agent ne l'approuve pas.

| Chemin | Origine | Peut approuver une perte de travail ? | Peut jouer une commande sous les droits de la personne ? |
|--------|---------|:---:|:---:|
| souris, toucher, stylet sur le bouton qui approuve | `Person` | oui, après le délai d'armement | oui |
| clavier : Espace sur le bouton qui approuve, focalisé à la main | `Person` | oui, après le délai d'armement | oui |
| clavier : Entrée sur une confirmation qui vient de s'ouvrir | `Person` | **non** : le défaut est « Annuler » | — |
| manette (bouton de validation sur le bouton focalisé) | `Person` | oui, après le délai, le focus initial étant sur « Annuler » | oui |
| lecteur d'écran ou contrôle par la voix, par l'interface d'accessibilité du système | `Person` | oui (une personne qui s'en sert) | oui |
| bouton de l'alerte du système, appuyé par une personne | `Person` (écrit par la couche du système) | oui | oui, pour une alerte ouverte par l'interface de la personne ; sous la session qui l'a ouverte sinon (règle 2) |
| alerte, menu ou boîte fermés par une commande (`system_ui.*.destroy`) | `Session` | **non** : la fermeture répond le choix qui ne perd rien | **non** |
| action d'une notification touchée par une personne | `Person` pour le toucher | — (la confirmation, s'il en faut une, se redemande) | **non** : sous la session qui a posé l'avis (règle 2) |
| réponse d'une boîte de fichiers ouverte par une session | `Person` pour le choix | — | **non** : sous la session qui l'a ouverte |
| `ui.input.simulate`, `input.event.simulate`, `ui.drag.simulate` | `Session` | **non** | **non** |
| `ui.element.activate`, `ui.element.set`, `ui.menu.choose`, `ui.raised.open` | `Session` | **non** | **non** |
| rejeu d'entrées ou de commandes relevées | `Session` de qui lance le rejeu, jamais l'origine relevée | **non** : une confirmation `loses_work` se redemande | **non** |
| `t3dd confirm` au terminal | hors interface (`commandes.md`) | selon `commandes.md` §3.9.2 | — |
| un programme (une IA comprise) qui pilote l'ordinateur par l'accessibilité du système ou fabrique ses événements | `Person` | oui, **on ne peut pas l'empêcher** (ci-dessous) | oui |

Ce que ce design ne peut pas empêcher, dit comme `commandes.md` le dit de son terminal (et redit au
résumé) : un programme qui pilote l'ordinateur par l'interface d'accessibilité du système, ou qui
fabrique des événements du système sous le compte de la personne, passe pour une personne ; c'est le
modèle de menace de `commandes.md` §3.9.2, pas une voie du moteur. Essais : `simulated_input_cannot_approve`
(une connexion MCP joue `ui.input.simulate` sur le bouton d'approbation, puis `ui.element.activate` :
refus, rien de perdu), `ui_played_command_keeps_session_grants` (un agent en lecture seule clique un
bouton dont la commande est `edit` : `needs_confirmation`, comme s'il l'avait appelée),
`file_dialog_reply_keeps_caller_author`, `notice_action_keeps_poster_session` (un agent en lecture
seule pose un avis dont l'action est `edit` ; un toucher réel de la notification : `needs_confirmation`),
`command_written_answer_is_session` (une alerte fermée par `system_ui.alert.destroy` arrive d'origine
`Session` et répond le choix qui ne perd rien), `enter_never_approves_loses_work`,
`replay_runs_under_the_replaying_session`, `real_press_approves_only_once` (un vrai appui approuve, une
seule fois, le jeton n'est plus valable après).

**Chaque chemin rejoué après correction** (troisième passe de reprise) : appareil réel, assistance,
réponse d'alerte, de menu, de boîte et de notification, commande de fermeture, injection, commande sur
un élément, rejeu : aucun ne donne à une session les droits de la personne, et aucun sauf le geste
réel armé n'approuve une perte de travail. Le seul chemin ouvert est celui que le système lui-même ne
distingue pas (un programme qui se fait passer pour la personne auprès du système), dit ci-dessus.

**Le focus, par joueur** (`commandes.md` §3.18.2) : chaque joueur local a son élément focalisé, sa
portée et son historique (retour au précédent à la fermeture d'un menu). L'ordre de tabulation est
l'ordre du lien ordonné dans la portée, déterministe ; une portée modale le garde en boucle (piège
de focus d'un dialogue, charte §4.12). **Un appui hors d'un champ en saisie le valide**, même sur une
zone qui ne prend pas le focus (comme Unreal, `editeur.md` §18.5), avec la cause `focus_lost` ; le focus
va alors au **plus proche ancêtre sous le pointeur qui sait le recevoir** (spec `editeur.md` §18.5 ; s'il
n'y en a aucun, plus aucun élément n'a le focus), et c'est cet élément que nomme l'entrée de la grille de choix de
l'élément touché, pour que le passage de routage suive ce clic comme les autres (§3.7) ; essai
`outside_press_commits_the_field` (lot `ui-saisie-texte`). **La prise et le verrouillage du pointeur sont communs à la vue**
(une fenêtre n'a qu'un pointeur du système), comme chez Unreal ; le focus, la prise du clavier et de la
manette sont par joueur (EX-19 ; M5 de la seconde conformité ciblée).

**La navigation à la manette et aux flèches** (T-UI-9, EX-13, Q-11) : d'abord les **arêtes
explicites** de l'élément (`nav.up`, `nav.down`, `nav.start`, `nav.end`, par chemin stable), puis la
**recherche spatiale** sur les rectangles placés de la portée : candidats dans le demi-plan de la
direction, score = distance sur l'axe + `ui.nav.cross_axis_weight_permille` / 1 000 × écart sur l'autre axe, égalité
départagée par l'ordre du lien ; retour au début en fin de liste si la portée le dit. Même placement
que le dessin, aucun arrangement refait (EX-11). Les voisins des quatre flèches de chaque élément
focalisable sont calculés ainsi à la mise en page, seulement dans les portées où une place a changé,
et publiés dans la table de la main : le passage de routage les suit sans calcul (§3.7). Répétition à la tenue : `ui.nav.repeat_delay_ms`,
`ui.nav.repeat_ms`. Sélection initiale à l'ouverture d'un menu (XAG 112).

**Les gestes**, reconnus dans l'étape à partir de l'heure des enregistrements : clic, double clic
(`ui.pointer.double_ms`, lu du système quand il le donne), appui long (menu contextuel au toucher),
glisser après `ui.pointer.drag_threshold_px`, défilement par la molette (lignes ou pixels selon
l'appareil), défilement au doigt avec inertie (`ui.scroll.inertia_*`), pincement (zoom d'une surface
libre), pivot. Une inertie en cours tient une **activité de sortie** (`OutputActivity`, `frame.md`
amendement 22 point 3) jusqu'à l'arrêt, puis la rend : aucune image après.

**Les raccourcis** (charte §5.4, Q-18) : une table de données (`ShortcutTable`), chord → commande,
avec une **portée** (globale, une sorte de panneau, un champ de saisie), chargée et vérifiée hors de
l'image : deux liaisons en conflit dans une même portée sont refusées au chargement en nommant les
deux (`ui.shortcut_conflict`), comme les lignes de la carte d'entrées (`presentation.md` §3.10), et
un raccourci réservé par le système est signalé. `Mod` vaut ⌘ sous Apple et Ctrl ailleurs, une seule
touche logique. Un champ de saisie focalisé absorbe les touches, sauf les liaisons marquées
`global` ou `from_field`. Chaque liaison peut porter la marque `hand_neutral` (sa commande ne peut ni
ouvrir, ni fermer, ni déplacer le focus) ; sans elle, l'accord fait attendre le passage de routage
(§3.7, « Ce qui fait attendre »). **La marque n'est acceptée que sur une commande de la liste des
commandes neutres** (T3 de la troisième lecture), que tient le module `ui` : ses propres commandes
neutres, et celles qu'un autre module y inscrit avec ses raccourcis par défaut (annuler, rétablir,
copier, par `editeur.md`), par la même voie que la liste des commandes qui touchent la capture (§3.7,
(i)). Ailleurs, la marque est refusée à l'enregistrement, au chargement de la table comme par `ui.shortcut.set`, en
nommant la liaison et la commande (`ui.shortcut_neutral_mark_refused`) : la personne ne peut pas rendre
neutre un raccourci qui ouvre quelque chose. Elle est vérifiée à l'usage
(`route.declared_neutral_changed_hand`, le défaut du code d'un module). Essai
`hand_neutral_refused_on_unlisted_command` (faute : accepter la marque sur une commande hors de la
liste). Une liaison qui fait attendre peut porter à la place la
marque `keeps_capture` (sa commande ne change jamais la main de la vue qui tient la capture : la caméra
d'une partie lancée continue pendant qu'elle attend ; contrôlée de même, §3.7, (i)).
La touche affichée dans une bulle ou un menu est lue de cette table,
jamais écrite à la main. Les liaisons par défaut de l'éditeur sont à `editeur.md` ; la
personnalisation passe par `ui.shortcut.set` (portée `user`).

**Le texte et la méthode de saisie.** Quand un champ de texte prend le focus, l'étape demande à la
fenêtre d'allumer la saisie de texte et lui donne la **zone du curseur** (le rectangle du caret, pour
placer la fenêtre de candidats) ; elle l'éteint quand il le perd (`window.ime_default` éteint par
défaut dans un jeu, `presentation.md` §3.9). Le texte en composition (préédition) arrive avec sa
plage de curseur et s'affiche souligné dans le champ ; le texte validé remplace la sélection (§3.15.3).
Sous iOS et Android, ces deux voies passent par le lot `ui-plateforme-saisie-mobile` (§14), qui écrit
les chemins natifs que `presentation.md` a laissés à P3b.

**Le presse-papiers** (demandé par `presentation.md` §13.6). Jamais sur le fil de l'image : lire ou
écrire le presse-papiers peut attendre le système (sous X11, le propriétaire de la sélection répond
quand il veut). Un **service du presse-papiers** tourne sur une tâche de fond (bande `Deferred`) :
« copier » lui remet le texte (copié dans un tampon réservé) et l'étape continue ; « coller » lui
demande le texte, qui revient **une image plus tard** par la file des résultats de tâches de l'étape,
adressé au champ qui l'a demandé (s'il a perdu le focus entre-temps, le collage est abandonné et
compté). Formats : texte en P3b, par le presse-papiers du système (DEC-275, ligne 1). Les images et
les formats propres au moteur (un nœud de graphe copié, des entités) : DEC-275 veut d'abord le
système, ce qui permet de coller d'une fenêtre ou d'un éditeur à l'autre : **défaut retenu**
(question 16), sous un type à nous et en texte, servi par la couche du système (`presentation.md`
14.6, ligne « presse-papiers »). Là où le système n'accepte pas notre type, ils passent en interne,
dans le processus, et la capacité `[clipboard_formats]` le dit dans `ui.status`.

**Le curseur** est celui du système (`presentation.md` §3.18 : aucune image de retard) : l'élément
sous le pointeur dit sa forme (`Interaction.cursor`), l'étape la pose par `window.set` seulement
quand elle change.

**Les minuteries** (délai d'une bulle, clignotement du caret, survol qui ouvre un dossier après
600 ms, notification qui se ferme) sont des **demandes d'image datées** (`request_at`) : aucune image
avant l'heure, une image à l'heure, rien si la minuterie est annulée avant. Le caret clignote à
`ui.caret.blink_ms` (lu du système ; 0 = fixe ; fixe aussi quand `ui_access.reduce_motion` est vrai)
et seul son enregistrement change, dans la couche vivante (§3.11).

### 3.8 Le texte, les polices, les glyphes, les icônes, les messages

**La pile** (T-UI-3, DEC-192) : Parley pour la mise en lignes, le bidirectionnel, la sélection et
l'édition ; Fontique pour les polices du système et le repli écriture par écriture ; HarfRust pour
la mise en forme (ligatures, arabe lié, signes de la dévanagari) ; Skrifa pour les contours, calés
sur la grille ; ICU4X pour la segmentation, le bidirectionnel et les pluriels. Tout cela vit dans
`t3dd_ui_text`, derrière nos types (`TextService`, `ShapeKey`, `ShapedText`, `GlyphKey`) : le reste du
moteur ne nomme aucun type de Parley (DEC-102, réversible).

**Les polices.** Chargées hors de l'image, à la préparation du module et à la demande d'un repli :
la lecture d'un fichier de police est une tâche de fond (D13). Deux sources : les polices du
**système** (Fontique les énumère par CoreText, DirectWrite, fontconfig, le dossier du système
d'Android ; l'éditeur ne livre aucune police, comme l'éditeur web, charte §2.6) et un **jeu minimal
livré** avec un jeu, pour les plateformes où le repli du système manque ou trompe (consoles,
Android ; étude §2.3) : son choix et ses licences sont la question 9. Une écriture qui n'a pas
encore sa police chargée se forme avec ce qui est là, puis se reforme quand la police arrive
(`ui.text_late`, compté) : jamais d'attente.

**Formé une fois, gardé par contenu** (EX-9, contre `GUI-F13`). La clé de forme (`ShapeKey`) est
l'empreinte du texte (comparé ensuite en entier, sans allocation, comme l'aperçu le fait déjà), du
style résolu (police, taille en pixels physiques, graisse, axes de variation, chasse, chiffres
tabulaires, casse), de la langue, et, pour un texte qui revient à la ligne, de la largeur offerte
arrondie au pixel. Un texte sur une ligne se forme **sans** largeur : sa coupe avec points de
suspension se fait à la peinture, entre deux grappes de caractères (au début pour un chemin, charte
§2.6). Le cache est borné en octets (`ui.text.cache_bytes`) ; une entrée tenue par un élément vivant
(un compte par entrée, tenu à la création et à la destruction des éléments, sans `Rc`) n'est jamais
rendue ; les autres partent par ancienneté.

**Le formage sur tâches de fond.** À chaque étape, un petit budget de formage immédiat
(`ui.text.sync_budget_us`) sert les textes neufs et courts, pour qu'un libellé qui apparaît soit lisible
à la même image ; le reste part en tâches de la bande `Deferred` (`ordonnanceur.md`), dont l'étape
suivante prend les résultats. Un changement de langue ou d'échelle de texte reforme **en étalant**
sur plusieurs images (étude §2.12, niveau 5) : l'ancien texte reste affiché jusque-là (contre CL-9).

**Les glyphes : deux chemins** (T-UI-4, DEC-191).

| Chemin | Quand | Comment |
|--------|-------|---------|
| **atlas calé sur la grille** | un texte droit (ni tourné, ni en perspective, ni zoomé en continu) dont la taille en pixels physiques est au plus `ui.text.atlas_max_px` | contours de Skrifa calés sur la grille de pixels (léger : hauteurs et fûts verticaux sur la grille, chasse inchangée, le réglage que l'aperçu emploie déjà), tracés en couverture sur 8 bits **sur une tâche de fond**, à `ui.text.subpixel_steps` positions horizontales par pixel ; niveaux de gris par défaut, sous-pixels LCD en option (`ui.text.lcd`, brevets ClearType échus, étude §2.4) ; emoji en couleur dans une page RVBA |
| **courbes exactes** (méthode Slug : brevet US 10,373,352 versé au domaine public le 2026-03-17, shaders de référence publiés sous licence MIT ; nos shaders écrits d'après l'algorithme) | grandes tailles, texte tourné, en perspective, zoomé (surface libre, §3.15.2), panneaux du monde (P6b), animation d'échelle ; **et tout glyphe pas encore dans l'atlas** | contours en courbes du second degré (une cubique se coupe en quadratiques à la tolérance `ui.curves.cubic_tolerance_units`), rangés en **bandes** horizontales et verticales (au plus `ui.curves.max_bands`) dans un tampon de la carte ; le shader de fragments compte la couverture exacte par les courbes de sa bande ; **dilatation dynamique** d'un demi-pixel dans le shader de sommets (petites tailles, perspective) ; emoji en couleur par couches empilées (étude §2.4) |

La frontière entre les deux chemins (`ui.text.atlas_max_px`) et le gain réel de l'atlas sur les
courbes aux petites tailles se tranchent par `prep-ui-texte` (§13.2) ; si les courbes seules suffisent,
un seul chemin reste et l'atlas sort (DEC-191).

**L'atlas en pages, jamais vidé d'un coup** (contre `GUI-F9`, CL-8). L'atlas est un tableau de pages
(`ui.atlas.page_px`, règle lue sur la carte : la plus grande taille de texture admise, bornée ;
`ui.atlas.pages_max`) ; un glyphe y prend une place par un rangement en étagères. Chaque page note la
dernière image où l'un de ses glyphes a servi. Pleine, la page la **moins récemment servie** et non
servie depuis `ui.atlas.keep_ms` millisecondes est rendue et réemployée ; ses glyphes encore demandés
plus tard se retracent en tâche de fond et se dessinent en courbes d'ici là. Aucun élément n'est
invalidé : les tuiles déjà tracées gardent leurs pixels (§3.11). Une pression sur l'atlas
(`ui.atlas_pressure`) se compte et se dit.

**Les icônes sont des glyphes** (T-UI-5, charte §2.9, Q-9) : un jeu d'icônes est une table de
contours (tracés pleins à partir de données de chemin, ou faits de nos formes : traits, arcs,
anneaux, boîtes, comme les icônes de l'aperçu), rangés dans le même magasin de courbes que les
lettres ; une icône prend les deux mêmes chemins (atlas net aux cinq tailles de la charte à l'échelle
de l'écran, courbes exactes au-delà). Sa teinte (repos, survol, domaine, statut) est un jeton,
appliqué dans le shader : une icône n'est tracée qu'une fois quelle que soit sa couleur. Le jeu
d'icônes lui-même (ses dessins, leur licence) est à `editeur.md`. **Une icône peut être marquée
« directionnelle »** dans sa table (une flèche, un chevron, « suivant ») : dans une racine dont le sens
de mise en page est de droite à gauche, elle est **retournée par défaut**, dans le shader, sans autre
tracé (spec §17.6, GUI-F40 ; M5 de la seconde conformité ciblée) ; essai `rtl_flips_directional_icons`.

**Les messages** (T-UI-10, charte §6, Q-15). Aucun texte d'interface en dur : un élément porte une
clé (`text_key`, `scene.md` §3.22.2), résolue par le service de messages (Fluent derrière nos types,
pluriels et formats par ICU4X ; MessageFormat 2 plus tard sans toucher aux écrans) dans la langue de
la racine. Les quinze langues de la charte, l'arabe de droite à gauche, la langue de référence
française, un chargement par langue à la demande (hors de l'image). Une **pseudo-langue** (textes
allongés de `ui.locale.pseudo_growth_permille`, accents, droite à gauche forcée) sert le contrôle
automatique : chaque écran d'exemple passe sans texte coupé ni texte resté en dur (essai
`pseudo_locale_every_screen`). Un texte qui vient des données (un nom d'entité) n'est pas une clé : il
est marqué comme donnée, jamais traduit.

### 3.9 Les styles par jetons, les thèmes, les densités

**Un jeton est un réglage** (règle n°4, DEC-019, DEC-081). Chaque valeur de la charte devient un
réglage déclaré, dont le **défaut est la valeur de la charte** (sa provenance : Trillion3D, T3D-9) :
les couleurs de surface, de texte, d'accent et d'états, les teintes de domaine, les axes, par thème
(`ui.theme.dark.*`, `ui.theme.light.*`) ; les gabarits par densité (`ui.metric.comfortable.*`,
`ui.metric.compact.*`) ; les rayons, les bordures, les ombres ; les styles de texte (taille, graisse,
famille, casse, interlettrage, chiffres tabulaires) ; les durées de mouvement. Le thème actif, la
densité, l'accent personnel et l'échelle de texte sont de portée **utilisateur** (EX-35 de la
charte ; `reglages.md`), le reste de portée projet. Le détail est au §9, « Réglages ».

**Les éléments nomment des jetons, jamais des valeurs.** Un élément porte des numéros de jetons
(`TokenId`, 16 bits) ; les couleurs résolues vivent dans une **palette** (un petit tampon de la carte,
une entrée par jeton) que le shader lit. Changer de thème ou d'accent, c'est réécrire la palette
(quelques kilo-octets) et retracer les tuiles : **aucun élément n'est relu ni repeint sur le
processeur**. Un accent choisi par l'utilisateur recalcule ses dérivés (encre, contenu, survol) par
la règle de contraste de la charte §2.3 (blanc dessus au moins 4,5:1, trait au moins 3:1), écrite une
fois (`derive_accent`). Une densité change les gabarits, donc la mise en page des racines, étalée.

**Les états ne bougent rien.** Le style d'un état (repos, survol, appui, focus visible, choisi,
refusé) ne porte que des jetons de **peinture** (couleur, opacité, teinte d'icône) : le type
`StateStyle` n'a aucun champ de taille, de marge ni de police. Un survol ne peut donc salir que le
dessin (contre CL-2).

**Contrastes contrôlés.** Les paires que la charte mesure (texte sur panneau, `muted` sur châssis,
blanc sur accent, glyphe de domaine sur panneau…) se déclarent avec leur minimum ; l'essai
`theme_contrasts_meet_minimums` les vérifie pour chaque thème, et `ui.check.access` (§9) les revérifie
sur la palette effective, accent personnel compris (charte Q-26). Deux thèmes à fort contraste
(`contrast_dark`, `contrast_light`, au moins 7:1 pour le texte, XAG 102) existent comme mécanisme ;
leurs valeurs sont à `editeur.md` (la charte n'en a pas).

### 3.10 Le dessin : des instances calculées dans le shader

**Un enregistrement d'instance par primitive**, de 64 octets (`UI_INSTANCE_BYTES`, constante de
format), écrit par `paint` dans la plage de l'élément (`PaintRange`), sans sommet généré sur le
processeur (Q-5, contre spec §10 : 4 à 16 sommets par rectangle) :

| Champ | Octets | Contenu |
|-------|-------:|---------|
| rectangle | 16 | position et taille, en pixels de la couche |
| genre, drapeaux, découpe | 4 | le genre (8 bits), des drapeaux (8 bits), l'indice de découpe (16 bits) |
| peinture A, B | 8 | deux couleurs : numéro de jeton de la palette, ou couleur sRVBA directe (drapeau) |
| rayons | 8 | quatre rayons d'angle, en seizièmes de pixel |
| paramètres | 16 | propres au genre (ci-dessous) |
| animation | 4 | indice dans la table des animations de peinture, 0 sans animation |
| réserve | 8 | genre étendu, numéro d'image d'une vue |

| Genre | Ce que calcule le shader | Paramètres |
|-------|--------------------------|------------|
| `Box` | rectangle arrondi plein, bordure, dégradé, par distance signée, couverture analytique d'un pixel | épaisseur de bordure, indice de dégradé |
| `Shadow` | ombre d'un rectangle arrondi, flou gaussien approché sous forme close (pas de passe de flou) | rayon de flou, décalage |
| `AtlasGlyph` | un glyphe de l'atlas, teinté | page, coin et taille dans la page |
| `CurveGlyph` | un glyphe en courbes exactes (§3.8) | décalage de ses bandes dans le magasin de courbes, échelle |
| `Image` | une image, avec étirement en neuf parties, ajustement, teinte | **indice de liaison** de la texture (`gpu.md` §3.7 : liaison unique), coins de texture, encarts |
| `Stroke` | segment, courbe du second degré, arc, avec épaisseur, extrémités et pointillé (les « fourmis » de sélection, les câbles d'un graphe, une courbe d'animation) | points de contrôle (demi-flottants), épaisseur, motif du pointillé |
| `View` | l'image d'une vue 3D ou d'une surface partagée, **lue à la composition** (§3.11), jamais tracée dans une tuile | numéro de vue |
| `Backdrop` | le flou de ce qui est dessous (les barres posées sur la vue, charte §2.8), **à la composition** | rayon de flou |

**Aucun lot cassé par une texture ou une découpe** (contre `GUI-F10`, CL-11 à CL-13). Les images se
nomment par leur indice de liaison : deux images différentes voisines sont dans le même dessin. La
découpe est un **rectangle arrondi** évalué dans le shader de fragments (la table des découpes d'une
couche, l'indice dans l'instance ; deux découpes arrondies imbriquées au plus, `UI_CLIP_CHAIN_MAX`,
les autres réduites à leur intersection au placement) : ni ciseau qui casse le lot, ni pochoir, ni
passe de plus. Il n'y a pas de couches de dessin numérotées : l'ordre est celui de la plage, dans
l'ordre du lien ordonné.

**Les images de l'interface, et leur raccord en P4** (brief de P3b : « le socle charge ses polices et
ses images sans [le pipeline d'assets] ; le raccord se fait en P4, et le design dit où »). Un élément
nomme une image par un `ImageRef`, que résout le module `t3dd_ui::image`, et le genre `Image` reçoit
son indice de liaison :

| Source | En P3b | En P4 |
|--------|--------|-------|
| une texture du moteur déjà faite (l'image d'une vue, une texture de `gpu.md`) | `ImageRef::Bound(BindIndex)` | inchangé |
| des pixels donnés par le code ou par un outil (une vignette faite par l'éditeur, une capture, un dégradé d'un sélecteur de couleur) | `ImageRef::Pixels(UiImageId)` : `UiImages::register` reçoit des pixels déjà décodés (RVBA 8 bits, sa taille), les copie hors de l'image dans une texture par `t3dd_ui_draw` ; **aucun décodage de fichier dans ce design**, donc aucune bibliothèque d'images à télécharger | inchangé |
| un asset du projet (l'image d'un menu de jeu, la vignette d'un asset) | absent : un document d'écran qui nomme un asset est gardé, l'élément montre sa couleur de jeton de repli (`image_missing`) et `ui.status` le dit | **le raccord** : `ImageRef::Asset(AssetId)`, résolu par une demande de résidence au système d'assets (couche 3, sous `t3dd_ui` : une dépendance vers le bas), **sans attendre** : tant que l'image n'est pas là, l'élément montre son repli, puis l'arrivée salit son seul dessin ; le module d'assets de P4 n'a rien à connaître de l'interface |

**La durée de vie d'une image** (INV-10 de la spec). Une texture nommée par l'interface est tenue par
un compte : un par élément qui la nomme, tenu à la création et à la destruction (sans `Rc`). Une tuile
déjà tracée garde ses pixels et ne tient pas l'image ; la couche vivante, qui retrace à chaque image,
la tient par ses éléments. Quand le compte tombe à zéro, l'image est rendue **après le compteur** de
`gpu.md` §3.12 : la carte ne la libère qu'une fois finie la dernière image en vol qui la lisait. Essai
`image_freed_after_last_image_in_flight`.

**Les animations de peinture** (étude §2.6) : couleur, opacité, décalage, échelle, entre deux
valeurs, depuis une heure, sur une durée, selon une courbe à nous ; évaluées **dans le shader** à
partir de l'heure de l'image. Le processeur ne travaille qu'au début et à la fin ; pendant
l'animation, l'élément est dans la couche vivante et sa racine tient une activité de sortie (des
images, sans calcul). `ui_access.reduce_motion` ramène toute durée à zéro. Les animations de mise en
page sont rares, bornées, comptées au budget de l'étape. Une animation naît de trois façons, et
toutes passent par la même table : posée par la peinture d'un composant (`Painter::animate`, un
survol qui fond) ; **déclarée en données** sur l'élément, dans son document d'écran (`Animations` :
propriété, valeurs, durée, courbe, et son déclencheur, l'ouverture de l'écran, un état, ou une
commande) ; ou **jouée par commande** (`ui.animation.play`, `ui.animation.stop`). Toute animation en
cours se lit par `ui.animation.list` (§9).

**L'opacité d'un groupe.** Une opacité posée sur un élément multiplie celle de ses descendants (exact
quand ils ne se chevauchent pas) ; un élément marqué `opacity_group` se trace dans une couche à lui,
composée avec son opacité (exact toujours, une couche de plus).

**Le dessinateur de référence, sur le processeur** (EX-15). Les mêmes huit genres, tracés en pixels
par le processeur à partir des mêmes enregistrements : le code de dessin de l'aperçu (formes par
distance signée, couverture des glyphes, ombres) en devient la base (§3.16 ; proposé : le rapport entre le
code de l'éditeur, l'aperçu d'alors, et ce design se tranche dans `editeur.md`, accord du 2026-12-03, §15). Il sert : aux captures
sans carte graphique (`ui.capture`, CI, agents) ; aux essais d'or, qui comparent la carte au
dessinateur de référence à une tolérance près (`gpu_matches_reference_within_tolerance`) ; et, si le
mainteneur le choisit (question 4), à montrer l'éditeur avant que nos shaders se compilent. Il ne
trace, lui aussi, que les tuiles abîmées. Dans ce dernier cas, son image arrive à l'écran par le
chemin `copy` de `presentation.md` (le chemin `compose` attend `shaders-et-pipelines.md`), et aucune
vue 3D ne se compose d'ici là.

### 3.11 La couche gardée : tuiles, couche vivante, composition

C'est le point que l'étude laissait au banc `prep-ui-couche` (instances retracées chaque image contre
texture d'interface gardée). Ce design prend **les deux, chacun là où il gagne** (DEC-102), et fait
de la règle de choix un réglage (`ui.layer.mode`) que le banc fixera (§13.2).

**Des couches.** Chaque racine a une couche de base ; chaque conteneur qui défile et dont le contenu
dépasse sa vue a **sa couche**, dans l'espace de son contenu ; dans une racine de jeu, chaque
surcouche (menu, bulle, alerte, §3.15.5) a la sienne ; un élément marqué `opacity_group` aussi ; et
chaque racine a une **couche vivante**. Dans l'éditeur, ce qui s'ouvre est une racine à part, dans sa
fenêtre du système : ses couches sont les siennes, et la fenêtre qui l'a ouverte n'est pas retracée.

**Des tuiles gardées.** Une couche est découpée en tuiles carrées (`ui.tiles.px`), allouées à la
demande dans des pages de la carte (sRVBA sur 8 bits, alpha prémultiplié ; `ui.tiles.format` permet
un format flottant pour une interface qui montre des couleurs hors du sRVB). Une tuile vide n'a pas
de mémoire ; une tuile entièrement couverte d'une seule couleur opaque est une **tuile pleine** : une
couleur, sans pixels (l'idée des « tuiles claires » de WebRender, §8). Quand un élément change, sa
**région abîmée** (ancienne boîte ∪ nouvelle boîte) marque les tuiles touchées ; seules celles-là se
retracent, avec les instances qui les touchent (une grille de répartition des instances par tuile,
tenue au placement), **un dessin par page de tuiles touchée**. Un défilement change le décalage de la
couche à la composition et ne trace que les tuiles qui entrent en vue (les rangées liées au passage,
§3.15.1) : défiler une liste de cent mille lignes ne retrace pas la liste. Les tuiles hors de vue
au-delà de `ui.tiles.keep_margin` sont rendues ; la mémoire des tuiles a un plafond
(`ui.tiles.budget_bytes`, règle sur la taille des fenêtres), au-delà les moins récemment vues partent.

**La couche vivante.** Un élément qui change à `ui.live.promote_images` images de suite, qui est
animé, qui suit le pointeur (fantôme d'un glisser, caret, rectangle de sélection), ou qu'on fait
glisser et zoomer (surface libre pendant le geste, §3.15.2) passe dans la couche vivante : ses
instances sont tracées **directement à la composition**, à chaque image tant qu'il y est, sans passer
par une tuile. Immobile depuis `ui.live.demote_images` images, il retourne dans sa couche, tracé une
fois dans ses tuiles. Ce retour **ne demande aucune image** : il se fait dans une image qui a lieu
pour une autre raison ; au repos, rien n'a lieu, et l'élément attend dans la couche vivante sans rien
coûter. Ce qui bouge sans arrêt ne coûte donc jamais deux tracés, et ce qui ne bouge
plus ne coûte plus rien.

**La composition.** L'interface donne à la passe finale de la fenêtre une **liste de composition**
(`FinalComposeList`, un contrat que déclare `t3dd_present`, §3.21, et que `t3dd_ui_draw` remplit) :
dans l'ordre, les vues (genre `View` : l'image d'une vue 3D, dans son rectangle,
avec sa découpe), les couches (leurs tuiles non vides, avec décalage, découpe et opacité), la couche
vivante (ses plages d'instances), les flous de fond. La passe finale (`presentation.md` §3.13, chemin
`compose` de `gpu.md` §3.20) les compose **à la résolution de l'écran, après la mise à l'échelle de la
scène**, en convertissant le sRVB de l'interface en lumière linéaire et en le posant au **blanc de
papier** en HDR (T-UI-5, T-LAT-12 ; contre une interface rendue à la résolution interne). Ce que la
passe finale doit accepter pour cela est demandé à `presentation.md` et à `image-finale.md` (§13.5).

**La vue 3D ne fait rien redessiner** (DEC-039, `EDT-F3`). Les tuiles ont un trou transparent là où
est une vue ; quand seule la vue change, le moteur de rendu demande une image de la fenêtre,
l'**étape d'interface ne tourne pas** (aucun aspect sale), aucune tuile n'est retracée, et la
composition relit les tuiles et la nouvelle image de la vue, sans copie. Le coût de l'interface
pendant ce temps est la lecture de ses tuiles non vides par la passe finale, que celle-ci fait de
toute façon pour présenter.

**La règle par défaut** (`ui.layer.mode = auto`, hypothèse prise sans le banc) : tuiles pour tout ce
qui est immobile, couche vivante pour ce qui bouge, comme ci-dessus. `tiles` garde tout en tuiles,
même ce qui bouge ; `live` n'a aucune tuile et retrace toutes les instances à chaque image où quelque
chose change (rien au repos) : c'est le repli pour une machine à très peu de mémoire. Le banc
`prep-ui-couche` mesure les trois sur un HUD clairsemé, un menu plein, l'éditeur, en 1080p et en 4K,
temps de carte, écriture mémoire et énergie par image (T-CPU-22).

### 3.12 Le repos et le réveil

L'étape d'interface d'une racine ne tourne qu'à une image demandée, et seulement si elle a du
travail : un événement dans la boîte d'arrivée (le passage de routage a demandé l'image), une alimentation
dont la source a émis (un réglage, un document, une publication du monde où un type alimenté a
changé : un test de version par type alimenté, jamais une lecture de ligne), une minuterie échue
(demande datée), une animation ou une inertie en cours (activité tenue), une entrée de racine
changée (taille, échelle, écran, thème, langue), une forme de texte ou un glyphe arrivé d'une tâche.
Sans rien de cela : **aucun nœud de l'étape n'est lancé, aucune image n'est demandée** par
l'interface, et la sortie reste au repos (`frame.output.redraw = on_demand`, défaut de tout hôte,
`frame.md` amendement 22). Pour une racine qui a du travail, seuls les aspects marqués sont relus.
Essais : `ui_at_rest_runs_nothing` (dix secondes, aucune image, aucun passage de l'étape),
`pointer_over_dead_zone_requests_nothing`, `view_only_change_runs_no_ui_stage`.

### 3.13 Module au choix ou socle (DEC-101)

| Module | Crates | Pris par défaut dans un nouveau projet ? | Pris mais éteint | Non pris |
|--------|--------|:---:|-------------------|----------|
| `ui` | `t3dd_ui`, `t3dd_ui_draw`, `t3dd_ui_macros` (construction) | **oui** : presque tout jeu a un menu, et l'éditeur en est fait ; un jeu sans interface le retire (`project.module.suggest` le dit quand aucune scène n'ouvre d'écran) | aucun écran ouvert : aucun nœud lancé, aucune mémoire de carte (les pages, palettes et tampons naissent à la première racine), un test atomique par image | ses commandes `ui.*` et ses réglages n'existent pas (`module_absent`) ; un écran nommé par une scène est gardé et non projeté (`scene.md`) |
| `ui_text` | `t3dd_ui_text` | oui, avec `ui`, qui le demande | aucun formage, aucune police chargée tant qu'aucun texte n'est affiché | `ui` ne se prend pas sans lui |
| `ui_access` | `t3dd_ui_access` | **oui** (DEC-192 : accessibilité par défaut ; XAG ; la directive européenne pour les services d'achat et de discussion d'un jeu, étude §2.8) | aucun arbre accessible tant qu'aucune technologie d'assistance n'est branchée ; l'adaptateur du système existe (un objet par fenêtre) ; `prep-ui-a11y` mesure ce coût | aucun arbre ; les réglages `ui_access.*` gardent leur défaut |
| `ui_debug` | `t3dd_ui_debug` | non : marque `test` (`core.md`) | rien | absent du jeu livré en production |
| `ui_vector` | `t3dd_ui_vector` | non, P8 | — | — |

Les parties que surtout l'éditeur emploie (rangées virtuelles, surface libre, édition en plusieurs
lignes, glisser-déposer) sont dans `t3dd_ui` mais **sans système ordonnancé** tant qu'aucun élément ne
les emploie (EX-16, Q-13) ; leur poids dans un jeu livré se mesure par `bench/build-application`,
avec et sans (§12) ; s'il compte, elles passent derrière des options de la crate, sans toucher au
contrat.

### 3.14 L'interface dans le monde et le multijoueur : les points d'accroche (P6b)

Une racine peut avoir pour sortie un **panneau du monde** (T-UI-11) : même arbre, mêmes instances,
mêmes shaders ; trois modes au choix par panneau, que P6b écrit : texture rafraîchie seulement quand
une tuile de sa couche est abîmée (c'est le mécanisme du §3.11, la texture du panneau étant sa couche
de base), courbes exactes directes dans la scène (texte et icônes en perspective, dilatation
dynamique), couche du compositeur en réalité virtuelle. Coût nul tant que rien ne change (EX-12,
contre `GUI-F8` et CL-16). Les entrées d'un panneau du monde (visée, rayon, main) arrivent par la même
porte avec une position dans l'espace du panneau (P6b).

Le multijoueur (DEC-136) : l'interface lit des vues **en lecture seule** de l'état publié ou prédit
(§3.4) et n'agit que par des commandes datées et attribuées au joueur, comme toute entrée ; aucun
élément, focus ni minuterie n'entre dans la photo du monde ni dans le retour en arrière. Écran
partagé : une racine par joueur, un focus par joueur, des réglages `ui_access.*` par profil.

### 3.15 Ce qu'il faut aux grands composants

Les grands composants de l'éditeur (inventaire du 2026-11-30, branche `apercu/texte` à `dfc3c7a9` :
G1 texte sur plusieurs lignes, G2 sélecteur de fichiers et de dossiers, G3 menu de valeurs en grille,
G4 éditeur de courbes, G5 ligne de temps, G6 graphe de nœuds, G7 éditeur de code) s'écrivent dans
`editeur.md`. Deux corrections à l'inventaire : **G3** est, d'après la charte (§4.6) et l'éditeur web,
un **menu** de valeurs numériques rangées en grille (pas d'aimantation, divisions, vitesses), pas une
table éditable ; la **table de données éditable** reste un composant à nommer par `editeur.md`. **G2**
ne choisit plus sur le disque : ce choix-là est la boîte de fichiers du système (§3.15.7) ; il reste un
**choix dans le projet** (un asset, un dossier du projet), dessiné par nous. Ils reposent sur **six
mécanismes communs** de `t3dd_ui`, écrits une fois ; aucun grand composant ne réécrit le sien.

| Mécanisme | Sert à |
|-----------|--------|
| rangées virtuelles (§3.15.1) | G2, G7, la table de données ; arbre de scène, navigateur, listes, tables, menus longs |
| surface libre (§3.15.2) | G4, G5, G6 ; page zoomable de l'éditeur d'interface (charte Q-23) |
| texte en plusieurs lignes (§3.15.3) | G1, G7 ; champs JSON, messages |
| glisser-déposer (§3.15.4) | arbre de scène, navigateur, champ de fichier, vue 3D, onglets, rail de panneaux, G5, G6 |
| ce qui s'ouvre par-dessus le contenu, une forme et deux hôtes (§3.15.5) ; menu de l'application déclaré au système et en-tête des fenêtres (§3.15.6) | menus, listes déroulantes, bulles, dialogues, alertes, notifications, sélecteurs, palette, G2 (le choix dans le projet), G3 (un menu dont les rangées sont posées en grille par la mise en page) |
| boîtes de fichiers du système (§3.15.7) | ouvrir et enregistrer un projet, importer, exporter, choisir un dossier sur le disque |

#### 3.15.1 Les rangées virtuelles : seules les lignes en vue coûtent

Un élément `RowWindow` (une dimension) ou `CellWindow` (deux dimensions) est un conteneur qui
défile, alimenté par une **source de rangées** (`RowSource`, trait objet fourni par le composant) :
le nombre de rangées, la clé stable de la rangée i, sa hauteur (fixe, ou mesurée), et le
**remplissage** d'une rangée recyclée par les données de la rangée i (un appel qui pose valeurs,
textes et états sur des éléments déjà créés). Ce qui en découle :

- **seules les rangées en vue, plus `ui.rows.overscan` de chaque côté, ont des éléments** ; ces
  éléments sont créés une fois (un réservoir à la taille de la vue) et **recyclés** par clé au
  défilement : aucune création, aucune destruction, aucune allocation en défilant (contre CL-15, qui
  régénère sur drapeau et taille) ;
- hauteurs fixes : position d'une rangée en O(1) ; hauteurs variables : un **arbre équilibré de
  blocs de hauteurs** (chaque feuille un bloc d'au plus `ui.rows.block` hauteurs en `f32`, chaque nœud
  la somme et le compte de ses enfants), qui trouve la rangée d'un décalage et met à jour une hauteur
  mesurée en O(log n), et qui insère, retire ou déplace k rangées en O(k + log n) (un bloc qui déborde se
  coupe en deux, deux blocs trop vides se fondent ; blocs et nœuds pris dans une réserve faite à la
  création de la liste, sa croissance comptée par `ui.cache_grow`). Un arbre de Fenwick, plus simple,
  ne convient pas : une insertion au milieu le reconstruit en O(n) ; une rangée pas encore mesurée prend une hauteur
  estimée (`ui.rows.estimate`), corrigée sans saut visible (l'ancre de défilement est la première
  rangée en vue, pas un nombre de pixels) ;
- la **sélection** se tient par clés (stable quand on trie ou filtre), avec ancre, plage, ajout
  (Maj, `Mod`), et clavier (flèches, page, début, fin, recherche en tapant les premières lettres) ;
  **« tout » et une plage ne parcourent rien** (M5 de la seconde conformité ciblée, GUI-F28, F33) :
  la sélection est un drapeau « tout » (ou « une plage de positions de la vue actuelle ») plus un
  ensemble d'exceptions par clés ; sélectionner tout ou une plage pose le drapeau et ses deux bouts,
  sans toucher une rangée ; un tri ou un filtre (`Reset`) garde « tout » tel quel et convertit une
  plage en clés une seule fois (un parcours de la plage, sur une tâche de fond, compté) ; la sélection
  dit l'ancre, la dernière choisie et l'ensemble (F32) ; essai `select_all_100k_touches_no_row` ;
  la ligne choisie est le jeton `accent_soft` quand la liste a le focus, gris sinon (charte, P3b
  « ligne choisie ») ; une ligne de liste n'a pas de survol (charte §4.7) ;
- un **arbre** est une source dont les rangées sont les nœuds dépliés, aplatis par la source à partir
  d'un ensemble de clés dépliées : déplier un nœud insère ses enfants sans toucher aux autres ;
- une **grille** (`CellWindow`) virtualise lignes et colonnes, avec largeurs de colonnes par sommes
  préfixes, en-têtes de lignes et de colonnes figés, cellule courante, et l'édition d'une cellule par
  un composant d'édition posé dessus pendant l'édition (la table de données éditable, que
  `editeur.md` nommera ; ce n'est pas G3, voir §3.15) ;
- le conteneur est une **couche** à tuiles dans l'espace de son contenu (§3.11) : défiler change un
  décalage, trace seulement les tuiles qui entrent ;
- le **défilement** : molette, barre (le composant de barre de défilement de l'aperçu ; elle est dans
  le contenu, pas par-dessus, donc hors des lignes 2 et 3 de DEC-275 ; le système ne prête pas sa barre
  à un dessin libre mais dit sa préférence, toujours visible ou seulement pendant le défilement : la
  suivre est la réponse du mainteneur à la question 15, DEC-276 (3), réglage `ui.scrollbar.visibility`), doigt avec
  inertie, glisser près d'un bord pendant un glisser-déposer, « amener en vue » une clé
  (`ui.element.scroll`), têtes collantes de sections.

**Comment la liste apprend que ses données changent, sans jamais les relire.** La source ne se
sonde pas : `RowWindow` ne relit `count()` ni aucune rangée à chaque image. Le composant qui tient la
source pose sur l'élément une **alimentation** (§3.4 : un sujet d'événements, un document, un réglage,
un champ publié) ; quand elle émet, le composant traduit l'événement en **changement de rangées**
(`RowChange`) qu'il remet à la liste, à la sous-étape 2 : `Count(n)` (le compte seul), `Changed(clés)`
(ces rangées seules sont à remplir de nouveau), `Inserted { at, n }`, `Removed { at, n }`, `Moved
{ from, to, n }`, `Reset` (tout, après un tri ou un filtre). La liste ne relit alors que ce que le
changement nomme et qui est en vue : une rangée changée hors de vue ne coûte rien (sa hauteur seule
est marquée à remesurer si elle est variable) ; une insertion de k rangées coûte O(k + log n) dans
l'arbre des blocs de hauteurs et garde l'ancre de défilement (essai `insert_in_middle_is_log_n`, sur
10⁵ rangées). Un tri ou un filtre long se fait dans un travail de fond de
la source, qui finit par un `Reset` et le nouveau compte. Essais
`row_source_change_reads_only_changed_rows` (une source de 10⁵ rangées dont 3 changent, dont une en
vue : un seul remplissage) et `row_window_reads_nothing_without_change`.

Mémoire : O(rangées en vue) éléments, plus environ 4 octets par rangée pour les hauteurs variables
(et les nœuds de l'arbre, un par bloc) ; cent mille lignes coûtent de l'ordre de 400 Kio de hauteurs et
le prix d'une vue.

#### 3.15.2 La surface libre : zoom, défilement, dessin libre

Un élément `FreeSurface` porte un **espace de contenu** et une **transformation de vue** (décalage en
`f64`, zoom borné par `ui.surface.zoom_min` et `ui.surface.zoom_max`, zoom séparé par axe pour une
ligne de temps), réglée par la molette, le pincement, le glisser du bouton du milieu ou de la barre
d'espace tenue, et les touches de zoom de la charte (⌘= ⌘- ⌘0 ⌘1, une barre de zoom commune, charte
§4.15 ; le pincement zoome la surface sous le pointeur, à la même vitesse partout, charte règle 10).
Son contenu est fait de deux sortes d'objets :

- des **sous-arbres d'interface** placés dans l'espace du contenu (un nœud de graphe est un composant
  composé, mis en page par Taffy dans son repère à lui, posé par la surface) : tout ce que sait faire
  l'interface (texte, champs, ports, survol) marche dans un nœud ;
- des **traits** (genre `Stroke` : câbles en courbes, courbes d'animation, grille, tête de lecture,
  rectangle de sélection en pointillé).

Un **index spatial** (grille de cellules de l'espace du contenu, `ui.surface.cell`) sert à ne
dessiner que ce qui est en vue, à choisir sous le pointeur et à sélectionner par rectangle : 10⁴
nœuds ne coûtent que ceux qu'on voit (étude éditeur, `prep-editeur-graphe`). Le texte d'une surface
zoomée passe par les **courbes exactes** (§3.8) ; sous `ui.surface.text_min_px`, un composant peut
dire de remplacer son texte par une barre (niveau de détail du composant). **Pendant un geste**
(défiler, zoomer), la surface est dans la couche vivante et la transformation est **une constante du
shader** : déplacer la vue coûte une écriture par image, aucun calcul par objet. **Au repos**, elle
est retracée dans ses tuiles à son zoom final. Une **mini-carte** est une seconde vue des mêmes
instances avec une autre transformation : aucune mémoire de plus. Une surface peut porter une
racine d'interface entière (la page zoomable de l'éditeur d'interface de jeu, charte Q-23), mise en
page par le même solveur que le jeu. L'évaluation d'une courbe affichée est la fonction du moteur
(étude éditeur §2.12) : c'est au composant de courbes de l'appeler ; la surface ne fait que tracer.

#### 3.15.3 Le texte en plusieurs lignes, la sélection, la saisie composée, la droite à gauche

**Un champ** (une ligne ou un petit texte en plusieurs lignes) tient un **brouillon** (`TextDraft`)
bâti sur l'éditeur de texte simple de Parley (`PlainEditor`, lu le 2026-11-30 sur `parley` 0.13.0) :
déplacements par grappe en ordre **visuel** (droite à gauche compris), par mot, par ligne visuelle et
par ligne dure, sélection au clic, double clic (mot), triple clic (ligne), Maj + clic, sélection
tout, suppression par grappe et par mot, **texte en composition** de la méthode de saisie (début,
mise à jour avec sa plage de curseur, validation, abandon), insertion qui remplace la sélection.
L'annulation des frappes reste **locale au champ** pendant l'édition ; la validation (Entrée, perte
du focus) émet **une** commande, donc un seul pas d'annulation (charte §5.6 : une frappe prolongée =
un pas). Le texte vit dans une mémoire réservée à la création du champ (`ui.edit.reserve_bytes`) ;
la dépasser double la réserve, compte (`ui.edit_grow`) et ne se produit qu'à une frappe, jamais à une
image sans frappe (C-2). Un champ secret dessine des points et refuse la copie.
**Annulation, validation, Échap, texte venu d'ailleurs** (spec `interface-en-jeu.md` §17.2, EX-20 ;
`editeur.md` §18, EX-29 ; M5 de la seconde conformité ciblée) : l'annulation locale tient des
**différences** (l'insertion ou la suppression d'une plage, pas une photo du texte), au plus
`ui.edit.undo_depth` pas (GUI-F20) ; la validation porte **sa cause** (`enter`, `focus_lost`,
`tab`, `command`), lue par l'événement `ui.value.committed` ; **Échap rend toujours la valeur d'avant**
et quitte la saisie (pas « en option » : EDT-F37) ; **dans un champ posé sur une surface** (une
palette, un dialogue), le premier Échap va au champ (il rend la valeur et quitte la saisie), le
suivant à la surface (`CloseRules`, §3.15.5) : d'abord le champ, puis la surface ; un texte venu
d'ailleurs (une commande, une liaison) pendant une saisie **n'écrase pas le brouillon** : il est gardé
et appliqué à la fin de la saisie si la personne abandonne, sinon remplacé par sa validation ; un
collage de plusieurs lignes dans un champ d'une ligne suit `ui.edit.multiline_paste` et le dit par
une marque de l'événement `ui.value.committed` et une ligne d'aide du champ (GUI-F23). Essais
`escape_in_field_then_surface`, `outside_text_waits_for_the_draft`, `multiline_paste_joins_and_says_so`.
**Un manque, dit** :
les services de texte du système (correction orthographique, dictionnaire, lecture à voix haute du
texte choisi) ne sont pas offerts par nos champs en P3b ; DEC-275 les met au système d'abord, et les
brancher demande l'interface de texte de chaque système, une suite notée au §13.1 (pas une question).

**Un grand texte** (G7 éditeur de code, un JSON de plusieurs milliers de lignes) tient un **document
de texte** (`TextDocument`) : un tableau de paragraphes (lignes dures), chacun sa mise en lignes par
Parley, **virtualisé comme des rangées** (§3.15.1 : seuls les paragraphes en vue sont mis en lignes et
peints), avec des **plages de style** fournies du dehors (une coloration syntaxique écrite par
l'éditeur de code, jamais par ce socle), une gouttière (numéros de ligne) et une sélection qui
traverse les paragraphes (curseur de Parley dans un paragraphe, position de paragraphe au-dessus).
Une frappe ne remet en lignes que son paragraphe.

Le texte édité se lit et s'écrit par commande (`ui.element.get`, `ui.element.set`), et ses propriétés
d'accessibilité (valeur, sélection, plages) passent à l'arbre accessible quand il est construit
(§3.17).

#### 3.15.4 Le glisser-déposer : entre panneaux, entre fenêtres, depuis le système et vers lui

Une **session de glisser** (`DragSession`, une par pointeur) naît d'une intention `DragStarted` d'un
composant, après le seuil `ui.pointer.drag_threshold_px` :

- sa **charge** est typée : une sorte (`NameId` : `asset`, `entity`, `tree.rows`, `panel`, `os.files`…)
  et une petite liste de poignées, de clés ou de chemins, dans un tampon réservé ; les opérations
  permises (déplacer, copier, lier) ;
- son **image** (ce qui suit le pointeur) dépend de l'hôte (ci-dessous) : dans l'éditeur, une image
  remise au glisser-déposer **du système**, qui la dessine lui-même ; dans un jeu, un fantôme dans la
  couche vivante de la racine ; dans les deux cas, les instances de la source à 40 % (le réglage
  `ui.drag.ghost_opacity_permille`, charte §5.5), ou un composant fantôme que la source déclare ;
- une **zone de dépôt** est une donnée de l'élément (`Interaction.drop_zone` : sortes acceptées,
  zones « avant, dans, après » d'une rangée) ; au survol, l'élément reçoit l'intention de survol et
  montre l'acceptation (contour accent), le refus (contour danger) ou rien, et le filet d'insertion
  de 2 px dans un arbre (charte §5.5) ; un dossier replié survolé `ui.drag.open_delay_ms` s'ouvre
  (demande d'image datée) ; près du bord d'un conteneur qui défile, la liste défile
  (`ui.drag.edge`, `ui.drag.edge_speed`) ;
- le dépôt est une intention `Dropped` sur la cible, qui devient **une** commande, donc un pas
  d'annulation ; si la cible a disparu entre-temps, le dépôt est refusé et le journal le dit
  (charte §5.5).

**Dans l'éditeur : le glisser-déposer du système** (DEC-275 : le glisser-déposer n'y est pas cité,
donc la ligne 1 d'abord, « ce que le système sait faire vient du système »). Dès que le seuil est
passé, la session demande à la couche du système d'ouvrir **son** glisser-déposer
(`system_ui.os_drag.create`, `SystemDragRequest`, `presentation.md` 14.6), avec l'image de la source,
les opérations permises et la charge sous trois formes : un jeton de la session (pour nos propres
fenêtres, qui retrouvent la charge typée dans le monde d'interface, sans copie), notre type déclaré au
système, et, pour un asset ou un fichier, son chemin sur le disque (ce qui fait marcher le dépôt sur le
bureau ou dans un autre programme). **Le côté source** est écrit par la couche avec `drag` (sûr) sous
Windows et macOS, et par le protocole de glisser du bureau en `x11rb` sous X11. **Le côté cible**, pour
qu'une de nos fenêtres reçoive notre type et pas seulement des fichiers, est aussi écrit par la couche
(`presentation.md` 14.16, « La cible de dépôt de nos types »), **sous condition** (passe courte, MP2) :
par la cible de winit 0.31, en Rust sûr, si cette version est publiée au départ du lot et porte notre
type ; sinon, décidées à ce moment-là avec leur dossier, sous Windows sa propre cible à la place de
celle de winit (marque FW16 de `t3dd_win32_bridge`), sous macOS une vue fille transparente aux clics
qui accepte nos types (marque FA10). Ce que le système renvoie (entrée,
survol, sortie, dépôt, fin sans cible, avec la fenêtre et la position) arrive comme des enregistrements
de l'interface (`DragEvent`) ; le passage de routage les donne à la racine de la fenêtre survolée. Ce que cela
apporte, mesuré par essais sous Windows et macOS : le curseur et l'image du système pendant tout
glisser, le glisser **vers le bureau** et vers un autre programme, et le dépôt **depuis** le bureau par
le même chemin. **Sous X11 et Wayland**, le glisser **entre nos fenêtres** reste celui de l'interface
(le passage de routage suit le pointeur), comme la couche le dit : nos types ne passent pas par le protocole de dépôt
que winit sert ; sous Wayland, l'appareil de données est à winit, hors de portée, et le glisser entre
fenêtres y est donc bloqué et dit (l'affirmation des passes d'avant, « entre nos fenêtres sous Wayland »,
est retirée).
Les retours sur la cible (contour d'acceptation, filet d'insertion, dossier qui s'ouvre après
`ui.drag.open_delay_ms`, défilement près du bord) sont du contenu de la cible, dessinés dans sa racine :
rien ne flotte. Un dépôt hors de toute fenêtre de l'éditeur (le bureau, rien) rend « fin sans cible »
avec la position de l'écran : c'est ainsi qu'un onglet tiré hors de l'éditeur devient une fenêtre
(`editeur.md`). Ne sont **pas** des glisser-déposer, et restent des gestes de l'interface : tirer un
curseur, un nombre, un séparateur, déplacer un nœud dans un graphe ou une clé dans une courbe (rien ne
change de place entre deux éléments).

Le coût, dit exactement : commencer un glisser ne demande aucun code non vérifié par le compilateur
(`drag` est sûr) ; **recevoir** notre type dans nos fenêtres **sous condition** (accord avec
`presentation.md` 14.16, passe courte du 2026-11-30, MP2) : la version suivante de winit (0.31, encore
en préversion) le fait en Rust sûr ; si elle est publiée au départ du lot `fenetre-glisser-systeme` et
porte notre type, aucun code non vérifié ; sinon deux appels de ce genre, un sous Windows (FW16) et un
sous macOS (FA10), **décidés à ce moment-là avec leur dossier**, hors de ce que le mainteneur valide
aujourd'hui. C'est le **défaut retenu, sous condition** (question 11, sans question : DEC-275 dit le
système d'abord ; dit au mainteneur dans le résumé, qu'il peut renverser) : le glisser vers le bureau
et le dépôt de fichiers viennent du système sans condition ; le glisser de notre type **entre nos
fenêtres** reste celui de l'interface tant que la condition n'est pas levée. D'ici ce lot, et partout où la couche manque, la capacité `[os_drag]`
est bloquée et visible (DEC-142), et la session se rabat sur le **glisser simulé** de la passe
précédente, gardé tel quel : la session vit dans le monde d'interface, qui couvre toutes les fenêtres ; quand le pointeur
quitte une fenêtre, ses positions sont ramenées à l'espace de l'écran puis à la racine de la fenêtre
survolée, par les positions des fenêtres que `presentation.md` tient (demande 7) ; là où le système ne
donne pas de positions globales (Wayland), le glisser entre fenêtres est bloqué et visible
(`ui.drag.cross_window` dans `ui.status`). Dans ce repli, la cible et ses retours restent du contenu ;
seul le fantôme suit le pointeur, et dans l'éditeur il ne se dessine pas flottant dans la fenêtre : il
est remis à une fenêtre de la réserve qui laisse passer le pointeur (§3.15.5).

**Dans un jeu**, et pour l'essai sans fenêtre : la session est **simulée** dans la racine (un fantôme
dans la couche vivante, la cible sous le pointeur lue sur la grille de choix), comme un jeu le fait
toujours. Les fichiers déposés depuis le bureau dans un jeu en fenêtre arrivent par winit (demande 4)
et ouvrent une session de sorte `os.files`, déposée sur l'élément sous la dernière position connue du
pointeur.

`ui.drag.simulate` joue une session complète sans le système, par les mêmes enregistrements que le
pont écrirait, avec l'origine `Session` de son appelant (§3.7).

#### 3.15.5 Ce qui s'ouvre par-dessus le contenu : une forme, deux hôtes (DEC-275)

**La règle.** L'éditeur est une application de bureau qui utilise le système, pas une page web
(DEC-275). Trois lignes : **(1)** ce que le système sait faire vient du système (fenêtres, menu de
l'application, menu du clic droit, notifications, boîtes « ouvrir / enregistrer », alertes) ; **(2)** ce
que le système n'a pas mais qui s'ouvre par-dessus le contenu (une liste déroulante à notre style, un
sélecteur de couleur, une palette) s'ouvre dans **une fenêtre du système sans bordure**, avec notre
contenu, et peut dépasser de la fenêtre qui l'ouvre ; une fenêtre de l'éditeur (réglages, dialogue,
fenêtre flottante, panneau détaché) est **une fenêtre du système à notre en-tête**, sans barre de titre
du système ; **(3)** jamais rien de dessiné flottant dans la fenêtre qui l'ouvre, jamais de voile. Pour
un cas que la règle ne cite pas, la ligne 1 d'abord ; garder à nous ce que le système offre se dit et
se demande au mainteneur. La passe précédente de ce design dessinait tout cela dans une pile de
surcouches de chaque fenêtre, avec un voile derrière les dialogues : c'était transposer une limite du
navigateur. Cette pile n'est plus celle de l'éditeur : elle devient **l'hôte des jeux**, qui n'ont
qu'une surface.

**Chaque objet, sa ligne, ce qu'il devient.** La colonne « jeu » vaut pour une racine de jeu (plein
écran, console, téléphone, casque, et par défaut un jeu en fenêtre, question 18).

| Objet | Ligne de DEC-275 | Éditeur (hôte `system`) | Repli de l'éditeur, là où le système manque (DEC-142 : bloqué et dit) | Jeu (hôte `layer`) |
|-------|:---:|-------------------------|-------------------------------------------------------------------------|--------------------|
| menu du clic droit, menu sous un bouton (`choice.menu_button`), menu d'un panneau, et leurs sous-menus | 1 | **menu du système**, bâti sur le même `MenuModel` que le menu de l'application (une seule définition) ; ouvert en un point ou sous un rectangle | Linux, qui n'a pas de menu du système hors des boîtes à outils : `system_ui.context_menu.create` y rend `absent` (`presentation.md` 14.6, sa question 19), et l'interface ouvre son composant `menu` dans une fenêtre de la réserve (ligne 2) | couche |
| liste déroulante (`choice.list`), champ qui propose (`choice.combo`), menu de valeurs en grille (G3) | 2 | fenêtre sans bordure de la réserve de `presentation.md` (14.5), notre contenu ; **la liste** (spec `editeur.md` §18.6, EX-31 ; M6 de la seconde conformité ciblée), dans les deux hôtes : elle se ferme au clic sur son propre bouton et ne se rouvre pas au même appui ; le clic ailleurs qui la ferme **n'est pas mangé** (il va à ce qu'il vise) ; la molette au-dessus d'une liste fermée ne change pas la valeur ; Haut et Bas sur une liste fermée qui a le focus la changent ; un clic sur le bouton d'une liste ouverte la ferme sans rien choisir (EDT-F39) ; essais `list_outside_click_reaches_its_target`, `list_button_click_closes_without_choosing` | sous Wayland natif, selon la question 16 de `presentation.md` (winit 0.30.13 n'offre pas la surgissante du système) : posée au départ du lot de Linux, sinon capacité `[popup]` bloquée et dite, **jamais** remplacée par un dessin flottant ; sans fenêtre du tout : racine hors écran | couche |
| palette et recherche de commandes, choix d'un asset ou d'un dossier **du projet** (G2) | 2 | fenêtre sans bordure, notre contenu | — | couche |
| **sélecteur de couleur** (`field.color`) | 2 | **comme Unreal** (DEC-277 ; spec `editeur.md` §18.7, EX-33 ; M4 de la seconde conformité ciblée) : **une fenêtre de l'éditeur à notre en-tête** (rôle `Editor` de `presentation.md` 14.2), non modale, qui **reste ouverte quand on clique ailleurs** ; la valeur change en direct, sans pas d'annulation pendant le réglage, chaque changement étant la commande `ui.element.set` du sélecteur avec `live` (§9 : relevée et rejouée comme toute commande ; n5 de la seconde lecture) ; **un seul sélecteur est ouvert à la fois** : en ouvrir un second ferme le premier en gardant sa valeur, comme valider (spec `editeur.md` §18.7) ; **valider** garde la valeur en **un seul pas d'annulation** ; **annuler** et **Échap** remettent la valeur d'avant, **sans pas d'annulation** ; **fermer sa fenêtre** (sa croix, ou sa fenêtre parente fermée) garde la valeur, comme valider ; il **se ferme seul quand ce qu'il règle disparaît** (la sélection change ou l'objet est détruit), en gardant la valeur, comme valider. **EDT-F38 évité** : aucune transaction n'est ouverte pendant qu'il est ouvert ; il tient la valeur d'avant en mémoire et n'écrit le pas d'annulation qu'à la validation (la différence entre la valeur d'avant et celle validée), si bien que les autres modifications faites entre-temps restent chacune leur propre pas ; essais `color_picker_stays_open_on_outside_click`, `color_picker_cancel_leaves_no_undo_step`, `color_picker_ok_is_one_undo_step`, `color_picker_keeps_other_edits_separate`, au lot du composant, à `editeur.md` (demande 29). DEC-275 le range en ligne 2 alors que macOS et Windows en ont un : c'est dit ici, pas redemandé | — | couche |
| bulle d'aide | non citée, donc 1 d'abord | **celle du système** sous macOS et Windows (DEC-276 (2), question 14 tranchée) | Linux : la nôtre dans une fenêtre sans bordure | couche |
| notification | 1 | **notification du système** ; dans la fenêtre, seulement la ligne d'état de l'éditeur (du contenu, pas une surface) qui garde le dernier avis | notifications refusées par la personne ou absentes du bureau : la ligne d'état et le journal, la capacité `[notification]` dite bloquée | pile d'avis dans la couche |
| alerte, boîte de confirmation (`commandes.md` §3.9.2) | 1 | **alerte du système** (`presentation.md` 14.6) : une feuille de sa fenêtre sous macOS (aucune alerte modale de toute l'application) ; sous Windows, les libellés du système (Oui, Non, Annuler, dans la langue du système) tant que l'exécutable n'a pas son manifeste (P8), nos libellés ensuite | Linux (aucune alerte du système), et, sous Windows sans manifeste, toute confirmation qui fait perdre du travail (la boîte du système n'y sait pas choisir son bouton par défaut) : `system_ui.alert.create` rend `absent`, et l'interface ouvre son composant `alert` dans une fenêtre de rôle `Dialog` (notre en-tête, modale pour sa parente) | couche modale, voile au choix du jeu |
| dialogue, fenêtre de réglages, fenêtre flottante, panneau détaché | 1 (une fenêtre) | **fenêtre du système à notre en-tête** (`window.header`, §3.15.6), modale ou non ; son contenu est une racine | — | couche (un écran de jeu) |
| boîte « ouvrir / enregistrer », choix d'un dossier du disque | 1 | boîte du système (§3.15.7) | refus dit, chemin par commande | aucune : un jeu choisit dans ses propres écrans |
| fenêtre de candidats de la saisie, curseur, plein écran | 1 | ceux du système (§3.7) | — | ceux du système |
| glisser-déposer | non cité, donc 1 | glisser-déposer du système sous Windows et macOS (`presentation.md` 14.6 et 14.16 : la source et la cible de nos types), défaut retenu (question 11) | X11 et Wayland : le glisser de l'interface entre nos fenêtres (le passage de routage suit le pointeur ; sous Wayland, aucune position globale : bloqué entre fenêtres et dit), son fantôme dans une fenêtre de la réserve ; vers le bureau : X11 par XDND, Wayland hors de portée | simulé dans la racine |
| barre de défilement | non citée ; elle est dans le contenu | la nôtre, dans le contenu ; sa visibilité suit la préférence de l'ordinateur (DEC-276 (3), `platform.appearance.scrollbars`) | — | la nôtre |
| presse-papiers | 1 | celui du système ; les formats du moteur aussi, sous notre type et en texte : défaut retenu (question 16) | interne au processus là où le système n'accepte pas notre type | celui du système (texte), sur un bureau |
| choisir une police installée sur l'ordinateur | non cité, donc 1 | la fenêtre du système : défaut retenu (question 17), le jour où `editeur.md` en a besoin (`presentation.md` 14.6, ligne « choix d'une police ») | Linux, sans fenêtre du système pour cela : notre liste dans une fenêtre de la réserve | sans objet |
| services de texte du système (correction orthographique, dictionnaire, lecture à voix haute du texte choisi) | non cités, donc 1 | **un manque dit** : nos champs ne les offrent pas en P3b (ils demandent de brancher le champ sur l'interface de texte du système, au-delà de la saisie composée) ; ce n'est pas une question, c'est une suite, notée au §13.1 | — | sans objet |
| barres posées sur la vue 3D (genre `Backdrop`, réglages `ui.overlay_bar.*`) | **aucune** : ce ne sont pas des surfaces qui s'ouvrent, mais des barres **fixes** du panneau de la vue, du contenu de ce panneau, dessinées par-dessus l'image 3D du panneau comme le texte d'un panneau l'est sur son fond | dans le contenu du panneau de la vue | — | idem |
| voile | 3 | **aucun** | — | permis : jeton `scrim`, au choix du jeu |

**La forme unique : ce qu'un composant rend** (DEC-265). Aucun composant n'ouvre lui-même une
fenêtre, un menu du système ou une couche : il **déclare** ce qu'il ouvre, dans sa table
(`ControlSpec::raises` : une petite liste fixe de `RaisedSpec`), et le demande dans son `event` par
`ControlCtxMut::raise(slot, anchor)`. Une demande (`RaisedAsk`) porte, toujours les mêmes champs :

| Champ | Ce qu'il dit |
|-------|--------------|
| propriétaire | l'élément qui ouvre ; sa racine donne le thème, la langue, l'échelle, le joueur, l'hôte |
| **ancre** | un rectangle de l'élément (par défaut le sien), ou un point (le clic droit), ou « centré sur la fenêtre » (une alerte, la palette) ; **jamais une position absolue à l'écran** (EX-26) : la couche du système place à partir de l'ancre (`place_raised`, `presentation.md` 14.5) |
| côtés et alignement | côtés préférés (dessous, puis dessus ; à droite pour un sous-menu), alignement, permission de basculer et de glisser |
| **taille voulue** | celle que mesure le contenu, bornée par un minimum (la largeur de l'ancre, pour une liste), un maximum, et une part au plus de la zone de travail de l'écran de l'ancre (`ui.raised.max_work_share_permille`) ; au-delà, le contenu défile |
| **contenu** | `Menu` (un `MenuModel`), `Alert` (un `AlertModel`), `Notice` (un `NoticeModel`), `Tip` (un `TipModel`), ou `Screen` (un écran compilé de genres inscrits : la liste d'un champ à choix, le sélecteur de couleur, la palette, un dialogue) ; les quatre premiers sont des **modèles en données**, que le système sait montrer lui-même ; le dernier est notre contenu |
| **entrées** | `RaisedKeys::Takes` (la palette, une liste ouverte au clavier : le clavier va au contenu), `Shares` (un champ qui propose : **le texte tapé reste au champ**, qui filtre la liste ; les flèches, Page, Début, Fin, Entrée et Échap vont à la liste) ou `Leaves` (une bulle) ; `pointer_through` (une bulle laisse passer le pointeur) ; `modal` (un dialogue, une alerte) |
| **fermeture** | `CloseRules`, un champ de bits : Échap, appui hors de la **chaîne**, perte du focus vers une fenêtre hors de la chaîne, perte d'activation de l'application, défilement du propriétaire, ancre disparue ou sortie de la vue, ouverture d'une boîte du système ou d'une modale (EX-19, INV-15 de la spec éditeur) ; une liste se ferme aussi par son choix. **La règle de la chaîne** (celle de `presentation.md` 14.5) : la chaîne est la fenêtre propriétaire et tout ce qu'elle a ouvert (une liste, son sous-menu) ; un passage du focus ou un clic **dans** la chaîne n'est ni un appui dehors, ni une perte de focus, ni une perte d'activation : un clic dans une liste ne la ferme pas, même sous macOS où la fenêtre de winit devient fenêtre clé au clic (essai `click_in_list_keeps_it_open`) |

`RaisedSpec` (la part fixe : sorte de contenu, entrées, fermeture, côtés) est une constante de la
table du composant, lue par `ui.control.list` ; `RaisedAsk` ne porte en plus que l'ancre, le
propriétaire et les données du contenu, déjà tenues par l'élément : **aucune allocation à
l'ouverture**, aucun calcul tant que rien ne s'ouvre, et rien du tout au repos. Les composants qui
ouvrent (champ à choix, champ qui propose, bouton à menu, champ de couleur, champ de fichier, bouton de
la palette, toute cible à bulle) n'ont donc **qu'une** façon d'ouvrir, que l'hôte réalise.

**Les deux hôtes, et la règle par racine** (EX-18, Q-19 ; contre `EDT-F32`). Chaque racine a une
entrée `raised_host` (§3.2), posée à son ouverture d'après sa sorte, lisible par `ui.root.get` et
forçable par `ui.root.set` (pour un essai) :

- **`system`** (défaut de toute racine de l'éditeur et d'outil) : un modèle `Menu`, `Alert` ou `Notice`
  va à **la couche du système** de `presentation.md` (module `system_ui`, amendement 14), par ses
  commandes (`system_ui.context_menu.create`, `system_ui.alert.create`, `system_ui.notification.create`)
  et ses demandes (`ContextMenuRequest`, `AlertRequest`, `NotificationRequest`, déclarées dans
  `t3dd_platform`, 14.1) ; elle le montre avec les moyens du système et rend la réponse comme un
  enregistrement de l'interface (`SystemUiAnswer`, avec son origine, §3.7) ; un `Screen` (et un `Tip`,
  sous Linux seulement : DEC-276 (2) a pris les bulles du système sous macOS et Windows) s'ouvre dans **une racine à part** (`RootTarget::Raised`), posée dans une
  fenêtre sans bordure que la couche prend dans **sa** réserve (`system_ui.popup.create`,
  `RaisedWindowRequest`, 14.5), ou dans une fenêtre de rôle `Dialog` à notre en-tête pour un dialogue.
  **Les replis sont à l'interface** (accord, `presentation.md` 14.16 (6)) : quand la couche rend
  `absent` (menu et alerte sous Linux, confirmation qui fait perdre du travail sous Windows sans
  manifeste), l'interface ouvre son menu dans une fenêtre de la réserve et son dialogue dans une
  fenêtre de rôle `Dialog` ; la réponse de son dialogue rejoint la même demande. **Comment, dit
  exactement** (m2 de la conformité ciblée) : (1) la réponse part **par un appel en Rust de l'étape**
  au port que la couche offre (`FallbackAnswerPort::answer`, un trait de `t3dd_platform` réalisé par
  `t3dd_system_ui`, `presentation.md` 14.1 ; froid, hors de l'image), **jamais par une commande** ; (2) elle **reprend l'origine de l'événement** qui a activé le bouton (l'appui, la
  touche ou l'action d'assistance lus dans l'anneau, posés par leur producteur, §3.7) : l'étape ne la
  pose pas elle-même, elle la recopie, et un bouton `person_only` n'est activé que par une origine
  `Person` ; (3) elle rejoint l'accord de `commandes.md` §3.9.2 par **l'identifiant de la demande**
  que `system_ui.alert.create` a rendu avec `absent`, si bien que l'accord n'accepte que la réponse
  d'une alerte qu'il a lui-même créée. Essai `fallback_answer_copies_event_origin` (un clic simulé par
  commande sur le dialogue de repli ne répond rien ; un vrai appui répond, et la réponse porte
  l'origine de cet appui). **Une racine de l'éditeur ne se rabat jamais sur une couche dessinée**
  dans sa fenêtre. Sur un hôte sans fenêtre (essais, CI, agents), un `Screen` s'ouvre dans une racine
  hors écran, qu'on lit et capture par commandes ; les modèles s'y lisent par `ui.raised.list`.
- **`layer`** (défaut d'une racine de jeu) : la **pile de couches** de la racine (ci-dessous), dessinée
  dans son image ; c'est le seul moyen là où il n'y a qu'une surface (plein écran exclusif, console,
  téléphone, casque, export web), et une fenêtre du système posée sur un plein écran le casserait.
  Un jeu en fenêtre sur un bureau prend `layer` par défaut ; `system` en réglage du projet
  (`ui.raised.game_host`) est un défaut retenu sans question (question 18). **Un jeu qui choisit
  `system` sans avoir pris le module `system_ui`** (absent par défaut d'un jeu, `presentation.md`
  14.1) est refusé **à la configuration du projet** (`ui.raised_host_needs_system_ui`, dit par
  `project.module.check`), jamais à l'exécution. En réalité virtuelle, la couche d'un panneau du monde
  (P6b).

La règle est donc écrite, réglable et lisible, racine par racine ; elle ne dépend d'aucun composant
ancêtre (ce que fait Unreal, spec éditeur §17.4, `EDT-F32`), et un écran de jeu montré dans l'éditeur
(la vue d'un jeu, CL-24) garde la règle de **sa** racine. Essais `raised_host_follows_root_rule`,
`editor_root_never_falls_back_to_layer`, `same_component_two_hosts` (la même liste déroulante,
ouverte dans une racine d'éditeur puis dans une racine de jeu, donne la même intention et la même
commande).

**La réserve de fenêtres est celle de la couche du système** (Q-18 ; contre `EDT-F21` ; accord,
`presentation.md` 14.5 et 14.16 (5)). Une réserve unique par processus, `system_ui.popup.pool`
fenêtres sans bordure cachées, avec leur garde (`system_ui.popup.keep_ms` : cachée plus longtemps,
une fenêtre rend sa surface et son fil de présentation), leur borne en octets
(`system_ui.popup.pool_bytes`) et leur préparation d'avance (`system_ui.popup.prewarm`) ; au-delà de
la réserve, une fenêtre neuve se crée, comptée par la couche (`raised_created_beyond_pool`). Sous
Wayland, une fenêtre ne se cache pas : la réserve y vaut zéro (dit par la couche). L'interface ne
crée, ne cache et ne compte aucune fenêtre : elle demande (`system_ui.popup.create`, `.destroy`) et
pose sa racine dans la fenêtre rendue. **Ce qui est à l'interface, et le « zéro allocation à la
seconde ouverture » sur l'hôte `system`** (M3) :
- **la racine vit avec sa fenêtre de la réserve** : à la première prise d'une fenêtre, l'interface y
  ouvre une racine (`RootTarget::Raised`) et la garde tant que la couche garde la fenêtre (elle
  l'apprend par `RaisedClosed` avec la cause `CloseCause::Reclaimed`, que `presentation.md` 14.1
  déclare : la réserve a repris la fenêtre, cachée plus de `system_ui.popup.keep_ms` ou la borne
  `system_ui.popup.pool_bytes` atteinte ; ou `WindowLost`) ; ouvrir une liste n'y **projette que
  l'écran**, aux colonnes gardées par empreinte (§3.2), et la fermer détruit l'écran, **pas la
  racine** ; une racine de la réserve qui change d'ouvreuse reprend seulement ses entrées (thème,
  langue, échelle, joueur) ;
- **son instantané de choix est borné** à la plus grande surface qu'elle peut montrer
  (`ui.raised.max_work_share_permille` de la zone de travail du plus grand écran connu), pas au plus
  grand écran entier, et son tableau d'instances à `ui.raised.instances_initial` ;
- **les rangées résolues d'un menu du clic droit** (`NativeMenuRows`, libellés déjà dans la langue)
  sont écrites dans une **réserve de rangées** de taille fixe (`ui.menu.resolved_bytes`), faite à
  l'installation, réemployée à chaque ouverture ; un menu plus long que la réserve est refusé et dit
  (`ui.menu_too_long`), jamais coupé en silence ;
- **une ouverture à une autre taille** : la couche recrée alors la chaîne d'images de la fenêtre hors
  de l'image (`presentation.md` 14.5) ; l'interface n'alloue rien de plus (sa racine se remet en page
  dans le rectangle neuf), mais la première image de la liste peut venir une image plus tard : c'est
  dit, compté (`ui.raised_late_first_image`) et mesuré par le scénario « ouvrir des listes de tailles
  différentes » de `bench/interface-charge` et par B11 (`bench/surgissantes` de `presentation.md`) ;
- essais : `ui_stage_allocates_nothing` joué **aussi sur l'hôte `system`**, par le pont d'essai qui joue
  la couche (une liste ouverte, fermée, rouverte, à la même taille puis à une autre :
  zéro allocation de l'interface à la seconde ouverture) ; `raised_root_lives_with_its_pool_window`.

**La place à l'écran.** L'interface calcule la taille voulue (mesure du contenu, bornes ci-dessus) et
remet à la couche **l'ancre, les côtés, l'alignement et les permissions de basculer et de glisser**,
pas une position ; **la fonction de placement est une seule, `place_raised` de `t3dd_platform`**
(`presentation.md` 14.5 ; elle remplace le `place_floating` des passes d'avant), que la couche emploie
pour l'hôte `system` (dans la zone de travail de l'écran qui contient le centre de l'ancre, bascule,
glisse) et que l'hôte `layer` appelle aussi, avec la racine pour seule zone. **Sous Wayland**, winit
0.30.13 n'offre pas la surgissante du système et garde l'objet de surface : la voie suit la question
16 de `presentation.md` (sa recommandation : l'éditeur par XWayland, où tout ce qui précède vaut) ;
l'affirmation des passes d'avant (« sous Wayland, le compositeur place ») est retirée. Le rectangle
obtenu revient (`RaisedWindowPlaced` : rectangle, côté, écran, échelle), et la racine se met en page
dedans (une image). Elle prend l'échelle de **son** écran (EX-23).

**Le focus et le clavier** (EX-19). Une fenêtre de la ligne 2 est **montrée sans activation**, et les
touches arrivent à la fenêtre qui a le focus, l'ouvreuse : la portée du propriétaire prend les touches
que le contenu demande tant qu'il est ouvert (toutes pour `Takes` ; les touches de navigation et
Entrée et Échap pour `Shares`, le texte restant au champ qui propose), le passage de routage les donne à
l'interface, et l'étape les remet à la racine ouverte, à son focus. **Sous macOS, la fenêtre sans
bordure de winit devient pourtant fenêtre clé au clic** (winit 0.30.13 répond toujours « oui »,
relevé par la troisième conformité et par `presentation.md` 14.5 ; l'affirmation des passes d'avant,
« macOS refuse », est retirée) : la règle de la chaîne (ci-dessus, `CloseRules`) fait que ce passage
n'est pas une perte de focus, et les touches qui arrivent alors à la fenêtre de la liste sont routées
de même. Un menu du système tient le clavier lui-même. À la fermeture, le focus revient à l'élément
qui a ouvert (charte §4.12).

**La fermeture.** Les règles du `CloseRules`, avec la règle de la chaîne ; ce qui vient du système
(perte d'activation de l'application, ouverture d'une boîte du système, fenêtre propriétaire déplacée,
réduite ou fermée) arrive par les événements de la couche (`system_ui.app_activation_changed`,
`system_ui.os_box_opened`, `window.moved`, `window.visibility_changed`, `window.destroyed`,
`presentation.md` 14.6) ; un appui dans une autre de nos fenêtres hors de la chaîne arrive à sa racine,
qui ferme ce qui ne la contient pas. Échap ferme la plus haute ; un sous-menu se ferme avec son parent.

**La modalité** (EX-21, Q-20 ; contre `EDT-F24`). Une alerte ou un dialogue modal **ne fait tourner
aucune boucle imbriquée** et n'arrête ni l'étape d'interface, ni la simulation, ni le rendu des autres
fenêtres : la fenêtre bloquée l'est **par le système** là où il le fait (`presentation.md` 14.2 :
propriétaire désactivée sous Windows, feuille sous macOS, transitoire et modale sous X11 ; sous Wayland,
le compositeur ne le sait pas et seule notre porte la tient), et, dans le monde d'interface, sa racine
publie « bloquée » dans sa main : le passage de routage lui donne tout et l'étape le jette (compté), le jeu
n'en reçoit rien. Essai `modal_keeps_engine_and_other_windows_running`.

**Les notifications** (Q-23 ; contre `EDT-F22`). Un avis est un `NoticeModel` : niveau (information,
réussite, avertissement, erreur), titre et corps par clés de texte et arguments, une action
facultative (une `CommandRef` et son libellé), l'avis qu'il remplace, et **la session qui l'a posé**
(un mot). Dans l'éditeur, il va **au système** par `system_ui.notification.create` (le système gère
le « ne pas déranger », le regroupement, l'historique), pour les niveaux de `ui.notice.system_levels`
(défaut : tous, DEC-275), et la ligne d'état de l'éditeur (un panneau de `editeur.md`, lisant
`ui.notice.list`) garde le dernier : rien ne flotte dans la fenêtre. **Toucher la notification**
arrive comme `NotificationActivated`, d'origine `Person` pour le toucher, et **son action joue sous la
session qui a posé l'avis** (§3.7, règle 2) : une personne qui touche un avis posé par un agent ne lui
prête pas ses droits (essai `notice_action_keeps_poster_session`). Là où la personne a refusé les
notifications ou où le bureau n'en a pas, la couche le dit (`NotificationRefused`), la ligne d'état et
le journal restent, et `ui.status` le dit ; ce que fait l'éditeur pendant le développement (paquet,
inscription) est la question 15 de `presentation.md`. Dans un jeu, les avis s'empilent dans la couche
(`ui.notice.max`, `ui.notice.duration_ms`, demande datée).

**Les alertes.** Un `AlertModel` : message et détail (clés et arguments), boutons (libellé, rôle :
par défaut, annuler, destructeur), la marque « ne peut pas être annulée » et ce qui sera perdu pour
une confirmation de `commandes.md`, et `person_only` pour une confirmation qui fait perdre du travail.
Dans l'éditeur, l'alerte du système par `system_ui.alert.create` (`AlertRequest`) ; libellés : sous
macOS, nos messages dans la langue de l'éditeur (contre `EDT-F30`) ; sous Windows, ceux du système
tant que l'exécutable n'a pas son manifeste (P8, `presentation.md` 14.13). **Aucune commande ne
répond une alerte** (`presentation.md` 14.6 : un agent la lit par `system_ui.alert.list` et
`.wait`, et peut l'annuler par `system_ui.alert.destroy`, ce qui répond le choix qui ne perd rien, avec
l'origine `Session`) ; la réponse d'une personne arrive comme `AlertAnswered`, d'origine `Person`.
**Une confirmation qui fait perdre du travail** (DEC-270, DEC-274 ; M2) :
- **le bouton par défaut**, celui qu'Entrée choisit, est **toujours « Annuler »** (le choix qui ne perd
  rien) ; le bouton qui approuve porte le rôle destructeur ; la couche refuse une alerte `person_only`
  dont le défaut serait destructeur (`system_ui.alert_destructive_default`), et la rend `absent` là où
  le système ne sait pas choisir son défaut (Windows sans manifeste) ;
- **dans le dialogue de repli de l'interface** (Linux, Windows sans manifeste, consoles), le **focus
  s'ouvre sur « Annuler »**, et le bouton qui approuve, `person_only`, **ne s'arme qu'après
  `ui.alert.arm_delay_ms`** : pendant ce délai, aucun appui, aucune touche ne l'active (il se montre
  grisé, avec sa raison dans sa bulle) ; Échap, la croix, la fenêtre parente fermée répondent
  « Annuler » ;
- le délai d'armement n'existe pas dans l'alerte du système (macOS) : il y est remplacé par le défaut
  « Annuler », qu'une touche Entrée en route choisit sans rien perdre ; **pour un clic de souris déjà
  en route** (m1 de la conformité ciblée ; accord avec `presentation.md` 14.6) : un bouton d'AppKit
  n'agit que sur un appui et un relâché faits tous deux sur lui, donc un appui commencé avant la
  feuille ne la répond pas `[à vérifier au lot]`, et la couche n'ouvre pas une feuille `person_only`
  pendant qu'un bouton de la souris est tenu ; **limite dite** : un appui commencé dans les premiers
  instants où la feuille paraît n'est pas couvert ; si l'essai de la couche
  (`macos_sheet_ignores_a_press_begun_before_it`) le montre, l'alerte `person_only` prend sous macOS
  notre dialogue (`absent`), qui a son délai ;
- **une alerte `person_only` ne passe jamais par `zenity`** sous Linux (sa question met « OK » par
  défaut ; `presentation.md` 14.6, m-P1) : la couche rend `absent`, et notre dialogue s'ouvre ;
- essais `enter_never_approves_loses_work` (une confirmation s'ouvre à cause d'un agent pendant que la
  personne tape ; une rafale de touches avec Entrée : rien n'est perdu, la confirmation répond
  « Annuler » ou reste ouverte), `approve_button_arms_after_delay`, `person_only_dialog_opens_on_cancel`.
Jeu : le composant `alert` dans la couche, mêmes règles.

**Les bulles d'aide** (charte §4.14, Q-21). Le comportement ne change pas : une seule par fenêtre ;
elle s'ouvre après `ui.tooltip.delay_ms` (demande d'image datée, aucune image avant), laisse
`ui.tooltip.grace_ms` au pointeur pour la traverser, se ferme à Échap, au défilement et dès qu'une
autre cible à bulle est atteinte ; un élément **refusé** garde sa bulle (`Availability::Refused`, qui
dit quoi activer, charte règle 9) ; un élément **inerte** n'en a pas. Où elle s'ouvre : **tranché par
le mainteneur (DEC-276 (2), question 14), contre notre recommandation : la bulle du système sous macOS
et Windows**, réglage `ui.tooltip.host` à `system` (le texte du `TipModel` mis à plat : le nom,
l'explication, le raccourci écrit en texte, la raison d'un refus ; sous Windows un titre et quelques
lignes, sous macOS du texte seul ; servie par le lot `fenetre-bulles-systeme` de `presentation.md`,
ferme, avec le dossier de son `unsafe`, 14.18) ; **sous Linux, qui n'en a pas, la nôtre**
(`own_window` : notre `TipModel` dans une fenêtre de rôle `Tip` de la couche du système, qui ne prend
ni l'activation ni le pointeur, `presentation.md` 14.5 ; ou celle du bureau si sa question 19 prend la
boîte à outils). Le réglage garde ses deux valeurs (la personne peut prendre `own_window` partout) ;
son défaut suit la plateforme, par une règle lue au démarrage (le défaut d'un réglage de
`reglages.md` peut être une règle, comme `system_ui.popup.pool_bytes` ; DEC-105 ; m4). C'est le
**seul** réglage du choix des bulles (accord, 14.16). **Avec la bulle du système, nos réglages de
bulle ne s'appliquent pas tous** (M7 de la seconde conformité ciblée) : sous Windows, le délai
d'ouverture et la durée se posent sur le contrôle de bulles du système ; sous macOS, délai, grâce,
décalage et longueur sont ceux du système `[à vérifier au lot fenetre-bulles-systeme]` ; une écriture
d'un réglage sans effet le dit dans sa réponse (REG-14, « sans effet avec `ui.tooltip.host = system` »),
et l'essai `tooltip_opens_after_delay_without_images_before` ne vaut que pour `own_window`. **D'ici le
lot `fenetre-bulles-systeme`**, aucune bulle sous macOS et Windows dans l'éditeur du moteur, comme dans
l'aperçu (DEC-276) : la capacité `[tooltip]` est **bloquée et dite** dans `ui.status` (DEC-142), et la
raison d'un contrôle grisé, que la bulle porte d'habitude, se lit par `ui.element.get`.

**Le modèle de menu unique** (`MenuModel`). Des rangées en données (commande, coche, choix exclusif,
sous-menu, titre de groupe, séparateur), dont le libellé, l'aide, le raccourci (lu de la table des
raccourcis), la **grisure avec sa raison** (lue de la disponibilité de la commande, `commandes.md`
§3.10) et la **marque « ne peut pas être annulée »** de sa commande (§3.5) viennent du registre. Le
menu de l'application (§3.15.6), le menu du clic droit et les menus sous un bouton du système, et le
menu dessiné (jeu, repli de Linux) lisent le même modèle, résolu en rangées prêtes à montrer
(`NativeMenuRows`, §3.21) pour le système : **une seule définition** (charte EX-31). Le menu du système
ne montre pas la bulle d'une rangée grisée : sa raison se lit par `ui.menu.get`, et la rangée garde sa
marque dans son libellé.

**L'hôte des jeux : la pile de couches.** Dans une racine `layer`, ce qui s'ouvre est une sous-racine
avec sa couche, au-dessus de l'arbre principal, dans l'ordre d'une pile (`LayerStack`, au plus
`ui.raised.max_depth`) :

- **placement** (`place_raised` de `t3dd_platform`, la seule fonction de placement, avec la racine
  pour zone) : l'ancre, les côtés préférés et l'alignement ; elle retourne la couche de l'autre côté
  quand la place manque, la glisse pour qu'elle reste dans la racine, borne sa hauteur et la fait
  défiler dedans ; appelée à la mise en page, sans allocation ;
- **fermeture légère** : un appui hors des couches non modales les ferme (de la plus haute à celle qui
  contient l'appui) ; Échap ferme la plus haute ; un défilement ferme les bulles ; une couche modale
  garde le focus en boucle (piège de focus, charte §4.12) et pose un voile si le jeu le demande
  (jeton `scrim`) ;
- **focus** : une couche prend le focus du joueur qui l'a ouverte et le rend à l'ouvrant ;
- **les avis** s'empilent (`ui.notice.max`), chacun avec sa durée et son statut (jetons de statut,
  l'encre seule).

Essais : `overlay_flips_when_no_room`, `overlay_scrolls_when_too_tall`, `escape_closes_topmost_overlay`,
`modal_traps_focus_and_returns_it` (hôte `layer`) ; `system_context_menu_from_menu_model`,
`list_opens_in_borderless_window_beyond_owner`, `notice_goes_to_system`, `alert_answer_is_a_person_record`,
`no_scrim_in_editor`, `raised_closes_on_app_deactivation`, `click_in_list_keeps_it_open`,
`combo_text_stays_in_field`, `notice_action_keeps_poster_session`, `command_written_answer_is_session`,
`enter_never_approves_loses_work`, `raised_root_lives_with_its_pool_window` (hôte `system`, par un pont
d'essai qui joue la couche du système) ; `game_system_host_refused_without_system_ui`.

#### 3.15.6 Le menu de l'application est celui du système ; l'en-tête des fenêtres de l'éditeur

**La règle** (consigne du mainteneur, dite deux fois le 2026-11-30 : « attention on a un menu de
l'OS », « attention au header de l'app le menu doit etre native ») : le menu de l'application est
**le menu natif du système**, et **ce système d'interface ne dessine jamais de barre de menus** ;
« sur chaque système » est la **lecture de l'agent qui conduit, consignée en DEC-272, à confirmer par
le mainteneur** (DEC-272 : « que le mainteneur corrigera s'il voulait moins »), et elle remplace la
phrase de `P3b-premier-editeur.md` qui laissait les menus « dans la ligne haute de la fenêtre » sous
Windows et Linux. Le registre des rôles n'a pas de rôle « barre de menus » : aucun composant ne peut en
dessiner une. Le menu du clic droit et les menus sous un bouton sont aussi ceux du système (DEC-275,
§3.15.5), sur le même modèle.

**Ce que fait ce design : il déclare.** Le menu de l'application est un `MenuModel` de portée
« application » : des titres (Fichier, Édition…, par clés de texte), leurs rangées (commande, coche,
choix exclusif, un niveau de sous-menu, séparateur, titre de groupe), le raccourci de chaque rangée
(lu de la table des raccourcis, §3.7), et son état (coché, grisé avec sa raison, caché quand son
module est éteint). Chaque rangée a un **identifiant stable** et est liée à une **commande** (parité :
`app_menu_rows_resolve_commands`). Quand l'état change (une commande devient disponible, une coche
bascule, la langue change, un module s'éteint), l'étape calcule une **différence** (rangées changées
seulement) et la remet au pont par une file sans attente ; aucune reconstruction du menu entier, aucune
écriture quand rien ne change. Quand la personne choisit une rangée, le pont écrit un enregistrement
« rangée de menu choisie » (identifiant) dans l'anneau du fil principal, que le passage de routage donne toujours à l'interface ; l'étape le résout en **la même
commande** qu'un raccourci, un bouton ou un agent : un seul chemin.

**Où vit le pont : `presentation.md`** (module `window`, qui possède le fil principal, les fenêtres
natives et les crates-frontière de chaque système). Ce n'est ni ce design (qui ne nomme aucun type
natif) ni `editeur.md` (qui écrit seulement **le contenu** des menus de l'éditeur, en données). Un jeu
peut déclarer un menu d'application de la même façon (rare : un jeu en plein écran n'en a pas). La
demande exacte est la 23 du §13.5, acceptée par `presentation.md` 14.4, qui **possède** ce pont, plateforme
par plateforme (la table ci-dessous est l'état de la passe précédente, gardé pour ce que l'interface en
attend ; ce qui y est dit des bibliothèques et des appels natifs relève de `presentation.md` 14.4 et
14.10, et l'emporte) :

| Système | Menu natif | Ce que le pont fait | Ce qui reste à vérifier ou à mesurer |
|---------|------------|---------------------|--------------------------------------|
| macOS | la barre de menus du système (`NSMenu` de l'application) | crée et met à jour les menus et rangées sur le fil principal ; le **menu de l'application** (À propos, Réglages, Masquer, Quitter) et les menus Fenêtre et Aide aux places que le système attend ; chaque rangée porte son équivalent clavier, et **l'accord d'une rangée du menu est servi par le menu** (la table des raccourcis le marque « servi par le système » pour qu'il ne parte pas deux fois) ; l'aide d'une rangée devient sa bulle du système | `[à vérifier]` : l'ordre dans lequel AppKit sert un équivalent clavier avant que la vue de winit reçoive la touche |
| Windows | **sous un en-tête à nous, la barre de menus de la fenêtre n'a plus de place native** (`presentation.md` 14.4) : la forme retenue suit sa question 13 (où se fondent les questions 3 et 10 de ce design) | celui de `presentation.md` 14.4 | la barre de menus de Win32, si la réponse la garde, ne suit pas le thème sombre par une interface documentée : le défaut est de la laisser claire (question 3, fondue) ; les menus de Win32 n'ont pas de bulle pour une rangée grisée : sa raison se lit par `ui.menu.get` ; les touches d'accès (Alt + lettre soulignée) sont à décider par `editeur.md` |
| Linux | le menu global du bureau là où il existe (KDE Plasma), selon la question 13 de `presentation.md` | celui de `presentation.md` 14.4 | **GNOME n'a pas de menu global** : sa question 13 (et 19) traite ce cas ; la capacité `[app_menu]` est dite bloquée tant qu'aucune voie n'est prise |
| iOS, iPadOS | menu du système d'iPadOS (barre de menus avec clavier, `UIMenuBuilder`) | même modèle | `[à vérifier]` ; P8 au plus tôt |
| Android, consoles | aucun menu d'application | — | sans objet |
| sans fenêtre | aucun | le modèle se lit et se joue par commandes (`ui.menu.get`, `ui.menu.choose`) | — |

**La bibliothèque des menus** (`muda`, et ses appels marqués `unsafe` pour un menu ouvert en un point)
est choisie et justifiée par `presentation.md` (14.6, 14.10, 14.11) ; ce design n'en dit rien de plus.

**L'en-tête des fenêtres de l'éditeur** (DEC-275 : « pour les window on gere nous meme le header je
veux pas la barre de header native idem que l'app principal »). **Chaque** fenêtre de l'éditeur, la
principale comprise (réglages, dialogue, fenêtre flottante, panneau détaché), est une fenêtre du
système **sans bande de titre du système**, dont l'en-tête est dessiné par nous avec l'apparence de
l'éditeur web, et qu'on déplace en tirant cet en-tête. La passe précédente gardait la barre de titre
du système sous Windows et Linux : c'était contraire à DEC-275, c'est retiré. Ce que fait ce socle :

- **une seule écriture de l'en-tête** : le genre `window.header` (un composé de `editeur.md`), le même
  pour toutes les fenêtres d'une plateforme (EX-15) ; sa hauteur est le jeton `ui.metric.<densité>.title_bar`
  (40 points en densité confortable, charte §2.7), qui sert donc à toutes les fenêtres de l'éditeur ;
- **des zones déclarées, une carte publiée** (accord, `presentation.md` 14.3 et 14.16 (4)) :
  `Interaction.window_part` dit qu'un élément est une zone que l'on tire (`Drag` : le titre, les vides
  de l'en-tête, la bande d'onglets d'un panneau détaché), un bouton réduire, agrandir ou fermer
  (`Minimize`, `Maximize`, `Close`), ou la zone qui ouvre le menu de la fenêtre (`SystemMenu`) ; un
  bouton, un onglet, un champ posés dans l'en-tête restent `Content`. **À chaque mise en page qui
  change ces zones** (et seulement alors : rien au repos), l'interface **publie** la carte de la
  fenêtre (`WindowPartMap`, une liste bornée de rectangles en pixels et de leur genre) dans sa case
  (`WindowPartWriter::publish`, qui remplit en place une des `system_ui.header.map_slots` cartes
  réservées à la création de la fenêtre : aucune allocation en régime établi, redimensionnement
  compris, `presentation.md` 14.3) ; elle en est **le seul écrivain**, le fil principal le seul lecteur,
  et c'est la couche du système qui la sert au système, au moment où il la demande (`presentation.md`
  14.3 : déplacer, agrandir au double clic selon la préférence de la personne, ouvrir le menu de la
  fenêtre, ancrer aux bords, et sous Windows 11 montrer les dispositions au survol du bouton agrandir,
  EX-16). Aucune commande n'écrit la carte (`system_ui.header.get` la lit) ; aucun état n'est réglé à
  chaque mouvement de souris (contre `EDT-F19`). Le trait `WindowPartSource` et sa fonction `part_at`
  des passes d'avant sont retirés : la carte découple le fil principal de la grille de choix. Une carte
  plus longue que `system_ui.header.zones_max` est refusée à la publication (la précédente reste) et
  l'interface le dit (`ui.header_map_too_long`) ;
- **les boutons de fenêtre** : sous macOS, ce sont ceux du système, posés par lui dans notre en-tête ;
  leur rectangle se lit par `window.get` (`system_buttons_px`) pour que notre mise en page les évite.
  **Sous Windows et sous Linux, qui les dessine dépend de la question 12 de `presentation.md`** (les
  vrais boutons de Windows à travers une zone transparente de notre image ; nos boutons à l'image de
  ceux du système ; nos boutons à l'image de l'éditeur web ; sous Linux, la boîte à outils du bureau,
  sa question 19) : là où nous les dessinons, c'est le genre `window.button`, dans l'ordre et avec la
  présence que règle le bureau, et sa zone est déclarée dans la carte, ce qui garde au système le sens
  de chaque bouton. Où va la barre de menus de Windows et de Linux sous un en-tête à nous est la
  question 13 de `presentation.md` (où les questions 3 et 10 de ce design se fondent) : ce design la
  suit, et si la réponse pose des mots de menu dans l'en-tête, il lui faut un rôle de plus, par
  amendement (la conformité l'a relevé).

Ce que l'en-tête place à côté du titre (projet, scène, lecture du moteur) est à `editeur.md`. Un jeu
en fenêtre garde le cadre du système par défaut ; un jeu en plein écran n'a pas d'en-tête. Essais
`header_map_published_only_on_change` (au repos, aucune publication ; un redimensionnement, au plus
une par image de l'interface), `window_header_drags_and_keeps_system_buttons` (une fois par plateforme
de bureau, avec la couche de `presentation.md`, qui tient aussi `window_part_map_never_reads_torn`).

#### 3.15.7 Les boîtes de fichiers du système : ouvrir, enregistrer, choisir un dossier

**La règle** (le mainteneur, le 2026-11-30 : ce que le système offre déjà ne se redessine pas ; la
même veine que DEC-272) : ouvrir un projet ou un fichier, enregistrer sous un nom, importer, exporter,
choisir un dossier **sur le disque**, c'est la **boîte de fichiers du système**, jamais une boîte
dessinée par nous. Le sélecteur de dossiers en colonnes de l'éditeur web existe parce qu'un navigateur
n'en offre pas (une limite du web, T3D-3) : il ne se transpose pas.

**Ce qui reste dessiné par nous**, parce que ce n'est pas une boîte du système : choisir **dans le
projet** (un asset pour un champ de fichier, un dossier du projet pour y ranger), c'est le navigateur
de contenu et le champ de fichier, qui montrent les assets du projet avec leurs vignettes, leurs
sortes et leurs filtres, ce que la boîte du système ne sait pas faire ; c'est ce que G2 devient (§3.15).
Quand ce choix s'ouvre par-dessus le contenu (depuis un champ de fichier), il s'ouvre dans une
fenêtre du système sans bordure (§3.15.5, ligne 2), jamais dessiné flottant dans la fenêtre.
Un jeu n'ouvre pas de boîte de fichiers : ses parties enregistrées se choisissent dans ses propres
écrans.

**Ce que fait ce design : il demande, et garde l'action à jouer.** La boîte est à la couche du système
(`presentation.md` 14.6 et 14.7, demande 24 acceptée) : sa demande `FileDialogRequest`, ses commandes
`system_ui.file_dialog.create`, `.wait`, `.destroy`. **`ui.file_dialog.open` est retirée** (accord,
14.16 (2)). Quand un élément de l'interface ouvre une boîte (la rangée « Ouvrir… » d'un menu, un
bouton « Importer »), l'interface appelle `system_ui.file_dialog.create` (genre, fenêtre parente, titre
déjà dans la langue, filtres, dossier de départ, nom proposé) et garde, **par l'identifiant de la
demande**, l'action à jouer à la réponse (par exemple `project.open` avec le chemin) et **la session
qui l'a ouverte** (un mot) ; la boîte s'ouvre ; **l'image continue** (aucune attente sur le fil de
l'image, D13) ; la réponse revient comme un enregistrement de l'interface (`FilesChosen`, les chemins
dans son anneau de texte ; `FileDialogCancelled`), et l'étape joue l'action **sous la session qui a
ouvert la boîte** : son auteur, ses portées (§3.7, règle 2). Si la personne l'a ouverte (un menu, un
bouton), l'action joue sous la session de l'interface ; si une session l'a ouverte (un agent qui a
cliqué « Importer » par `ui.element.activate`), sous ses droits à elle, même si c'est une personne qui
a choisi le fichier : un agent ne gagne aucun droit par ce chemin. Essai
`file_dialog_reply_keeps_caller_author`. Un agent qui veut seulement un chemin appelle
`system_ui.file_dialog.create` et `.wait` lui-même ; aucune action de l'interface n'est alors jouée. Un
agent n'a pas besoin de la boîte pour ouvrir un projet : il appelle `project.open` avec un chemin.

**Comment la couche l'ouvre** (`presentation.md` 14.6, 14.7 ; ce design n'en décide rien) : sous macOS,
le panneau d'AppKit en feuille de la fenêtre, par `rfd` ; sous Windows, la boîte commune du système par
`rfd`, **sur le fil `t3dd-os-dialog` de la couche** (créé par l'ordonnanceur, une boîte à la fois par
parente) ; sous Linux, **le portail du bureau par `ashpd`, sans `libdbus-1`**, et `zenity` lancé comme
programme en repli. Les affirmations des passes d'avant (le fil propre de `rfd` sous Windows, `rfd` et
la bibliothèque D-Bus du système sous Linux « rangée » par analogie avec `libudev`) sont **retirées** :
étendre l'exception de licence de DEC-251 n'appartient pas à un agent, et la voie en Rust pur existe.
iPadOS, iOS et Android : le sélecteur de documents du système, plus tard (P8). Consoles et hôte sans
fenêtre : la capacité `[file_dialog]` est absente et dite ; un chemin se donne par commande.

**Aucune question au mainteneur sur ce point** : il a déjà tranché (ce que le système offre ne se
redessine pas) ; ce qui reste est technique et appartient à `presentation.md`.

### 3.16 La frontière avec `editeur.md`, et le code de l'éditeur (l'aperçu d'alors)

*(Accord du 2026-12-03, §15.)* Le code de l'aperçu (`examples/p2-apercu`) n'est plus jetable : il est devenu
l'éditeur du moteur, qui reçoit son design `editeur.md` et se fusionne par lots relus (décision du mainteneur,
questionnaire du 2026-12-03). **Le rapport entre les composants de l'éditeur et ceux de ce design se tranche
dans `editeur.md`**, pas ici. La table « Ce que devient le code de l'aperçu », plus bas, a été écrite quand
l'aperçu devait être remplacé : elle reste l'inventaire relu à `ef428199` et la proposition de ce design, que
`editeur.md` prend ou écarte.

**Ce que ce design fixe, ce qu'il laisse.**

| Ce design (`interface-de-jeu.md`, `t3dd_ui*`) | `editeur.md` (`t3dd_editor`, et la crate des composants : **un paquet à part**, employé par l'éditeur et offert à ce que l'on fabrique avec le moteur, module choisi par le projet, DEC-101 ; réglé par DEC-277, §13.11 ; son nom et son design sont à `editeur.md`) |
|-----------------------------------------------|------------------------------------------------------------------------|
| le contrat d'un composant, le registre des rôles, le contrôle « une seule écriture » | chaque composant : bouton, champ de texte, champ numérique, vecteur, couleur, fichier, curseur, choix, menu (dessiné pour un jeu et le repli de Linux), onglets, sections, ligne de propriété, ligne d'arbre, table, barre d'outils, état vide, avis d'un jeu, bulle, contenu d'un dialogue et d'une alerte à nous, en-tête de fenêtre (`window.header`) et bouton de fenêtre (`window.button`), contenu de la fenêtre de réglages ; et les grands G1 à G7 |
| les six mécanismes des grands (§3.15) | l'usage qu'en fait chaque grand ; la coloration du code, l'évaluation des courbes, le modèle du graphe |
| le modèle d'écran, la mise en page, le texte, les entrées et leur origine, le focus, les raccourcis (le mécanisme), le dessin, la couche gardée, ce qui s'ouvre par-dessus le contenu (la forme unique et ses deux hôtes), les zones de l'en-tête, l'accessibilité, les jetons (le mécanisme et les défauts de la charte) | les panneaux, la disposition ancrable et sa mémoire, les rails, les zones, les fenêtres détachées et les fenêtres que l'éditeur ouvre (réglages, dialogues : leur contenu, modales ou non), la ligne d'état qui garde le dernier avis, les raccourcis par défaut, le contenu des menus de l'application (en données ; le pont natif est à `presentation.md`), les menus de l'éditeur, le jeu d'icônes, les thèmes à fort contraste (valeurs), les formulaires tirés des schémas (réflexion, réglages) |
| les commandes `ui.*` et les réglages `ui.*` | les commandes de l'éditeur (`editor.*`) et ses réglages |

**Ce que devient le code de l'aperçu** (`examples/p2-apercu`, relu le 2026-11-30 sur la branche
`apercu/premiere-fenetre` à sa tête `ef428199`, celle dont le mainteneur a accepté la base (DEC-265,
au commit `6097f23a`), qui contient toute la branche des composants `apercu/texte` jusqu'à sa tête
`dfc3c7a9` ; les fichiers des composants sont sous `src/widgets/`, les autres sous `src/`). « Gardé » :
la logique passe telle quelle, sous nos types ; « adapté » : la logique reste, son branchement change ;
« réécrit » : la fonction reste, le code change ; « hors de ce design » : un autre design le reprend.
Pour chaque composant, **le dessin et la place sont réécrits** dans tous les cas : seuls son
comportement, son état et ses essais passent.

| Code de l'aperçu | Devient | Où | Pourquoi |
|------------------|---------|----|----------|
| la forme commune d'un composant (`widgets.rs` : état dans le composant, `event` → intention, `draw`) | **gardée**, c'est le contrat du §3.5 ; `draw(rect)` devient `paint(Painter)` et `measure` | `t3dd_ui::control` | la forme a été éprouvée par une cinquantaine de composants et 157 essais verts (inventaire, `dfc3c7a9`) |
| `Intent`, `Cursor`, `Mods`, `Key` | **gardés** (`Intent` gagne `Paste`, `DragStarted`, `Dropped`, les intentions propres) | `t3dd_ui::control`, `t3dd_ui::input` | mêmes notions |
| `Event` (pixels, clavier, texte, `Tick`) | **adapté** : `UiEvent` lu de la boîte d'arrivée, positions en points de la racine, joueur, appareil, heure ; `Tick` remplacé par les minuteries datées | `t3dd_ui::input` | l'heure vient des enregistrements ; aucune image pour le temps qui passe |
| `Rect` | **adapté** : le rectangle de `t3dd_math` (s'il manque, demandé à `core.md`, §13.5) | — | les maths viennent de `t3dd_math` (DEC-072) |
| `Look` (dans `widgets.rs` : une structure de valeurs de style passée à chaque dessin) | **réécrit** : les jetons du §3.9 (réglages), résolus en palette et en gabarits ; **ses valeurs restent les défauts** | `t3dd_ui::theme`, réglages `ui.theme.*`, `ui.metric.*` | rien en dur ; un thème change sans repeindre |
| `theme.rs`, et les constantes « Default (setting) » des composants | **réécrit en réglages**, valeurs gardées | idem | DEC-236 |
| `Small` (texte sur la pile pour un nombre) | **gardé** | `t3dd_ui_text` | aucune allocation pour un nombre affiché |
| comportements des petits et moyens composants, sous `widgets/` : `button`, `chip` (pastille et étiquette), `tick`, `choice`, `palette`, `crumbs`, `progress`, `empty`, `section`, `property`, `setting`, `select`, `menu_button`, `combo` (champ qui propose), `asset`, `color`, `number`, `vector`, `slider` (et sa plage à deux poignées), `tabs` (onglets, et la liste de pages à deux niveaux), `sash`, `toolbar`, `tile`, `tree` (la rangée), `field`, `capture` (capture d'un raccourci), `browser_bar` (barre d'une collection), `category` (panneau à catégories cherché), `form` (formulaire tiré d'un schéma), `model` (choix d'un modèle), `monitor` (cadre d'un moniteur), `name` (nom d'un document et sa marque « non enregistré »), `waiting` (groupe grisé avec sa raison) | **gardés** pour leur `event` et leur état ; **dessin réécrit** en appels au `Painter` (boîtes, texte, icônes, traits) ; **placement réécrit** : le rectangle donné à la main devient des `LayoutRules` et une `measure` ; deux gestes que la charte rapporte à Unreal sont **signalés à la porte** (question 6) : glisser la valeur sur le champ numérique lui-même (`number`) et le bouton « prendre le fichier choisi dans le navigateur » du champ de fichier (`asset`) | crate des composants (question 5), par `editeur.md` | la logique est juste et essayée ; le dessin par pixels et la place à la main ne le sont plus |
| `widgets/pointer.rs` (le pointeur sur une partie d'un contrôle : dessus, appuyé, relâché dessus) | **adapté** : devient l'aide de survol et d'appui que l'étape donne à `event` d'une feuille, écrite une fois | `t3dd_ui::input` | un seul calcul du survol, celui de la grille de choix |
| `widgets/drop.rs` (zone de dépôt : contour à l'accent ou au danger, relâché qui dépose, dossier replié qui s'ouvre après un repos, place d'un dépôt sur une rangée) | **adapté** : la zone devient une donnée de l'élément (`Interaction.drop_zone`) servie par la session de glisser (§3.15.4 : le glisser-déposer du système dans l'éditeur, simulé dans un jeu) ; ses retours (contour, filet, ouverture après `ui.drag.open_delay_ms`) restent ceux qu'il dessine, par le `Painter`, dans la cible | `t3dd_ui::drag` ; son dessin dans la crate des composants | une session commune à toute zone de dépôt, entre panneaux, entre fenêtres et avec le bureau |
| `widgets/menu.rs` (la liste flottante) | **adapté** : ses rangées, ses colonnes de coche et d'icône, son clavier gardés pour le menu **dessiné** (hôte `layer` d'un jeu, repli de Linux dans une fenêtre sans bordure) ; dans l'éditeur, le même `MenuModel` va au menu du système (§3.15.5) ; son ouverture passe par la forme unique (`RaisedAsk`) | `t3dd_ui::raised` + composant menu | une seule façon d'ouvrir, deux hôtes |
| `widgets/tooltip.rs`, `toast.rs` | **adaptés** : la bulle devient le contenu d'un `TipModel` (la bulle du système sous macOS et Windows, la nôtre dans une fenêtre sans bordure sous Linux, DEC-276 (2) ; dans la couche d'un jeu) ; l'avis devient un `NoticeModel` (notification du système dans l'éditeur, pile de couche dans un jeu) ; délais par demandes datées | `t3dd_ui::raised` ; composants `tooltip`, `notice` | DEC-275 : rien ne flotte dans une fenêtre de l'éditeur |
| `dialog.rs`, `window.rs` (dialogue et fenêtre flottante dessinés dans la fenêtre, avec un **voile** ; place de contrôles dans leur barre) | **leur dessin dans la fenêtre et leur voile ne passent pas** (DEC-275, ligne 3) ; leur contenu (boutons du pied, piège de focus) devient le composé `dialog` posé dans une **fenêtre du système à notre en-tête** ; leur barre devient l'en-tête commun `window.header` (§3.15.6) | composants `dialog`, `window.header` ; la fenêtre : `presentation.md` | une fenêtre de l'éditeur est une fenêtre du système |
| `widgets/scroll.rs` (`Rows` : lignes d'une hauteur, en vue ; `Scroller`, la découpe autour d'une liste qui défile), l'arbre virtualisé de `widgets/tree.rs` (`ScrolledTree`, `Branches`) et le calcul « lignes en vue » de `widgets/table.rs` | **réécrits** en rangées virtuelles (§3.15.1 : hauteurs variables, recyclage, sélection par clés, changements annoncés, couche à tuiles) ; **la barre de défilement gardée** comme composant, sa visibilité qui suit la préférence de l'ordinateur (DEC-276 (3)) ; la découpe devient la découpe arrondie du shader (§3.10) | `t3dd_ui::rows` | des hauteurs fixes et un tracé de toutes les lignes en vue à chaque image ne tiennent pas cent mille lignes au repos |
| `widgets/edit.rs` (une ligne éditée dans une mémoire réservée) | **réécrit** sur le brouillon de Parley (§3.15.3 : saisie composée, droite à gauche, plusieurs lignes) ; **ses essais gardés** comme essais d'acceptation | `t3dd_ui::edit` | la saisie composée et l'ordre visuel manquent |
| `widgets/paint.rs` (formes par distance signée, ombres, voile, gris, sur le processeur) | **gardé comme dessinateur de référence** (§3.10) ; ses formules **réécrites** en shader | `t3dd_ui::paint::reference` ; shaders de `t3dd_ui_draw` | un seul jeu de formules, deux exécutants |
| `icons.rs` (icônes en formes tracées par distance) | **données gardées** (les dessins des icônes deviennent un jeu d'icônes en contours) ; leur tracé passe par les deux chemins des glyphes | jeu d'icônes : `editeur.md` | « icônes comme glyphes » (T-UI-5) |
| `text.rs`, `text/layouts.rs` (Parley, styles de la charte, cache des lignes par contenu, comparaison entière sans allocation) | **adaptés** : la même pile et le même cache, derrière `TextService`, formage sur tâches de fond, clé de forme complète (§3.8) | `t3dd_ui_text` | c'est déjà la pile décidée (DEC-192, DEC-262) |
| `text/glyphs.rs` (tracé calé sur la grille au quart de pixel ; cache vidé d'un coup quand il est plein) | **adapté** : le tracé est gardé, sur tâche de fond, vers les pages de l'atlas ; le **vidage d'un coup est remplacé** par le rendu d'une page à la fois | `t3dd_ui_text`, `t3dd_ui_draw` | le vidage global est `GUI-F9` |
| `text/direct.rs` (ligne directe des lectures qui changent : chiffres tabulaires sans nouvelle mise en lignes) | **adapté** à l'intérieur du service de texte (un raccourci du cache pour les textes faits de caractères simples), invisible des composants | `t3dd_ui_text` | pas de second chemin de texte (contre `GUI-F14`) |
| `canvas.rs`, `presenter.rs`, `snapshot.rs` (image composée sur le processeur, recopiée chaque image) | **réécrits** : dessin par la carte, tuiles, composition ; la capture devient `ui.capture` | `t3dd_ui_draw` | composer toute la fenêtre sur le processeur à chaque image qui change est, selon toute vraisemblance, la plus grande part du temps par image que le journal de l'aperçu a relevé (§1) ; **aucun profil ne l'a montré** : hypothèse |
| `font.rs` (police de points) | **retiré** | — | la pile de texte la remplace |
| `sysmenu.rs` (les menus de l'éditeur donnés à la barre de menus du système par `muda` `=0.21.2`, sous macOS seulement ; identifiant d'une rangée fait de deux nombres écrits en texte ; accélérateurs écrits à la main pour quelques rangées) | **hors de ce design, repris par le pont du menu** de `presentation.md` (demande 23) : la façon de poser les rangées et de rendre l'identifiant d'une rangée choisie est la notion ; l'identifiant devient un nombre stable (aucun texte formé à chaque rangée) ; les accélérateurs sont lus de la table des raccourcis (§3.7), et une rangée d'édition se résout selon le focus (§13.5, demande 23) ; ce que l'aperçu sait de `muda` (sa version, sa pose `unsafe` sous Windows, l'impasse de GTK sous Linux) est repris au §10 | `presentation.md` (module `window`) | un seul pont, qui ne voit que des rangées résolues (§3.21) |
| `shell.rs` (l'en-tête, les deux rails d'icônes, la barre d'état, et la **table unique des menus** `MENUS`, lue par `sysmenu.rs`) | la table des menus devient le **contenu** des menus de l'application, en données, chez `editeur.md`, lue par le `MenuModel` (§3.15.5) : une seule définition pour le menu natif et les menus dessinés ; l'en-tête, les rails et la barre d'état sont des panneaux, **hors de ce design** ; l'en-tête devient le composé commun `window.header`, avec ses zones (§3.15.6), pour toutes les fenêtres | `editeur.md` | une seule table de menus, déjà le choix de l'aperçu |
| `labels.rs` (chaque mot de la fenêtre dans une seule table, en quinze langues : français, anglais, allemand, espagnol, hindi, indonésien, italien, japonais, coréen, portugais, russe, turc, vietnamien, chinois, arabe ; langue par `--language` ou celle du système) | **réécrit en messages** (§3.8) : chaque libellé devient une clé de texte, chaque langue un fichier de messages chargé à la demande ; **ses traductions sont gardées** comme contenu de départ des quinze fichiers (DEC-260) ; le choix de langue devient `ui.locale` | fichiers de messages de l'éditeur, chez `editeur.md` ; service de messages de `t3dd_ui_text` | aucun texte dans le code ; une langue ajoutée sans recompiler |
| `ui.rs` (les pièces dont les panneaux sont dessinés : carte de panneau et sa ligne de titre, bouton à icône, recherche et liste au repos, tête de section, interrupteur, filet ; et `Hit`, la liste de ce que la souris peut jouer, notée au dessin) | **réécrit** : chaque pièce devient un composant, ou une variante d'un composant qui existe déjà (`button.tool`, `section`, `toggle`, `field` en recherche, `rule`), dans la crate des composants ; plusieurs de ces pièces doublent aujourd'hui un composant de `widgets/` (tête de section, interrupteur, recherche), ce que DEC-265 interdit : elles se fondent dans le composant ; `Hit` devient la grille de choix (§3.7), tirée de la mise en page et non du dessin | crate des composants (question 5) ; `t3dd_ui::input` | une seule écriture par sorte, imposée (§3.5) |
| `panels.rs` (palette, arbre de la scène, propriétés, fichiers du projet, journal), `editor.rs` (la disposition), `viewbar.rs` (le document central et sa barre), `config.rs` (la fenêtre de réglages : recherche, liste des pages, page, Annuler, Appliquer, OK), `engine_settings.rs` (les réglages du moteur que montre cette fenêtre), `sample_data.rs` (données d'exemple) | **hors de ce design** : panneaux, disposition et fenêtre de réglages à `editeur.md` (la fenêtre de réglages, bâtie sur les composants `form`, `setting` et la liste de pages, lit le schéma des réglages de `reglages.md` §3.14 ; c'est une **fenêtre du système à notre en-tête**, DEC-275, jamais un panneau flottant dessiné dans la fenêtre principale comme dans l'aperçu au commit `dd2c79e3`) ; les données d'exemple sont retirées quand les registres les donnent | `editeur.md` | — |
| `app.rs` (fenêtre et boucle d'événements), `input.rs`, `args.rs`, `main.rs` | **hors de ce design** : boucle, fenêtre et entrées à `presentation.md` ; la ligne de commande à l'outil `t3dd` (`commandes.md`) | — | — |
| `session.rs`, `command.rs`, `history.rs` | **remplacés** par le registre de commandes et les transactions | `commandes.md`, `editeur.md` | une seule table d'actions |
| `space.rs`, `swarm.rs` | **remplacés** par le moteur de rendu (P3) et la scène | `renderer.md` | — |
| `selftest.rs` (l'aperçu se pilote lui-même) | **adapté** : essais sans fenêtre par `ui.input.simulate` et `ui.capture` | essais de `t3dd_ui` et de `examples/p3b-editeur` | même idée, par les commandes |
| essais : `widgets/chart_tests.rs` (valeurs de la charte), `widgets/tests.rs`, `widgets/composed_tests.rs` (comportements), `widgets/test_kit.rs` (outils d'essai communs), `text/tests.rs`, essais de dessin au pixel | **gardés** pour les valeurs (essais des jetons) et les comportements (rejoués sur `UiEvent`) ; **réécrits** pour le dessin (essais d'or par le dessinateur de référence) | idem | — |

### 3.17 L'accessibilité d'origine

**Dans le modèle de données dès le premier jour** (T-UI-7) : chaque élément a son `Semantics` (rôle,
nom par clé de texte, description, état, valeur, actions, relations « nommé par », « décrit par »),
que chaque composant remplit par sa partie `semantics`. **L'arbre accessible est une vue dérivée,
construite à la demande** : quand l'adaptateur du système dit qu'une technologie d'assistance s'est
branchée (`accesskit_winit` 0.34.2 : la demande de l'arbre initial), l'étape construit l'arbre entier
d'après les éléments, puis ne pousse que les mises à jour des éléments dont l'aspect « sens » est
sale ; aucun client : aucun arbre, aucune mémoire, aucun travail (`prep-ui-a11y`). Les identifiants des
nœuds sont ceux des entités d'interface (stables tant que l'élément vit).

**Une action d'assistance est une commande** (`commandes.md` §3.18.2) : activer, donner le focus,
poser une valeur, faire défiler, développer ; l'adaptateur la traduit en la même commande `ui.*`
qu'un clic ou qu'un agent, jamais en un second chemin (essai `ui_assistive_actions_are_commands`).
Elle arrive par l'interface d'accessibilité du système, donc avec l'origine `Person` (§3.7) : une
personne qui se sert d'un lecteur d'écran approuve comme une autre. Chaque fenêtre de l'éditeur, y
compris celles des listes et des dialogues (§3.15.5), a son adaptateur, créé par le crochet de
création de fenêtre (demande 5) ; un menu, une alerte et une notification du système sont rendus
accessibles par le système lui-même, sans rien de notre part : un gain de DEC-275.

**Le focus visible** : la charte n'a aucun anneau de focus (§2.8) ; XAG 112 et WCAG 2.4.7 demandent un
focus visible au clavier et à la manette. Le mécanisme : un état « focus visible » (`focus_visible`),
posé seulement quand le focus a bougé par le clavier ou la manette, retiré au premier appui du
pointeur ; ce qu'il dessine est un style d'état (§3.9). Le choix du dessin est la question 8.

**Réglages d'utilisateur lus de la plateforme** : la famille `ui_access.*` que réserve `reglages.md`
§3.18 (taille de texte, contraste, vision des couleurs, réduction du mouvement, sous-titres) est
**déclarée ici**, par le module `ui_access`, avec ses défauts et ses bornes (table « Réglages » du §9,
`scope = user`, `writer = player`, comme la famille le veut) ; chaque défaut est dérivé du fait
`platform.a11y.*` que `presentation.md` publie (§3.18) quand le système le donne, sinon la valeur
déclarée, avec son origine. Ce design les **applique** :

- l'**échelle de texte** (`ui_access.text_scale_permille`, 850 à 1 400 ‰ par pas de 50, la plage de la
  charte §2.6) est le troisième facteur de l'échelle d'une racine (§3.2) ;
- le **contraste** (`ui_access.contrast` : `standard` ou `high`) choisit le thème à fort contraste du
  thème courant (`contrast_dark` ou `contrast_light`, §3.9) ;
- la **vision des couleurs** (`ui_access.color_vision` : `typical`, `protan`, `deutan`, `tritan`,
  `achromat`) est appliquée **à la palette**, une fois, quand elle change : chaque couleur de jeton
  passe par une correction (une matrice 3 × 3 en lumière linéaire, d'après le modèle physiologique de
  G. M. Machado, M. M. Oliveira et L. A. F. Fernandes, « A Physiologically-based Model for Simulation
  of Color Vision Deficiency », IEEE TVCG 15(6), 2009, pour simuler la vision de la personne, puis
  la correction courante qui reporte l'écart perdu sur les canaux qu'elle distingue ; le résultat sur
  les teintes de domaine et de statut est à juger à l'écran, `[à vérifier]`) ; aucun coût par image, aucun élément relu (§3.9 : la palette seule est réécrite) ;
  les paires de contraste déclarées sont revérifiées après correction (`ui.check.access`). Un statut
  ne se dit jamais par la couleur seule : chaque jeton de statut a son glyphe (charte §2.5), règle
  vérifiée par `ui.check.access`. La correction de l'image du jeu elle-même est à `image-finale.md` ;
  ce design ne corrige que l'interface ;
- la **réduction du mouvement** (`ui_access.reduce_motion`) ramène toute durée d'animation à zéro,
  fixe le caret et coupe l'inertie du défilement ;
- les **sous-titres** (`ui_access.subtitles`, `ui_access.subtitle_scale_permille`) sont déclarés ici ;
  leur dessin est au lot `ui-sous-titres` de P6b. Minimums XAG et Game
Accessibility Guidelines par défaut (DEC-192) : taille de texte minimale par famille d'appareil
(`ui_access.min_text_px.*`), contraste minimal (`ui_access.min_contrast_permille`) ; la commande
`ui.check.access` contrôle une racine (texte sous le minimum, contraste insuffisant, élément
focalisable sans nom, ordre de focus rompu) et l'essai `access_check_every_example_screen` la joue sur
chaque écran d'exemple sans fenêtre.

**Consoles** : aucun adaptateur d'AccessKit ; le lecteur d'écran intégré (T-UI-8) est à P6b, écrit et
bloqué visible jusqu'aux kits (DEC-142).

### 3.18 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ressource | Très petite machine | Très grosse machine | Comment le système suit |
|-----------|---------------------|---------------------|-------------------------|
| cœurs | un ou deux workers : l'étape tourne sur le worker de l'image, les tâches de formage attendent leur tour dans la bande de fond, le budget de l'étape coupe et reporte | beaucoup de workers : murs, racines, formage et tracé des glyphes en parallèle ; les fenêtres de l'éditeur se mettent en page ensemble | le découpage suit le nombre de workers que l'ordonnanceur donne à l'image (`Scheduler::worker_counts`), jamais un nombre supposé |
| mémoire | `ui.layer.mode` en `live` (aucune tuile), atlas d'une page, cache de formes petit | tuiles pour toutes les fenêtres, atlas de plusieurs pages, caches larges | `ui.tiles.budget_bytes`, `ui.atlas.pages_max`, `ui.text.cache_bytes` : règles lues sur la mémoire et la carte au démarrage |
| carte graphique | intégrée, mémoire partagée, sans calcul (compute) : rien de ce design n'en exige ; tuiles à la composition (une lecture) | séparée, plusieurs : l'interface vit sur la carte principale (T-GPU-4) ; une fenêtre sur l'écran d'une autre carte compose sur la principale et présente par la sienne (`gpu.md` §3.19) | la taille des pages d'atlas et de tuiles se lit des limites de la carte |
| écran | 60 Hz, densité 1, SDR | 240 à 480 Hz, densité 2 à 3, HDR, plusieurs écrans d'échelles différentes | une racine par fenêtre avec son échelle et son rythme ; au repos aucune image quelle que soit la cadence ; en HDR, composition au blanc de papier |
| entrées | souris à 125 Hz | souris à 8 000 Hz | le passage de routage : un mouvement sur le même élément ne coûte qu'une lecture de cellule dans le passage, sans image ; l'interface ne voit qu'un changement d'élément ; au repos, les arrivées se regroupent en un passage par période de l'écran |

### 3.19 Table des chemins (DEC-142, DEC-148)

Une colonne par plateforme, à égalité ; aucune n'est le cas général. Xbox et PlayStation n'ont ni
winit ni les bibliothèques du bureau : leurs chemins passent par l'interface du kit que remplit le
backend de la console (`gpu.md` §3.23, `presentation.md` §3.20), écrits et bloqués jusqu'aux kits
(DEC-142). Le chemin 2 de l'export web (WebGPU, P8b) est à la table « Export web » (§8). Les noms de
capacité sont ceux de `presentation.md` quand la capacité est la sienne (`[text]`, `[accessibility]`,
`[pen]`).

| Capacité demandée | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Chemin de repli | État |
|-------------------|---------|------|-------|---------|-------|-------------|-------------|-----------------|------|
| `[draw]` instances, liaison unique, tuiles, composition | D3D12, modèle de shader 6.6 (plancher de `gpu.md`) | D3D12 du kit (`gpu.md` §3.23) | Vulkan 1.3 | Vulkan 1.3 | Metal 4, chemin Metal 3 écrit | Metal 4, chemin Metal 3 écrit | interface graphique du kit (`gpu.md` §3.23) | dessinateur de référence sur le processeur (essais, sans carte) | Metal : à mesurer ici ; D3D12, Vulkan : conçus sans être mesurés (vérifiés en CI par pilotes logiciels, DEC-148) ; consoles : écrits, bloqués jusqu'aux kits |
| `[curves]` glyphes en courbes exactes | shader de fragments, aucune extension | idem | idem | idem | idem | idem | idem | atlas à la taille la plus proche (flou à l'échelle) | conçu ; Metal à mesurer (`prep-ui-texte`) |
| `[fonts]` polices du système | DirectWrite (Fontique) | jeu livré seulement | fontconfig (Fontique) | dossier du système (peu fiable) et jeu livré | CoreText (Fontique) | CoreText (Fontique) | jeu livré seulement | jeu de polices livré (question 9) | macOS : lu par l'aperçu ; ailleurs conçu sans être mesuré |
| `[text]` texte et méthode de saisie | winit | clavier virtuel du kit, par l'interface du kit | winit sous X11 et Wayland | lot `ui-plateforme-saisie-mobile` (connexion de saisie de la vue, par `t3dd_android_bridge`) | winit | même lot (protocole de saisie de texte d'UIKit, par `t3dd_apple_bridge`) | clavier virtuel du kit | touches seules, la capacité dite absente | macOS : à mesurer ; iOS et Android : écrits, bloqués jusqu'au lot ; consoles : bloqués jusqu'aux kits |
| `[clipboard]` presse-papiers texte | `arboard` (Win32) | aucun | `arboard` (X11, Wayland) | même lot mobile | `arboard` (AppKit) | même lot mobile | aucun | presse-papiers interne au processus | conçu sans être mesuré ; consoles : sans objet (aucun presse-papiers du système), dit |
| `[a11y]` adaptateur d'assistance | AccessKit (UI Automation) | lecteur intégré (T-UI-8, P6b) et voix du kit | AccessKit (AT-SPI) | AccessKit Android | AccessKit macOS | AccessKit iOS | lecteur intégré (T-UI-8, P6b) et voix du kit | aucun arbre, dit par `ui.status` | conçu ; macOS à mesurer (`prep-ui-a11y`) ; consoles : écrits, bloqués jusqu'aux kits |
| `[accessibility]` réglages d'accessibilité du système (faits `platform.a11y.*`) | `presentation.md` | interface du kit | lot `ui-plateforme-a11y-faits` (portail du bureau, D-Bus, Rust sûr) | même lot (`t3dd_android_bridge`) | `presentation.md` | `presentation.md` | interface du kit | défauts déclarés de `ui_access.*` | Linux, Android : écrits, bloqués jusqu'au lot |
| `[pen]` stylet (pression, inclinaison) | lot `ui-plateforme-stylet` (messages de pointeur, `t3dd_win32_bridge`) | — | evdev, même lot | genre d'outil, même lot | tablette d'AppKit, même lot | crayon d'UIKit, même lot | — | un stylet est un pointeur sans pression | écrit, bloqué jusqu'au lot |
| `[os_drag]` glisser-déposer du système : entre nos fenêtres, vers le bureau, depuis lui (§3.15.4) | couche du système (`presentation.md` 14.6, 14.16 : source par `drag`, cible par winit 0.31 ou, sous condition, FW16 et FA10) | — | X11 : vers le bureau par XDND (`x11rb`) ; entre nos fenêtres, le glisser de l'interface ; Wayland : hors de portée (l'appareil de données est à winit) | — | couche du système (source par `drag`, cible FA10) | P8 | — | glisser de l'interface entre nos fenêtres par les positions d'écran (bloqué et dit sous Wayland) ; dépôt de fichiers par winit (`[os_drop]`) | défaut retenu (question 11) ; conçu sans être mesuré |
| `[os_drop]` fichiers déposés depuis le système, sans le pont ci-dessus (un jeu en fenêtre ; le repli) | winit | — | winit sous X11 ; Wayland : `[à vérifier]` dans winit 0.30.13 | — | winit | — | — | aucun dépôt, dit | conçu sans être mesuré |
| `[popup]` fenêtre sans bordure de la réserve, par-dessus le contenu (§3.15.5, ligne 2) | couche du système (`presentation.md` 14.5) | sans objet (hôte `layer`) | X11 : fenêtre hors du gestionnaire ; Wayland natif : selon la question 16 de `presentation.md` (l'éditeur par XWayland, recommandé) | sans objet (hôte `layer`) | couche du système | P8 (iPadOS) | sans objet | sans fenêtre : racine hors écran ; capacité absente : bloquée et dite ; une racine de l'éditeur ne se rabat jamais sur une couche dessinée | conçu sans être mesuré ; B11 de `presentation.md` le mesure ici |
| `[context_menu]`, `[alert]`, `[notification]`, fenêtre modale (§3.15.5, ligne 1) | couche du système (`presentation.md` 14.2, 14.6) | — | menu du clic droit et alerte : `absent` hors boîte à outils (sa question 19) ; notifications par le service du bureau | — | couche du système | P8 | — | **les replis de l'interface** : menu dans une fenêtre de la réserve, dialogue dans une fenêtre `Dialog` ; avis dans la ligne d'état et le journal | conçu ; la table complète, plateforme par plateforme, est celle de `presentation.md` 14.6 |
| `[clipboard_formats]` formats du moteur et images au presse-papiers du système | couche du système (`presentation.md` 14.6) | — | idem | — | idem | — | — | interne au processus | défaut retenu (question 16) ; `arboard` à vérifier pour notre type |
| `[cursor]` forme du curseur | `presentation.md` (`window.set`) | curseur du kit s'il y a une souris | `window.set` | aucun curseur | `window.set` | aucun curseur (pointeur d'iPadOS : `[à vérifier]`) | aucun | — | — |
| `[file_dialog]` boîtes de fichiers du système (§3.15.7) | boîte commune par `rfd`, sur le fil `t3dd-os-dialog` de la couche (`presentation.md` 14.6, 14.7) | aucune | portail du bureau par `ashpd` (sans `libdbus-1`) ; sans portail, `zenity` lancé comme programme | sélecteur du système, P8 | panneaux d'AppKit en feuille, par `rfd` | sélecteur de documents, P8 | aucune | aucune boîte dessinée : refus dit, chemin par commande | conçu ; macOS à vérifier ici ; Windows, Linux conçus sans être mesurés |
| `[own_header]` notre en-tête sur chaque fenêtre de l'éditeur, carte des zones publiée par l'interface et servie au système (§3.15.6) | couche du système (`presentation.md` 14.3) ; boutons selon sa question 12 | sans objet (plein écran) | couche du système ; boutons selon ses questions 12 et 19 | sans objet | couche du système : contenu sous une barre de titre transparente, les trois boutons du système gardés | sans objet | sans objet | sans `system_ui` : la fenêtre garde le cadre du système (`window.header_needs_system_ui`) | conçu ; macOS à vérifier à l'écran ici |
| `[app_menu]` menu de l'application, natif | sous un en-tête à nous : selon la question 13 de `presentation.md` (où se fondent les questions 3 et 10 de ce design) | aucun | selon la même question (barre du haut de l'écran sous KDE ; ailleurs, sa question 19) | aucun | barre de menus du système | iPadOS : menu du système `[à vérifier]`, P8 ; iOS : aucun | aucun | **jamais une barre dessinée** ; sans menu natif : bloqué et visible, tout reste jouable par raccourcis et par commandes (`ui.menu.choose`) | conçu ; macOS à vérifier à l'écran ici ; Windows, Linux conçus sans être mesurés |

### 3.20 Ce qui dépend de designs pas encore écrits

| Design manquant | Ce que ce design en attend | Sur quoi il s'appuie d'ici là | Lots qui l'attendent |
|-----------------|----------------------------|-------------------------------|----------------------|
| `shaders-et-pipelines.md` (P2) | compiler nos shaders (Slang) en paquets signés pour les trois API, au chargement (C-3) : la pipeline des instances (une, avec ses variantes par format de cible), celle des courbes, leur part de la passe finale | `gpu.md` (`create_pipeline` sur des artefacts scellés) ; le dessinateur de référence | `ui-dessin-carte` |
| `render-graph.md` (P2) | placer les barrières entre le tracé des tuiles et leur lecture à la composition | les accès déclarés dans l'en-tête de chaque bande (`gpu.md` §3.10) ; une passe de tracé et une lecture, dans cet ordre, sur la file principale | `ui-dessin-carte` |
| `renderer.md` (P3) | l'image d'une vue 3D, lisible sans copie par la composition, avec son point de la chronologie, à une résolution à elle (DEC-039) | une texture de `gpu.md` nommée par son indice de liaison ; un essai avec une image de vue de test | `ui-dessin-carte` (le genre `View`) |
| `image-finale.md` (P3c) | la passe finale qui compose la liste de composition au blanc de papier | le contrat de `presentation.md` §3.13 ; en P2-P3b la passe `compose` minimale de `presentation.md` (SDR) | `ui-dessin-carte` |

### 3.21 Les contrats déclarés en bas : aucune dépendance vers le haut (D14)

Les crates de ce design sont en couche 4 ; les producteurs d'entrées, la passe finale et le pont des
menus sont en couche 2 (`crates.md`). Chaque contrat que la couche 2 appelle ou lit est donc
**déclaré dans la crate de la couche 2**, en types qui ne nomment rien de l'interface ; la couche 4
le réalise ou le remplit, et le remet à un point froid (l'installation du module, un point de
service). Le graphe reste sans cycle, ce que vérifie `dev.crate_graph.check`.

| Contrat | Déclaré dans (couche) | Réalisé ou rempli par | Ce qu'il porte |
|---------|-----------------------|-----------------------|----------------|
| le routage des entrées (DEC-279) | `t3dd_input` (2) : `InputRouter`, `Routed`, le passage de routage et l'anneau routé, `RouteBounds`, et dans `InputStateBoard` les sommes et boutons tenus de l'application (un écrivain : le passage), les sommes capturées (par addition atomique), le mot du pointeur, le mot et le relevé de zone de chaque fenêtre, le relevé du passage (qui écrit quoi : §3.22) ; l'origine d'un enregistrement (`InputOrigin` : appareil, assistance, réponse du système, ou session qui l'a injecté) ; `frame.md` (couche 3) : le lot de routage (demande 30), qui appelle le passage de `t3dd_input` et pose la borne de l'image ; la table des accords qui suspendent la capture est publiée par `t3dd_ui` dans un type de `t3dd_input` (`CaptureBreakChords`) | `t3dd_ui` réalise `InputRouter` (`UiRouter`) et le remet au module `input` à son installation | une décision par enregistrement, dans le passage, lue sur l'instantané et la table de la main (§3.22) ; l'origine, posée par le producteur |
| la carte des zones de l'en-tête | `t3dd_platform` (2), **déclarée par `presentation.md` 14.1 et 14.3** : `WindowPart` (`Content`, `Drag`, `Minimize`, `Maximize`, `Close`, `SystemMenu`, `ResizeEdge`), `WindowPartMap` (liste bornée), `WindowPartCell` (un lecteur, jamais déchirée) et `WindowPartWriter` (le seul écrivain, ses cartes recyclées : aucune allocation en régime établi) | `t3dd_ui` **publie** la carte de chaque fenêtre (`publish`) à chaque mise en page qui change ses zones ; la couche du système la lit au test de zone | le système fait lui-même ce qu'il sait faire de l'en-tête (§3.15.6) ; aucune lecture de la grille de choix par le fil principal |
| ce qui s'ouvre, côté système | `t3dd_platform` (2), **déclaré par `presentation.md` 14.1** (l'interface n'en déclare aucun) : `WindowRole`, `RaisedWindowRequest`, `RaisedWindowPlaced`, `ContextMenuRequest`, `AlertRequest` (boutons à rôle, `person_only`), `NotificationRequest`, `FileDialogRequest`, `SystemDragRequest`, `SystemUiAnswer` (chaque réponse avec son origine), `DisplayIdentity`, et la fonction `place_raised` ; servi par `t3dd_system_ui` (module `system_ui`, absent par défaut d'un jeu) | `t3dd_ui` traduit `RaisedAsk` et ses modèles dans ces types et appelle les commandes `system_ui.*` | la couche ne voit ni clés de texte, ni commandes de l'interface, ni registre : des textes prêts, des rangées prêtes, des pixels prêts, et des identifiants à rendre ; un jeu sans `system_ui` nomme les demandes et reçoit « capacité absente » |
| la liste de composition | `t3dd_present` (2) : `FinalComposeList`, des entrées en termes de `gpu.md` seulement (image de vue par indice de liaison, rectangle et découpe ; couche de tuiles par ses pages, sa table de tuiles, son décalage, sa découpe, son opacité ; plage d'instances par tampon, plage et pipeline ; flou de fond) | `t3dd_ui_draw` la remplit à chaque image où quelque chose change et la **déplace** dans l'emplacement de l'image ; la passe finale la lit | la passe finale ne connaît ni éléments, ni jetons, ni tuiles au sens de l'interface : elle compose des images et trace des plages avec la pipeline qu'on lui nomme |
| le menu de l'application | `t3dd_platform` (2) : `NativeMenuRows` (rangées **résolues** : identifiant stable, libellé dans la langue, raccourci écrit, coche, grisure, sous-menu, séparateur, place réservée par le système) et leurs différences (demande 23, acceptée par `presentation.md` 14.4) | `t3dd_ui` traduit son `MenuModel` dans ces types, dans sa réserve de rangées (§3.15.5), et les remet à la couche | la couche ne voit que des rangées prêtes à montrer, et un identifiant à rendre |

Les demandes 1, 5, 8 et 23 du §13.5 sont écrites dans cette forme ; les demandes 24, 26 et 27 sont
réduites à ce que l'interface attend encore, la couche les ayant reprises (`presentation.md` 14.16).

### 3.22 Ce qui se partage entre fils, sans verrou, sans `unsafe`, sans allocation

Quatorze données sont lues ou remplies hors du fil qui les possède. Pour chacune : **un seul écrivain à
la fois**, ou, là où plusieurs fils doivent écrire, **une seule opération atomique entière par
écriture** (une addition, un échange comparé), et une forme que le Rust sûr accepte (07
« Concurrence », T-CPU-5). La main du moment est tenue par le seul passage de routage, entrée possédée
de son lot (`frame.md`, demande 30), que le compilateur garde à un seul fil à la fois ; les deux seules
données à plusieurs écrivains du routage sont le mot du pointeur (baissé par plusieurs, posé par le
passage seul) et les sommes capturées (avancées par addition, dont l'ordre ne compte pas).

| Donnée | Écrivain | Lecteurs | Forme | Pourquoi c'est juste | Essai |
|--------|----------|----------|-------|----------------------|-------|
| **l'instantané de choix et la table de la main** d'une fenêtre | l'étape : le nœud de la racine de cette fenêtre, sous le numéro de sa racine (les mots de l'étape entière, `hand_published` et `inbox_mark`, sont posés ensuite par un seul nœud, ligne `RouteBounds`), en deux publications par étape (§3.7, « La main publiée au plus tôt ») : **la main** (table de la main, tables des touches, état « bloquée », table des accords qui suspendent la capture, avec les demandes de main, ligne suivante) à son départ ou à la fin de sa sous-étape 3 ; **la géométrie** (cellules, voisins des flèches) à la fin de sa sous-étape 7 | le passage de routage, sur le worker de son lot ; la relecture du curseur libre (le numéro seulement) | un tableau de mots atomiques (`AtomicU64`), réservé à l'ouverture de la racine pour le plus grand écran connu : par cellule, un **numéro de séquence** puis `ui.hit.cell_entries` entrées de deux mots (le rectangle en quatre entiers de 16 bits, en pixels physiques ; le numéro de l'élément et ses drapeaux, sur 32 bits chacun : prend le pointeur, prend le focus au clic, prend le pointeur à l'appui, peut changer la main, et les entrées qui l'activent) ; à côté, la **table de la main** : `ui.focus.map_slots` lignes par racine, une par élément focalisable (son numéro, sa portée, l'élément qui reçoit le focus d'un clic sur lui, ses voisins de Tab, de Maj+Tab et des quatre flèches, la cible d'Échap et la marque « peut refuser de se fermer » de sa surface, la marque « peut changer la main » et les entrées qui l'activent, l'indice de la table des touches de sa portée ; les raccourcis y portent leur marque `hand_neutral`) ; les **tables des touches** des portées (un champ de bits des touches physiques prises, une petite table d'accords de `ui.hit.claimed_chords` mots, les raccourcis `global`) ; l'état « bloquée » de la racine sous une modale | la technique de l'anneau séquencé de `core.md` §3.4 (`SequencedRing`, d'après H.-J. Boehm, « Can Seqlocks Get Along With Programming Language Memory Models? », 2012) appliquée cellule par cellule, **avec les ordres de mémoire de Boehm** : l'écrivain pose le numéro impair (écriture relâchée), puis une **barrière de libération**, écrit les entrées (écritures relâchées), puis pose le numéro pair (écriture en libération) ; le lecteur lit le numéro (lecture en acquisition), copie les entrées (lectures relâchées), puis une **barrière d'acquisition**, relit le numéro (lecture relâchée), et recommence si les deux lectures diffèrent ou si le numéro est impair, au plus `ui.hit.read_retries` fois, puis le passage attend (§3.7 : il s'arrête avant l'enregistrement, pose « reste à router », et la publication suivante le relance) et compte (`route.read_retries_out`, `ui.stats`). Sans ces deux barrières, une lecture mêlée passerait sur une machine ARM : l'essai `router_reads_snapshot_while_published` tourne sur la machine de mesure, qui est ARM, et le verrait. **Deux numéros de plus** couvrent ce qu'une cellule ne couvre pas : un **numéro de génération de la grille** (taille des cellules, nombre de colonnes et de lignes), posé par la même règle quand la fenêtre grandit au-delà de l'écran prévu et que la taille des cellules double, que le lecteur lit avant la cellule et relit après (s'il a changé, il recommence avec la nouvelle géométrie) ; et un **numéro de la main** (table de la main, tables des touches, état « bloquée », table des accords qui suspendent la capture), écrit une fois par étape, à la publication de la main, et lu par le passage sous le même protocole, avant les cellules ; la main porte sous ce numéro la **marque de boîte** `inbox_mark` (la position d'écriture de la boîte que l'étape a lue à son départ, jusqu'où sa sous-étape 1 lit : le passage arrêté ne reprend que si elle atteint l'entrée qui l'a arrêté, §3.7) ; le numéro de lancement qu'il publie est `hand_published`, et celui de la géométrie, `geometry_published` (`RouteBounds`, ci-dessous). Une cellule n'est réécrite que si une région abîmée la touche ; une ligne de la table de la main, que si l'élément, sa portée ou ses voisins ont changé. Tout est fait de mots atomiques : aucun verrou, aucun `unsafe`. Le tableau est une **possession partagée d'infrastructure** (DEC-115) entre le module `ui` et son passage de routage, une par fenêtre, prise à l'ouverture de la racine (hors de l'image), visible par `ui.root.get` ; une fenêtre qui grandit au-delà de l'écran prévu double la taille de ses cellules dans le même tableau : aucune nouvelle allocation pendant que le passage lit ; à la fermeture de la racine, le passage cesse de lire sa case (un mot atomique) et le dernier porteur rend le tableau | `router_reads_snapshot_while_published` (un écrivain publie sans arrêt, cellules, table de la main et changements de géométrie mêlés, pendant que quatre fils lisent : chaque lecture voit une cellule entière et une table entière, anciennes ou neuves, jamais mêlées ; nombre de relectures borné ; lancé sur ARM et sur x86-64), `routing_allocates_nothing`, `grid_regrowth_seen_by_readers` |
| **les demandes de main** d'une racine (§3.7) | l'étape, seule, à la publication de la main | le passage de routage, au début de chaque passage, avant de router | une file `SpscRing` de `ui.route.hand_requests` places, réservée à l'ouverture de la racine ; une demande tient en deux mots (sa sorte : focus donné, focus rendu, capture donnée ou retirée, choix exact d'une cellule pleine, réponse à une entrée qui a fait attendre ; l'élément, le joueur, le numéro de la publication qui la porte) | un écrivain, un lecteur, l'anneau de `core.md` ; le passage n'applique une demande qu'une fois la main de même numéro lue (une demande ne nomme jamais un élément que la table ne connaît pas encore) ; **une place est toujours gardée** pour la réponse à une question de choix et à une entrée qui a fait attendre : le reste des demandes n'en prend que `ui.route.hand_requests` − 1 ; file pleine pour le reste : l'étape le garde pour sa publication suivante, compté (`route.requests_full`) : aucune demande n'est perdue, et aucune réponse attendue n'attend derrière elles | `hand_requests_applied_before_routing`, `hand_request_waits_for_its_table`, `answer_place_always_kept` |
| **la boîte d'arrivée** de l'interface (§3.7) | le routeur de l'interface (`UiRouter`), appelé par le passage sur son worker : il écrit lui-même l'entrée et rend `Routed::Ui` (m7) | l'étape, à sa sous-étape 1, un seul nœud pour toutes les racines (m8) | un `SpscRing` de `ui.route.inbox_records` **entrées de boîte** (`InboxEntry` : l'enregistrement de 64 octets, l'élément qui le reçoit, sa sorte, une entrée ou une question de choix ; 80 octets), réservé à l'installation du module : l'élément n'a plus à tenir dans l'enregistrement | un écrivain, un lecteur ; boîte pleine : le passage s'arrête avant l'enregistrement qui ne tient plus, le laisse dans son anneau, pose « reste à router », et la publication suivante le relance, compté (`route.inbox_full`) : rien n'est perdu ni réordonné ; une question de choix qui ne tient pas attend de même | `inbox_full_stops_routing_never_drops` |
| **l'anneau routé** de l'application (§3.7 ; `presentation.md`, demande 1) | le passage de routage | la frontière du pas de la piste des entrées | un `SpscRing` de `input.routed_ring_records` enregistrements, réservé à l'installation du module `input` | un écrivain, un lecteur ; **anneau plein : le passage ne s'arrête pas** : l'enregistrement est versé dans les sommes et les boutons tenus de l'application, marqué débordé, compté (`input.routed_full`, `input.status`), et la frontière suivante resynchronise (B2) | `routed_ring_keeps_one_writer`, `routed_full_spills_into_sums_never_stops` (lot `entrees-porte`), `paused_app_never_blocks_ui_routing` |
| **le mot du pointeur** d'une fenêtre (§3.7 ; dans `InputStateBoard`, demande 1) | **posé** par le passage seul (par un échange comparé contre la génération lue à sa borne) ; **baissé** par un échange comparé qui avance la génération, par le passage (perte d'activation, demande de main « capture retirée »), par l'étape à l'instant où elle retire la capture, et par le producteur des touches ou des boutons, ou l'injection, après avoir écrit un accord de la table qui suspend la capture ; le bit « zone calme » est posé et effacé par le passage seul | les producteurs du mouvement relatif et de la molette, et l'injection (le bit « posée ») ; les mêmes, pour compter ou non une arrivée (le bit « zone calme ») | un `AtomicU64` : la vue de l'application qui tient le pointeur (30 bits), le bit « posée », le bit « zone calme », une génération (32 bits) | chaque écriture est une opération atomique entière ; une baisse ne se perd jamais : la pose échoue si la génération a changé depuis la borne du passage, et la capture ne revient que par une décision publiée ; le mot porte tout ce qu'il dit (écriture en libération, lecture en acquisition) ; un mouvement écrit avant la baisse est sommé, un mouvement écrit après ne l'est pas : sur un même fil, l'ordre du fil ; entre deux fils, le reste nommé au §3.7 | `captured_motion_summed_once`, `capture_given_and_taken_only_by_interface`, `capture_lowered_after_its_chord_is_written`, `capture_lowered_by_producer_never_reposed_blindly`, `stage_lowers_capture_at_decision` |
| **les sommes capturées** d'un appareil (M5 ; `InputStateBoard`, demande 1) | les producteurs du mouvement relatif et de la molette de cet appareil, et l'injection, chacun à l'arrivée, pendant que le mot est posé | la lecture du début de l'image, la relecture d'avant l'envoi, la frontière et sa resynchronisation, le chemin `gpu` de la caméra (`presentation.md` §3.11) | deux `AtomicI64` par axe sommé, à l'échelle `MOTION_SUM_SCALE`, monotones | plusieurs écrivains **par addition atomique** (l'addition ne dépend pas de l'ordre, la règle d'un appareil injecté de `presentation.md` §3.9) ; chaque enregistrement sommé porte la marque « déjà sommé » et va toujours à l'application ; un lecteur lit une différence de sommes, comme les sommes d'origine | `captured_motion_summed_once`, `marked_motion_never_reaches_ui`, `injected_motion_follows_capture_word` |
| **les sommes et les boutons tenus de l'application** d'un appareil (M5) | le passage seul, pour ce qu'il donne à l'application (ce qui tient dans l'anneau routé, et ce qu'il y verse quand il est plein) | la lecture du début de l'image, la relecture d'avant l'envoi, la frontière (trois lecteurs sur d'autres fils) | deux `AtomicI64` par axe sommé ; un mot de bits atomique par bloc de boutons | un écrivain ; écriture en libération après l'enregistrement routé, lecture en acquisition ; un mouvement est dans ces sommes **ou** dans les sommes capturées, jamais les deux | `app_sums_skip_ui_routed_motion`, `app_sums_have_one_writer` |
| **les bornes du routage** (`RouteBounds`, demande 1 ; un jeu par étage de sortie qui porte une étape d'interface, un seul aujourd'hui, `frame.md` §3.17 point 2) | `image_started` : le conducteur, avant de lancer un lot d'image ou d'étape sans image, en tenant l'état de l'étape ; `hand_published`, `geometry_published` : l'étape, un seul nœud, une fois par lancement, après la main (la géométrie) de toutes les racines de l'étage (t3) ; `pending` (« reste à router ») et `routed_until` : le passage | le passage (toutes) ; l'étape (`pending` à ses publications, `routed_until` pour ses minuteries) ; le conducteur (`pending`) | des `AtomicU64`, un par borne | un écrivain chacune ; écriture en libération, lecture en acquisition ; le conducteur ne pose `image_started` (le numéro du lancement de l'étape, une image ou une étape sans image) qu'aucun lot de routage en vol, et n'en lance aucun avant le lancement de l'étape ; un passage qui lit `image_started > hand_published` ne route rien du tout ; si bien qu'aucun passage n'écrit dans la boîte entre la borne et la publication de la main, et que l'étape lit sa boîte jusqu'à sa marque sans écrivain concurrent sur ce qu'elle lit ; `pending` et les publications : le passage pose `pending` puis relit la publication attendue, l'étape publie puis lit `pending`, chacun avec une barrière `SeqCst` entre les deux : au moins l'un voit l'autre, et le réveil reçu pendant un lot de routage est retenu par le conducteur jusqu'à sa fin : aucune relance n'est perdue (§3.7) ; l'état de l'étape étant une seule entrée possédée, deux étapes n'écrivent jamais ces mots à la fois | `pending_set_after_publication_is_never_missed`, `publication_during_routing_lot_relaunches_at_its_end`, `stage_only_lot_never_overlaps_image_lot`, `hand_published_after_every_root`, `pass_during_stage_waits_for_its_publication`, `bound_published_even_without_stage_work`, `publication_relaunches_held_pass`, `held_pass_resumes_only_on_its_answer` |
| **le mot de zone** d'une fenêtre (zone calme ou zone libre d'une vue de l'application) | le passage seul, à la fin de son tour | le producteur des positions de la fenêtre ; les producteurs du mouvement relatif (le bit « zone calme » du mot du pointeur) | deux `AtomicU64` sous numéro de séquence : le rectangle (quatre entiers de 16 bits, en cellules), la sorte et la génération | un écrivain ; lecture sous numéro, au plus `input.read_retries` relectures, puis le producteur compte la position comme sortie (le côté sûr : une arrivée de plus, jamais un mouvement de trop pour l'application) | `calm_zone_exit_wakes_once`, `zone_report_has_one_writer` |
| **le relevé de zone** du producteur des positions d'une fenêtre | ce producteur seul, à chaque position, quand une zone est publiée | le passage (à sa borne), la relecture du curseur libre | un `AtomicU64` : la génération testée, le nombre de positions sorties | un écrivain ; un test géométrique, rien d'autre : le producteur ne décide aucune cible | `free_cursor_excursion_over_hud_never_reaches_camera`, `zone_report_has_one_writer` |
| **le relevé du passage** (pour la relecture du curseur libre) | le passage seul, à sa borne | les deux lectures de l'image | quelques `AtomicU64` sous numéro de séquence : le relevé de zone lu, le compte des arrivées qui ne sont ni un mouvement ni une position, les numéros de main et de géométrie lus, « arrêté ou non », la part des sommes d'origine consommée par appareil | un écrivain ; lecture sous numéro, au plus `input.read_retries` relectures, puis la relecture garde les sommes du passage (le cas sans gain, jamais faux) | `free_cursor_camera_rereads_what_a_pass_would_route` |
| **le cache de formes** | la sous-étape 5 (texte), seule, par `&mut TextService` : prise des résultats, formage immédiat sous budget, insertion, comptes des éléments qui tiennent une forme | les mesures de la mise en page, en parallèle (sous-étape 6), par `&TextService` : un emprunt partagé d'un type `Sync` sans mutabilité intérieure | une table bornée en octets, clés comparées en entier (§3.8), possédée par le module `ui_text` | le cache n'est jamais écrit pendant que les mesures le lisent : l'ordre des sous-étapes le garantit, et le compilateur le vérifie (les mesures ne reçoivent qu'un emprunt partagé). Le cache étant commun à toutes les racines, cela impose **une barrière commune à toutes les racines** entre la sous-étape 5 et la sous-étape 6 : aucune racine ne mesure tant qu'une autre forme encore ; c'est accepté (la sous-étape 5 est courte, sous budget) et c'est un point de synchronisation de l'étape, pas de l'image. Les **tâches de formage** ne touchent pas le cache : elles reçoivent le texte et le style résolu dans un tampon à elles (ci-dessous), forment avec le contexte de leur worker (un contexte de Parley et une collection de Fontique par worker, `WorkerLocal`, `ordonnanceur.md` §3.18), et rendent leur résultat par une file de résultats (`BoundedQueue` de `core.md`, à plusieurs écrivains) que la sous-étape 5 vide ; une police chargée s'inscrit dans chaque contexte à son usage suivant, par un numéro de version, hors du chemin de l'image | `measures_share_text_service_read_only`, `shaping_never_blocks` |
| **l'atlas des glyphes et le magasin de courbes** | leur propriétaire seul : `t3dd_ui_text` côté processeur (la place d'un glyphe dans une page est donnée par lui, quand le glyphe est demandé), `t3dd_ui_draw` côté carte (l'envoi par `RangeBuffer`) | les tâches de tracé ne lisent ni n'écrivent l'atlas | une tâche de tracé reçoit la taille à tracer et un **tampon de tracé** pris dans une réserve faite à la préparation du module (`ui.text.raster_slabs` tampons, chacun à la taille de la plus grande lettre de l'atlas en couleur, (`ui.text.atlas_max_px` + 2)² × 4 octets) ; le tampon est **déplacé** dans la tâche, puis rendu par la file des résultats ; le propriétaire copie la couverture dans la page, et le tampon revient à la réserve ; aucun tampon libre : la tâche attend dans sa bande et le glyphe reste en courbes (compté) ; les courbes d'un glyphe voyagent de même | par possession, jamais par partage : un seul fil tient un tampon à un instant donné | `raster_slabs_move_never_shared` |
| **les plages d'instances** pendant la peinture parallèle (sous-étape 8) | chaque élément au dessin sale écrit **sa** plage | — | l'étape découpe le tableau d'instances de la racine en tranches disjointes (une découpe successive du tableau en tranches mutables, une par élément ou par lot d'éléments) et donne chaque tranche à une tâche | des tranches disjointes : le compilateur le garantit | `paint_ranges_are_disjoint` |

Le reste **se déplace** sans se partager : la liste de composition (dans l'emplacement de l'image), les
différences du menu, les demandes de boîte de fichiers et toutes les demandes de ce qui s'ouvre
(fenêtres de la réserve, menus du clic droit, alertes, avis, glisser-déposer du système : dans la file
des demandes du fil principal), le texte copié vers le presse-papiers (dans un tampon réservé). Le fil
principal ne lit **rien** de l'interface : la carte des zones de l'en-tête est **publiée** par
l'interface dans la case de la couche du système (`WindowPartCell`, `presentation.md` 14.3 : une
référence échangée atomiquement, un seul écrivain, jamais déchirée), à chaque mise en page qui la
change. **Ce partage n'alloue rien en régime établi, redimensionnement compris** (accord avec
`presentation.md` 14.3, reprise MA de la conformité ciblée du 2026-11-30 ; l'ancienne phrase, « la
seule allocation de ce partage, une carte par publication », allouait à chaque image pendant un
redimensionnement) : l'écrivain (`WindowPartWriter`, tenu par l'étape) garde
`system_ui.header.map_slots` cartes, réservées à `system_ui.header.zones_max` zones à la création de
la fenêtre ; il remplit en place une carte dont il est le seul porteur, puis l'échange ; une carte
qu'un test de zone lit encore a un porteur de plus et n'est pas réécrite. Si toutes sont tenues, la
publication passe à l'étape suivante (la carte précédente reste, entière), comptée par la couche
(`system_ui.header.publish_deferred`) ; jamais d'allocation, jamais d'attente. L'essai
`ui_stage_allocates_nothing` est joué **aussi pendant un redimensionnement** (une fenêtre dont la
taille change à chaque image, l'en-tête republié à chaque image : zéro allocation après
l'échauffement).

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates (D14) : les composants
passent par une table statique de fonctions écrite par la dérivation ; les frontières vers les autres
crates sont des traits objets appelés à des points froids.

```rust
// t3dd_ui — the interface world, roots, elements
pub struct UiWorld { /* the ECS world of the interface: one per host, outside the world photo */ }
define_handle! { pub struct RootId; }                       // a window, a player's share, a world panel, an offscreen capture
define_handle! { pub struct ElementId; }                    // the entity of an element in the interface world
pub struct UiPath(/* <screen>/<id>/<id>, the stable path of ui.* commands */);
pub enum RootTarget { Window(WindowId), PlayerShare { window: WindowId, player: PlayerId }, WorldPanel(EntityRef), Offscreen(Extent2d),
                      Raised { window: WindowId, owner: RootId } }   // a borderless system window of the pool, or a dialog window with our header
pub struct RootInputs { pub size_px: Extent2d, pub scale: f32, pub safe_area: Edges, pub direction: TextDirection,
                        pub locale: LocaleId, pub density: DensityId, pub theme: ThemeId, pub raised_host: RaisedHost }
impl UiWorld {
    pub fn open_root(&mut self, target: RootTarget, inputs: &RootInputs) -> Result<RootId, UiError>;   // off-image or at a service point; command ui.root.open
    pub fn close_root(&mut self, root: RootId) -> Result<(), UiError>;                                   // command ui.root.close
    pub fn set_root_inputs(&mut self, root: RootId, set: &RootInputsSet) -> Result<(), UiError>;        // overrides above the platform's values; ui.root.set / reset
    pub fn hit_at(&self, root: RootId, point: Vec2) -> HitAnswer;                                         // read on the published snapshot; ui.hit.get
    pub fn open_screen(&mut self, root: RootId, screen: &CompiledScreen, under: Option<ElementId>) -> Result<ElementId, UiError>; // one creation batch
    pub fn close(&mut self, element: ElementId) -> Result<(), UiError>;    // one destruction of the subtree, at the application point
    pub fn resolve(&self, path: &UiPath) -> Option<ElementId>;
}

// screens: a scene document of purpose "ui_screen", compiled once per content digest
pub struct CompiledScreen { /* columns ready to copy: keys, rules, style refs, text keys, interactions, semantics, feeds, intents */ }
pub fn compile_screen(doc: &SceneDocument, registry: &ControlRegistry) -> Result<CompiledScreen, UiError>; // off-image
pub struct UiBuilder<'a> { /* the same result as a document, written in Rust: elements by registered kind */ }

// t3dd_ui — the control contract (DEC-265)
pub enum ControlShape { Leaf, Composite }
pub enum ControlRole { FieldText, FieldNumber, /* … the closed list of src/control/roles.rs (§3.5) … */ Game(NameId) }
pub struct ControlSpec {                                      // written by #[derive(Control)]
    pub kind: NameId, pub role: ControlRole, pub shape: ControlShape,
    pub origin: &'static str,                                 // the crate that declares the kind: game.* refused to t3dd_*, the rest refused to a game
    pub variants: &'static [NameId],                          // a variant is a parameter of the kind, never a second kind
    pub intents: &'static [IntentCode],                       // empty for the primitive kinds: nothing can bind Pressed to a box
    pub raises: &'static [RaisedSpec],                        // what this kind can open over the content (§3.15.5); the only way to open
    pub state: ComponentKey,                                  // the ECS component holding the control's state
    pub measure: Option<fn(&ControlCtx<'_>, &LayoutAsk) -> Size>,
    pub paint: Option<fn(&ControlCtx<'_>, &mut Painter<'_>)>,               // Leaf only
    pub compose: Option<fn(&ControlCtx<'_>, &mut Composer<'_>) -> Result<(), UiError>>, // Composite only
    pub event: fn(&mut ControlCtxMut<'_>, &UiEvent) -> Intent,
    pub semantics: fn(&ControlCtx<'_>, &mut SemanticsOut<'_>),
    pub apply: fn(&mut ControlCtxMut<'_>, &UiValue) -> Result<(), UiError>,
}
pub struct ControlRegistry;
impl ControlRegistry {
    pub fn register(&mut self, spec: &'static ControlSpec) -> Result<(), UiError>;  // ui.control_role_taken, _unknown, _reserved, ui.control_shape_mismatch
    pub fn list(&self) -> &[&'static ControlSpec];
}
pub struct Painter<'a> { /* no public constructor: lent by the stage to a registered Leaf's paint only */ }
impl Painter<'_> {
    pub fn rect(&mut self, rect: RectF, fill: Paint, border: Option<(f32, Paint)>, radii: Radii);
    pub fn shadow(&mut self, rect: RectF, radii: Radii, blur: f32, offset: Vec2, color: Paint);
    pub fn text(&mut self, text: &ShapedRef, at: Vec2, color: Paint, cut: Cut);
    pub fn icon(&mut self, icon: IconId, size: f32, at: Vec2, tint: Paint);
    pub fn image(&mut self, image: BindIndex, rect: RectF, uv: RectF, slices: Option<Insets>, tint: Paint);
    pub fn stroke(&mut self, path: StrokePiece, width: f32, paint: Paint, dash: Option<Dash>);
    pub fn view(&mut self, view: ViewOutputId, rect: RectF);       // composed later, never in a tile
    pub fn backdrop(&mut self, rect: RectF, radii: Radii, blur: f32);
    pub fn animate(&mut self, prop: PaintProp, from: f32, to: f32, duration_ms: u32, curve: CurveId); // evaluated in the shader
}
pub struct Composer<'a> { /* creates children by registered kind only; no Painter */ }
impl Composer<'_> {
    pub fn child(&mut self, kind: NameId, key: ElementKeyId) -> Result<ElementId, UiError>;
    pub fn rules(&mut self, element: ElementId, rules: &LayoutRules);
    pub fn style(&mut self, element: ElementId, style: &StyleRefs);
    pub fn text(&mut self, element: ElementId, text: TextSource);
    pub fn on(&mut self, element: ElementId, intent: IntentCode, command: CommandRef, args: &ArgsTemplate) -> Result<(), UiError>; // ui.intent_not_declared
    pub fn feed(&mut self, element: ElementId, slot: PropSlot, source: FeedSource);
}
pub enum Intent { None, Changed(UiValue), Committed(UiValue), Cancelled(UiValue), Pressed, Toggled(bool), Chosen(u32),
                  Opened, Closed, Scrolled(f64), Edited, Submitted, Reverted, Copy, Cut, Paste,
                  DragStarted(DragPayloadRef), Dropped(DropAt), GestureBegin, GestureUpdate(UiValue), GestureEnd(UiValue),
                  Own(IntentCode, UiValue) }
pub enum Availability { Live, Refused { reason: TextKey }, Inert }

// t3dd_ui — feeds (no polling)
pub enum FeedSource { Field { world: PublishedWorldId, entity: EntityRef, path: FieldPath }, Setting(SettingId),
                      Document { doc: DocumentId, path: FieldPath }, Query { topic: TopicId, command: CommandRef, args: ArgsTemplate },
                      Countdown { until: Nanos } }

// t3dd_ui — input. The contract lives in t3dd_input (layer 2, presentation.md amendment, §13.5 request 1):
//   pub enum Routed { App, Ui, HoldAfter, HoldBefore }
//   pub trait InputRouter: Send { fn route(&mut self, record: &InputRecord, board: &InputStateBoard) -> Routed; }
//   pub struct RouteBounds { /* image_started (conductor), hand_published, geometry_published (ui stage),
//                              pending, routed_until (the pass): one AtomicU64 each, one writer each */ }
//   pub struct CaptureBreakChords { /* one bit per chord of one key and modifiers (16 logical modifier sets x BUTTON_CODES,
//                                     for the keyboard and for pad buttons: 2 KiB), never full, reserved when
//                                     the root opens, published by t3dd_ui with the hand, read by the key and
//                                     button producers, one word per key */ }
// The routing lot of frame.md (request 30) owns the router state and calls the routing pass of t3dd_input.
// t3dd_ui only implements it; the producers never name a type of t3dd_ui and decide no target.
pub struct UiRouter { /* the hand of the moment (focus, history, pointer captures, held buttons), the inbox writer,
                          the hand-request reader, the pointer zone it publishes; reads the published hit snapshots
                          and hands (§3.22); never allocates */ }
impl t3dd_input::InputRouter for UiRouter { /* ... */ }
pub enum InboxKind { Entry, HitQuestion }                    // a routed record, or a question for an exact hit
pub struct InboxEntry { pub record: InputRecord, pub target: ElementId, pub kind: InboxKind }   // 80 bytes
pub struct HandDeclaration { pub changes_hand: bool, pub activates_on: ActivationSet, pub may_refuse_close: bool }  // per role
pub enum PointerMoves { None, Over, Captured }               // Interaction.moves
pub enum ViewInputOwner { Ui, Game }                          // Interaction.input_owner, View elements only
pub struct UiEvent { pub at: Nanos, pub root: RootId, pub player: PlayerId, pub device: AttachedDevice, pub origin: InputOrigin, pub kind: UiEventKind }
pub struct ShortcutTable { /* chord -> command, per scope; conflicts refused at load */ }

// t3dd_ui — images (§3.10): no file decoding here; the asset variant arrives in P4
pub enum ImageRef { Bound(BindIndex), Pixels(UiImageId), /* P4: */ Asset(AssetId) }
pub struct UiImages;
impl UiImages { pub fn register(&mut self, rgba8: &[u8], size: Extent2d) -> Result<UiImageId, UiError>; } // off-image copy to a texture

// t3dd_ui — large-component mechanisms
pub trait RowSource: Send { fn count(&self) -> u64; fn key(&self, row: u64) -> RowKey; fn height(&self, row: u64) -> RowHeight;
                            fn fill(&self, row: u64, into: &mut RowBinder<'_>); }   // read only when a RowChange names it, never per image
pub enum RowChange<'a> { Count(u64), Changed(&'a [RowKey]), Inserted { at: u64, n: u64 }, Removed { at: u64, n: u64 },
                         Moved { from: u64, to: u64, n: u64 }, Reset }
impl ControlCtxMut<'_> { pub fn rows_changed(&mut self, list: ElementId, change: RowChange<'_>); }   // from the component, when its feed fires
pub struct FreeSurfaceView { pub offset: [f64; 2], pub zoom: [f32; 2] }
pub struct TextDraft { /* parley PlainEditor + reserved storage + local undo */ }
pub struct TextDocument { /* paragraphs, each its parley layout, virtualised like rows; external style runs */ }
pub struct DragSession { /* per pointer: payload, ghost, current target, allowed operations */ }
// t3dd_ui — what opens over the content (§3.15.5, DEC-275): one form, two hosts
pub enum RaisedHost { System, Layer }                          // per root: editor and tools System, games Layer
pub enum RaisedContentKind { Menu, Alert, Notice, Tip, Screen }
pub struct RaisedSpec {                                        // fixed part, a constant of the control's table
    pub content: RaisedContentKind, pub keys: RaisedKeys, pub pointer_through: bool, pub modal: bool,
    pub close_on: CloseRules, pub sides: &'static [Side], pub align: Align, pub size: SizeAsk,
}
pub enum RaisedKeys { Takes, Shares /* text to the field, navigation keys to the list */, Leaves }
pub struct CloseRules(u16);                                    // Escape, PressOutsideChain, FocusLeftChain, AppDeactivated, OwnerScroll, AnchorGone, SystemDialogOpened
                                                               // the chain (owner window + what it opened) never counts as outside
pub enum RaisedAnchor { Rect(RectF), Point(Vec2), CenterOfWindow }   // in owner-root points; never a screen position
pub enum RaisedContent<'a> { Menu(&'a MenuModel), Alert(&'a AlertModel), Notice(&'a NoticeModel), Tip(&'a TipModel), Screen(&'a CompiledScreen) }
define_handle! { pub struct RaisedId; }
impl ControlCtxMut<'_> {
    pub fn raise(&mut self, slot: u8, anchor: RaisedAnchor, content: RaisedContent<'_>) -> Result<RaisedId, UiError>; // no allocation
    pub fn lower(&mut self, raised: RaisedId);
}
// placement: t3dd_platform::place_raised (presentation.md 14.5), the only placement function, called by the Layer host too
pub struct MenuModel { /* rows; resolved into t3dd_platform::NativeMenuRows, in a fixed reserve, for the system bar and the system context menu (§3.21) */ }
pub struct AlertModel { /* message and detail keys + args, buttons (key, role: default | cancel | destructive), loses_work, what is lost, person_only;
                         default button is always the one that loses nothing */ }
pub struct NoticeModel { /* level, title and body keys + args, optional action (CommandRef + label key), replaces,
                          poster: SessionId — the action plays under it (§3.7, rule 2) */ }
pub struct TipModel { /* name, explanation, shortcut read from the table, refusal reason */ }

// t3dd_ui — where an input comes from (§3.7). The type lives in t3dd_input (layer 2), set by the producer.
//   pub enum InputOrigin { Person, Session(SessionId) }      // device, assistive action, system answer | injected by a command
// Interaction.person_only: events whose origin is not Person are ignored, and ui.* commands aimed at it are refused (ui.needs_a_person).
// Interaction.window_part: t3dd_platform::WindowPart { Content, Drag, Minimize, Maximize, Close, SystemMenu, ResizeEdge } (§3.15.6);
// the interface publishes one t3dd_platform::WindowPartMap per window through its WindowPartWriter (presentation.md 14.3), on change only,
// refilling one of its recycled maps in place: no allocation once warm, resizing included.
// File dialogs: the request is t3dd_platform::FileDialogRequest, opened by system_ui.file_dialog.create; the interface keeps,
// by request id, what to play on the answer and the session that opened it:
pub struct PendingFileAnswer { pub request: RequestId, pub reply: CommandRef, pub reply_args: ArgsTemplate, pub opener: SessionId }

// t3dd_ui — drawing contract towards t3dd_ui_draw (trait object, registered at installation)
pub const UI_INSTANCE_BYTES: usize = 64;                       // Fixed (format): the instance record, read by the shaders
pub struct InstanceRecord([u8; UI_INSTANCE_BYTES]);
pub struct UiFrameWork<'a> { pub roots: &'a [RootWork<'a>] }    // changed instance ranges, damaged tiles, live ranges, palette, compose list
pub trait UiDrawer: Send { fn prepare(&mut self, work: &UiFrameWork<'_>, out: &mut t3dd_present::FinalComposeList) -> Result<(), UiError>; }
// FinalComposeList is declared by t3dd_present (layer 2, §3.21): ordered views, tile layers, live instance ranges,
// backdrops, all in gpu.md terms; filled here, moved into the image slot, read by the final pass.
pub struct ReferenceDrawer;                                    // CPU drawer of the same records: tests, headless captures
impl UiDrawer for ReferenceDrawer { /* ... */ }

// t3dd_ui_text
pub struct TextService { /* fonts, fallbacks, shape cache, shaping tasks, glyph raster tasks, messages */ }
pub struct ShapeKey { /* digest of bytes + resolved style + locale + width bucket */ }
impl TextService {
    pub fn shape_or_queue(&mut self, key: &ShapeKey, text: &str) -> ShapeState;   // sub-step 5 only: Ready(ShapedRef) | Pending(provisional size)
    pub fn measured(&self, shaped: ShapedRef) -> Size;                            // read by the parallel measures through &TextService (§3.22)
    pub fn glyph(&mut self, key: GlyphKey) -> GlyphState;                          // InAtlas(AtlasSlot) | Curves(CurveRef), never waits
    pub fn message(&self, locale: LocaleId, key: TextKey, args: &MessageArgs, out: &mut TextBuf) -> Result<(), UiError>;
}

// t3dd_ui_access
pub struct AccessBridge { /* one AccessKit adapter per window; tree built only when a client connects */ }
```

`WindowId`, `InputRecord`, `AttachedDevice`, `InputOrigin`, `WindowPart` viennent de `presentation.md`
(demandes 1 et 27) ; `PlayerId`, `CommandRef`, `ArgsTemplate`, `TopicId`, `SessionId` de `commandes.md` ; `SettingId` de `reglages.md` ; `FieldPath`,
`ComponentKey`, `EntityRef` de `ecs.md` ; `SceneDocument`, `DocumentId` de `scene.md` ; `Nanos` de
`core.md` ; `BindIndex` de `gpu.md` ; `RectF`, `Vec2`, `Size`, `Edges` de `t3dd_math`. `ViewOutputId`
est à `renderer.md` (§3.20).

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

Règle : `docs/regles/09-tout-pilotable.md`. Domaine `ui` (`commandes.md` §3.18.2) ; chaque élément se
nomme par son **chemin stable** (`<racine>:<écran>/<id>/…`, argument de genre `ui_path`). Toutes ces
commandes marchent **sans fenêtre** (dessinateur de référence). Classes d'effet de `commandes.md` :
`observe` (lire), `control` (changer l'état de l'interface), `persist` (écrire un fichier de
l'utilisateur). Aucune commande de ce domaine ne change un document elle-même : celles qui le font
passent par la commande que l'élément déclare (§3.5), qui porte sa propre classe et sa propre marque.

**Les commandes destructrices** (`commandes.md` amendement 43, points 60, 62, 67 et 69 ; DEC-270,
DEC-274). Chaque commande `ui.*` qui retire ou remplace quelque chose qui existe (un état de
l'interface compris : une racine, un écran et ses brouillons, une valeur posée, le focus, un
raccourci, le presse-papiers, un fichier) se déclare `destructive` et dit son **retour** (`way_back`,
colonne « Destructrice ? » : `oui :` puis le retour), ou porte la marque « ne peut pas être annulée »
(`no_way_back`). Le moteur **garde de quoi revenir là où cela coûte peu** (DEC-270) : fermer un écran
ou une racine garde ses brouillons, la place de ses défilements et son focus dans une petite réserve
(`ui.drafts.keep_closes` fermetures, au plus `ui.drafts.keep_bytes` octets), et le résultat rend l'appel
qui les remet ; changer une valeur d'interface rend l'appel qui remet l'ancienne. **Aucune commande
`ui.*` ne porte la marque** aujourd'hui, et aucune ne fait perdre le travail d'une personne sans
retour. Ce que l'interface **montre** de la marque des autres commandes : §3.5, « La marque avant
d'agir ».

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `ui.status` | — | modules pris, chemins pris et bloqués (§3.19) avec leur raison, dessinateur (carte ou référence), client d'assistance branché | `observe` | non | — |
| `ui.stats` | `root?`, `window_images?` | passages de l'étape, aspects salis par sorte, éléments, primitives, plages envoyées, tuiles vivantes et retracées, éléments vivants, dessins, formes en attente, glyphes en courbes faute d'atlas, dépassements de budget, croissances comptées, temps processeur de l'étape et temps de carte ; **par racine et par joueur, les entrées non prises (`input_unclaimed`) ; pour le passage de routage, ses passages, les enregistrements routés, les entrées qui ont attendu l'étape et leur attente la plus longue et moyenne (`route.held`), les passages vides pendant qu'une étape pouvait changer la main (`route.bound_waits`), les relances par une publication (`route.relaunched`), les questions de choix (`route.questions`), les éléments au-delà de la table de la main (`route.map_overflow`), la boîte d'arrivée ou la file des demandes pleines (`route.inbox_full`, `route.requests_full`), les lectures de l'instantané qui ont épuisé `ui.hit.read_retries` (`route.read_retries_out`), les mouvements sommés après un accord qui suspend la capture (`route.capture_after_break`), les suspensions de la capture que l'étape a finalement gardée et la durée de l'arrêt de la caméra (`route.capture_suspended_then_kept`), les suspensions du repli (accord sans bit, modificateurs inconnus) (`route.capture_break_fallback`), les liaisons `keeps_capture` dont la commande a retiré la capture (`route.declared_keeps_capture_released`), les relances arrivées avant la publication qui répond à l'arrêt (`route.relaunch_before_answer`), les lots d'étape sans image (`route.stage_only_lots`), les entrées déclarées neutres qui ont changé la main (`route.declared_neutral_changed_hand`), et les relectures du curseur libre prouvées ou désarmées (`route.free_rereads`, `route.free_rereads_disarmed`)** ; le compte de l'anneau routé plein est à `t3dd_input` (`input.routed_full`, lu par `input.status`) (§3.7, §3.22 ; essai `stats_report_unclaimed_entries`, `stats_report_route_counters`) | `observe` | non | — |
| `ui.root.list`, `ui.root.get` | `root?` | racines, leur cible, leurs entrées (taille, échelle et sa règle, zone sûre, direction, langue, densité, thème), celles qui sont posées par commande et la valeur de la plateforme qu'elles cachent, l'instantané de choix (taille, cellules, cellules pleines) | `observe` | non | — |
| `ui.root.open` | `target` (`window` et sa fenêtre, `player_share` et son joueur, `offscreen` et sa taille en pixels), `inputs?` (les entrées du §3.2 à poser d'emblée) | identifiant de la racine | `control` ; ouverte à un point de service, hors de l'image ; une racine `offscreen` sert les essais, les captures et un hôte sans fenêtre (EX-15) | non (n'ajoute que ; `ui.root.close` la retire) | `ui.root.opened` |
| `ui.root.close` | `root` | `way_back` : l'appel `ui.root.open` avec la même cible, ses entrées et `restore` (l'identifiant de ce qui est gardé) | `control` ; marque la racine au point de service, l'étape suivante la ferme après la lecture de sa boîte (§3.7) ; ferme ses écrans d'une destruction ; un brouillon en cours rend `Cancelled`, **gardé** dans la réserve des brouillons avec la place des défilements et le focus ; la racine d'une fenêtre se ferme aussi avec sa fenêtre | oui : `undone_by = result` (`ui.root.open` avec `restore`, valable tant que la réserve garde cette fermeture) | `ui.root.closed` |
| `ui.root.set`, `ui.root.reset` | `root`, au moins un de `safe_area` (quatre bords en points), `scale` ou `scale_rule` (§3.2), `direction`, `locale`, `density`, `theme`, `raised_host` (`system` ou `layer`, §3.15.5 ; pour un essai), `size` (racine `offscreen` seulement) ; `reset` : `root`, `which?` | les entrées effectives ; `way_back` : l'appel qui remet les entrées d'avant | `control` : pose une entrée de racine **par-dessus** la valeur de la plateforme, pour simuler une zone sûre de téléviseur ou de téléphone, une échelle, une direction d'écriture, sans toucher à l'écran ; ne salit que ce qui dépend de l'entrée (EX-10) ; `reset` rend la valeur de la plateforme | oui : `undone_by = result` (`ui.root.set` avec les valeurs d'avant, ou `ui.root.reset` s'il n'y en avait pas) | `ui.root.changed` |
| `ui.animation.list` | `root?` ou `path?` | animations en cours : élément, propriété, valeurs de départ et d'arrivée, heure de départ, durée, courbe, origine (déclarée par l'élément, posée par son composant, jouée par commande) | `observe` | non | — |
| `ui.animation.play` | `path`, `prop` (couleur, opacité, décalage, échelle), `to`, `from?`, `duration_ms?`, `curve?` | `way_back` : l'appel qui remet la valeur et l'animation d'avant | `control` : la même animation de peinture que celle d'un composant (§3.10), évaluée dans le shader ; elle remplace celle qui courait sur la même propriété ; `ui_access.reduce_motion` la ramène à zéro | oui : `undone_by = result` | `ui.animation.ended` à sa fin |
| `ui.animation.stop` | `path`, `prop?`, `to` (`end`, `start`, `current`) | `way_back` : l'appel `ui.animation.play` qui reprend où elle en était | `control` : l'élément prend la valeur dite et quitte la couche vivante s'il n'y a plus rien à animer | oui : `undone_by = result` | `ui.animation.ended` |
| `ui.hit.get` | `root`, `point` (en points de la racine), `player?` | l'élément sous le point et sa chaîne jusqu'à la racine (chemins stables), la route que le passage de routage donnerait à un appui et à un mouvement (`ui` avec l'élément marqué, `app`, ou « attend »), la zone de fenêtre que le système recevrait (§3.15.6), la cellule lue (pleine ou non), la prise du pointeur et du clavier du joueur | `observe` : lu sur l'instantané publié, celui que lit le passage de routage (§3.7) | non | — |
| `ui.screen.list` | `root?` | écrans ouverts et leur document | `observe` | non | — |
| `ui.screen.open` | `root`, `screen` (document), `under?`, `restore?` (ce qu'une fermeture a gardé) | chemin de la racine de l'écran | `control` : un lot de création ; avec `restore`, les brouillons, les défilements et le focus gardés sont remis | non (n'ajoute que) | `ui.screen.opened` |
| `ui.screen.close` | `path` | `way_back` : l'appel `ui.screen.open` avec le même document et `restore` | `control` : une destruction de l'arbre ; un brouillon en cours rend `Cancelled`, **gardé** dans la réserve des brouillons (DEC-270 : garder coûte peu, un texte de champ) | oui : `undone_by = result` (`ui.screen.open` avec `restore`, valable tant que la réserve garde cette fermeture) | `ui.screen.closed` |
| `ui.tree.get` | `path` ou `root`, `depth?`, `fields?` (règles, rectangle, état, disponibilité, sens, alimentations, intentions) | l'arbre, en JSON | `observe` | non | — |
| `ui.element.get` | `path` | propriétés, rectangle placé, état du composant, disponibilité, sens, plage de peinture | `observe` | non | — |
| `ui.element.set` | `path`, `value`, `player?`, `live?` | réponse de la commande déclarée | **comme l'utilisateur, mais sous la session de l'appelant** : la valeur passe par l'intention de l'élément, donc par sa commande et l'annulation, jouée avec l'auteur et les portées de l'appelant (§3.7) ; refusé sur un élément `person_only` (`ui.needs_a_person`) ; **`live`** : l'aperçu en direct d'un élément dont le rôle le déclare (le sélecteur de couleur, §3.15.5) : la valeur écrite sans pas d'annulation, relevée et rejouée comme toute commande (PIL-1, PIL-8) ; refusé sur un autre rôle (`ui.not_live`) | selon la commande déclarée | ceux de la commande ; `ui.value.committed` |
| `ui.element.prop.set` | `path`, `prop` (visible, disponibilité et raison, jeton de style, clé de texte, règle de place, `input_owner`, `moves`), `value` | `way_back` : l'appel qui remet la valeur d'avant | `control` : propriété d'interface, hors document | oui : `undone_by = result` | — |
| `ui.element.activate` | `path`, `player?` | réponse de la commande déclarée | comme un appui, **sous la session de l'appelant** (§3.7) ; refusé sur un élément `person_only` (`ui.needs_a_person`) | selon la commande déclarée (sa marque et son retour) | `ui.element.activated` |
| `ui.element.focus` | `path`, `player` | `way_back` : l'appel qui rend le focus d'avant | `control` | oui : `undone_by = result` | `ui.focus.changed` |
| `ui.element.scroll` | `path` (le conteneur), `to` (clé de rangée, décalage, ou l'élément à amener en vue) | `way_back` : l'appel qui remet le défilement d'avant (la rangée d'ancre et son décalage) | `control` | oui : `undone_by = result` | — |
| `ui.focus.get`, `ui.focus.next`, `ui.focus.prev`, `ui.focus.move` | `player`, `direction?` | l'élément focalisé ; pour les trois derniers, `way_back` : `ui.element.focus` sur l'élément d'avant | `observe` ; `control` pour les trois derniers (navigation, §3.7) | `get` : non ; les trois autres : oui, `undone_by = result` | `ui.focus.changed` |
| `ui.input.simulate` | `root` ou `path`, une suite d'événements (pointeur, touche, texte, préédition, molette, toucher, geste) datés ou non, `player?`, `settle?` | ce que le passage a routé, élément par élément, et les commandes jouées avec leur `way_back` | `control` : **par le même passage** que l'entrée réelle (PIL-13), avec l'origine `Session` de l'appelant : les commandes que les événements font jouer le sont sous ses portées, et un élément `person_only` les ignore (§3.7 : un clic simulé n'approuve jamais) | selon les commandes que les événements font jouer (chacune sa marque et son retour, rendus dans le résultat) ; le focus et le survol déplacés se rendent par `ui.element.focus` | ceux des composants touchés |
| `ui.drag.simulate` | `from` (chemin), `to` (chemin), `zone?` (avant, dans, après), `operation?` | la réponse de la commande du dépôt | `control` : une session complète, par les mêmes enregistrements que le pont du système écrirait, origine `Session` de l'appelant | selon la commande du dépôt | `ui.drop` |
| `ui.raised.list` | `root?` | ce qui est ouvert par-dessus le contenu : propriétaire, sorte de contenu, hôte (`system` ou `layer`), fenêtre de la réserve ou couche, ancre, rectangle obtenu, règles de fermeture ; l'état de la réserve (fenêtres prêtes, cachées depuis combien de temps) | `observe` | non | — |
| `ui.raised.open` | `path` (l'élément qui ouvre), `slot?` (laquelle de ses `RaisedSpec`), `anchor?` | l'identifiant de ce qui s'est ouvert | `control` : comme le geste qui l'ouvre, sous la session de l'appelant ; dans l'éditeur, **appelle `system_ui.popup.create`** (une fenêtre de la réserve de `presentation.md`) ou, pour un modèle, la commande `system_ui.*` qui le montre ; dans un jeu, la couche | non (n'ajoute que ; `ui.raised.close` le ferme) | `ui.raised.opened` |
| `ui.raised.close` | `root`, `which?` (une surface, la plus haute, toutes) | `way_back` : l'appel `ui.raised.open` sur le même élément, ou `ui.screen.open` avec `restore` pour un dialogue qui tenait un brouillon | `control` : dans l'éditeur, **appelle `system_ui.popup.destroy`** (la fenêtre revient à la réserve ; la racine reste, §3.15.5) ; un menu, une liste, une bulle fermés n'ont rien à garder (l'élément qui les ouvre les rouvre) ; un dialogue garde ses brouillons comme un écran ; une alerte ne se ferme pas par cette commande (`system_ui.alert.destroy`, qui répond le choix qui ne perd rien) | oui : `undone_by = result` | `ui.raised.closed` |
| `ui.menu.get` | `model` (un modèle de menu) | les rangées résolues : libellé, raccourci, coche, grisure et raison | `observe` | non | — |
| `ui.menu.open` | `path` (l'élément du clic droit), `point?` | l'identifiant du menu ouvert | `control` : ouvre le menu du clic droit de l'élément ; dans l'éditeur, **appelle `system_ui.context_menu.create`** (le menu du système), et, si la couche rend `absent` (Linux), ouvre notre menu dans une fenêtre de la réserve ; la couche dans un jeu ; sur un hôte sans fenêtre, il se lit par `ui.menu.get` et se joue par `ui.menu.choose` | non (n'ajoute que) | `ui.raised.opened` |
| `ui.menu.choose` | `model`, `row` (identifiant stable) | la réponse de la commande de la rangée | comme un choix dans le menu du système ou dessiné : la même commande, **sous la session de l'appelant** ; refusé si la rangée est grisée, avec sa raison | selon la commande de la rangée (sa marque, montrée sur la rangée, §3.5) | ceux de la commande |
| `ui.notice.post` | `level`, `title_key`, `body_key?`, `args?`, `action?` (commande et libellé), `replaces?` | l'identifiant de l'avis, et où il est allé (système, ligne d'état seule, couche) | `control` : l'avis garde **la session de l'appelant**, et son action jouera sous elle quand une personne le touchera (§3.7, règle 2) ; dans l'éditeur, la ligne d'état, et **`system_ui.notification.create`** pour la part du système ; dans un jeu, la pile de la couche | non (n'ajoute que ; il se retire par `ui.notice.withdraw`) | `ui.notice.posted` |
| `ui.notice.list`, `ui.notice.withdraw` | `root?` ; `notice` | les avis vivants, leur session, et le dernier de la ligne d'état ; pour `withdraw`, `way_back` : l'appel `ui.notice.post` qui le repose | `observe` ; `control` : retire l'avis de la ligne d'état et du système (**`system_ui.notification.destroy`**) ou de la couche | `list` : non ; `withdraw` : oui, `undone_by = result` | `ui.notice.withdrawn` ; `ui.notice.activated` quand une personne touche la notification |
| `ui.shortcut.list` | `scope?` | liaisons effectives et leur origine | `observe` | non | — |
| `ui.shortcut.set`, `ui.shortcut.reset` | `scope`, `chord`, `command?`, `marks?` (`hand_neutral`, `keeps_capture`) | conflits refusés en les nommant (`ui.shortcut_conflict`) ; `keeps_capture` refusée sur une commande de la liste des commandes qui touchent la capture, ou les deux marques ensemble (`ui.shortcut_capture_mark_refused`, §3.7 (i)) ; `hand_neutral` refusée sur une commande hors de la liste des commandes neutres (`ui.shortcut_neutral_mark_refused`, §3.7, « Les raccourcis ») ; `way_back` : le raccourci d'avant, rendu par le résultat | `persist` (portée `user`, par le registre des réglages) ; essai à blanc | oui : `undone_by = "ui.shortcut.set"` (le raccourci d'avant, rendu par le résultat) | `setting.changed` |
| `ui.clipboard.get`, `ui.clipboard.set` | `text?` | le texte ; pour `set`, `way_back` : l'appel qui remet le texte d'avant | `observe` (droit à part : refusé par défaut à un agent MCP, PIL-9, le presse-papiers contient des données de la personne) ; `control` (même droit à part pour un agent) : le service lit d'abord le texte que tient le presse-papiers (jusqu'à `ui.clipboard.max_bytes`) et le garde pour le retour ; s'il tient autre chose que du texte (une image, des fichiers), un agent est refusé avec la raison (`ui.clipboard_not_text`) et la copie d'une personne dans un champ (l'intention `Copy`) le remplace comme le fait toute application | `get` : non ; `set` : oui, `undone_by = result` | — |
| `ui.control.list` | — | genres inscrits, leur rôle et leur forme (feuille, composé) : la liste « une seule écriture » | `observe` | non | — |
| `ui.capture` | `root` ou `path`, `scale?`, `background?`, `to?` (un fichier) | une image PNG, l'interface seule : ses octets, ou le chemin du fichier écrit | sans `to` : `observe` (les octets dans la réponse) ; avec `to` : `persist` (un fichier écrit par `PersistCtx::replace_files`, `commandes.md` §3.4) ; par la carte, ou le dessinateur de référence sans carte | sans `to` : non ; avec `to` sur un fichier qui existe : oui, `undone_by = "backup.restore"` (la copie que garde `replace_files`) | — |
| `ui.image.register`, `ui.image.release` | `register` : `rgba8` (octets), `size` ; `release` : `image` | l'identifiant de l'image (`UiImageId`) | `control` : `register` copie les pixels dans une texture, hors de l'image, et la tient pour l'appelant ; `release` lâche cette tenue (l'image part quand plus aucun élément ne la nomme, après le compteur de la carte, §3.10) | `register` : non (n'ajoute que) ; `release` : oui, `undone_by = result` (l'appel `register` avec les pixels gardés, jusqu'à `ui.image.keep_bytes`, ou qui reprend la texture gardée) | — |
| `ui.layer.get` | `root` | couches, tuiles (vivantes, pleines, vides), éléments vivants, dernières régions abîmées | `observe` | non | — |
| `ui.text.get` | — | polices chargées et replis par écriture, cache de formes (taille, éléments tenus), atlas (pages, pression), magasin de courbes | `observe` | non | — |
| `ui.cache.trim` | `which` (formes, atlas, tuiles, courbes) | ce qui a été rendu | `control` (pour les bancs et les essais) : ne rend **que ce que rien ne tient** (formes qu'aucun élément vivant ne tient, pages d'atlas non servies depuis `ui.atlas.keep_ms`, tuiles hors de vue, courbes non tenues) ; rien d'affiché n'est retiré, le prochain usage refait | non : rien de ce qui existe pour un élément n'est retiré ni remplacé (son essai à blanc rend `bytes_removed` nul sur ce qui est tenu, `unmarked_commands_replace_nothing`) | — |
| `ui.locale.check` | `locale`, `root?` | clés absentes, textes coupés, textes restés en dur, sous la pseudo-langue si demandé | `observe` | non | — |
| `ui.check.access` | `root`, `profile?` (famille d'appareil) | textes sous le minimum, contrastes insuffisants, focalisables sans nom, ordre de focus rompu | `observe` | non | — |
| `ui.a11y.tree.get` | `root` | l'arbre accessible tel qu'un client le recevrait (construit pour la réponse, rendu après) | `observe` | non | — |
| `ui.feed.list` | `path` | alimentations de l'élément, leur source, leur dernière valeur | `observe` | non | — |
| `ui.calibration.open` | `root`, `player?` | — | `control` : ouvre l'écran de calibration du blanc de papier, qui écrit `present.hdr.paper_white_nits` par `setting.user.set` | non (n'ouvre qu'un écran ; le réglage écrit porte la marque de `setting.user.set`) | `ui.screen.opened` |
| `ui.remap.open` | `root`, `player` | — | `control` : ouvre le menu de remappage, bâti sur `input.command.list`, `input.row.*`, `input.shape.set`, `input.element.wait` (`presentation.md`) | non (n'ouvre qu'un écran ; chaque ligne changée porte la marque de `input.row.*`) | `ui.screen.opened` |

Sujets d'événements (PIL-12), émis seulement quand la chose arrive : `ui.root.opened`,
`ui.root.closed`, `ui.root.changed`, `ui.element.activated`,
`ui.value.committed`, `ui.focus.changed`, `ui.screen.opened`, `ui.screen.closed`, `ui.raised.opened`,
`ui.raised.closed`, `ui.notice.posted`, `ui.notice.withdrawn`, `ui.notice.activated`,
`ui.needs_a_person` (une entrée simulée ou une commande a visé un élément réservé à une personne),
`ui.animation.ended`, `ui.drop`, `ui.paste_dropped` (collage arrivé après la
perte du focus), `ui.file_answer_played` (l'action gardée pour une boîte de fichiers a été jouée, avec
sa session),
`ui.over_budget` (étape reportée, regroupé par `ui.report_interval_ms`), `ui.text_late`,
`ui.atlas_pressure`, `ui.edit_grow`, `ui.cache_grow`, `ui.input_unclaimed` (une entrée que personne ne
prend, §3.7 ; regroupé comme `ui.over_budget`),
`ui.hit_cell_full` (une cellule de la grille de choix pleine, §3.22), `ui.a11y.client` (branché,
débranché), `ui.control_role_taken` (au démarrage), `ui.shortcut_conflict` (au chargement).

**Rien n'est accessible uniquement par l'interface graphique** : chaque bouton, menu et raccourci de
l'éditeur est une `CommandRef` (`editor_buttons_are_commands`, `parity_ui_bindings`) ; chaque intention
d'élément résout une commande (`ui_intents_resolve_commands`) ; chaque action d'assistance a sa
commande (`ui_assistive_actions_are_commands`) ; ouvrir une racine, poser ses entrées, jouer une
animation, lire l'élément sous un point, ouvrir et fermer ce qui s'ouvre par-dessus le contenu, ouvrir
un menu du clic droit, poser et retirer un avis ont chacun leur commande `ui.*` (essai
`ui_actions_have_commands`, qui parcourt l'API publique du §4 et demande une commande pour chaque
fonction qui change l'état) ; ouvrir une boîte de fichiers, lire, attendre et annuler une alerte sont
les commandes `system_ui.*` de `presentation.md` (accord, 14.16 (2) : `ui.file_dialog.open`,
`ui.alert.list` et `ui.alert.answer` sont retirées, une action n'a qu'une commande). Ce qui ne peut pas
être exposé : **une seule chose, et c'est voulu** : approuver une perte de travail (DEC-270, DEC-274 ;
§3.7) ; aucune commande ne répond une alerte : elle se lit (`system_ui.alert.list`), s'attend
(`.wait`) et s'annule (`.destroy`, qui répond le choix qui ne perd rien), jamais ne s'approuve. La
lecture du presse-papiers est exposée sous un droit à part.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Le type `couleur` est une couleur sRVBA écrite en
hexadécimal (demandé à `reglages.md` s'il manque, §13.5). « Charte » : la valeur de
`trillion3d-interface.md`, provenance Trillion3D (T3D-9), point de départ à juger par le mainteneur.
« À mesurer » : le banc nommé tranchera ; la valeur est l'hypothèse prise.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `ui.theme.active` | choix `dark`, `light`, `system`, `contrast_dark`, `contrast_light` | `dark` ; charte (thème de référence) ; `system` suit le fait d'apparence du système, demandé à `presentation.md` (§13.5) | — | — | utilisateur | immédiat (palette, tuiles) | — |
| `ui.theme.<thème>.color.<jeton>` (jetons : `chassis`, `panel`, `surface`, `elevated`, `border`, `viewport`, `viewport_line`, `monitor`, `mesh`, `scrim`, `scrim_deep`, `text`, `muted`, `accent_ink`, `accent`, `accent_content`, `accent_hover`, `accent_soft`, `accent_veil`, `danger`, `warning`, `success`, `info`, `create`, `create_hover`, `create_content`, `domain.<sorte>` pour les quinze sortes, `axis.x`, `axis.y`, `axis.z`, `selection_outline`, `drop_accept`, `drop_refuse`) | couleur | charte §2.1 à §2.5, une valeur par thème ; thèmes à fort contraste : à `editeur.md` ; les noms des jetons de couleur sont des mots courants du métier qui disent ce qu'ils colorent (le châssis, le panneau, la surface, ce qui est élevé), gardés pour leur sens ; un jeton de repli `image_missing` (§3.10) s'ajoute ; `scrim` et `scrim_deep` (les voiles) ne servent qu'à l'hôte `layer` d'un jeu, jamais dans l'éditeur (DEC-275, ligne 3 ; essai `no_scrim_in_editor`) | toute couleur ; les paires déclarées doivent tenir leur contraste (refus nommé sinon) | sRVBA | projet | immédiat (palette) | — |
| `ui.accent.custom` | couleur ou vide | vide : l'accent du thème | contraste du blanc dessus ≥ 4,5:1 après dérivation, sinon refus | sRVBA | utilisateur | immédiat | — |
| `ui.density.active` | choix `comfortable`, `compact` | `comfortable` ; charte §2.7 | — | — | utilisateur | étalé (mise en page des racines) | — |
| `ui.metric.<densité>.<gabarit>` (`control`, `tick`, `control_inline`, `gutter`, `indent`, `header`, `tab`, `title_bar`, `rail`, `rail_button`, `rail_inset`, `row_stacked`, `row_filled`, `row_media`, `row_pad`, `slider_rail`, `slider_thumb`, `track_header`, `label_share_permille`, `label_max`) | entier | charte §2.7 (confort 28, 16, 20, 6, 12, 40, 40, 40, 48, 36, 14, 36, 44, 48, 4, 4, 14, 140, 300 ‰, 200 ; compact 24, 14, 18, 4, 8, 28, 32, 40, 42, 32, 14, 32, 38, 42, 4, 3, 12, 120, 300 ‰, 180) ; `title_bar` est la hauteur de **notre en-tête**, commune à toutes les fenêtres de l'éditeur (DEC-275, §3.15.6) | 0 à 1 024 | points (‰ pour la part) | projet | étalé | — |
| `ui.radius.small`, `ui.radius.middle`, `ui.radius.large` | entier | 4, 6, 10 ; charte §2.8 | 0 à 64 | points | projet | immédiat (dessin) | — |
| `ui.border.width` | entier | 1 ; charte §2.8 | 0 à 8 | points | projet | immédiat | — |
| `ui.shadow.furniture`, `ui.shadow.floating` | (décalage, flou, opacité) | (1, 2, 25 %), (8, 24, 55 %) ; charte §2.8 | décalage 0 à 64, flou 0 à 128, opacité 0 à 100 % | points, % | projet | immédiat | — |
| `ui.space.<pas>` (`hair`, `tight`, `snug`, `normal`, `roomy`, `wide`) et `ui.space.bar_margin` | entier | 2, 4, 6, 8, 10, 12 ; 8 ; charte §2.7 (l'échelle des écarts et des marges, la marge d'une barre) | 0 à 256 | points | projet | étalé (mise en page) | — |
| `ui.icon.size.<taille>` (`tiny`, `small`, `normal`, `large`, `huge`) | entier | 12, 14, 16, 22, 32 ; charte §2.9 | 6 à 256 | points | projet | étalé | — |
| `ui.overlay_bar.blur`, `ui.overlay_bar.opacity_permille`, `ui.overlay_bar.opacity_hover_permille` | entier | 8 ; 800 ; 900 ; charte §2.8 (les barres posées sur la vue) | 0 à 128 ; 0 à 1 000 ; 0 à 1 000 | points ; ‰ | projet | immédiat (composition) | — |
| `ui.motion.curve` | quatre flottants (courbe de Bézier cubique, points de contrôle) | 0,25 ; 0,1 ; 0,25 ; 1 ; la courbe d'adoucissement par défaut des pages web, que la charte §2.8 nomme `ease` (valeur de la norme CSS des transitions) | chaque coordonnée 0 à 1 en abscisse, −2 à 3 en ordonnée | — | projet | immédiat | — |
| `ui.type.<style>.size`, `.weight`, `.family`, `.case`, `.tracking_permille`, `.tabular` (styles `micro`, `mini`, `tiny`, `note`, `body`, `field`, `text`, `heading`, `section`, `group`, `block`, `value`, `readout` ; nos noms, la correspondance avec les noms de la charte (`xs`, `sm`, `base`, `lg`) se fait à l'export, DEC-060) | entier, entier, choix, choix, entier, booléen | charte §2.6 (9, 10, 11, 12, 13, 14, 16, 18 ; graisses 400, 500, 600 ; capitales des titres de section ; chiffres tabulaires des lectures) | taille 6 à 96 ; graisse 100 à 900 ; interlettrage −200 à 500 ‰ | points, ‰ d'em | projet | étalé (texte) | — |
| `ui.text.line_height_permille` | entier | 1 250 ; indice de l'interface de jeu de Trillion3D (origine non établie) ; à mesurer | 800 à 3 000 | ‰ de la taille | projet | étalé | — |
| `ui.motion.duration_ms` | entier | 120 ; charte §2.8 | 0 à 2 000 | ms | projet | immédiat | — |
| `ui.blend_space` | choix `srgb`, `linear` | `srgb` : le rendu à l'œil de l'éditeur web, que le mainteneur compare (DEC-081) ; question 7 | — | — | projet | immédiat (tuiles retracées) | — |
| `ui.tooltip.delay_ms`, `ui.tooltip.grace_ms` | entier | 1 000, 100 ; charte §4.14 | 0 à 10 000 ; 0 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.tooltip.offset`, `ui.tooltip.max_chars` | entier | 8 points, 42 caractères ; charte §4.14 | 0 à 64 ; 10 à 200 | points, caractères | projet | immédiat | — |
| `ui.pointer.drag_threshold_px` | entier | règle : le seuil de glisser du système quand il se lit, sinon 4 (charte, l'aperçu) | 0 à 64 | pixels physiques | utilisateur | immédiat | — |
| `ui.pointer.double_ms` | entier | règle : l'intervalle de double clic du système, sinon 500 | 100 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.pointer.long_press_ms` | entier | règle : celui du système (toucher), sinon 500 | 100 à 3 000 | ms | utilisateur | immédiat | — |
| `ui.caret.blink_ms` | entier | règle : la cadence du système, sinon 530 ; 0 = fixe ; fixe si `ui_access.reduce_motion` | 0 à 5 000 | ms | utilisateur | immédiat | — |
| `ui.caret.blink_stop_ms` | entier | 10 000 ; raison : un champ focalisé laissé seul ne doit pas produire d'images sans fin (D16) | 0 à 600 000 (0 : jamais d'arrêt) | ms | projet | immédiat | — |
| `ui.scroll.wheel_lines` | entier | règle : le nombre de lignes du système par cran, sinon 3 | 1 à 100 | lignes | utilisateur | immédiat | — |
| `ui.scroll.inertia_half_life_ms`, `ui.scroll.inertia_min_speed` | entier | 200 ms, 20 points/s ; à mesurer (sensation, comparée aux systèmes) | 10 à 5 000 ; 1 à 1 000 | ms, points/s | utilisateur | immédiat | — |
| `ui.nav.cross_axis_weight_permille` | entier | 3 000 ; à mesurer (essais de navigation sur les écrans d'exemple) | 0 à 100 000 | ‰ | projet | immédiat | — |
| `ui.nav.repeat_delay_ms`, `ui.nav.repeat_ms` | entier | règle : la répétition du clavier du système, sinon 400 et 100 | 50 à 2 000 ; 10 à 1 000 | ms | utilisateur | immédiat | — |
| `ui.nav.wrap` | booléen | `true` ; XAG 112 (retour au début d'une liste) | — | — | projet | immédiat | — |
| `ui.hit.cell_px` | entier | 64 ; à mesurer (`prep-ui-mise-en-page` : coût du passage de routage contre mémoire) | 8 à 1 024 | pixels physiques | moteur | rechargement (racine) | — |
| `ui.rows.overscan` | entier | 4 ; raison : une rangée de marge par moitié de cran de molette ; à mesurer | 0 à 256 | rangées | projet | immédiat | — |
| `ui.rows.estimate` | entier | règle : la hauteur de contrôle de la densité | 1 à 1 024 | points | projet | immédiat | — |
| `ui.surface.zoom_min`, `ui.surface.zoom_max` | flottant | 0,05 ; 8 ; raison : un graphe de 10⁴ nœuds tient à l'écran, une lettre de 12 points se lit à 96 points | 0,001 à 1 ; 1 à 1 000 | facteur | projet | immédiat | — |
| `ui.surface.cell` | entier | 256 ; à mesurer (`prep-editeur-graphe`) | 16 à 65 536 | points du contenu | projet | rechargement (surface) | — |
| `ui.surface.text_min_px` | flottant | 6 ; raison : sous six pixels une lettre ne se lit plus | 0 à 64 | pixels physiques | projet | immédiat | — |
| `ui.surface.wheel_per_doubling` | entier | 400 ; à mesurer (la notion de la charte règle 10, sa valeur `[à vérifier]` dans Trillion3D) | 10 à 10 000 | pixels de molette | utilisateur | immédiat | — |
| `ui.drag.open_delay_ms` | entier | 600 ; charte §5.5 | 0 à 10 000 | ms | utilisateur | immédiat | — |
| `ui.drag.edge`, `ui.drag.edge_speed` | entier | 24 points, 600 points/s ; à mesurer | 0 à 256 ; 10 à 10 000 | points, points/s | projet | immédiat | — |
| `ui.drag.ghost_opacity_permille` | entier | 400 ; charte §5.5 | 0 à 1 000 | ‰ | projet | immédiat | — |
| `ui.menu.submenu_delay_ms` | entier | règle : celui du système quand il se lit, sinon 200 | 0 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.notice.duration_ms`, `ui.notice.max` | entier | 6 000 (l'aperçu), 5 ; à juger par le mainteneur ; pour la pile d'avis d'un jeu (hôte `layer`) ; dans l'éditeur, la durée est celle du système | 500 à 600 000 ; 1 à 32 | ms, avis | utilisateur ; projet | immédiat | — |
| `ui.notice.system_levels` | ensemble de niveaux (`info`, `success`, `warning`, `error`) | tous ; raison : DEC-275 (« notification = notif system ») ; la personne en retire si le système en reçoit trop | — | — | utilisateur | immédiat | — |
| `ui.raised.max_depth` | entier | 8 ; raison : un menu, un sous-menu, un volet, une bulle, un dialogue et sa liste, avec marge | 2 à 64 | surfaces ouvertes par racine | moteur | immédiat | — |
| `ui.raised.max_work_share_permille` | entier | 1 000 ; raison : « la zone de travail entière, ce que font les menus du système, le contenu défilant au-delà » (accord avec `presentation.md` 14.5 ; le seul réglage de la hauteur d'une surface ouverte, porté par l'interface, qui mesure le contenu) | 100 à 1 000 | ‰ de la zone de travail de l'écran de l'ancre | utilisateur | immédiat | — |
| `ui.raised.instances_initial` | entier | 2 048 ; raison : une liste de quelques dizaines de rangées, avec texte, icône et coche, tient en moins de mille primitives ; le double évite toute croissance pour un sélecteur de couleur ou une palette | 64 à 1 048 576 | primitives par racine de la réserve | moteur | à la première prise d'une fenêtre | — |
| `ui.menu.resolved_bytes` | entier | 64 Kio ; raison : deux cents rangées résolues (libellé dans la langue, raccourci écrit, drapeaux), soit un menu du clic droit très long, avec marge ; un menu plus long est refusé et dit | 4 Kio à 16 Mio | octets | moteur | à l'installation | — |
| `ui.alert.arm_delay_ms` | entier | 1 000 ; raison : plus long qu'une rafale de frappe ou qu'une touche tenue qui arrive au moment où la confirmation s'ouvre (une personne qui tape ne voit pas la boîte avant ce temps), assez court pour ne pas gêner un choix voulu après lecture ; à juger par le mainteneur (défaut retenu, dit dans le résumé) | 0 à 10 000 (0 : armement immédiat, refusé pour une confirmation qui fait perdre le travail d'une personne, dont le délai ne descend pas sous 300) | ms | utilisateur | immédiat | — |
| `ui.raised.game_host` | choix `layer`, `system` | `layer` ; raison : un jeu dessine ses menus dans son image, comme les jeux en général ; défaut retenu (question 18) ; `system` exige le module `system_ui` dans le projet, sinon refus à la configuration | — | — | projet | à l'ouverture d'une racine | — |
| `ui.tooltip.host` | choix `own_window`, `system` | règle : `system` sous macOS et Windows, `own_window` sous Linux et là où le système n'en a pas ; `reasoning` : la réponse du mainteneur à la question 14 (DEC-276 (2)) ; le seul réglage des bulles (accord, `presentation.md` 14.16) | — | — | utilisateur | immédiat | — |
| `ui.scrollbar.visibility` | choix `system`, `always`, `while_scrolling` | `system` (suivre la préférence du système, le fait `platform.appearance.scrollbars` publié par `presentation.md` 14.6) ; `reasoning` : la réponse du mainteneur à la question 15 (DEC-276 (3)) | — | — | utilisateur | immédiat | — |
| `ui.rows.block` | entier | 64 ; raison : un bloc de hauteurs tient dans quelques lignes de cache et se coupe rarement ; à mesurer (`prep-ui-mise-en-page`) | 8 à 4 096 | rangées par bloc | moteur | à la création d'une liste | — |
| `ui.drag.image_max_px` | entier | 256 ; raison : l'image remise au glisser-déposer du système reste lisible et se trace vite | 32 à 1 024 | pixels physiques (côté le plus long) | projet | immédiat | — |
| `ui.layer.mode` | choix `auto`, `tiles`, `live` | `auto` ; à mesurer (`prep-ui-couche`) | — | — | plateforme | rechargement (racines) | `live` au plus bas niveau si la mémoire est petite (règle) |
| `ui.live.promote_images`, `ui.live.demote_images` | entier | 3, 30 ; à mesurer (`prep-ui-couche`) | 1 à 1 000 | images | moteur | immédiat | — |
| `ui.tiles.px` | entier | 256 ; à mesurer (`prep-ui-couche`) | 32 à 2 048 | pixels physiques | plateforme | rechargement (racines) | — |
| `ui.tiles.format` | choix `rgba8_srgb`, `rgba16f` | `rgba8_srgb` ; raison : l'interface est une image sRVB (étude §2.10) | — | — | projet | rechargement | — |
| `ui.tiles.budget_bytes` | entier | règle : trois fois la somme des pixels des fenêtres ouvertes × 4 octets | 1 Mio à 4 Gio | octets | plateforme | immédiat (éviction) | plus bas aux niveaux bas (règle) |
| `ui.tiles.keep_margin` | entier | 1 ; raison : une tuile de marge rend un petit défilement gratuit | 0 à 64 | tuiles | moteur | immédiat | — |
| `ui.atlas.page_px` | entier | règle : la plus grande taille de texture de la carte, au plus 4 096 | 256 à 16 384 | pixels | plateforme | rechargement (atlas) | — |
| `ui.atlas.pages_max` | entier | règle : 8 sur une carte d'au moins 2 Gio, 2 sinon | 1 à 256 | pages | plateforme | immédiat | — |
| `ui.atlas.keep_ms` | entier | 2 000 ; raison : un glyphe vu il y a moins de deux secondes reviendra sans doute | 0 à 600 000 | ms | moteur | immédiat | — |
| `ui.text.atlas_max_px` | entier | 48 ; à mesurer (`prep-ui-texte`, DEC-191) | 0 à 512 (0 : courbes seules) | pixels physiques | projet | immédiat | — |
| `ui.text.subpixel_steps` | entier | 4 ; l'aperçu (quart de pixel) ; à mesurer | 1 à 16 | positions par pixel | projet | rechargement (atlas) | — |
| `ui.text.hinting` | choix `light`, `none`, `full` | `light` ; l'aperçu, DEC-191 | — | — | projet | rechargement (atlas) | — |
| `ui.text.lcd` | booléen | `false` ; étude §2.4 (pas un défaut caché ; repli en gris sur OLED) | — | — | utilisateur | rechargement (atlas) | — |
| `ui.text.cache_bytes` | entier | règle : 8 Mio, 32 Mio si la machine a plus de 16 Gio | 256 Kio à 1 Gio | octets | plateforme | immédiat | — |
| `ui.text.sync_budget_us` | entier | 200 ; à mesurer (`prep-ui-ecritures`) | 0 à 10 000 | µs par étape | moteur | immédiat | — |
| `ui.curves.max_bands`, `ui.curves.cubic_tolerance_units` | entier ; flottant | 16 ; 0,5 unité de la police ; à mesurer (`prep-ui-texte`) | 1 à 64 ; 0,01 à 16 | bandes ; unités de dessin | moteur | rechargement (courbes) | — |
| `ui.curves.budget_bytes` | entier | règle : 16 Mio, 4 Mio sur une carte de moins de 2 Gio | 1 Mio à 1 Gio | octets | plateforme | immédiat | — |
| `ui.edit.multiline_paste` | choix `join_space`, `refuse` | `join_space` ; `reasoning` : un collage de plusieurs lignes dans un champ d'une ligne garde des mots séparés, et le champ le dit (GUI-F23, spec `interface-en-jeu.md` §17.2) | — | — | utilisateur | immédiat | — |
| `ui.edit.reserve_bytes`, `ui.edit.multiline_reserve_bytes`, `ui.edit.undo_depth` | entier | 256, 4 096, 100 ; raison : un nom tient en 256 octets, un message court en 4 Kio | 16 à 16 Mio ; 1 à 10 000 | octets ; pas | projet | à la création d'un champ | — |
| `ui.drafts.keep_closes`, `ui.drafts.keep_bytes` | entier | 16 fermetures, 1 Mio ; raison : garder les brouillons, défilements et focus des dernières fermetures d'écran ou de racine coûte peu (des textes de champ) et rend chaque fermeture réversible (DEC-270) | 0 à 1 024 ; 0 à 256 Mio | fermetures ; octets | utilisateur | immédiat | — |
| `ui.image.keep_bytes` | entier | 16 Mio ; raison : une image lâchée par commande garde ses pixels pour son retour ; une image plus grosse se lâche quand même, et le retour garde alors la texture elle-même jusqu'à `ui.drafts.keep_closes` lâchers (aucune copie) | 0 à 1 Gio | octets | moteur | immédiat | — |
| `ui.clipboard.max_bytes` | entier | 1 Mio ; raison : un collage plus grand est refusé et dit, jamais coupé en silence | 1 Kio à 256 Mio | octets | projet | immédiat | — |
| `ui.locale` | identifiant de langue | règle : la langue du système, sinon `fr` (référence de la charte) | les langues livrées | — | utilisateur | étalé | — |
| `ui.locale.pseudo`, `ui.locale.pseudo_growth_permille` | booléen ; entier | `false` ; 400 (étude §2.9 : 30 à 50 %) | — ; 0 à 2 000 | — ; ‰ | session | étalé | — |
| `ui.instances.initial` | entier | 16 384 ; raison : un écran d'éditeur courant sans croissance | 256 à 16 777 216 | primitives par racine | moteur | à l'ouverture d'une racine | — |
| `ui.report_interval_ms` | entier | 1 000 ; même règle que `present.report_interval_ms` | 100 à 60 000 | ms | moteur | immédiat | — |
| `ui.scale.rule` | choix `density`, `shorter_side`, `width`, `height`, `fit`, `fill`, `steps` | racine de jeu : `shorter_side` ; racine d'éditeur et d'outil : `density` (§3.2) ; raison : un jeu garde ses proportions d'un écran à l'autre, un outil suit la densité comme une application du système | — | — | projet (par racine, `ui.root.set`) | étalé (mise en page des racines) | — |
| `ui.scale.reference_w`, `ui.scale.reference_h` | entier | 1 920, 1 080 ; la résolution à laquelle XAG 101 donne ses tailles minimales (étude §2.8) | 160 à 16 384 | points | projet | étalé | — |
| `ui.scale.min`, `ui.scale.max` | flottant | 0,5 ; 4 ; raison : en dessous, un texte de 12 points tombe sous 6 pixels ; au-dessus, un HUD de 1080p sur un écran de 8K | 0,1 à 1 ; 1 à 16 | facteur | projet | étalé | — |
| `ui.scale.steps` | liste de paires (taille de racine en points, facteur) | vide ; pour la règle `steps` seulement | au plus 16 paires ; tailles croissantes | points, facteur | projet | étalé | — |
| `ui.scale.snap_steps` | entier | 8 ; raison : un huitième de pixel par point garde les traits d'un pixel nets à toute échelle courante (1, 1,25, 1,5, 2) ; à juger à l'écran (C-11) | 0 à 64 (0 : aucun arrondi) | pas par unité | projet | étalé | — |
| `ui.hit.cell_entries` | entier | 16 ; raison : la profondeur d'un contrôle d'éditeur sous un point (racine, panneau, section, ligne, champ) avec marge ; à mesurer (`prep-ui-mise-en-page`) | 4 à 64 | entrées par cellule | moteur | rechargement (racine) | — |
| `ui.hit.read_retries` | entier | 4 ; même règle que `input.read_retries` (`presentation.md` §3.9) | 1 à 64 | relectures | moteur | immédiat | — |
| `ui.focus.map_slots` | entier | 512 ; raison : les éléments focalisables d'une fenêtre d'éditeur (panneaux, champs d'un panneau de détails visible, rangées en vue) avec marge ; quatre mots par ligne, 16 Kio par racine ; au-delà, une entrée vers un élément hors de la table fait attendre le passage (§3.7), jamais une entrée mal dirigée, comptée (`route.map_overflow`) ; à mesurer par `bench/latence` (scénario « touche après un clic d'interface ») | 32 à 65 536 | éléments | moteur | rechargement (racine) | — |
| `ui.route.inbox_records` | entier | 4 096 ; raison : la boîte d'arrivée tient ce que l'interface reçoit entre deux étapes ; une souris à 8 000 Hz sur une surface qui demande les mouvements en donne 133 par image à 60 Hz, une rafale de touches quelques dizaines : 4 096 laissent une marge de trente images ; 320 Kio pour le module (une entrée de boîte fait 80 octets) ; pleine, le passage s'arrête sans rien perdre et la publication suivante le relance (§3.22) | 256 à 1 048 576 | entrées | moteur | rechargement (module) | — |
| `ui.route.hand_requests` | entier | 256 ; raison : une étape donne quelques changements de main (un focus, une surface, une capture) ; 256 couvrent une ouverture d'écran entière ; une place est toujours gardée pour une réponse attendue ; pleine pour le reste, l'étape le garde pour sa publication suivante (§3.22) | 16 à 65 536 | demandes par racine | moteur | rechargement (racine) | — |
| `ui.route.rest_min_interval_us` | entier | règle : la période de l'écran de la fenêtre, lue (DEC-105) ; raison : au repos, une entrée n'a d'effet visible qu'à l'image suivante, donc router plus souvent ne montre rien plus tôt ; 0 route chaque arrivée ; une relance par une publication n'attend jamais cet intervalle ; il borne aussi la cadence des lots d'étape sans image d'une fenêtre réduite ou sans sortie (§3.7, « Quand l'étape ne tourne pas » ; sur un hôte sans écran, la règle prend le pas nominal de la piste principale, le seul rythme qui existe sans étage de sortie, `frame.md` §3.5) | 0 à 100 000 | µs | moteur | immédiat | — |
| `ui.route.free_zone_cells` | entier | 256 ; raison : un rectangle de 16 × 16 cellules de 64 px couvre 1 024 px de côté autour du pointeur, assez pour qu'une souris rapide y reste d'un passage à l'autre ; son calcul coûte au plus ce nombre de lectures de cellules, et seulement quand le pointeur libre est sur une vue de l'application ou dans une zone calme ; 0 n'en publie aucune : aucune relecture au curseur libre, et chaque mouvement compte comme une arrivée ; à mesurer (`bench/latence`, scénario « caméra au curseur libre », et `bench/editeur-au-repos`) | 0 à 4 096 | cellules | moteur | immédiat | — |
| `ui.hit.claimed_chords` | entier | 64 ; raison : les raccourcis d'une portée de l'éditeur tiennent en quelques dizaines | 8 à 1 024 | accords | moteur | rechargement (racine) | — |
| `ui.text.raster_slabs` | entier | règle : quatre par worker de fond que l'ordonnanceur donne (`Scheduler::worker_counts`) | 1 à 1 024 | tampons | plateforme | rechargement (texte) | — |
| `ui_access.text_scale_permille` | entier | règle : le fait `platform.a11y.text_scale` quand le système le donne, sinon 1 000 ; `origin = "standard: charte §2.6, XAG 101"` | 850 à 1 400, par pas de 50 (charte §2.6) ; une famille d'appareils peut demander plus (`ui_access.min_text_px.*`) | ‰ | utilisateur (`writer = player`) | étalé (texte, mise en page) | — |
| `ui_access.contrast` | choix `standard`, `high` | règle : le fait `platform.a11y.high_contrast`, sinon `standard` ; `origin = "standard: XAG 102"` | — | — | utilisateur (`writer = player`) | immédiat (palette) | — |
| `ui_access.color_vision` | choix `typical`, `protan`, `deutan`, `tritan`, `achromat` | `typical` (aucun système courant ne publie ce fait) ; `origin = "standard: Game Accessibility Guidelines, couleur"` | — | — | utilisateur (`writer = player`) | immédiat (palette) | — |
| `ui_access.reduce_motion` | booléen | règle : le fait `platform.a11y.reduce_motion`, sinon `false` ; `origin = "standard: XAG 117"` (« Visual distractions and motion settings », vérifié le 2026-11-30) | — | — | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.subtitles` | booléen | règle : le fait `platform.a11y.captions` quand le système le donne, sinon `false` ; `origin = "standard: Game Accessibility Guidelines, sous-titres"` | — | — | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.subtitle_scale_permille` | entier | 1 000 ; le dessin est à P6b | 500 à 3 000 | ‰ | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.min_text_px.<famille>` (`console`, `desktop`, `mobile`, `xr`) | entier | 26, 18, 18, 18 ; XAG 101 (à 1080p ; mobile à 100 ppp, proportionnel) | 6 à 200 | pixels de référence | projet | immédiat | — |
| `ui_access.min_contrast_permille`, `ui_access.min_contrast_large_permille`, `ui_access.min_contrast_high_permille` | entier | 4 500, 3 000, 7 000 ; XAG 102 | 1 000 à 21 000 | ‰ de rapport | projet | immédiat | — |
| `ui_debug.show.damage`, `.tiles`, `.live`, `.walls`, `.hit` | booléen | `false` | — | — | session | immédiat | — |

`frame.ui.budget_permille` (budget de l'étape) appartient à `frame.md`. La famille `ui_access.*`
est **réservée** par `reglages.md` §3.18, qui n'y pose aucun nombre en P1 et renvoie à P3b : ce design
la **déclare** (lignes ci-dessus, module `ui_access`), dans la forme que la famille exige (`scope =
user`, `writer = player`, défaut dérivé des faits `platform.a11y.*`, `origin = "standard: …"`). Les
faits que ces règles lisent (`platform.a11y.text_scale`, `.high_contrast`, `.reduce_motion`,
`.captions`) sont ceux que `presentation.md` §3.18 publie, sous ces noms (relu le 2026-11-30).

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `UI_INSTANCE_BYTES` | 64 | format : la taille d'un enregistrement que les shaders lisent |
| `UI_CLIP_CHAIN_MAX` | 2 | structure : le nombre de découpes arrondies que le shader évalue par fragment |
| largeur de `TokenId` | 16 bits | structure : un champ de l'enregistrement d'instance |
| largeur d'un code d'intention propre | 16 bits | structure : la table d'un composant |

### Dans l'éditeur

Décision : DEC-063. L'obligation commence à P3c. Ici : **sans objet** pour un panneau, parce que
l'éditeur lui-même est bâti sur ce système et que ses panneaux sont à `editeur.md`. Deux outils de
diagnostic existent pourtant, utiles dès P3b :

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| régions abîmées, tuiles, couche vivante, murs, grille de choix, par-dessus l'interface | vue de diagnostic | `t3dd_ui_debug` | `ui-debogage` | réglages `ui_debug.show.*`, `ui.layer.get`, `ui.stats` |
| compteurs de l'interface (passages, dessins, temps), en mode immédiat | vue de diagnostic : dans l'éditeur, **une fenêtre du système à elle** (DEC-275 : rien de flottant dans une fenêtre) ; dans un jeu, sa couche de débogage. Les teintes des régions abîmées, des tuiles et des murs, elles, se peignent dans le contenu de chaque racine, comme un mode d'affichage, pas comme une surface posée dessus | `t3dd_ui_debug` | `ui-debogage` | `ui.stats` |

Rien n'est accessible uniquement par ces vues : elles lisent les commandes de la table ci-dessus.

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

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Ce qui le lève |
|-------|------|----------------|
| **Les bancs `prep-ui-*` ne sont pas faits avant la porte**, contrairement à l'étude (§7), à DEC-191 et DEC-192 et au brief de P3b (consigne du mainteneur pour ce design, « aucun banc » ; DEC-223 l'a fait pour P1) | six choix reposent sur une hypothèse (§13.2) | la question 1 ; les bancs avec les premiers lots ; un amendement après chaque mesure |
| **Deux fils créés par des bibliothèques** : `arboard` sous X11 et `accesskit_unix` sous Linux `[à vérifier]` | deux fils hors de l'ordonnanceur, nés hors de l'image, jamais sur son chemin (§10, table des fils) ; le fil des boîtes de Windows n'est plus un fil de bibliothèque (`t3dd-os-dialog` de `presentation.md`) | la validation de ce design les liste ; plus tard, un client du bus d'accessibilité sur notre ordonnanceur |
| **Une chose que le système offre et que ce design garde à nous, accordée par le mainteneur** (DEC-275, DEC-276 (3)) : les barres de défilement (question 15 : les nôtres, qui suivent le réglage de l'ordinateur) ; les bulles d'aide (question 14) sont celles du système sous macOS et Windows (DEC-276 (2)) ; le sélecteur de couleur suit la logique d'Unreal (il reste ouvert quand on clique ailleurs, §3.15.5 ; DEC-277) ; et **quatre défauts retenus sans question, qui suivent le système** (le glisser-déposer, les objets copiés, le choix d'une police, les menus d'un jeu en fenêtre : questions 11, 16, 17, 18), dits au mainteneur dans le résumé | d'ici les réponses, chaque chose a un défaut écrit et ce qui manque est bloqué et visible (DEC-142) | questions 14 et 15 ; un mot du mainteneur pour renverser un défaut |
| **Les services de texte du système** (correction orthographique, dictionnaire, lecture du texte choisi) ne sont pas offerts par nos champs en P3b (§3.15.5, table) | un manque face aux champs du système (DEC-275, ligne 1) | une suite : brancher le champ sur l'interface de texte du système, par plateforme, dans la couche du système |
| **La couche du système** est écrite en brouillon (`presentation.md` amendement 14), pas encore validée ; ce design en dépend pour toute la colonne « éditeur » du §3.15.5 et pour l'en-tête | sans elle, l'éditeur n'a ni menu du clic droit du système, ni liste hors de sa fenêtre, ni alerte, ni notification, ni en-tête servi au système | la validation de l'amendement 14 et ses lots (`presentation.md` 14.12) ; les lots `ui-surfaces-systeme` et `ui-en-tete` attendent leur fusion (§14) |
| **Le glisser entre fenêtres sous Wayland** | bloqué et visible : le glisser de l'interface n'y a aucune position globale, et l'appareil de données du système est à winit, hors de portée (`presentation.md` 14.6) | une version de winit qui l'offre |
| **La barre de menus de Windows reste claire sur un éditeur sombre** : aucune interface documentée ne l'assombrit (§3.15.6) | un écart visible à l'éditeur web (DEC-081) | **question 3** |
| **Pas de menu d'application sur un bureau Linux sans menu global** (GNOME) | les menus restent jouables par raccourcis, menus contextuels et commandes, mais aucune barre ne les montre | question 10 |
| **La lecture qui manque à la spec n'a pas été faite avant ce design**, alors que le Déroulé du brief (étape 1), l'exigence EX-16 et la §15 de la spec la demandent ; l'étude `trillion3d-interface.md` n'a pas non plus été remise à jour sur l'éditeur web (T3D-11) | sur neuf sujets (la saisie de texte et la méthode de saisie, le presse-papiers et le curseur, le mode d'entrée et la capture, les menus et surgissants, le glisser-déposer, les arbres et tables, les styles et thèmes, le texte bidirectionnel, l'accessibilité), le design est conçu sur l'état de l'art et **« mieux qu'Unreal » n'y est pas établi** par une lecture : il n'est établi que là où la spec a lu (§1) | DEC-269 (« le design avant les grands composants », « d'après ce qui est écrit, sans étude ni banc neufs ») couvre l'ordre ; la lecture se fait après la validation si le mainteneur l'accorde (**question 12**), et ce qu'elle trouve vient par amendement (§13.6) |
| **T-UI-6 et l'étude §4 (verrouillée, DEC-150) retiennent `vello_cpu` pour les captures et la CI sans carte graphique** ; ce design les fait par son **dessinateur de référence** | aucun téléchargement de Vello en P3b ; `vello_cpu` reste le moteur du module `ui_vector` (P8) | la raison : le dessinateur de référence trace **les mêmes enregistrements d'instance** que la carte, avec les mêmes formules (§3.10), ce qui fait de lui l'oracle des essais d'or ; `vello_cpu` tracerait une autre description (des chemins), avec d'autres formules : une capture sans carte ne montrerait plus ce que montre la carte. À valider avec ce design ; s'il est refusé, `vello_cpu` entre pour les captures à côté de l'oracle |
| **Une exception au partage des fichiers entre lots** (règle 07 : « deux lots ne modifient jamais le même fichier ») : `crates/t3dd_ui/Cargo.toml`, `src/lib.rs` et `src/module.rs` appartiennent à `ui-modele` ; chaque lot suivant de `t3dd_ui` y **ajoute une ligne** (sa dépendance, la déclaration de son module, l'inscription de ses sous-étapes, de ses commandes et de ses réglages), sans en changer aucune | des conflits de fusion d'une ligne, résolus en gardant les deux lignes | la même exception que `presentation.md` §14 pour `src/module.rs` (validé) ; tous ces lots partent après la fusion de `ui-modele` ; `stage.rs` n'est **pas** partagé : il tient une table de sous-étapes et de points d'accroche du routage, que chaque lot remplit par sa ligne d'inscription (§14) |
| **Une exception à une promesse de `presentation.md` (`VALIDÉ`, EX-11 : « l'âge d'une entrée ne dépend pas de son genre »), acceptée par le mainteneur (DEC-279)** : avec l'interface installée, une touche, un bouton et un mouvement non capturé destinés à l'application attendent le passage de routage (§3.7) ; EX-14 est tenue sans exception | pour la personne, à sa vraie taille (§3.7, « Ce que coûte la voie choisie ») : (i) un saut de lot et un passage court avant un pas ou une image où une entrée qui compte est arrivée (non mesuré ; le réveil du conducteur seul : 43 à 53 µs au p99 sur la machine de mesure) ; (ii) derrière une entrée de l'interface qui fait attendre, de s + w à T + s + w, soit au pire **environ une image et demie** à 60 images par seconde si l'étape publie sa main avant la moitié de l'image ; (iii) arrivée autour du début d'une image (après la borne de lecture du dernier passage d'avant la borne), au plus s + w et la durée de ce passage, et un pas de plus si une frontière tombe dans cet intervalle ; (iv) dans un lot de rattrapage, l'entrée arrivée pendant le lot attend le suivant ; (v) à la relecture d'avant l'envoi, une touche n'apporte plus rien de neuf (jusqu'à la durée de la préparation de l'image) ; la souris capturée garde son âge, et le curseur libre aussi dans le cas prouvé (C-7 tenue par construction, à vérifier par le banc) ; (vi) la caméra capturée s'arrête derrière un raccourci qui peut retirer la capture et finalement la garde, de s + w à T + s + w, puis rattrape (moins bien qu'Unreal ; un raccourci marqué `keeps_capture` ne l'arrête pas) ; (vii) un clic dans une fenêtre dont l'interface bouge à cette image attend la fin de sa mise en page (g au lieu de s), et ce qui le suit avec lui ; quand l'interface bouge à chaque image, la relecture du curseur libre ne sert plus ; (viii) une entrée qui fait attendre vers une fenêtre réduite est servie par un lot d'étape sans image | **tranchée par le mainteneur le 2026-11-30 (DEC-279), à valider à la porte avec ce design** ; écrite à la ligne `EX-11` du §2 de `presentation.md` et dans sa demande 1 ; mesurée par les scénarios « touche de l'application », « touche après un clic d'interface », « caméra capturée », « caméra au curseur libre » et « caméra suspendue » de `bench/latence` (§12) |
| **Une promesse de `frame.md` (`VALIDÉ`, §3.6) change : « aucun étage n'attend l'autre »** (demande 30 ; DEC-264 : un retrait se demande au mainteneur) | le pas et l'image n'attendent toujours ni l'un l'autre ni l'étape d'interface ; mais chacun attend, quand une entrée qui compte est arrivée, **un passage court** (un saut de lot, de l'ordre de 50 µs au p99 pour le réveil du conducteur sur la machine de mesure, et le passage), et l'image attend en plus la fin d'un passage déjà en vol ; jamais pendant une partie à la souris capturée sans touche, ni pour un mouvement dans une zone calme | le mainteneur le valide à la porte (§13.11 (1)) ; sans routeur installé, rien ne change ; la variante sans saut de lot est pire (§11) |
| **Une promesse de `commandes.md` (`VALIDÉ`) change : l'aller-retour d'une commande `ui.*`** (demande 31 ; DEC-264) | une commande `ui.*` n'est plus jouée à la frontière d'un pas (au plus un pas plus 500 µs au p99, 8,8 ms à 120 pas par seconde) mais par l'étape d'interface : au plus une période de l'écran plus le temps jusqu'à la sous-étape 1 (environ 17 ms à 60 Hz) ; elle demande une image, si bien qu'au repos elle n'attend jamais plus | le mainteneur le valide à la porte (§13.11 (1)) |
| **EX-19 : les règles de verrouillage et de capture du pointeur ne sont pas conçues** (spec `interface-en-jeu.md` §17.1) | les quatre règles de verrouillage et les cinq règles de capture manquent au lot `ui-entrees` | « Les quatre règles de verrouillage et les cinq règles de capture du pointeur (EX-19) ne sont pas conçues ici : un amendement de ce design les conçoit (réglages `ui.pointer.lock_rule` et `ui.pointer.capture_rule` déclarés au §9 avec défauts, bornes et raison lue dans la spec §17.1 ; commande `ui.pointer.set` au §9 ; essais), relu en conformité et validé (DEC-233) avant tout code de cette part du lot `ui-entrees` ; le reste du lot n'en dépend pas. » |
| **L'instantané de choix est une possession partagée d'infrastructure par fenêtre** (§3.22), alors que DEC-115 dit « une par monde » | une par fenêtre ouverte (fenêtres de la réserve comprises), prise hors de l'image, visible par `ui.root.get` | le précédent de `WindowKeepAlive` de `presentation.md` (§3.7, une par fenêtre, validé avec DEC-251) la rend acceptable ; elle tiendrait aussi « une par monde » avec un seul tableau pour toutes les fenêtres, si la validation le préfère ; aucune question n'est nécessaire |
| **Une mise en page qui dépasse le budget est reprise en tête de l'image suivante**, alors que `frame.md` §3.17 point 2 (validé) l'envoie « en tâches de fond » | le même effet pour la personne (l'image part avec l'interface d'avant, l'étape n'attend jamais, `frame.ui_over_budget` compté) ; le formage du texte, lui, part bien en tâches de fond | une tâche de fond qui écrirait le monde d'interface entre deux étapes en serait un second écrivain ; la demande 25 du §13.5 précise la phrase de `frame.md` sans en retirer la promesse |
| **Deux gestes de composants que la charte rapporte à Unreal sont gardés** (charte §9.3, T3D-10) : glisser la valeur sur le champ numérique lui-même, et le bouton « prendre le fichier choisi dans le navigateur » du champ de fichier | signalés à la porte, comme DEC-081 le demande pour ce qui vient encore d'Unreal | **question 6** ; le glisser sur le champ est un geste courant ailleurs (Blender le fait sur ses champs de nombre), décidé ici pour cette raison ; le bouton est à décider par `editeur.md` |
| **Le presse-papiers qui tient autre chose que du texte** (une image, des fichiers) : `ui.clipboard.set` ne garde pour son retour que du texte ; un agent est alors refusé ; la copie d'une personne le remplace comme toute application | aucune perte que la personne n'ait faite elle-même | les formats d'image et de fichiers du presse-papiers (question 16) |
| ~~Deux textes du dépôt disaient encore « Windows et Linux : ligne haute »~~ (T3D-6, DEC-081) | levé : accordés à DEC-272 par l'agent qui conduit (`20d131ba`, `docs/plan/ETAT.md` du 2026-11-30, 16 h 15) | — |
| **La charte `trillion3d-interface.md` décrit des fenêtres dessinées dans la page** (dialogues, fenêtres flottantes, voile, pile d'avis, sélecteur de fichiers en colonnes) | une contradiction d'écrit avec DEC-275 | DEC-275 l'emporte là où elle décrit une fenêtre (`docs/plan/ETAT.md`, 2026-11-30, 16 h 15) ; ce design n'en reprend que l'apparence |
| **Le lot GPU attend deux designs non écrits** (`shaders-et-pipelines.md`, `render-graph.md`) et la vue attend `renderer.md` | le dessin par la carte arrive après eux | question 4 (le dessinateur de référence d'ici là) |
| **Les lots `ui-plateforme-*` écrivent dans des crates de `presentation.md`** | des fichiers d'un autre design ; leurs dossiers DEC-083 sont faits dans ces lots | l'accord de `presentation.md` (§13.5, demande 9) |
| Le jeu d'icônes, les thèmes à fort contraste, les raccourcis par défaut | laissés à `editeur.md` | `editeur.md` |

### 13.2 Ce qui n'est pas mesuré

**Rien de ce design n'est mesuré.** Aucun banc n'a été écrit ni lancé (consigne du mainteneur) ; aucun
chiffre de ce design ne vient de notre moteur. Les seuils du §1 et du §12 sont proposés. Les bancs que
l'étude demandait avant la porte (DEC-191, DEC-192) :

| Banc | Ce qu'il tranche | Hypothèse prise sans lui | Si le banc dit autre chose |
|------|------------------|--------------------------|----------------------------|
| `prep-ui-mise-en-page` | Taffy avec nos murs contre une mise en page maison à arène ; 10³, 10⁴, 5·10⁴ éléments ; 0, 1, 10 % changés ; budget de 1 ms pour 10⁴ éléments à 1 % ; zéro allocation ; et la taille de cellule de la grille de choix | Taffy 0.16.1 derrière `LayoutRules`, cache par élément, murs structurels ; `ui.hit.cell_px` = 64 | l'intérieur de `t3dd_ui::layout` change ; ni les règles ni les composants ne bougent (DEC-102, réversible) |
| `prep-ui-texte` | atlas calé contre courbes exactes contre MSDF contre Vello : netteté à 12, 14, 16, 24, 48 px et 100, 150, 200 %, temps de carte pour 5 000 glyphes en 1080p et 4K, mémoire, premier affichage | deux chemins ; `ui.text.atlas_max_px` = 48 ; quart de pixel ; calage léger | si les courbes seules suffisent : l'atlas sort, un seul chemin (DEC-191) ; sinon la frontière se règle |
| `prep-ui-ecritures` | coût et exactitude de la mise en forme en arabe, hébreu, hindi, thaï, chinois, japonais, coréen, emoji, texte mélangé | HarfRust par Parley suffit ; `ui.text.sync_budget_us` = 200 | une écriture fausse se signale en amont et se contourne derrière `TextService` |
| `prep-ui-couche` | tuiles et couche vivante contre instances seules contre texture entière ; HUD clairsemé, menu plein, éditeur ; 1080p et 4K ; temps de carte, écriture mémoire, énergie par image (T-CPU-22) | `ui.layer.mode = auto` (§3.11) ; tuiles de 256 px ; 3 et 30 images pour passer et quitter la couche vivante | le défaut de `ui.layer.mode` change (`live` ou `tiles`), sans toucher au reste |
| `prep-ui-reactivite` | abonnements sur `changed_rows` contre signaux ; 10⁴ liaisons, 1 % changent ; zéro lecture à vide | abonnements | l'index des alimentations change, pas leur forme |
| `prep-ui-a11y` | coût de l'arbre accessible, client branché ou non ; 10⁴ éléments ; poussée complète et incrémentale | zéro sans client | si l'adaptateur coûte au repos, il ne se crée qu'au premier signe d'un client (là où le système le dit) |
| `prep-ui-vecteurs` | Vello GPU et CPU, maillages en cache, courbes ; 10² à 10⁴ chemins | sans objet en P3b | P8 |
| `prep-ui-monde` | panneaux du monde : texture sale seulement contre courbes directes ; 1, 16, 64 panneaux | sans objet en P3b | P6b |

Ne sont pas mesurés non plus, et sont dits « à mesurer » dans la table des réglages : l'inertie du
défilement, le poids de la navigation sur l'axe croisé, la cellule de la surface libre, la vitesse du
zoom à la molette, la marge de défilement des rangées, le bord qui fait défiler pendant un glisser.

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| Le cache de Taffy recalcule plus que nos murs ne le laissent prévoir (sa clé de cache dépend des contraintes connues) | `prep-ui-mise-en-page` ; au pire, nos murs court-circuitent Taffy au-dessus d'eux (une racine partielle par mur) |
| Les courbes exactes coûtent cher sur une carte intégrée quand beaucoup de petits glyphes y passent (petits triangles) | l'atlas porte le texte courant ; les courbes ne servent qu'en attendant l'atlas et aux grandes tailles ; `prep-ui-texte` sur la machine de mesure |
| La mémoire des tuiles d'un éditeur à plusieurs fenêtres en 4K | plafond `ui.tiles.budget_bytes`, éviction hors de vue, mode `live` en repli |
| Les entrées qui attendent derrière l'interface (§3.7) sont plus fréquentes qu'on ne le pense (un HUD cliqué souvent pendant qu'on joue au clavier), et le retard d'une touche de l'application se sent | `route.held` et le scénario « touche après un clic d'interface » de `bench/latence` le disent ; seule l'entrée qui **active** fait attendre ; un rôle qui ne change jamais la main et un raccourci `hand_neutral` le déclarent et ne font plus attendre ; la table de la main s'enrichit des effets connus d'avance (un bouton qui ouvre une surface déclarée, dont le focus de départ est connu : le passage peut l'appliquer lui-même) |
| Le saut de lot du passage de routage coûte plus que prévu (le réveil du conducteur, puis d'un worker) | le scénario « touche de l'application » le mesure avec et sans interface ; les entrées qui ne comptent pas en retirent déjà la plus grande part (la souris) ; repli à demander alors à `frame.md` : que l'ordonnanceur lance le lot de pas ou d'image à la fin du lot de routage sans repasser par le conducteur (un départ chaîné), s'il l'offre ; la variante « premier nœud du pas et de l'image » est pire (§11) |
| Une déclaration fausse d'un composant (un rôle ou un raccourci dit neutre qui change la main) | `route.declared_neutral_changed_hand` le compte et le journal le nomme ; les rôles de la liste fermée sont vérifiés à l'inscription (`role_hand_declaration_matches_its_intents`) ; un composant d'un tiers (P8) déclare ses rôles par la même liste |
| `presentation.md` ou `frame.md` n'acceptent pas leur demande (1 et 30) | aucun repli qui tienne DEC-279 sans eux : le design reviendrait au mainteneur |
| L'éditeur de texte de Parley (avant sa version 1) change d'une version à l'autre | tout passe par `TextDraft` ; les essais d'acceptation tirés de l'aperçu gardent le comportement |
| La chaîne de dépendances d'`accesskit_unix` et d'`arboard` sous Linux porte une licence refusée | `cargo deny` au départ du lot ; à défaut, Linux sans adaptateur (bloqué, visible) le temps d'écrire le client du bus |
| Les designs de shaders, de graphe de rendu, de rendu et d'image finale arrivent tard | le dessinateur de référence (question 4) ; le contrat de composition est écrit ici et demandé dès maintenant (§13.5) |
| Le mélange en sRVB et le mélange linéaire ne donnent pas le même texte que l'éditeur web | question 7 ; capture côte à côte avec l'éditeur web |
| La barre de menus de Win32 reste claire sur un éditeur sombre (le thème sombre des menus n'a pas d'interface documentée) ; une rangée grisée n'y a pas de bulle | à vérifier au lot du pont ; la raison d'une grisure se lit toujours par `ui.menu.get` ; la teinte de la barre est la question 3 |
| AppKit sert l'équivalent clavier d'une rangée avant que winit voie la touche : un raccourci partirait deux fois | la table des raccourcis marque « servi par le système » les accords du menu de l'application sous macOS (§3.15.6) ; essai `app_menu_chord_fires_once` au lot du pont |
| Un composant de l'aperçu cache une hypothèse de dessin par pixels (un pixel de bordure compté à la main) | essais d'or par le dessinateur de référence, et comparaison au pixel avec les captures de l'aperçu pendant le passage |
| Un menu du clic droit ou une alerte du système tient le fil principal dans sa propre boucle (`[à vérifier par presentation.md]`) : les événements de fenêtre et les demandes de l'interface attendent pendant ce temps | rien de l'interface n'attend le fil principal (§5) ; les images partent des fils de présentation ; ce qui doit continuer pendant ce temps est dit par `presentation.md` 14.7 ; `modal_keeps_engine_and_other_windows_running` le mesure |
| La réserve de fenêtres coûte trop de mémoire de carte sur une petite machine, ou une fenêtre réveillée met trop longtemps à présenter | la réserve et ses réglages sont à `presentation.md` 14.5 (`system_ui.popup.pool`, `.keep_ms`, `.pool_bytes`), mesurés par B11 ; côté interface, une racine de la réserve est bornée (`ui.raised.instances_initial`, instantané à la taille d'une surface) |
| Une fenêtre sans bordure transparente (coins arrondis et ombre de la charte) n'est pas possible partout | coins et ombre du système là où il les donne à une fenêtre opaque, coins droits ailleurs, dit (`presentation.md` 14.5) |
| La personne refuse les notifications de l'éditeur (macOS demande son accord), ou le bureau n'a pas de service de notifications | la ligne d'état et le journal gardent tout avis ; `ui.status` le dit (`[notification]` bloquée) ; aucun avis n'est perdu |
| Les essais de l'hôte `system` dépendent d'un pont réel | un pont d'essai qui joue le système (mêmes demandes, mêmes enregistrements de réponse) sert à la CI ; le pont réel se vérifie par plateforme au lot de `presentation.md` |

### 13.4 Questions pour le mainteneur

**État au 2026-11-30, après le questionnaire de DEC-276 et la règle de DEC-277 : plus aucune question
ouverte dans ce design.** Tranchées par le mainteneur (DEC-276) : **4** (l'éditeur dessiné par le
processeur), **12** (les sept sujets lus avant la validation : fait, spec `interface-en-jeu.md` §17,
§13.11), **14** (les bulles du système sous macOS et Windows, contre notre recommandation ; les nôtres
sous Linux ; §3.15.5), **15** (nos barres, qui suivent le réglage de l'ordinateur), et la **2** par la
question 17 de `presentation.md` (oui, lot par lot, chaque bibliothèque redemandée avant son
téléchargement avec son nom, sa source et sa taille). **Sorties de la liste, réglées par DEC-277 et la
lecture (spec §17)** : **13**, tranchée ensuite par le mainteneur lui-même le
2026-11-30 (DEC-279, « comme Unreal ») : chaque entrée est livrée une par une, dans l'ordre, à ce qui a
la main à cet instant, et c'est l'interface qui le dit (§3.7) ; EX-14 tenue sans exception ; un seul
reste, l'ordre entre deux fils d'écriture, à sa taille au §3.7, pas moins bien qu'Unreal ; une exception
à EX-11, qu'il a acceptée, à valider à la porte avec deux promesses d'autres plans qui changent
(§13.11 (1)) ; et **5** (les pièces de base dans un paquet à part, employé par
l'éditeur et offert à ce que l'on fabrique avec le moteur, comme chez Unreal ; module choisi par le
projet, DEC-101). Le texte des questions ci-dessous est gardé tel qu'il a été posé.

**L'état d'avant** (accord avec `presentation.md`, 14.16 ; la conformité
voulait onze questions au lieu de vingt-cinq). Les numéros de ce design sont gardés pour que les
renvois du texte tiennent ; **six questions étaient posées au mainteneur par ce design** :
les questions **4, 5, 12, 13, 14 et 15**, dans cet ordre d'importance : 13, 14, 4, 5, 15, 12. Les autres
sont, sous leur numéro :
- **fondues dans une question de `presentation.md`** : 2 (dans sa question 17, une seule question sur
  les téléchargements), 3 et 10 (dans sa question 13, le menu sous Windows et Linux) ;
- **un défaut retenu, sans question**, dit dans le résumé (table « Ce que ce design retient sans
  question »), que le mainteneur peut renverser d'un mot : 1, 6, 7, 8, 11, 16, 17, 18 ;
- **plus tard** : 9, au lot qui livrera une application faite avec le moteur.

Chaque question posée dit ce qu'elle change, puis les options, la recommandation en premier, et ce que
coûte chacune. Ce que la règle du 30 novembre (DEC-275) tranche déjà n'est pas posé : le menu du clic
droit, les notifications, les alertes, les boîtes « ouvrir / enregistrer » sont ceux du système ; les
listes, le sélecteur de couleur et la palette s'ouvrent dans une fenêtre du système.

**Question 1. Défaut retenu : valider ce plan sans ses mesures préalables, comme pour le cœur du
moteur** (dit au mainteneur dans le résumé, qu'il peut renverser). DEC-269 a déjà dit « sans étude ni
banc neufs » ; huit choix gardent un défaut écrit, que les mesures corrigeront après, chacun dans une
seule partie du code (§13.2).

**Question 2. Fondue dans la question 17 de `presentation.md`** (une seule question sur les
téléchargements, pour les deux designs). Ce design y demande les bibliothèques qu'il emploie et ce
qu'elles tirent à leur tour (§10) ; la liste de 14.11 doit les nommer toutes (§13.5, demande 28).

**Question 3. Fondue dans la question 13 de `presentation.md`** (où va le menu de l'application sous
Windows et Linux sous notre en-tête) : la couleur de la barre de menus de Windows n'a de sens que si
la réponse garde cette barre ; si elle la garde, le défaut est de la laisser claire (aucun code non
vérifié par le compilateur, dont la règle n'admet l'usage que faute d'autre moyen).

**Question 4. En attendant que la carte graphique sache dessiner l'interface (deux plans ne sont pas
encore écrits), que voyez-vous ?** Ce que ça change : quand vous voyez le nouvel éditeur.
1. **(recommandé)** L'éditeur dessiné par le processeur, à peu près à la vitesse de l'aperçu, plus vite
   pour les petits changements, rien au repos, **sans vue 3D** d'ici là ; ses listes, ses fenêtres de
   dialogue et de réglages aussi, chacune dans sa fenêtre du système ; la carte graphique prend la
   suite sans rien jeter. Coût : plus lent qu'à la fin pendant cette période.
2. Attendre le dessin par la carte graphique. Coût : l'éditeur visible plus tard.
3. Garder l'aperçu jusque-là. Coût : deux interfaces à tenir en même temps.

*(Accord du 2026-12-03, §15.)* La question est répondue (DEC-276 (1), §13.11). Elle supposait un aperçu
remplacé par un nouvel éditeur ; ce n'est plus le cas : l'aperçu est devenu l'éditeur. Ce que le dessin de
référence change au dessin de l'éditeur se tranche dans `editeur.md` (§3.16).

**Question 5. Les boutons, champs et listes de l'éditeur : un jeu peut-il s'en servir tels quels, et
où les range-t-on ?** Ce que ça change : un jeu a les mêmes boutons que l'éditeur, écrits une seule
fois, sans rien de l'éditeur.
1. **(recommandé)** Oui, dans un paquet de code à part, partagé par l'éditeur et les jeux. Coût : un
   paquet de code de plus.
2. Oui, dans le cœur de l'interface, comme le prévoyait le plan du premier éditeur. Coût : un cœur
   plus long à reconstruire après chaque changement ; tout jeu embarque tous les composants.

**Question 6. Défaut retenu : garder le glisser sur un champ de nombre** (un geste qui vient d'Unreal
d'après la charte, courant ailleurs, que Blender emploie aussi), **et laisser au plan de l'éditeur le
bouton « prendre le fichier choisi dans le navigateur »** d'un champ de fichier (le dépôt depuis le
navigateur et la recherche dans le champ existent déjà). DEC-081 demande de signaler ces gestes, pas de
poser une question : c'est dit dans le résumé, et le mainteneur peut renverser.

**Question 7. Défaut retenu : le bord des lettres et des ombres mélangé comme dans l'éditeur web**
(`ui.blend_space = srgb`), le calcul plus juste en réglage. DEC-081 veut l'apparence de l'éditeur web,
que le mainteneur compare côte à côte.

**Question 8. Défaut retenu : un repère à la couleur d'accent sur l'élément choisi, seulement quand on
navigue au clavier ou à la manette, retiré au premier clic.** L'accessibilité par défaut (DEC-192, la
règle de Microsoft pour les jeux, XAG 112) le demande ; à la souris, rien ne change par rapport à la
charte.

**Question 9. Plus tard, au lot qui livrera un jeu.** L'éditeur prend les polices du système, comme
l'éditeur web ; aucune police n'est livrée en P3b ; le choix des polices livrées avec un jeu, leur poids
et leur licence se demanderont au lot qui livre un jeu.

**Question 10. Fondue dans la question 13 de `presentation.md`** (le menu de l'application sous Windows
et Linux, sous notre en-tête), qui traite aussi le bureau GNOME, sans barre de menus du système.

**Question 11. Défaut retenu : le glisser-déposer du système** sous Windows et macOS dès le premier
éditeur (son curseur et son image, le dépôt d'un asset sur le bureau ou dans un autre logiciel), le
glisser de l'interface entre nos fenêtres sous Linux (§3.15.4). C'est la règle du 30 novembre (le
système d'abord), et le plan de la fenêtre le prévoit déjà. **Sous condition** pour **recevoir** nos
objets dans nos fenêtres (accord avec `presentation.md` 14.16, passe courte, MP2) : la prochaine
version de la bibliothèque de fenêtres, encore en essai, le fait sans code délicat ; si elle n'est pas
publiée au départ du lot, deux morceaux de code que le compilateur ne vérifie pas (un sous Windows, un
sous Mac) seraient demandés **à ce moment-là**, avec leur dossier, et pas validés aujourd'hui ;
commencer un glisser n'en demande aucun. Dit dans le résumé ; le mainteneur peut demander de garder le
glisser de l'interface partout jusqu'à l'éditeur complet.

**Question 12. Sept sujets n'ont pas été lus dans le code d'Unreal avant ce plan : la saisie de texte,
le copier-coller, qui reçoit la souris et le clavier (l'interface, le jeu, ou les deux), les listes et les arbres, les
styles, l'écriture de droite à gauche, l'accessibilité. Les faire lire ?** (Les menus, les fenêtres
qui s'ouvrent et le glisser-déposer de son éditeur ont été lus le 30 novembre.) Ce que ça change :
savoir si l'on fait vraiment mieux qu'Unreal sur ces sept sujets.
1. **(recommandé)** Oui, après la validation, pendant les premiers lots ; ce qui est trouvé vient
   corriger le plan. Coût : une place d'agent ; le plan peut bouger un peu.
2. Non. Coût : on ne sait pas si l'on fait mieux qu'Unreal sur ces sept sujets.
3. Oui, avant la validation. Coût : la validation attend.

**Question 13. Une touche peut-elle se perdre, très rarement, quand un menu se ferme ?** Quand un menu
se ferme (par Échap, par exemple), une touche tapée dans la même fraction de seconde (un soixantième
environ) peut n'arriver ni au menu ni au jeu ; elle est comptée. Le plan de la fenêtre, que vous avez
validé, promettait qu'aucun appui n'est jamais perdu : je ne retire pas cette promesse sans vous. Ce
que ça change : rarement, une lettre ou une commande du jeu perdue juste après la fermeture d'un menu.
1. **(recommandé)** L'accepter, comptée et mesurée ; si la mesure montre qu'elle arrive souvent,
   passer à l'option 3. Coût : très rarement, une touche perdue.
2. La rendre au jeu après coup. Coût : l'ordre des touches peut changer (une touche arrive après une
   autre tapée plus tard) ; le plan de la fenêtre doit être refait sur ce point.
3. Réduire encore le risque : la touche qui ferme un menu change tout de suite où vont les touches
   suivantes, sans attendre l'image suivante. Coût : un peu de travail de plus à chaque frappe, une table
   de plus à tenir ; la perte devient beaucoup plus rare sans disparaître tout à fait.

**Question 14. Les bulles d'aide : celles du système, ou les nôtres ?** Quand la souris reste sur un
bouton, une petite bulle dit ce qu'il fait. macOS et Windows ont leurs propres bulles ; Linux non.
Votre règle veut le système d'abord, sauf si vous en décidez autrement. Ce que ça change : ce que
montre la bulle, et si elle est la même partout.
1. **(recommandé)** Les nôtres, comme dans l'éditeur web, chacune dans une petite fenêtre du système (rien
   de dessiné dans la fenêtre de l'éditeur) : le nom, une explication, le raccourci clavier bien
   présenté, et la raison quand un bouton est grisé ; les mêmes sur les trois systèmes. Coût : on garde
   à nous une chose que macOS et Windows savent faire.
2. Celles du système sur macOS et Windows. Coût : sur Mac, du texte simple seulement ; sous Windows,
   un titre et quelques lignes de texte ; dans les deux cas, sans le raccourci mis en forme ni l'image
   d'un bouton grisé ; des bulles différentes d'un système à l'autre et de l'éditeur web ; et, sur
   chacun des deux systèmes, un petit morceau de code que le compilateur ne vérifie pas (aucune
   bibliothèque ne donne ces bulles sans lui), dans la pièce à part qui en tient déjà d'autres. Sous
   Linux, qui n'a pas de bulles à lui, la réponse est celle de la question 19 du plan de la fenêtre
   (les nôtres, ou celles du bureau GNOME).

**Question 15. Les barres de défilement : nous les dessinons nous-mêmes ; doivent-elles au moins suivre
le réglage de l'ordinateur ?** Le système a ses propres barres, mais il ne les prête pas à une liste
dessinée par nous : les prendre voudrait dire refaire chaque liste avec les pièces du système, et
perdre l'apparence de l'éditeur web et ce qu'une IA ou un script peut faire par commandes. Garder les nôtres, c'est garder à
nous une chose que le système offre, et votre règle veut alors que je vous le demande. Mac et Windows
ont une préférence : barres toujours visibles, ou seulement pendant qu'on fait défiler. Ce que ça
change : l'apparence des barres, et si elles se voient au repos.
1. **(recommandé)** Nos barres, à l'apparence de l'éditeur web, qui se montrent ou se cachent selon la
   préférence de l'ordinateur. Coût : sur un ordinateur réglé « pendant le défilement », les barres ne se
   voient pas au repos, contrairement à l'éditeur web.
2. Nos barres, toujours visibles, comme l'éditeur web. Coût : on ne suit pas la préférence de la
   personne.

**Question 16. Défaut retenu : un objet copié dans l'éditeur (un nœud d'un graphe, des objets de la
scène, une image) passe par le presse-papiers du système**, sous un format à nous et aussi sous forme
de texte : on le colle dans une autre fenêtre, dans un second éditeur ouvert, le texte dans un éditeur
de texte, l'image dans un logiciel de dessin. C'est la règle du 30 novembre (le système d'abord). Si
une bibliothèque de plus est nécessaire, elle passera par la question unique des téléchargements.

**Question 17. Défaut retenu : pour choisir une police installée sur l'ordinateur, la fenêtre du
système** sur Mac et Windows, notre liste dans une fenêtre du système sous Linux, qui n'en a pas ; et
seulement le jour où le plan de l'éditeur en a besoin. Choisir une police déjà dans le projet passe par
le navigateur du projet.

**Question 18. Défaut retenu : un jeu qui tourne dans une fenêtre dessine ses menus et ses listes dans
son image**, comme presque tous les jeux, et comme en plein écran ; un jeu qui veut des fenêtres du
système le règle dans son projet (et prend alors le module des fenêtres du système, absent par défaut
d'un jeu). La règle du 30 novembre vise l'éditeur.

### 13.5 Ce que ce design demande aux autres designs

Texte à reprendre tel quel dans l'amendement de chaque design ; aucun de ces designs n'est modifié par
ce brouillon.

**`presentation.md`** (`VALIDÉ`) :

1. « **Le routage des entrées par l'interface (DEC-279).** `t3dd_input` déclare le contrat d'un
   routeur : le trait `InputRouter` (`Send`), `fn route(&mut self, record: &InputRecord, board:
   &InputStateBoard) -> Routed`, sans allocation ni attente ni verrou ; `Routed` vaut `App` (à
   l'application), `Ui` (le routeur l'a pris pour l'interface et l'a écrit lui-même dans sa boîte
   d'arrivée), `HoldAfter` (pris pour l'interface, et le passage s'arrête après lui) ou `HoldBefore` (le
   passage s'arrête avant lui, qui reste dans son anneau). Quand le module `ui` est installé, il remet
   au module `input`, à un point de service, sa réalisation du trait ; sans lui, rien de ce qui suit
   n'existe, et la frontière lit les anneaux des producteurs comme aujourd'hui. Avec lui, les
   producteurs (fil principal de winit, `t3dd-input-raw`, gestionnaires de GameController, fil des
   manettes, injection) écrivent leurs anneaux comme aujourd'hui, **sans décider d'aucune cible** ; le
   **passage de routage**, que `t3dd_input` offre et que le lot de routage de `frame.md` appelle
   (demande 30 de `interface-de-jeu.md` à `frame.md`), en est le seul lecteur : il les fusionne par la
   règle de la frontière (heure, producteur, numéro d'ordre) jusqu'à sa borne (ce qui est visible à son
   départ), appelle le routeur pour chaque enregistrement, et écrit ce qui va à l'application dans
   l'**anneau routé** (un `SpscRing` de `input.routed_ring_records` ; un écrivain, le passage ; un
   lecteur, la frontière) ; un arrêt laisse le reste dans les anneaux des producteurs, et le passage
   suivant reprend là ; rien n'est réécrit, réordonné ni perdu. **L'anneau routé plein n'arrête jamais
   le passage** : un enregistrement pour l'application qui ne tient plus est versé dans ses sommes et
   ses boutons tenus, marqué débordé et compté (`input.routed_full`, lu par `input.status`), et la
   frontière suivante resynchronise les fronts de l'application sur ses boutons tenus, par la règle d'un
   anneau de producteur plein (§3.9) ; une piste des entrées en pause ou lente ne fige donc jamais
   l'interface. La frontière du pas lit l'anneau routé, déjà dans l'ordre, au lieu des anneaux des
   producteurs ; au retrait du routeur, à l'arrêt du module qui l'a installé, quelle qu'en soit la cause
   (retiré, éteint, arrêté par l'hôte, avec ou sans son propre arrêt : l'hôte des modules défait la pose
   du routeur à ce point de service, sans rien attendre du module), elle lit l'anneau
   routé jusqu'au bout, puis les anneaux des producteurs, où rien n'a été pris : ce qui attendait va à
   l'application, dans l'ordre.
   Ce que la boîte de l'interface tenait encore part avec elle, **compté** : au retrait,
   `t3dd_input` lit du routeur ce qui y reste (`InputRouter::left_in_box(&self) -> u32`, sans
   allocation ni attente) et l'ajoute à `input.router_removed_dropped`, lu par `input.status`. **La
   caméra ne saute pas** : au retrait, chaque lecture par différence (la lecture du début de
   l'image, la relecture d'avant l'envoi, la frontière) repart de la valeur des sommes d'origine à
   cet instant, moins ce que les sommes de l'application et les sommes capturées ont reçu depuis sa
   dernière lecture, jamais de sa dernière valeur des sommes de l'application.
   **Un relâché et une répétition vont où est allé leur appui** : le routeur
   tient les boutons tenus de chaque côté. **Les bornes du routage** (`RouteBounds`, des mots atomiques
   de `t3dd_input`, chacun à un seul écrivain) : `image_started` (le numéro du dernier lancement de
   l'étape d'interface, une image ou une étape sans image, posé par le conducteur avant ce lancement,
   quand aucun lot de routage n'est en vol et qu'il tient l'état de l'étape, une seule entrée possédée,
   sans lancer de lot de routage entre les deux), `hand_published` et
   `geometry_published` (posés par l'étape d'interface), `pending` (« reste à router », posé par le
   passage quand il s'arrête) et `routed_until` (l'heure jusqu'où le passage a tout routé) ; tant que
   `image_started > hand_published`, un passage ne route rien du tout : il pose « reste à router », et la
   publication de la main le relance (`interface-de-jeu.md` §3.7). **Aucune relance perdue** : le
   passage pose `pending` puis relit la publication qu'il attend, l'étape publie puis lit `pending`,
   chacun avec une barrière d'ordre séquentiel (`SeqCst`) entre son écriture et sa lecture, si bien qu'au
   moins l'un voit l'autre ; un réveil de l'étape reçu pendant qu'un lot de routage est en vol est
   retenu par le conducteur et lance un lot à la fin de celui-ci. **Les arrivées qui comptent** : chaque producteur
   avance un compte atomique d'arrivées, lu par le conducteur ; seul le producteur qui le fait passer de
   zéro à un réveille le conducteur, ou celui dont l'anneau dépasse `input.routed_wake_fill_permille` de
   sa taille ; ne comptent pas, et ne réveillent rien, le mouvement relatif et la molette déjà sommés
   sous capture, et le mouvement et la position dans la zone calme de la fenêtre : ils attendent, dans
   l'ordre, le passage suivant. `InputStateBoard` gagne, par appareil : les **sommes et les boutons
   tenus de l'application**, écrits par le seul passage pour ce qu'il donne à l'application ; les
   **sommes capturées**, avancées par addition atomique (plusieurs écrivains : les producteurs du
   mouvement relatif et de la molette, et l'injection) pendant que le **mot du pointeur** de la fenêtre
   dit la capture posée ; et, par fenêtre, le **mot du pointeur** (un `AtomicU64` : la vue de
   l'application qui tient la capture, le bit « posée », le bit « zone calme », une génération ; posé
   par le seul passage, par un échange comparé contre la génération lue à sa borne ; baissé, par un
   échange comparé qui avance la génération, par le passage, par l'étape d'interface à l'instant où elle
   retire la capture, et par le producteur des touches ou des boutons, ou l'injection, **après avoir
   écrit** une touche de la table des accords qui suspendent la capture que l'interface publie ; aucun
   producteur ne le pose ni ne décide rien d'autre), le **mot de zone** (un rectangle autour du
   pointeur, sa sorte, zone calme ou zone libre d'une vue de l'application, et sa génération, sous
   numéro de séquence, écrit par le seul passage) et le **relevé de zone** du producteur des positions
   de la fenêtre (la génération qu'il teste et le nombre de positions sorties de la zone ; un écrivain,
   ce producteur, qui ne fait que ce test géométrique) ; le passage publie à sa borne, sous numéro de
   séquence, son **relevé** (le relevé de zone lu, le compte des arrivées qui ne sont ni un mouvement ni
   une position, les numéros de main et de géométrie lus, s'il s'est arrêté, la part des sommes
   d'origine qu'il a consommée). Un enregistrement sommé par son producteur porte la marque « déjà
   sommé » (un bit de ses drapeaux) et **va toujours à l'application, quelle que soit la main** ; le
   passage ne l'ajoute pas une seconde fois. La lecture du début de l'image (`InputGlance`), la relecture
   d'avant l'envoi, la frontière et sa resynchronisation après débordement lisent les sommes de
   l'application et les sommes capturées et les ajoutent (chaque mouvement est dans l'une ou l'autre,
   jamais les deux) ; les deux lectures de l'image y ajoutent ce que les sommes d'origine ont reçu
   depuis la borne du passage, **seulement** quand le relevé du passage et le relevé de zone prouvent
   qu'un passage lancé à cet instant le donnerait tout entier à l'application (le curseur libre resté
   dans la zone libre d'une vue de l'application, aucune autre entrée arrivée, la main et la géométrie
   inchangées, `interface-de-jeu.md` §3.7) ; sans routeur, elles lisent les sommes d'origine. Chaque enregistrement
   porte son **origine** (`InputOrigin` : `Person` pour un appareil réel, une action d'assistance
   remise par le système, la réponse du système à un geste d'une personne sur ce qu'il a montré ;
   `Session(id)` pour ce qu'une commande injecte, **et pour toute réponse du système écrite à cause
   d'une commande** (une alerte, un menu, une boîte fermés par une commande `system_ui.*`), avec
   l'identifiant de la session appelante), posée par le producteur et jamais réécrite ; aucune commande
   ne répond une alerte. Le relevé et le rejeu restent ceux des commandes (§3.10) ; en rejeu, les
   appareils se taisent aussi pour l'interface, et ce qui est rejoué porte l'origine `Session` de qui
   lance le rejeu, jamais l'origine relevée. **EX-14 est tenue sans exception** : aucune entrée n'est
   perdue sans être comptée (une entrée que personne ne prend : `ui.input_unclaimed` ; pour
   l'application, ce qu'elle perdrait sans interface quand son anneau déborde : `input.routed_full`),
   donnée deux fois, ni routée sur une main que l'interface n'a pas encore décidée. **EX-11 reçoit une
   exception, que le mainteneur a acceptée (DEC-279)**, écrite à la ligne `EX-11` du §2 de
   `presentation.md` : avec l'interface installée, une touche, un bouton et un mouvement non capturé
   destinés à l'application attendent le passage de routage (un passage avant chaque lot de pas et
   d'image où une entrée qui compte est arrivée) ; derrière une entrée de l'interface qui fait attendre
   le passage, jusqu'à une image plus le temps que met l'étape à publier sa main (au pire environ une
   image et demie à 60 images par seconde) ; arrivés autour du début d'une image, jusqu'à la publication
   de sa main ; un clic dans une fenêtre dont l'interface bouge à cette image, jusqu'à la publication de
   sa mise en page ; et leur relecture d'avant l'envoi (§3.11) n'apporte plus rien de neuf, sauf au
   curseur libre dans le cas prouvé. Le mouvement capturé garde son âge et sa relecture ; il s'arrête
   derrière un raccourci de l'interface qui peut retirer la capture et finalement la garde, jusqu'à la
   publication de l'étape, puis rattrape. Réglages neufs : `input.routed_ring_records` (entier ; défaut : la valeur de
   `input.ring_records` ; bornes : celles de `input.ring_records` ; enregistrements ; moteur ;
   rechargement du module ; raison : l'anneau routé reçoit la fusion de tous les producteurs, mais il
   est vidé à chaque pas de la piste des entrées, alors qu'un anneau de producteur tient déjà
   `input.ring_span_ms` à la cadence la plus haute de son appareil, bien plus qu'un pas ; plein, rien ne
   s'arrête : ce qui ne tient plus est versé dans les sommes et compté) et
   `input.routed_wake_fill_permille` (entier ; défaut 500 ; bornes 100 à 900 ; ‰ de la taille d'un
   anneau de producteur ; moteur ; immédiat ; raison : les entrées qui ne comptent pas attendent dans
   leur anneau ; à moitié plein, le producteur réveille le conducteur pour un passage, bien avant tout
   débordement). Essais : `routed_ring_keeps_one_writer`, `frontier_reads_routed_ring_in_order`,
   `frontier_drains_routed_ring_before_producers_on_router_removal` (faute : lire les anneaux des
   producteurs avant le bout de l'anneau routé), `router_removed_when_ui_fails_while_held`,
   `router_removed_counts_what_the_box_held`, `router_removed_camera_does_not_jump`,
   `routed_full_spills_into_sums_never_stops`, `captured_motion_summed_once`,
   `marked_motion_never_reaches_ui`, `capture_lowered_after_its_chord_is_written`,
   `capture_lowered_by_producer_never_reposed_blindly`, `injected_motion_follows_capture_word`,
   `app_sums_skip_ui_routed_motion`, `app_sums_have_one_writer`,
   `uncounted_records_wake_only_when_half_full`, `zone_report_has_one_writer`, `no_router_no_cost`,
   `origin_set_by_producer_only`, `command_answer_is_never_a_person`, `input_age_with_router`. **Le
   lot** : `entrees-porte`, **repris par `presentation.md`** (14.12 et 14.16 : la demande 1 est acceptée
   et portée par ce lot, après `entrees-L1` et `fenetre-L1` ; il part **avant** le lot de routage de
   `frame.md`, qui appelle son passage, et ses essais font tourner le passage sans le conducteur). » **Accord
   de la passe courte du 2026-11-30** : `presentation.md` 14.16 verse ce texte tel quel, nomme les
   fichiers du lot dans `t3dd_input` et le fait attendre aussi `fenetre-L1` (le producteur du fil
   principal). Le texte de la demande est **réécrit sur la voie tranchée par le mainteneur le
   2026-11-30 (DEC-279)** : ce que la voie écartée demandait (la porte au producteur `InputGate`, ses
   routes `Game`, `Ui`, `Both`, sa mémoire par producteur, les anneaux, la file et les anneaux de texte de
   l'interface par producteur, `input.ui_ring_records` et `input.ui_text_ring_bytes`, le mot de position
   du pointeur, le mot de transition, le numéro de prise dans l'enregistrement) en sort ; reste ce qui
   sert encore : l'origine d'une entrée, les sommes et boutons tenus de l'application, le relâché qui
   suit son appui, et, neufs, le routeur, l'anneau routé, le mot de capture et les sommes capturées ;
   `presentation.md` 14.16 en verse la même version. **Reprise après la conformité DEC-279**
   (`interface-et-presentation-14-conformite-dec-279-2026-11-30.md`) : le texte gagne l'anneau routé
   plein qui n'arrête jamais le passage (B2, M8), les bornes du routage (B1, B3), les arrivées qui
   comptent (D16), la répétition qui suit son appui (m5), le mot du pointeur baissé par le producteur
   des touches après l'accord (M3), les règles d'écrivain des sommes (M5), la zone et les relevés du
   curseur libre (M4), la portée « moteur » et la raison juste de `input.routed_ring_records` (m4), et
   l'ordre des lots (M7) ; `presentation.md` 14.16 en verse la même version, mot pour mot. **Reprise
   après la seconde lecture de cette conformité** : la borne (un passage ne route rien du tout tant que
   la main de l'étape lancée n'est pas publiée, S1), le numéro des lancements de l'étape (une étape sans
   image comprise, S6), le retrait du routeur, le clic qui attend la mise en page (S5), la caméra arrêtée
   seulement derrière un raccourci qui peut retirer la capture (S4) ; versé mot pour mot dans 14.16.
   **Reprise après la troisième lecture** : le retrait du routeur à l'arrêt du module, quelle qu'en soit
   la cause (T4), la borne posée en tenant l'état de l'étape (T2), le protocole de la relance (t12), la
   faute de l'essai du retrait (t1) ; versé mot pour mot dans 14.16.
2. « **Le texte en composition.** Un enregistrement de genre « texte » dit s'il est **validé** ou en
   **préédition** ; une préédition porte la plage de son curseur (deux entiers, en octets du texte) ;
   une préédition vide dit la fin de la composition. »
3. « **La zone du curseur de saisie.** `window.set` prend `ime: on | off` et `ime_area` (un rectangle en
   points de la fenêtre) ; l'interface les envoie par la file des demandes du fil principal, sans
   attendre ; le fil principal les applique (`set_ime_allowed`, `set_ime_cursor_area` de winit). »
4. « **Les fichiers déposés depuis le système** : les événements de winit (fichier survolé, déposé,
   survol abandonné) s'écrivent comme enregistrements, le chemin dans l'anneau de texte ; là où winit
   ne les donne pas, la capacité `[os_drop]` est dite absente. »
5. « **L'adaptateur d'accessibilité** : `t3dd_platform` déclare un crochet de création de fenêtre
   (le trait `WindowCreationHook`, `Send`, appelé sur le fil principal, à la création d'une fenêtre,
   avant qu'elle soit visible, puis pour chaque événement de fenêtre de winit) ; le module
   `ui_access`, s'il est installé, en remet une réalisation au module `window` à son installation, qui
   crée l'adaptateur d'AccessKit (`accesskit_winit`) et lui passe chaque événement (`process_event`) ;
   ses demandes (arbre initial, actions) sont écrites dans l'anneau du fil principal, que le passage de routage donne toujours à l'interface,
   avec l'origine `Person`, jamais traitées sur le fil principal. Le crochet vaut pour **chaque** fenêtre,
   celles de la réserve de ce qui s'ouvre et les dialogues compris. Aucun type de `t3dd_ui_access` n'est
   nommé par la couche 2. Le crochet est offert **par `window` à tout module**, sans passer par
   `system_ui` : l'accessibilité d'un jeu n'en dépend jamais. **Le lot** : `fenetre-accessibilite`
   (accepté, `presentation.md` 14.1, 14.12). »
6. « **Le fait d'apparence du système** : `platform.appearance.dark` (le système est en thème sombre),
   relu sur l'avis du système comme les faits `platform.a11y.*`, absent avec sa raison là où il ne se
   lit pas. »
7. « **La position des fenêtres sur l'écran**, publiée par fenêtre (deux mots atomiques, mis à jour au
   déplacement), pour le glisser entre fenêtres ; absente sous Wayland. »
8. « **Le contrat de la passe finale lit une liste de composition**, déclarée par `t3dd_present`
   (`FinalComposeList`) en termes de `gpu.md` seulement, au lieu d'une seule image d'interface : dans
   l'ordre, des images de vues (indice de liaison, rectangle, découpe), des couches de tuiles (pages
   par indice de liaison, table des tuiles, décalage, découpe, opacité), des plages d'instances (tampon,
   plage, pipeline nommée par celui qui remplit la liste, constantes de l'image), des flous de fond ;
   la liste d'une image est **déplacée** dans l'emplacement de l'image par qui la remplit, et lue par
   la passe finale ; tout ce qui vient de l'interface est en sRVB, converti en lumière linéaire et posé
   au blanc de papier ; le mélange suit le réglage que la liste porte (`ui.blend_space`). La passe
   finale ne nomme aucun type de l'interface. » (Le même texte va à `image-finale.md`.)
9. « **Les lots `ui-plateforme-saisie-mobile`, `ui-plateforme-stylet`, `ui-plateforme-a11y-faits`**
   de `interface-de-jeu.md` portent les chemins `[text]` (iOS, Android), `[pen]` et `[accessibility]`
   (Linux, Android) de la table des chemins de ce design : ils écrivent dans `t3dd_apple_bridge`,
   `t3dd_android_bridge`, `t3dd_win32_bridge` et `t3dd_input`, avec le dossier DEC-083 de chaque
   fonction, dans des fichiers neufs que chacun possède. »
10. (pour P8) « La présentation des seules régions changées (`VK_KHR_incremental_present`, rectangles
    changés de DXGI) et la vue 3D en couche du compositeur du système : capacités `[partial_present]`
    et `[os_layer]`, écrites et bloquées, pour qu'une fenêtre d'éditeur dont seule la vue bouge ne relise
    plus son interface. »

**`frame.md`** :

11. « **L'étape d'interface ne se lance que pour une racine qui a du travail** : le module `ui` tient, par
    sortie, un mot atomique « travail en attente », posé par le passage de routage, par l'arrivée d'un résultat de
    tâche, par une alimentation, une minuterie, une entrée de racine ; l'étape lit ce mot et, à zéro, n'a
    aucun nœud lancé pour cette sortie. »
12. « **Une publication réveille l'interface seulement si un type alimenté a changé** : à la prise des
    emplacements publiés, l'étape compare la version de chaque type que l'interface alimente (une liste
    courte) à la sienne ; aucune ligne lue si aucune ne bouge. »
25. (§3.17 point 2, une précision qui ne retire rien) « La mise en forme du texte qui ne tient pas dans
    le budget part en tâches de fond (bande `Deferred`) ; **la mise en page** qui ne tient pas est
    reprise **en tête de l'étape suivante**, une image étant demandée pour elle, parce que le monde
    d'interface n'a qu'un écrivain, l'étape ; dans les deux cas l'image part avec l'interface d'avant,
    l'étape n'attend jamais et le dit (`frame.ui_over_budget`). »

**`image-finale.md`** (P3c) : 13. la demande 8, mot pour mot.

**`renderer.md`** (P3) : 14. « **L'image d'une vue**, à sa résolution à elle, est une texture nommée par
son indice de liaison et un point de la chronologie, que la composition d'une fenêtre lit sans copie
(genre `View` de `t3dd_ui`) ; une image neuve de la vue demande une image de la sortie qui la montre, sans
salir l'interface. »

**`shaders-et-pipelines.md`** (P2) : 15. « Compiler au chargement la pipeline des instances de
l'interface (une, variantes par format de cible), la pipeline des courbes exactes, et la part de
l'interface dans la passe finale, en Slang, pour les trois API (C-3). »

**`render-graph.md`** (P2) : 16. « Deux passes de l'interface par sortie : le tracé des tuiles abîmées
(écriture des pages de tuiles) puis la composition (lecture) ; les plages d'instances sont envoyées par
une copie avant. »

**`reglages.md`** : 17. « Un type de valeur **couleur** (sRVBA, écrit en hexadécimal), s'il n'existe
pas ; les membres neufs du domaine `ui_access` (minimums de taille et de contraste, §9) ; les
raccourcis en réglages à clé (portée `user`, clé : portée et accord). »

**`core.md`** : 18. « Les crates `t3dd_ui_macros`, `t3dd_ui_text`, `t3dd_ui_draw`, `t3dd_ui_access`,
`t3dd_ui_debug` en couche 4, et leurs modules (`ui` : `t3dd_ui`, `t3dd_ui_draw` ; `ui_text`,
`ui_access`, `ui_debug`) ; un rectangle à flottants, des bords (`Edges`) et des encarts dans `t3dd_math`
s'ils n'y sont pas ; la liste des fils de bibliothèques du §10 ; **des arêtes refusées** dans le graphe
des crates, lues par `dev.crate_graph.check` (une colonne de `tools/crates.tsv`, ou un fichier à côté) :
`t3dd_editor` et la crate des composants ne dépendent jamais de `t3dd_ui_debug` (§3.5). » (Si
`tools/crates.tsv` et son contrôle relèvent de `workspace.md`, le même texte va à lui.)

**`commandes.md`** : 19. « Un **droit à part** pour une commande qui lit ou remplace des données de
la personne hors du moteur (le presse-papiers : `ui.clipboard.get`, `ui.clipboard.set`), refusé par
défaut à un agent MCP. Les gestes de l'interface emploient le mécanisme qui existe déjà (une commande
`edit` déclarée `gesture = "drag"` et son argument `phase` ; `gesture.open` et `gesture.close`) : rien
à y ajouter. Les commandes `ui.*` destructrices suivent l'amendement 43 (points 60, 62, 67, 69) : la
colonne « Destructrice ? » de `interface-de-jeu.md` §9 les recense, chacune avec son retour ; aucune ne
porte la marque `no_way_back`. **Une commande jouée par l'interface au nom d'une autre session** : quand
l'interface joue la commande d'un élément à cause d'une entrée injectée par une session (`ui.input.simulate`,
`ui.element.activate`…), ou la réponse d'une boîte de fichiers ouverte par une session, l'appel interne
porte l'identifiant de cette session, et le registre applique **ses** portées et **son** auteur, pas
ceux de l'interface ; seule une entrée d'origine `Person` joue sous la session de l'interface, qui a
`approve`. Essais `ui_played_command_keeps_session_grants`, `simulated_input_cannot_approve`. »

**`scene.md`** : 20. « Un élément d'un document `ui_screen` porte le genre de son composant (`NameId`),
ses règles de place, ses jetons, ses alimentations et ses intentions vers des `CommandRef` ; la
compilation d'un écran (`compile_screen`) se garde par l'empreinte du document ; une édition du document
émet l'événement que la recharge à chaud écoute. »

**`ecs.md`** : 21. « `changed_rows` sur la copie **publiée** d'un monde, lue par un monde d'un autre
hôte de systèmes (le monde d'interface), sans verrou. »

**`presentation.md`**, encore : 23. « **Le pont du menu de l'application** (module `window`) :
`t3dd_platform` déclare `NativeMenuRows` (des rangées **résolues** : identifiant stable, libellé déjà
dans la langue, raccourci déjà écrit, coche, grisure, sous-menu, séparateur, place réservée par le
système) et leurs différences ; le pont les reçoit de l'interface (rangées changées seulement, par la
file des demandes du fil principal, sans attente) et ne nomme aucun type de l'interface ; il les
donne au menu natif du système :
barre de menus du système sous macOS (menu de l'application, Fenêtre et Aide aux places attendues,
équivalents clavier sur les rangées) ; barre de menus native de chaque fenêtre qui en a sous Windows
(choix reçu par le crochet de messages de la boucle de winit, aucune table d'accélérateurs) ; menu
global du bureau par D-Bus sous Linux là où le bureau le porte, capacité `[app_menu]` bloquée et dite
ailleurs ; le choix d'une rangée s'écrit comme un enregistrement « rangée de menu choisie »
(identifiant stable) dans l'anneau du fil principal, que le passage de routage donne toujours à l'interface. **Aucune barre de menus n'est dessinée par le
moteur** ; les boutons de fenêtre, eux, relèvent de la demande 27 et de la question 12 de
`presentation.md` (sous macOS, ceux du système ; sous Windows et Linux, selon la réponse, peut-être
dessinés par l'interface, rôle `window.button`) ; la place du menu sous un en-tête à nous, sous Windows
et Linux, suit la question 13 de `presentation.md`. Une rangée
d'édition (annuler, couper, copier, coller, tout choisir) n'envoie pas sa commande elle-même : son
choix s'écrit comme les autres, et l'interface le résout **selon le focus**, comme son raccourci (dans
un champ de texte, l'annulation et le collage du champ ; ailleurs, ceux du document). Le même jeu de
rangées sert au **menu du clic droit du système** (`ContextMenuRequest`). Le choix d'une rangée s'écrit
avec l'origine `Person` quand une personne l'a fait, `Session` quand une commande a fermé le menu. »
**Acceptée** par `presentation.md` 14.4 et 14.16 (lot `fenetre-menu-natif` ; la bibliothèque, ses
appels non vérifiés et leurs dossiers sont à ce lot).

**`presentation.md`**, enfin : 24. **Les boîtes de fichiers du système : acceptée**, réalisée par
`presentation.md` 14.6 et 14.7 (`FileDialogRequest` déclarée dans `t3dd_platform` ;
`system_ui.file_dialog.create`, `.wait`, `.destroy` ; `rfd` sous Windows et macOS, sur le fil
`t3dd-os-dialog` sous Windows ; `ashpd` sous Linux, sans `libdbus-1` ; lot `fenetre-boites-fichiers`).
**Ce que l'interface attend encore** : que la réponse (`FilesChosen`, `FileDialogCancelled`) porte
l'identifiant de la demande et son origine (`file_dialog_answer_carries_its_origin`, déjà dans le lot) ;
l'interface garde elle-même l'action à jouer et la session qui a ouvert (§3.15.7). Rien d'autre.

26. **Ce qui s'ouvre par-dessus le contenu, côté système : reprise par `presentation.md`**
   (amendement 14 : 14.1 les types, 14.2 les fenêtres et la modalité, 14.5 la réserve et `place_raised`,
   14.6 menus, alertes, notifications, glisser, bulles, 14.7 le fil principal tenu, 14.13 les surfaces
   transparentes à `gpu.md`). Le texte de la passe précédente est remplacé par ce que l'interface
   **attend encore**, chaque point renvoyé à celui qui y répond :
   - (a) la réserve : la cause de reprise dans `RaisedClosed`, pour que la racine de l'interface vive
     avec sa fenêtre (§3.15.5, M3) : **fait**, `presentation.md` 14.1 déclare `CloseCause` en entier,
     dont `CloseCause::Reclaimed` (accord de la passe courte, m4) ;
   - (b) la fenêtre de rôle `Dialog` pour les replis de l'interface : 14.2, rien de plus ;
   - (c) le menu du clic droit : `absent` sous Linux, l'interface ouvre son menu (14.6) : rien de plus ;
   - (d) l'alerte : aucune commande ne répond ; `destroy` répond le choix qui ne perd rien avec
     l'origine `Session` ; le bouton par défaut d'une alerte `person_only` n'est jamais destructeur ;
     `absent` sous Windows sans manifeste (14.6) : rien de plus ;
   - (e) la notification : `NotificationActivated` porte l'identifiant de la demande, pour que
     l'interface joue l'action sous la session qui a posé l'avis (§3.7, règle 2) : 14.1, rien de plus ;
   - (f) le glisser : la source et la cible de nos types (14.6, 14.16) : rien de plus ;
   - (g) les événements d'activation, de boîte du système, et `platform.appearance.scrollbars` (14.6) :
     rien de plus ;
   - (h) le fil principal tenu par une boucle du système (14.7) : rien de plus ;
   - (i) les surfaces transparentes : demandées par 14.13 à `gpu.md`.

27. **L'en-tête à nous, servi au système : reprise par `presentation.md` 14.3**, avec le contrat inverse
   (accord, 14.16 (4)) : **l'interface publie** la carte `WindowPartMap` dans `WindowPartCell` (un seul
   écrivain, l'interface ; aucune commande ne l'écrit) ; le trait `WindowPartSource` et `part_at` de la
   passe précédente sont retirés ; `show_window_menu` de winit ne sert que sous Windows et Wayland, une
   demande au gestionnaire de fenêtres sous X11 (14.3). **Ce que l'interface attend encore** : la borne
   `system_ui.header.zones_max` lisible par commande, pour refuser une carte trop longue avant de la
   publier (14.3 la refuse à la publication : rien de plus si `system_ui.header.get` la rend) ; le
   rectangle des boutons du système (`window.get`, `system_buttons_px`) et, sous Linux, l'ordre et la
   présence des boutons du bureau (14.3) : rien de plus. Lot `fenetre-en-tete`.

28. **Les dépendances de l'interface dans la liste unique** (`presentation.md` 14.11, et sa question
   17, où se fond la question 2 de ce design) : la liste de 14.11 porte `arboard` et `accesskit_unix`,
   mais **pas les cinq autres bibliothèques que ce design demande** : `taffy` 0.16.1, `accesskit`
   0.25.2, `accesskit_winit` 0.34.2, `fluent-bundle` (et ce qu'elle tire : `fluent-syntax`,
   `unic-langid`, `intl-memoizer`, `self_cell`), `icu_plurals` (série 2 d'ICU4X), avec leurs versions,
   licences et options du §10 ; à ajouter, pour qu'une seule question nomme tout ce qui se télécharge
   pour les deux designs. `parley` est déjà sur la machine (DEC-262) : la question dit seulement qu'il
   entre dans le moteur.

**`editeur.md`** (à écrire) : 22. bâtir chaque composant sur le contrat du §3.5, un rôle par sorte ;
dire la crate (question 5, réglée par DEC-277 : un paquet à part, employé par l'éditeur et offert à ce
que l'on fabrique avec le moteur, un module choisi par le projet) ; écrire le **contenu** des menus de l'application et des menus du clic
droit, en données (jamais une barre dessinée) ; écrire le composé `window.header`, le même pour toutes
les fenêtres de l'éditeur, avec ses zones (§3.15.6) ; faire de la fenêtre de réglages, des dialogues et
des fenêtres flottantes des fenêtres du système à notre en-tête (DEC-275), et dire lesquelles sont
modales ; une ligne d'état qui garde le dernier avis ; la mémoire des fenêtres (EX-22) ; écrire le jeu
d'icônes, les thèmes à fort contraste, les raccourcis par défaut, la disposition ; trancher le rapport
entre les composants de l'éditeur (l'aperçu d'alors) et ceux de ce design, la table du §3.16 servant
d'inventaire (accord du 2026-12-03, §15).

29. **À `editeur.md` (à écrire) : les pièces de base et ce qu'elles doivent tenir** (M8 et m7 de la
   seconde conformité ciblée ; spec `editeur.md` §18 ; DEC-277), texte à reprendre tel quel : « (1)
   **Le paquet des pièces de base** (bouton, champ, liste, arbre, champ de nombre, sélecteur de
   couleur, bande d'onglets, capture de raccourci…) est une crate à part, **couche 4** comme
   `t3dd_ui`, qui ne dépend pas de `t3dd_editor` ; elle entre dans la liste des crates qui dessinent
   (`tools/ui-leaf-crates.txt`) ; c'est un **module au choix** (DEC-101) : pris par défaut pour
   l'éditeur et dans un projet neuf qui prend l'interface, absent de ce qui est livré quand le projet
   ne le prend pas, sans coût éteint ; son poids est mesuré à son premier lot ; `docs/architecture/
   crates.md` l'inscrit à la validation. (2) **Le champ de nombre** : le point toujours décimal, la
   virgule selon les formats régionaux de l'ordinateur ; aucun séparateur de milliers ; un texte
   invalide laisse la valeur, sans transaction, dit dans le champ ; expressions et affectations par
   objet, en double précision ; la personne peut taper tout ce que le calculateur sait lire, la racine
   comprise (EX-28 : rien n'est refusé à la frappe) ; en sélection multiple, un texte invalide ne
   réécrit rien ; **la virgule suit un réglage** déclaré avec ce composant, dont le défaut est « les
   formats régionaux de l'ordinateur » et l'autre valeur « le point toujours » (règle 4 ; Q-26 : le
   moteur étudié prend un réglage de son éditeur ; n4 de la seconde lecture). (3) **La grille de
   vignettes** : sans sélection, la première flèche choisit la première vignette ; les flèches passent
   aux rangées voisines aux bouts, et vont à la dernière vignette quand la rangée du dessous est plus
   courte ; Début, Fin et les touches de page ont les effets de la spec `editeur.md` §18.2 (EX-30 ; n6
   de la seconde lecture). (4) **La bande d'onglets** : un plancher de largeur
   et une liste des onglets cachés, en réglages, l'onglet actif toujours visible. (5) **La capture d'un
   raccourci** : elle valide à la première touche non modificatrice, accepte une touche seule,
   enregistre Échap comme une touche ; on en sort sans changement par la perte du focus, un appui
   ailleurs ou un bouton « annuler » visible ; un conflit se cherche dans le contexte de la commande,
   puis ses parents, puis ses enfants, et se dit avec un bouton qui remplace. (6) **Le sélecteur de
   couleur** : la ligne du §3.15.5 de `interface-de-jeu.md`, telle quelle, avec ses quatre essais
   (`color_picker_stays_open_on_outside_click`, `color_picker_cancel_leaves_no_undo_step`,
   `color_picker_ok_is_one_undo_step`, `color_picker_keeps_other_edits_separate`), qui vont au lot de ce
   composant ; la commande de son aperçu en direct est déclarée avec lui. (7) **Les styles nommés
   avec parent**, s'il en faut, se bâtissent sur les jetons du §3.9 de `interface-de-jeu.md`. »

**`frame.md`**, suite (ses demandes 11 et suivantes sont plus haut), sur la voie tranchée par DEC-279 :

30. **Le lot de routage des entrées**, texte à reprendre tel quel : « **Le lot de routage.** Quand
   un module installe un routeur d'entrées (`InputRouter` de `t3dd_input`, réalisé par le module `ui`,
   `interface-de-jeu.md` §3.7), le conducteur gagne un lot de plus : un seul nœud exclusif, dont
   l'**entrée possédée** est l'état du routeur (rendu par le port de fin comme toute entrée possédée,
   §3.6), en bande `Urgent`, avec le drapeau « prévenir à la fin » (§3.5) quand un lot attend sa fin.
   **Quand il part** : (a) avant un lot de pas de la piste des entrées ou un lot d'image, **seulement si
   une entrée qui compte est arrivée** depuis le départ du passage d'avant (un compte atomique que les
   producteurs avancent, lu sans verrou ; le mouvement déjà sommé sous capture et le mouvement dans une
   zone calme ne comptent pas, `interface-de-jeu.md` §3.7) ; sinon le pas et l'image partent sans lui,
   comme sans routeur ; (b) au repos, sans pas ni image dus, à une arrivée qui compte, au plus un par
   `ui.route.rest_min_interval_us` (défaut : la période de l'écran) ; il ne demande une image que si
   l'interface reçoit ce qui change ce qu'elle montre, ou une entrée qui fait attendre ; (c)
   **aussitôt**, sans attendre d'arrivée ni l'intervalle du repos, quand l'étape d'interface publie sa
   main ou sa géométrie et que le passage d'avant a posé « reste à router » (`RouteBounds::pending` de
   `t3dd_input`) : l'étape réveille alors le conducteur (`WakeHandle`), une fois par publication ; (d)
   **le lot d'étape sans image** : quand « reste à router » est posé et que l'étage de sortie qui porte
   l'étape d'interface **ne peut** lancer aucun lot d'image (sa fenêtre réduite ou cachée, §3.7 et
   EX-7 ; non pas seulement « aucune image due », l'état ordinaire du repos), ou qu'il n'y a pas d'étage
   de sortie (un hôte sans fenêtre), le conducteur lance un lot qui ne porte que le nœud de l'étape
   d'interface, ses sous-étapes 1 à 7, sans peinture, sans préparation du rendu ni présentation, au
   plus un par `ui.route.rest_min_interval_us` (`interface-de-jeu.md` §3.7, « Quand l'étape ne tourne
   pas ») ; ce n'est pas un lot d'image : rien n'est demandé à la carte graphique ni à la sortie, et la
   promesse de minimisation (EX-7 : aucun lot d'image, aucune attente de la carte) reste vraie ; ce qu'il
   salit se peint à la première image qui part ; sans entrée qui attend, il ne part jamais. **L'état de
   l'étape d'interface est une seule entrée possédée**, que porte le lot d'image ou le lot d'étape sans
   image et que rend le port de fin : le conducteur ne lance un lot d'étape sans image, et ne pose la
   borne, qu'en la tenant, donc **jamais tant qu'un lot qui porte l'étape est en vol**, et relit
   « reste à router » quand elle lui revient ; deux étapes ne tournent jamais à la fois.
   **Il n'y en a jamais deux à la fois** (deux lots de routage) : l'état du routeur est une seule entrée
   possédée ; un lot de routage voulu pendant qu'un autre tourne part à la fin de celui-ci : **toujours,
   s'il a été voulu par une publication (c)** (le réveil est retenu, sans condition d'arrivée) ; pour
   (a) et (b), seulement si une entrée qui compte est arrivée depuis son départ ; le conducteur ne
   relance jamais sur le seul « reste à router ». **La borne de l'image** : avant de
   lancer un lot d'image ou un lot d'étape sans image, le conducteur attend qu'aucun lot de routage ne
   soit en vol et tient l'état de l'étape, pose le numéro de ce lancement (une suite à elle, qui compte
   les lancements de l'étape) dans `RouteBounds::image_started` (une écriture atomique ; il en est le
   seul écrivain), puis lance le lot, sans lancer de lot de routage entre les deux (un lot voulu entre
   les deux part après le lancement) ; tant que l'étape n'a pas publié sa main, un passage ne route
   rien ; si le lot ne part pas (sortie retirée), il ramène la borne au numéro de la dernière main
   publiée ; deux lancements de l'étape ne se recouvrant jamais, la borne suivante suit toujours la
   publication de la main précédente, même avec deux images en vol (§3.6). **Le réveil** : le réveil
   que fait déjà le producteur à une arrivée (`presentation.md` §3.9) ne se fait, avec un routeur, qu'à
   la première entrée qui compte depuis le dernier passage (seul le producteur qui fait passer le compte
   de zéro à un réveille) ou quand un anneau de producteur dépasse `input.routed_wake_fill_permille` de
   sa taille : au plus un réveil par passage. Le nœud 1 du pas (la frontière, §3.7) lit l'anneau routé
   que ce lot remplit (`presentation.md`, demande 1 de `interface-de-jeu.md`), au lieu des anneaux des
   producteurs. **Ce que cela change à « aucun étage n'attend l'autre »** (§3.6) : le pas et l'image
   n'attendent toujours ni l'un l'autre ni l'étape d'interface ; chacun attend, quand une entrée qui
   compte est arrivée, **un passage court**, et l'image attend en plus la fin d'un passage déjà en vol ;
   et le conducteur gagne une sorte de lot, le lot d'étape sans image, (d) ; ce changement d'une
   promesse validée est validé par le mainteneur à la porte de `interface-de-jeu.md`
   (DEC-264). **Coût** : rien quand aucune entrée qui compte n'arrive (pendant une partie à la souris
   capturée sans touche, aucun lot) ; sinon un saut de lot (le conducteur, prévenu à la fin, puis un
   worker ; le seul réveil du conducteur : 43 à 53 µs au p99 sur la machine de mesure, §3.5) et le
   passage ; aucune allocation ; le lot de routage n'attend jamais l'étape d'interface : il ne lit d'elle
   que ce qu'elle a publié. **Sans routeur installé**, ce lot n'existe pas, aucune borne n'est posée, et
   rien ne change (ni borne, ni lot de routage, ni lot d'étape sans image, y compris dès que le module
   qui l'a installé s'arrête). Essais `routing_lot_runs_only_on_counted_arrivals`,
   `routing_lot_precedes_step_and_image`, `routing_lots_never_overlap`, `image_bound_set_before_image_lot`,
   `no_routing_lot_between_bound_and_launch` (faute : lancer entre la borne et le lancement un lot voulu
   par une arrivée), `image_bound_restored_when_image_not_launched`,
   `publication_relaunches_held_pass`, `publication_during_routing_lot_relaunches_at_its_end` (faute :
   appliquer au réveil retenu la condition d'arrivée), `stage_only_lot_when_output_launches_no_image`
   (faute : attendre une image qu'une fenêtre réduite ne lance pas), `stage_only_lot_never_without_pending`
   (faute : lancer le lot d'étape sans image sur la seule fenêtre réduite, sans « reste à router »),
   `stage_only_lot_never_overlaps_image_lot` (faute : le lancer sans tenir l'état de l'étape, pendant le
   lot d'image),
   `no_router_no_routing_lot` (un lot de `frame.md` qu'il nomme, qui part **après la fusion
   d'`entrees-porte`** de `presentation.md`, dont il appelle le passage). » **La variante écrite dans le
   brouillon** (le passage en premier nœud du graphe du pas et de celui de l'image, l'état passant de
   l'un à l'autre par possession) **est retirée** : elle est pire (§11) ; le seul repli, si le saut de lot
   coûte trop (le scénario « touche de l'application » de `bench/latence` le dira), est un départ chaîné
   du lot de pas ou d'image à la fin du lot de routage, sans repasser par le conducteur, si
   l'ordonnanceur l'offre.

**`commandes.md`** (`VALIDÉ`) :

31. **Les commandes `ui.*` sont jouées par l'étape d'interface** (M4 de la lecture finale), texte à
   reprendre tel quel : « Une commande du domaine `ui` est acceptée par le registre (droits, classe,
   confirmation, relevé) puis **remise à l'étape d'interface**, par la file de son monde d'interface,
   qui la joue à sa sous-étape 1, dans l'ordre d'arrivée ; aucune ne s'applique à une frontière de piste
   ni au lot de service, sauf `ui.root.open` et `ui.root.close`, jouées au point de service hors de
   l'image (elles créent une racine, ou la marquent « à fermer »), dont l'effet sur le focus et sur
   l'état « bloquée » d'une racine est posé par l'étape suivante et publié avec elle ; une racine marquée
   n'est fermée par l'étape suivante qu'après la lecture de sa boîte, et ses tables sont rendues au point
   de service qui suit (`interface-de-jeu.md` §3.7). **Sa
   phase déclarée est `ui_stage`**, un lieu d'application qui s'ajoute à `immediate`, `frame_boundary`
   et `background` (§5) : la commande est appliquée par l'étape d'interface de la prochaine image.
   **Toute commande `ui.*` demande une image de sa racine** (de toutes les racines, pour une commande
   qui n'en nomme aucune) : au repos, l'étape ne tourne qu'à une image demandée, et sans cela la
   commande attendrait. **Son aller-retour** n'est plus celui d'une commande `frame_boundary` (au plus
   un pas de la piste plus 500 µs au p99, 8,8 ms au défaut de 120 pas par seconde) : il va jusqu'à la
   prochaine étape d'interface, au plus une période de l'écran plus le temps jusqu'à la sous-étape 1
   (environ 17 ms à 60 Hz) ; `ui.root.open` et `ui.root.close` gardent celui du point de service ; ce
   changement d'une promesse validée est validé par le mainteneur à la porte de `interface-de-jeu.md`
   (DEC-264). Essais `ui_command_plays_at_ui_stage_substep_1`, `ui_command_requests_an_image`,
   `ui_command_round_trip_within_one_screen_period`, `root_open_changes_hand_at_next_stage`. »

**`presentation.md`**, suite :

32. **Le protocole de C-7 avec l'interface installée** (M4 de la conformité DEC-279), texte à reprendre
   tel quel au §12, pas 2 du protocole de `bench/latence` : « Quand l'exemple installe le module `ui`
   (`interface-de-jeu.md`), la scène se joue deux fois, chacune au seuil de C-7 : **la caméra tenant
   la capture du pointeur** (sa vue `input_owner = game`, souris capturée), et **au curseur libre**, le
   pointeur sur une partie de la vue sans élément de l'interface, aucune autre entrée pendant la
   série, **l'interface de la fenêtre immobile** (aucune mise en page qui change pendant la série) ;
   publiés à côté, sans seuil : le curseur libre avec une touche tenue (la relecture d'avant l'envoi
   désarmée jusqu'au passage suivant), le curseur libre avec une interface qui bouge à chaque image (une
   barre animée : la relecture désarmée à chaque image) et la caméra capturée derrière un raccourci qui
   peut retirer la capture et finalement la garde (arrêtée jusqu'à la publication de l'étape, puis
   rattrapée), avec les comptes `route.free_rereads`, `route.free_rereads_disarmed` et
   `route.capture_suspended_then_kept`. Sans le module `ui`, le protocole est
   inchangé. La série A injecte par `input.event.simulate`, qui suit le chemin de la souris réelle sous
   capture comme au curseur libre (`interface-de-jeu.md` §3.7). » Ce n'est pas un retrait : le
   protocole gagne deux cas, et le seuil de C-7 vaut pour la caméra capturée et pour le curseur libre ;
   `presentation.md` 14.18 le dit.

### 13.6 Ce qu'il faudrait verser à la spec `interface-en-jeu.md`

Le source d'Unreal n'a pas été relu pour ce design : chaque point ci-dessous a été conçu sur l'état
de l'art, et la spec devrait le lire pour confirmer qu'on fait mieux (sa §15 les liste comme non lus).
À confier à un lecteur de spec :

1. **La saisie de texte et la méthode de saisie** : comment la composition arrive aux champs, sur quel
   fil, avec quel coût, et ce qui bloque l'image.
2. **Le presse-papiers et le curseur** : appels synchrones ou non ; formes de curseur ; curseur logiciel
   ou du système.
3. **Le mode d'entrée** (interface seule, jeu, mixte), la capture et le verrou de la souris, le focus
   clavier, la molette : leur règle et leur coût par image.
4. **Les menus et fenêtres surgissantes** : **lus pour l'éditeur** le 2026-11-30 (`editeur.md` §17.4,
   §17.5) ; reste, pour `interface-en-jeu.md`, ce que fait l'interface d'un jeu (couche de la fenêtre,
   jeu en plein écran, réalité virtuelle) et ce que cela coûte par image.
5. **Le glisser-déposer** : **lu pour l'éditeur** (`editeur.md` §17.6) ; reste le glisser dans
   l'interface d'un jeu.
6. **Les arbres et tableaux** : vues en liste, recyclage, hauteurs variables, coût d'une régénération
   (CL-15 le décrit en surface).
7. **Les styles et thèmes** : comment une couleur arrive au dessin, et ce qu'un changement de thème
   refait.
8. **Le texte bidirectionnel et les écritures complexes** : la mise en forme, le cache, la coupe des
   lignes.
9. **L'accessibilité** : ce qui est exposé aux lecteurs d'écran, quand l'arbre se construit, ce qu'il
   coûte sans client.
10. Les **manques annoncés** de sa §15 : vocabulaire des contraintes de mise en page ; primitives
    visuelles (coins, ombres, dégradés, anticrénelage, HDR) ; animations d'interface ; interface dans
    le monde et ses entrées.
11. Les `[à vérifier]` de sa §15 qui pèsent sur la comparaison du banc `bench/cmp-interface` : l'état
    par défaut de l'invalidation globale dans les modèles de projet, et le réglage au mieux à poser dans
    la fiche du banc.

### 13.7 Ce qui n'a pas pu être vérifié

- **Le routage (DEC-279), reprise sur la conformité DEC-279** : que la frontière tire le déplacement
  d'un pas des sommes et non des enregistrements (`presentation.md` §3.10 ; sinon le mouvement déjà
  sommé sous capture compte comme une arrivée, et le gain « aucun lot pendant une partie à la souris
  capturée » tombe, sans rien d'autre) ; qu'un seul lot d'image soit en vol à la fois par étage de
  sortie et qu'un seul étage porte l'étape d'interface (`frame.md` §3.6, §3.17 ; sinon le texte dit
  déjà ce que fait le conducteur) ; que les touches, les boutons, le mouvement relatif et la molette
  d'une souris et d'un clavier viennent bien du même fil sur chaque plateforme de bureau, comme la table
  de `presentation.md` §3.9 l'écrit (sous macOS, les rappels de GameController et les événements de
  winit sur le fil principal) : **une règle imposée au lot `entrees-L4`** (les gestionnaires du clavier
  et de la souris de GameController sur la même file), qui la vérifie ; si elle ne tient pas, le reste
  (1) du §3.7 vaut aussi pour le clavier réel, à sa taille, compté de même (n2) ; le délai de lecture
  de gilrs sous Linux (lot `entrees-L3`) ; le temps s que met l'étape à publier sa main et g sa
  géométrie, le coût du saut de lot au-delà du réveil du conducteur, celui du passage, et la durée de la
  caméra arrêtée derrière un raccourci qui garde finalement la capture : rien n'est mesuré ; la place
  de l'étape d'une racine `offscreen` d'un hôte sans fenêtre dans les lots de `frame.md`, que le lot
  d'étape sans image suppose (demande 30 (d)) : à relire avec `frame.md` au lot qui la porte.
- Les chaînes complètes de dépendances d'`accesskit_winit` (sous Linux surtout), d'`arboard`, de
  `fluent-bundle` : non résolues, rien n'est téléchargé ; `cargo deny` au départ des lots.
- La dernière version de `fluent-bundle` ; la licence de `wl-clipboard-rs` et de `x11rb`.
- Les fils propres d'`arboard` sous X11 et d'`accesskit_unix`.
- Le dépôt de fichiers sous Wayland dans winit 0.30 ; les positions pendant un survol de fichier venu du
  système.
- Les propriétés d'accessibilité de l'éditeur de texte de Parley 0.13 (l'étude dit que Parley a ajouté
  les propriétés de texte d'AccessKit en 2026 ; la page de l'éditeur lue ne les montre pas).
- L'absence d'`unsafe` dans le chemin de Taffy employé.
- La valeur de « vitesse du zoom à la molette » de l'éditeur web (charte règle 10), et l'éditeur web
  lui-même, pas relu pour ce design (T3D-11 : sa mise à jour est la première étape du chantier).
- Le brevet Loop-Blinn (non employé) ; aucune recherche d'antériorité sur la navigation spatiale, la
  découpe arrondie dans le shader, les tuiles (étude §11).
- Tout ce que la couche du système doit vérifier pour DEC-275 : la liste est celle de `presentation.md`
  14.14 ; ce design ne le tranche pas.
- Si `arboard` 3.7.0 sait écrire un format propre à une application (défaut retenu de la question 16 ;
  `presentation.md` 14.14 le dit aussi).
- (Levé à la passe courte, m4 : `presentation.md` 14.1 déclare `CloseCause::Reclaimed`, la cause de
  reprise d'une fenêtre de la réserve, dans `RaisedClosed`.)
- Le défaut `ui.alert.arm_delay_ms` (1 000 ms) : choisi par raisonnement, non mesuré ni comparé ;
  à juger par le mainteneur.
- La barre de titre que winit 0.30.13 dessine sous GNOME et Wayland ; qu'une version de Windows 11 de
  2026 assombrisse d'elle-même la barre de menus de Win32 ; le menu du système d'iPadOS.
- La correction de la vision des couleurs sur les teintes de la charte (à juger à l'écran). Le numéro
  de la ligne directrice de Microsoft sur le mouvement est vérifié : XAG 117, « Visual distractions and
  motion settings » (Microsoft Learn, consultée le 2026-11-30).
- Le poids des polices Noto par écriture (question 9), donné en ordre de grandeur.

### 13.8 Ce que la conformité du 2026-11-30 a trouvé (seconde passe, 2026-11-30)

La relecture de conformité du premier brouillon (1 bloquant, 18 majeurs, 21 mineurs) a été vérifiée
point par point sur le texte, sur les designs cités (lus sur `develop`) et sur le code de l'aperçu.
Tous les constats sont justes ; aucun n'est écarté. Ce qui a changé, et où :

| Constat | Correction | Où |
|---------|------------|----|
| B1 actions sans commande | `ui.root.open`, `ui.root.close` (cible hors écran), `ui.root.set` et `ui.root.reset` (zone sûre, échelle, direction, langue…), `ui.animation.list`, `.play`, `.stop` (et les animations déclarées en données), `ui.hit.get` ; plus `ui.file_dialog.open` et `ui.image.*` ; essai `ui_actions_have_commands` | §9, §3.10, §4 |
| M3 la demande 1 change `presentation.md` | (remplacé par DEC-279) la porte **décide avant l'écriture**, le producteur écrit lui-même ; rien n'est réécrit ; file d'injection et anneau de texte de l'interface ; un relâché suit son appui ; ce que garde le rejeu ; table des garanties tenues ; la course bornée et comptée, déclarée | §3.7, §5, §13.1, §13.5 (demande 1), §11 |
| M4 les clics et glissés passaient au jeu | sommes et boutons tenus **du jeu** dans `InputStateBoard`, lus par le jeu ; essais `ui_drag_does_not_move_game_camera`, `hud_press_is_not_a_game_press` | §3.7, demande 1 |
| M5 les mouvements sur un même élément | `Interaction.moves` (`none`, `over`, `captured`), `input_owner` d'une vue 3D (`ui` ou `game`) | §3.2, §3.7, §4 |
| M1 « une seule écriture » mal imposée | liste fermée des rôles en un fichier ; `Leaf` permis dans deux crates seulement ; `game.*` refusé au moteur ; primitives sans intention ; composé sans pointeur brut ; `ui_debug` interdit à l'éditeur ; traits de surface en données ; un essai par voie ; résumé ramené à ce que le code impose | §3.5, §4, résumé |
| M2 dépendances vers le haut | les contrats sont déclarés en couche 2 (`InputGate` dans `t3dd_input`, remplacé par DEC-279 par `InputRouter`, `FinalComposeList` dans `t3dd_present`, `NativeMenuRows` et `FileDialogRequest` dans `t3dd_platform`) | §3.21 (neuf), §3.1, §4, demandes 1, 5, 8, 23, 24 |
| M6 partage entre fils | instantané par cellule sous numéro de séquence ; cache de formes écrit par la seule sous-étape 5, lu par emprunt partagé ; tampons de tracé déplacés ; peinture par tranches disjointes | §3.22 (neuf), §5, §6 |
| M7 les listes et leurs changements | `RowChange`, remis par le composant quand son alimentation émet | §3.15.1, §4 |
| M9 boîtes de fichiers | boîtes du système par un pont de `presentation.md` (demande 24), commande `ui.file_dialog.open`, choix dans le projet resté dessiné ; G2 et G3 corrigés | §3.15, §3.15.7 (neuf), §3.19, §10, §11 |
| M8 échelle et accessibilité | règle d'échelle d'une racine selon sa taille, avec arrondi pour la netteté ; `ui_access.*` déclarés avec défauts et bornes ; vision des couleurs appliquée à la palette | §3.2, §3.17, §9 |
| M10 table de l'aperçu | refaite sur `apercu/premiere-fenetre` à `ef428199` (qui contient `apercu/texte` à `dfc3c7a9`) : `sysmenu.rs`, `labels.rs`, `shell.rs`, `ui.rs`, `drop.rs`, `pointer.rs`, la fenêtre de réglages et tous les composants ; `muda` repris de l'aperçu | §3.16, §10 |
| M11 le chiffre de 13 ms | dit relevé du journal, pas un banc ; « la cause » devenue une hypothèse | §1, §3.16, résumé |
| M12 écarts non déclarés | lecture de la spec non faite, `vello_cpu`, fichiers partagés entre lots (et la course, la possession par fenêtre, le budget de mise en page, les gestes, le presse-papiers) | §13.1 |
| M13 techniques | T-EDI-1 à 5, 7, 8, 11, 15, 18, 19, T-RND-21, T-RND-29, T-PHY-16, T-EFX-23 ; T-UI-6 en écart | §8 |
| M14 images en P4 | `ImageRef`, `UiImages`, le raccord par `ImageRef::Asset` | §3.10, §4 |
| M15 lots qui se chevauchent | table fixe des sous-étapes et points d'accroche dans `stage.rs`, remplis par chaque lot depuis ses fichiers ; exception d'une ligne déclarée ; `ui-ecrans-moteur` sans dépendance de code | §14, §13.1 |
| M16 questions | douze questions, rangées, en mots simples, une phrase sur ce que chacune change ; téléchargements, barre de Windows, lecture de la spec ajoutées ; « votre consigne » ramené à la lecture de DEC-272 ; option interdite par DEC-265 retirée ; question de GNOME refaite sans la prémisse de GTK | §13.4, résumé |
| M17 Xbox | une colonne par plateforme | §3.19 |
| M18 gestes venus du moteur étudié | signalés à la porte (question 6) | §3.16, §13.1 |
| Mineurs 1 à 21 | noms de réglages accordés ; valeurs de la charte déclarées (écarts, icônes, barres sur la vue, courbe) ; `ui.capture` en `persist` avec un fichier ; noms de capacité de `presentation.md` ; le geste de `commandes.md` cité ; T3D-6 et DEC-081 signalés ; mise en page hors budget (demande 25 à `frame.md`) ; retour de la couche vivante sans image ; survol sans effet sans image ; première ouverture comptée ; `gate_allocates_nothing` (remplacé par DEC-279 : `routing_allocates_nothing`) ; INV-5 et INV-10 ; noms de styles de texte à nous ; rangée d'édition du menu selon le focus ; Fluent dû en P3b ; poids des polices chiffré ; résumé ; GNOME sous Wayland ; chemin `copy` ; seuil de C-11 ; source des exigences | passim |

**Complément du même jour** (demandé par l'architecte de `commandes.md`) : la colonne
« Destructrice ? » du §9 est accordée à `commandes.md` amendement 43 (points 60, 62, 67, 69) et à
DEC-270 et DEC-274 ; fermer un écran ou une racine garde ses brouillons (DEC-270 : garder coûte peu) ;
la marque « ne peut pas être annulée » se montre avant d'agir, sur le contrôle (§3.5).

### 13.9 Ce que la troisième passe a changé (2026-11-30)

Après la seconde conformité (2 bloquants, 6 majeurs, 13 mineurs ;
`.claude/worktrees/comptes-rendus/conformite/interface-de-jeu-conformite-2-2026-11-30.md`), après DEC-275
et la spec éditeur §17. Aucun constat écarté ; aucune promesse retirée sans question (le glisser simulé
entre fenêtres reste le repli ; la seule perte, la touche de la course, est la question 13).

| Constat | Correction | Où |
|---------|------------|----|
| N1 une IA peut approuver à la place d'une personne | l'origine d'une entrée (`Person` ou `Session`), posée par le producteur ; une commande jouée par l'interface garde la session et les droits de l'origine ; l'accord d'une perte de travail n'accepte que `Person` (alerte du système, élément `person_only`) ; la réponse d'une boîte de fichiers garde l'auteur de qui l'a ouverte ; table par chemin ; demande 19 complétée | §3.7, §3.5, §3.15.5, §3.15.7, §3.17, §9, §13.5 |
| N2 DEC-275 | chaque objet classé dans une ligne de DEC-275 ; une forme unique de ce qui s'ouvre (`RaisedSpec`, `RaisedAsk`), deux hôtes (`system` pour l'éditeur, `layer` pour un jeu), une règle par racine ; la réserve de fenêtres ; plus de voile ni de pile dessinée dans l'éditeur ; l'en-tête à nous sur chaque fenêtre, ses zones servies au système ; le glisser-déposer du système ; demandes 26 et 27 à `presentation.md` ; spec éditeur §17 reprise (EX-15 à EX-26, Q-16 à Q-25, EDT-F18 à F32) | résumé, §1, §2, §3.2, §3.15.4 à §3.15.7, §3.16, §3.19, §3.21, §4, §5, §6, §7, §8, §9, §10, §11, §12, §13, §14 |
| N3 la septième voie de « une seule écriture » | `tools/ui-leaf-crates.txt` à trois colonnes, ne change que par un amendement validé, écrit par l'agent qui conduit ; genre `game.*` refusé dans un panneau de l'éditeur ; raccourcis locaux refusés sur un genre primitif ; trois essais | §3.5, §14 |
| N4 la touche perdue | écrite comme le retrait d'une promesse de `presentation.md` ; question 13 ; la perte écrite dans la demande 1 ; scénario de banc | §3.7, §13.1, §13.4, §13.5, §12 |
| N5 les lots du côté producteur | lots de `presentation.md` proposés et nommés dans les demandes (`entrees-porte`, `fenetre-accessibilite`, `fenetre-menu-natif`, `fenetre-boites-fichiers`, `fenetre-surfaces`, `fenetre-alertes-notifications`, `fenetre-glisser-systeme`, `fenetre-en-tete`) ; nos lots en dépendent ; `ui-surcouches` coupé en `ui-surfaces` et `ui-surfaces-systeme`, `ui-en-tete` neuf | §13.5, §14 |
| N6 un fait non établi sur DEC-272 | « lecture de l'agent qui conduit (DEC-272), à confirmer » partout | résumé, §1, §3.15.6 |
| N7 la question 3 | recommandation : garder la barre claire ; l'exception à la règle sur le code non vérifié et le vrai risque dits | §13.4 |
| N8 le fil et la licence des boîtes de fichiers | la chaîne exacte de `rfd` 0.18.0 (aucune crate D-Bus, `libdbus-1` du système chargée au lancement, précédent de `libudev`) ; le fil de Windows inscrit | §3.15.7, §10, §13.1, demande 24 |
| mineurs 1 à 3 | ordres de mémoire de Boehm écrits ; numéro de génération de la grille ; numéro du bloc des prises ; essai sur ARM | §3.22 |
| mineur 4 | arbre équilibré de blocs de hauteurs (O(k + log n) à l'insertion) | §3.15.1, réglage `ui.rows.block` |
| mineur 5 | boutons tenus de l'interface ; un relâché après `Both` va aux deux | §3.7, demande 1 |
| mineur 6 | `t3dd_present` dans les dépendances de `t3dd_ui` | §3.1 |
| mineur 7 | la possession par fenêtre : précédent de `WindowKeepAlive` cité, aucune question | §13.1 |
| mineur 8 | le remplacement de `vello_cpu` dit dans le résumé | résumé |
| mineur 9 | renvoi à la question 5 | §1, §3.5 |
| mineurs 10 et 11 | « Unreal » nommé ; « par épaisseur de lettre (normale, grasse) » | §13.4, §3.16, §13.1 |
| mineur 12 | `ui.metric.*.title_bar` gardé : hauteur de notre en-tête sur toutes les fenêtres | §3.15.6, §9 |
| mineur 13 | le mot de position du pointeur : `InputStateBoard::pointer_at`, dans `t3dd_input`, un écrivain (le fil principal) (remplacé par DEC-279 : le passage lit la position dans l'ordre de la fusion) | §3.7, §3.21, demande 1 |
| §3 du rapport : la barrière du cache de formes | dite : une barrière commune à toutes les racines entre les sous-étapes 5 et 6 | §3.22 |
| §5 du rapport : les questions | toutes relues ; 3, 6, 9, 10, 11, 12 réécrites ; 13 à 18 ajoutées ; ce qui relève de la couche du système renvoyé à `presentation.md` | §13.4, résumé |

### 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30)

Après la troisième conformité (1 bloquant, 8 majeurs, 14 mineurs ;
`.claude/worktrees/comptes-rendus/conformite/interface-de-jeu-conformite-3-2026-11-30.md`) et
`presentation.md` amendement 14 (commit `cc467214`, point 14.16 : un seul propriétaire par chose ; ses
dix points pour l'interface appliqués tels quels). Aucune promesse retirée sans être dite : ce qui
passe à `presentation.md` y est tenu.

| Constat ou point | Correction | Où |
|------------------|------------|----|
| B1 deux chemins vers les droits d'une personne | l'action d'un avis joue sous la session qui l'a posé ; toute réponse écrite par une commande porte `Session` ; aucune commande ne répond une alerte ; chaque chemin rejoué ; essais `notice_action_keeps_poster_session`, `command_written_answer_is_session` | §3.7 (trois règles, table), §3.15.5, §4, §9, demande 1 |
| accord (1) les noms | types de `presentation.md` 14.1, déclarés dans `t3dd_platform` ; l'interface n'en déclare aucun | §3.21, §4 |
| accord (2) les commandes | `ui.alert.answer`, `ui.alert.list`, `ui.file_dialog.open` retirées ; `ui.raised.*`, `ui.menu.open`, `ui.notice.*` appellent `system_ui.*` | §9, §3.15.5, §3.15.7 |
| accord (3) les réglages | `ui.raised.pool`, `.pool_keep_ms` retirés ; `ui.raised.max_work_share_permille` à 1 000 ‰ avec la raison de `presentation.md` (le chiffre d'Unreal retiré) ; `ui.tooltip.host` seul réglage des bulles ; `ui.alert.arm_delay_ms` neuf (1 000 ms) | §9 « Réglages » |
| accord (4) l'en-tête | la carte `WindowPartMap` publiée par l'interface ; `WindowPartSource` et `part_at` retirés ; `SystemMenu` ; `window.button` selon la question 12 de `presentation.md` | §3.15.6, §3.21, §3.22, §5, demande 27, lot `ui-en-tete` |
| accord (5) la réserve et le placement | la réserve de `presentation.md` ; `place_floating` remplacé par `place_raised` | §3.15.5, §4, §6 |
| accord (6) les replis | ouverts par l'interface sur `absent` ; réponse de son dialogue d'origine `Person` sur la même demande ; défaut jamais destructeur ; armement | §3.15.5 |
| accord (7) les affirmations corrigées | Wayland (question 16 de `presentation.md`), la fenêtre clé de macOS, `show_window_menu` sous X11, `ashpd` sans `libdbus-1`, le fil `t3dd-os-dialog` | §3.15.4 à §3.15.7, §3.19, §8, §10, §13.1 |
| accord (8) les lots | ceux de `presentation.md` 14.12 ; `ui-surfaces-systeme` réduit à la part de l'interface | §14 |
| accord (9) les dépendances | la liste unique de `presentation.md` 14.11 ; les cinq qui y manquent demandées (demande 28) | §10, §13.5 |
| accord (10) les questions | 2 fondue dans la 17, 3 et 10 dans la 13 de `presentation.md` ; 14 posée une seule fois, ici | §13.4 |
| M2 le bouton par défaut | « Annuler » par défaut et focalisé ; armement ; `enter_never_approves_loses_work` | §3.7, §3.15.5 |
| M3 zéro allocation sur l'hôte `system` | la racine vit avec sa fenêtre ; rangées dans une réserve ; instantané borné ; « autre taille » dit ; essai rejoué | §3.15.5, §6, §9 |
| M4 la fenêtre clé | la règle de la chaîne dans `CloseRules` ; `click_in_list_keeps_it_open` | §3.15.5, §4, §11 |
| M5 le glisser du système | « Wayland compris » retiré ; la cible par `presentation.md` 14.16 ; le coût de la question 11 corrigé | §3.15.4, §3.19, §13.4 |
| M6 `libdbus-1` | `ashpd` ; `rfd` retiré sous Linux, et ses fils | §3.15.7, §10, §13.1 |
| M7 la demande 23 | « aucune barre de menus » seulement ; les boutons renvoyés à la demande 27 et à la question 12 | §13.5 |
| M8 un seul questionnaire | six questions posées (4, 5, 12, 13, 14, 15) ; 2, 3, 10 fondues ; 1, 6, 7, 8, 11, 16, 17, 18 en défaut retenu ; 9 plus tard ; table en tête | résumé, §13.4 |
| mineurs 1 à 14 | Fenwick du lot `ui-rangees` ; essai de la bulle déplacé à `ui-surfaces` ; `ui-debogage` dépend de `ui-surfaces-systeme` ; liste de DEC-269 ; `show_window_menu` sous X11 ; fils de `rfd` sous Linux (tombés avec M6) ; barres posées sur la vue 3D classées ; le résumé dit la limite de l'accessibilité du système ; le rejeu sous la session qui le lance ; le partage du clavier dans le champ qui propose (`Shares`) ; `ui.raised.pool` retiré ; question 2 et ce que tirent les bibliothèques ; mots des questions 1, 9, 11, 13 ; les services de texte du système ; l'hôte `system` refusé dans un jeu sans `system_ui` | passim |
| **Passe courte du 2026-11-30**, après la conformité ciblée des deux designs (`interface-et-presentation-14-conformite-ciblee-2026-11-30.md`), faite dans les deux fichiers pour qu'ils restent accordés | **MA** : la carte de l'en-tête n'alloue plus à chaque publication (l'écrivain `WindowPartWriter` recycle `system_ui.header.map_slots` cartes ; publication différée et comptée si toutes sont lues ; `ui_stage_allocates_nothing` joué pendant un redimensionnement) ; **MP1** : accord sur la demande 1 (texte versé et lot complété par `presentation.md`, `fenetre-L1` ajouté) ; **MP2 / m6** : le glisser-déposer de la question 11 devient « sous condition » (winit 0.31 en Rust sûr s'il est publié au départ du lot, sinon FW16 et FA10 décidées alors avec leur dossier) ; **m1** : ce qui protège d'un clic en route sur la feuille de macOS, et la limite ; **m2** : la réponse du dialogue de repli par `FallbackAnswerPort::answer`, origine recopiée de l'événement, identifiant de la demande, essai `fallback_answer_copies_event_origin` ; **m3** : l'avis de fin d'une tâche lancée par une session joue sous elle ; **m4** : `CloseCause::Reclaimed` écrit, la demande et le « non vérifié » retirés ; **m5** : la question 14, option 2, dit son coût en code non vérifié, la bulle de Windows (un titre et quelques lignes) et renvoie Linux à la question 19 de `presentation.md` ; **m7** : mots des questions 5, 12, 13, 15 ; une alerte `person_only` jamais par `zenity` (m-P1 de la couche) | §3.7, §3.15.4, §3.15.5, §3.22, §4, §13.4, §13.5, §13.7, §14, résumé |
| **Seconde conformité ciblée** (`interface-et-presentation-14-conformite-ciblee-2-2026-11-30.md`) et `editeur.md` §18 corrigée | **B1** : la porte suit elle-même les changements de cible déclarés, entrée par entrée (tables de prises et de transitions, mot de transition, réglages `ui.hit.prise_slots` et `ui.hit.transitions_max`, sept essais) ; l'exception à EX-14 réduite au changement de cible imprévisible, moins bien qu'Unreal dans un seul cas, tranché par le mainteneur (élargi aux deux sens par la seconde lecture, puis remplacé par DEC-279 : plus d'exception à EX-14) ; **M1** textes périmés ; **M2** comptes dans `ui.stats`, essais, seuil ; **M4** le sélecteur de couleur comme Unreal (fenêtre à notre en-tête, non modale, valeur et pas d'annulation à chaque fermeture, EDT-F38 évité) ; **M5** sélection, Échap, validation au clic dehors, icônes directionnelles, nœud accessible par rôle, pointeur commun à la vue, dans le corps ; **M6** F17, F18, F27, F36, F45, EX-19 (verrouillage et capture à concevoir au lot), EX-31 ; **M7** réglages de bulle sans effet dits, `[tooltip]` bloquée ; **M8** demande 29 à `editeur.md` ; m2, m3, m4, m7, m8, m9, m11, m12 ; EDT-F36 à F40, Q-32, Q-33, §18.9 | §3.5, §3.7, §3.8, §3.15.1, §3.15.3, §3.15.5, §9, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14, résumé |
| **Seconde lecture de la seconde conformité ciblée** (même rapport, section « Seconde lecture ») | (tout ce qui suit sur la voie « tout de suite » est retiré par la ligne DEC-279, ci-dessous) **S1** : le reste dit dans ses deux sens (perdue, ou donnée à l'application), moins bien qu'Unreal dans les deux ; réduit par la republication des prises à la fin de la sous-étape 3 ; le sens « application » compté par les traces de la porte (`ui.input_misrouted_to_app`, `ui.hit.app_trace_slots`) ; les deux voies et leur prix écrits pour le mainteneur ; **S2** : chaque portée publie ses transitions ; **S3** : la couverture par le numéro d'ordre, la place des champs du mot de transition, l'ordre des deux fils imposé dans l'essai ; **S4** : §3.22 (tables, prise d'arrivée dans la grille, mot à plusieurs écrivains, traces), le numéro de prise dans l'enregistrement (demande 1) ; **S5** : chaque essai dans la ligne de son lot ; EX-19 (la ligne du rapport) ; n1 à n7 ; « l'application » pour ce que l'on fabrique, dans les sections touchées | résumé, §3.7, §3.15.5, §3.22, §5, §9, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14 |
| **DEC-279, la réponse du mainteneur (« comme Unreal »), et la lecture finale** (`interface-et-presentation-14-conformite-ciblee-3-2026-11-30.md`) | la voie (b) : chaque entrée livrée une par une, dans l'ordre, à ce qui a la main à cet instant, décidé par l'interface ; le passage de routage dans un lot court avant chaque pas et chaque image (demande 30 à `frame.md`) ; l'attente derrière une entrée dont l'effet ne se connaît qu'à l'étape ; les demandes de main publiées une fois par étape ; la capture du pointeur par l'application et les sommes capturées (C-7 tenu) ; EX-14 tenue sans exception ; l'exception à EX-11 dite à sa vraie taille ; la mécanique de la voie (a) retirée (prises et transitions publiées pour les producteurs, mot de transition, traces, republication en fin de sous-étape 3, `ui.hit.prise_slots`, `ui.hit.transitions_max`, `ui.hit.app_trace_slots`, les comptes `input_misrouted`, `input_misrouted_to_app`, `prise_overflow`, `transition_contended`, `trace_overrun`) ; M1, M2, M3 tombés avec elle ; M4 (demande 31 à `commandes.md`, `ui.root.open`) ; n1, n2, n5 (les réglages de l'anneau routé), n9 versés ; n3, n4, n6, n7, n8 sans objet | résumé, §3.7, §3.22, §5, §6, §7, §9, §11, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14 |
| **Conformité DEC-279** (`interface-et-presentation-14-conformite-dec-279-2026-11-30.md` : 3 bloquants, 8 majeurs, 10 mineurs), reprise par un second architecte | **B1** : la borne de l'image (`image_started`, `hand_published`), aucun passage ne route pendant que l'étape peut changer la main ce qui est arrivé après le début de son image ; **B2** : l'anneau routé plein versé dans les sommes, jamais d'arrêt ; **B3** : « reste à router », relance à chaque publication, toute entrée qui fait attendre demande une image, la question de choix par la boîte et sa réponse par une place gardée, `routed_until` pour les minuteries ; **M1** : l'entrée qui active, déclarée par rôle (`changes_hand`, `activates_on`, `may_refuse_close`, `hand_neutral`), dix familles ; **M2** : le prix à la formule (de s à T + s + w, environ une image et demie au pire), la caméra suspendue, l'image retardée de w, le repos ; **M3** : la capture retirée à l'arrivée de la touche par son producteur, ou par l'étape à l'instant, la molette, le reste des deux fils à sa taille ; la seconde chose à trancher retirée ; **M4** : la caméra au curseur libre par relevés prouvés, demande 32 à `presentation.md` ; **M5** : écrivains des sommes, « un mouvement marqué va toujours à l'application » ; **M6** : les promesses de `frame.md` et `commandes.md` dites et mises dans la liste du mainteneur, la variante retirée ; **M7** : `entrees-porte` avant le lot de `frame.md` ; **M8** : `input.routed_full`, `route.read_retries_out` ; m1 à m10 ; et, pour réduire le prix sans rouvrir de reste : la main publiée au départ de l'étape ou après sa sous-étape 3, les entrées qui ne comptent pas et la zone calme | résumé, §3.7, §3.21, §3.22, §4, §5, §6, §7, §9, §11, §12, §13.1, §13.3, §13.5, §13.11, §14 |
| **Seconde lecture de la conformité DEC-279** (même rapport, section « Seconde lecture » : 0 bloquant, 6 majeurs, 8 mineurs), reprise par un troisième architecte | **S1** : un passage ne route rien du tout tant que la main de l'étape lancée n'est pas publiée, aucun lot de routage entre la borne et le lancement, rejoué ; **S2** : la boîte lue jusqu'à la marque du départ (`inbox_mark`), un passage arrêté ne reprend que sur la publication qui répond à son arrêt (`route.relaunch_before_answer`), rejoué ; **S3** : les deux restes à leur taille (la manette en repli sous Windows, environ 8 ms ; la table pleine, fermée du côté sûr), la source juste (spec `presentation-et-latence.md` §4.1), l'injection sans équivalent ; **S4** : la marque `keeps_capture`, contrôlée à l'enregistrement, seuls les raccourcis qui peuvent retirer la capture la suspendent, le reste dit moins bien qu'Unreal (`route.capture_suspended_then_kept`) ; **S5** : g et le clic qui attend la mise en page au prix (vii), l'interface immobile dans la demande 32, l'interface qui bouge dite, le pointeur capturé ou pris qui n'attend pas ; **S6** : le lot d'étape sans image (demande 30 (d), `route.stage_only_lots`), la pause, l'arrêt du moteur, le retrait du module ; **n1** à **n8** : la relecture fausse au plus une image, la règle imposée à `entrees-L4`, le `[à vérifier]` dans le texte du mainteneur, la liste de 14.18, le résumé, la phase `ui_stage`, l'historique marqué, la source juste ; la table des cas tenue à jour | résumé, §3.7, §3.22, §4, §5, §9, §11, §12, §13.1, §13.5, §13.7, §13.11, ce tableau |
| **Troisième lecture de la conformité DEC-279** (même rapport, section « Troisième lecture » : 0 bloquant, 6 majeurs, 13 mineurs), reprise par un quatrième architecte | **T1** : un réveil de l'étape reçu pendant un lot de routage est retenu et lance un lot à sa fin, sans condition d'arrivée ; jamais de relance sur le seul « reste à router » ; rejoué ; **T2** : l'état de l'étape est une seule entrée possédée, le lot d'étape sans image ne part jamais pendant un lot qui porte l'étape, la borne posée en la tenant (ce qui retire la règle à part des « deux images en vol ») ; rejoué ; **T3** : `hand_neutral` accepté seulement sur la liste des commandes neutres que tient le module `ui`, refus `ui.shortcut_neutral_mark_refused` ; le seul reste, un module dont le code ment, dit ; **T4** : le routeur retiré à l'arrêt du module `ui`, quelle qu'en soit la cause, et où vont les entrées ; **T5** : la manette, une image en pause, le programme et son heure passée, partout ; **T6** : la souris soumise au mainteneur, (a) recommandée, (b) dite avec son prix et ce qu'elle change ; **t1** : chaque essai neuf a sa faute ; **t2** : « ne peut lancer aucune image », et ce que l'étape sans image a sali se peint après ; **t3** : un seul nœud pose les mots de l'étape après toutes les racines ; **t4** : la file commune, demande acceptée en `presentation.md` 14.16 (5) ; **t5** : `ui.root.close` marque, l'étape ferme après la lecture de la boîte ; **t6** : la table des accords tient chaque accord possible (2 Kio), le réglage `ui.route.capture_break_chords`, le compte `route.capture_break_overflow` et leur essai retirés ; **t7** à **t9** : les listes du mainteneur complètes ; **t10** : s + w à T + s + w ; **t11** : une seule liste des restes ; **t12** : le protocole de la relance dans la demande 1 ; **t13** : la réserve de la file commune dans le résumé | résumé, §3.7, §3.22, §4, §6, §9, §13.1, §13.5 (demandes 1, 30, 31), §13.11, §14, ce tableau |
| **Quatrième lecture de la conformité DEC-279** (même rapport, section « Quatrième lecture » : propre, 0 majeur, 5 mineurs), reprise par l'architecte, brouillon | **q1** : le clic qui attend la mise en page n'est plus dit moins bien qu'Unreal (il le lit à l'image suivante, sur la même grille ; ici il part plus tôt) ; **q2** : la voie écartée s'appelle « tout de suite », (a) et (b) ne nomment plus que la question de la souris ; **q3** : le résumé dit le coût de la voie (b), le travail de l'interface sans image (`frame.md`) et `ui_stage` (`commandes.md`) ; **q4** : au retrait du routeur, ce que la boîte tenait est compté (`input.router_removed_dropped`, `InputRouter::left_in_box`) et chaque lecture par différence repart des sommes d'origine du moment (essais `router_removed_counts_what_the_box_held`, `router_removed_camera_does_not_jump`) ; **q5** : les modificateurs tenus connus du producteur, `[à vérifier au lot entrees-L4]`, et le repli d'un accord sans bit (`route.capture_break_fallback`, essai `pad_chord_suspends_on_the_safe_side`) ; aucune promesse retirée | résumé, §3.7, §9 (`ui.stats`), §13.5 (demande 1), §13.11, ce tableau |
| **Cinquième lecture de la conformité DEC-279** (même rapport, section « Cinquième lecture » : 2 majeurs, 3 mineurs), reprise par l'architecte, brouillon | **M1** : le repli « modificateurs inconnus » dit à sa vraie taille (une touche seule d'un raccourci qui rend la souris arrête la caméra à chaque appui, compté) dans le résumé, au §3.7, dans la table des cas et au §13.11 (1) ; **M2** : `router_removed_counts_what_the_box_held` et `router_removed_camera_does_not_jump` dans la liste des essais de la demande 1, `pad_chord_suspends_on_the_safe_side` à la ligne du lot `ui-entrees` ; **m1** : les points du prix au §13.11 (1) en tirets, (a) et (b) ne nomment plus que la souris ; **m2** : au retrait du routeur, chaque lecture par différence retire de son départ ce que les sommes de l'application et les sommes capturées ont reçu depuis sa dernière lecture ; **m3** : « chaque accord d'une touche et de modificateurs », « le seul cas où un accord hors de la table arrête la caméra », `ui.stats` compte les deux replis ; aucune promesse retirée | résumé, §3.7, §4 (croquis), §9 (`ui.stats`), §13.5 (demande 1), §13.11, §14, ce tableau |

### 13.11 Les réponses du mainteneur (DEC-276, DEC-277) et la lecture d'Unreal (spec `interface-en-jeu.md` §17, `editeur.md` §18), versées le 2026-11-30

**Les réponses** (DEC-276) : (1) l'éditeur du moteur est dessiné par le processeur (le dessin de
référence, lot `ui-dessin-reference`) en attendant la carte graphique, sans vue 3D d'ici là, ses listes
et dialogues chacun dans une fenêtre du système ; la carte prend la suite sans rien jeter (§3.10,
`ui-dessin-carte`). (2) Les bulles d'aide sont celles du système sous macOS et Windows, les nôtres sous
Linux (§3.15.5, `ui.tooltip.host` ; lot `fenetre-bulles-systeme` de `presentation.md`, ferme, son
dossier `unsafe` à son point 14.18). (3) Nos barres de défilement suivent le réglage de l'ordinateur
(`platform.appearance.scrollbars`, `presentation.md` 14.6 ; lot `ui-rangees`). (4) Les bibliothèques :
oui, lot par lot ; **au départ de chaque lot de ce design qui en tire une** (`ui-mise-en-page` :
`taffy` ; `ui-texte` : `fluent-bundle` et ce qui l'accompagne, `icu_plurals` (`parley` est déjà sur la machine) ;
`ui-accessibilite` : `accesskit`, `accesskit_winit`, `accesskit_unix` ; `ui-entrees` : `arboard`), chacune est contrôlée et **redemandée au mainteneur avant son téléchargement, avec son
nom, sa source et sa taille** : c'est leur premier critère de départ (§14). (5) Les sept sujets sont
lus (spec §17) ; ce qui suit en tient compte. (6) Les lots des fenêtres du système dans le moteur
partent après le premier chantier.

**DEC-277** (en cas de doute sur un comportement, la logique d'Unreal, ce que la personne voit et
obtient, au moins aussi bien ; une règle écrite du mainteneur passe avant) règle les deux questions non
comprises : **13**, dont la voie a ensuite été tranchée par le mainteneur lui-même (**DEC-279**, « comme
Unreal », ci-dessous, (1)), et **5** (les pièces de base dans
un paquet à part, comme chez Unreal, spec Q-15 ; §3.16).

**Les exigences de la spec §17 :**

| Exigence | Ce que ce design en fait |
|----------|--------------------------|
| EX-17 (une touche à la fois, la cible au moment de la touche ; jamais deux fois, jamais à un destinataire disparu) | **tenue, sans exception** (DEC-279) : le passage de routage livre les entrées une par une, dans l'ordre de la fusion, à ce qui a la main à cet instant, la main mise à jour entre deux ; ce que seul un composant peut décider fait attendre les suivantes jusqu'à la publication de l'étape (§3.7, « Une entrée après l'autre ») ; un relâché suit son appui (demande 1) ; **au-delà d'Unreal** : Échap qui ferme une surface donne la lettre suivante au focus rendu au lieu de la perdre, et une entrée que personne ne prend est comptée et lisible (`ui.input_unclaimed`) ; ce qu'une étape change d'elle-même ne prend effet que pour les entrées arrivées après le début de son image (la borne), comme chez Unreal ; la capture se retire à l'arrivée de la touche qui la retire ; le seul reste, l'ordre entre deux fils d'écriture (un accord injecté ou d'une manette pendant que la souris réelle bouge sous capture), est dit au §3.7 à sa taille ; nos menus du système (application, clic droit) laissent la touche suivante au système (DEC-272, DEC-275) |
| EX-18 (au plus une image entre le message du système et sa lecture ; viser aucune) | **le minimum, comme Unreal** : le passage de routage tourne avant chaque image où une entrée est arrivée, et l'étape la lit à cette image : au plus une image ; viser moins demande une étape servie hors de l'image, non conçue ici ; latence publiée par `bench/latence` (le scénario de clic) |
| EX-19 (modes d'entrée, verrouillage, capture ; focus par joueur ; dépassement possible : capture par joueur) | le mode d'une vue (`input_owner`, §3.2, §3.7) et la capture du pointeur par l'application, donnée et retirée par l'interface seule (§3.7) ; **focus et main du clavier et de la manette par joueur local** (la main du moment, tenue par le passage) ; **la capture et le verrouillage du pointeur restent communs à la vue, comme chez Unreal** : le bureau n'a qu'un pointeur par fenêtre, et rien ne gagne à les dédoubler aujourd'hui ; un changement de mode ou de main que le passage connaît prend effet à l'entrée suivante ; un autre, à la publication de l'étape qui le fait, les entrées arrivées après le début de son image, et celles qui suivent une entrée qui l'a causé, attendant cette publication (GUI-F18 : comme Unreal, une demande de l'application prend effet au début de l'image qui la traite) ; la capture retirée par une touche l'est à son arrivée ; « Les quatre règles de verrouillage et les cinq règles de capture du pointeur (EX-19) ne sont pas conçues ici : un amendement de ce design les conçoit (réglages `ui.pointer.lock_rule` et `ui.pointer.capture_rule` déclarés au §9 avec défauts, bornes et raison lue dans la spec §17.1 ; commande `ui.pointer.set` au §9 ; essais), relu en conformité et validé (DEC-233) avant tout code de cette part du lot `ui-entrees` ; le reste du lot n'en dépend pas. » (écart au §13.1) ; lot `ui-entrees` |
| EX-20 (champ de texte complet, au repos sans coût, rien n'écrase une saisie) | `TextDraft` (§3.15.3), lot `ui-saisie-texte` : sélection, annulation propre au champ par différences (une session d'édition, une étape, essai `edit_session_is_one_undo_step`), Échap qui rend toujours la valeur d'avant (d'abord le champ, puis la surface), validation avec sa cause, le texte venu d'ailleurs qui attend la fin de la saisie (§3.15.3), composition sous Windows, macOS et Linux par winit (préédition, demande 2), clavier virtuel (lot `ui-plateforme-saisie-mobile`) ; un champ au repos n'a aucun abonnement ni tick ; un texte venu d'ailleurs pendant une saisie attend sa fin (le brouillon a la main) |
| EX-21 (presse-papiers du système, jamais fatal, type déclaré) | `arboard` (§3.19, `[clipboard]`), texte, image, et notre format déclaré (question 16) ; tout échec rend une erreur dite, jamais un arrêt ; la demande « peut-on coller ? » lit les formats offerts, pas le contenu |
| EX-22 (cent mille lignes au coût des seules visibles ; branche touchée seule ; plages sans parcours ; aucune ligne refaite) | `RowWindow`, `RowSource`, réservoir de rangées recyclées par clé, hauteurs variables par arbre de sommes (lot `ui-rangees`, §3.15.1) ; la sélection est un drapeau « tout » ou une plage, plus des exceptions par clés, stable au tri (sélectionner tout ou une plage ne parcourt rien, §3.15.1) ; un arbre n'est refait que sous la branche changée (`RowChange`) |
| EX-23 (styles nommés, parent, états ; thème à chaud ; dépassement : thèmes hors de l'éditeur, recalcul limité) | **en partie** : §3.9 : jetons par numéro, états qui ne touchent que la peinture (les styles nommés avec parent ne sont pas dans ce design : demandés à `editeur.md` sur les jetons, demande 29), palette réécrite (quelques kilo-octets) sans repeindre aucun élément ; **les thèmes existent aussi dans ce que l'on fabrique avec le moteur** (le même module `ui`, lot `ui-modele` et `ui-dessin-reference`) : au-delà d'Unreal |
| EX-24 (sens du texte et sens de la mise en page séparés ; miroir qui suit la langue) | sens du texte par paragraphe (Parley, §3.8) ; sens de la mise en page, entrée de la racine qui suit la langue par défaut (EX-10, §3.6) ; les icônes directionnelles se retournent par défaut, déclarées « directionnelles » dans le jeu d'icônes ; lots `ui-texte`, `ui-mise-en-page` |
| EX-25 (accessibilité sur les trois bureaux, coût nul sans lecteur, pas de reparcours, une image au plus) | `accesskit` par `accesskit_winit` (§3.17, lot `ui-accessibilite`) : mises à jour par différence (un changement de parent n'envoie que les nœuds touchés) ; coût nul tant qu'aucun lecteur ne s'est annoncé ; les réponses au lecteur viennent de l'arbre déjà remis, sans attendre l'étape ; **Linux par `accesskit_unix` : au-delà d'Unreal**, qui n'y a aucun fournisseur |

**Les défauts GUI-F16 à GUI-F47** (spec §11 et §17), chacun évité, et par quoi : **F16** aucune
entrée mal dirigée ; une entrée que personne ne prend est comptée et lisible (ci-dessus) ; **F17**
**comme Unreal pour l'interface** (l'étape lit sa boîte une fois par image, donc au plus une image,
mesuré par le scénario de clic de `bench/latence`) ; pour l'application, **moins bien que la voie
écartée, et en partie comme Unreal** : une touche attend le passage avant chaque pas, et, derrière une
entrée de l'interface qui fait attendre, jusqu'à une image plus le temps que met l'étape à publier sa
main (au pire environ une image et demie ; l'exception à EX-11 acceptée par DEC-279, §3.7) ; **F18** un
changement de main ou de mode que le passage connaît prend effet à l'entrée suivante ; un autre, à la
publication de l'étape, les entrées arrivées après le début de son image et les entrées causées
attendant (§3.7) ; la capture retirée par une touche l'est à son arrivée ; les touches tenues et leurs
répétitions suivent leur appui ; **F19** l'application ne dépend pas d'un focus : une entrée que l'interface
ne prend pas va à l'anneau routé de l'application ;
**F20** annulation par différences, profondeur en réglage (`ui.edit.undo_depth`, D4) ; **F21** composition sous Linux par
winit (X11 et Wayland), préédition dans le champ ; **F22** une seule voie, positions en octets du texte
partout (demande 2) ; **F23** un collage multiligne dans un champ d'une ligne est dit (`ui.edit.multiline_paste` :
joindre par une espace, ou refuser) ; **F24** clavier virtuel par événement, jamais par sondage (D16) ;
**F25** texte, image et notre format (EX-21) ; **F26** échec rendu, jamais fatal ; **F27** formats lus
sans copier le contenu (D16) `[à vérifier au lot ui-entrees : qu'arboard 3.7 offre la liste des
formats ; sinon, la question « peut-on coller ? » se répond par la dernière lecture gardée, relue
seulement sur l'avis de changement du système, jamais à chaque demande]` ; **F28** sélection par drapeau
« tout » ou plage, plus exceptions par clés (§3.15.1), défilement au coût des lignes visibles (D16) ;
**F29** branche seule refaite, aucun tableau par nœud (D4, D16) ; **F30** rangées recyclées par clé
(D4) ; **F31** la barre de défilement est posée en pixels par l'arbre des sommes de hauteurs, et
l'ancre de défilement reste la première rangée en vue (§3.15.1) : ni saut ni vitesse irrégulière ;
**F32** la sélection dit l'ancre, la dernière et l'ensemble (§3.15.1) ; **F33** « tout » et une plage
posent un drapeau et deux bouts, sans parcours (§3.15.1) ; **F34** palette réécrite, aucun élément repeint (D16) ; **F35** un jeton est un réglage,
abonné : tout changement prévient (§3.4) ; **F36** **pas de styles nommés avec parent dans ce design** : les
éléments nomment des jetons (§3.9), si bien qu'un « style presque le même » ne se copie pas : il ne
change que les jetons qu'il change ; un style nommé avec parent, s'il est demandé (EX-23), est à
`editeur.md` sur ces jetons (demande 29) ; **F37** jetons par numéro, vérifiés à la compilation (D5) ; **F38** un seul jeu de jetons
(la charte) ; **F39** miroir par défaut selon la langue ; **F40** icônes directionnelles retournées par
défaut ; **F41** sens de la mise en page donné à chaque racine, jamais une valeur globale (D2) ; **F42**
`accesskit_unix` ; **F43** réponses au lecteur sans attendre l'étape (D2, D15) ; **F44** chaque rôle de
la liste fermée (§3.5) déclare son nœud accessible : rien n'est oublié, essai par rôle ; **F45** les
écrans dessinés à la main n'existent pas (seuls deux endroits dessinent, §3.5), et l'interface dans le
monde déclare ses nœuds (P6b, §3.14) ; **une exception, dite** : la vue de diagnostic de `ui_debug`
dessine en mode immédiat et n'est pas exposée au lecteur d'écran (un outil de développement, absent
de ce qui est livré ; ses valeurs se lisent par `ui.stats`) ; **F46** une rangée choisie porte le focus du lecteur et le focus
clavier ensemble ; **F47** mises à jour par différence (EX-25). Mesure qui dit en quoi c'est mieux :
`bench/interface-charge` (défilement de 10⁵ rangées, changement de thème) et `bench/latence`.

**Les pièges CL-19 à CL-23** : CL-19 et CL-20, ci-dessus (F16, F28) ; CL-21 (F29) ; CL-22 (F47) ;
CL-23 (F23). **Les questions** : **Q-14** répondue par EX-17 et DEC-277 (la touche va au focus du
moment, décidé par l'interface, DEC-279 ; abandonnée s'il n'y en a pas, mais comptée) ; **Q-15** un paquet à part (DEC-277, ci-dessus) ;
**Q-16** oui : la même liste de base sert l'éditeur et ce que l'on fabrique avec le moteur, avec le
même réservoir de rangées (`ui-rangees`), là où Unreal n'en a une que dans sa couche de jeu.

**La spec `editeur.md` §18** (sept comportements de pièces de base), en court ; chaque exigence est
**portée par les pièces de base** (le paquet de composants, à concevoir par `editeur.md`, sur le
contrat du §3.5 ; ces choix lui sont demandés tels quels, §13.5, demande 29) :
- EX-27 (le point toujours décimal, la virgule selon **les formats régionaux de l'ordinateur**, aucun
  séparateur de milliers, un texte invalide laisse la valeur sans transaction) et EX-28 (expressions
  et affectations, par objet ; tout ce que le calculateur sait lire se tape, la racine comprise) : le
  champ de nombre ; Q-26 : **un réglage** dont le défaut est « les formats régionaux de l'ordinateur »
  (Unreal prend un réglage de son éditeur ; ici le réglage existe aussi, et son défaut suit l'ordinateur,
  règle 4 ; n4 de la seconde lecture), refus à la validation, dit dans le champ ; **EDT-F36 évité** : puissance, racine et reste calculés en double
  précision, comme le reste de l'expression ; **EDT-F40 évité** : en sélection multiple, un texte
  invalide ne réécrit aucune valeur (aucune transaction).
- EX-29 (quitter valide, Échap abandonne, rien si la valeur est la même) : `TextDraft` (§3.15.3) ; un
  appui hors du champ, même sur une zone qui ne prend pas le focus, le valide (§3.7, « Le focus »),
  **comme Unreal** (la moitié « clic » d'EDT-F35 a été retirée de la spec, Q-27 aussi ; l'autre
  moitié, un texte invalide écarté sans message, est évitée : le refus est dit dans le champ, à la
  validation ; n3 de la seconde lecture) ; **EDT-F37 évité** : Échap
  rend **toujours** la valeur d'avant, dans tout champ (§3.15.3).
- EX-30 et **EDT-F33 évité** : la grille de vignettes ; sans sélection, la première flèche choisit la
  première vignette (Q-28).
- EX-31 (la liste déroulante) : §3.15.5 ; **EDT-F39 évité** : un clic sur le bouton d'une liste ouverte
  la ferme sans rien choisir (Q-32 : non, fermer ne choisit pas).
- EX-32 (la capture d'un raccourci) : le composant de raccourci, sur la table des raccourcis ; un
  conflit se cherche dans le contexte de la commande, puis ses parents, puis ses enfants ; Q-33 : on
  sort d'une capture sans changement par la perte du focus ou un appui ailleurs (Échap s'enregistre
  comme une touche), **et un bouton « annuler » visible** pendant la capture, pour qu'une personne au
  clavier seul et un lecteur d'écran aient une sortie.
- EX-34 et **EDT-F34 évité** : la bande d'onglets a un plancher de largeur et une liste des onglets
  cachés, en réglages déclarés par `editeur.md` avec ce composant (Q-29).
- EX-33 (le sélecteur de couleur) : **comme Unreal** (DEC-277 ; DEC-275 dit où il s'ouvre, une fenêtre
  du système à notre contenu, pas quand il se ferme) : une fenêtre de l'éditeur à notre en-tête, non
  modale, qui **reste ouverte quand on clique ailleurs** ; la valeur, ce qu'il devient à chaque façon
  de fermer, et **EDT-F38 évité** sont à sa ligne du §3.15.5 ; Q-30 : Échap y vaut « annuler » ; Q-31 :
  le focus revient au champ qui l'a ouvert.
- **Ce qu'Unreal fait bien (§18.9)** : relu ; ce design ne fait moins bien sur aucun de ces points (les
  expressions, la validation à la sortie du champ, les flèches aux bouts des rangées, la liste qui ne
  mange pas le clic, le conflit de raccourci dit avec son remplacement, la valeur du sélecteur en
  direct sont tenus tels quels).

**Ce que l'aperçu a appris, tenu ici** : une question qui peut faire perdre du travail est une alerte
du système dont le bouton que prend Entrée n'est jamais celui qui perd (sous macOS, le premier bouton
posé reçoit Entrée ; Échap ne va qu'à un bouton que le système reconnaît comme « annuler ») ; une alerte
ne bloque aucune image : elle est attachée à la fenêtre qui pose la question, et sa réponse est lue à
un tour suivant (§3.15.5 ; `presentation.md` 14.6, 14.7).

**Ce que le mainteneur tranche et valide à la porte, pour ce design** :

**(1) Où va une entrée : tranché par vous le 2026-11-30, « comme Unreal » (DEC-279).** La règle :
chaque entrée (une touche, un bouton de manette, un clic, la molette, le mouvement de la souris) est
livrée une par une, dans l'ordre où l'ordinateur l'a donnée, à ce qui a la main à cet instant, et c'est
l'interface qui le dit. **Pour les touches, les boutons et les clics, elle est tenue partout, sans
reste** : aucun n'est perdu ni envoyé au mauvais endroit, même quand une fenêtre s'ouvre toute seule (un
minuteur, une commande) à l'instant où l'on tape, même quand une partie lancée dans l'éditeur est en
pause, même quand la fenêtre est réduite, même quand le module de l'interface s'arrête en route (tout
ce qui attendait va alors, dans l'ordre, à ce que l'on fabrique) ; la promesse du plan de la fenêtre
« aucun appui perdu, ordre gardé » (EX-14) est tenue sans exception. Pour que cela coûte le moins possible, l'interface fait ce tri
dans un passage court (son temps n'est pas encore mesuré), juste avant chaque pas de la simulation et
chaque image, et seulement quand une entrée qui compte est arrivée : la souris qui bouge sans rien
changer à l'écran ne déclenche aucun tri. Le tri s'arrête devant ce qui peut changer « qui a la main »
(un bouton qui ouvre une fenêtre, un raccourci qui joue une commande, Entrée dans un dialogue), et aussi
pendant que l'interface fait son travail d'une image : les entrées qui suivent attendent qu'elle ait
fini, puis repartent d'elles-mêmes. Cela suppose que **le code** de chaque bouton et de chaque commande
dise vrai sur ce qu'il peut faire : vous ne pouvez plus marquer vous-même « ne change pas qui a la
main » un raccourci qui ouvre quelque chose (c'est refusé quand vous l'enregistrez) ; si le code d'un
module se trompe sur une de ses commandes, la touche qui suit peut aller au mauvais endroit, et c'est
compté et nommé au journal.

**Une seule chose à trancher : la souris attend-elle aussi ?** Votre décision (DEC-279) disait : « pour
qu'il ne reste aucun cas, la souris attend elle aussi ». Ce plan ne la fait pas attendre quand ce que
l'on fabrique la tient (une caméra à la souris), ni quand le pointeur est libre au-dessus d'une partie
calme de la vue, pour que la caméra garde sa vitesse. C'est un écart à votre phrase : il vous revient.
Deux voies, avec leur prix ; aucun chiffre n'est mesuré :

- **(a) Recommandée, celle pour laquelle le plan est écrit : la souris tenue par ce que l'on fabrique
  ne passe pas par le tri.** La caméra garde sa vitesse (la limite de latence du plan de la fenêtre,
  C-7, reste tenue par construction, à vérifier par le banc). Aucune touche ni aucun clic n'est
  touché. Il reste **deux petits cas, qui ne touchent que le mouvement de la souris**, tous deux
  comptés : (1) quand une **manette** ou un **programme** (une commande, une IA) envoie un raccourci
  qui rend la souris pendant qu'une partie la tient, la caméra tourne encore le temps que met ce
  raccourci à être lu : **environ 8 millièmes de seconde** pour une manette sous Windows quand la pièce
  récente de Microsoft pour les manettes (GameInput) manque, **jusqu'à une image** (environ 17
  millièmes de seconde à 60 images par seconde) quand la simulation est en pause, moins ailleurs, non
  mesuré ; pour un programme, le temps de son appel, **plus l'heure passée qu'il donne lui-même** (un
  rejeu peut dater un raccourci jusqu'à 10 secondes en arrière, par défaut) ; Unreal, qui ne lit les
  manettes qu'une fois par image, ne fait pas mieux pour une manette, et n'a rien d'équivalent pour un
  programme ; (2) au pointeur libre, quand la souris passe sur un bouton de l'interface à l'instant
  même où l'image part, cette image peut montrer la caméra bouger d'un mouvement qui ira au bouton ;
  l'image suivante le reprend ; Unreal n'a pas ce décalage, mais sa caméra est plus vieille.
- **(b) La souris attend aussi, comme votre phrase le disait.** Plus aucun cas ne reste, et le plan
  devient plus simple (il perd les sommes que tiennent les producteurs sous la capture, la table des
  raccourcis qui rendent la souris, la marque « garde la souris », la zone libre du pointeur et ses
  relevés). Mais **la caméra à la souris est plus lente**, de : (i) la durée de la préparation de
  l'image (de son début à l'envoi à la carte graphique : la dernière relecture faite juste avant
  l'envoi ne lui apporte plus rien), non mesurée, une part d'image qui grandit quand le processeur est
  chargé ; (ii) un tri à chaque pas et à chaque image tant que la souris bouge (de l'ordre de 50
  millionièmes de seconde pour le seul réveil du moteur, plus le tri, non mesuré) ; (iii) **un arrêt
  derrière toute entrée de l'interface qui fait attendre** (un raccourci, Entrée dans un champ), et non
  plus seulement derrière un raccourci qui pourrait rendre la souris : au pire environ une image et
  demie, puis elle rattrape tout ; là, moins bien qu'Unreal, dont la caméra ne s'arrête pas. Et **C-7
  n'est plus tenue par construction** : ce serait une seconde exception à une promesse du plan de la
  fenêtre, à valider, comme votre décision le prévoyait.

**Ce que change le choix (b)**, si vous le prenez : au §3.7, « La capture du pointeur par
l'application » et « La caméra au curseur libre » sont retirés, le mouvement et la molette passent par
le tri comme une touche, la ligne « C-7 » de `presentation.md` devient une exception écrite, la demande
32 (le banc de la caméra) mesure la caméra sans seuil, et la liste des restes est vide.

Ce que vous validez à la porte :

- **La règle**, ci-dessus.
- **Le prix que vous avez accepté** (une exception à la promesse « une touche est aussi fraîche que la
  souris », EX-11), à sa vraie taille, rien de mesuré :
  - une touche ou un bouton pour ce que l'on fabrique passe par ce tri, ce qui ajoute un court délai
    (le réveil seul du moteur en coûte de l'ordre de 50 millionièmes de seconde sur la machine de
    mesure ; le banc chiffrera le reste ; ce plan propose que la moitié des touches n'attendent pas plus
    d'un dixième d'image de plus, et 99 sur 100 pas plus d'un quart d'image) ;
  - juste après un clic sur un bouton de l'interface, un raccourci ou Entrée dans un dialogue, les
    touches suivantes attendent que l'interface ait fini de le traiter : souvent une petite fraction
    d'image, **au pire environ une image et demie** (25 millièmes de seconde à 60 images par seconde) ;
    **au pire, c'est un peu moins bien qu'Unreal**, qui lit tout une fois par image et donne cette
    touche au plus une image plus tard : l'écart est le temps que met l'interface à décider qui a la
    main, une petite part d'image, non mesurée ;
  - une touche tapée au début d'une image attend que l'interface ait décidé qui a la main pour cette
    image ;
  - **un clic attend la fin de la mise en page** quand l'interface de sa fenêtre bouge à cette image
    (une barre qui glisse, un panneau animé), et ce qui le suit attend avec lui : au plus le temps de
    l'interface jusqu'à sa mise en page, une petite part d'image, non mesurée ; pour un clic destiné à
    ce que l'on fabrique, au pire un pas de simulation de retard ; quand l'interface bouge à chaque
    image, cela touche une part des clics à chaque image ; ce n'est pas moins bien qu'Unreal : il attend
    de toute façon l'image suivante pour lire ce clic, sur ce que montrait la même image ; ici, ce clic
    part plus tôt que chez lui ;
  - la toute dernière relecture faite juste avant d'envoyer l'image ne rafraîchit plus une touche ;
  - quand une fenêtre est réduite et qu'une entrée l'attend, l'interface fait son travail sans dessiner
    d'image, au plus une fois par rafraîchissement de l'écran, et seulement dans ce cas.
- **Avec la voie (a), la caméra à la souris garde sa vitesse**, dans les deux cas : quand la partie tient la souris (une
  caméra à la souris), et quand le pointeur est libre au-dessus de la vue, tant qu'il reste sur une
  partie de la vue sans bouton ni panneau, qu'on ne tape rien et que l'interface de la fenêtre ne bouge
  pas. La limite de latence du plan de la fenêtre (C-7 : la moitié des mouvements à l'écran en 1,5
  image au plus, 99 sur 100 en 2,5 images) reste tenue sur ces deux cas, par construction ; le banc le
  vérifiera. Quand l'interface bouge à chaque image, la caméra au pointeur libre perd cette dernière
  relecture et revient à la lecture du début de l'image, au moins aussi fraîche que chez Unreal. Le
  raccourci de l'éditeur qui rend la souris pendant une partie lancée arrête la caméra à l'instant même
  où on l'appuie, comme Unreal (pourvu que, sous macOS, le clavier et la souris arrivent par la même
  file, ce que le lot des chemins natifs doit encore vérifier ; sinon, la caméra tourne encore le temps
  de lire la touche, comme pour une manette, compté) ; un raccourci marqué « garde la souris » (montrer
  un panneau, par exemple) ne l'arrête pas, comme Unreal. **L'exception, moins bien qu'Unreal** : un raccourci de
  l'éditeur qui *pourrait* rendre la souris, et ne la rend finalement pas (une commande qui n'ouvre sa
  fenêtre que dans certains cas, ou un raccourci de la personne qu'elle n'a pas marqué), arrête la
  caméra le temps que l'interface le traite (au pire environ une image et demie), puis elle rattrape tout
  le mouvement d'un coup ; Unreal, lui, ne l'arrête pas ; c'est compté, avec la durée de l'arrêt. Un
  bouton de manette qui commence un raccourci à deux boutons fait de même, même quand l'autre bouton
  n'est pas tenu (§3.7, le repli de la table des accords), compté. Et si le lot des chemins natifs
  (`entrees-L4`) montre que le moteur ne sait pas, à l'arrivée d'une touche, si Ctrl ou une touche de ce genre est tenue, une
  touche seule qui sert aussi à un tel raccourci (W, quand Ctrl+W rend la souris) arrête aussi la
  caméra, à chaque appui, de même (au pire environ une image et demie, puis elle rattrape), compté.
- **Les restes nommés** : avec la voie (a), les deux petits cas de mouvement dits plus haut, et rien
  d'autre ; avec la voie (b), aucun.
- **Une promesse du plan de la boucle de frame change** (`frame.md`, « aucun étage n'attend l'autre ») :
  la simulation et l'image n'attendent toujours ni l'une l'autre ni l'interface ; mais quand une entrée
  qui compte vient d'arriver, chacune attend d'abord ce court tri (de l'ordre de 50 millionièmes de
  seconde de plus, mesuré pour le réveil seul), **et l'image attend aussi la fin d'un tri déjà
  commencé** ; et le moteur gagne un travail de l'interface sans image, pour une fenêtre réduite qu'une
  entrée attend, qui ne part jamais pendant que l'interface travaille déjà pour une image. Pendant une partie à la souris capturée, sans
  touche, elles n'attendent rien, si le moteur lit bien le mouvement de la souris dans ses sommes et non
  entrée par entrée (à vérifier au premier lot du tri, `entrees-porte`).
- **Une promesse du plan des commandes change** (`commandes.md`) : une commande de l'interface (par
  exemple ouvrir un écran depuis un terminal ou une IA) est jouée par l'interface elle-même, dans un
  moment nouveau de la liste des moments où une commande peut s'appliquer (`ui_stage`) ; elle prend
  effet au prochain travail de l'interface, au plus une image de l'écran plus un instant (environ 17
  millièmes de seconde à 60 images par seconde), au lieu d'un pas de simulation plus un instant
  (environ 9 millièmes de seconde).
- **Le banc de la latence du plan de la fenêtre gagne deux cas** (`presentation.md`, demande 32) : avec
  l'interface installée, la caméra se mesure souris tenue et pointeur libre (interface immobile), toutes
  deux à la même limite ; les cas où elle fait moins bien (touche tenue, interface qui bouge, raccourci
  qui garde la souris) sont publiés à côté ; ce n'est pas un retrait.
- **Le reste de l'amendement 14 du plan de la fenêtre** est à valider avec lui (`presentation.md`
  14.18).

**Ce qui reste moins bien qu'Unreal, la liste complète** (avec la voie (a)) : (1) au pire, juste après
un clic de bouton, un raccourci ou Entrée dans un dialogue, une touche attend un peu plus que chez lui
(le temps que met l'interface à décider qui a la main, une petite part d'image, non mesurée) ; (2) la
caméra arrêtée derrière un raccourci qui pourrait rendre la souris et ne la rend pas (au pire environ
une image et demie, puis elle rattrape), ou derrière un bouton de manette qui commence un raccourci à
deux boutons, même quand l'autre bouton n'est pas tenu, ou, si le moteur ne sait pas quelles touches
comme Ctrl sont tenues (à vérifier au lot `entrees-L4`), derrière chaque appui d'une touche seule qui
sert aussi à un tel raccourci (W, quand Ctrl+W rend la souris) (compté) ; (3) au pointeur libre, une image peut
montrer un mouvement qui ira à un bouton (moins juste que lui sur ce seul mouvement, mais une caméra
plus fraîche). Le clic qui attend la mise en page n'est pas dans cette liste : Unreal attend de toute
façon l'image suivante, et ce clic part plus tôt que chez lui. Ce que
la version précédente laissait aussi, et qui est fermé : la caméra arrêtée pour rien quand plus de 64
raccourcis pouvaient rendre la souris (la table tient maintenant chaque raccourci d'une touche et de modificateurs) ; une
lettre tapée dans une fenêtre qu'une commande ferme, perdue (elle y est maintenant livrée avant la
fermeture, comme chez lui).

**Une seule chose à trancher** sur ce sujet : la souris, (a) ou (b), ci-dessus ; tout le reste est à
valider.

Ce qui a été écarté : la voie « tout de suite », où chaque entrée partait sans attendre l'interface,
avec le risque rare d'une entrée perdue ou envoyée à l'application au lieu d'un champ qui venait de
s'ouvrir.

(2) Les défauts retenus sans question du résumé. (3) La question 11 sous condition (le glisser de nos
objets entre nos fenêtres).

**Les mots** (DEC-276) : le moteur ne sert pas qu'à faire des jeux. Dans ce design, « un jeu »,
« l'hôte jeu » et « la racine d'un jeu » désignent **ce que l'on fabrique avec le moteur (un jeu ou une
autre application)**, par opposition à l'éditeur ; les identifiants (`game`, le nom
du fichier de ce design) ne changent pas.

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
