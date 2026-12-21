# 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 3/3)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu. **Les sept
sont tranchées** (DEC-108, DEC-114, DEC-115, DEC-128, lues avec DEC-130) ; **aucune question ne reste
ouverte dans ce design** (préparation de la validation, 2026-11-19, DEC-223). Trois retours au
mainteneur restent possibles, chacun seulement si sa mesure le déclenche : une combinaison de notre
stockage et de `hecs` (TM-E1, présentée par précision), une table de hachage de cellules qui gagne au
prix de plusieurs fois la mémoire (TM-E7), et une autre forme des positions (B8, TM-E8).

1. **Écrire notre propre gestion des objets du jeu (l'ECS), plutôt que de prendre une
   bibliothèque existante.**
   (a) **recommandé** — l'écrire, en Rust sûr, si le banc confirme sa vitesse (§10) ;
   (b) partir de `hecs` et écrire autour ce qui lui manque ;
   (c) partir de `bevy_ecs`, avec une crate-frontière pour son accès concurrent.
   *Pour l'auteur d'un jeu :* avec (a), deux parties de son jeu qui touchent des données
   différentes tournent en même temps sur tous les cœurs de la machine du joueur, quelle
   qu'elle soit ; deux parties qui se gêneraient sont mises l'une après l'autre avant même
   que le jeu tourne ; une partie qui toucherait une donnée qu'elle n'a pas annoncée est
   arrêtée sans rien abîmer ; et le jeu se déroule exactement pareil sur un petit portable et
   sur une grosse machine. Avec (b), le moteur devrait réécrire autour de la bibliothèque
   presque tout ce qui fait gagner du temps, en subissant ses choix. Avec (c), le moteur
   suivrait les changements d'un autre projet tous les quelques mois.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Nous écrivons notre
   ECS en Rust sûr, si le banc confirme sa vitesse ; sinon, la réponse à la question 4 s'applique.
2. **Les positions du monde en double précision, partout, sans recentrage de l'origine.**
   (a) **recommandé** — oui ; (b) positions plus compactes, relatives à une origine qui se
   déplace avec la caméra.
   *Pour l'auteur d'un jeu :* avec (a), un monde aussi grand qu'il veut n'a ni tremblement
   des objets loin du centre, ni moment où toutes les positions sont réécrites, et une partie
   en réseau voit les mêmes coordonnées partout ; cela coûte un peu de mémoire par objet. Avec
   (b), un peu moins de mémoire, mais des recentrages à gérer.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Les positions sont en
   double précision partout, sans recentrage de l'origine.
3. **Savoir, pour chaque objet, ce qui a vraiment changé, par défaut.**
   (a) **recommandé** — oui : chaque donnée garde la trace de sa dernière modification, et
   même les calculs les plus rapides ne marquent que ce qu'ils changent vraiment, si le banc
   montre que cela coûte moins de 10 % à l'écriture ; l'auteur peut le retirer pour une donnée
   que personne ne suit ; (b) seulement par paquets d'objets, l'auteur l'ajoutant là où il en
   a besoin.
   *Pour l'auteur d'un jeu :* avec (a), quand un objet sur cent bouge, l'affichage, la
   sauvegarde et le réseau ne s'occupent que de cet objet, sans qu'il ait rien à signaler ;
   cela coûte 4 octets par donnée suivie. Avec (b), le jeu est un peu plus léger, mais un seul
   objet qui bouge fait retravailler tout son paquet.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le suivi objet par
   objet est le défaut si son coût mesuré reste sous 10 % à l'écriture (`prep-ecs` Q-ECS3). *Relue avec
   DEC-130 :* le suivi objet par objet est le défaut si l'écriture sans suivi ne le bat pas au-delà du
   bruit ; la conclusion ci-dessous est la même.

   **Après la mesure (2026-11-18, §12)** : la condition n'est pas tenue. Écrire objet par objet en
   suivant chaque objet coûte 3,1 fois plus qu'écrire sans suivi quand un objet sur dix change
   (au-delà du bruit), et même la façon rapide, qui suit aussi chaque objet, coûte 20 à 25 % de
   plus. C'est donc (b) qui s'applique, comme la réponse le prévoyait : par défaut, le suivi se
   fait par paquets d'objets ; il reste objet par objet, sans que l'auteur ait rien à faire, pour
   tout ce qui part sur le réseau, pour les positions et la hiérarchie, et pour tout ce que la
   scène enregistre (rôle `authored`) : la sauvegarde ne s'occupe donc toujours que de l'objet qui
   a changé, comme promis ci-dessus. Ce que cela coûte : 4 octets par objet et par donnée
   enregistrée. L'auteur l'ajoute sur tout autre type d'un mot (`tracking = rows`). Aucune question de plus : la règle et la réponse
   tranchent ensemble.
4. **À ne poser que si le banc montre que le Rust sûr est plus lent de plus de 10 % sur une
   opération chaude, après optimisation** (DEC-086).
   (a) **recommandé** — accepter l'écart s'il reste sous 25 %, et le remesurer à chaque
   chantier ;
   (b) prendre une bibliothèque éprouvée pour le seul rangement des données (`hecs`, ou le
   stockage de `bevy_ecs`), si le banc montre qu'elle comble l'écart et qu'elle se plie aux
   besoins du §10 — DEC-086 demande d'avoir écarté cette voie avant tout `unsafe` ;
   (c) en dernier recours, une petite crate-frontière dédiée au seul rangement des données,
   avec du code `unsafe`. Elle ne s'ouvre qu'avec les trois écrits de DEC-083 : la recherche
   sur le web d'une solution sans `unsafe`, avec ses sources ; la raison qui écarte chaque
   piste ; ce que l'`unsafe` enveloppe exactement. C'est l'agent qui conduit le chantier qui
   l'inscrit dans la liste des crates-frontière, le dossier fait (DEC-086), pas ce design ;
   (d) accepter l'écart quel qu'il soit.
   *Pour l'auteur d'un jeu :* l'écart se lit en images par seconde sur les scènes très
   peuplées ; (b) le réduit en confiant une pièce du moteur à un autre projet, dont il suivra
   les changements ; (c) le réduit au prix d'un endroit du moteur où le compilateur ne vérifie
   plus tout.

   **Réponse du mainteneur (2026-11-17, DEC-114)** : (b), et non le conseil (a). Au-delà de 10 %
   sur une opération chaude, le seul rangement des données est pris à une bibliothèque
   éprouvée ; l'interface, les noms et le reste de `t3dd_ecs` restent les nôtres, la
   bibliothèque enfermée derrière nos types, et aucun `unsafe` chez nous pour combler l'écart
   (§10, « Si le seul stockage bascule »). **Relue avec DEC-130** : le seuil de 10 % disparaît ;
   tout écart lisible au-delà du bruit compte, sauf combinaison qui garde les gains des deux.
5. **Une « possession partagée » d'infrastructure est-elle admise dans le moteur ?** La règle dit :
   pas de comptage de références dans les données de jeu, et pas de comptage de références pour
   contourner le compilateur. Le stockage d'un monde en a un (§3.9) : les tâches du moteur
   vivent plus longtemps qu'une image, on ne peut donc pas leur prêter le monde, et chacune de
   ses tâches de calcul garde une part du stockage, prise une fois quand le graphe est
   construit. Les emprunts restent vérifiés à chaque prise.
   (a) **recommandé** — l'admettre et l'écrire dans la règle, sous trois conditions : une seule
   par monde (son stockage), prise hors d'une image, jamais copiée pendant une image, et
   montrée par une commande (`world.status` compte les parts) ;
   (b) l'interdire, et attendre qu'une façon de prêter le monde aux tâches sans `unsafe`
   existe (aucune aujourd'hui, §3.9), en faisant tourner les systèmes l'un après l'autre
   d'ici là ;
   (c) l'interdire, et ouvrir une crate-frontière (`unsafe`) pour prêter le monde aux tâches.
   *Pour l'auteur d'un jeu :* avec (a), rien ne change pour lui : ses données n'en portent
   jamais, et son jeu tourne sur tous les cœurs. Avec (b), son jeu n'utilise plus qu'un cœur
   pour la logique : plusieurs fois plus lent sur une machine à huit cœurs. Avec (c), le moteur a un
   endroit de plus où le compilateur ne vérifie plus tout.

   **Réponse du mainteneur (2026-11-17, DEC-115)** : conseil suivi, (a). La possession partagée
   d'une infrastructure est admise à trois conditions : une par monde, prise hors d'une image,
   visible par commande ; `07-conventions-rust.md` (« Données et mémoire ») le dit déjà (§3.9).

**Après la mesure de `prep-ecs`** (§12, « Résultats » ; `bench/resultats/P1/prep-ecs.json`,
commit `4979a19`, 2026-11-18, machine très chargée). Deux points que les règles ne tranchent pas
seules ; ce design applique la recommandation en attendant.

6. **Notre façon de ranger les données des objets est trop lente par endroits : on l'améliore
   une fois, ou on prend tout de suite celle de `hecs` ?** Le banc compare notre rangement (une
   maquette écrite dans le banc) à deux bibliothèques. Il est nettement plus lent que `hecs` sur
   deux choses : retrouver les données d'un objet précis à partir de son numéro (1,85 à 2,37 fois
   plus lent) et passer sur 4 millions d'objets d'un coup (1,6 à 1,8 fois). Ces écarts sortent du
   désordre de la mesure. Créer et détruire des objets est aussi 1,7 à 3,3 fois plus lent, mais
   seulement 2 de ces 8 mesures sortent du désordre de la machine occupée ; ajouter ou retirer une
   donnée à un objet ne l'est pas. Votre réponse à la question 4 (DEC-114) dit : au-delà de 10 %,
   on prend le rangement d'une bibliothèque éprouvée ; la question vous était posée « après
   optimisation », mais la décision ne dit pas s'il faut d'abord essayer d'améliorer le nôtre.
   Trois raisons de le faire une fois : un rangement tout simple, sans paquets, va aussi vite que
   `hecs` sur le parcours, donc le retard tient probablement à la façon dont notre maquette range
   ses paquets ; la maquette crée et détruit les objets un par un et rend sa mémoire trop tôt,
   alors que le design fait autrement ; et la machine était très occupée pendant la mesure.
   (a) **recommandé** — une seule tentative : un agent de mesures corrige ces trois points dans
   la maquette, on remesure, à un moment calme si possible ; si l'écart dépasse encore 10 % sur
   une opération courante (ou 25 % sur les créations, destructions, ajouts et retraits), on prend
   `hecs` sans revenir vers vous ; sinon on garde le nôtre ;
   (b) prendre `hecs` tout de suite, sans seconde mesure : **c'est la voie la plus rapide** ;
   (c) comme (a), mais seules les opérations courantes comptent : un retard sur les créations et
   destructions ne fait pas changer de rangement ;
   (d) garder le nôtre quel que soit l'écart, et publier l'écart (cela revient sur DEC-114).
   *Ce que (a) et (c) vous coûtent :* un second banc, à lancer quand la machine est calme ; d'ici
   là, ce design ne peut pas être validé et son premier lot de stockage (L3) attend (DEC-107) ; et
   la seconde mesure peut, elle aussi, ne pas sortir du désordre si la machine est occupée (§13,
   risques), auquel cas on n'en saura guère plus. (b) n'a aucun de ces coûts.
   *Pour l'auteur d'un jeu :* son code ne change dans aucun cas, seul l'intérieur du moteur
   change. Avec (a) ou (c), si l'écart se comble, il garde un rangement qui ne fait jamais
   d'à-coup quand un groupe d'objets grandit ; sinon il a la vitesse de `hecs`, après la seconde
   mesure. Avec (b), il a tout de suite la vitesse de `hecs`, et un groupe d'objets qui dépasse la
   place prévue est recopié d'un coup (un à-coup possible, évité en réservant la place au
   chargement). Avec (d), les scènes très peuplées tournent moins vite.

   **Réponse du mainteneur (2026-11-18, DEC-128)** : (a), conseil suivi. Une seule tentative : la
   maquette corrige ses trois points, un second tour de `prep-ecs` est mesuré, à un moment calme si
   possible (consigne : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Second tour (DEC-128) ») ; si
   l'écart dépasse encore 10 % sur une opération courante, ou 25 % sur les créations, destructions,
   ajouts et retraits, au-delà du bruit, le stockage est pris à `hecs` sans revenir au mainteneur
   (DEC-114) ; sinon le nôtre reste. Les lectures (a), (b) et (c) de Q-ECS1 sont confirmées.

   **Relue avec DEC-130 (2026-11-18)** : les seuils de 10 % et de 25 % disparaissent. Après le
   second tour, `hecs` est pris s'il est plus rapide au-delà du bruit sur une opération courante,
   quelle que soit la taille du gain, sauf si une combinaison garde les gains des deux ; ses gains
   sur la seule structure se traitent par combinaison ; sinon le nôtre reste.
