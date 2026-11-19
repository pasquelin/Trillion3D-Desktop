# P1 — les sept plans, en mots simples

> **Périmé depuis le 2026-11-17 : sera réécrit avant la prochaine représentation au mainteneur.**
> Cette page date du dernier commit `3c3cd7e` (2026-11-17). Ce qui a changé depuis, en bref :
>
> - ses 41 questions sont tranchées (DEC-107 à DEC-116) ; le mainteneur valide chaque design
>   après ses bancs préparatoires ;
> - DEC-122 : la bibliothèque de maths de Trillion3D n'est pas versée ; DEC-123 : `wide` partout
>   où il gagne ;
> - DEC-114, DEC-128 et DEC-130 : plus de seuil de 10 % ni de 25 % entre deux options mesurées,
>   l'option plus rapide au-delà du bruit l'emporte ;
> - DEC-116 : le monde avance 120 fois par seconde (la page conseille encore 60) ;
> - DEC-136 : tout est multijoueur par défaut ; DEC-142 : aucune fonction absente parce que la
>   machine de mesure ne la porte pas ; DEC-148 : la machine du mainteneur n'est pas une
>   référence, toutes les plateformes sont à égalité ;
> - les sept designs ont été amendés trois fois (`7f7faa4`, `502b202`, `920ae5c`) ;
> - treize bancs préparatoires sont mesurés (`bench/resultats/P1/`), la page dit encore
>   « aucune mesure n'est faite » ;
> - DEC-219 : `scene.md` repasse devant le mainteneur : l'accord de DEC-125 ne vaut plus, mais
>   ses réponses Q8 à Q11 restent.
>
> Ne rien y lire comme l'état des designs : lire `docs/design/` et `docs/plan/ETAT.md`.

> Pour le mainteneur, à la porte STOP-design de P1 (2026-11-17). Cette page **présente** les
> sept designs de `docs/design/` ; elle ne les remplace pas et ne décide rien. En cas d'écart,
> le design fait foi. Texte rédigé par un agent à partir des designs, relu par l'agent qui
> conduit le chantier.

## Ce qu'il faut savoir avant de lire

- **Les sept plans sont soumis à ta validation** (statut `SOUMIS`). Aucun code du moteur n'est
  écrit tant qu'un plan n'est pas validé par toi.
- **Rien n'est mesuré.** Un chiffre précédé de « visé » est un objectif, pas un résultat. Les
  mesures viennent après le code. Tout a été préparé sur le Mac de référence ; Linux et Windows
  sont prévus sans être essayés.
- **Ce qui a été vérifié.** Chaque plan a été relu par un agent de contrôle qui n'en avait rien
  écrit, puis corrigé, puis relu une seconde fois sur ses corrections. Les toutes dernières
  retouches (après la seconde lecture) n'ont pas toutes été relues : `ETAT.md` dit lesquelles.
- **Les mesures préparatoires ne sont pas faites.** Plusieurs plans choisissent une bibliothèque
  ou un défaut « selon la mesure » et écrivent la règle qui tranchera
  (`docs/plan/P1-bancs-preparatoires/`). Une seule de ces mesures est écrite (les maths), aucune
  n'est lancée. Deux plans disent que leur mesure se fait avant ta validation : le stockage des
  objets (la vitesse du Rust « sûr ») et les scènes (le format de fichier).
- **Les questions.** Il y en a 41. Vingt-cinq changent le produit, une règle du projet, un coût
  ou un délai : elles sont marquées « à décider par toi ». Pour les seize autres, suivre le
  conseil de l'architecte suffit. Ce classement est celui de la présentation, pas celui des
  designs.

---

## 1. `core.md` : le socle commun

**À quoi ça sert.** C'est la base sur laquelle tout le reste s'appuie : la gestion de la mémoire, les
petites briques communes (identifiants, temps, erreurs, journal), les maths, et la liste des
« modules » (les morceaux du moteur qu'un jeu choisit d'embarquer ou non). Chaque besoin commun a
une seule place, pour ne jamais être refait ailleurs.

**Ce que ça change pour toi.**
- Un jeu n'embarque que les modules qu'il a choisis ; un module éteint ne coûte rien (ni code qui tourne, ni mémoire).
- Ajouter ou retirer un module ne demande pas de recompiler tout le moteur, seulement de relier le jeu.
- Pendant une image, le moteur ne demande plus de mémoire au système : plus de petits à-coups venant de là.
- Un jeu de test montre en une commande quels modules sont réellement dans l'exécutable.

**En quoi c'est mieux que le moteur de référence, et comment on le prouvera.** Rien n'est mesuré à ce jour.
- Zéro demande de mémoire au système dans une image, une fois le jeu lancé : un test bloquant le vérifiera.
- Les maths sont choisies boucle par boucle selon la mesure, et un module non choisi n'est pas dans le jeu livré (preuve par un contrôle automatique).
- La comparaison de vitesse avec Unreal ne viendra qu'à partir du chantier P3 ; en P1, seuls les tests et bancs du plan servent de preuve.

**Ce qui reste incertain.**
- Le choix de l'outil de mémoire et de la bibliothèque de maths attend des bancs préparatoires.
- Sous Linux et Windows, la lecture des capacités de la machine est conçue et testée, jamais mesurée ; sous Windows, certaines limites de mémoire ne se lisent pas sans « non sûr ».
- Les temps de compilation promis et plusieurs valeurs par défaut sont marqués « à mesurer ».

