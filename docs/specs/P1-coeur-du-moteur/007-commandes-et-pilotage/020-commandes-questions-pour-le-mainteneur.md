# commandes — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 3/3)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier, avec ce que le choix change pour
l'auteur d'un jeu.

**Ce qui reste au mainteneur** : les questions B et C ci-dessous (la question 11 est tranchée par DEC-270, la question 12
par DEC-274, le 2026-11-30). Depuis DEC-224, la question A, la seule confirmation qui
restait depuis DEC-223, est **tranchée le 2026-11-19 par DEC-224, option (a)** (recommandation
suivie) ; son texte reste ci-dessous pour mémoire. Les questions 1 à 6 sont **tranchées** (DEC-108, DEC-113) : leur réponse est écrite sous chacune,
pour mémoire. Les questions 7 à 10 sont **devenues des points à trancher par la mesure**
(M1 à M4 ci-dessus), chacune avec son défaut : elles ne demandent plus le mainteneur, sauf un
budget absolu encore manqué au calme (M1, M2), qui lui revient alors avec la mesure.

A. **« Ajuster module par module » (DEC-113) : comment l'auteur garde ou retire un module à la
   préparation d'un jeu livré.** **Tranchée : (a), DEC-224** — un module se garde ou se retire
   par sa marque dans le projet du jeu ; le design le code ainsi (§3.2.3).
   (a) **recommandé** — par la marque du module dans le projet (`project.module.set`) : par
   exemple `link` gardé en « production » par la marque `all`, sans les textes ; un seul endroit
   pour ce choix, versionné avec le projet ;
   (b) par une option de la commande de préparation, à chaque préparation.
   *Pour l'auteur d'un jeu :* avec (a), son choix est écrit une fois dans le projet et vaut pour
   toutes ses préparations ; avec (b), il le redit à chaque fois, et deux personnes de l'équipe
   peuvent préparer deux jeux différents sans le voir.

B. **Retirer la branche « piste jamais ouverte réveille tel quel » ?** `Registry::wake_service_on` (piste `None`, vers `wake_service_now`) n'a plus de chemin réel : la fin d'un travail de piste exige une piste ouverte. La branche reste, avec son essai, tant que le mainteneur ne décide pas (DEC-264).

C. **Windows : comment faire entrer la prise de domaine Unix (`uds_windows`) dans la boucle de l'hôte ?** `mio` n'offre aucune source pour une prise étrangère sous Windows ; l'entrée sans `unsafe` est impossible. Trois voies : (a) **recommandé** — garder la boucle locale TCP seule jusqu'à une mesure (banc `prep-commandes-socket-windows`) ; (b) une crate-frontière avec `unsafe` et son dossier (DEC-083) ; (c) un fil par connexion à prise bloquante. Tant que le mainteneur n'a pas décidé, TCP sert seul sous Windows (§3.1.1, §3.9.1).

D. **Retenir une fin plus rapide qu'à l'enregistrement, au rejeu d'un script ?** Aujourd'hui `script.run` la compte (`ends_early`) sans la retenir. (a) **recommandé** — laisser ainsi jusqu'à un essai de jeu qui en souffre ; (b) donner à la suite d'un travail rejoué un pas « au plus tôt » que la frontière respecte (une comparaison par fin sur une image).

E. **Relever `job.cancel`, `job.pause` et `job.resume` ?** Ces commandes `immediate` n'entrent pas au relevé ; un travail rejoué va donc à son terme. (a) **recommandé** — relever les commandes `immediate` de classe `control` et traduire un `JobId` par la ligne de son départ ; (b) ne rien changer.

**Les questions déjà tranchées, avec leur réponse** (1 à 6 tranchées, 7 à 10 devenues M1 à M4).
Deux réponses attendues par ce design étaient posées ailleurs : le module `scene` (question
1 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) et le refus d'une écriture de réglage par un système (question 6 de
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) ; les deux suivent le conseil (DEC-108).

