# Étude : le serveur de simulation et le protocole des services en ligne (P9b)

Étude de recherche et développement (DEC-140), écrite le 2026-12-05 par l'agent de recherche.
Elle sert le design `serveurs.md` (P9b), `reseau.md` (P9) et le projet Trillion3D Server
(DEC-137). Lecture seule, sans code : rien n'a été compilé, mesuré ni lancé. **Aucun chiffre
ci-dessous n'est une mesure de notre moteur** : ce sont des valeurs publiées par des tiers, avec
leur matériel quand il est connu, ou des calculs d'hypothèse dits comme tels.

**Ce que cette étude ajoute.** `etude-multijoueur.md` (2026-11-18) a posé le modèle (serveur qui
fait foi, canaux, services autour) et gardé beaucoup de points « non vérifié ». Cette étude ne la
refait pas : elle rouvre les sources, ajoute ce qui est paru en 2025 et 2026, chiffre ce qui peut
l'être (coût d'une partie par cœur, joueurs par canal, mise à l'échelle), cherche les brevets du
découpage en zones et de la reprise, et dit ce qui reste sans mesure publiée. Quand elle corrige
l'étude de 2026-11-18, elle le dit.

**Marques.** Chaque affirmation qui compte porte l'une de trois marques.

- **[source]** : lu dans une page ouverte pendant cette recherche (lien ou nom précis).
- **[inférence]** : mon raisonnement pour notre moteur. Ce n'est pas un fait.
- **[non vérifié]** : vu seulement dans un résumé de moteur de recherche, une page tierce ou
  commerciale, ou une page que je n'ai pas pu ouvrir. À rouvrir avant de s'en servir dans un design.

**Ce que la recherche a pu lire.** Une quarantaine de requêtes web et une vingtaine de pages
ouvertes. Trois pages n'ont pas pu être ouvertes (le blog technique d'Epic, deux erreurs 403 ; la
page technique de Riot sur les 128 images par seconde, erreur 504, remplacée par sa copie sur
riotgames.com ; le billet d'architecture de New World sur AWS, tronqué). Les mots techniques sont
expliqués la première fois. Unreal et les autres moteurs ne sont cités que pour comparer.
Aucune requête n'a contenu le nom du projet ni un détail du dépôt.

---

## En dix lignes

1. **Le coût d'une partie se compte en millisecondes par image du serveur, et il se mesure avec
   beaucoup de parties à la fois sur la machine, pas avec une seule.** Chez Riot, une partie
   prend environ 1,5 ms par image seule, et 5,7 ms quand 168 instances tournent ensemble : 3,8
   fois plus, à cause du partage du cache et de la mémoire [source : Riot, 2020-08-31].
2. **Un serveur de tir de 10 joueurs à 128 images par seconde vise 2,34 ms par image et plus de 3
   parties par cœur** ; la même équipe a vu ce budget se casser en 2022 par une seule ligne de
   code d'un changement de version du moteur, et ne l'a retrouvé qu'avec un test de 22 joueurs à
   chaque version [source : Riot, 2023-03-09].
3. **Il n'existe aucun chiffre public fiable de bande passante par joueur ni de joueurs par cœur
   pour un jeu précis.** Seuls des hébergeurs commerciaux en donnent, sans méthode. Nous les
   mesurerons nous-mêmes ; l'étude n'en retient aucun [source : recherche, voir §2.10].
4. **Les très gros services ne simulent pas un million de joueurs dans un même monde** : Roblox
   atteint 30,6 millions de joueurs en même temps en multipliant de petites « expériences » sur 24
   centres de données de périphérie [source : Roblox, 2025-06-24] ; les mondes persistants
   découpés en zones (Albion, Dune, New World) gardent des zones fixes.
5. **Le découpage dynamique à autorité mouvante reste le point dur et breveté.** Deux brevets
   d'Improbable (passage d'autorité entre « workers » et équilibrage de charge) sont en vigueur
   jusqu'en 2037 environ ; Star Citizen, qui l'a visé, n'a livré en 2026 qu'un maillage
   « quasi dynamique » [source : Google Patents ; MassivelyOP, 2026-02-06].
6. **La protection contre la triche la plus efficace est de ne pas envoyer** : le « brouillard de
   guerre » du serveur de Valorant coûte moins de 2 % d'une image avec une table de visibilité
   précalculée, contre environ 50 % pour son premier essai [source : Riot, 2020-04-14]. Elle touche
   pourtant à un brevet à faire lire (DEC-197, T-NON-27).
7. **Les services d'hébergement de serveurs de jeu tiers disparaissent** : Hathora a fermé le
   2026-05-05 ; l'hébergement Multiplay d'Unity a perdu son support le 2026-03-31 [source : blog
   Gameye, concurrent, dates à recouper]. Cela justifie DEC-137 (interfaces remplaçables, aucun
   service imposé).
8. **Le langage commun du marché pour le plan de contrôle est gRPC** (Agones, Open Match 2) ; le
   paquet de jeu reste un format à nous [source : documentation Agones et Open Match 2].
9. **Une panne de serveur se couvre par des photos périodiques**, pas par un second serveur qui
   répète tout ; la reprise d'un joueur est une réservation de place qui expire [source : guide
   AWS ; API GameLift ; inférence].
10. **Ce qui fera de nous les meilleurs** : un canal qui coûte peu à créer et à déplacer, mesuré
    avec N canaux par machine ; des zones fixes en ensembles de cellules avec passage en deux
    temps ; une pertinence qui sert aussi de rempart contre la triche ; un protocole à deux
    étages (paquets à nous, contrôle en gRPC) ; une interface d'orchestration qui parle comme
    Agones sans en dépendre.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

**Décisions qui bornent le sujet** (lues dans `docs/plan/decisions.md`) [source] :

- **DEC-136** : tout est multijoueur par défaut ; une partie solo est un seul monde qui fait foi,
  réseau éteint ; le client prédit et se corrige en revenant en arrière puis en rejouant ; la
  logique de jeu est la même partout.
- **DEC-137** : deux projets. Le serveur de simulation reste ici (le moteur sans fenêtre) ; les
  services en ligne vivent dans Trillion3D Server ; Desktop écrit le protocole commun et ses
  interfaces. Échelle visée : de l'ordre de 1 000 000 de joueurs en même temps, jamais dans un
  seul processus ; PC et consoles en jeu croisé ; ce qui demande un kit de console est « conçu
  sans être mesuré ».
- **DEC-296** : la prédiction de la physique est active dans les modules réseau ; le module de
  physique est partagé avec le moteur web.
- **DEC-302** : (1) le serveur confirme chaque zone qu'un client dit avoir chargée ; (2) un seul
  découpage du monde pour le chargement, le réseau, la pertinence et la sauvegarde, avec un
  réglage par usage ; (3) un appel distant refusé est compté et refusé, sans expulsion, sauf
  au-delà d'un quota ; (4) un joueur qui revient après une coupure retrouve son identité pendant
  une durée réglable.
- **DEC-197, DEC-198, T-MON-17, T-NON-27** : des zones de serveur sont des ensembles de cellules ;
  la migration d'une cellule est l'extraction de ses entités ; le brevet US 2010/0113159 se lit
  avant le design ; on ne conçoit jamais de « deltas de visibilité précalculés par région de
  vue » (US 9,489,762).
