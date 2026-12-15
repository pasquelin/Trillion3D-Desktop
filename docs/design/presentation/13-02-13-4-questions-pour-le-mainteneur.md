# presentation — 13.4 Questions pour le mainteneur … 13.5 Questions pour le lecteur de specs
Index : [presentation.md](../presentation.md)

### 13.4 Questions pour le mainteneur

Recommandation en premier ; pour chacune, en une phrase simple, ce que le choix change pour vous.
Huit questions, **toutes tranchées par le mainteneur le 2026-11-29 (DEC-251), toutes par l'option (a)** ;
chaque réponse est écrite sous sa question, et l'amendement 1 (§15) la porte au corps du design.
**Deux questions neuves, 9 et 10** (amendement 12, 2026-11-30) : DEC-268 prend GameInput
dès P2 et veut que la licence et tout téléchargement reviennent au mainteneur avant tout code du lot
`entrees-gameinput`. **La question 9 est tranchée** (2026-11-30, DEC-273 : livrer les deux
fichiers) ; **la question 10 reste ouverte** : elle est posée au départ du lot, avec les tailles.
**Une question neuve, 11, ouverte** (amendement 12, point 30, 2026-11-30) : la bibliothèque de
GameInput jamais déchargée touche une promesse faite à l'utilisateur (DEC-101 : un module éteint ne
coûte rien) ; DEC-233 la laisse au mainteneur.

1. **Quand la bibliothèque des fenêtres ne donne pas l'heure exacte d'une touche, que fait-on ?** Ce
   que ça change pour vous : la précision de la mesure de la latence (C-7), et le travail à écrire.
   (a) **Recommandé** : dater la touche à sa réception, sur un fil qui ne fait rien d'autre (l'écart
   est le délai de réveil de ce fil, que B6 mesurera), prendre l'heure du système là où un chemin natif
   la donne (Windows, Apple), dire dans chaque chiffre quelle heure il porte, et passer à l'heure de
   winit dès qu'une version la publie ; aucun lot de plus. (b) Écrire nos propres couches de fenêtres
   sur chaque système pour avoir l'heure du système partout : plusieurs lots de frontière de plus,
   beaucoup de code non sûr à relire. (c) Attendre une version de winit qui la donne avant de
   publier C-7 : C-7 attend une bibliothèque dont la date n'est pas connue.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), winit gardé (le mainteneur a demandé ce qu'est winit et s'il y a mieux ; la comparaison du §10 lui a été dite), la touche datée à sa réception, l'heure du système là où un chemin natif la donne ; portée au corps par l'amendement 1.
2. **Le module des outils de faible latence des fabricants (Reflex, Anti-Lag 2) est-il pris par
   défaut, et que choisit-il ?** Ce que ça change pour vous : un joueur équipé d'une carte de ces
   fabricants profite tout de suite de leur outil, contre un module de plus dans le jeu livré.
   (a) **Recommandé** : pris par défaut pour l'hôte « jeu » ; il prend l'outil du fabricant quand le
   pilote l'offre (extensions de Vulkan) ou que sa bibliothèque, livrée avec le pilote, a sa licence
   lue (Direct3D 12) ; notre pilote de rythme sinon ; B1 les compare dès qu'une machine Windows
   existe ; il faut alors amender la table de `core.md` (§13.6). (b) Pris par défaut, mais notre
   pilote de rythme toujours, jusqu'à ce que B1 montre l'outil du fabricant meilleur. (c) Non pris :
   l'auteur le prend.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), `vendor_latency` pris par défaut pour l'hôte « jeu » ; l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon ; portée au corps par l'amendement 1.
3. **Quel seuil pour C-7, la latence de l'entrée à l'écran ?** La règle 05 demande seulement de la
   mesurer et la publier ; `frame.md` proposait « plus faible que le moteur étudié », ce qui ne se
   mesure pas sans capteur (DEC-157). Ce que ça change pour vous : un chiffre qui fait échouer un
   chantier, ou un chiffre qu'on suit. (a) **Recommandé** : un seuil en périodes d'écran T, sur la
   machine de mesure, caméra, une image en vol, à la cadence de l'écran : **médiane au plus 1,5 T et
   p99 au plus 2,5 T**, avec la borne calculée du moteur étudié publiée à côté, dite calculée.
   **D'où viennent ces nombres** : une entrée arrive à un instant quelconque entre deux lectures du
   début de l'image, donc attend en moyenne ½ T et au plus T ; du début de l'image à l'affichage, le
   départ tardif vise moins d'une période avec une image en vol (§3.12, « Le retard par défaut ») :
   au plus T. La médiane est donc au plus ½ T + T = 1,5 T. Le p99 : au plus T + T = 2 T pour les
   images qui tiennent leur échéance (le centile de la prévision, `present.predict.quantile_permille`,
   vise au plus une image manquée sur cent), plus ½ T de marge pour ce qui n'est pas dans ce calcul
   et n'est pas mesuré (le réveil du fil qui reçoit, le compositeur), soit 2,5 T ; B1 et C-7
   remplaceront cette demi-période par une mesure. (b) Publier seulement, sans seuil (la règle 05
   telle qu'elle est). (c) Prendre un capteur pour comparer vraiment : contraire à DEC-157.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), médiane au plus 1,5 T et p99 au plus 2,5 T, la borne calculée du moteur étudié publiée à côté ; portée au corps par l'amendement 1.
4. **Les bibliothèques des fabricants livrées avec le jeu, et non avec le pilote (XeLL d'Intel, le
   redistribuable GameInput de Microsoft) : les prend-on ?** DEC-156 ne parle que de celles du
   pilote. Ce que ça change pour vous : sous Windows, l'outil d'Intel, l'heure exacte des entrées de
   GameInput, et **plus aucun réveil au repos pour les manettes** (GameInput donne des avis, là où
   XInput oblige à lire toutes les `input.pad.rest_poll_ms` tant qu'une manette est branchée, §6),
   contre des fichiers de tiers à livrer et leurs licences à lire. (a) **Recommandé** : pas en P2 ; on
   rouvre la question quand une machine Windows de mesure existe et que leurs licences sont lues.
   (b) Lire leurs licences maintenant et les charger au lancement s'ils sont présents. (c) Jamais.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), XeLL et GameInput pas en P2 ; portée au corps par l'amendement 1.
   **Pour GameInput, remplacée le 2026-11-30 par DEC-268** : GameInput dès P2, portée au corps par
   l'amendement 12 ; XeLL reste hors de P2.
5. **Sous Linux, gilrs lie la bibliothèque `libudev` du système, qui est sous LGPL : l'admet-on ?**
   Elle est **liée au lancement** (le programme ne démarre pas sans elle), à la différence du
   chargeur de Vulkan, chargé à la demande ; `deny.toml` ne la voit pas, parce qu'elle n'est pas une
   crate. Ce que ça change pour vous : les manettes sous Linux tout de suite, contre une bibliothèque
   LGPL du système dans le processus. (a) **Recommandé** : l'admettre comme une bibliothèque du
   système, et l'écrire dans le rapport ; DEC-061 vise les crates que nous livrons ; coût : rien de
   plus à écrire. (b) Écrire notre propre lecture des manettes sous Linux, en Rust sûr, sur la crate
   `evdev` (L1, Apache-2.0 OR MIT) et l'observation du dossier des appareils par `rustix` (déjà dans
   le dépôt) : un lot de plus (de l'ordre de celui de gilrs), sans `libudev`, et le fil des manettes
   s'arrête alors sans réveil au repos (§6) ; mais la base de correspondances des manettes de gilrs
   serait à reprendre ou à refaire. (c) Garder gilrs en le liant à `libudev-zero` (L2, sous ISC), un
   remplaçant sans démon : aucun code à nous, mais une bibliothèque que l'auteur dit incomplète, que
   le joueur doit avoir sur sa machine, et dont le comportement avec gilrs n'est pas lu. (d) Pas de
   manettes par gilrs sous Linux.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), `libudev` admise comme une bibliothèque du système, dite au rapport de P2 ; portée au corps par l'amendement 1.
6. **La caméra relue par la carte graphique au moment où elle dessine (part de la technique T-LAT-3,
   obligatoire) n'est pas prise tant que ses règles ne sont pas lues : accepte-t-on cet écart pour la
   porte de P2 ?** Ce que ça change pour vous : la caméra garde la latence de l'intervalle entre
   l'envoi et le dessin (non mesuré), contre une porte de P2 qui
   attend la lecture de ces règles pour les trois API. (a) **Recommandé** : accepter l'écart ; la
   caméra est relue juste avant l'envoi (ce qui retire déjà le temps de préparation de l'image), et le
   lot `presentation-L4` lit les règles et allume le chemin s'il gagne (B3). (b) Faire de cette
   lecture une condition de la porte de P2.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), l'écart accepté pour la porte de P2 ; portée au corps par l'amendement 1.
