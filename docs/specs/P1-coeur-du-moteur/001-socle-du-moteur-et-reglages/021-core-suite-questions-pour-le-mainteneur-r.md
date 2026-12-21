# core — 13. Écarts, risques, questions ouvertes … Réponses du mainteneur (2026-11-17) : ce qui a changé, et où (partie 3/3)
Index : [core.md](001-core-sommaire-et-validation.md)

**Questions pour le mainteneur** (recommandation en premier ; pour chacune, ce que le choix
change pour l'auteur d'un jeu). **Les seize sont tranchées** ; elles restent ici avec leur
réponse, pour la trace. Les questions 17 et 18, nées de la préparation de la validation, sont
tranchées aussi (DEC-224, au début du §13) : **il ne reste aucune question au mainteneur** :

1. **La bibliothèque de maths de Trillion3D.** Son manifeste déclare une licence
   « non commerciale » (`PolyForm-Noncommercial-1.0.0`), que la liste blanche refuse, et elle
   vit hors de ce dépôt. *Pour l'auteur d'un jeu* : c'est elle qui garantit qu'un jeu exporté
   vers le web calcule exactement comme dans le moteur natif. Si le banc des maths la garde
   pour ce rôle : (a) **recommandé** : vous la publiez sous une licence permissive (MIT ou
   Apache-2.0), à une version fixée, et seul le module de maths en dépend ; (b) vous la versez
   dans ce dépôt comme une partie du moteur, sous nos noms et nos règles ; (c) on s'en passe et
   on réécrit chez nous le calcul identique au web.

   **Réponse du mainteneur (2026-11-17, DEC-109)** : (b). Si le banc des maths la garde, il
   la verse dans ce dépôt, dans `t3dd_math`, sous nos noms et nos règles, chaque emprunt relu
   et rien de ce qu'elle tient de l'app de référence ; elle n'est ni publiée sous licence libre ni prise
   en dépendance.

   **Remplacée par DEC-122 (2026-11-17, sur les résultats de `prep-maths`)** : rien n'est
   versé. Le cœur prend, calcul par calcul, la forme la plus rapide mesurée ; seules quatre
   méthodes de la bibliothèque, plus rapides hors du bruit, sont réécrites sous nos noms
   (§3.11.4, « Les méthodes réécrites ») ; l'égalité avec le web se traite à l'export
   (exigence ci-dessus). Plus rien n'est à reposer sur ce point, ni sur la licence de fdlibm.
2. **« On doit être intelligent »** (DEC-101). *Pour l'auteur d'un jeu* : le moteur lui dit
   quels modules il peut retirer pour un jeu plus léger, et lequel ajouter quand une scène en
   a besoin. (a) **recommandé** : les deux ; (b) seulement le module manquant, au chargement
   d'une scène ; (c) rien de plus que le jeu par défaut.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Le moteur conseille dans les deux
   sens : retirer un module qui ne sert pas, ajouter celui qui manque (§3.10).
3. **Comment un projet choisit ses modules.** *Pour l'auteur d'un jeu* : avec (a), ajouter un
   module, c'est une commande, et le moteur n'a pas à être recompilé ; avec (b), c'est cocher
   une option du moteur, qui se recompile à chaque changement. (a) **recommandé** : le jeu
   dépend des modules qu'il choisit, par une liste que l'outil `t3dd` génère ; (b) une option
   par module dans le moteur.

   **Réponse du mainteneur (2026-11-17, DEC-110)** : (a), et dans l'éditeur, une fenêtre qui
   liste les modules avec un interrupteur chacun. Derrière elle, la liste générée par
   l'outil, sans recompiler le moteur ; chaque clic est une commande (§3.6, §9 « Dans
   l'éditeur »).
4. **Quatre parties de plus dans le socle et l'outillage.** *Pour l'auteur d'un jeu* : rien ne
   change dans ce qu'il écrit ; avec (a), une modification du cœur du moteur se recompile plus
   vite. (a) **recommandé** : les accepter ; (b) tout regrouper.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Les quatre crates sont acceptées :
   `t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`.