1. **Vérifier que nos serveurs MCP et UTCP s'entendent avec les outils de référence**,
   qui ne sont pas en Rust (suite de conformité MCP en TypeScript, bibliothèque UTCP de
   référence en Python sous MPL-2.0) :
   (a) **recommandé** — un agent les lance hors du dépôt, contre l'outil `t3dd`, à chaque
   porte de chantier, et le rapport publie le résultat ; rien n'entre dans le dépôt ;
   (b) les lancer dans la CI comme outils externes ;
   (c) s'en tenir à nos tests en Rust (schémas écrits par nous).
   *Pour l'auteur d'un jeu :* plus on vérifie avec les outils de référence, plus il est
   sûr que son assistant IA, quel qu'il soit, sait piloter le moteur ; rien ne change dans
   son jeu.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Un agent lance les
   outils de référence MCP et UTCP hors du dépôt à chaque fin de chantier, et le rapport
   publie le résultat (§3.12.3, §12).
2. **Le module `link` dans un jeu livré** :
   (a) **recommandé** — pris par défaut dans un nouveau projet, éteint au lancement d'un
   jeu livré, allumé par une option de lancement explicite, local seulement ;
   (b) non pris par défaut : l'auteur l'ajoute pour piloter son jeu ;
   (c) pris et allumé par défaut.
   *Pour l'auteur d'un jeu :* avec (a), il peut faire tester et piloter son jeu livré par
   un script ou une IA en ajoutant une option au lancement, sans que ses joueurs en
   paient le moindre coût ; avec (b), son jeu est un peu plus léger mais il doit penser à
   ajouter ce module pour ses tests ; avec (c), le jeu s'ouvre au pilotage dès qu'il est
   lancé.

   **Réponse du mainteneur (2026-11-17, DEC-113)** : ni (a) ni (b) tels quels. La
   préparation d'un jeu livré propose deux sorties : « test » garde `link`, éteint au
   lancement ; « production » le retire, pour ne pas charger le jeu pour rien. L'auteur
   choisit à chaque préparation et peut ajuster module par module (§3.2, §3.2.3). Que cet
   ajustement soit la marque d'un module dans le projet (`project.module.set`), `link`
   gardé en « production » par la marque `all` et sans textes, est une lecture de
   l'architecte, confirmée par le mainteneur (DEC-224, question A (a)).
3. **Ce que voit un assistant IA quand il se connecte** :
   (a) **recommandé** — une recherche dans le catalogue et une courte liste d'outils
   épinglés, moins de 8 Kio ;
   (b) tout le catalogue d'un coup.
   *Pour l'auteur d'un jeu :* avec (a), son assistant reste rapide et précis même quand le
   moteur a des centaines de commandes ; avec (b), certains assistants voient tout tout de
   suite, mais remplissent leur mémoire de travail et se trompent plus souvent.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Au premier appel,
   une recherche dans le catalogue et une courte liste épinglée (§3.12.2).
4. **Une commande qui efface pour de bon, demandée par une IA** :
   (a) **recommandé** — une personne confirme, dans l'assistant, dans l'éditeur ou au
   terminal ; un lancement de test automatique peut l'autoriser d'avance ;
   (b) une personne confirme, mais seulement dans l'assistant ou dans l'éditeur, jamais au
   terminal ;
   (c) l'IA confirme elle-même.
   *Pour l'auteur d'un jeu :* avec (a), une IA qui ne parle au moteur que par ses outils ne
   peut pas supprimer son travail sans qu'il ait dit oui ; mais une IA à qui il a aussi
   donné un terminal sous son compte peut tout faire à sa place, y compris répondre « oui »
   au terminal ou effacer les fichiers à la main : contre elle, seul un bac à sable de l'IA
   protège, et le moteur le dit franchement. (b) ferme la porte du terminal à cette IA,
   mais un moteur lancé sans fenêtre ne peut alors plus rien confirmer : il faut l'autoriser
   d'avance au lancement. (c) va plus vite mais laisse l'IA détruire sans demander.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Un effacement
   demandé par une IA est confirmé par une personne, dans l'assistant, l'éditeur ou au
   terminal (§3.9.2).
