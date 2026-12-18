# interface-de-jeu — 13.11 Les réponses du mainteneur (DEC-276, DEC-277) et la lecture de l'app de référence (spec `interface-en-jeu.md` §17, `editeur.md` §18), versées le 2026-11-30
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

### 13.11 Les réponses du mainteneur (DEC-276, DEC-277) et la lecture de l'app de référence (spec `interface-en-jeu.md` §17, `editeur.md` §18), versées le 2026-11-30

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

**DEC-277** (en cas de doute sur un comportement, la logique de l'app de référence, ce que la personne voit et
obtient, au moins aussi bien ; une règle écrite du mainteneur passe avant) règle les deux questions non
comprises : **13**, dont la voie a ensuite été tranchée par le mainteneur lui-même (**DEC-279**, « comme
L'app de référence », ci-dessous, (1)), et **5** (les pièces de base dans
un paquet à part, comme chez l'app de référence, spec Q-15 ; §3.16).

**Les exigences de la spec §17 :**

| Exigence | Ce que ce design en fait |
|----------|--------------------------|
| EX-17 (une touche à la fois, la cible au moment de la touche ; jamais deux fois, jamais à un destinataire disparu) | **tenue, sans exception** (DEC-279) : le passage de routage livre les entrées une par une, dans l'ordre de la fusion, à ce qui a la main à cet instant, la main mise à jour entre deux ; ce que seul un composant peut décider fait attendre les suivantes jusqu'à la publication de l'étape (§3.7, « Une entrée après l'autre ») ; un relâché suit son appui (demande 1) ; **au-delà de l'app de référence** : Échap qui ferme une surface donne la lettre suivante au focus rendu au lieu de la perdre, et une entrée que personne ne prend est comptée et lisible (`ui.input_unclaimed`) ; ce qu'une étape change d'elle-même ne prend effet que pour les entrées arrivées après le début de son image (la borne), comme chez l'app de référence ; la capture se retire à l'arrivée de la touche qui la retire ; le seul reste, l'ordre entre deux fils d'écriture (un accord injecté ou d'une manette pendant que la souris réelle bouge sous capture), est dit au §3.7 à sa taille ; nos menus du système (application, clic droit) laissent la touche suivante au système (DEC-272, DEC-275) |
| EX-18 (au plus une image entre le message du système et sa lecture ; viser aucune) | **le minimum, comme l'app de référence** : le passage de routage tourne avant chaque image où une entrée est arrivée, et l'étape la lit à cette image : au plus une image ; viser moins demande une étape servie hors de l'image, non conçue ici ; latence publiée par `bench/latence` (le scénario de clic) |
| EX-19 (modes d'entrée, verrouillage, capture ; focus par joueur ; dépassement possible : capture par joueur) | le mode d'une vue (`input_owner`, §3.2, §3.7) et la capture du pointeur par l'application, donnée et retirée par l'interface seule (§3.7) ; **focus et main du clavier et de la manette par joueur local** (la main du moment, tenue par le passage) ; **la capture et le verrouillage du pointeur restent communs à la vue, comme chez l'app de référence** : le bureau n'a qu'un pointeur par fenêtre, et rien ne gagne à les dédoubler aujourd'hui ; un changement de mode ou de main que le passage connaît prend effet à l'entrée suivante ; un autre, à la publication de l'étape qui le fait, les entrées arrivées après le début de son image, et celles qui suivent une entrée qui l'a causé, attendant cette publication (GUI-F18 : comme l'app de référence, une demande l'application prend effet au début de l'image qui la traite) ; la capture retirée par une touche l'est à son arrivée ; « Les quatre règles de verrouillage et les cinq règles de capture du pointeur (EX-19) ne sont pas conçues ici : un amendement de ce design les conçoit (réglages `ui.pointer.lock_rule` et `ui.pointer.capture_rule` déclarés au §9 avec défauts, bornes et raison lue dans la spec §17.1 ; commande `ui.pointer.set` au §9 ; essais), relu en conformité et validé (DEC-233) avant tout code de cette part du lot `ui-entrees` ; le reste du lot n'en dépend pas. » (écart au §13.1) ; lot `ui-entrees` |
| EX-20 (champ de texte complet, au repos sans coût, rien n'écrase une saisie) | `TextDraft` (§3.15.3), lot `ui-saisie-texte` : sélection, annulation propre au champ par différences (une session d'édition, une étape, essai `edit_session_is_one_undo_step`), Échap qui rend toujours la valeur d'avant (d'abord le champ, puis la surface), validation avec sa cause, le texte venu d'ailleurs qui attend la fin de la saisie (§3.15.3), composition sous Windows, macOS et Linux par winit (préédition, demande 2), clavier virtuel (lot `ui-plateforme-saisie-mobile`) ; un champ au repos n'a aucun abonnement ni tick ; un texte venu d'ailleurs pendant une saisie attend sa fin (le brouillon a la main) |
| EX-21 (presse-papiers du système, jamais fatal, type déclaré) | `arboard` (§3.19, `[clipboard]`), texte, image, et notre format déclaré (question 16) ; tout échec rend une erreur dite, jamais un arrêt ; la demande « peut-on coller ? » lit les formats offerts, pas le contenu |
| EX-22 (cent mille lignes au coût des seules visibles ; branche touchée seule ; plages sans parcours ; aucune ligne refaite) | `RowWindow`, `RowSource`, réservoir de rangées recyclées par clé, hauteurs variables par arbre de sommes (lot `ui-rangees`, §3.15.1) ; la sélection est un drapeau « tout » ou une plage, plus des exceptions par clés, stable au tri (sélectionner tout ou une plage ne parcourt rien, §3.15.1) ; un arbre n'est refait que sous la branche changée (`RowChange`) |
| EX-23 (styles nommés, parent, états ; thème à chaud ; dépassement : thèmes hors de l'éditeur, recalcul limité) | **en partie** : §3.9 : jetons par numéro, états qui ne touchent que la peinture (les styles nommés avec parent ne sont pas dans ce design : demandés à `editeur.md` sur les jetons, demande 29), palette réécrite (quelques kilo-octets) sans repeindre aucun élément ; **les thèmes existent aussi dans ce que l'on fabrique avec le moteur** (le même module `ui`, lot `ui-modele` et `ui-dessin-reference`) : au-delà de l'app de référence |
| EX-24 (sens du texte et sens de la mise en page séparés ; miroir qui suit la langue) | sens du texte par paragraphe (Parley, §3.8) ; sens de la mise en page, entrée de la racine qui suit la langue par défaut (EX-10, §3.6) ; les icônes directionnelles se retournent par défaut, déclarées « directionnelles » dans le jeu d'icônes ; lots `ui-texte`, `ui-mise-en-page` |
| EX-25 (accessibilité sur les trois bureaux, coût nul sans lecteur, pas de reparcours, une image au plus) | `accesskit` par `accesskit_winit` (§3.17, lot `ui-accessibilite`) : mises à jour par différence (un changement de parent n'envoie que les nœuds touchés) ; coût nul tant qu'aucun lecteur ne s'est annoncé ; les réponses au lecteur viennent de l'arbre déjà remis, sans attendre l'étape ; **Linux par `accesskit_unix` : au-delà de l'app de référence**, qui n'y a aucun fournisseur |

**Les défauts GUI-F16 à GUI-F47** (spec §11 et §17), chacun évité, et par quoi : **F16** aucune
entrée mal dirigée ; une entrée que personne ne prend est comptée et lisible (ci-dessus) ; **F17**
**comme l'app de référence pour l'interface** (l'étape lit sa boîte une fois par image, donc au plus une image,
mesuré par le scénario de clic de `bench/latence`) ; pour l'application, **moins bien que la voie
écartée, et en partie comme l'app de référence** : une touche attend le passage avant chaque pas, et, derrière une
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
même réservoir de rangées (`ui-rangees`), là où l'app de référence n'en a une que dans sa couche de jeu.

**La spec `editeur.md` §18** (sept comportements de pièces de base), en court ; chaque exigence est
**portée par les pièces de base** (le paquet de composants, à concevoir par `editeur.md`, sur le
contrat du §3.5 ; ces choix lui sont demandés tels quels, §13.5, demande 29) :
- EX-27 (le point toujours décimal, la virgule selon **les formats régionaux de l'ordinateur**, aucun
  séparateur de milliers, un texte invalide laisse la valeur sans transaction) et EX-28 (expressions
  et affectations, par objet ; tout ce que le calculateur sait lire se tape, la racine comprise) : le
  champ de nombre ; Q-26 : **un réglage** dont le défaut est « les formats régionaux de l'ordinateur »
  (l'app de référence prend un réglage de son éditeur ; ici le réglage existe aussi, et son défaut suit l'ordinateur,
  règle 4 ; n4 de la seconde lecture), refus à la validation, dit dans le champ ; **EDT-F36 évité** : puissance, racine et reste calculés en double
  précision, comme le reste de l'expression ; **EDT-F40 évité** : en sélection multiple, un texte
  invalide ne réécrit aucune valeur (aucune transaction).
- EX-29 (quitter valide, Échap abandonne, rien si la valeur est la même) : `TextDraft` (§3.15.3) ; un
  appui hors du champ, même sur une zone qui ne prend pas le focus, le valide (§3.7, « Le focus »),
  **comme l'app de référence** (la moitié « clic » d'EDT-F35 a été retirée de la spec, Q-27 aussi ; l'autre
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
- EX-33 (le sélecteur de couleur) : **comme l'app de référence** (DEC-277 ; DEC-275 dit où il s'ouvre, une fenêtre
  du système à notre contenu, pas quand il se ferme) : une fenêtre de l'éditeur à notre en-tête, non
  modale, qui **reste ouverte quand on clique ailleurs** ; la valeur, ce qu'il devient à chaque façon
  de fermer, et **EDT-F38 évité** sont à sa ligne du §3.15.5 ; Q-30 : Échap y vaut « annuler » ; Q-31 :
  le focus revient au champ qui l'a ouvert.
- **Ce que l'app de référence fait bien (§18.9)** : relu ; ce design ne fait moins bien sur aucun de ces points (les
  expressions, la validation à la sortie du champ, les flèches aux bouts des rangées, la liste qui ne
  mange pas le clic, le conflit de raccourci dit avec son remplacement, la valeur du sélecteur en
  direct sont tenus tels quels).