7. **Les quatre crates-frontière de ce design partent-elles avant la porte de P1, comme celles de
   `gpu.md` (DEC-242) ?** DEC-242 ne vise que les trois de `gpu.md` ; d'ici votre réponse, **aucun lot
   de ce design ne part avant la porte de P1** (§14). Ce que ça change pour vous : rien sur la
   première fenêtre (aucune de ces crates n'est sur son chemin, §14), contre des chemins natifs prêts
   plus tôt. Pour chacune :

   | Crate-frontière | Ce qu'elle emploie de P1 | Ce que cela avance | Ce que cela coûte |
   |-----------------|--------------------------|--------------------|-------------------|
   | `t3dd_win32_bridge` | **rien** (elle ne dépend que de `windows`) | les entrées brutes, la fenêtre cachée, l'horloge du compositeur essayées en CI de Windows plus tôt ; rien de visible sur la machine de mesure | une place des deux de DEC-242, prise aux crates de `gpu.md` qui, elles, sont sur le chemin de la première fenêtre (`metal-pont-L1` est en cours, cinq lots suivent) ; une relecture complète et une conformité de plus |
   | `t3dd_apple_bridge` | **rien** (`objc2-game-controller`, `objc2-foundation`) | GameController et les avis des écrans sur la machine de mesure, donc B6 plus tôt | idem, et c'est la seule que la machine de mesure exécute |
   | `t3dd_android_bridge` | **rien** (`ndk`) | le chorégraphe compilé en CI plus tôt ; rien d'exécuté (aucun appareil) | idem, sans rien de mesurable |
   | `t3dd_openxr_bridge` | **rien** (`openxr`) | rien : elle est bloquée par la question 8 et par PX2 | — |

   (a) **Recommandé** : ne pas étendre DEC-242 ; elles attendent la porte de P1, et les deux places
   restent aux crates de `gpu.md`, qui avancent la première fenêtre. (b) Étendre à
   `t3dd_apple_bridge` seule, sur les deux mêmes places, **après** les six lots des crates de
   `gpu.md`. (c) Étendre aux trois premières, après les crates de `gpu.md` ; jamais à
   `t3dd_openxr_bridge` avant la question 8.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), DEC-242 n'est pas étendue : les quatre crates-frontière attendent la porte de P1 ; portée au corps par l'amendement 1.
8. **Les poignées natives de la carte graphique pour un casque (OpenXR) : comment les donner ?**
   `gpu.md` vous a rendu cette demande (son amendement 1, ligne 19), parce qu'elle touche sa règle
   « aucun objet natif ne sort de la frontière ». Le module `xr` est éteint par défaut (DEC-182) et
   rien d'autre n'en dépend ; `openxr-pont-L1` et `xr-L1` attendent la réponse. Ce que ça change
   pour vous : la sûreté de ce qui touche à la carte graphique, contre le travail des crates de
   `gpu.md`. (a) **Recommandé** : la liaison d'OpenXR se fait **dans les crates-frontière de
   `gpu.md`** (seulement Vulkan et Direct3D 12 : OpenXR ne sert pas sous Apple) ; la règle de `gpu.md`
   tient, la vie de l'appareil et celle de la session sont auditées au même endroit, et
   `t3dd_openxr_bridge` ne garde que le chargeur, l'instance et la boucle d'images ; coût : OpenXR
   entre dans deux crates de `gpu.md`, avec leurs lignes d'audit. (b) Les poignées sortent de `gpu.md`
   comme de simples valeurs, avec un porteur compté qui retarde la destruction de l'appareil ; seule
   `t3dd_openxr_bridge` les emploie, avec son dossier DEC-086 ; coût : la règle de `gpu.md` a une
   exception, et deux crates doivent tenir ensemble la vie d'un même appareil. (c) Ne pas trancher
   avant le chantier qui allume `xr` : rien n'est écrit pour lui d'ici là.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), la liaison d'OpenXR dans les crates-frontière de Vulkan et de Direct3D 12 de `gpu.md` ; portée au corps par l'amendement 1.
