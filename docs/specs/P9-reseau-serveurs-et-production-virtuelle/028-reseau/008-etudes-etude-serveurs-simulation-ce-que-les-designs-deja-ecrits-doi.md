# Étude : le serveur de simulation et le protocole des services en ligne (P9) — partie 2/2
Index : [etude-serveurs-simulation.md](006-etudes-etude-serveurs-simulation.md)

## 4. Ce que les designs déjà écrits doivent prévoir dès maintenant

Lecture des designs par recherche de mots-clés seulement : à confirmer à la lecture complète.

- **`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, rôles de programme (§3.12)** : la ligne `server` dit « une piste `authority` par
  canal ». Prévoir : un état « prêt » et un signal d'arrêt avec délai de grâce (déjà évoqué dans
  l'étude du 2026-11-18, §8.4) ; ils entrent dans le plan de P9, pas dans P1.
- **`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 (`World::extract`)** : le passage d'une cellule est aujourd'hui « extraire puis
  insérer ». Le passage en **deux temps** demande de pouvoir **annuler** : la source garde l'entité
  tant que la cible n'a pas confirmé. À écrire au design de P9 ; à signaler à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` comme
  usage, pas comme changement (extraction en lecture + destruction différée).
- **`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** : la photo doit porter l'identité des entités et le format d'état
  d'un joueur, versionné et migrable ; le serveur écrit **le même format** (DEC-137, `T-JEU-17`).
- **`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** : les commandes `server.*`, `session.*` et les réglages
  `server.channel.*` sont un contrat à droits ; **quotas par commande** (DEC-302 point 3) et
  **durée de reprise** (point 4) sont des réglages.
- **`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (P9, à écrire)** : le jeton de connexion et la table des versions sont partagés
  avec `serveurs.md` ; la pertinence par cellule doit prévoir une **avance** et un **rappel d'effet** (§2.7).

---

## 5. Où le reste se range dans le plan

| Chantier | Ce qui revient |
|---|---|
| **P9** (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`) | format des paquets ; vérification du jeton ; pertinence par cellule avec avance ; compteur d'appels refusés ; **allumage par défaut** de la détection d'abus ; test de charge d'une partie pleine à chaque version |
| **P9** (`serveurs.md`) | programme serveur, canal, passage en deux temps, reprise, spectateurs et rejeu, plan de contrôle gRPC, cycle de vie à la manière d'Agones, photos périodiques, banc de contention |
| **Trillion3D Server** | annuaire, appariement, jetons signés, journal de transfert, relais, orchestrateur (au moins un mode sans Kubernetes) ; il importe `t3dd_wire` |
| **P5** | coût du rejeu physique côté serveur, mesuré (DEC-296) |
| **P6** | zones = ensembles de cellules (`docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`) |
| **P7** | l'interface de jeu ne demande jamais « en réseau ou non » (`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`) ; un événement d'effet doit pouvoir être rejoué à la réapparition |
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

- **Pages non ouvertes** : le blog technique de l'app de référence (403) pour un jeu de l'éditeur de l'app de référence et son filtre de pertinence ;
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

L'app de référence n'a pas de découpage multi-serveurs livré : un serveur tient un monde, et le « multi-serveur
transactionnel » d'UE6 est annoncé, pas livré ; Albion, New World et Dune ont des zones fixes ;
Star Citizen vise le dynamique et n'a livré qu'un maillage « quasi dynamique » en 2026.

**Question 2. Que fait un canal qui sature ?**
- **A (recommandé) : refuser d'abord les nouvelles arrivées et le dire clairement, puis seulement si
  le projet l'a allumé, ralentir le temps du canal** (dilatation, éteinte par défaut, visible à
  l'écran).
- B : jamais de ralentissement ; limite dure de joueurs par canal, file d'attente.
- C : réduire la cadence d'envoi aux joueurs lointains avant de refuser (dégradation graduée).

L'app de référence laisse au jeu une limite de joueurs par partie ; EVE ralentit le temps jusqu'à dix fois et
l'éditeur lui-même l'appelle une rustine ; Valorant ne ralentit jamais et dimensionne ses serveurs.

**Question 3. Dans quel langage parlent le serveur et les services ?**
- **A (recommandé) : deux étages.** Les paquets de jeu restent à nous ; le plan de contrôle (état
  d'un canal, ordres, jetons) parle gRPC à champs numérotés, comme Agones et Open Match 2, avec une
  face « en mémoire » pour le test.
- B : tout dans notre format. Plus simple et plus rapide, mais un service du marché ne se branche
  plus sans traducteur.
- C : tout en gRPC, paquets de jeu compris. Refusé par les jeux d'action pour la latence.

L'app de référence n'a pas de protocole de contrôle dans le moteur [inférence] : l'hébergement passe par des modules des vendeurs
(GameLift, Agones, Edgegap) ou par les services propriétaires de l'app de référence ; Nakama a le sien ; Agones et
Open Match 2 parlent gRPC.

**Question 4. Le serveur retient-il ce que le joueur ne doit pas voir ?**
- **A (recommandé) : oui, option du projet, éteinte par défaut pour un jeu coopératif et allumée pour
  un jeu compétitif ; première version vivante par cellule, avec avance sur le ping ; la table
  précalculée attend l'avis du conseil sur le brevet US 9,489,762.**
- B : oui, toujours allumée. Plus sûr, mais ajoute un coût et des apparitions brusques à tous les
  jeux.
- C : non, seule la distance filtre. Comme l'app de référence par défaut ; la triche par la vue du jeu reste
  possible.

L'app de référence ne cache que par la distance et par la visibilité de niveau déclarée par le client [source : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/001-etude-reference.md`, flux 9] ; Riot l'a ajouté lui-même, pour moins de 2 % d'un pas ; CS2
l'aurait fait aussi (sources secondaires).

**Question 5. Comment se remettre d'un serveur qui plante ?**
- **A (recommandé) : une photo du monde à intervalle réglable, écrite en fond, et reprise par un
  autre serveur ; les joueurs retrouvent leur place réservée.** Pas de serveur de secours.
- B : A, plus un serveur de secours qui répète en direct, pour les jeux qui ne peuvent rien perdre.
  Coûte un second serveur par partie ; à écrire plus tard.
- C : rien : la partie est perdue (comme la plupart des parties courtes).

L'app de référence ne fournit pas de reprise ; AWS conseille la photo périodique ou la copie continue ;
Valorant et la plupart des jeux d'action perdent la partie.

**Question 6. Qui orchestre les serveurs ?**
- **A (recommandé) : une interface de cycle de vie à la manière d'Agones (prêt, réservé, occupé,
  arrêt), avec une réalisation « un seul programme sur une machine » et une réalisation
  Kubernetes ; aucune dépendance obligatoire.**
- B : seulement Kubernetes et Agones. Plus simple à écrire, mais un petit studio sans Kubernetes
  est exclu.
- C : seulement notre orchestrateur. Du travail de plus, et on réécrit ce qui existe.

L'app de référence n'orchestre rien dans le moteur [inférence : la spec et l'étude de 2026-11-18 n'en lisent aucun] ; Unity et Hathora ont retiré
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