**Ce que l'aperçu a appris, tenu ici** : une question qui peut faire perdre du travail est une alerte
du système dont le bouton que prend Entrée n'est jamais celui qui perd (sous macOS, le premier bouton
posé reçoit Entrée ; Échap ne va qu'à un bouton que le système reconnaît comme « annuler ») ; une alerte
ne bloque aucune image : elle est attachée à la fenêtre qui pose la question, et sa réponse est lue à
un tour suivant (§3.15.5 ; `presentation.md` 14.6, 14.7).

**Ce que le mainteneur tranche et valide à la porte, pour ce design** :

**(1) Où va une entrée : tranché par vous le 2026-11-30, « comme l'app de référence » (DEC-279).** La règle :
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
  rejeu peut dater un raccourci jusqu'à 10 secondes en arrière, par défaut) ; l'app de référence, qui ne lit les
  manettes qu'une fois par image, ne fait pas mieux pour une manette, et n'a rien d'équivalent pour un
  programme ; (2) au pointeur libre, quand la souris passe sur un bouton de l'interface à l'instant
  même où l'image part, cette image peut montrer la caméra bouger d'un mouvement qui ira au bouton ;
  l'image suivante le reprend ; l'app de référence n'a pas ce décalage, mais sa caméra est plus vieille.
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
  demie, puis elle rattrape tout ; là, moins bien que l'app de référence, dont la caméra ne s'arrête pas. Et **C-7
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
    **au pire, c'est un peu moins bien que l'app de référence**, qui lit tout une fois par image et donne cette
    touche au plus une image plus tard : l'écart est le temps que met l'interface à décider qui a la
    main, une petite part d'image, non mesurée ;
  - une touche tapée au début d'une image attend que l'interface ait décidé qui a la main pour cette
    image ;
  - **un clic attend la fin de la mise en page** quand l'interface de sa fenêtre bouge à cette image
    (une barre qui glisse, un panneau animé), et ce qui le suit attend avec lui : au plus le temps de
    l'interface jusqu'à sa mise en page, une petite part d'image, non mesurée ; pour un clic destiné à
    ce que l'on fabrique, au pire un pas de simulation de retard ; quand l'interface bouge à chaque
    image, cela touche une part des clics à chaque image ; ce n'est pas moins bien que l'app de référence : il attend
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
  relecture et revient à la lecture du début de l'image, au moins aussi fraîche que chez l'app de référence. Le
  raccourci de l'éditeur qui rend la souris pendant une partie lancée arrête la caméra à l'instant même
  où on l'appuie, comme l'app de référence (pourvu que, sous macOS, le clavier et la souris arrivent par la même
  file, ce que le lot des chemins natifs doit encore vérifier ; sinon, la caméra tourne encore le temps
  de lire la touche, comme pour une manette, compté) ; un raccourci marqué « garde la souris » (montrer
  un panneau, par exemple) ne l'arrête pas, comme l'app de référence. **L'exception, moins bien que l'app de référence** : un raccourci de
  l'éditeur qui *pourrait* rendre la souris, et ne la rend finalement pas (une commande qui n'ouvre sa
  fenêtre que dans certains cas, ou un raccourci de la personne qu'elle n'a pas marqué), arrête la
  caméra le temps que l'interface le traite (au pire environ une image et demie), puis elle rattrape tout
  le mouvement d'un coup ; l'app de référence, lui, ne l'arrête pas ; c'est compté, avec la durée de l'arrêt. Un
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

**Ce qui reste moins bien que l'app de référence, la liste complète** (avec la voie (a)) : (1) au pire, juste après
un clic de bouton, un raccourci ou Entrée dans un dialogue, une touche attend un peu plus que chez lui
(le temps que met l'interface à décider qui a la main, une petite part d'image, non mesurée) ; (2) la
caméra arrêtée derrière un raccourci qui pourrait rendre la souris et ne la rend pas (au pire environ
une image et demie, puis elle rattrape), ou derrière un bouton de manette qui commence un raccourci à
deux boutons, même quand l'autre bouton n'est pas tenu, ou, si le moteur ne sait pas quelles touches
comme Ctrl sont tenues (à vérifier au lot `entrees-L4`), derrière chaque appui d'une touche seule qui
sert aussi à un tel raccourci (W, quand Ctrl+W rend la souris) (compté) ; (3) au pointeur libre, une image peut
montrer un mouvement qui ira à un bouton (moins juste que lui sur ce seul mouvement, mais une caméra
plus fraîche). Le clic qui attend la mise en page n'est pas dans cette liste : l'app de référence attend de toute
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