5. **Sous Windows, le pilotage local n'a pas de contrôle de l'utilisateur à l'autre bout
   de la connexion**, quelle que soit la forme du point d'entrée (qui, elle, se tranche
   par la mesure) ; le secret de session reste exigé :
   (a) **recommandé** — l'accepter : la connexion passe par la boucle locale, protégée par
   le secret que seul l'utilisateur peut lire ;
   (b) ajouter ce contrôle par un canal propre à Windows, ce qui demande un appel « non
   sûr » au système (une exception aux règles du code, avec son dossier) ;
   (c) ne pas offrir le pilotage local sous Windows tant qu'il n'est pas mesuré.
   *Pour l'auteur d'un jeu :* avec (a), son jeu se pilote sous Windows comme ailleurs,
   protégé une fois au lieu de deux ; avec (b), protégé deux fois, au prix d'une exception
   dans le code ; avec (c), il ne peut pas piloter son jeu sous Windows.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Sous Windows, pas
   de contrôle de l'utilisateur à l'autre bout : le secret de session suffit (§3.9.1).
   Depuis (DEC-154, DEC-189), la connexion passe par défaut par une socket de domaine Unix dans
   le dossier de l'utilisateur, la boucle locale restant le repli ; la réponse ne change pas :
   le pair n'est pas lu, le secret reste exigé.

6. **Un jeu livré qu'on pilote : avec ou sans les explications des commandes**
   (§3.3.1) :
   (a) **recommandé** — sans, par défaut : le jeu livré garde les noms, les types et les
   limites de chaque commande, et l'outil `t3dd` retrouve les explications dans le
   catalogue de la même version du moteur qu'il a avec lui ;
   (b) avec, toujours, dès que le jeu prend `link` ;
   (c) le projet choisit, sans défaut.
   *Pour l'auteur d'un jeu :* avec (a), son jeu livré est un peu plus léger et un peu
   moins facile à décortiquer, et son assistant IA a quand même les explications tant
   qu'il passe par l'outil du moteur ; avec (b), l'IA les a même sans cet outil, au prix
   de quelques dizaines de kilo-octets.

   **Réponse du mainteneur (2026-11-17, DEC-113)** : les explications suivent la sortie de
   la préparation. Incluses en « test », retirées avec `link` en « production », et
   l'auteur choisit la sortie à chaque préparation (§3.3.1, §3.2.3).

**Questions nées des mesures** (passe de cohérence du 2026-11-19), **devenues des points à trancher
par la mesure** (DEC-223) : elles ne demandent plus le mainteneur. Chacune garde ici sa
recommandation d'alors, qui est devenue le défaut ; le banc et la règle sont au tableau « À trancher
par la mesure » ci-dessus.