9. **(Amendement 12 ; réécrite après la troisième conformité, point 19 ; tranchée le 2026-11-30, DEC-273, ci-dessous.) Livre-t-on avec
   chaque jeu Windows les fichiers de Microsoft qui font marcher GameInput ?**

   **De quoi il s'agit.** GameInput, que vous avez choisi pour les manettes (DEC-268), est un
   programme de Microsoft qui doit être présent sur l'ordinateur du joueur. Windows en contient une
   version d'origine, mais elle est probablement trop ancienne pour ce dont nous avons besoin (à
   vérifier sur un vrai PC Windows). Microsoft propose donc de **livrer sa version avec le jeu**.

   **Deux fichiers, et non un.** Quand vous avez choisi GameInput, on vous a parlé d'« un fichier à
   livrer » : c'est en réalité **deux fichiers**, posés à côté du jeu, ou bien un installateur de
   Microsoft. Le rôle de chacun :
   - le premier (`GameInputRedist.dll`) est GameInput lui-même : c'est lui qui lit les manettes ;
   - le second (`GameInputRawInputProxy.exe`) est un petit programme d'aide qui sert seulement au
     clavier et à la souris. Nous ne demandons jamais le clavier ni la souris à GameInput (le moteur
     les lit lui-même). Il ne sert donc ici qu'à une chose : sans lui, GameInput pourrait lire le
     clavier et la souris à l'intérieur du jeu et « voler » au moteur son propre accès à la souris.
     Le moteur sait le voir et le reprendre, en le comptant, mais ce n'est pas vérifié sur un vrai PC.

   **Ce que dit la licence de Microsoft, en mots simples** (lue le 2026-11-30) : on peut copier ces
   fichiers avec un jeu, gratuitement, à condition que le jeu fasse bien plus que les transporter ;
   que la licence du jeu protège ces fichiers au moins autant (pas de démontage, pas de diffusion
   seuls) ; que l'auteur du jeu défende Microsoft si quelqu'un l'attaque à cause du jeu ; qu'il
   n'emploie pas les marques de Microsoft ; et qu'il ne mette pas ces fichiers sous une licence qui
   obligerait à publier leur code. Ces fichiers peuvent envoyer des données d'usage à Microsoft, et
   la version installée se met à jour seule. **Cette licence n'est pas dans notre liste des licences
   admises** (ce n'est ni MIT ni Apache) ; ce n'est pas non plus le cas de `libudev`, admise en
   novembre pour Linux : `libudev` était déjà sur la machine du joueur, nous ne la livrions pas ; ici,
   c'est nous qui livrerions les fichiers de Microsoft. D'où la question.

   **Ce qui ne dépend pas de votre réponse.** Les fichiers ne peuvent être livrés que par l'export
   des jeux pour Windows, qui s'écrit en P8. **Pendant tout P2, quelle que soit la réponse, aucun jeu
   ne les livre** : sur la plupart des PC Windows, les manettes passeront donc par l'ancien chemin
   (XInput et gilrs), avec ses défauts (au repos, jusqu'à 16 ms avant le premier appui ; un appui de
   moins de 8 ms perdu sur certaines manettes ; §13.1), sauf sur un PC où quelqu'un a installé
   GameInput à la main. Le moteur est écrit pour marcher dans tous les cas : un réglage du projet
   dira si l'export livre les fichiers, et son défaut suivra votre réponse.

   **Les choix.**
   (a) **Recommandé** : admettre cette licence pour ces deux fichiers seulement, et que l'export pour
   Windows (P8) les pose à côté de chaque jeu, avec la licence de Microsoft jointe et un avertissement
   à l'auteur du jeu ; un réglage du projet permet de ne pas les livrer. *Coût* : deux fichiers de
   Microsoft par jeu (taille à lire) et une clause à mettre dans la licence du jeu. *Ce que la copie
   posée à côté du jeu fait moins bien que l'installateur* (Microsoft le dit) : le service de Windows
   ne gère pas le passage d'une fenêtre à l'autre pour elle, et elle ne lit pas les manettes quand le
   jeu est en arrière-plan ; pour nous, cela ne change rien (le moteur applique sa propre règle quand
   le jeu perd la main, et ne demande jamais la lecture en arrière-plan). Le moteur ne compile aucun
   code de Microsoft.
   (b) Admettre la licence, mais ne rien livrer par défaut : l'auteur coche lui-même « livrer
   GameInput » à l'export. *Coût* : sans ce geste, la plupart des joueurs Windows gardent l'ancien
   chemin, avec ses défauts, après P2 aussi.
   (c) Livrer plutôt l'installateur de Microsoft dans l'installateur du jeu (la voie que Microsoft
   préfère). *Coût* : il faut un installateur qui demande les droits d'administrateur ; un jeu livré
   en simple dossier ne le peut pas.
   (d) Livrer seulement le premier fichier (GameInput lui-même), sans le programme d'aide. *Coût* :
   un fichier de moins, mais le risque du « vol » de l'accès à la souris décrit plus haut, non vérifié
   sur un vrai PC ; Microsoft les livre ensemble ; non recommandé.
   (e) Refuser la licence : GameInput seulement là où il est déjà installé, l'ancien chemin partout
   ailleurs. *Coût* : l'écart du §13.1 reste pour la plupart des joueurs, pour toujours.

   **Réponse du mainteneur (2026-11-30, vers 15 h 30, par questionnaire ; DEC-273) : « Livrer les
   deux fichiers »** (l'option (a)) : « L'export Windows pose les deux fichiers de Microsoft à côté
   du jeu, avec leur licence, et prévient l'auteur du jeu ; un réglage du projet permet de les
   retirer. GameInput sert alors sur toutes les machines. Coût : une licence de Microsoft dans chaque
   jeu Windows, et des données d'usage possibles vers Microsoft. » **Portée au corps par l'amendement
   12, point 22** : la licence de Microsoft est admise pour ces deux fichiers seulement (ni crate, ni
   code compilé) ; le réglage du projet de l'export vaut « livrés » par défaut ; l'auteur est prévenu
   à l'export (§13.6) ; **l'écart du repli reste dit tel quel pour tout P2** (§13.1), parce que
   l'export Windows qui pose les fichiers n'arrive qu'en P8.
10. **(Amendement 12, ouverte, posée au départ du lot `entrees-gameinput` avec les tailles ; réécrite après la troisième conformité, point 19.) Peut-on
    télécharger ce qu'il faut pour écrire et vérifier le code de GameInput ?**

    **De quoi il s'agit.** Pour parler à GameInput, le moteur doit appeler ses fonctions dans un ordre
    exact, que seul un fichier de Microsoft (sous licence MIT, libre) décrit : les pages web ne le
    donnent pas, et une erreur d'ordre ferait planter le jeu sous Windows. Rien n'est encore sur la
    machine. Il faudrait trois choses :
    1. **le paquet de Microsoft qui contient ce fichier** : le paquet `Microsoft.GameInput`, version
       4.1.315, pris sur NuGet (le site de paquets de Microsoft, https://www.nuget.org/packages/Microsoft.GameInput),
       téléchargé une fois, hors du dépôt, jamais enregistré dans le projet ; on y lit ce fichier et
       la règle de choix de GameInput, on recopie dans notre code ce qu'il faut (avec la mention de sa
       licence MIT), puis **le paquet est effacé de la machine** (la règle « rien ne traîne », DEC-131) ;
    2. **le même paquet, récupéré par la CI de Windows** (le serveur qui vérifie le code aux fins de
       chantier) depuis le même site, avec son empreinte (une somme qui prouve que le fichier n'a pas
       changé), pour essayer le code avec le vrai GameInput ;
    3. **sur votre Mac, de quoi compiler pour Windows** : la bibliothèque standard de Rust pour les PC
       Intel et AMD (`x86_64-pc-windows-msvc`) et pour les PC à puce ARM (`aarch64-pc-windows-msvc`),
       installée par l'outil d'installation de Rust déjà sur la machine (`rustup`), comme celle
       d'iPhone l'a été (DEC-252) ; elle permet de **vérifier que la partie de Windows qui parle au
       système se compile avant chaque fusion** ; il ne s'y lancerait pas (un Mac ne lance pas un
       programme Windows). **Ce qu'elle ne suffit pas à compiler** : le code de Windows des parties
       qui emploient notre gestionnaire de mémoire, dont celle des manettes, parce que ce
       gestionnaire contient du C qui demande, pour Windows, **un compilateur C et le kit de
       développement de Windows** (de Microsoft, sous sa licence) : deux téléchargements de plus,
       qui ne vous sont pas demandés ici ; une autre voie, sans téléchargement, est un réglage du
       gestionnaire de mémoire par plateforme, comme celui qui se prépare pour l'iPhone.

    **Ce que ça change pour vous.** Une règle du projet (DEC-142) veut que tout le code d'une
    plateforme qu'on n'a pas sous la main soit au moins compilé à chaque vérification. La CI ne tourne
    qu'en fin de chantier. **Sans le (3), aucun code propre à Windows n'est compilé avant d'entrer dans
    le projet** : il y entre sans avoir jamais été compilé, et une erreur ne se voit qu'en fin de
    chantier ; c'est vrai de GameInput comme des autres parties de Windows déjà prévues. La règle
    DEC-142 n'est alors pas tenue pour tout le code de Windows, et le rapport le dira.

    **Les choix.**
    (a) **Recommandé** : les trois. *Coût* : un paquet (effacé après lecture) et deux bibliothèques
    standard sur le Mac (tailles à lire avant de télécharger, et dites), une étape de plus à la CI ;
    DEC-142 est tenue pour la compilation **de la seule partie qui parle à Windows** ; celle des
    manettes reste compilée seulement en fin de chantier, tant que le réglage du gestionnaire de
    mémoire par plateforme n'est pas fait (rien n'est essayé avant la fin de chantier et un vrai PC).
    (b) Le paquet et la CI seulement, rien sur le Mac. *Coût* : le code de Windows entre dans le projet
    sans avoir été compilé ; la première compilation est celle de la fin de chantier ; DEC-142 n'est pas
    tenue pour tout le code de Windows.
    (c) Rien : écrire les appels d'après les pages web seules. *Coût* : un ordre de fonctions deviné,
    une erreur qui ne se verrait qu'en plantage sur un PC Windows ; et DEC-142 non tenue, comme en (b) ;
    non recommandé.
    Sans changement : `rusty-xinput` 1.3.0, pour le repli, est déjà prévu au téléchargement par
    `entrees-L4` (`P2-lots.md`).
