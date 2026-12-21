# gpu — 13. Écarts, risques, questions ouvertes … 13.5 Questions pour le lecteur de specs (partie 2/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 13.4 Questions pour le mainteneur

Les questions 1 à 9 sont **toutes tranchées** par le mainteneur le 2026-11-27 (DEC-241, DEC-242) :
sa réponse suit chaque question, et les options non retenues restent écrites, comme écartées.
Les questions 10, 11 et 12 (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md) : le plancher de tvOS et de visionOS ;
la vue de fenêtre qui héberge déjà une couche ; l'image neutre sous Metal) sont **tranchées** le 2026-11-29 (DEC-252). Les questions 13 et 14 (amendement [`023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image`](amendements/023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image.md) ; la question 13 reprise par le amendement [`024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords`](amendements/024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords.md) ligne 3) sont **ouvertes**, posées au retour du mainteneur. Recommandation en premier, sauf aux questions 3 et 8, qui n'en avaient pas (la conduite
du chantier ; la règle du projet contre son coût) ; pour chacune, en une phrase simple, ce que le
choix change pour vous.

1. **Quelles liaisons Vulkan, puisque `ash` 0.38 n'a pas les extensions décidées ?** Ce que ça
   change pour vous : sur Windows, Linux et Android, le moteur a tout de suite le mode de
   liaison le plus rapide décidé en DEC-158, ou il l'attend.
   (a) **Recommandé** : `tracel-ash`, dérivée entretenue par une entreprise, à version exacte,
   derrière la crate-frontière Vulkan, et retour à `ash` dès qu'il publie : seule la
   crate-frontière dépend du choix. (b) `jay-ash`, plus à jour mais tenue par une personne et
   changeante chaque semaine. (c) `vulkanalia`, générée du registre, tenue par une personne,
   moins à jour (février 2026), avec une API à elle : changer plus tard réécrirait la
   crate-frontière. (d) Générer nos propres liaisons depuis le registre de Khronos par une
   commande de l'outillage : aucune dépendance de tiers, un lot de plus. (e) Rester sur `ash`
   0.38 et mettre le tampon de descripteurs en tête jusqu'à sa prochaine publication : contraire
   à DEC-158.
   **Réponse du mainteneur (DEC-241)** : (a), `tracel-ash` 0.39.5 à version exacte, derrière la seule crate-frontière Vulkan (§10) ; (b) à (e) sont écartées.
2. **Que faire quand la carte graphique « se perd » (pilote planté, carte retirée) ?** Ce que
   ça change pour vous : le joueur garde sa partie après une courte coupure de l'image, ou le
   jeu s'arrête proprement.
   (a) **Recommandé** : écrire le rapport, puis rallumer le module `gpu` et ceux qui en
   dépendent, au plus `gpu.lost.max_reopens` fois par session (3 par défaut) ; la durée de la
   coupure se mesure par l'essai `device_lost_reopens_modules` sur la machine de mesure, aucun
   chiffre n'est promis avant. (b) Écrire le rapport et arrêter proprement le jeu.
   **Réponse du mainteneur (DEC-241)** : (a), rouvrir et continuer (§3.21) ; (b) reste une valeur de `gpu.lost.policy`, sans être le défaut.
3. **Le code de P2 peut-il partir avant la porte de P1 ?** (DEC-240 demande de poser la
   question à cette première porte de P2.) Ce que ça change pour vous : l'image d'essai à
   l'écran arrive plus tôt, contre des agents de plus qui compilent en même temps que la fin de
   P1. Les faits, pour décider (§14 : ce que chaque lot emploie de P1) : `metal-pont-L1`,
   `vulkan-pont-L1` et `d3d12-pont-L1` n'emploient **rien** de P1 ; `gpu-L1` emploie
   `t3dd_module` (`ModuleDefinition`, `PreparedModule`, `RunningModule`,
   `ModuleDeclarations`), qui n'est **pas encore** dans le code de `develop` le 2026-11-27 ; les
   autres types de P1 que le chemin du premier aperçu emploie y sont déjà (liste au §14).
   Aujourd'hui, la neuvième place de DEC-240 ne sert qu'à un agent qui ne compile rien.
   (a) Les crates-frontière seules partent avant la porte de P1 : elles n'attendent rien de P1 ;
   cela demande une place qui compile, prise sur les huit de DEC-238 ou ajoutée par vous en
   changeant DEC-240. (b) Les crates-frontière et `gpu-L1` à `gpu-L4`, dès que `t3dd_module` est
   fusionné : même demande de place, et ces lots suivent les lots de P1 qu'ils emploient.
   (c) Attendre la porte de P1 pour tout le code de P2 : rien ne change à DEC-240.
   Ce design ne recommande rien ici : c'est une décision sur la conduite du chantier.
   **Réponse du mainteneur (DEC-241)** : (a), les trois crates-frontière seules partent avant la porte de P1, sur deux places de plus (DEC-242), la crate Metal en premier (§14) ; (b) et (c) sont écartées.