7. **Ce que coûte au jeu le réveil de l'outil** (point M1) : recommandation d'alors, (a) remesurer
   au calme et fixer le budget au coût mesuré s'il reste au-dessus de 5 µs ; **corrigé** : le
   budget reste 5 µs, budget absolu ; manqué au calme, il revient au mainteneur avec la mesure.
   **Défaut** : `mio::Waker` ; les options (b) (l'appel sorti du thread du jeu, qui ajoute jusqu'à
   une milliseconde de latence ou un sondage de 0,21 % d'un cœur) et (c) (`unsafe`, écarté par
   DEC-083 tant qu'une voie sûre existe) restent écartées.
8. **La latence du réveil de la forme B** (point M2) : recommandation d'alors, (a) garder B et
   juger l'aller-retour `frame_boundary` ; **corrigé** : le budget de 100 µs reste, budget absolu ;
   manqué au calme, il revient au mainteneur avec la mesure. **Défaut** : B.
9. **Socket de domaine Unix ou TCP pour B** (point M3) : recommandation d'alors, (a) combiner, Unix
   avec des tampons agrandis. **Défaut** : `link.socket_buffer_bytes` = 256 Kio (§9.4) ; la limite
   de macOS, qui était `[à vérifier : commandes-L3]`, est lue au démarrage (`kern.ipc.maxsockbuf`,
   8 Mio sur la machine de mesure, relevé le 2026-11-19), jamais supposée.
10. **La classe du fil du point d'entrée** (point M4) : recommandation d'alors, (a) garder `economy`
   et mesurer `standard` cœurs saturés. **Défaut** : `economy`.
11. **Une action qui ne peut pas se défaire par nature : le moteur l'offre-t-il, et comment ?**
   (posée le 2026-11-30, reprise le même jour avec ses
   exemples). La règle demande que toute commande qui efface ou remplace puisse s'annuler.
   Certaines ne le peuvent pas, quoi qu'on garde. Celles qui sont déjà prévues :
   - **rembobiner une partie de test** (`frame.rollback.restore`, pour une IA qui veut essayer
     autre chose) : ce qui a été joué après le point de retour est perdu ;
   - **retirer le « miroir » d'un essai à deux mondes** (`frame.pairing.destroy`) : rien n'est
     perdu si les deux mondes sont restés égaux ; s'ils ont divergé (justement le défaut qu'on
     cherchait), le monde du miroir est perdu ;
   - **provoquer une panne de la carte graphique pour un essai** (`gpu.crash.simulate`) : le
     moteur s'en remet seul, mais l'image en cours et ce qui n'existait que sur la carte sont
     perdus ;
   - **changer une partie en cours** (retirer un joueur, retirer une entité du monde en jeu) :
     une partie n'a pas d'annulation, comme dans tout jeu ;
   - plus tard : **vider la corbeille** (P4), **effacer sur un service en ligne**.

   Options :
   1. **Recommandé** : oui, comme une exception écrite à la règle, avec une marque « ne se défait
      pas », que l'essai à blanc et le résultat affichent ; ce qui perd le travail d'une personne
      (la corbeille, un effacement en ligne) attend en plus l'accord d'une personne, qu'un agent
      n'obtient que par une option de lancement explicite ; ce qui ne touche qu'une partie en
      cours ou un outil d'essai garde les droits d'aujourd'hui, pour qu'une IA puisse jouer et
      tester. Et là où un retour coûte peu, on le donne quand même : rembobiner garde ce qui a
      été joué après le point de retour (quelques kilo-octets d'actions) et le rejoue à
      l'identique sur demande. Coût : une ligne de règle, une marque, un contrôle ; une
      commande et un peu de mémoire de plus pour le rembobinage.
   2. Oui, comme une exception écrite et marquée, sans retour neuf. Coût : une ligne de règle,
      une marque, un contrôle ; rembobiner reste sans retour.
   3. Non, jamais : ces commandes sont retirées ou refusées. Coût : une IA ne peut plus
      rembobiner une partie, ni provoquer une panne pour éprouver la reprise, ni retirer un
      miroir qui a divergé, ni retirer un joueur ou une entité en jeu ; la corbeille ne se vide
      que d'elle-même, sous des bornes réglables.
   4. Une perte différée : la commande attend un délai réglable, pendant lequel on peut
      l'annuler. Coût : un état de plus à montrer et à rejouer ; rien ne se défait après le
      délai ; une panne ou une partie en cours ne peut pas attendre.

   **Réponse du mainteneur (2026-11-30, DEC-270)** : « Oui, avec avertissement et accord »
   (option 1, posée en mots simples : l'action existe et affiche clairement « ne peut pas être
   annulée » ; si elle fait perdre le travail de quelqu'un, elle demande d'abord son accord, et
   une IA ne peut pas le donner à sa place ; quand garder de quoi revenir coûte peu, le moteur
   le garde quand même). Écrit en règle au §3.4.1 ; §3.3 (`way_back`),
   §3.5.2, §3.9.2 ; l'écart daté du §13 est fermé ; recensement, point 73. Ce que la réponse ne
   tranchait pas a été posé à la question 12, tranchée par DEC-274.

12. **Une commande qui fait perdre le travail d'une personne, lancée par un script ou une IA
   sans personne devant (une intégration continue, une nuit d'essais)** (posée le 2026-11-30). DEC-270 dit qu'une IA ne peut pas donner l'accord ;
   elle ne dit pas si la personne peut le donner **à l'avance**, au lancement. Une commande
   de ce genre existe déjà : `engine.stop {discard_unsaved: true}`, l'arrêt du moteur qui
   abandonne les changements non enregistrés ; d'autres
   viendront avec la corbeille (P4) et l'effacement en ligne.
   Options posées : (1) oui, par une option que la personne tape elle-même au lancement,
   commande par commande ; (2) non, jamais à l'avance ; (3) oui, par la classe entière.

   **Réponse du mainteneur (2026-11-30, vers 15 h 55, DEC-274)** : « Jamais à l'avance »
   (option 2 ; ce qui lui a été dit : une seule action est dans ce cas aujourd'hui, arrêter le
   moteur en jetant les changements non enregistrés ; l'arrêt normal garde toujours une copie
   et reste libre ; le coût : un script ou une IA sans personne devant l'écran ne peut pas
   jeter des changements non enregistrés). **L'accord se donne toujours sur le moment, par une
   personne** ; aucune option de lancement n'est conçue pour le donner, et aucun réglage, aucun
   droit, aucune commande ne le donne d'avance (§3.9.2).

### Ce qui n'a pas pu être vérifié

- La conformité du manuel à UTCP n'est vérifiée que contre notre lecture des pages de la
  spécification ; aucun client UTCP n'a été lancé.
- L'API de `rmcp` (lue sur 3.10.0 ; retenue : `=3.11.0`) n'a été lue qu'en partie (méthodes du gestionnaire, configuration
  du serveur HTTP, transport standard) ; la façon dont un outil émet une progression et
  dont l'extension des travaux se branche est à confirmer au premier lot de `t3dd_mcp`.
- Les chiffres de §6 sont des budgets proposés ; seuls l'aller-retour (sur un serveur d'écho)
  et le réveil ont été mesurés par les bancs préparatoires ; ils ne valent que sur la machine de
  mesure (DEC-105, DEC-148).