7. **Quand la mesure ne permet pas de trancher, garder ce que le design prévoyait.** Pour quatre
   choix, les différences mesurées sont plus petites que le désordre causé par la machine
   occupée : la taille des paquets d'objets (la moitié du cache du processeur) ; la façon par
   défaut d'écrire beaucoup d'objets d'un coup, en ne marquant « changé » que ce qui change
   vraiment ; la façon de ranger les marques de changement, jugée sur le cas où un objet sur cent
   change ; et la façon de vérifier que deux parties du jeu qui tournent en même temps ne touchent
   pas les mêmes données. Pour trois d'entre eux, les règles du banc ne disent pas quoi faire dans
   ce cas. Pour le deuxième, la règle écrite dit : si l'écriture qui ne marque que ce qui change
   n'est pas assez rapide, on prend par défaut l'écriture qui marque tout le paquet ; sur les
   chiffres du milieu, elle donnerait donc celle-là. Le design fait le contraire, parce que le
   chiffre ne sort pas du désordre et que marquer tout le paquet ferait retravailler, à chaque
   image, l'affichage, la hiérarchie et le réseau pour des objets qui n'ont pas bougé.
   (a) **recommandé** — garder ce que le design prévoyait pour les quatre, et les remesurer en même
   temps que la seconde mesure de la question 6 (ou seuls, si la question 6 prenait (b)) ;
   (b) suivre les chiffres du milieu même s'ils ne sortent pas du désordre : des paquets quatre
   fois plus gros, l'écriture qui marque tout le paquet par défaut (ce que dit la règle écrite),
   les marques de changement rangées autrement, la vérification faite une fois par partie du jeu
   au lieu d'une fois par morceau de travail ;
   (c) garder ce que le design prévoyait, sans remesurer.
   *Pour l'auteur d'un jeu :* rien ne change dans son code. Avec (a), les quatre choix restent
   ceux du design, et une mesure propre les confirme ou les change avant le premier lot. Avec (b),
   des objets immobiles peuvent coûter du travail à chaque image (deuxième choix), et les trois
   autres changent sur des chiffres qui peuvent s'inverser à la mesure suivante. Avec (c), les
   quatre restent sans jamais avoir été vérifiés sur une machine calme : s'ils sont mauvais, on le
   découvrira par les bancs du moteur, après le code.

   **Réponse du mainteneur (2026-11-18, DEC-128)** : (a), conseil suivi. La taille des paquets (½ du
   cache), la tranche suivie par défaut, la forme des marques et la forme B des vérifications d'accès
   restent celles du design, et se remesurent au second tour (Q-ECS2, Q-ECS3 (1), Q-ECS4 à 1 %,
   Q-ECS10).