4. **Quels Mac et iPhone au minimum : quelle famille de GPU Apple, et les Mac à processeur
   Intel (famille Mac2), absents des tables de fonctionnalités d'Apple de 2026 ?** Ce que ça
   change pour vous : la liste des Apple qui lancent le jeu, contre des lots de plus pour les
   plus anciens. (a) **Recommandé** : famille Apple7 au moins (la recommandation de l'étude GPU,
   que DEC-158 n'a pas fixée), Mac à processeur Intel refusés par leur nom ; on rouvre la
   question si une machine de mesure de ce genre arrive. (b) Apple6 au moins : quelques chemins
   Metal 3 de plus, conçus sans être mesurés. (c) Écrire aussi le chemin Metal 3 à mémoire
   séparée des Mac Intel : quelques lots de plus, conçus sans être mesurés.
   **Réponse du mainteneur (DEC-241)** : (a), famille Apple7 au moins, Mac à processeur Intel refusés par leur nom (§3.6) ; (b) et (c) sont écartées.
5. **Quelle version minimale des systèmes Apple ?** Ce que ça change pour vous : les
   utilisateurs d'un macOS ou d'un iOS plus ancien ne peuvent pas lancer le jeu, contre un
   chemin Metal 3 plus simple. Faits lus (A13) : les ensembles de résidence demandent macOS 15
   et iOS 18 ; l'attente bornée d'un événement partagé, macOS 12 et iOS 15 ; Metal 4, macOS 26
   et iOS 26. (a) **Recommandé** : macOS 15 et iOS 18 au moins : le chemin Metal 3 a toujours
   ses ensembles de résidence, et la déclaration de nos tas par encodeur n'a pas à être écrite.
   (b) macOS 12 et iOS 15 : le chemin Metal 3 déclare ses tas par encodeur, un morceau de lot
   de plus. (c) macOS 26 et iOS 26 seulement : plus de chemin Metal 3 du tout, contraire à
   DEC-158.
   **Réponse du mainteneur (DEC-241)** : (a), macOS 15 et iOS 18 au moins (§3.6, §3.7) ; (b) et (c) sont écartées.
6. **Le module `offload` (qui déplace du travail entre processeur et carte graphique) est-il
   pris par défaut dans un nouveau projet ?** Ce que ça change pour vous : un nouveau jeu
   profite tout de suite du temps libre de la carte graphique, contre un module de plus dans le
   jeu livré tant que l'auteur ne le retire pas. (a) **Recommandé** : oui, actif par défaut ;
   éteint, il ne coûte rien, et sans tâche à double version il ne lit que deux compteurs par
   image ; il faut alors amender `core.md` (§13.6). (b) Non : l'auteur le prend quand il a du
   travail à déplacer.
   **Réponse du mainteneur (DEC-241)** : (a), actif par défaut ; l'amendement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` est demandé mot pour mot (§13.6).
7. **Quel seuil pour C-5, la scène immobile, côté carte graphique ?** La règle 05 vous le fait
   fixer. Ce que ça change pour vous : quand rien ne bouge, la carte graphique ne travaille
   (presque) pas, ce qui économise la batterie et la chaleur, et le banc le vérifie à chaque
   porte. (a) **Recommandé** : sans redessin, 0 soumission, 0 réveil du fil de veille et 0 µs de
   carte graphique par seconde ; avec redessin à la cadence de l'écran, au plus une soumission
   par image présentée et au plus 2 % de la période en temps de carte graphique (la copie ou la
   passe de sortie). (b) Seulement « sans redessin » ; le cas avec redessin se fixe en P3, avec
   le renderer.
   **Réponse du mainteneur (DEC-241)** : (a), les deux seuils (§12) ; (b) est écartée.

8. **Une barrière oubliée dans une passe : la refuse-t-on aussi en production ?** Ce que ça
   change pour vous : soit le jeu livré ne paie rien de plus, mais une erreur d'écriture des
   coupures (par le render graph ou par un module qui enregistre lui-même une passe) peut,
   d'après les spécifications, faire faire au pilote n'importe quoi, jusqu'à l'arrêt du jeu ;
   soit on paie un petit contrôle à chaque image, ou on change qui écrit les coupures, et cette
   erreur devient impossible pour tout ce qui est déclaré. **Ce que disent les spécifications
   lues** (§10, table par classes) : sous Vulkan, une dépendance manquante est une course, que
   les applications « doivent » éviter, et un emploi incorrect de l'API a un comportement
   « indéfini, qui peut aller jusqu'à l'arrêt du programme » ; sous Direct3D 12, les états
   doivent concorder, sans conséquence écrite ; Metal 4 laisse les dangers à l'application.
   Ce design ne recommande rien : c'est la règle du projet (aucune fonction sûre ne mène à un
   comportement indéfini) contre son coût.
   (a) **Une limite déclarée**, vérifiée seulement en développement par le vérificateur strict :
   aucun coût en production. D'après les textes lus, elle **laisse une fonction sûre mener
   l'API à un comportement indéfini** (Vulkan l'écrit ; Direct3D 12 ne dit pas la conséquence) :
   elle enfreint la règle du projet, et ce choix serait une exception écrite à cette règle.
   (b) **Un contrôle des accès déclarés gardé en production** : à la soumission, en série, pour
   chaque ressource déclarée par l'en-tête d'une passe, une lecture de son dernier accès (étage,
   accès, file), deux ou trois comparaisons contre les coupures reçues, une écriture : environ
   cinq opérations par ressource déclarée et par passe (estimation : 50 passes de 10 ressources,
   quelques milliers d'opérations par image, non mesuré). Il ne voit pas un accès **non
   déclaré** (un shader qui lit par indice une ressource que la passe n'a pas déclarée), qui
   reste dans la classe « ce que fait la carte ».
   (c) **Les coupures ne s'écrivent plus à la main** : `PassRecorder::cuts` cesse d'être public ;
   la frontière déduit elle-même les coupures des accès que chaque passe déclare, une fois par
   graphe compilé (hors image : le travail que le render graph fait déjà à sa compilation passe
   dans la frontière), et rend un plan validé ; chaque bande porte le rang de sa passe dans ce
   plan, et la soumission vérifie que la suite soumise est celle du plan : une comparaison par
   bande en régime. Ce n'est pas tout à fait sans coût : un graphe qui change à chaque image se
   recompile à chaque image, et ce coût entre alors dans l'image ; il ne voit pas non plus un
   accès non déclaré ; et il demande l'accord de `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, qui cède le calcul des
   coupures. **Elle demande aussi une seconde exception, à une autre règle** : les
   crates-frontière n'ont « aucune logique du moteur » (`07-conventions-rust.md`) ; déduire les
   coupures des accès déclarés, c'est le calcul du render graph, qui entrerait dans les trois
   crates-frontière. Vous liriez donc deux exceptions à vos règles, ou aucune selon la voie.
   **Ce que la voie (c) changerait dans ce design**, si elle était choisie : `PassRecorder::cuts`
   et le type `SyncCut` (§4) cessent d'être publics ; le format des bandes (§3.10) n'a plus de
   mots de coupures écrits par l'appelant, mais le rang de la passe dans le plan validé ; le
   §13.6 ne demande plus à `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` d'émettre les coupures, mais de donner à la couche
   son graphe compilé (passes, ressources, accès déclarés, ordre) et de recevoir le plan validé ;
   la chaîne des dispositions du §3.9 devient une partie du plan ; les lots touchés sont
   `gpu-L3` (format des bandes, vérification du plan à la soumission), `gpu-L5` (le
   vérificateur ne juge plus que les accès non déclarés qu'il voit en développement), les lots
   L1 des trois crates-frontière (le calcul du plan), et les lots du render graph.
   La même question couvre la part de même nature de la classe « ce que fait la carte » (accès
   hors bornes sans robustesse, case lue pendant sa mise à jour, indice du niveau 2 qu'un autre
   shader récrirait après notre noyau, P144) : aucune des trois voies ne la
   ferme ; seules les fonctions de robustesse des API, demandées partout où elles existent, la
   bornent.
   **Réponse du mainteneur (DEC-241)** : (b), le contrôle des accès déclarés gardé en production (§3.9) ; (a) et (c) sont écartées. Ce qu'il ne voit pas (un accès non déclaré) reste la limite connue du mainteneur.

9. **Relit-on, au lancement suivant, le cache de pipelines que le pilote a produit sur la
   machine du joueur ?** Ce que ça change pour vous : relu, le jeu démarre vite et ne saccade pas
   en recompilant ses pipelines à chaque lancement ; pas relu, chaque lancement recompile au
   chargement ce que les archives préparées ne couvrent pas. **Ce qui est tenu dans les deux
   cas** : la frontière seule écrit et relit le fichier, n'y écrit que des octets rendus par
   l'API, et un fichier abîmé, tronqué ou d'une autre carte donne un cache vide (§3.14). **Ce
   qui ne l'est pas** : un fichier modifié exprès, avec son empreinte refaite, par un programme
   ou par du code du jeu qui écrirait ce dossier par le système de fichiers ; sous Vulkan, ces
   octets « doivent » venir de l'API, et un emploi incorrect a un comportement indéfini. C'est la
   même confiance que celle faite au binaire du jeu et aux caches que les pilotes gardent
   eux-mêmes sur ce disque.
   (a) **Recommandé** : le relire, et déclarer cette limite comme la confiance faite aux
   fichiers installés et au dossier de cache de l'utilisateur ; le temps de lancement gagné
   n'est pas mesuré (`bench/pipelines-chargement`, à froid contre à chaud, le chiffrera).
   (b) Ne jamais le relire : la règle tient à la lettre ; chaque lancement recompile au
   chargement les pipelines que les archives préparées ne couvrent pas (sous Vulkan et
   Direct3D 12, presque tous, puisque leurs binaires dépendent du pilote) ; le temps ajouté
   n'est pas mesuré (même banc).
   **Réponse du mainteneur (DEC-241)** : (a), le cache est relu et la limite déclarée (§3.14) ; (b) est écartée.

10. **(Tranchée le 2026-11-29, DEC-252 ; posée par le amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 12.) Le moteur s'ouvre-t-il sur Apple TV (tvOS) et sur le
    casque d'Apple (visionOS) ?** Ce que ça change pour vous : un jeu fait avec le moteur peut
    tourner, ou non, sur ces deux appareils ; aujourd'hui, la couche graphique y refuse de
    démarrer, en le disant. Le plancher validé (DEC-241) ne nomme que macOS 15, iOS 18 et
    iPadOS 18.
    (a) **Recommandé** : ajouter **tvOS 18 et visionOS 2**, sous la même famille de carte
    (Apple7). Raisons : les ensembles de résidence, qui fondent le plancher actuel, existent dès
    ces versions (fiche `MTLResidencySet`, lue le 2026-11-27) ; le chemin visionOS est déjà
    décidé, écrit avec OpenXR et bloqué sans appareil (DEC-184, DEC-142) ; aucune fonction n'est
    absente faute d'une machine (DEC-142). Ce que cela demande au reste du design :
    - la table des chemins (§3.5) : sa colonne d'Apple devient « macOS, iOS, iPadOS, tvOS,
      visionOS (Metal) » ;
    - la poignée de fenêtre (§3.20, P169) : la sorte UIKit est acceptée aussi sous tvOS et
      visionOS, avec la même attache en sous-couche (P170) ;
    - `APPLE_SYSTEM_FLOOR` prend les deux versions ; `APPLE_BUFFER_COPY_ALIGNMENT` est déjà la
      valeur la plus stricte, partout (§9) : rien à changer ;
    - le jeu de conformité tourne sur ces systèmes quand une machine les porte ; d'ici là,
      conçu sans être mesuré ;
    - le code `gpu.system_floor_undecided` est retiré, et les passages qui disent « non décidé »
      sont repris : §3.6 (plancher), §9 (constantes et codes), §13.1, P2, F2 et l'essai
      `undecided_apple_system_is_refused_by_name`, qui devient un essai du plancher ;
    - ce que la famille Apple7 laisse de côté sur ces appareils : d'après la fiche des familles
      (*Metal Feature Set Tables*, page 2, lue), une puce A12 est Apple5 et une A15 est Apple8 ;
      un appareil à puce A12 reste donc refusé. Quels modèles d'Apple TV portent quelle puce
      n'est pas vérifié ici.
    (b) Garder le plancher de DEC-241 : tvOS et visionOS restent refusés par leur nom
    (`gpu.system_floor_undecided`) ; le chemin visionOS de DEC-184 n'a pas de couche graphique
    où s'ouvrir tant que (b) tient. Rien d'autre ne change.
    **Avant la réponse** : (b) s'appliquait, sans constante de version pour ces deux
    systèmes dans le code.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), tvOS 18 et visionOS 2 entrent au plancher, sous la même famille de carte (Apple7) ; conçus sans être mesurés tant qu'aucun appareil ne les porte ; portée au corps par le amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) (§3.5, §3.6, §3.20, §9, §13.1, P2, P169, P170, F2) ; (b) est écartée.
11. **(Tranchée le 2026-11-29, DEC-252 ; posée par le amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 17.) Sous macOS, que faire d'une vue de fenêtre qui porte
    déjà une couche posée par son propriétaire ?** Ce que ça change pour vous : le moteur dessine
    dans sa propre petite vue, posée sous les autres vues de la fenêtre ; une vue qui « héberge »
    déjà sa propre couche ne doit pas recevoir de vue en plus (règle d'Apple), et rien ne permet
    de la reconnaître. La bibliothèque de fenêtres retenue (`winit` 0.30.13, code lu) ne fait pas
    de telles vues.
    (a) **Recommandé** : accepter la limite, dite au §3.20 et au §13.2. Raison : la bibliothèque
    retenue n'en fait pas, et un éditeur pose ses vues à côté de celle du moteur. Coût : rien.
    (b) Demander à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` que la couche des fenêtres crée, pour chaque surface, une vue
    faite pour elle, que le moteur reçoit : la limite disparaît. Coût : une vue de plus que
    `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` crée et tient, et un amendement de ce design-là.
    **Avant la réponse** : (a) s'appliquait.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), la limite est acceptée, dite au §3.20 et au §13.2 ; (b) est écartée.
12. **(Tranchée le 2026-11-29, DEC-252 ; posée par le amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 11.) Sous Metal, une ressource neuve peut-elle montrer une
    image neutre pendant une image ?** Ce que ça change pour vous : sur Mac et iPhone, une texture
    ou un tampon de grande taille, créé à part (hors des grands blocs de mémoire), n'est
    utilisable par la carte qu'après le point de service qui suit sa création. Sous Windows,
    Linux et Android, pas de délai. Les ressources du graphe de rendu, placées dans les grands
    blocs, ne sont pas touchées.
    (a) **Recommandé** : garder ce délai, dit au contrat.
    - Ce que voit le joueur : si la ressource sert dans l'image même où elle est créée, cette
      image montre une texture neutre à sa place (ou ne fait pas la copie qui la remplit), puis
      l'image suivante, demandée tout de suite, est juste ; une ressource chargée en fond avant
      d'être employée, le cas ordinaire, ne montre rien de tel.
    - Ce que cela coûte : rien sur le chemin d'une image ; quand c'est arrivé, un réveil par
      création et une image de plus, une fois.
    - Raison : c'est la seule option sans aucun coût par image ; le délai ne touche que les
      grandes ressources propres employées dans l'image de leur création, et l'appelant peut le
      voir (`buffer_state`, `texture_state`).
    (b) Un ensemble de résidence porté par chaque lot, pour les seules commandes qui nomment la
    ressource (copie vers elle, cible).
    - Ce que voit le joueur : la copie qui remplit la ressource se fait dès l'image de création ;
      les shaders qui la lisent par indice voient encore la texture neutre pendant une image.
    - Ce que cela coûte : par lot qui nomme une ressource neuve, une validation d'ensemble et son
      attache à la soumission (non mesuré, `bench/gpu-soumission`) ; une liste bornée par lot et
      un compte par ressource, en mémoire.
    - Ce que cela rouvre : §3.8 (la règle), §3.10 (les pièces d'un lot portent leur ensemble),
      P27 et P180 (le rendu d'une ressource tenue par l'ensemble d'un lot), la seconde partie de
      `metal-pont-L1`, ses essais.
    (c) Un ensemble de résidence par file, que chaque soumission vide de ses ressources neuves
    sous son jeton.
    - Ce que voit le joueur : rien, aucun délai.
    - Ce que cela coûte : une lecture atomique par soumission et par file, toujours ; une
      validation d'ensemble par soumission dans une image qui crée une telle ressource (non
      mesuré, `bench/gpu-soumission`).
    - Ce que cela rouvre : P29 et P175 (les méthodes de cet ensemble ne sont plus appelées par le
      seul point de service, mais par la soumission sous le jeton de sa file, qui le possède),
      P180, P183, §3.11 (la soumission), §3.12 (le retrait, fait sous le jeton au point de
      service), la seconde partie de `metal-pont-L1`, ses essais ; un mécanisme de plus.
    **Avant la réponse** : (a) s'appliquait.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), le délai d'une image est gardé pour une grande ressource créée à part sous Metal, dit au contrat (§3.8, `buffer_state`, `texture_state`) ; (b) et (c) sont écartées.

13. **(Posée le 2026-12-05 par le amendement [`023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image`](amendements/023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image.md), ligne 6 ; reprise le même jour par le amendement [`024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords`](amendements/024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords.md),
    ligne 3.) Retire-t-on le réglage de la longueur du nom d'une carte dans le journal,
    `gpu.adapter.name_bytes`, qui n'a plus d'objet ?** Ce que ça change pour vous : quand le moteur
    refuse une carte graphique (trop ancienne, ou qui tourne sur le processeur), il écrit pourquoi
    dans le journal, puis le nom de la carte sur une seconde ligne. Le nom y paraît entier, jusqu'à la longueur que règle déjà `name.max_bytes` pour tous les noms
    (255 octets par défaut) ; un nom plus long est coupé à cette longueur, la carte gardée. Le réglage `gpu.adapter.name_bytes`
    promettait de choisir où couper ce nom : il n'y a plus rien à couper.
    (a) **Recommandé** : le retirer.
    - Ce que vous voyez : la raison du refus et le nom de la carte, entiers.
    - Ce que cela coûte : rien.
    - Raison : un réglage qui ne change rien serait trompeur, doublerait `name.max_bytes`, et serait
      du code mort.
    (b) Le garder écrit au design, sans l'écrire dans le moteur, pour un usage à venir.
    - Ce que vous voyez : la même chose qu'en (a).
    - Ce que cela coûte : une ligne du design sans effet, et un écart qui reste ouvert.
    **Avant la réponse** : le réglage n'est pas écrit ; l'écart est suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.

14. **(Posée le 2026-12-05 par le amendement [`023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image`](amendements/023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image.md), ligne 1.) Quand on baisse à la main le nombre de
    réserves de commandes d'une file (`gpu.pools.max_per_queue`), que doit-on perdre d'abord ?**
    Ce que ça change pour vous : rien avec les valeurs par défaut. Si quelqu'un baisse ce réglage,
    le moteur doit renoncer à quelque chose : soit encoder chaque image avec moins de fils en même
    temps (l'image reste entière, elle prend un peu plus de temps à préparer), soit garder moins
    de réserve pour les moments de pointe (là, une image peut être sautée).
    (a) **Recommandé** : moins de fils en même temps (ce que fait le amendement [`023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image`](amendements/023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image.md)).
    - Ce que vous voyez : sous un réglage trop bas, des images un peu plus lentes à préparer,
      jamais une image sautée pour cette raison.
    - Ce que cela coûte : rien de plus ; le moteur sait le faire sans connaître le nombre de fils.
    - Raison : une image plus lente se voit moins qu'une image sautée.
    (b) Moins de réserve pour les pointes, comme le promettait d'abord le design.
    - Ce que vous voyez : sous un réglage trop bas, l'encodage reste aussi rapide, mais une image
      peut être sautée lors d'un pic.
    - Ce que cela coûte : faire savoir au module graphique combien de fils travaillent vraiment
      (un changement de l'ordonnanceur et un lot de plus).
    **Avant la réponse** : (a) s'applique ; l'écart est suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.

### 13.5 Questions pour le lecteur de specs

1. `rhi.md` §6 dit l'acquisition de l'image Metal faite sur le fil qui encode les commandes natives, « établi par
   la chaîne d'appels plutôt que par une exécution » : une observation de l'application
   lancée (DEC-068) le confirmerait-elle ? Le design s'en garde de toute façon (§3.20) ; la
   comparaison de latence (C-7) en dépend.
2. `rhi.md` RHI-F13 : les signets du rapport d'erreur d'encodeur viennent-ils des groupes de
   débogage ? Utile pour dire, au rapport de P2, ce que le moteur étudié rapporte d'une panne
   Metal face à nos marqueurs.
3. `presentation-et-latence.md` : quel est le nombre d'images de la couche Metal que le moteur
   étudié demande, et change-t-il avec la synchronisation verticale ? Il fixe la latence de
   comparaison de C-7.