**Étapes de fabrication.** 10 lots (L0 à L8, plus un lot d'outillage LT). Les briques de base partent d'abord (types, maths en parallèle, puis mémoire, collections, journal) ; les modules et la façade attendent que les six autres plans soient prêts ; l'outillage se livre en passes successives.

**Questions qu'on te pose.**

**Q1. La bibliothèque de maths de Trillion3D (le moteur web) peut-elle servir ?**
Pourquoi c'est important : c'est elle qui garantit qu'un jeu exporté vers le web calcule exactement comme dans le moteur natif ; or sa licence est « non commerciale », refusée par nos règles.
- (a) (conseillé) : tu la publies sous une licence permissive (MIT ou Apache-2.0) ; seul le module de maths en dépend.
- (b) tu la verses dans ce dépôt comme partie du moteur, sous nos noms et nos règles.
- (c) on s'en passe et on réécrit le calcul identique au web.
Étiquette : **à décider par toi** (licence, règle du projet). La question ne se pose que si le banc des maths la garde.

**Q2. « On doit être intelligent » (décision DEC-101) : le moteur doit-il conseiller l'auteur sur ses modules ?**
Pourquoi c'est important : il lui dirait quels modules retirer pour un jeu plus léger, et lequel ajouter.
- (a) (conseillé) : les deux conseils (retirer et ajouter).
- (b) seulement le module manquant, au chargement d'une scène.
- (c) rien de plus que le jeu par défaut.
Étiquette : **à décider par toi** (le produit).

**Q3. Comment un projet choisit-il ses modules ?**
Pourquoi c'est important : cela décide si l'auteur recompile le moteur à chaque changement.
- (a) (conseillé) : le jeu dépend des modules choisis par une liste que l'outil `t3dd` génère ; ajouter un module est une commande, sans recompiler le moteur.
- (b) une option par module dans le moteur, qui se recompile à chaque changement.
Étiquette : **à décider par toi** (façon de travailler de l'auteur).

**Q4. Accepter quatre crates (petites bibliothèques internes) de plus dans le socle et l'outillage ?**
Pourquoi c'est important : rien ne change pour l'auteur, sauf qu'une modification du cœur se recompile plus vite.
- (a) (conseillé) : les accepter.
- (b) tout regrouper.
Étiquette : **technique : suivre le conseil suffit.**

**Q5. Faut-il promettre des temps de compilation dès maintenant ?**
Pourquoi c'est important : c'est l'attente entre une modification et un moteur prêt à relancer.
- (a) (conseillé) : moteur complet en moins de 90 s, cœur en moins de 20 s, une partie isolée en moins de 5 s (chiffres visés), corrigés au rapport de P1 après la première mesure.
- (b) ne rien promettre avant la mesure.
Étiquette : **à décider par toi** (engagement du projet).

**Q6. Quels modules sont pris par défaut dans un nouveau projet ?**
Pourquoi c'est important : c'est ce que l'auteur a sans rien faire.
- (a) (conseillé) : fenêtre, entrées, carte graphique, rendu, matériaux, éclairage, ombres classiques, ciel, assets, physique, animation, son, interface, code de jeu et le pilotage par outil (`link`) ; laissés de côté : lumière indirecte (coûteuse pour la carte graphique), géométrie et ombres virtualisées, texturing virtuel, monde découpé en zones, réseau, code de jeu isolé, rechargement à chaud.
- (b) pareil, mais avec la lumière indirecte par défaut : image plus belle sans réglage, au prix de la carte graphique.
- (c) un jeu minimal où l'auteur ajoute tout.
Étiquette : **à décider par toi** (le produit).

**Q7. Confirmer comment on lit la décision DEC-102 (choix d'une bibliothèque).**
Pourquoi c'est important : c'est une règle du projet. En mots simples : on choisit d'abord une bibliothèque qui sait tout faire, puis la plus rapide, et on l'enferme derrière nos propres types pour pouvoir en changer.
- (a) (conseillé) : confirmer cette lecture.
- (b) la préciser.
Étiquette : **à décider par toi** (règle du projet).

**Q8. Comment le moteur apprend-il que l'ordinateur manque de mémoire ?**
Pourquoi c'est important : à ce moment, il libère ce qu'il garde en réserve.
- (a) (conseillé) : il regarde lui-même toutes les 1 à 10 secondes au repos (environ un réveil toutes les 10 s, imperceptible) ; aucun code « non sûr ».
- (b) le système le prévient (aucun réveil), mais cela demande une petite crate-frontière avec du code « non sûr ».
Étiquette : **technique : suivre le conseil suffit** (la règle sur le « non sûr » va déjà dans ce sens).

**Q9. Un module présent pendant le développement mais absent du jeu livré ?**
Pourquoi c'est important : par exemple le document de scène, si un jeu livré ne charge que des données préparées (lié à la question 1 de `scene.md`).
- (a) (conseillé) : une marque par module, posée par commande ; le jeu livré ne le contient pas, et le moteur le prouve.
- (b) pas de module « seulement en développement » : un module pris l'est partout.
Étiquette : **à décider par toi** (le produit).

*Deux questions ne seront posées que selon les bancs : une crate-frontière pour forcer le retour de mémoire, et garder ou non la dépendance imposée si l'allocateur du système égale celui choisi.*

---

## 2. `commandes.md` : tout se pilote par des commandes

**À quoi ça sert.** Toute action du moteur est une « commande » déclarée une seule fois. De cette déclaration sortent automatiquement le terminal, le pilotage par un assistant IA (MCP) et la description pour d'autres outils (UTCP). Les trois surfaces restent identiques, et la sécurité (confirmation, essai à blanc) est au même endroit.

**Ce que ça change pour toi.**
- Tout ce que fait le moteur se joue depuis un terminal, par une IA ou par un script, sans écrire trois fois la même chose.
- Une commande répond toujours par un résultat clair avec un code d'erreur stable ; « fait » se distingue de « rien à faire ».
- Une session peut être exportée en script et rejouée avec les mêmes résultats.
- Les commandes qui effacent pour de bon demandent une confirmation humaine. Une commande peut aussi se tester « à blanc ».
- Sans client connecté, le pilotage ne coûte rien : aucun thread, aucune allocation.

**En quoi c'est mieux que le moteur de référence, et comment on le prouvera.** Rien n'est mesuré à ce jour.
- Une déclaration, trois surfaces, 100 % des commandes présentes partout : un test de parité le vérifiera.
- Un assistant IA reçoit moins de 8 Kio au premier appel, quelle que soit la quantité de commandes (budget visé).
- Au repos, une seule lecture par image (visé : 50 ns au plus). Le banc `bench/commandes-latence` publiera les chiffres.

**Ce qui reste incertain.**
- Aucun client UTCP n'a été lancé ; la conformité au manuel UTCP vient de notre lecture de la spécification.
- Les budgets de vitesse sont proposés, non mesurés. La forme du point d'entrée local attend des bancs.
- Sous Windows, certains contrôles (droits du dossier, identité de l'autre bout de la connexion) ne sont pas essayés.

**Étapes de fabrication.** 9 lots (L1 à L9), plus un lot de squelette fait dans `core.md`. D'abord le registre ; ensuite les trois surfaces (MCP, UTCP, `link`) en parallèle ; puis le terminal et la parité ; enfin l'essai de bout en bout et le banc.

**Questions qu'on te pose.**

**Q1. Vérifier que nos serveurs MCP et UTCP s'entendent avec les outils de référence (écrits en TypeScript et en Python) ?**
Pourquoi c'est important : plus on vérifie, plus on est sûr que n'importe quel assistant IA saura piloter le moteur.
- (a) (conseillé) : un agent les lance hors du dépôt à chaque porte de chantier ; le rapport publie le résultat ; rien n'entre dans le dépôt.
- (b) les lancer dans la CI (le contrôle automatique) comme outils externes.
- (c) s'en tenir à nos tests en Rust.
Étiquette : **à décider par toi** (coût et façon de travailler).

**Q2. Le module `link` (le pilotage à distance) dans un jeu livré ?**
Pourquoi c'est important : il permet de faire tester ou piloter le jeu livré par un script ou une IA.
- (a) (conseillé) : pris par défaut, éteint au lancement d'un jeu livré, allumé par une option explicite, en local seulement ; les joueurs ne paient rien.
- (b) non pris par défaut : l'auteur l'ajoute pour ses tests.
- (c) pris et allumé par défaut : le jeu s'ouvre au pilotage dès qu'il est lancé.
Étiquette : **à décider par toi** (le produit et la sécurité).

**Q3. Que voit un assistant IA quand il se connecte ?**
Pourquoi c'est important : cela décide de sa rapidité et de sa précision.
- (a) (conseillé) : une recherche dans le catalogue et une courte liste d'outils épinglés (moins de 8 Kio).
- (b) tout le catalogue d'un coup : certains assistants voient tout, mais se trompent plus souvent.
Étiquette : **technique : suivre le conseil suffit.**

**Q4. Une commande qui efface pour de bon, demandée par une IA : qui confirme ?**
Pourquoi c'est important : cela protège ton travail contre une IA trop zélée.
- (a) (conseillé) : une personne confirme (assistant, éditeur ou terminal) ; un test automatique peut l'autoriser d'avance. Limite dite franchement : une IA qui a aussi un terminal sous ton compte peut contourner, seul un bac à sable la retient.
- (b) une personne confirme, mais jamais au terminal ; un moteur sans fenêtre doit alors être autorisé d'avance.
- (c) l'IA confirme elle-même : plus rapide, mais elle peut détruire sans demander.
Étiquette : **à décider par toi** (sécurité du produit).

**Q5. Sous Windows, le pilotage local ne peut pas vérifier qui est à l'autre bout de la connexion.**
Pourquoi c'est important : c'est une protection de moins, compensée par un secret de session.
- (a) (conseillé) : l'accepter ; la connexion passe par la boucle locale, protégée par le secret.
- (b) ajouter ce contrôle par un canal propre à Windows : cela demande du code « non sûr », une exception aux règles.
- (c) ne pas offrir le pilotage local sous Windows tant que ce n'est pas mesuré.
Étiquette : **à décider par toi** (sécurité, exception de règle, plateforme non testable ici).

**Q6. Un jeu livré qu'on pilote : avec ou sans les explications des commandes ?**
Pourquoi c'est important : cela joue sur le poids du jeu et sur ce qu'une IA retrouve.
- (a) (conseillé) : sans, par défaut ; l'outil `t3dd` retrouve les explications dans le catalogue de la même version.
- (b) avec, toujours, dès que le jeu prend `link` (quelques dizaines de Ko de plus).
- (c) le projet choisit, sans défaut.
Étiquette : **technique : suivre le conseil suffit.**

---

## 3. `ordonnanceur.md` : répartir le travail entre les cœurs

**À quoi ça sert.** C'est le « chef de chantier » du processeur. Il lit la machine (combien de cœurs, lesquels sont rapides ou lents), décide combien de travailleurs lancer, et distribue les tâches sans que personne ne reste à attendre. Il ne suppose jamais quel ordinateur il a devant lui.

**Ce que ça change pour toi.**
- Le jeu s'adapte seul à la machine du joueur (un Mac à cœurs rapides et lents, un PC à 16 cœurs égaux, un conteneur limité) et suit les changements en marche (par exemple le mode économie d'énergie).
- Chaque tâche ne demande plus de mémoire au système ; les files d'attente sont petites et de taille fixe.
- Les cœurs « de fond » (chargements, sauvegardes) sont séparés de ceux de l'image. Quand aucune image n'est en calcul, comme à l'écran de chargement, toute la machine charge.
- Deux parties du jeu qui se gêneraient ne tournent jamais en même temps ; on le sait avant que le jeu tourne.

**En quoi c'est mieux que le moteur de référence, et comment on le prouvera.** Rien n'est mesuré à ce jour.
- Unreal fixe le nombre de travailleurs par une formule figée (plafonnée à quatre sous macOS). Ici c'est une règle rejouée à chaque changement du matériel, sans plafond. Sur le Mac de référence : 8 travailleurs d'image et 4 de fond (résultat de la règle, pas une mesure de vitesse).
- Aucune allocation par tâche, et un travailleur sans rien à faire dort : prouvé par un test bloquant et par `bench/ordonnanceur`.
- Les gains sur le temps d'image face à Unreal ne se liront qu'à partir de P3 (scène de comparaison `cmp-1`).

**Ce qui reste incertain.**
- L'effet réel des « classes » de priorité du système, le coût d'un réveil, la cession du processeur sous charge : attendent le banc préparatoire.
- La règle n'a été jouée que sur des machines simulées : jamais testée avec un seul cœur, 64 ou 128 cœurs, ni sous Linux ou Windows.
- La bibliothèque de lecture de la machine est jeune (un an et demi) ; le mode basse consommation n'a jamais été basculé pour voir ce qu'il fait des cœurs.

**Étapes de fabrication.** 7 lots (L0 à L6). D'abord les dépendances et la lecture de la machine, puis le noyau d'exécution ; ensuite le graphe de tâches et les voies et travaux de fond en parallèle ; enfin les commandes et le banc.

**Questions qu'on te pose.**

**Q1. Quels cœurs le moteur garde-t-il pour le travail de fond ?**
Pourquoi c'est important : cela joue sur la régularité de l'image et sur la vitesse des chargements.
- (a) (conseillé) : cœurs lents au fond et rapides à l'image ; sur cœurs tous pareils, un seul réservé au fond (un sur seize au-delà) ; quand aucune image n'est en calcul, tous chargent. Image régulière.
- (b) les cœurs lents aident aussi l'image dès le départ : quelques images par seconde de plus dans les scènes chargées, mais moins régulières.
- (c) toujours une part fixe de cœurs au fond : charge plus vite pendant le jeu, calcule l'image avec moins de cœurs.
Étiquette : **technique : suivre le conseil suffit** (c'est un réglage modifiable ensuite).

**Q2. (À poser seulement si le banc `prep-ordonnanceur` A trouve cela meilleur) Une priorité fixe pour les travailleurs de l'image ?**
Pourquoi c'est important : elle peut rendre l'image un peu plus régulière sous forte charge, mais le système ne peut plus ménager la batterie ni la chaleur.
- (a) (conseillé) : garder la classe « interactive » du système.
- (b) passer à la priorité fixe : retire ces threads du système de classes pour toujours.
Étiquette : **technique : suivre le conseil suffit.**

**Q3. Prendre une bibliothèque jeune (`gdt-cpus`) pour lire la machine et classer les threads ?**
Pourquoi c'est important : elle donne aussi la lecture des machines Linux et Windows ; rien ne change pour l'auteur.
- (a) (conseillé) : la prendre, enfermée dans une seule crate, remplaçable par quelques lignes à nous.
- (b) écrire ces lignes nous-mêmes tout de suite dans une crate-frontière (code « non sûr ») : la règle DEC-083 le déconseille quand une solution vérifiée existe.
Étiquette : **technique : suivre le conseil suffit.**

**Q4. Quelle part de la machine le jeu prend-il par défaut pour calculer l'image ?**
Pourquoi c'est important : tout pour le jeu, ou de la place pour le reste de l'ordinateur (éditeur, navigateur).
- (a) (conseillé) : tous les cœurs rapides non déjà pris, et au moins la moitié de la machine (Mac de référence : 8 pour l'image, 4 pour le fond ; PC de 16 cœurs égaux : 15 et 1).
- (b) toujours un cœur rapide libre pour le reste : machine plus réactive, environ un huitième de calcul en moins sur un Mac comme le tien.
Étiquette : **à décider par toi** (le produit : le joueur peut changer le réglage, la question porte sur le défaut).

---

## 4. `ecs.md` : le stockage des objets du jeu

**À quoi ça sert.** L'ECS, c'est la façon de ranger en mémoire tous les objets d'un jeu (personnages, lumières, décors) et leurs données, par colonnes, pour que les calculs les parcourent vite. Ce plan décrit ce « monde », comment on l'interroge, comment on suit ce qui a changé, et comment le moteur décrit ses propres données (la « réflexion », que les outils réutilisent).

**Ce que ça change pour toi.**
- Les parties du jeu qui touchent des données différentes tournent en même temps sur tous les cœurs ; celles qui se gêneraient sont mises l'une après l'autre avant que le jeu tourne.
- Un jeu qui ne change presque rien coûte presque rien : une partie dont les données n'ont pas bougé ne tourne pas.
- Une partie qui toucherait une donnée qu'elle n'a pas annoncée est arrêtée sans rien abîmer.
- Le jeu se déroule exactement pareil sur un petit portable et sur une grosse machine ; les mondes très grands n'ont pas de tremblement loin du centre (positions en double précision).

**En quoi c'est mieux que le moteur de référence, et comment on le prouvera.** Rien n'est mesuré à ce jour : le design dit explicitement que la vitesse n'a pas été chronométrée.
- Créer des milliers d'objets par image sans verrou ni allocation individuelle ; ordre fixe, sans clé fournie par l'auteur. Banc annoncé `bench/ecs-structure`.
- Aucune pause liée à la taille du monde (pas de ramasse-miettes ni de compactage périodique) ; banc `bench/ecs-changement`.
- Une description unique des données pour commandes, réglages, scène, éditeur et réseau. Les gains de temps d'image face à Unreal se liront à partir de P3.

**Ce qui reste incertain.**
- Aucune vitesse n'est mesurée : tout chiffre est une proposition ou un seuil, et plusieurs choix attendent les bancs `prep-ecs`.
- Plusieurs essais n'ont pas été faits (analyse des fichiers texte par la réflexion, somme par paires, vectorisation de la détection de changement).
- L'écart de vitesse du Rust « sûr » (sans `unsafe`) face à l'idéal n'est connu qu'après le banc : voir la question 4.

**Étapes de fabrication.** 9 lots (L1 à L9). La réflexion d'abord (L1, L2), puis le stockage, les changements, les modifications différées, les systèmes, le placement, les commandes ; les bancs à la fin. Chaque lot attend le précédent.

**Questions qu'on te pose.**

**Q1. Écrire notre propre ECS plutôt que prendre une bibliothèque existante ?**
Pourquoi c'est important : c'est ce qui décide si le jeu exploite tous les cœurs, et si on dépend d'un autre projet.
- (a) (conseillé) : l'écrire en Rust sûr, si le banc confirme sa vitesse.
- (b) partir de `hecs` et écrire autour ce qui lui manque (on réécrit presque tout en subissant ses choix).
- (c) partir de `bevy_ecs`, avec une crate-frontière (`unsafe`) : on suit les changements d'un autre projet tous les quelques mois.
Étiquette : **à décider par toi** (coût, délai, dépendance).

**Q2. Les positions du monde en double précision, partout, sans recentrage ?**
Pourquoi c'est important : un monde aussi grand qu'on veut, sans tremblement loin du centre, mêmes coordonnées en réseau.
- (a) (conseillé) : oui ; un peu plus de mémoire par objet.
- (b) positions plus compactes, relatives à une origine qui suit la caméra : un peu moins de mémoire, mais des recentrages à gérer.
Étiquette : **à décider par toi** (le produit).

**Q3. Savoir par défaut, pour chaque objet, ce qui a vraiment changé ?**
Pourquoi c'est important : quand un objet sur cent bouge, l'affichage, la sauvegarde et le réseau ne s'occupent que de lui.
- (a) (conseillé) : oui, si le banc montre un coût de moins de 10 % à l'écriture ; 4 octets par donnée suivie ; retirable pour une donnée que personne ne suit.
- (b) seulement par paquets d'objets : plus léger, mais un objet qui bouge fait retravailler tout son paquet.
Étiquette : **technique : suivre le conseil suffit.**

**Q4. (À poser seulement si le banc montre le Rust sûr plus lent de plus de 10 % sur une opération chaude) Que faire de l'écart ?**
Pourquoi c'est important : il se lirait en images par seconde sur les scènes très peuplées, et touche la règle sur `unsafe`.
- (a) (conseillé) : accepter l'écart s'il reste sous 25 %, et le remesurer à chaque chantier.
- (b) prendre une bibliothèque éprouvée pour le seul rangement des données (`hecs` ou le stockage de `bevy_ecs`) : une pièce du moteur chez un autre projet.
- (c) en dernier recours, une petite crate-frontière avec du code `unsafe` ; elle ne s'ouvre qu'avec les trois écrits de DEC-083.
- (d) accepter l'écart, quel qu'il soit.
Étiquette : **à décider par toi** (règle du projet sur `unsafe`, performance).

**Q5. Admettre une « possession partagée » d'infrastructure dans le moteur ?**
Pourquoi c'est important : la règle dit « pas de comptage de références dans les données de jeu ». Les tâches du moteur vivent plus longtemps qu'une image, donc chacune garde une part du stockage, prise hors d'une image.
- (a) (conseillé) : l'admettre et l'écrire dans la règle, à trois conditions : une seule par monde, prise hors d'une image, montrée par une commande (`world.status`).
- (b) l'interdire : les systèmes tournent l'un après l'autre, le jeu n'utilise qu'un cœur pour la logique (plusieurs fois plus lent sur 8 cœurs).
- (c) l'interdire et ouvrir une crate-frontière (`unsafe`) pour prêter le monde aux tâches.
Étiquette : **à décider par toi** (règle du projet).

---

## 5. `frame.md` : le déroulement d'une image

**À quoi ça sert.** C'est la « boucle » du moteur : elle lit l'horloge, décide ce qui doit être calculé, et le lance, en faisant se chevaucher la simulation, la préparation de l'affichage et le travail de la carte graphique, sans que rien n'attende autre chose. Le monde avance par pas de temps fixes (même cadence quel que soit l'écran) et l'image est interpolée entre deux pas pour rester fluide.

**Ce que ça change pour toi.**
- Une partie se rejoue exactement pareil quel que soit l'écran, le ralenti ou la machine.
- Une scène immobile ne coûte presque rien : aucun calcul, aucune image, aucun réveil régulier (visé : 1 réveil par seconde au plus pour tout le processus).
- Pause, ralenti et pas-à-pas sont des commandes ; le ralenti ne change pas la taille des pas.
- Plusieurs mondes peuvent avancer en parallèle, sans monde « courant » global.
- Ce que le joueur pilote (caméra, personnage) peut s'afficher depuis son geste le plus récent.

**En quoi c'est mieux que le moteur de référence, et comment on le prouvera.** Rien n'est mesuré à ce jour.
- Aucune attente bloquante entre étages ; les benchs `bench/frame-pipeline` et `bench/scene-immobile-cpu` le diront.
- Mouvement plus régulier et latence d'entrée plus courte qu'Unreal : mesures C-6 et C-7, face à Unreal, à partir de P2 et P3 seulement.
- Plus d'images par seconde (C-10) : se lira sur la scène de comparaison de P3.

**Ce qui reste incertain.**
- La précision de l'attente sous macOS, le coût d'un réveil et les seuils proposés : à mesurer.
- La chaîne de latence est une somme de termes, aucun n'est mesuré ; la part d'Unreal vient de la lecture de la spec.
- L'interpolation sur la carte graphique est conçue, non essayée (elle viendra avec P3) ; les détails d'affichage sous macOS et Windows relèvent de P2.

**Étapes de fabrication.** 9 lots (L0 à L8). Un squelette, puis horloge et pistes, conducteur, graphe du pas, sommeil, commandes ; la publication et l'interpolation partent en parallèle de l'horloge ; l'exemple et les bancs terminent.

**Questions qu'on te pose.**

**Q1. À quelle cadence le monde d'un nouveau jeu avance-t-il ?**
Pourquoi c'est important : cela joue sur la réactivité, le calcul demandé, et le comportement identique au web.
- (a) (conseillé) : 60 fois par seconde, comme la version web ; passe à 120 si la mesure de P2 montre un jeu moins réactif qu'Unreal.
- (b) 120 fois par seconde dès maintenant : un peu plus réactif, deux fois plus de calcul.
- (c) la cadence de l'écran : une partie ne se rejoue pas pareil sur deux écrans.
Étiquette : **à décider par toi** (le produit ; l'auteur peut toujours changer la valeur).

**Q2. Quand plus rien ne bouge, le jeu s'endort-il de lui-même ?**
Pourquoi c'est important : un menu calme ne fait pas chauffer la machine ni ne vide la batterie.
- (a) (conseillé) : oui, et il dit ce qui le garde éveillé.
- (b) non par défaut : le jeu tourne à plein même quand rien ne se passe.
Étiquette : **technique : suivre le conseil suffit.**

**Q3. Le ralenti change-t-il la simulation ?**
Pourquoi c'est important : un saut ou une collision doivent-ils donner le même résultat au ralenti ?
- (a) (conseillé) : non, il espace les calculs sans changer leur taille.
- (b) oui, il réduit la taille de chaque calcul : le ralenti peut changer l'issue d'une action.
Étiquette : **technique : suivre le conseil suffit.**

**Q4. Ce que le joueur pilote peut-il être affiché depuis son dernier geste, avant que le monde l'ait calculé ?**
Pourquoi c'est important : cela décide de la sensation de réponse du personnage.
- (a) (conseillé) : oui pour la caméra et tout ce que le jeu marque (son personnage, l'objet tenu) ; l'écart se résorbe en quelques images ; une petite fonction d'affichage à écrire.
- (b) seulement la caméra : le personnage peut paraître en retard.
- (c) rien : tout attend le calcul, avec un retard d'un pas.
Étiquette : **à décider par toi** (le produit : ressenti et travail demandé à l'auteur).

---

## 6. `reglages.md` : tout est réglable

**À quoi ça sert.** C'est le registre de tous les réglages du moteur et des jeux (règle n°4 : rien n'est en dur). Chaque réglage est déclaré une fois (nom, défaut, bornes, droits) et se lit dans le jeu sans coût. Il existe aussi des « profils » (niveaux de rendu, types d'appareils) et un schéma dont l'éditeur tirera ses formulaires.

**Ce que ça change pour toi.**
- Chaque réglage vient de six sources dans un ordre écrit et fixe ; on lit par commande qui a posé une valeur et ce qui reviendrait si on la retirait.
- Un défaut ne suppose jamais la machine : sur un appareil inconnu, le moteur applique des règles fondées sur ses capacités, au lieu d'un profil vide.
- Un choix du joueur n'est jamais perdu à l'enregistrement ; une ligne fausse est signalée avec son fichier et sa ligne.
- Un contrôle automatique repère les valeurs écrites en dur dans le moteur.

**En quoi c'est mieux que le moteur de référence, et comment on le prouvera.** Rien n'est mesuré à ce jour.
- Six sources au lieu de seize rangs ajoutés au fil des versions ; une seule règle pour les profils. Tests de résolution et de provenance.
- Lire un réglage coûte la lecture d'un champ (aucun verrou, aucune recherche par nom) : banc `bench/reglages`, écart visé « dans le bruit ».
- Écriture visée à 1 µs au plus, sans allocation ; ce design n'apporte rien au temps d'image par lui-même (il ne le dégrade pas, c'est ce que le banc montrera).

**Ce qui reste incertain.**
- La vitesse et le poids des formats de fichier attendent un banc préparatoire ; la bibliothèque `kdl` (conservation de la forme d'un fichier modifié) n'est pas essayée.
- Les faits de la carte graphique et de l'écran viendront de P2 ; le nombre final de réglages est estimé, pas compté.
- L'effet réel du mode basse consommation sur les cœurs n'est simulé que par des machines synthétiques.

**Étapes de fabrication.** 7 lots dont le L5 n'en est pas un : c'est une demande au lot d'outillage de `core.md` (contrôle des valeurs en dur). Les autres : le cœur du registre, les macros (en parallèle), les fichiers et les commandes (en parallèle), l'intégration, puis le banc.

**Questions qu'on te pose.**

**Q1. Le choix du joueur face aux valeurs d'une scène.**
Pourquoi c'est important : cela décide qui a le dernier mot entre le joueur et l'auteur.
- (a) (conseillé) : pour un réglage laissé au joueur, son choix l'emporte sur la scène et le projet ; ce qui fait l'ambiance d'une scène est marqué « réservé à l'auteur » et le joueur n'y touche pas.
- (b) la scène l'emporte toujours : elle peut annuler sans le dire un choix du joueur.
Étiquette : **à décider par toi** (le produit).

**Q2. Une préférence du joueur égale au défaut : la garde-t-on ?**
Pourquoi c'est important : une mise à jour qui change un défaut ne doit pas toucher ce que le joueur avait choisi.
- (a) (conseillé) : tout choix est gardé, même égal au défaut du moment.
- (b) seules les différences sont gardées : fichier plus court, mais les choix du joueur peuvent changer après une mise à jour.
Étiquette : **technique : suivre le conseil suffit.**

**Q3. Le fichier de réglages du joueur dans un jeu livré.**
Pourquoi c'est important : cela décide si tes joueurs peuvent régler à la main ce que le menu ne propose pas.
- (a) (conseillé) : fichier texte lisible et modifiable ; chaque ligne est vérifiée, une ligne fausse est signalée et ignorée, jamais de plantage.
- (b) fichier illisible pour le joueur : seul le menu change les réglages.
Étiquette : **à décider par toi** (le produit).

**Q4. Ce qu'un joueur peut changer dans un jeu livré, y compris par la ligne de commande.**
Pourquoi c'est important : une ligne de commande ouverte ne doit pas permettre de toucher au jeu lui-même.
- (a) (conseillé) : seulement les réglages que l'auteur marque « au joueur », par le menu, le fichier et la ligne de commande.
- (b) les mêmes, mais pas par la ligne de commande.
- (c) tout réglage : un joueur peut changer des réglages qui touchent le jeu lui-même.
Étiquette : **à décider par toi** (le produit et la sécurité).

**Q5. Le contrôle des valeurs écrites en dur : bloquant ou avertissement ?**
Pourquoi c'est important : c'est une règle du projet, qui peut retarder une fusion.
- (a) (conseillé) : il bloque la fusion d'un lot, avec une courte liste de valeurs admises (0 et 1) et les constantes nommées et justifiées ; la CI le garantit.
- (b) il avertit seulement, et la relecture de conformité tranche : une valeur figée peut passer.
Étiquette : **à décider par toi** (règle du projet).

**Q6. Le code du jeu peut-il changer un réglage en pleine partie, depuis la simulation ?**
Pourquoi c'est important : cela touche au rejeu exact des parties et à la façon d'écrire les jeux.
- (a) (conseillé) : non : un réglage change par le menu, l'éditeur, un outil ou la ligne de commande, et prend effet au pas suivant ; ce qui doit changer pendant la partie (difficulté adaptative, vitesse de ralenti) est une donnée du jeu, pas un réglage. Une partie rejouée donne la même chose.
- (b) oui, avec un délai de quelques pas ; le rejeu le refait au même pas grâce au relevé.
Le design applique déjà (a) en attendant ta réponse. Choisir (b) demanderait d'amender ce plan, `commandes.md` et `ecs.md`.
Étiquette : **à décider par toi** (le produit).

---

## 7. `scene.md` : les scènes et leurs fichiers

**À quoi ça sert.** Une scène est le document que l'éditeur ouvre et enregistre, et que le jeu charge. Ce plan décrit son format de fichier (texte lisible, adapté à git), ses versions et leurs conversions, ses identités stables, ses compositions réutilisables, son chargement sans à-coup, son enregistrement sûr et son annulation.

**Ce que ça change pour toi.**
- Rien n'est perdu en silence : un composant d'un module absent, un champ inconnu ou un bloc trop récent est gardé tel quel, réécrit à l'identique et signalé.
- Les liens entre objets survivent au renommage, au déplacement et à la fusion git (chaque objet a une identité qui ne dépend ni du nom ni du fichier).
- On peut annuler une action précise ; un assistant IA qui travaille sur la même scène ne défait pas ton travail en défaisant le sien.
- Ajouter une propriété à un objet de jeu se fait en un seul geste ; les scènes anciennes prennent le défaut, le moteur le dit, et la valeur est écrite au prochain enregistrement.
- Un document plus récent que le moteur s'ouvre en lecture partielle au lieu d'être refusé en entier.

**En quoi c'est mieux que le moteur de référence, et comment on le prouvera.** Rien n'est mesuré à ce jour : tout chiffre de vitesse est un seuil visé.
- Une scène s'ouvre plus vite qu'Unreal à contenu égal : visé, au minimum « strictement plus vite », cible deux fois plus vite. Banc `bench/cmp-scene-files`, qui n'existera qu'avec les scènes de comparaison de P3.
- Un objet pèse au moins cinq fois moins en édition (visé : 600 octets au plus par objet, contre 3 168 relevés chez Unreal) ; banc `bench/scene-document`.
- Le chargement ne bloque jamais une image, et l'annulation d'un champ n'enregistre que ce champ.

**Ce qui reste incertain.**
- Aucune vitesse mesurée (lecture, écriture, ouverture face à Unreal) ; la fusion par git du format n'est pas essayée.
- Sur Windows (et Linux), la sécurité de l'enregistrement face à une coupure est conçue, jamais essayée ; la durabilité d'un renommage sur le système de fichiers d'Apple n'est pas documentée (à vérifier).
- La traduction exacte du format texte par `toml_parser` n'a été essayée que sur les événements.

**Étapes de fabrication.** 10 lots (L0 à L9). Un squelette, le format et la migration, puis le document, les compositions, la projection dans le monde ; l'édition et l'enregistrement en parallèle ; les commandes ; les bancs à la fin. Un banc préparatoire doit être mesuré avant ta validation.

**Questions qu'on te pose.**

**Q1. Le document de scène : une partie du moteur au choix, ou toujours présente ?**
Pourquoi c'est important : un jeu livré qui lit des scènes déjà préparées n'a pas besoin de ce code (lié à la question 9 de `core.md`).
- (a) (conseillé) : au choix, pris par défaut dans chaque nouveau projet ; un jeu livré peut s'en passer et reste plus léger.
- (b) toujours présente : le jeu livré emporte de quoi éditer des scènes sans jamais s'en servir.
Étiquette : **à décider par toi** (le produit).

**Q2. Une valeur égale au défaut : l'écrire dans le fichier ou la laisser suivre le code ?**
Pourquoi c'est important : une scène ouverte dans un an doit être celle qu'on a laissée.
- (a) (conseillé) : l'écrire ; si le moteur change un défaut, les scènes ne bougent pas.
- (b) ne pas l'écrire : fichiers plus courts, mais un changement de défaut change toutes les scènes sans qu'on le voie.
Étiquette : **technique : suivre le conseil suffit.**

**Q3. Quand le jeu charge une grande scène, par défaut ?**
Pourquoi c'est important : cela décide si le chargement est sans à-coup ou fait attendre.
- (a) (conseillé) : les objets apparaissent petit à petit, sans à-coup.
- (b) tout d'un coup : la partie qui charge attend, le reste continue (adapté à un écran de chargement qui vit à part).
Étiquette : **technique : suivre le conseil suffit** (l'auteur peut choisir l'autre par un réglage).

**Q4. Annuler quand une personne et une IA travaillent sur la même scène ?**
Pourquoi c'est important : une IA ne doit pas défaire ton travail en défaisant le sien.
- (a) (conseillé) : chacun annule une action précise ; si quelqu'un a modifié les mêmes choses depuis, l'annulation est refusée avec la liste de ce qui gêne.
- (b) une seule pile : on annule le dernier changement, quel qu'en soit l'auteur.
Étiquette : **à décider par toi** (le produit : la façon de travailler avec une IA).

**Q5. Deux personnes ou agents qui modifient en même temps ?**
Pourquoi c'est important : cela fixe les règles de conflit.
- (a) (conseillé) : la dernière modification d'un même réglage d'un même objet l'emporte ; qui veut être sûr le demande (la commande est refusée si la scène a changé entre-temps).
- (b) exiger ce contrôle de toute IA : plus de protection, mais chaque IA doit relire avant chaque modification.
Étiquette : **technique : suivre le conseil suffit.**

**Q6. Les très grandes scènes : un fichier ou plusieurs ?**
Pourquoi c'est important : cela touche ce qui bouge dans ton dépôt git.
- (a) (conseillé) : un seul fichier tant que l'auteur ne demande pas de répartir ; le moteur le propose au-delà d'une taille.
- (b) répartir automatiquement au-delà d'une taille : un enregistrement peut un jour réécrire toute la scène en centaines de fichiers.
Étiquette : **technique : suivre le conseil suffit.**

**Q7. Quand l'auteur ajoute une propriété à un objet de jeu, que deviennent ses scènes déjà écrites ?**
Pourquoi c'est important : cela fixe le travail demandé à l'auteur à chaque évolution.
- (a) (conseillé) : elles prennent le défaut, le moteur le dit à chaque ouverture, la valeur est écrite au prochain enregistrement ; une conversion n'est demandée que pour un changement de nature ou de sens.
- (b) chaque ajout demande de déclarer une nouvelle version et d'écrire la conversion, même pour « prendre le défaut » (quatre gestes à chaque fois, pour une garantie à peine plus forte).
Étiquette : **technique : suivre le conseil suffit.**

---

## Récapitulatif

| Plan | Questions | « À décider par toi » |
|------|:---:|-----------------------|
| `core.md` (socle) | 9 | Q1 (licence des maths), Q2 (conseils sur les modules), Q3 (choix des modules), Q5 (temps de compilation promis), Q6 (modules par défaut), Q7 (lecture de DEC-102), Q9 (module en développement seulement) : 7 |
| `commandes.md` (commandes) | 6 | Q1 (vérifier avec les outils de référence), Q2 (`link` dans un jeu livré), Q4 (confirmation des effacements), Q5 (Windows) : 4 |
| `ordonnanceur.md` (cœurs) | 4 | Q4 (part de la machine prise par défaut) : 1 |
| `ecs.md` (objets du jeu) | 5 | Q1 (notre ECS ou une bibliothèque), Q2 (double précision), Q4 (écart du Rust sûr, si posée), Q5 (possession partagée) : 4 |
| `frame.md` (image) | 4 | Q1 (cadence), Q4 (affichage du geste du joueur) : 2 |
| `reglages.md` (réglages) | 6 | Q1 (joueur ou scène), Q3 (fichier lisible), Q4 (ce que le joueur change), Q5 (contrôle des valeurs en dur), Q6 (code du jeu qui change un réglage) : 5 |
| `scene.md` (scènes) | 7 | Q1 (document au choix), Q4 (annulation personne et IA) : 2 |
| **Total** | **41** | **25** |

Deux questions en attente sont conditionnelles : `ordonnanceur.md` Q2 (seulement si le banc le justifie) et `ecs.md` Q4 (seulement si le Rust sûr est trop lent). Les étiquettes « à décider par toi » et « technique » sont mon classement de présentation ; les designs ne les portent pas.