5. **Les temps de compilation promis.** *Pour l'auteur d'un jeu* : c'est l'attente entre une
   modification et un moteur prêt à relancer. (a) **recommandé** : moteur complet en moins de
   90 s, cœur en moins de 20 s, une partie isolée en moins de 5 s, corrigés au rapport de P1
   sur la première mesure ; (b) n'en promettre qu'après la mesure.

   **Réponse du mainteneur (2026-11-17, DEC-111)** : (b). Aucun temps n'est promis avant
   d'être mesuré ; l'objectif est « le plus rapide possible ». Les seuils se fixent au
   rapport de P1, après la première mesure, et lui sont soumis ; C-1 reste le critère du
   brief (§12).
6. **Les modules pris par défaut dans un nouveau projet.** *Pour l'auteur d'un jeu* : c'est
   ce qu'il a sans rien faire ; il retire ce dont il n'a pas besoin. (a) **recommandé** :
   fenêtre, entrées, carte graphique, shaders, rendu, géométrie, matériaux, éclairage,
   mise à l'échelle de l'image, niveaux de rendu, ombres, ciel, image finale, assets,
   lecture des fichiers, chargement progressif, physique, animation, son, interface des jeux,
   code de jeu et le pilotage par un outil (`link`) ; laissés de côté, avec la raison :

   | Laissé hors du défaut | Raison |
   |-----------------------|--------|
   | lumière indirecte | le plus coûteux pour la carte graphique ; votre exemple d'un projet qui ne l'embarque pas ; s'ajoute d'une commande |
   | géométrie virtualisée | ne paie que pour des scènes très denses ; lourde en mémoire et en compilation |
   | ombres virtuelles | va avec la géométrie virtualisée ; les ombres classiques sont dans le défaut |
   | texturing virtuel | ne paie que pour des textures plus grandes que la mémoire |
   | monde découpé en zones | ne sert qu'aux mondes plus grands que ce qui tient en mémoire |
   | réseau | seulement pour un jeu en réseau |
   | code de jeu isolé (WebAssembly) | seulement pour des modifications de joueurs ; l'export web a son propre chemin |
   | rechargement à chaud | outil de développement, jamais dans un jeu livré |

   (b) la même chose, avec la lumière indirecte prise par défaut (l'image est plus belle sans
   réglage, au prix de la carte graphique) ; (c) un jeu minimal où l'auteur ajoute tout.

   **Réponse du mainteneur (2026-11-17, DEC-112)** : (b). La liste conseillée, plus la
   lumière indirecte active par défaut ; l'auteur la retire s'il n'en veut pas. Jusqu'à son
   arrivée en P10, c'est la table de §3.2 qui la nomme.