**Ce qui attend le second tour (DEC-128), et après lui** (repris le 2026-11-19, DEC-223). Le second
tour de `prep-ecs` tranche, sans nouvelle question au mainteneur, le stockage (le nôtre, ou `hecs`
dans `src/storage/**`) et les quatre points tombés dans le bruit (fraction du cache, tranche suivie
par défaut, forme des marques, forme B), dont le défaut écrit reste tant qu'aucun écart n'est lu
au-delà du bruit (TM-E1 à TM-E5). **Le design n'attend plus ce tour pour être validé** : le code part
sur les défauts, et les résultats s'y reportent par précision (§10, §12, §14, réglages). Tout ce
qui ne dépend pas du stockage (réflexion, détection de changement, changements différés, systèmes,
placement, commandes) est tranché et ne change pas au second tour ; la place des marques ne change
pas non plus si `hecs` est pris (colonnes parallèles sur le bloc logique, §10).

### Ce qui n'a pas pu être vérifié

- **La vitesse** : les seuls chiffres mesurés de ce design sont ceux du banc préparatoire
  `prep-ecs` (§12), sur des **témoins** écrits dans le banc et non sur le code du moteur, et sur
  une machine **qui n'était pas au repos** (charge des autres programmes de 166 à 1 127 % selon
  les relevés) : les écarts dans le bruit n'ont rien tranché, et ce qui se lit sur plusieurs cœurs
  (efficacité à 8 threads au plus 0,39 pour toutes les candidates) ne dit rien de C-4. Tout autre
  chiffre de vitesse est une proposition ou un seuil.