11. **(Amendement 12, point 30 ; ouverte.) Sous Windows, quand un jeu éteint la lecture des
    manettes pendant qu'il tourne, le morceau de Microsoft qui lit les manettes reste en mémoire
    jusqu'à la fermeture du jeu : l'accepte-t-on ?**

    **Ce que ça change pour vous.** Vous avez demandé qu'une fonction éteinte ne coûte plus rien ;
    sous Windows, dans ce seul cas (les entrées allumées, puis éteintes en cours de partie), ce
    morceau de Microsoft resterait chargé, avec peut-être quelques tâches de fond à lui, jusqu'à la
    fermeture du jeu.

    **Pourquoi.** Microsoft n'écrit nulle part qu'on peut retirer ce morceau sans risque une fois
    qu'on a fini de s'en servir : s'il avait encore une tâche en cours, le retirer ferait planter le
    jeu. Un jeu qui n'allume jamais les manettes ne le charge pas du tout, sur aucune plateforme.
    Pour la même raison, une version de ce morceau qui a refusé de servir reste aussi chargée, à
    côté de celle qui sert.

    **Les choix.**
    (a) **Recommandé** : l'accepter, jusqu'à ce que Microsoft écrive qu'on peut le retirer sans
    risque ; alors un changement du design le retirera. *Coût* : un peu de mémoire (taille à mesurer
    sur un PC Windows) et peut-être quelques tâches de fond, seulement dans ce cas ; aucun risque de
    plantage ; c'est dit au rapport du chantier.
    (b) Ne charger ce morceau qu'au branchement de la première manette. *Coût* : rien n'est chargé
    sans manette, mais une manette Xbox branchée pourrait ne jamais être vue (le moteur ne reçoit
    pas toujours l'avis de son arrivée) ; et le problème reste dès qu'une manette a été branchée.
    (c) Sous Windows, une fois ce morceau chargé, ne permettre d'éteindre la lecture des manettes
    qu'au prochain démarrage du jeu. *Coût* : une possibilité retirée sous Windows seulement, alors
    que les plateformes doivent être traitées de la même façon.

    Cette question vous est posée avec la question 10, au départ du lot `entrees-gameinput`, avant
    tout code ; le lot ne fusionne pas avant votre réponse.

12. **(Amendement 14, repris après sa conformité, puis à la passe courte du 30 novembre ; ouverte ;
    Windows et Linux seulement.) Sous Windows et sous Linux, qui dessine les trois boutons d'une
    fenêtre (fermer, réduire, agrandir) dans notre en-tête ?**

    **Reportée (DEC-276) : posée au mainteneur au départ du lot `fenetre-en-tete`, avec la mesure du
    choix (a) faite sur une machine Windows ; rien de la part Windows et Linux de ce lot ne se code
    avant sa réponse ; la part macOS n'en dépend pas.**

    **Ce que cela change pour vous.** L'aspect et le comportement des trois boutons en haut de chaque
    fenêtre de l'éditeur, sous Windows et sous Linux. Sur Mac, rien ne change : ce sont ceux du
    système, comme vous l'avez demandé.

    **Cette réponse peut attendre.** Rien n'est écrit pour cette question avant le travail propre à
    Windows (ou à Linux) ; la machine d'aujourd'hui est un Mac et ne peut rien en montrer. Vous pouvez
    répondre au début de ce travail (choix e).

    **Ce dont il s'agit.** Vous avez demandé que chaque fenêtre de l'éditeur ait notre en-tête, sans
    la barre de titre du système, **avec les boutons du système dedans**. Sur Mac, c'est possible
    tel quel : le système dessine ses trois boutons ronds dans notre en-tête. Sous Windows, le système
    peut dessiner ses vrais boutons dans notre en-tête **à condition que l'image de l'éditeur soit
    transparente à cet endroit** ; cela ne marche qu'avec Direct3D, pas avec Vulkan (les deux façons de
    parler à la carte graphique sous Windows), et cela peut coûter un peu de retard à l'écran (choix
    a). Sous Linux, sans la barre de titre du bureau, il n'existe plus aucun bouton du système, sauf à
    emprunter la bibliothèque d'interface du bureau (question 19). Dans tous les cas, Windows saura que
    ce sont des boutons : le survol du bouton « agrandir » montrera le menu de Windows 11 qui range les
    fenêtres en deux ou trois colonnes, ce que l'éditeur d'Unreal n'obtient pas.

    **Les choix.**
    (a) **Recommandé, à confirmer par une mesure sous Windows avant d'écrire ce travail** : **les vrais
    boutons de Windows**, dessinés par Windows dans notre en-tête, à travers une zone transparente de
    notre image. *Ce que cela change pour vous* : exactement ce que vous avez demandé sous Windows (les
    boutons, leurs couleurs claires ou sombres, leurs animations sont ceux de Windows). *Le coût* :
    l'image de l'éditeur passe alors toujours par l'assemblage que fait Windows de toutes les fenêtres,
    ce qui ajoute **peut-être** une image de retard à l'écran quand l'éditeur n'est pas en plein écran ;
    **ce n'est pas encore mesuré**. Nous le mesurons sur une machine Windows avant d'écrire ce travail ;
    si le retard est réel, nous revenons vers vous avec le chiffre, et vous choisissez alors entre ce
    retard et (b). Avec Vulkan, les vrais boutons ne sont pas possibles : l'éditeur y prendrait (b).
    Sous Linux, comme (b). *Pourquoi nous le recommandons* : c'est ce que vous avez demandé, et son coût
    n'est qu'une supposition tant qu'il n'est pas mesuré ; nous ne recommandons pas contre votre demande
    sur une supposition.
    (b) Nous dessinons les boutons **à l'image de ceux du système de la machine** (sous Windows, ses
    icônes et ses tailles ; sous Linux, l'ordre et la place que règle le bureau, par exemple à gauche
    ou à droite), et Windows les connaît comme les siens. *Ce que cela change pour vous* : des boutons
    qui ressemblent à ceux des autres programmes, sans retard ajouté ; mais **ce ne sont pas les boutons
    du système : cela s'écarte de votre demande**.
    (c) Nous dessinons les boutons **à l'image de l'éditeur web**, les mêmes partout, Windows les
    connaissant de même. *Ce que cela change* : la même apparence partout, mais des boutons qui ne
    ressemblent pas à ceux de Windows ; cela s'écarte de votre demande plus encore que (b).
    (d) Sous Linux seulement, garder la barre de titre du bureau là où il en donne une (certains
    bureaux, pas celui de GNOME), avec notre en-tête dessous. *Ce que cela change* : deux bandes en
    haut de chaque fenêtre, contre votre demande d'un en-tête unique. (Les boutons de GNOME eux-mêmes,
    par sa bibliothèque d'interface, sont le choix (b) de la question 19.)
    (e) Décider au début du travail propre à Windows. *En attendant* : rien n'est écrit pour Windows ni
    pour Linux ; sur Mac, les boutons du système, déjà comme vous l'avez demandé. *Ce que cela change* :
    rien aujourd'hui ; la mesure du choix (a) sera faite d'ici là, et vous déciderez avec le chiffre.

