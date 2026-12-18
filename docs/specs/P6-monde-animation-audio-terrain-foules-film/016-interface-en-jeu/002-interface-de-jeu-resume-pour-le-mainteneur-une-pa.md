# interface-de-jeu — Résumé pour le mainteneur (une page)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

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
dans l'app de référence, est une petite fenêtre à notre en-tête qui reste ouverte quand on clique ailleurs, avec
« valider » et « annuler » ; la fenêtre de réglages, un dialogue,
une fenêtre flottante, un panneau détaché sont des **fenêtres du système avec notre en-tête** (pas de
barre de titre du système), les boutons fermer, réduire et agrandir du système posés dedans, et l'on
déplace la fenêtre en tirant cet en-tête. **Plus rien n'est dessiné flottant dans une fenêtre, et il
n'y a plus de voile.** Les couleurs, les composants, la disposition et les libellés restent ceux de
l'éditeur web. Pour que ce soit rapide : les fenêtres qui servent aux listes et aux menus sont créées
d'avance et réemployées, une liste s'ouvre donc sans attendre la création d'une fenêtre (ce
que l'app de référence fait à chaque ouverture). Tout ce qui touche aux fenêtres elles-mêmes (les créer, les
garder en réserve, le menu du clic droit, les alertes, les notifications, les boîtes de fichiers)
appartient au plan de la fenêtre (`presentation.md`) ; ce plan-ci dit ce qui s'ouvre et le remplit.
Vos réponses du 30 novembre (DEC-276) : **les bulles d'aide sont celles du système** sur Mac et
Windows (les nôtres seulement sous Linux, qui n'en a pas) ; **nos barres de défilement suivent le
réglage de l'ordinateur** ; l'éditeur du moteur est dessiné par le processeur en attendant la carte
graphique ; les bibliothèques se téléchargent lot par lot, chacune redemandée avant avec son nom, sa
source et sa taille ; les sept sujets non lus dans l'app de référence ont été lus avant la validation (spec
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

**Chaque touche et chaque clic vont à ce qui a la main au moment où on les tape, comme chez l'app de référence :
c'est votre choix du 30 novembre** (DEC-279, « comme l'app de référence »). L'interface trie chaque entrée, une par
une, dans l'ordre, dans un passage très court juste avant chaque pas de la simulation et chaque image,
seulement quand une entrée qui compte est arrivée (la souris qui bouge sans rien changer à l'écran ne
déclenche rien). Tab puis une lettre très vite : la lettre va au champ où Tab a mis le curseur ; deux
Tab puis une lettre : au second champ ; un clic dans un champ puis une lettre : au champ ; un bouton
qui ouvre une fenêtre, un double clic qui ouvre un éditeur, un raccourci qui ouvre la palette : les
lettres qui suivent y vont ; un dialogue ouvert par une commande ou un minuteur pendant que l'on tape :
les lettres tapées après y vont ; un dialogue qui refuse de se fermer : la lettre suivante y reste ;
Échap qui ferme une liste puis une lettre : à ce qui retrouve la main (là, l'app de référence la perd) ; une partie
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
pour un programme, le temps de son appel plus l'heure passée qu'il donne ; l'app de référence ne fait pas mieux
pour une manette) ; et au pointeur libre, une image peut montrer un mouvement qui ira à un bouton,
reprise à l'image suivante. L'autre voie, la souris qui attend aussi, ne laisse aucun cas mais rend la
caméra plus lente (de la durée de la préparation d'une image, et arrêtée derrière chaque entrée qui
fait attendre) et coûte un tri à chaque pas et à chaque image tant que la souris bouge : la limite de
latence de la caméra deviendrait une seconde exception. **Le prix, que
vous avez accepté** : une touche pour l'application passe par ce tri (un court délai, pas encore
mesuré) ; juste après un clic sur un bouton de l'interface, un raccourci ou Entrée dans un dialogue,
elle attend que l'interface ait fini, au pire environ une image et demie, un peu plus que chez l'app de référence ;
un clic attend la fin de la mise en page quand l'interface de sa fenêtre bouge (ce n'est pas moins
bien : l'app de référence attend de toute façon l'image suivante, ce clic part plus tôt que chez lui) ; et la
dernière relecture avant l'envoi de l'image ne rafraîchit plus une touche. Avec la voie
recommandée, la souris qui tourne la caméra garde sa vitesse, souris tenue par la partie comme pointeur
libre sur une vue immobile ; un raccourci de l'éditeur qui rend la souris pendant une partie lancée
arrête la caméra à l'instant, comme l'app de référence (sous macOS, pourvu que le clavier et la souris arrivent par
la même file, à vérifier au lot des chemins natifs). **Moins bien que l'app de référence** : un raccourci de
l'éditeur qui pourrait rendre la souris et ne la rend finalement pas arrête la caméra un court instant
(au pire environ une image et demie), puis elle rattrape tout ; un bouton de manette qui
commence un raccourci à deux boutons peut aussi l'arrêter pour rien, de même (compté) ; si le lot des chemins
natifs montre que le moteur ne sait pas, à l'arrivée d'une touche, si Ctrl ou une touche de ce genre est tenue,
une touche seule qui sert aussi à un tel raccourci (W, quand Ctrl+W rend la souris) l'arrête aussi, à
chaque appui, de même (compté) ; le point du prix dit « un peu plus que chez l'app de référence » ;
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
la lecture de l'app de référence n'a pas été complétée avant ce design (DEC-269 : « d'après ce qui est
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
précédente est fermé comme chez l'app de référence (§13.11 (1)). Vous avez répondu aux questions 4, 12, 14 et 15, et aux téléchargements (DEC-276), puis au
choix sur les entrées (DEC-279, « comme l'app de référence », ci-dessus) ; la question 5, que vous n'aviez pas
comprise, est réglée par votre règle du 30 novembre (DEC-277 : en cas de doute, la logique de l'app de référence, au
moins aussi bien), après lecture de l'app de référence : les
boutons, champs et listes vivent dans **un paquet de code à part**, employé par l'éditeur et offert à
ce que l'on fabrique avec le moteur, comme chez l'app de référence (un module que le projet choisit : non choisi,
il n'est pas dans ce qui est livré). **Ce que vous validez à la porte** est listé au §13.11.

**Ce que ce design retient sans question** (vous pouvez renverser chacun d'un mot ; le détail est au
§13.4, sous le numéro dit) :

| Sujet | Ce qui est retenu | Pourquoi sans question |
|-------|-------------------|------------------------|
| les mesures avant la validation (question 1) | valider sans elles, comme pour le cœur du moteur ; chaque choix garde un défaut écrit que les mesures corrigeront | vous avez déjà dit « sans étude ni banc neufs » pour ce plan |
| deux gestes qui viennent de l'app de référence (question 6) | garder le glisser sur un champ de nombre, geste courant ailleurs ; laisser au plan de l'éditeur le bouton « prendre le fichier choisi » | la règle demande de vous les signaler, pas de vous demander |
| les bords des lettres et des ombres (question 7) | comme dans l'éditeur web ; le calcul plus juste existe en réglage | l'apparence de l'éditeur web est votre décision |
| le repère du choix au clavier et à la manette (question 8) | un repère à la couleur d'accent, seulement quand on navigue au clavier ou à la manette, retiré au premier clic | l'accessibilité par défaut est votre décision |
| le glisser-déposer (question 11) | celui du système sous Windows et Mac dès le premier éditeur pour glisser vers le bureau et recevoir des fichiers ; **sous condition** pour glisser un objet de l'éditeur d'une de nos fenêtres à une autre : la prochaine version de la bibliothèque de fenêtres (encore en essai) le fait sans code délicat ; si elle n'est pas sortie au début de ce travail, on vous redemandera avant d'écrire deux petits morceaux de code que le compilateur ne vérifie pas ; d'ici là, le nôtre entre nos fenêtres ; le nôtre sous Linux | votre règle : ce que le système sait faire vient du système |
| les objets copiés (question 16) | par le presse-papiers du système, sous un format à nous et en texte : on les colle dans un autre éditeur ouvert | même règle |
| choisir une police installée (question 17) | la fenêtre du système sur Mac et Windows, notre liste sous Linux ; seulement quand l'éditeur en aura besoin | même règle |
| les menus de ce que l'on fabrique avec le moteur, en fenêtre (question 18) | dessinés dans son image, comme presque tous les jeux ; des fenêtres du système en réglage du projet | votre règle vise l'éditeur |
| les polices livrées avec ce que l'on fabrique avec le moteur (question 9) | plus tard, au lot qui livrera une application faite avec le moteur | aucune police n'est livrée avant |
| le délai avant qu'on puisse approuver une perte de travail | une seconde, dans notre dialogue (« Annuler » toujours choisi par Entrée) | un défaut de sûreté, réglable |