- **Le programme est déjà esquissé** dans `docs/design/core.md` (les rôles `solo`, `local_pair`,
  `host`, `join`, `server`, `scripted_player`) : « `server` : une piste `authority` par canal,
  aucun étage de sortie ».

**La question que l'étude tranche** : quel serveur de simulation, quelle taille de canal, quel
découpage en zones, quel passage d'un serveur à l'autre, quel protocole avec les services, quelle
sécurité, pour que Trillion3D Desktop fasse **mieux** que ce qui existe, sans faire un projet que
la machine d'un seul développeur ne peut pas tester ?

---

## 2. L'état de l'art, technique par technique

### 2.1 Le serveur qui fait foi : ce qu'il coûte par partie

**Ce que c'est.** Le serveur est le seul à décider de l'état du jeu. Il avance à pas fixe (un
« tick » : 20, 30, 60 ou 128 fois par seconde). Chaque pas doit finir avant le suivant ; sinon la
partie ralentit pour tout le monde.

**Les chiffres publiés les plus solides** (tous du même éditeur, sur le moteur d'Unreal) :

| Fait | Valeur | Source et date |
|---|---|---|
| Cadence visée | 128 pas/s, donc 7,8125 ms par pas | Riot, 2020-08-31 [source] |
| Budget par pas pour une partie de 10 joueurs | 2,34 ms (10 % réservés au système et aux autres logiciels) ; 22 joueurs : environ 5,2 ms | Riot, 2020-08-31 et 2023-03-09 [source] |
| Parties par cœur | but : « mieux que 3 » ; avec 3 par cœur, un hôte de 36 cœurs porte 108 parties, 1 080 joueurs | Riot, 2020-08-31 [source] ; la valeur obtenue n'est pas publiée |
| Passage de 1 à 168 instances sur une machine | de 1,5 ms à 5,7 ms par pas | Riot, 2020-08-31 [source] ; le matériel de ce test n'est pas détaillé |
| Matériel | passage de Xeon E5 à Xeon Scalable : environ 30 % ; horloge du système changée de `xen` à `tsc` : 1 à 3 % | Riot, 2020-08-31 [source] |
| Une ligne qui coûte cher | une mise à jour de version du moteur a fait répliquer beaucoup plus souvent : détectée le 2022-08-25, cause trouvée le 2022-09-01 ; après correction, pas total en baisse de 15 % par rapport à avant la panne ; depuis le correctif 5.07, plus de 99,3 % des pas tiennent les 128 pas/s ; test de 22 clients à chaque version | Riot, 2023-03-09 [source] |
| Animation sur le serveur | environ 0,3 ms par pas après optimisation ; un seul fil d'exécution, 3 parties par cœur | blog technique d'Epic sur Valorant [non vérifié : résumé de recherche, page non ouverte] |

**Autres points de comparaison** :

- Fortnite : le premier but d'Epic était 100 joueurs à 20 Hz sur un serveur dédié, avec au plus 25
  (salle d'attente) puis 50 (en jeu) joueurs mis à jour par pas, et une limite de fréquence des
  envois du client ; l'outil de pertinence (« replication graph ») de 2018 réduit le travail
  répété du serveur [non vérifié : résumé de recherche du blog technique d'Epic, 2017-10 et
  2018-12 ; page refusée (403)].
- Overwatch : 21 pas/s au lancement, un mode « haute bande passante » à 60 pas/s sur PC ensuite
  [non vérifié : résumés de presse]. L'architecture à composants du jeu a été présentée à la GDC
  2017 par Tim Ford [source : fiche de la présentation sur GDC Vault, texte non lu].
- Nakama (serveur de jeu libre, Apache-2.0) : un match qui fait foi tourne à 1 à 60 appels de
  boucle par seconde, et si le travail dépasse la fenêtre, les pas sont fondus, pas sautés
  [source : documentation Heroic Labs ; licence : dépôt, résumé de recherche].
- Photon Fusion 2.1 : cadence de 8 à 256 Hz permise ; « jusqu'à 200 joueurs à 60 Hz » et « six fois
  moins de bande passante que Mirror » sont des affirmations commerciales sans méthode [non
  vérifié : page du vendeur].
- Hyperion (serveur de Minecraft en Rust, ECS Flecs, couche de relais devant la logique) : 1 000
  joueurs traités en 455,53 µs sur 12 cœurs, en 2024-07 ; le « plus de 100 000 joueurs » est une
  **extrapolation**, pas un essai ; le matériel exact n'est pas dit [source : page du projet, qui
  est promotionnelle]. À retenir comme **ordre de grandeur de ce qu'un ECS en Rust peut faire
  sur un cas simple**, pas comme une preuve.
- Roblox, « autorité du serveur » (2026) : le client prédit, revient au dernier état sûr du
  serveur et rejoue ; le billet technique du 2026-05-08 dit que rejouer 100 ms de latence coûte
  « 6,25 fois » la charge d'un jeu où le client fait foi (il ne dit pas de quel côté), que la
  priorité interne est de réduire ce coût (injection de latence dynamique en prototype, prédiction
  partielle, rejeu à basse fidélité en recherche), qu'un retour en arrière du serveur pour les
  tirs n'existe pas encore, et que prédire les autres joueurs est optionnel [source : forum des
  développeurs Roblox, 2026-05-08 ; annonce du 2026-07-09]. **Cela confirme DEC-136** : le plus
  grand service de jeu en ligne passe lui aussi à « serveur qui fait foi + prédiction +
  retour en arrière », et il avoue que le rejeu est son principal coût.

**Pièges** [inférence appuyée sur Riot] : (a) un budget mesuré avec une seule partie est faux
(contention du cache) ; (b) une régression passe inaperçue sans test de charge à chaque version ;
(c) un changement de cadence de réplication ou d'animation se paie sur toutes les parties à la fois.

### 2.2 Combien de joueurs par canal

Un **canal** est ici une partie, une instance ou une zone (DEC-137). Ce que les sources publient :

| Cas | Joueurs par unité | Source |
|---|---|---|
| Valorant | 10 (test de 22) | Riot [source] |
| Fortnite | environ 100 (visé en 2017) | Epic [non vérifié] |
| Dune: Awakening | un « monde » de 20 serveurs ou plus ; plus de 1 000 joueurs par monde, en secteurs | Funcom, via presse [non vérifié : résumés] |
| New World | 2 000 par monde au lancement (une source dit 2 500) | AWS et presse [non vérifié : contradiction, page tronquée] |
| Star Citizen | 500 par fragment en production (2024-12) ; essais à 1 000 puis 2 000 | wiki de la communauté, via recherche [non vérifié] |
| EVE Online | un système solaire par nœud ; 7 548 joueurs à B-R5RB (2014) ; plus de 6 000 à 9-4RP2, avec dilatation du temps | Engadget ; presse [source pour 7 548, non vérifié pour le reste] |
| Roblox | la plupart des « expériences » tiennent quelques dizaines de joueurs ; mais jusqu'à 21,6 millions en même temps dans une seule expérience (Grow a Garden), répartis sur de très nombreux serveurs | Roblox, 2025-06-24 [source] |
| Hadean (démo EVE : Aether Wars, GDC 2019) | 3 852 joueurs et 14 274 vaisseaux, avec des clients d'IA | presse [non vérifié] |