13. **(Amendement 14, repris après sa conformité, puis à la passe courte du 30 novembre ; ouverte ;
    Windows et Linux seulement ; elle remplace aussi les questions 3 et 10 du design de l'interface.)
    Sous Windows et sous Linux, où va le menu de l'application (Fichier, Édition, Fenêtre…)
    maintenant que l'en-tête est le nôtre ?**

    **Reportée (DEC-276) : posée au mainteneur au départ du lot `fenetre-menu-natif` ; rien de la part
    Windows et Linux de ce lot ne se code avant sa réponse ; la part macOS n'en dépend pas.**

    **Ce que cela change pour vous.** Où vous trouvez Fichier, Édition, Fenêtre… dans l'éditeur sous
    Windows et sous Linux. Sur Mac, rien ne change : le menu est dans la barre tout en haut de l'écran.

    **Cette réponse peut attendre.** Rien n'est écrit pour cette question avant le travail propre à
    Windows (ou à Linux) ; la machine d'aujourd'hui est un Mac et ne peut rien en montrer. Vous pouvez
    répondre au début de ce travail (choix e).

    **Ce qu'il faut savoir d'abord.** Vous avez décidé le 30 novembre deux choses : « le menu doit
    être celui du système, jamais dessiné dans l'en-tête », et « un en-tête à nous, sans la barre de
    titre du système ». Sur Mac, les deux vont ensemble (le menu est dans la barre tout en haut de
    l'écran). **Sous Windows, aucune solution ne tient entièrement les deux** : la barre de menus de
    Windows fait partie de la barre de titre que vous avez demandé de retirer. Sous Linux, il n'y a de
    barre de menus du système que sur certains bureaux de Linux, comme KDE, tout en haut de l'écran.
    Chaque option dit ce qu'elle fait de vos deux décisions.

    **Les choix.**
    (a) **Recommandé** : **le menu du système ouvert par le menu de la fenêtre.** Une petite icône de
    l'application, à gauche de notre en-tête, ouvre le menu de fenêtre que Windows donne à toute
    fenêtre (celui de Alt + Espace : Restaurer, Déplacer, Réduire, Fermer), auquel nous ajoutons
    Fichier, Édition, Fenêtre… en sous-menus. Windows prévoit qu'un programme ajoute ses entrées à ce
    menu ; cela demande un court passage de code que le compilateur ne vérifie pas, dans la pièce à
    part qui tient déjà l'en-tête sous Windows (aucune pièce de plus). *Tient vos deux décisions* : les
    listes, leur aspect et leur clavier sont ceux de Windows, un seul en-tête ; **seule une petite
    icône est dessinée par nous**, comme le reste de l'en-tête. *Ce que cela change pour vous* : un
    clic de plus pour atteindre un menu, et pas de mots « Fichier », « Édition » visibles en haut ; au
    clavier, Alt + Espace ouvre ce menu, mais les raccourcis Alt + lettre des menus (Alt + F pour
    Fichier) ne marcheraient probablement pas (à vérifier sous Windows). **Sous Linux** : sur KDE, la
    barre du haut de l'écran ; **sous GNOME, le menu de fenêtre appartient au bureau et nous ne pouvons
    rien y ajouter** : l'icône ouvre alors notre propre menu, dans une petite fenêtre à part, à l'aspect
    de l'éditeur web (ou celui de GNOME si vous choisissez (b) à la question 19).
    (b) Un bouton « menu » dans notre en-tête, qui ouvre le menu déroulant du système avec tous les
    menus dedans. *Tient vos deux décisions, presque* : les listes sont celles du système, mais le
    bouton est dessiné par nous. *Ce que cela change* : comme (a), avec un bouton à nous au lieu de
    l'icône du menu de fenêtre ; sous GNOME, comme (a).
    (c) La barre de menus de Windows, posée par Windows **au-dessus** de notre en-tête. *Tient* votre
    décision sur le menu ; *ne tient qu'à moitié* celle sur l'en-tête : deux bandes en haut de chaque
    fenêtre, la barre de Windows puis la nôtre. Sous Linux, la barre du haut de l'écran là où le
    bureau en a une, rien ailleurs.
    (d) Les mots « Fichier », « Édition »… dessinés dans notre en-tête, chacun ouvrant le menu
    déroulant du système. *Revient en partie sur votre décision du 30 novembre* : c'est le menu
    dessiné dans l'en-tête que vous avez fait retirer de l'aperçu ce jour-là ; seules les listes
    seraient celles du système. Nous ne la recommandons pas.
    (e) Décider au début du travail propre à Windows. *En attendant* : rien n'est écrit pour Windows ni
    pour Linux ; sur Mac, la barre de menus du système, déjà comme vous l'avez demandé. *Ce que cela
    change* : rien aujourd'hui.

14. **(Amendement 14 ; retirée à la reprise.)** La question des bulles d'aide est posée **une seule
    fois**, par le design de l'interface (sa question 14) ; ce design en sert la réponse (14.16).

15. **(Amendement 14, repris après sa conformité ; ouverte.) Les notifications du système (par
    exemple « l'import est fini » quand vous êtes dans un autre programme) : que faire pendant le
    développement, et quand le système les refuse ?**

    **Reportée (DEC-276) : posée au mainteneur au départ du lot `fenetre-alertes-notifications` ; rien
    du paquet ni de l'inscription de développement ne se code avant sa réponse ; le reste du lot n'en
    dépend pas.**

    **Ce que cela change pour vous.** Si vous voyez les notifications du système pendant que l'éditeur
    est en développement, et ce que le moteur pose pour cela sur votre machine.

    **Pourquoi la question.** Sur Mac, une notification n'est acceptée que d'une **application
    rangée dans un paquet** (un dossier d'application, avec son nom et sa signature, c'est-à-dire un
    cachet posé sur le programme qui prouve qui l'a construit et qu'il n'a pas été changé depuis) ; le programme
    lancé tel quel pendant le développement est refusé. Sous Windows, le programme doit s'être fait
    connaître une fois : **une ligne dans le registre de Windows, la base de réglages de Windows pour
    votre compte**. Et sur toute machine, une personne peut avoir coupé les notifications. Dans tous
    les cas, un refus est dit dans la ligne d'état et le journal de l'éditeur, jamais remplacé par une
    fausse notification dessinée (votre règle).

    **Les choix.**
    (a) **Recommandé** : pendant le développement, le moteur range lui-même l'éditeur dans un petit
    paquet pour cette machine (Mac) et fait son inscription (Windows), **la première fois qu'une
    notification est demandée, puis seulement quand le programme a changé**, jamais à chaque
    construction. *Ce que cela change pour vous* : des notifications du système dès le
    développement ; sur Mac, un dossier d'application à côté du programme (quelques kilo-octets, le
    programme n'est pas recopié si le cachet le permet, à vérifier) ; sous Windows, une ligne dans
    le registre de votre compte ; **une commande du moteur retire les deux** quand vous le voulez.
    (b) Pas de paquet ni d'inscription pendant le développement : les notifications ne marchent que
    dans un éditeur installé ; ailleurs, le message va à la ligne d'état. *Ce que cela change* : rien
    de plus sur la machine, mais aucune notification à l'essai.

    **En attendant votre réponse**, le moteur fait (b) : rien n'est posé sur votre machine, et les
    messages vont à la ligne d'état. **Ce n'est pas le choix recommandé** : c'est le plus prudent tant
    que vous n'avez pas dit oui à (a).

16. **(Amendement 14, repris après sa conformité, puis à la passe courte du 30 novembre ; ouverte ;
    Linux seulement.) Sous Linux, avec le système d'affichage récent de Linux (Wayland, celui des
    bureaux GNOME et KDE d'aujourd'hui), comment ouvrir les listes déroulantes et les petites fenêtres
    par-dessus le contenu ?**

    **Reportée (DEC-276) : posée au mainteneur au départ du lot `fenetre-surfaces` ; rien de la part
    Linux de ce lot ne se code avant sa réponse ; la part macOS et Windows n'en dépend pas.**

    **Ce que cela change pour vous.** Si l'éditeur sous Linux est complet tout de suite, et s'il reste
    net sur un écran réglé à 125 % ou 150 %.

    **Cette réponse peut attendre.** Rien n'est écrit pour cette question avant le travail propre à
    Linux ; la machine d'aujourd'hui est un Mac et ne peut rien en montrer. Vous pouvez répondre au
    début de ce travail (choix e, recommandé).

    **Pourquoi la question.** Ce système ne laisse pas un programme placer lui-même une fenêtre à un
    endroit de l'écran : une liste doit être déclarée « attachée » à sa fenêtre, et la version de la
    bibliothèque de fenêtres que nous employons ne sait pas le faire (elle garde pour elle ce qu'il
    faudrait lui demander). **Fait nouveau, trouvé à la passe courte** : sa version suivante, encore en
    essai (publiée en préversion le 24 octobre 2026), sait ouvrir ces fenêtres attachées. L'ancien
    système d'affichage de Linux, fourni à côté sur la plupart des bureaux, le permet aussi.

    **Les choix.**
    (e) **Recommandé** : décider au début du travail propre à Linux. *Pourquoi* : si la version suivante
    de la bibliothèque est publiée d'ici là, le choix (c) n'est plus une attente : un éditeur complet
    et net sous Linux, sans code délicat, au prix du passage à cette version (il touche tout le moteur
    et vous sera demandé à ce moment-là) ; sinon, vous choisirez entre (a), (b) et (c) avec ce qui sera su alors.
    *En attendant* : rien n'est écrit pour Linux ; le réglage provisoire du moteur garde le système
    récent, ce qui revient à (c) ; **ce n'est pas un choix fait pour vous**, seulement le plus prudent
    tant que rien n'est écrit.
    (a) Sous Linux, l'**éditeur** passe par l'ancien système d'affichage, où tout
    marche comme sous Windows ; **un jeu** garde le système récent. *Ce que cela change pour vous* :
    un éditeur complet sous Linux tout de suite ; mais sur un écran réglé à une échelle comme 125 %
    ou 150 %, l'éditeur paraîtra flou (le bureau agrandit son image), ce qui contredit, pour
    l'éditeur sous Linux seulement, notre promesse de ne jamais arrondir l'échelle ; deux écrans
    d'échelles différentes seront moins bien suivis ; et si une machine n'a pas l'ancien système, on
    retombe sur (c).
    (b) Écrire nous-mêmes le morceau qui parle au système récent pour ces fenêtres, en partageant la
    connexion de la bibliothèque de fenêtres. *Ce que cela change* : un éditeur net partout, mais du
    code délicat de plus (une petite part non vérifiée par le compilateur, dans une pièce à part), des
    listes sans tout le comportement du système, et **cela revient en partie sur votre réponse du
    29 novembre** (garder la bibliothèque de fenêtres plutôt qu'écrire nos propres couches de
    fenêtres).
    (c) Attendre que la bibliothèque de fenêtres sache le faire dans une version publiée ; d'ici là,
    sous ce système, les listes déroulantes ne s'ouvrent pas et l'éditeur le dit. *Ce que cela change* :
    rien à écrire, mais un éditeur incomplet sous Linux jusqu'à cette version, dont la date de sortie
    n'est pas connue (sa préversion existe déjà) ; y passer change la bibliothèque pour tout le moteur,
    ce qui vous sera demandé.

17. **(Amendement 14, repris après sa conformité ; ouverte ; elle remplace aussi la question 2 du
    design de l'interface.) Peut-on télécharger les bibliothèques dont ces fenêtres et l'interface
    ont besoin ?**

    **Tranchée le 2026-11-30 (DEC-276 (4)) : oui, lot par lot** ; chaque bibliothèque est contrôlée
    (sa licence et celle de ce qu'elle tire) et **redemandée au mainteneur avant son téléchargement,
    avec son nom, sa source et sa taille** : c'est le critère de départ de chaque lot qui en tire une
    (14.12). Le texte de la question est gardé tel qu'il a été posé.

    **Ce que cela change pour vous.** Ce qui se télécharge sur votre machine, et donc ce que l'éditeur
    sait faire tôt (menus, alertes et notifications du système, placement, traductions, lecteurs
    d'écran).

    **Ce dont il s'agit.** Des bibliothèques libres, toutes prises sur le dépôt public des
    bibliothèques de Rust (crates.io). **Leurs licences sont lues sur leur fiche** : MIT ou Apache,
    et la licence d'Unicode pour les pluriels, toutes de celles que vous admettez déjà (une seule,
    `self_cell`, laisse le choix entre une licence admise et une autre : c'est l'admise qui est
    prise) ; **celles de ce qu'elles tirent à leur tour ne sont pas encore vues** :
    l'outil des licences les contrôle avant que rien n'entre, et s'arrête s'il en trouve une que vous
    n'admettez pas. Les tailles sont celles du téléchargement de chaque bibliothèque seule :
    - déjà sur la machine : `muda` 0.21.2 (les menus, 141 Ko), `rfd` 0.18.0 (les alertes et les
      boîtes « ouvrir / enregistrer », 64 Ko), `x11rb` 0.13.2 (l'ancien système d'affichage de
      Linux, 220 Ko environ), et `parley` 0.13.0 (le texte : former les lettres et couper les
      lignes), déjà employé par l'aperçu, qui **entre maintenant dans le moteur** ;
    - à télécharger, pour le Mac : `objc2-user-notifications` 0.3.2 (les notifications, 12 Ko) ;
      pour Windows et le Mac : `drag` 2.1.1 (glisser un fichier de l'éditeur vers le bureau, 50 Ko),
      `arboard` 3.7.0 (le presse-papiers, 55 Ko) ; pour Windows : `windows-registry` 0.100.0
      (l'inscription pour les notifications, 14 Ko) et peut-être `winsafe` 0.0.29 (des lectures de
      Windows sans code délicat ; taille non relevée) ; pour Linux : `zbus` 6.5.0 (parler au bureau,
      550 Ko) et `ashpd` 0.14.3 (les boîtes de fichiers et notifications du bureau, 136 Ko), et
      `accesskit_unix` 0.24.1 (les lecteurs d'écran sous Linux ; taille non relevée) ;
      pour l'interface, sur tous les systèmes : `taffy` 0.16.1 (placer les éléments à l'écran),
      `accesskit` 0.25.2 et `accesskit_winit` 0.34.2 (ce que lisent les lecteurs d'écran, et son
      lien avec chaque fenêtre ; ce dernier tire une petite pièce par système, dont
      `accesskit_unix` ci-dessus), `fluent-bundle` 0.16 et ce qui l'accompagne (`fluent-syntax`,
      `unic-langid`, `intl-memoizer`, `self_cell` : les traductions de l'interface), `icu_plurals`
      série 2 (les pluriels dans les traductions) ; tailles non relevées ;
      peut-être `muda` 0.22.0 (143 Ko) à la place de 0.21.2 ;
    - **ce qu'elles tirent** (`zbus` et `ashpd` surtout) : taille inconnue aujourd'hui, peut-être
      plusieurs mégaoctets ; elle vous sera dite au départ du premier lot qui les prend.

    **Les choix.**
    (a) **Recommandé** : oui, au départ de chaque lot qui en a besoin, chacune contrôlée avant
    d'entrer, la taille de ce qu'elle tire dite à ce moment. *Ce que cela change pour vous* : les
    fenêtres du système sur les trois systèmes, et une interface qui place ses éléments, se traduit
    et se lit par les lecteurs d'écran.
    (b) Seulement ce qui sert au Mac pour l'instant (`objc2-user-notifications`, `drag`, `arboard`,
    et pour l'interface `taffy`, `accesskit`, `accesskit_winit`, `fluent-bundle` et ce qui
    l'accompagne, `icu_plurals`), ce qui ne sert qu'à Windows ou à Linux plus tard. *Ce que cela
    change* : moins de téléchargement aujourd'hui ; Windows et Linux attendent.
    (c) Rien pour l'instant. *Ce que cela change* : seuls les menus, les alertes et les boîtes de
    fichiers du Mac, et le texte, déjà sur la machine, sont possibles ; l'interface ne peut ni placer
    ses éléments par le moteur, ni se traduire, ni être lue par un lecteur d'écran.

18. **(Amendement 14, repris après sa conformité ; ouverte.) Ces fenêtres du système passent-elles
    devant le reste, comme la première fenêtre ?**

    **Tranchée le 2026-11-30 (DEC-276 (6)) : (b)**, les lots des fenêtres du système dans le moteur
    partent après le premier chantier, devant le reste du deuxième ; DEC-266 et DEC-251 ne bougent pas.

    **Ce que cela change pour vous.** Quand l'aperçu de l'éditeur gagne ses vraies fenêtres (listes,
    menu du clic droit, alertes, notifications du système), et ce que cela retarde.

    **Pourquoi la question.** Aujourd'hui, seuls les travaux qui mènent à la première fenêtre
    passent avant la fin du premier chantier. Ceux de cet amendement (l'en-tête à nous, les listes
    dans de vraies fenêtres, le menu du clic droit du système, les alertes, les notifications)
    attendraient la fin du premier chantier, comme le reste de ce design.

    **Les choix.**
    (a) Ils passent juste après la première fenêtre. *Revient sur deux de vos décisions* : « ne rien
    lancer de neuf tant que ce qui est commencé n'est pas fini » (30 novembre), et « attendre la fin
    du premier chantier pour les pièces propres à Windows et au Mac » (29 novembre). *Ce que cela
    change pour vous* : l'aperçu de l'éditeur gagne ses vraies fenêtres plus tôt ; en échange, ces
    travaux prennent des places d'agents (environ douze lots, chacun avec ses relectures) que le
    reste du premier chantier attend : sa fin recule, de plusieurs jours de travail des agents au
    moins.
    (b) **Recommandé** : ils attendent la fin du premier chantier, dans l'ordre normal, et partent
    tout de suite après, devant le reste du deuxième chantier. *Ce que cela change* : rien ne bouge
    dans vos décisions ; l'aperçu garde ses manques (listes dessinées, pas de menu du clic droit du
    système) jusque-là.

19. **(Amendement 14, ajoutée à la reprise, reprise à la passe courte du 30 novembre ; ouverte ; Linux
    seulement.) Sous Linux, emprunte-t-on la bibliothèque d'interface du bureau pour avoir les vrais
    menus, alertes, bulles et boutons de fenêtre du système ?**

    **Reportée (DEC-276) : posée au mainteneur au départ du premier lot qu'elle touche,
    `fenetre-en-tete` (avec la question 12) ; rien de la part Linux de ce lot ne se code avant sa
    réponse ; la part macOS n'en dépend pas.**

    **Ce que cela change pour vous.** L'aspect des menus du clic droit, des alertes, des bulles d'aide
    et des trois boutons de fenêtre de l'éditeur sous Linux : celui de l'éditeur web, ou celui du
    bureau GNOME.

    **Cette réponse peut attendre.** Rien n'est écrit pour cette question avant le travail propre à
    Linux ; la machine d'aujourd'hui est un Mac et ne peut rien en montrer. Vous pouvez répondre au
    début de ce travail (choix c).

    **Pourquoi la question.** Sous Linux, les menus du clic droit, les alertes, les bulles et les
    boutons de fenêtre « du système » ne sont pas fournis par le système lui-même, mais par la
    bibliothèque d'interface du bureau (celle de GNOME, la plus répandue). Notre bibliothèque de
    fenêtres ne la fait pas tourner. Sans elle, nous montrons les nôtres : menus, alertes et bulles
    chacun dans une petite fenêtre à part (jamais dessinés dans la fenêtre de l'éditeur), boutons de
    fenêtre dessinés dans notre en-tête.

    **Les choix.**
    (a) **Recommandé** : garder les nôtres sous Linux. *Ce que cela change pour vous* : rien à
    ajouter ; sous Linux, menus, alertes, bulles et boutons de fenêtre ont l'apparence de l'éditeur web
    (les boutons à l'ordre et à la place que règle le bureau), pas celle du bureau. *Pourquoi nous le
    recommandons* : le choix (b) demande une bibliothèque sous une licence que vous n'admettez pas pour
    nos bibliothèques ; nous vous le demandons parce que votre règle veut ce que le système offre.
    (b) Emprunter la bibliothèque du bureau de GNOME pour ces seules surfaces. *Ce que cela change* :
    les vrais menus, alertes, bulles et boutons de fenêtre de GNOME ; mais cette bibliothèque est sous
    une licence que vous n'admettez pas pour nos bibliothèques (la même famille que la bibliothèque
    `libudev`, que vous avez admise le 29 novembre **seulement comme bibliothèque fournie par le
    système**) ; elle pèse lourd ; il faut la faire tourner à côté de notre bibliothèque de fenêtres, ce
    qui complique le programme ; et sur KDE, l'apparence serait celle de GNOME.
    (c) Décider au début du travail propre à Linux. *En attendant* : rien n'est écrit pour Linux. *Ce
    que cela change* : rien aujourd'hui.

**Les questions de `gpu.md` dont ce design dépend** (posées par son amendement 2 ; **tranchées par
le mainteneur le 2026-11-29, DEC-252, toutes par l'option (a)**, et portées à `gpu.md` par son
amendement 7 ; ce design s'y accorde par son amendement 2) :
- **question 10** (tvOS et visionOS) : **tvOS 18 et visionOS 2 entrent au plancher** des systèmes
  d'Apple. Ce design y prend le chemin d'iOS (§3.5), sauf la fenêtre, que winit 0.30.13 n'y porte
  pas (W8, écart au §13.1) ; la voie du casque d'Apple a ainsi une couche graphique où s'ouvrir
  (§3.17, « Le casque d'Apple ») ; sa question 8 (le casque) est tranchée de son côté (DEC-251) ;
- **question 11** (une vue qui héberge déjà une couche) : la limite est acceptée (§3.6) ; rien ne
  change ici ;
- **question 12** (une ressource neuve qui montre une image neutre pendant une image) : le délai
  d'une image est gardé ; ce design n'en dépend que par la demande d'image qui suit (§3.12, règle
  de regroupement).

### 13.5 Questions pour le lecteur de specs

1. `presentation-et-latence.md` CL-1 et LAT-F3 : une observation de l'application lancée (DEC-068)
   confirmerait-elle l'âge d'une à deux images du clavier sous macOS ? La comparaison de C-7 et
   l'essai `input_age_same_for_every_kind` s'y adossent.
2. Le nombre d'images de la couche Metal que demande le moteur étudié, et s'il change avec la
   synchronisation (la même que la question 3 de `gpu.md` §13.5) : il fixe la borne calculée publiée
   à côté de C-7.