7. **Lecture de DEC-102** (par l'agent qui conduit le chantier). *En mots simples* : on choisit
   une bibliothèque d'abord parce qu'elle sait faire tout ce dont le moteur aura besoin,
   ensuite parce qu'elle est la plus rapide, et on l'enferme derrière nos propres types pour
   pouvoir en changer sans toucher au reste. (a) **recommandé** : confirmer ; (b) préciser.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Lecture confirmée : capable
   d'abord, puis rapide, toujours derrière nos types.
8. **Être prévenu de la mémoire qui manque** (DEC-105, réveils au repos). *Pour l'auteur d'un
   jeu* : quand l'ordinateur manque de mémoire, le moteur libère ce qu'il garde en réserve. Il
   le découvre en regardant toutes les 1 à 10 secondes au repos (environ un réveil toutes les
   10 secondes, imperceptible), ou en étant prévenu par le système (aucun réveil), ce qui
   demande une petite partie écrite avec le mot « non sûr » de Rust. (a) **recommandé** :
   regarder (aucune partie « non sûre » n'est nécessaire, DEC-083) ; (b) être prévenu, par une
   crate-frontière dédiée à ce seul appel.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Le moteur regarde lui-même la
   pression mémoire, sans aucun `unsafe` (§6.4).

   **Remplacée sous les systèmes d'Apple (2026-12-08, DEC-311, amendement [`045-la-pression-des-systemes-d-apple-sans-allocation-le-signal`](amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md))** : (b). Le
   mainteneur : « unsafe peut etre utiliser a condition de le justifier […] je veux de la
   performance ». Le moteur y est prévenu par le système, par la crate-frontière
   `t3dd_apple_pressure_signal` ; ailleurs, (a) reste.

9. **Un module présent pendant le développement, absent du jeu livré** (par exemple le
   document de scène, si un jeu livré ne charge que des données préparées : question 1 de
   `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`). *Pour l'auteur d'un jeu* : il marque un module « seulement en
   développement » d'une commande ; le jeu qu'il livre ne le contient pas, et le moteur le
   prouve. (a) **recommandé** : une marque par module dans le projet, que l'outil applique
   à chaque build (§3.2) ; (b) pas de module « seulement en développement » : un module
   pris l'est partout.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Une marque par module, posée par
   commande.

   *Conçu ici pour servir DEC-113* (pas une réponse du mainteneur) : la marque prend une
   troisième valeur, `test`, pour ce qui reste en sortie « test » et part en sortie
   « production », comme le pilotage et les explications des commandes (§3.2). La lecture de
   « ajuster module par module » (changer la marque dans le projet) est celle des
   architectes, confirmée par le mainteneur (DEC-224, question 17 (a)).

**Après la mesure de `prep-memoire`** (§12, « Résultats de `prep-memoire` »). La question
conditionnelle sur l'allocateur du système (Q-A1) ne se pose pas : mimalloc est nettement plus
rapide. Trois questions sont nées de la mesure ; **le mainteneur y a répondu le 2026-11-18
(DEC-129, et la règle générale DEC-130)**, réponses sous chaque question : mimalloc 3 gardé et
remesuré (question 10), les voies sûres du retour de la mémoire mesurées d'abord (question 11),
notre pool à plat gardé et corrigé là où `slotmap` est plus rapide (question 12).

10. **Quelle version de l'allocateur de mémoire** (Q-A2). L'allocateur est la partie qui donne
    de la mémoire au moteur et la reprend. Mesuré, sur un ordinateur occupé par d'autres
    programmes : sa version 3 est de 19 à 25 % plus rapide pour les toutes petites demandes
    (quelques dizaines d'octets, la taille d'un petit objet) quand un ou quatre cœurs du
    processeur travaillent ; sa version 2 est 5 fois plus rapide pour des demandes d'environ
    mille octets faites par huit cœurs à la fois, et cet écart grandit avec le nombre de cœurs.
    Une autre mesure que la règle demandait (un morceau de mémoire pris par un cœur et rendu
    par un autre) n'a rien pu dire, à cause de l'ordinateur occupé ; la règle dit donc « la
    3 ». Pour comparaison, un autre allocateur, snmalloc, fait aussi bien que la meilleure des
    deux pour les demandes jusqu'à mille octets et rend la mémoire tout de suite, mais il est
    2,3 à 2,8 fois plus lent pour les grandes zones de mémoire qui grossissent (jusqu'à 64
    millions d'octets), justement parce qu'il rend et redemande sans cesse ; et il n'est pas
    dans la liste des outils imposés.
    (a) **recommandé** — garder la 3 pour l'instant, et refaire la mesure des deux versions
    sur un ordinateur au calme, avec les essais qui disent d'où vient l'écart. Pour que les
    résultats mêlés ne laissent pas de doute, la façon de conclure est écrite avant : on fait
    la moyenne des écarts lisibles sur toutes les tailles mesurées, chaque taille comptant
    pareil (un écart trop petit pour se lire compte pour zéro) ; la 2 remplace la 3 si elle
    gagne en moyenne, au-delà de l'incertitude de mesure, sur l'ensemble des cas (un seul cœur
    qui prend et rend, et un cœur qui prend et un autre qui rend) — *la question posée disait
    « au moins 10 % » ; réécrit selon DEC-130 : tout gain lisible compte*. Changer de version
    est une ligne ;
    (b) passer à la 2 tout de suite, sur la mesure d'aujourd'hui ;
    (c) étudier snmalloc comme allocateur du moteur : une mesure de plus (le temps qu'il
    ajoute à la compilation, une mesure au calme), puis un changement de la liste imposée, que
    vous accepteriez ou non.
    *Pour l'auteur d'un jeu :* avec (a), rien ne change aujourd'hui ; si la 2 gagne, le moteur
    passe moins de temps à demander de la mémoire quand plusieurs cœurs en demandent à la fois
    (lors d'un chargement, par exemple : c'est une supposition, pas encore mesurée sur un vrai
    chargement).

    **Réponse du mainteneur (2026-11-18, DEC-129)** : (a). La version 3 reste ; les deux
    versions se remesurent au calme (complément 1 de la demande), et la règle de combinaison
    se lit avec DEC-130 : la 2 remplace la 3 dès qu'elle gagne au-delà du bruit en moyenne sur
    les douze cas de A1 et A2 à 8 threads, sans rendre la mémoire moins vite (§12, « Où une
    règle ne s'applique pas proprement », Q-A2).
11. **Rendre à l'ordinateur la mémoire que le jeu n'utilise plus** (Q-A3). Mesuré : quand le
    moteur libère environ un milliard d'octets, l'allocateur n'en rend rien à l'ordinateur,
    même 5 secondes plus tard. Il garde cette mémoire pour la redonner au jeu, et ne la rend
    que lorsqu'une grande zone se libère encore plus tard, ce qui peut ne jamais arriver dans
    un jeu qui, en pleine partie, ne demande plus de mémoire. Le retour peut se provoquer de
    plusieurs façons ; aucune n'est encore mesurée. Le moment où il se fait est un réglage :
    après un vidage des réserves du moteur (`memory.trim`), quand l'ordinateur manque de
    mémoire, et, si vous le voulez, quand le jeu se met au repos parce que rien ne bouge.
    (a) **recommandé** — mesurer d'abord les deux façons qui n'ajoutent ni bibliothèque
    nouvelle ni code que Rust ne sait pas vérifier, et prendre celle qui rend au moins 90 % de
    la mémoire libérée en une seconde et demie sans ralentir le reste : soit demander à
    l'allocateur, dès le lancement du jeu, de rendre sans attendre (un réglage de
    l'allocateur, posé par le programme qui lance le jeu ; le risque mesuré ailleurs est qu'il
    ralentisse les grandes demandes de mémoire, comme snmalloc), soit un « coup de pouce »
    (prendre puis rendre une grande zone une seconde après, pour réveiller l'allocateur). C'est
    la voie la plus sûre : rien n'est pris sans mesure, et rien n'échappe aux vérifications de
    Rust. En attendant, rien n'est forcé ;
    (b) si les deux échouent : appeler directement la fonction de l'allocateur qui rend la
    mémoire, au moment choisi. Elle n'existe qu'en langage C : il faut une toute petite partie
    du code, écrite chez nous, que Rust ne peut pas vérifier (une ligne, justifiée par écrit,
    comme le veulent nos règles) ;
    (c) prendre une petite bibliothèque, `brk_alloc`, qui fait ce même appel pour nous ; elle
    est récente (octobre 2026), peu utilisée, faite pour un autre projet, et pas encore
    vérifiée (ses licences, ce qu'elle tire avec elle) : seulement après cette vérification ;
    (d) ne rien forcer : le jeu garde la mémoire de son plus haut niveau et la réutilise ;
    seuls les autres programmes la voient prise.
    *Pour l'auteur d'un jeu :* avec (a), (b) ou (c), après le déchargement d'un gros niveau, la
    mémoire du jeu redescend dans le Moniteur d'activité et les autres programmes la
    récupèrent (la mesure dira en combien de temps) ; avec (d), elle reste comptée au jeu
    jusqu'à sa fermeture.

    **Réponse du mainteneur (2026-11-18, DEC-129)** : (a). D'abord les deux voies sans
    bibliothèque nouvelle ni `unsafe` — le délai de purge à zéro posé au lancement, et le coup
    de pouce —, mesurées par le complément 2 de la demande (Q-A3 bis) ; la première qui rend au
    moins 90 % de la mémoire libérée en 1,5 s sans ralentir le reste est prise (§6.4, §9). En
    attendant, rien n'est forcé. Si aucune ne convient, la question revient avec les chiffres.
12. **Comment ranger les objets d'un pool « à plat »** (Q-C1). Un pool range des objets du
    moteur et les retrouve par un numéro. Par défaut, il les range par blocs, ce qui le laisse
    grandir sans à-coup. La mesure fait d'une forme « à plat », plus rapide à lire quand le
    pool est petit, un choix possible par pool (Q-C2). Pour cette forme, la règle disait : la
    nôtre si elle est aussi rapide que la bibliothèque `slotmap` à lire et à parcourir, sinon
    `slotmap`. Résultat : retrouver un objet par son numéro va aussi vite avec la nôtre, sauf
    dans trois cas sur neuf, pour de gros objets, où elle est un tiers plus lente (dont un
    petit pool) ; quand le numéro est périmé (l'objet a été retiré et sa place reprise),
    `slotmap` répond plus vite dans 8 cas sur 9, de 1,2 à 2 fois ; mais la nôtre passe sur
    tous les objets d'un pool 1,2 à 7,7 fois plus vite, partout.
    (a) **recommandé** — garder la nôtre, en Rust sûr, et chercher, dans la partie du travail
    consacrée à la mémoire, d'où vient l'écart quand on retrouve un objet ; une mesure dédiée
    la compare ensuite à `slotmap` : si un écart lisible reste (la question posée disait
    « au-delà de 10 % » ; réécrit selon DEC-130 : tout écart lisible compte), il se corrige
    encore, par une modification écrite du plan s'il le faut ;
    (b) la lettre de la règle : `slotmap` sous la forme à plat (ce que ce design écrit en
    attendant) ;
    (c) la variante « dense » de `slotmap` : la plus rapide pour passer sur tous les objets,
    mais 2 à 9 fois plus lente pour en retirer un.
    *Pour l'auteur d'un jeu :* rien à faire dans aucun cas ; avec (a), ce qui passe sur tous
    les objets d'un pool (par exemple mettre à jour toutes les entités d'un type) va plus vite ;
    avec (b), retrouver un objet par son numéro va un peu plus vite dans les cas mesurés.

    **Réponse du mainteneur (2026-11-18, DEC-129)** : aucune des options telle quelle, mais la
    règle « toujours ce qui rend le moteur le plus rapide ; il n'y a pas de petit gain, tout est
    bon à prendre » (d'où DEC-130). Notre pool « à plat » reste, puisqu'il passe sur tous les
    objets 1,2 à 7,7 fois plus vite ; ses retards lisibles face à `slotmap` (lecture de gros
    objets, numéro périmé) se corrigent, en reprenant au besoin l'idée de `slotmap` ; puis
    `bench/pool` (L9) les compare : il ne doit rester aucune opération plus lente que `slotmap`
    au-delà du bruit (§6.2, §12). `slotmap` n'entre pas dans le moteur (§10).

**Née de DEC-136** (le 2026-11-18, en reportant la décision dans les sept designs) :

13. **Le module réseau est-il pris par défaut dans un nouveau projet ?** (§3.12). DEC-136 dit
    « tout est multijoueur par défaut, et on peut le désactiver » ; la liste des modules d'un
    nouveau projet (DEC-112) ne le nomme pas encore, puisque le module n'existe qu'en P9.
    *Pour l'auteur d'un jeu* : avec (a), un nouveau projet sait déjà jouer à plusieurs, et
    l'auteur d'un jeu solo retire le module d'un clic (le moteur le lui conseille s'il ne
    s'en sert pas) ; avec (b), il l'ajoute quand il veut du multijoueur ; dans les deux cas,
    la logique du jeu est la même et un jeu solo livré ne contient rien du réseau.
    (a) **recommandé** — `net` pris par défaut, `server` (le serveur dédié, P9b) non pris ;
    `project.module.suggest` signale un `net` qui ne sert pas ;
    (b) ni `net` ni `server` pris par défaut ; `project.module.suggest` propose `net` dès
    qu'une commande ou un type du réseau apparaît dans le projet ;
    (c) les deux pris par défaut.

    *Réponse du mainteneur, 2026-11-18 (DEC-147)* : (a). Un nouveau projet prend `net`, pas
    `server` ; le moteur conseille de retirer `net` à un jeu qui ne s'en sert pas. Reporté au
    §3.2 (table des modules par défaut) et au §3.12.

**Écart dit, jusqu'à `core-L6b`** (amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) points 202 et 216) : le nœud S3 n'écrit pas les capacités. `engine.info`, `host.describe` et la porte voient l'ensemble de départ ; une capacité retenue en marche y est encore dite présente, et le module répond lui-même par son code. Fin : `core-L6b`, qui écrit l'appel de `Registry::set_capabilities` une fois `commandes-L15` fusionné.