[inférence] La taille juste d'un canal dépend du jeu : de 10 à 100 pour l'action, de 500 à 2 000
pour un monde ouvert, et au-delà **seulement avec une dégradation écrite** (voir §2.3 et la
question 2). Le design ne fixera pas un nombre : il fixera un **réglage** et un banc qui le
mesure (règle n°4).

### 2.3 Zones, grappes et maillage

**Ce que c'est.** Pour dépasser un canal, on découpe le monde en morceaux confiés à plusieurs
serveurs. Trois familles existent.

1. **Zones fixes.** Chaque serveur possède des cartes ou des régions définies d'avance. Albion
   Online découpe le monde en « clusters » d'environ 1 km² répartis sur des serveurs ; un joueur
   qui voyage passe d'un serveur à l'autre, par la base de données ; un seul monde (« shard »)
   pour tous, avec des serveurs régionaux ajoutés plus tard [source : diapositives de la
   conférence Quo Vadis 2016, copie tierce ; Unity, 2026] ; la version des faits sur les
   régions : [non vérifié]. New World découpe son monde en grille de volumes de simulation, dont
   des groupes de 7 machines [non vérifié]. Dune: Awakening fait voler le joueur entre cartes,
   chacune sur un serveur ; les transferts de personnage entre mondes ont été ajoutés au correctif
   1.2.40.0 (un jeton de transfert par semaine) ; des mondes ont été fermés en 2026-05 pour
   rééquilibrer [non vérifié : résumés de presse et de l'éditeur].
2. **Autorité mouvante** (SpatialOS, Star Citizen). Le monde est un seul espace logique ; des
   « workers » reçoivent l'autorité sur des entités ou des composants, et on la leur retire pour
   équilibrer la charge. Les brevets d'Improbable décrivent le passage d'autorité (« handover »,
   avec notification des deux parties après un délai de transition) et le choix du worker receveur
   par un score de « densité de charge » [source : Google Patents ; voir §2.11]. Star Citizen a
   bâti une « couche de réplication » séparée des serveurs de jeu (depuis la 3.18) et un
   « streaming persistant » vers une base en graphe ; un maillage statique est en production fin
   2024, un maillage « quasi dynamique » reste en cours en 2026-02 [source : wiki de la communauté,
   via recherche ; MassivelyOP 2026-02-06 ; non vérifié pour les détails]. SpatialOS : licences
   Unity retirées en 2019, aucun bilan technique trouvé [étude du 2026-11-18, non rouvert].
3. **Dilatation du temps** (EVE Online). Quand un nœud sature, le serveur ralentit son horloge
   (jusqu'à un facteur dix) : tout le monde vit au ralenti plutôt que de perdre des coups. Des
   joueurs ont décrit un combat de moins d'une heure de jeu étiré sur plusieurs heures réelles
   [non vérifié : presse]. CCP lui-même la qualifie de rustine [source : étude du 2026-11-18, Engadget].

**Ce que la recherche universitaire dit** : peu de neuf. Les travaux trouvés sont de 2005 à 2010
(partitionnement adaptatif de Chertov et Fahmy, 2006 ; préserver la localité spatiale donne
jusqu'à un facteur 6 selon Chen et Wu, 2005 ; les « points chauds » demandent de partitionner les
données, pas seulement les tâches) [source : résumés de recherche]. Aucun article récent
comparable à un banc de nos besoins n'a été trouvé. **Je n'ai pas trouvé d'étude de 2023 à 2026
sur les zones de serveurs**, et je ne prétends donc pas à un « état de l'art » académique récent.

**Hadean** (moteur de simulation répartie par arbre octal, démos EVE Aether Wars en 2019 et
Minecraft en 2020 : lobby de 1 024 joueurs en trois jours selon la presse) n'a pas laissé de
publication évaluée par des pairs, d'après la recherche ; état actuel inconnu [non vérifié].

**Ce que cela fait pour nous** [inférence] :
- Les **zones fixes en ensembles de cellules** (DEC-198, T-MON-17) sont le chemin que les jeux en
  production suivent, sans bataille de brevets connue ; l'autorité mouvante est le chemin qui a
  coûté des années à ceux qui l'ont pris.
- **Rien ne force le premier design à l'autorité mouvante** : il faut seulement que le passage
  d'une cellule à une autre soit l'extraction de ses entités (T-ECS-8, `ecs.md` §3.19) et que la
  zone soit un réglage. On pourra rééquilibrer plus tard, sans changer le jeu.

### 2.4 Le passage d'un joueur d'un serveur à l'autre

**Ce que c'est.** Un joueur qui franchit une frontière de zone, ou qu'on déplace d'un canal à un
autre, doit garder son identité, son inventaire et son corps, sans doublon ni perte.

**Ce que font les autres.**

- **Via la base de données** (Albion, 2016) : le serveur A écrit, le serveur B lit, même entre deux
  zones du même serveur [non vérifié : diapositives tierces]. Simple et robuste ; coûte un temps
  de chargement.
- **Voyage visible** (Dune: Awakening) : le passage est un voyage sur une carte, pas une frontière
  invisible [non vérifié].
- **Transfert en deux temps** : A sérialise l'entité, B la crée avec la même identité, B confirme,
  puis A détruit. Une note de conception d'un projet libre (V-Sekai) décrit un état à trois temps
  où l'entité existe un instant dans les deux zones, pour éviter un trou visible [source : note de
  décision du projet, 2026-04-21 ; ce n'est pas une publication évaluée]. Les brevets d'Improbable
  décrivent le même enchaînement côté autorité (§2.11).
- **Réservation de place** : GameLift réserve une place (état `RESERVED`) que le serveur confirme
  par `AcceptPlayerSession` ; faute de connexion validée sous 60 secondes, la place passe à
  `TIMEDOUT` ; ce délai est réglable côté service [source : référence d'API GameLift ; le
  mécanisme exact de reprise après coupure n'est pas décrit : non vérifié]. Agones a un état
  `Reserved` avec une date d'expiration `reservedUntil` : un serveur réservé n'est pas supprimé
  [source : référence de l'API Agones, via recherche].

**Reprise d'un joueur** (DEC-302 point 4) : la spec d'Unreal ne lit aucune reprise au-delà du
changement d'adresse ; un client qui coupe puis revient devient un nouveau joueur
(`docs/specs/reseau.md`, flux 7, point 14) [source]. Les services du marché font de la reprise une
**réservation avec expiration** [inférence appuyée sur GameLift et Agones]. Notre durée est donc
un réglage du canal, et la place retenue est un jeton signé du service, vérifié par le serveur.

**Pièges** [inférence] : (a) deux copies du même joueur si B confirme mais que A plante avant de
détruire : il faut un journal de transfert côté service, qui peut défaire ; (b) un transfert de
groupe réserve les places de tous avant de déplacer le premier ; (c) un état migré vers une version
plus récente du jeu doit passer par la migration de scène (`scene.md`).

### 2.5 Mise à l'échelle et répartition de la flotte

**Orchestration.** Agones (Google, Apache-2.0) fait vivre des serveurs de jeu comme des conteneurs
Kubernetes. États : `Scheduled`, `RequestReady`, `Ready`, `Reserved`, `Allocated`, `Shutdown`
(plus `Error` et `Unhealthy`) ; un serveur `Allocated` ne doit être ni supprimé ni réduit ; le suivi
des joueurs (`PlayerConnect`, `PlayerDisconnect`) est encore alpha ; les compteurs et listes sont en
bêta [source : référence de l'API Agones, via recherche ; des miroirs non officiels se contredisent
sur des détails : à rouvrir sur agones.dev]. Versions : 1.51 (2025-07-29) passe l'autoscaler
programmé en bêta ; 1.53 ajoute une stratégie WebAssembly ; 1.55 est du 2026-01-13 ; des pages 1.59
existent [source : blog Agones]. L'allocation passe par un service gRPC qui se met à l'échelle
séparément ; un banc de charge est livré avec le projet, mais **aucun débit d'allocation n'est
publié** [source : documentation Agones, via recherche].

**Mise en cellules chez Roblox** (2025-06-24) : 24 centres de périphérie qui portent les serveurs de
jeu et deux centres principaux qui portent les services centraux ; un joueur est placé dans le
centre le plus proche ; capacité planifiée jusqu'à deux ans à l'avance (un cycle hebdomadaire
d'essais et de pannes provoquées), « éclatement » vers le nuage en essai ; l'appariement évalue des
milliards de combinaisons par seconde, avec pour but 10 millions d'arrivées en 10 secondes ; il
faut absorber l'arrivée de plus de 21 millions de joueurs dans une seule expérience [source :
Roblox, 2025-06-24]. Leçon : **le plan de contrôle est ce qu'on dimensionne pour la ruée des
arrivées**, pas la simulation.

**Épreuves de charge publiées.** Heroic Labs a fait tenir à Nakama 2 millions de joueurs simulés
sur AWS (25 000 nœuds Fargate générant la charge, base Aurora, quatre heures par scénario ; la
taille des machines de Nakama et de la base n'est pas dite ; aucun débit ni latence chiffrés dans le
billet) [source : blog AWS, 2024-10-01]. Pragma a publié un test à 1 million de joueurs simultanés
(version 0.0.94, 42 machines de charge ; détail non lu) [source : titres des pages d'AWS et de
Pragma ; chiffres non lus]. Les deux sont **des tests de plans de contrôle par des vendeurs**, pas
de simulation de jeu.

**Leçon de 2018 (déjà dans l'étude de 2026-11-18)** : le pic de Fortnite a plié la base, l'appariement
et l'authentification, pas les serveurs de jeu [source : mp1st, via l'étude précédente].

**Les hébergeurs tiers ne durent pas** : Hathora (annonce du 2026-03-04, arrêt le 2026-05-05) et
l'hébergement Multiplay d'Unity (fin du support le 2026-03-31, repris sous licence par Rocket Science
Group et relancé le 2026-07-14) [source : blog Gameye, un concurrent ; la date du billet et ses
verbes au passé sont incohérents : à recouper sur les annonces d'origine]. Rivet (Apache-2.0,
principalement en Rust) a quitté le jeu pour l'orchestration d'agents [source : dépôt, via
recherche]. **Conséquence** [inférence] : aucun service tiers dans le chemin critique ; chaque
service derrière une interface remplaçable, comme DEC-137 le veut ; l'orchestration du moteur ne
doit pas dépendre d'un seul produit.

**Facturation.** Edgegap facture au cœur virtuel, fractionnable par quart ; GameLift place les
conteneurs selon le minimum de la mémoire, des cœurs virtuels et des ports ; leurs calculatrices
prennent « joueurs par partie » et « cœurs par serveur » comme **entrées**, sans en donner la
valeur [source : pages des deux vendeurs, via recherche]. Donc : **la valeur « joueurs par cœur »
n'existe pas en public**, elle se mesure par jeu.

**Calcul d'hypothèse (pas une mesure)** [inférence] : avec la règle de Riot de 3 parties de 10
joueurs par cœur, un million de joueurs ferait environ 33 000 cœurs pour un jeu de tir à 128 pas/s ;
avec un jeu à 20 pas/s et 100 joueurs par partie, le coût par joueur dépend d'un chiffre qui n'est
pas publié. L'étude du 2026-11-18 avait donné 10 000 cœurs sur une hypothèse d'un cœur pour 100
joueurs à 120 Hz : **les deux hypothèses diffèrent d'un facteur 3,3 et aucune n'est mesurée**.
Le banc `bench/serveurs-simulation` tranchera.

### 2.6 Le protocole entre le serveur et les services

**Ce que fait le marché.**

- **Agones** : le serveur de jeu appelle un petit SDK local (gRPC) pour dire `Ready`, envoyer un
  battement de vie (« health »), `Shutdown`, réserver, compter ses joueurs [source : documentation
  Agones, via recherche]. C'est le **modèle de cycle de vie** à reprendre dans l'idée, pas dans les
  noms.
- **Open Match 2** (Google, état « aperçu public » en 2026, un seul binaire `om-core`, gRPC ; la
  règle d'appariement est une fonction que l'on écrit) [source : dépôt, via recherche ; article
  tiers d'octobre 2026].
- **Nakama** : sept fonctions de rappel par match (init, essai d'entrée, entrée, sortie, boucle, fin,
  signal), appelées par le serveur seul [source : documentation Heroic Labs, via l'étude du
  2026-11-18].
- **netcode.io** (jeton de connexion émis hors bande par un serveur web, vérifié par le serveur de
  jeu ; partie publique avec expiration, 1 à 32 adresses de serveur, partie privée chiffrée) : les
  copies de la norme se contredisent sur la mise en page des champs (1.0 contre 1.02 ; un nonce de
  24 octets contre un numéro de séquence) ; le crate Rust fixe le jeton à 2 048 octets [source :
  docs.rs et dépôt, via recherche]. **Il faut figer la révision avant de reprendre quoi que ce
  soit.**
- **Steam Datagram Relay** : deux mécanismes, un « ticket » de relais délivré par le coordinateur du
  jeu, qui autorise un client précis à parler à un serveur précis pour un temps, et un certificat
  individuel de courte durée par joueur ; le trafic est validé, chiffré et limité en débit ; les
  adresses IP des serveurs ne sont pas révélées ; le code libre GameNetworkingSockets n'a pas accès
  au réseau de relais [source : documentation Steamworks et wiki Valve, via recherche].

**Format des messages en Rust** (benchmarks `rust_serialization_benchmark`, copie tierce d'un
passage avec un compilateur de développement, jeu de données non précisé, matériel non précisé) :
bitcode 0.6.6 : 139 µs d'écriture, 704 Ko ; postcard 1.1.1 : 429 µs, 725 Ko ; rkyv 0.8.10 : 247 µs,
1,01 Mo (lecture à copie nulle) ; prost 0.14.1 : 966 µs, 885 Ko [non vérifié : copie tierce ; à
refaire sur nos messages]. Une source dit que bitcode ne garantit pas la stabilité de son format
d'une version à l'autre, ce qui le disqualifie pour un contrat entre deux programmes déployés en
versions mêlées [non vérifié ; inférence : même si c'était faux, un contrat doit nommer ses champs].
gRPC en Rust : tonic (dernière série vue : 0.14.x, MIT d'après son README) [non vérifié : licence à
confirmer par `cargo deny`] ; prost est sous Apache-2.0 de mémoire [non vérifié].

**Ce que cela nous dit** [inférence] :
- Le plan de contrôle (enregistrement d'un serveur, état d'un canal, ordres, jetons, sauvegarde)
  gagne à parler **gRPC avec des champs numérotés** : c'est ce que parlent Agones et Open Match 2, donc
  ce que parlera tout « service du marché » que le projet voudra brancher à la place du nôtre
  (DEC-137). La compatibilité ascendante est celle de protobuf : on n'enlève ni ne renumérote un
  champ.
- Le paquet de jeu (entrées, état, poignée de main) reste dans **notre format**, décidé en P9,
  pour la vitesse et la taille ; il ne passe jamais par gRPC.
- Le crate `t3dd_wire` proposé (étude du 2026-11-18, §9.5) tient les deux : les types du plan de
  contrôle et le décodeur du jeton. **Rien ne s'écrit « en dur »** : version de protocole, plages
  acceptées, délais, quotas sont des réglages.

### 2.7 Sécurité : triche, usurpation, saturation

**Le client est un adversaire** (déjà posé en §7.8 de l'étude du 2026-11-18). Ce que les sources
récentes ajoutent :

1. **Ne pas envoyer ce qu'on ne doit pas voir.** Valorant : le serveur retient la position des
   ennemis tant que le client n'en a pas besoin ; à chaque pas il teste la visibilité entre chaque
   acteur et chaque joueur ; le premier prototype par lancers de rayons doublait le temps d'image
   (50 % de l'image), ce qui aurait ramené le jeu de 128 à 64 pas/s ; la version finale remplace
   les rayons par une **table de visibilité précalculée**, « optimiste » (si une partie d'une
   cellule voit une partie de l'autre, c'est visible), et envoie l'acteur un peu **avant** qu'il
   n'apparaisse, avec une avance (vitesse × durée) plus longue que le ping ; coût : moins de 2 %
   du pas ; limites : apparitions brusques si l'avance est trop courte, le son, et les événements
   envoyés pendant qu'un acteur est caché sont perdus, ce qui a obligé Riot à écrire des
   « conteneurs d'effets » qui rejouent l'effet à la réapparition [source : Riot, 2020-04-14].
   CS2 aurait un système équivalent ; **seules des sources secondaires** [non vérifié].
   - **Brevet** : une table de visibilité précalculée côté serveur est de la même famille d'idées
     que le brevet US 9,489,762 (Primal Space Systems), que nous avons décidé de ne pas
     concevoir (DEC-197, T-NON-27). La différence probable (le brevet décrit des **flux de
     différences de visibilité entre régions de vue**) est à faire confirmer par le conseil
     en brevets, **les revendications n'ayant pas été lues**. [inférence]
2. **Mesurer au lieu de supposer** : trois travaux récents sur la détection côté serveur :
   - une revue systématique de décembre 2025 range les défenses en quatre familles (détection côté
     serveur, anti-altération côté client, pilotes noyau, matériel de confiance) et conclut à une
     course sans fin, donc à des conceptions **qui résistent à l'adversaire** [source : arXiv
     2512.21377, 2025-12-24, résumé seul lu] ;
   - XGuardian (arXiv 2601.18068, 2026-01-26, accepté à USENIX Security 2026) détecte l'aide à la
     visée côté serveur à partir de deux seules entrées (tangage et lacet), évalué sur CS2 et deux
     autres jeux [source : résumé seul lu ; aucun chiffre dans le résumé] ;
   - une étude générale « SoK : vingt ans de triche » (USENIX) existe [non vérifié : fiche seule].
   [inférence] Le moteur n'a pas à écrire un anti-triche : il doit **fournir ce que ces détecteurs
   lisent** (entrées datées, rejeux, journaux) à un service, et refuser l'impossible lui-même.
3. **Les appels distants** : DEC-302 point 3 (compter et refuser). La spec lit une détection d'abus
   éteinte par défaut avec sept niveaux et des quotas par pas et par période (`reseau.md`, flux 8,
   point 9) [source : spec] ; nous la mettons **allumée par défaut** [inférence].
4. **Usurpation** : la poignée de main sans état de la spec (flux 7) est la base ; on y ajoute le
   jeton de connexion signé du service (§2.6), lié au joueur, au canal et à une expiration
   [inférence].
5. **Saturation** : Cloudflare, rapport du troisième trimestre 2026 : les inondations UDP générales
   ont augmenté de 122 % d'un trimestre à l'autre, l'amplification par DNS de 215 % ; les jeux
   figuraient parmi les industries les plus visées au quatrième trimestre 2025 (rang 4 d'après le
   résumé) [source : blog Cloudflare, résumés de recherche]. Les serveurs de jeu sont donc une
   cible permanente. Valve cache l'adresse du serveur derrière ses relais [source : documentation
   Steamworks]. [inférence] Le moteur doit : ne jamais répondre plus gros que la question,
   refuser les paquets initiaux de mauvaise taille (déjà dans la spec), et laisser un relais ou un
   filtre (Quilkin, Apache-2.0, bêta, d'après l'étude du 2026-11-18) se mettre devant le serveur
   sans changer le jeu.

### 2.8 Spectateurs, rejeux et diffusion

**Ce que c'est.** Des milliers de spectateurs ne doivent pas coûter au serveur qui fait jouer.

- **SourceTV** (Valve) : un serveur principal à côté du jeu, des **relais** en chaîne qui servent
  les spectateurs ; la diffusion est **retardée** (90 secondes en compétition) pour empêcher qu'un
  spectateur informe un joueur ; un relais tient jusqu'à 255 spectateurs d'après une page du wiki,
  alors que la valeur par défaut est 128 sur d'autres [source : wiki Valve et documentation de
  ligues, via recherche ; **les deux valeurs se contredisent**, à rouvrir].
- [inférence] Notre version : un spectateur est un client sans autorité qui lit un **flux d'état**
  déjà produit pour le rejeu (même format), servi par un relais ; le retard est un réglage.
  L'enregistrement et le rejeu d'une partie (brief P9b) sont le même flux écrit sur disque.

### 2.9 Reprise sur panne

**Ce que fait le marché** : trois façons.

1. **Photo périodique vers un stockage durable** ; un serveur de remplacement la reprend.
2. **Copie asynchrone continue** de l'état des joueurs dans un cache ou une base très disponible
   (le guide AWS prévient que le retard de réplication d'un cache en mémoire peut fausser la
   reprise) [source : guide AWS « Games Industry Lens », via recherche].
3. **Serveur de secours qui réplique en direct** et reprend sans coupure : demande une cohérence
   stricte [non vérifié : résumé d'un fournisseur].
- Aucun banc comparatif n'a été trouvé [source : recherche].

**Pour nous** [inférence] : la **photo** du monde (déjà dans P1 pour la prédiction et la sauvegarde,
`T-JEU-17`) fait la méthode 1 **sans mécanisme neuf** : une tâche de fond écrit le format commun du
moteur à un intervalle réglable ; la reprise recharge la photo, les joueurs se reconnectent avec leur
place réservée (§2.4). La méthode 3 est un pari de plus tard.

### 2.10 Ce qui est mesuré en public, et ce qui ne l'est pas

| Mesure | Publiée ? | Où |
|---|---|---|
| Millisecondes par pas, par partie, sous charge | **Oui, pour un jeu** | Riot (§2.1) |
| Contention : 1 instance contre 168 | **Oui, un cas** | Riot (§2.1) |
| Parties par cœur | **But publié (3), valeur obtenue non publiée** | Riot |
| Joueurs par cœur, tous jeux | **Non** | aucun vendeur ne le donne (§2.5) |
| Bande passante par joueur | **Non fiable** : un hébergeur donne 40 à 150 Ko/s par joueur pour des jeux de 100 joueurs « d'après ses essais », sans méthode ; un guide en donne 1 à 2 Mo/s « sans optimisation », sans source ; je n'en retiens aucun | recherche [non vérifié] |
| Débit d'allocation d'un orchestrateur | **Non** (un banc de charge existe, pas de résultat) | Agones |
| Millions de joueurs sur un plan de contrôle | **Oui, par des vendeurs**, détails minces | Nakama, Pragma |
| Coût d'un retour en arrière (côté client) | **Un seul ordre : 6,25 fois** | Roblox, 2026-05-08 |
| Coût d'une table de visibilité | **Oui : moins de 2 % d'un pas** | Riot, 2020 |
| Joueurs dans un monde sans découpage | **Aucun cas mesuré à un million** ; l'extrapolation d'Hyperion (100 000) n'est pas un essai | §2.1 |

---

### 2.11 Brevets rencontrés

Aucun des brevets ci-dessous n'a eu ses **revendications** lues (les pages sont trop longues pour
l'outil de lecture) ; les dates et statuts viennent de Google Patents, qui précise lui-même que le
statut est une hypothèse et non une conclusion juridique.

| Brevet | Titulaire | Sujet | Priorité, octroi, échéance estimée | Statut (hypothèse) | Effet |
|---|---|---|---|---|---|
| US 10,878,146 B2 | Improbable Worlds | passage d'autorité sur des composants de simulation d'un worker à un autre, avec notification des deux après un délai de transition | priorité 2016-08-24 ; octroi 2020-12-29 ; échéance 2037-07-15 | actif | à faire lire avant tout passage d'autorité en cours de jeu entre serveurs |
| US 10,303,821 B2 | Improbable Worlds | équilibrage de charge : choisir le module receveur par un score de « densité de charge » | priorité 2016-08-24 ; octroi 2019-05-28 ; échéance 2037-10-09 | actif | à faire lire avant tout équilibreur dynamique de zones |
| US 2010/0113159 A1 (demande 12/265,931) | IBM | découper la carte en partitions, choisir un serveur par partition selon l'équilibrage | dépôt 2008-11-06 ; publication 2010-05-06 | **abandonné** d'après Google Patents | lève la réserve de T-MON-17 si l'abandon est confirmé |
| US 10,960,304 B1 | Amazon Technologies | migration à chaud de sessions hébergées | priorité 2018-05-21 ; octroi 2021-03-30 ; échéance 2038-05-21 | actif | à faire lire avant d'écrire une migration d'un canal en cours |
| US 10,015,238 B2 | IBM | traitement de commandes dans des systèmes répartis | priorité 2015-03-31 ; octroi 2018-07-03 | **expiré, frais non payés** | aucun effet |
| US 9,318,003 B2 | Playtech Software (cédé en 2023) | bascule d'un système de jeu sur un autre | priorité 2006-05-12 ; octroi 2016-04-19 ; échéance 2029-01-03 | actif | à lire si on écrit un serveur de secours à bascule (§2.9, méthode 3) |
| US 9,489,762 B2 | Primal Space Systems | flux de visibilité par région de vue | déjà dans `etude-monde-ouvert.md` §3 | **non tranché** | voir §2.7 point 1 |

[inférence] La **photo périodique** et le **passage en deux temps par extraction** reposent sur des
idées plus anciennes que ces brevets (transactions, points de reprise), mais **seul un conseil
en brevets peut le dire**. La recommandation : faire lire d'un bloc les cinq brevets actifs ou
incertains avant le design de `serveurs.md`.

---

## 3. Ce qui fera de nous les meilleurs

**La combinaison recommandée.**

1. **Un canal est une piste, bon marché à créer, déplacer et fermer** (`frame.md` §3.4 ;
   `core.md` rôle `server`). Ce qui bat l'existant : la capacité est un **réglage** ; la valeur
   se **mesure avec N canaux à la fois sur la machine** (la contention de Riot montre que c'est
   obligatoire) ; chaque version du moteur passe un test de charge de canaux pleins (la régression
   de Riot de 2022 montre pourquoi).
2. **Des zones fixes, des ensembles de cellules**, un seul découpage du monde (DEC-302 point 2),
   avec un **passage en deux temps** qui s'appuie sur l'extraction de P1 (T-ECS-8) et sur un
   **jeton de transfert signé** du service. Pas d'autorité mouvante au départ (question 1).
3. **Un protocole à deux étages** : paquets de jeu à nous (P9) ; plan de contrôle gRPC à champs
   numérotés, avec un cycle de vie qui reprend l'idée d'Agones (`prêt`, `réservé`, `occupé`,
   `arrêt`) et un mode « en mémoire » pour le test local (DEC-137). Ce qui bat l'existant : un
   service du marché se branche **sans toucher au jeu**, et un jeu solo n'embarque rien.
4. **La pertinence est aussi un rempart** : le filtre de pertinence par cellule du design de P9
   sert à ne pas envoyer ce qu'un client ne doit pas voir (§2.7 point 1), avec une **avance
   supérieure au ping** et des **conteneurs d'effets** qui rejouent un effet à la réapparition.
   Ce qui bat l'existant : le filtre d'Unreal est un filtre de **distance** ; la visibilité y
   est déclarée par le client et crue par le serveur (spec, flux 9) ; DEC-302 corrige le second
   point, et ce filtre le premier. Version 1 **vivante, par cellule**, sans table précalculée
   avant l'avis sur le brevet.
5. **Reprise par photo périodique** réglable, et **reprise d'un joueur par place réservée** qui
   expire (DEC-302 point 4).
6. **Dégradation écrite, jamais silencieuse** : un canal qui sature **refuse les arrivées** avant de
   ralentir, et le ralentissement (dilatation du temps, à la manière d'EVE) est un **réglage
   éteint par défaut**, visible au joueur (question 2).
7. **Mesure par canal** (durée du pas, octets par seconde et par joueur, entités répliquées,
   retard) publiée avec le profilage, pour que le coût par joueur soit mesuré, pas supposé.

**Ce qui reste un pari, à mesurer** :
- que le rejeu de la prédiction côté serveur reste bon marché avec la physique de DEC-296 (Roblox
  l'annonce comme son principal coût, 6,25 fois à 100 ms) ;
- que N canaux par machine tiennent avec une contention faible (le facteur 3,8 de Riot est l'ordre à
  battre) ;
- que le passage en deux temps ne coûte aucun joueur ni doublon sous coupure ;
- que le filtre de visibilité par cellule coûte moins de 2 % d'un pas (le chiffre de Riot est avec
  une table précalculée).

---

## 4. Ce que les designs déjà écrits doivent prévoir dès maintenant

Lecture des designs par recherche de mots-clés seulement : à confirmer à la lecture complète.

- **`core.md`, rôles de programme (§3.12)** : la ligne `server` dit « une piste `authority` par
  canal ». Prévoir : un état « prêt » et un signal d'arrêt avec délai de grâce (déjà évoqué dans
  l'étude du 2026-11-18, §8.4) ; ils entrent dans le plan de P9b, pas dans P1.
- **`ecs.md` §3.19 (`World::extract`)** : le passage d'une cellule est aujourd'hui « extraire puis
  insérer ». Le passage en **deux temps** demande de pouvoir **annuler** : la source garde l'entité
  tant que la cible n'a pas confirmé. À écrire au design de P9b ; à signaler à `ecs.md` comme
  usage, pas comme changement (extraction en lecture + destruction différée).
- **`scene.md` et `frame.md`** : la photo doit porter l'identité des entités et le format d'état
  d'un joueur, versionné et migrable ; le serveur écrit **le même format** (DEC-137, `T-JEU-17`).
- **`commandes.md` et `reglages.md`** : les commandes `server.*`, `session.*` et les réglages
  `server.channel.*` sont un contrat à droits ; **quotas par commande** (DEC-302 point 3) et
  **durée de reprise** (point 4) sont des réglages.
- **`reseau.md` (P9, à écrire)** : le jeton de connexion et la table des versions sont partagés
  avec P9b ; la pertinence par cellule doit prévoir une **avance** et un **rappel d'effet** (§2.7).

---

## 5. Où le reste se range dans le plan

| Chantier | Ce qui revient |
|---|---|
| **P9** (`reseau.md`) | format des paquets ; vérification du jeton ; pertinence par cellule avec avance ; compteur d'appels refusés ; **allumage par défaut** de la détection d'abus ; test de charge d'une partie pleine à chaque version |
| **P9b** (`serveurs.md`) | programme serveur, canal, passage en deux temps, reprise, spectateurs et rejeu, plan de contrôle gRPC, cycle de vie à la manière d'Agones, photos périodiques, banc de contention |
| **Trillion3D Server** | annuaire, appariement, jetons signés, journal de transfert, relais, orchestrateur (au moins un mode sans Kubernetes) ; il importe `t3dd_wire` |
| **P5** | coût du rejeu physique côté serveur, mesuré (DEC-296) |
| **P6** | zones = ensembles de cellules (`monde.md`) |
| **P7** | l'interface de jeu ne demande jamais « en réseau ou non » (`interface-de-jeu.md`) ; un événement d'effet doit pouvoir être rejoué à la réapparition |
| **Conseil en brevets** | lire les cinq brevets du §2.11 avant `serveurs.md` |

---

## 6. Bancs de préparation à écrire avant de choisir

À lancer **un à la fois** sur la machine de mesure ; la machine du mainteneur n'est pas une référence
(DEC-148), donc le nombre de cœurs se **lit** au démarrage.

1. `prep-serveurs-contention` : N canaux de M joueurs factices sur toute la machine ; durée du pas
   par canal en fonction de N, de 1 jusqu'à saturation ; comparer à l'ordre de Riot (1,5 contre
   5,7 ms).
2. `prep-serveurs-transfert` : transfert en deux temps d'un lot d'entités entre deux mondes, d'abord
   dans le processus, puis entre deux processus ; durée, entités perdues ou doublées (attendu : 0),
   avec une coupure injectée au milieu.
3. `prep-serveurs-visibilite` : filtre de visibilité par cellule, avec avance ; coût en part du pas à
   100 joueurs ; nombre d'apparitions brusques.
4. `prep-serveurs-photo` : écriture périodique de la photo en tâche de fond ; effet sur le pas le pire
   (p99) ; temps de reprise.
5. `prep-serveurs-octets` : octets par joueur et par seconde, par cadence et par taille de canal, avec
   et sans écart contre l'état acquitté (dépend de P9).
6. `prep-serveurs-ruee` : arrivée de 10 000 joueurs factices en 10 secondes sur la version « en
   mémoire » du service de canaux ; débit d'admissions, file bornée, refus propres.
7. `prep-wire-formats` : jeton, état de canal et message de contrôle en gRPC contre notre format, en
   taille et en temps ; vérifier les licences avec `cargo deny` avant de choisir.
8. `prep-serveurs-ecs-simple` : le cas simple d'Hyperion (beaucoup de joueurs, validation de
   mouvement, collisions de blocs) dans notre ECS, pour savoir où est l'ordre de grandeur ; **ce
   n'est pas une promesse de 100 000 joueurs**.

---

## 7. Ce qui n'est pas vérifié

- **Pages non ouvertes** : le blog technique d'Epic (403) pour Fortnite et son filtre de pertinence ;
  le billet d'architecture de New World sur AWS (tronqué) ; la page de la norme netcode.io (deux
  copies contradictoires) ; le texte des brevets (revendications) ; le billet d'AWS sur Pragma.
- **Chiffres de presse ou de résumé** : joueurs par canal de Dune, New World, Star Citizen, EVE ;
  démo de Hadean ; Overwatch à 21 puis 60 pas/s ; SourceTV (255 contre 128 spectateurs).
- **Valorant** : les deux billets de Riot ont été ouverts ; la valeur obtenue de parties par cœur n'y
  est pas ; le détail des 168 instances (matériel, nombre de cœurs) n'y est pas non plus.
- **Licences et versions** : tonic, prost, Agones (versions 1.55 à 1.60), Quilkin, Open Match 2,
  GameNetworkingSockets, quinn et la chaîne du transport : **à passer par `cargo deny`** (aucune
  commande lancée ici). SpacetimeDB reste sous BSL 1.1 (date de bascule 2031-04-29 vers AGPLv3 avec
  exception de liaison d'après un fichier de licence ; un fragment de page de paquet parle de GPL,
  non résolu) : **hors liste blanche** [source : dépôt, via recherche].
- **Hathora et Multiplay** : dates issues d'un blog concurrent aux dates incohérentes.
- **Mesures de notre moteur** : aucune ; tout chiffre de ce fichier est un fait d'un tiers ou une
  hypothèse. En particulier les 33 000 cœurs du §2.5 sont un calcul, pas un résultat.
- **Aucune étude universitaire récente** (2023 à 2026) sur les zones de serveurs n'a été trouvée ; un
  état de l'art académique manque.
- **Kits de console** : rien de nouveau trouvé ; reste « conçu sans être mesuré » (DEC-137).

---

## 8. Questions de fond pour le mainteneur

**Question 1. Comment découper un très grand monde en serveurs ?**
Une zone, c'est la part du monde qu'un serveur tient seul.
- **A (recommandé) : zones fixes, ensembles de cellules, passage en deux temps.** Le monde est
  coupé d'avance ; un joueur qui franchit la frontière est transféré avec jeton ; on peut changer
  le découpage entre deux sessions, pas en plein jeu. Évite deux brevets actifs jusqu'en 2037 et
  des années de mise au point.
- B : A, plus un rééquilibrage lent décidé par le service (déplacer une zone d'un serveur à un autre
  sans que les joueurs le voient). À étudier après le banc de transfert.
- C : autorité mouvante en pleine partie (comme SpatialOS, Star Citizen). Le plus puissant, le plus
  risqué, et il demande l'avis du conseil sur les brevets avant tout design.

Unreal n'a pas de découpage multi-serveurs livré : un serveur tient un monde, et le « multi-serveur
transactionnel » d'UE6 est annoncé, pas livré ; Albion, New World et Dune ont des zones fixes ;
Star Citizen vise le dynamique et n'a livré qu'un maillage « quasi dynamique » en 2026.

**Question 2. Que fait un canal qui sature ?**
- **A (recommandé) : refuser d'abord les nouvelles arrivées et le dire clairement, puis seulement si
  le projet l'a allumé, ralentir le temps du canal** (dilatation, éteinte par défaut, visible à
  l'écran).
- B : jamais de ralentissement ; limite dure de joueurs par canal, file d'attente.
- C : réduire la cadence d'envoi aux joueurs lointains avant de refuser (dégradation graduée).

Unreal laisse au jeu une limite de joueurs par partie ; EVE ralentit le temps jusqu'à dix fois et
l'éditeur lui-même l'appelle une rustine ; Valorant ne ralentit jamais et dimensionne ses serveurs.

**Question 3. Dans quel langage parlent le serveur et les services ?**
- **A (recommandé) : deux étages.** Les paquets de jeu restent à nous ; le plan de contrôle (état
  d'un canal, ordres, jetons) parle gRPC à champs numérotés, comme Agones et Open Match 2, avec une
  face « en mémoire » pour le test.
- B : tout dans notre format. Plus simple et plus rapide, mais un service du marché ne se branche
  plus sans traducteur.
- C : tout en gRPC, paquets de jeu compris. Refusé par les jeux d'action pour la latence.

Unreal n'a pas de protocole de contrôle dans le moteur [inférence] : l'hébergement passe par des modules des vendeurs
(GameLift, Agones, Edgegap) ou par les services propriétaires d'Epic ; Nakama a le sien ; Agones et
Open Match 2 parlent gRPC.

**Question 4. Le serveur retient-il ce que le joueur ne doit pas voir ?**
- **A (recommandé) : oui, option du projet, éteinte par défaut pour un jeu coopératif et allumée pour
  un jeu compétitif ; première version vivante par cellule, avec avance sur le ping ; la table
  précalculée attend l'avis du conseil sur le brevet US 9,489,762.**
- B : oui, toujours allumée. Plus sûr, mais ajoute un coût et des apparitions brusques à tous les
  jeux.
- C : non, seule la distance filtre. Comme Unreal par défaut ; la triche par la vue du jeu reste
  possible.

Unreal ne cache que par la distance et par la visibilité de niveau déclarée par le client [source : `docs/specs/reseau.md`, flux 9] ; Riot l'a ajouté lui-même, pour moins de 2 % d'un pas ; CS2
l'aurait fait aussi (sources secondaires).

**Question 5. Comment se remettre d'un serveur qui plante ?**
- **A (recommandé) : une photo du monde à intervalle réglable, écrite en fond, et reprise par un
  autre serveur ; les joueurs retrouvent leur place réservée.** Pas de serveur de secours.
- B : A, plus un serveur de secours qui répète en direct, pour les jeux qui ne peuvent rien perdre.
  Coûte un second serveur par partie ; à écrire plus tard.
- C : rien : la partie est perdue (comme la plupart des parties courtes).

Unreal ne fournit pas de reprise ; AWS conseille la photo périodique ou la copie continue ;
Valorant et la plupart des jeux d'action perdent la partie.

**Question 6. Qui orchestre les serveurs ?**
- **A (recommandé) : une interface de cycle de vie à la manière d'Agones (prêt, réservé, occupé,
  arrêt), avec une réalisation « un seul programme sur une machine » et une réalisation
  Kubernetes ; aucune dépendance obligatoire.**
- B : seulement Kubernetes et Agones. Plus simple à écrire, mais un petit studio sans Kubernetes
  est exclu.
- C : seulement notre orchestrateur. Du travail de plus, et on réécrit ce qui existe.

Unreal n'orchestre rien dans le moteur [inférence : la spec et l'étude de 2026-11-18 n'en lisent aucun] ; Unity et Hathora ont retiré
leur hébergement en 2026, ce qui plaide contre un service unique.

---

## Annexe : sources principales (dates)

| Source | Date | Ouverte ? |
|---|---|---|
| Riot, « VALORANT's 128-Tick Servers » (riotgames.com/en/news/valorants-128-tick-servers) | 2020-08-31 | oui |
| Riot, « Demolishing Wallhacks with VALORANT's Fog of War » (riotgames.com/en/news/demolishing-wallhacks-valorants-fog-war) | 2020-04-14 | oui |
| Riot, « How We Got to the Best-Performing VALORANT Servers Since Launch » (playvalorant.com) | 2023-03-09 | oui |
| Roblox, « The Infrastructure Supporting Record-Breaking Experiences » (about.roblox.com/newsroom/2025/06) | 2025-06-24 | oui |
| Roblox, annonce « server authority » (about.roblox.com/newsroom/2026/07) | 2026-07-09 | oui |
| Forum Roblox, « Server Authority – Tech Deep Dive » | 2026-05-08 | oui |
| Hyperion, « The Dawn of 100,000-Player Minecraft PvP » (andrewgazelka.github.io/hyperion) | 2024-07-11 | oui, promotionnel |
| AWS for Games, Nakama à 2 millions de joueurs | 2024-10-01 | oui |
| Agones (agones.dev) : blog, référence d'API | 2025-07 à 2026-01 | résumés de recherche |
| Open Match 2 (dépôt googleforgames) | 2026 | résumé de recherche |
| Gameye, « game server shake-up 2026 » | 2026 (dates incohérentes) | oui, concurrent |
| Google Patents : US 10,878,146 ; US 10,303,821 ; US 2010/0113159 ; US 10,960,304 ; US 10,015,238 ; US 9,318,003 | pages consultées 2026-12-05 | pages, revendications non lues |
| arXiv 2512.21377 (revue) ; arXiv 2601.18068 (XGuardian) | 2025-12-24 ; 2026-01-26 | résumés |
| Cloudflare, rapport DDoS du troisième trimestre 2026 | 2026 | résumé de recherche |
| Documentation Steamworks (Steam Datagram Relay) ; wiki Valve (SourceTV) | non datées | résumés |
| MassivelyOP, Star Citizen (CTO sur le maillage) | 2026-02-06 | résumé |
| `rust_serialization_benchmark` (copie tierce) | 2026 | résumé |