- **Le code machine** des boucles du banc (tranche suivie, pose `f64`, somme par niveaux, `hecs`
  en A7) a été lu sur le commit `c07be57` en Rust 1.99.1, pas sur le commit mesuré `4979a19` en
  Rust 1.100.0 : il peut avoir changé (`bench/prep-ecs/README.md`, « Code généré »).
- **Les causes du retard du témoin** (§12, second tour) sont des hypothèses tirées des chiffres
  (T0 aussi rapide que `hecs`, accès dépendants, écarts du témoin au design), pas des mesures.
- **La forme R1 entière** a été essayée par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`r1-essai`), pas par ce
  design : ses chiffres sont les siens, indicatifs, sur une machine chargée.
- **Le tour d'accord final n'a pas d'essai compilé** : `ReflectReader` nourri par `toml_parser`
  (lu dans sa documentation 1.1.5 : analyseur qui pousse des événements avec leur empan, sans
  `serde`) et par l'arbre de `toml_edit` 0.25.19 ; le refus d'une commande interdite par un
  bloc `const` dans une fonction générique (erreur levée à l'instanciation : son message exact
  n'est pas vérifié) ; l'accès aux ressources par fermeture derrière `WorldAccess`. Chacun est
  repris en test au lot qui le porte (§12, §14).
- **La somme par paires alignées** (§3.8) : son invariance est **essayée** par le banc
  préparatoire (Q-ECS11 : même résultat au bit près à 16 et 256 Kio, à 1 et 8 threads, sur
  1 000 000 et 4 000 000 de lignes), sur une colonne nue, pas sur plusieurs archétypes ni avec
  des lignes filtrées ; le test d'invariance de L5 le reprend dans le monde.
- **La tranche suivie** (comparaison et sélection sans branche) : son code machine est lu dans le
  banc (vectorisée pour `Position` et pour une pose `f64` avec quaternion, à condition de
  comparer les champs sans court-circuit et les motifs de bits, voir ci-dessus pour le commit) ;
  la tranche suivie d'un type suivi **par bloc** (§3.6) n'a pas été mesurée : son coût est attendu
  au plus celui de la tranche suivie mesurée, puisqu'elle n'écrit pas de marque de ligne,
  `bench/ecs-changement` le dira.
- **Flecs** n'a été lu que par sa page de publication (version 4.2.0) et par le registre ; ses
  cases « non vérifié » du §10 le restent.
- **`bevy_ecs`** : l'ordre de ses files de commandes parallèles a été lu en partie
  (`ParallelCommands` applique ses files de threads l'une après l'autre) ; **`bevy_transform`** :
  le seuil de 30 % et l'option de 0.19 viennent de sa documentation et de son source publiés,
  pas d'une mesure.
- **Unity Entities** : lu dans sa documentation publique seulement.
- **Le coût réel des emprunts de la forme B** : mesuré par `prep-ecs` Q-ECS10, dans le bruit
  partout, sur une machine dont le bruit dépasse de loin le seuil de 1 % : le seuil n'est ni tenu
  ni démenti ; le banc « emprunts » de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` le vérifiera.
- **La taille d'un objet de jeu dans un jeu de l'app de référence cuit** : `[à vérifier]` dans la spec ;
  aucun choix n'en dépend.