- Le coût du plan nul du nœud de lecture n'est pas mesuré (`bench/commandes-latence`).
- La lecture des arguments par `ReflectSeed` (dans `t3dd_reflect`) n'a pas été essayée.
- La forme d'`ExclusiveTask` et de `FrameTask` est lue dans `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`13a337d`),
  non essayée avec une frontière de commandes.
- Que `nix::unistd::getpeereid` (ou `peer_cred` de `tokio`) rende l'identifiant
  d'utilisateur du pair sous macOS 27 : documenté, non essayé.
- Le source de `Thread::unpark` a été lu au commit de la toolchain 1.99.1 ; son coût a été
  mesuré depuis (`prep-commandes-reveil`, machine pas au repos), comme celui de `mio::Waker` de
  la forme retenue. Le tube nommé de `mio` sous Windows n'a pas été lu ; si `mio` 1.2.5 offre une
  socket de domaine Unix sous Windows non plus (§3.1.1).
- Les droits par défaut de `%LOCALAPPDATA%` sous Windows : aucune source lue. Les droits
  0700 de `$TMPDIR` sous macOS : relevés sur la machine de mesure seulement.
- Les comptes de paquets de §3.1.1 viennent de `cargo tree` sur un projet d'essai ; le
  temps de build de chacun est mesuré depuis (`prep-commandes-compilation`, partie D, machine
  pas au repos).
- Écriture de fichiers (§3.4.1) : la durabilité d'un renommage sous macOS quand la commande
  répond (documentation d'Apple non trouvée) ; le remplacement atomique de `MoveFileExW` et
  l'absence de synchronisation de dossier sous Windows (documentation de Microsoft non lue sur
  ce point) ; le verrou de `File::try_lock` n'a été essayé que sous macOS, et le fait qu'un
  verrou soit rendu à la mort du processus n'a pas été essayé (documenté pour `flock`) ; un
  lien dur suivi d'un renommage sur APFS n'a pas été essayé.
- Que `sync_all` d'un dossier rende ses entrées durables sous APFS : aucune documentation
  d'Apple trouvée. Qu'aucun nettoyage de Windows ne vide `%LOCALAPPDATA%` : non sourcé.

