# Étude : le multijoueur par défaut, du réseau de jeu aux serveurs à grande échelle — partie 4/4
Index : [etude-multijoueur.md](002-etudes-etude-multijoueur.md)

## 16. Mise à jour du 2026-12-18 : ce qui a changé, ce qui bat l'app de référence

### 16.1 Ce que cette partie ajoute, et ce qu'elle ne refait pas

Cette partie complète les parties 1 à 3 (2026-11-18) et l'étude des serveurs (006 à 008, 2026-12-05). Elle ne refait rien. Elle rouvre les sources, ajoute ce qui est paru en 2025 et 2026, et lit des brevets.

**Décisions qui bornent le sujet** (lues le 2026-12-18 dans « Choix du mainteneur » des specs) [source] :

| Décision | Ce qu'elle fixe pour le réseau |
|---|---|
| DEC-136, DEC-137 | tout est multijoueur ; client qui prédit et rejoue ; serveur de simulation dans Desktop, services dans Trillion3D Server |
| DEC-298, DEC-330 | déterminisme de la physique là où l'on prédit ; rejeu par groupe d'objets (voir 027, `015`) |
| DEC-302, DEC-304 | le serveur confirme chaque zone ; un seul découpage du monde ; appel refusé compté ; zones fixes et jeton de transfert signé |
| DEC-313 | chercher la meilleure technique connue, citer les sources |
| DEC-323 | l'app de référence est un concurrent à battre, jamais un modèle |
| DEC-332 | aucune technique brevetée ; s'en inspirer pour faire mieux par une autre voie |
| DEC-355 | filtres composables ; compression contre un état acquitté (2 références au plus) ; file d'entrées cible 2 ; QUIC, WebTransport, WebSocket ; appels avec l'état ; quatre modes de corps ; reprise 300 s |

**Question que la partie tranche.** Où le réseau de Trillion3D Desktop peut-il battre celui de l'app de référence, et par quelle mesure ? Elle donne cinq techniques, des brevets à éviter, et cinq questions neuves (16.17).

**Ce qui n'est pas refait.** La physique et le rejeu par îlot sont dans 027 (`docs/specs/P5-physique/027-physique/015-physique-determinisme-photo-et-rejeu-par-ilot.md`, partie 6 de l'étude de physique). Le code de jeu et les mods sont dans 029 (`docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/005-etudes-etude-code-de-jeu-mise-a-jour-du-2026-12-18.md`). Le monde et la boucle d'image sont dans P1 (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). La visibilité, le coût d'un pas, les brevets de zones et la reprise sur panne restent dans 007 et 008. Cette partie ne les répète pas.

**Marques.** Chaque fait porte une marque. **[source]** : lu dans une page ouverte pendant cette recherche, avec sa date. **[inférence]** : calcul ou raisonnement de l'auteur ; ce n'est pas un fait. **[non vérifié]** : résumé de moteur de recherche, page tierce ou page non ouverte. Aucun chiffre ci-dessous n'est une mesure de notre moteur.

**Budget de la recherche.** Environ 35 recherches web, 20 pages lues en entier ou en partie, 25 requêtes à des API publiques (crates.io, pages de brevets). Quelques recherches ont échoué : elles sont dites en 16.16. Aucune requête ne contient le nom du projet ni un détail du dépôt.

**Nom de l'app de référence.** Ce texte la nomme « l'app de référence » et nomme Iris, son système de réplication, comme les parties précédentes. Un jeu de son éditeur y est dit « le jeu de l'éditeur ».

### 16.2 Faits nouveaux depuis le 2026-11-18

| Fait | Source et date | Effet sur nos choix |
|---|---|---|
| Iris est déclaré « prêt pour la production, pour les titulaires de licence » en 5.8. Les pages d'Iris portent encore l'étiquette « expérimental ». | notes de version 5.8, 2026-06-17 ; page « Introduction to Iris », lue le 2026-12-18 [source] | Le meilleur système de l'app de référence sort de la bêta. Il reste en option. Notre barre n'est plus « Iris bêta » mais « Iris en production ». |
| Le greffon de prédiction gagne une dilatation de temps qui **réduit** la file d'entrées quand le réseau s'améliore, et le support d'Iris. | notes de version 5.8, 2026-06-17 [source] | Le défaut CL-27 de 001 (le seuil de famine ne redescend jamais) est corrigé dans les notes de 5.8. Notre « seuil qui redescend » (DEC-355) est donc une **parité**, pas un avantage. 001 est peut-être lue sur une révision plus ancienne : à rouvrir [non vérifié]. |
| La détection d'abus d'appels distants est « réactivée » pour Iris. | notes de version 5.8, 2026-06-17 [source] | 001 (flux 8, point 9) la lit éteinte par défaut. Les deux textes se contredisent. À rouvrir. Notre défaut « allumé » (007, §2.7) reste juste. |
| Le tick des connexions peut tourner en parallèle (un réglage de compilation retire les verrous si le jeu n'en a pas besoin). | notes de version 5.8 [source] | Réduit NET-F4 (001). Le filtrage, la quantification et la priorisation restent séquentiels selon 001 (flux 3). |
| La physique réseau gagne des bits : 24+8 bits ramenés à 0, 16 ou 24 ramenés à 2, 8 ramenés à 4. | notes de version 5.8 [source] | Preuve que l'app de référence paie encore des bits d'en-tête sur chaque état physique. |
| quinn : trois avis de sécurité en 2026 sur les datagrammes et l'ACK (RUSTSEC-2026-0340, -0342, -0343). Correctif complet à partir de `quinn-proto` 0.11.18 ; 0.11.19 publié le 2026-09-30. | RustSec ; crates.io, lus le 2026-12-18 [source] | Voir 16.9. Le transport par datagrammes est le chemin touché. |
| La dépendance sous licence refusée (CDLA) de quinn est trouvée : `rustls-platform-verifier` 0.7.1 dépend de `webpki-root-certs` 1.0.12, sous CDLA-Permissive-2.0. | crates.io (API), lue le 2026-12-18 [source] | Lève le « non identifié » de 004 §7.2. Voir 16.10. |
| `noq` (n0) : fork de quinn devenu projet à part, avec multipath ; 1.7.0 le 2026-12-09 ; iroh 1.7.0 dépend de `noq`, plus de quinn. | blog iroh, 2026-03-16 et 2026-03-19 ; crates.io [source] | La ligne iroh de 004 §7.1 est à relire. Le multipath n'arrivera pas dans quinn à court terme (message d'un mainteneur d'iroh, 2026-02-03 [source]). |
| RFC 10069, multipath pour QUIC : publié le 2026-11-07 (norme proposée). Il ne dit ni comment trouver les adresses ni comment répartir le trafic. | RFC Editor, 2026-11-07 [source] | Wi-Fi et réseau mobile en même temps sur une connexion. Option à mesurer, pas un défaut. |
| WebTransport est « Baseline 2026 » depuis la sortie de Safari 26.4, le 2026-03-24. La norme W3C est en phase « candidate » (2026-07-30). Le texte IETF est le brouillon 17 (2026-11-02), pas encore une RFC ; une RFC « fin 2027 au plus tard, sans garantie ». | notes de Safari 26.4 ; MDN ; procès-verbal IETF 127, 2026-11-19 [source] | Lève « à vérifier » de 004 §7.7. Un export web peut compter sur WebTransport dans les trois moteurs de navigateur. La norme n'est pas figée : le transport reste une interface. |
| Certificat épinglé dans le navigateur : ECDSA P-256, durée de vie de 14 jours au plus. | MDN et norme W3C ; essai d'un tiers sur Chrome 158 : 14 jours passent, 15 échouent [source, essai tiers non reproduit] | Les serveurs de salle émettent un certificat court avec le jeton de connexion. C'est un travail de Trillion3D Server. |
| Dans un essai de laboratoire (120 pas par seconde, 0,1 % de perte, deux serveurs à New York), WebTransport a une latence plus basse que UDP+DTLS, que WebRTC et que WebSocket. | affiche NSDI 2025, Colgate, 2025-03 [source ; affiche d'étudiant, pas un article complet] | Aucun surcoût visible de QUIC pour un jeu. À refaire sur nos messages. |
| Étude formelle des réseaux à retour en arrière : un joueur peut tricher avec une coupure volontaire (« lag switch ») ou une attaque par saturation. | OPODIS 2025, 2025-12-03 à 05, publié le 2026-01-07 [source] | Voir 16.9 : fenêtre de retour bornée et comptée. |
| Iris, essai à 100 joueurs d'un tiers : temps d'image −24 %, images par seconde +31 %. | blog BorMor, 2025-10-25 [non vérifié : page non ouverte, matériel inconnu] | Ordre de grandeur de ce qu'Iris gagne sur le système classique. |

### 16.3 Les jeux récents : ce qu'ils font bien

| Jeu ou système | Ce qu'il fait bien (chiffres) | Source et date | Ce qui ne convient pas à nous |
|---|---|---|---|
| Valorant | Pas fixe de 128 par seconde chez le client et chez le serveur. Tampon d'entrées : une demi-image côté serveur, une image côté client. Retour de 141 ms d'avantage au joueur qui sort d'un angle, ramené à environ 101 ms (−40 ms, 28 %) avec 35 ms de ping et 60 images par seconde ; environ 71 ms à 144 images par seconde. Limite écrite du retour en arrière du serveur. Le joueur règle son tampon réseau. | Riot, 2020-07-28 [source] | Le chiffre de 141 ms est celui d'un modèle simplifié, dit tel par Riot. Aucune mesure sur le terrain. |
| Overwatch | Pas de commande de 16 ms (7 ms en tournoi). Le client avance de la moitié du temps d'aller-retour plus un pas : 96 ms pour 160 ms d'aller-retour. Dilatation du temps contre la famine d'entrées. Tout est prédit par défaut. Trois systèmes de réseau dans un ECS. | résumé Edgegap de la présentation GDC 2017, date du résumé non lue [source secondaire] | La présentation n'a pas été relue ; le résumé est un tiers. |
| Rocket League | Pas fixe de 120 Hz, moteur physique Bullet. Entrée envoyée à chaque pas. Le serveur garde les entrées dans une file. « Régulation montante » : le serveur dit au client d'aller plus vite ou plus lentement. « Régulation descendante » : le serveur consomme 0, 1 ou 2 entrées par pas, avec de petites désynchronisations. Retour en arrière de **tous** les acteurs physiques : 200 ms de ping à 120 Hz font 24 pas de rattrapage. | diapositives GDC 2018, Psyonix [source] | Le retour de tous les acteurs convient à trois voitures et un ballon. Il ne passe pas à 100 joueurs (voir 16.7). |
| Halo Infinite | 60 Hz en 4 contre 4, 30 Hz en grande bataille. Le tir est favorisé : ce que le tireur voit, le serveur essaie de le valider. | The Loadout, d'après 343 Industries, date non lue [source secondaire] | Des articles tiers lient les désynchronisations de 2021 à ces cadences ; 343 ne le confirme pas [non vérifié]. 30 Hz est la valeur de la configuration livrée de l'app de référence (001, §15). |
| Counter-Strike 2 | Entrées datées « sous le pas » : le serveur sait l'instant exact d'un mouvement ou d'un tir. Valve ne publie pas l'algorithme. | page de Valve, 2023-03-22 [source] ; 64 pas par seconde : site tiers du 2026-12-06 qui cite l'assistance Steam [non vérifié] | Aucune mesure publique ; des plaintes de joueurs en 2023 (Dexerto, 2023-10-02, source secondaire). On prend l'idée (commande datée avec décalage sous-pas, 003 §3.4), pas l'effet d'annonce. |
| Call of Duty | Multijoueur à 60 Hz, grande bataille à 20 Hz, serveurs dédiés. | sites tiers de qualité moyenne, 2025 et 2026 [non vérifié] | Aucune source de l'éditeur. Ne pas s'en servir pour un chiffre. |
| Sky (thatgamecompany) | **10 061 joueurs sur un seul serveur** (record homologué). Une représentation simplifiée des autres joueurs (position, orientation, expression). Les proches sont codés avec plus de précision, les lointains avec moins, « comme un JPEG ». Des milliers de mises à jour « dans la bande d'une vidéo en 144p ». Version à 4 000 joueurs : huit ingénieurs, moins d'un an. | blog AWS, 2023-12-05 ; GamesBeat, 2022-12-27 et 2023-09-09 ; GDC 2024 (fiche) [source] | Le jeu est un cas social : pas de tir, pas de prédiction serrée. Le principe de précision par distance s'applique à tout le monde. |
| Netcode for Entities (Unity) | Écart prédit à partir des **3 derniers états acquittés** (extrapolation linéaire) ; codage de Huffman et de Golomb ; 32 états gardés par connexion et par groupe (environ 500 ms à 60 Hz) ; importance par groupe multipliée par le nombre de pas depuis le dernier envoi. Exemple GDC 2024 : 128 joueurs ou plus. | documentation 1.9 ; fiche GDC Vault 2024 [source] | Un seul état de base est moins cher en CPU : la doc de Unity l'admet (décodage client souvent réduit d'environ 50 %). Notre choix de 2 références (DEC-355) est entre les deux. |
| bevy_replicon 0.45.11 | Deux voies : changements de structure en canal fiable et atomique ; mutations de valeurs en canal non fiable, avec le dernier état depuis le dernier acquittement. Priorité qui s'accumule jusqu'à l'acquittement. Les acquittements voyagent sur un canal fiable ordonné. | docs.rs, lu le 2026-12-18 [source] | Dépend de Bevy (004). Le canal fiable d'acquittement ajoute du blocage en tête de file : voir 16.8. |
| lightyear 0.31.0 | Entrées répétées dans chaque paquet ; limite de bande avec priorité accumulée ; WebTransport ; prédiction avec retour en arrière. | README, lu le 2026-12-18 [source] | Dépend de Bevy. |
| Photon Quantum 3 | Les clients échangent seulement les entrées ; tout l'état vit dans une structure copiable ; événements dédupliqués par une empreinte (type, pas, valeur) pour ne pas les rejouer. « Jusqu'à 128 joueurs » : chiffre d'un tiers. | documentation Photon, lue le 2026-12-18 [source] ; 128 joueurs [non vérifié] | Chaque machine tient tout l'état : une carte lisible, donc un « wall hack » facile. Voir 003 §2 et §6. |

**Débit de référence d'un joueur.** Les traces de douze jeux (2019) donnent 200 à 400 kbit/s par joueur en phase de jeu, avec 64 paquets par seconde pour CS:GO et 30 à 40 pour Apex [source : blog APNIC, université UNSW, 2019-11-18]. C'est la barre à battre pour les octets par joueur et par seconde. Elle ne dit pas le matériel ; elle date de 2019.

### 16.4 Technique 1 : une précision qui baisse avec la distance (plus de joueurs par serveur)

**Ce que c'est.** Le serveur code les objets proches avec plus de bits et plus souvent, les objets lointains avec moins de bits et moins souvent. Le nombre d'octets par observateur cesse de croître avec le nombre d'objets visibles.

**Qui le fait le mieux.** Sky : 10 061 joueurs dans un serveur, contre 100 joueurs par serveur pour le jeu de l'éditeur de l'app de référence (page « Introduction to Iris », version 5.8) [source]. Ce jeu réplique environ 50 000 acteurs pour 100 joueurs (page du Replication Graph, version 5.9) [source].

**Ce que fait l'app de référence.** Iris garde **un seul** état quantifié par objet et le partage entre toutes les connexions (page « Introduction to Iris »). Cela évite de répéter le travail. Cela interdit aussi une précision différente par observateur [inférence]. La priorité par distance existe ; la précision par distance, non : 001 (flux 6, point 9) lit une précision réglée **par acteur**.

**Comment la battre** [inférence] :
1. Quantifier chaque composant **une fois par palier**, avec trois paliers partagés (proche, moyen, lointain), pas une fois par observateur. Le coût reste proportionnel au nombre d'objets, pas au produit objets × observateurs.
2. Choisir le palier d'un objet pour un observateur par la clé de cellule (DEC-302, DEC-355) et la distance. Le point de vue est **posé par le serveur** : c'est la position autoritaire du joueur.
3. Baisser aussi la cadence par palier. Un objet lointain est envoyé 4 à 8 fois moins souvent.
4. Pour les foules, une représentation réduite (position, orientation, un état) comme dans Sky, en réglage du projet.

**Piège.** Une précision basse chez le client crée un saut quand l'objet change de palier. Le client lisse ce saut dans l'état affiché, jamais dans l'état simulé (DEC-136). Le palier d'un objet prédit ne change jamais : un objet prédit reste au palier proche.

**Brevet.** US 9,687,737 B2 (Sony) : revendication 1 lue. Elle exige un « point de mise à jour choisi par le client » et des profils de cadence **par rang dans une classe** d'objets. Voie évitée : point de vue posé par le serveur, priorité qui s'accumule, trois paliers par réglage de composant, aucun rang dans une classe (16.11).

**Mesure qui le montre.** Octets par observateur et par seconde, à 100, 1 000 et 10 000 objets visibles, avec et sans paliers ; coût CPU du serveur par observateur (banc `prep-reseau-fidelite-distance`, 16.15).

### 16.5 Technique 2 : écarts acquittés, résidu prédit, codeur à probabilités (moins de bande)

**Ce que c'est.** Trois couches empilées. (1) Écart contre un état de base que le client a acquitté. (2) Prédiction de la valeur à partir des bases : on code seulement le **résidu**. (3) Un codeur à intervalles (« range coder ») qui donne peu de bits aux valeurs probables, avec un modèle de probabilités par type de composant.

**Les chiffres publiés.**

| Fait | Valeur | Source et date |
|---|---|---|
| Départ de Gaffer : 901 cubes, 60 envois par seconde, 321 bits par cube | 17,38 Mbit/s | Gaffer on Games, 2015-01-04 [source] |
| Cible de Gaffer | 256 kbit/s, soit 1,5 % du départ [calcul] | même page [source] |
| Quaternion « trois plus petits » | 128 bits ramenés à 29 bits | même page [source] |
| Position bornée et quantifiée | 96 bits ramenés à 50 bits | même page [source] |
| Un codeur arithmétique de Fabian Giesen | 25 % de moins que le meilleur empaquetage en bits de Gaffer | même page [source] |
| Netcode for Entities | écart prédit sur les 3 derniers états acquittés : zéro ou presque pour un mouvement linéaire | documentation 1.9 [source] |
| Modèle fixe ou adaptatif (J. Blow, Game Developer) | 50,1 % de gain adaptatif à 0 % de perte ; 46,3 % à 10 % ; 37,4 % avec le seul modèle fixe | page number-none.com, date non lue [source] |
| Gzip sur un petit paquet déjà quantifié | 110 octets deviennent 133 octets | cstsolution, 2026-09-04 [source secondaire, simulation de 128 entités] |
| Écart contre un acquittement vieux de 100 ms (6 pas), 10 % des entités en mouvement | 367 octets contre 89 octets pour l'écart contre le pas précédent : **4,13 fois plus** | même page [source secondaire, simulation, matériel non donné] |

**Ce que fait l'app de référence.** Iris code les entiers et les flottants en écart par **classes de nombre de bits** (001, flux 3, point 6). Pas de codeur à probabilités. Une position part en pleine précision du type, avec un drapeau « nul » par composante. 001 lit aussi 28 octets de surcoût par paquet chiffré (flux 11, point 6). Les notes de 5.8 citent un composant d'analyse « Oodle » pour les paquets : c'est le nom d'un produit de compression de paquets sous licence fermée [source : notes de 5.8 pour le nom ; nature du produit : inférence]. Il est hors liste blanche (DEC-061).

**Comment la battre** [inférence] :
1. Garder DEC-355 : écart contre un état acquitté, 2 références au plus, par type de composant, positions comprises.
2. Ajouter le **résidu prédit** : la valeur attendue est l'extrapolation des deux références. Cela répond au chiffre « 4,13 fois » : plus l'acquittement est vieux, plus la prédiction sert.
3. Ajouter un **codeur à intervalles classique**, avec un modèle **fixe par type**, appris au banc et versionné avec le protocole. Un modèle adaptatif ne vaut que s'il se met à jour sur des paquets acquittés : le chiffre de Blow baisse de 50,1 % à 37,4 % quand tout se perd.
4. Pas de compression générale (gzip, brotli) sur de petits paquets : elle perd (133 octets pour 110). Pas de bibliothèque propriétaire de compression de paquets.
5. Le gain de bande finance la cadence d'envoi : voir 16.6.

**Brevets.** (a) rANS : US 11,234,023 B2 (Microsoft), accordé le 2022-01-25. Revendication 1 : décodeur rANS « en deux phases » (mise à jour d'état, puis fusion de données). Expiration estimée 2039-06-28. Voie évitée : codeur à intervalles classique (carry-less), pas de décodeur rANS en deux phases. (b) US 8,572,280 B2 (Valve) : voir 16.11.

**Mesure qui le montre.** Octets par joueur et par seconde et µs par entité, sur des traces d'un jeu d'essai, avec RTT de 0, 50, 100 et 200 ms et pertes de 0, 5 et 10 % : bits en paquets contre intervalles, avec et sans résidu, 1 et 2 références (banc `prep-reseau-codage`).

### 16.6 Technique 3 : cadence d'envoi, tampon d'entrées, entrées datées (latence plus basse)

**Ce que c'est.** Trois réglages qui font la latence. La cadence de simulation (120 Hz chez nous). La cadence d'**envoi** (réglage `net.send.rate_hz`, déjà prévu en 003 §13). Le tampon d'entrées du serveur, avec l'horloge du client qui s'ajuste.

**Le modèle de Riot** [source : Riot, 2020-07-28]. Le serveur compte deux pas de tampon : 0,5 pas d'attente avant d'entrer dans la file, 0,5 pas de file, 1 pas pour appliquer et diffuser. Le client en compte trois, dont un de tampon réseau.

**Calcul** [inférence à partir du modèle de Riot] :

| Cadence du serveur | Tampon serveur (2 pas) | Écart avec 30 Hz |
|---|---|---|
| 30 Hz (configuration livrée de l'app de référence, 001 §15) | 66,7 ms | — |
| 60 Hz | 33,3 ms | −33,3 ms |
| 120 Hz | 16,7 ms | **−50 ms** |

**Le retard d'interpolation dépend de la cadence d'envoi.** Gaffer : à 10 envois par seconde, le retard minimal est de 100 ms ; 150 ms en pratique ; 250 à 350 ms si l'on se protège de une ou deux pertes de suite [source : Gaffer, 2015-01-04]. Cela fait 1 intervalle sans marge, 1,5 intervalle en pratique, 2,5 à 3,5 intervalles avec protection contre les pertes [calcul sur ces trois valeurs]. Au cas pratique de 1,5 intervalle : 50 ms à 30 envois par seconde, 25 ms à 60, 12,5 ms à 120 [inférence]. Passer de 30 à 60 envois par seconde enlève donc environ 25 ms. Le prix : deux fois plus de paquets. La technique 2 paie ce prix.

**Entrées datées sous le pas.** CS2 date l'entrée à l'instant exact [source : Valve, 2023-03-22]. La commande de DEC-132 porte déjà le pas visé. Un champ de décalage fractionnaire, facultatif, suit 003 §3.4. Gain théorique : une demi-période de pas en moyenne, soit 4,2 ms à 120 Hz [calcul].

**Régulation de l'horloge.** Rocket League règle sa file des deux côtés : le client accélère ou ralentit (« montante »), le serveur consomme 0, 1 ou 2 entrées (« descendante », avec de petites désynchronisations) [source : diapositives GDC 2018]. L'app de référence ajoute en 5.8 une dilatation qui réduit la file (16.2). DEC-355 fixe déjà : cible 2, 6 commandes par envoi, seuil qui redescend, dilatation du client. **Rien à changer** ; c'est la parité. Le gain vient de la cadence (tableau ci-dessus), pas de la régulation.

**Pièges.**
- Un pas de 120 Hz coûte : le budget de Riot est de 2,34 ms par pas pour 10 joueurs (007, §2.1). La cadence de simulation et la cadence d'envoi sont deux réglages (003 §11).
- Plafonner la fenêtre de rembobinage du serveur. Sans limite, un joueur à 500 ms touche un adversaire déjà à couvert [source : Riot, 2020-07-28].

**Brevets.** (a) US 11,771,984 B2 : revendication 1 lue. Elle présente la position d'un personnage « selon l'écart entre la fréquence d'entrée reçue et la fréquence attendue ». Voie évitée : la gigue sert **seulement** à dimensionner le tampon et à dilater l'horloge du client ; elle ne change jamais une position ni un volume de touche. (b) US 10,773,168 B2 (Google) : revendication 1 lue. Le serveur simule une entrée pendant une coupure, puis **corrige** l'état avec les entrées retrouvées. Voie évitée : DEC-355 répète la dernière entrée ; une entrée en retard est **jetée et comptée**, jamais rejouée dans un pas passé. 003 §4 disait « corrige à l'arrivée » : cette phrase est à lire comme « sans réécrire le pas passé ».

**Mesure qui le montre.** Latence de bout en bout (entrée, état affiché chez l'autre joueur) à 30, 60 et 120 envois par seconde, avec réseau simulé à graine fixe ; octets par joueur et par seconde (banc `prep-reseau-cadence-envoi`).

### 16.7 Technique 4 : retour en arrière limité à l'îlot touché (CPU du serveur et du client)

**Ce que fait l'app de référence.** Un écart sur un seul objet restaure et rejoue **tous** les objets prédits (001, NET-F25 et EX-45). Rocket League fait de même, avec peu d'objets [source : diapositives GDC 2018].

**Ce qu'on sait du coût.** Roblox dit que rejouer 100 ms de latence coûte 6,25 fois la charge d'un jeu où le client fait foi (007, §2.1). Le nombre est 100 ms divisés par 16 ms [inférence] : c'est le nombre de pas rejoués à 60 Hz. À 120 Hz, 100 ms font 12 pas [calcul]. Le coût d'un rejeu est donc : objets rejoués × pas rejoués.

**Comment la battre.** C'est DEC-330 et 027 (`015`, §3.12) : rejouer l'îlot touché et lui seul. Si k îlots sur n sont touchés, le coût est de l'ordre de k/n du coût de l'app de référence [inférence]. Cette partie n'ajoute que deux points.
1. **Rendre le coût visible** : objets, pas et µs de chaque rejeu dans le panneau et par commande (DEC-355, Q-12 ; exigence EX-45 de 001).
2. **Dédupliquer les événements de présentation** par une clé (type, pas, empreinte), comme Quantum [source : documentation Photon]. 027 prévoit déjà ces clés (6.4, ligne P9).

**Brevets.** (a) US 2026/0108808 A1 (Roblox), **demande** publiée le 2026-04-23, priorité 2024-10-23 : revendication 1 lue. Elle décrit la prédiction avec comparaison, retour en arrière, rejeu et réconciliation de la position affichée. C'est le schéma d'Overwatch (2017) et de Rocket League (2018) : l'antériorité est publique et date de 7 ans. La demande n'est pas accordée. À suivre : si elle l'est avec des revendications plus étroites, les relire. (b) US 12,373,615 B1 (Amazon) : voir 16.11. Il touche le retour en arrière **du serveur** pour le tir, pas celui du client.

### 16.8 Technique 5 : transport en datagrammes QUIC, acquittement dans les entrées, même chemin sur le web

**Ce que fait l'app de référence.** Paquets de 1 024 octets, 14 bits de séquence, 28 octets de surcoût de chiffrement, un paquet en clair accepté même quand le chiffrement est actif (001, INV-2, INV-6, CL-28).

**Notre choix** (DEC-355) : QUIC par quinn en natif, WebTransport sur le web, WebSocket en repli.

**Ce qui est nouveau.**

1. **Charge utile par paquet.** 1 200 octets (taille minimale sûre de QUIC, RFC 9000) contre 1 024 : +17 % de charge utile [calcul]. Le surcoût réel par datagramme se compose d'un en-tête court, d'un identifiant de connexion, du numéro de paquet et d'une étiquette de 16 octets [RFC 9001 ; valeurs exactes non relues, non vérifié]. Il est probablement proche des 28 octets de l'app de référence. À mesurer.
2. **Pas d'acquittement par datagramme chez l'application.** La fonction `send_datagram` de quinn ne renvoie aucun acquittement [source : docs.rs/quinn, lu le 2026-12-18]. Notre « état acquitté » exige donc un acquittement **à nous**. bevy_replicon le met sur un canal fiable ordonné [source : docs.rs]. Cela ajoute du blocage en tête de file et des paquets. **Recommandation** [inférence] : porter l'acquittement (dernier pas reçu et masque des 32 pas précédents) **dans le datagramme d'entrée**, que le client envoie déjà à chaque pas avec les entrées redondantes. Zéro paquet de plus. C'est le rôle du champ d'acquittement dans l'en-tête de paquet de l'app de référence, sans son numéro à 14 bits.
3. **Deux voies, comme replicon.** Structure du monde (création, destruction, ajout et retrait de composants) en flux fiable, **atomique** par pas. Valeurs en datagramme non fiable avec le dernier état depuis l'acquittement. Replicon explique pourquoi : une mise à jour partielle de structure casse la logique, et un état seul n'a pas besoin d'être renvoyé s'il est périmé [source : docs.rs/bevy_replicon]. DEC-355 (« état d'abord, appels avec l'état ») est compatible. 001 note l'absence d'atomicité entre acteurs (flux 6, point 6) : ici elle est tenue pour la structure.
4. **WebTransport.** Datagrammes non fiables et flux fiables, comme en natif. Un seul modèle côté serveur. Chrome et Edge 97, Firefox 114, Safari 26.4 [source : MDN, notes de Safari]. Chrome 158 n'a pas `getStats` ; Safari n'a pas `datagrams.writable` mais `createWritable()` [essai tiers, non reproduit]. Mesurer l'aller-retour **dans l'application** (c'est déjà notre horloge réseau). Un datagramme plus grand que la limite est perdu **sans erreur** dans l'essai tiers sur Chrome 158 : le budget de paquet de 1 200 octets doit rester une règle de notre côté.
5. **Multipath (option).** RFC 10069. Le client ouvre un second chemin (Wi-Fi puis réseau mobile) ; le serveur le valide. Il faut les deux extrémités. Aucun ordonnanceur n'est défini. L'implémentation existe dans `noq`, pas dans quinn. Une étude japonaise cite 103 ms ramenés à 71 ms de délai moyen avec de la correction d'erreur par chemin sur lignes commerciales [source secondaire, Joho-todai, 2026-11-10 ; non vérifié]. **Pas une exigence** : l'interface de transport (DEC-355) laisse la porte ouverte.
6. **Correction d'erreur (FEC).** Pour un état de jeu en datagrammes, les entrées redondantes (6 derniers pas) font déjà un FEC simple. Un code XOR sur deux paquets d'état ne vaut que si la perte dépasse un seuil (conseil d'un guide tiers, date non lue). Pour le jeu en nuage (vidéo), l'étude de Tencent active le FEC **seulement** là où il convient [source : USENIX NSDI 2026, article mis en ligne le 2025-10-27, résumé lu]. Pas de FEC par défaut.

**Mémoire et CPU de quinn.**
- Mémoire par connexion à 1 000 pairs : environ 43 Kio avec les réglages par défaut de quinn, environ 676 Kio avec un profil de 4 096 flux simultanés [source : méthodologie du banc TON, machine de développement macOS, 2026]. Réduire le nombre de flux autorisés.
- Un essai de 2022 mesure 71 % de CPU en moins avec un exécuteur tokio à un seul fil qu'avec plusieurs fils [source : quinn, ticket 1433, 2022-10-26 ; non revérifié en 2026]. Notre thread réseau à un fil (004 §7.2) reste le bon choix.
- `quinn-udp` 0.6.3 a une option `fast-apple-datapath` qui appelle des interfaces **privées** d'Apple [source : Cargo.toml de quinn-udp]. À laisser éteinte pour un jeu publié sur macOS ou iOS.

**Mesure qui le montre.** Octets de surcoût par datagramme, µs par paquet, mémoire à 1 000 et 10 000 connexions, perte silencieuse au-delà de la limite de WebTransport (banc `prep-reseau-quic-datagrammes`). Comparer l'acquittement dans les entrées et sur un canal fiable (banc `prep-reseau-acquits`).

### 16.9 Sécurité et reprise : ce qui change

- **quinn : mises à jour obligatoires.** Les avis RUSTSEC-2026-0340, -0342 et -0343 touchent la réception des datagrammes, l'ACK et la mémoire. Exigence pour `deny.toml` et la CI : `quinn-proto` 0.11.18 au moins (0.11.19 en date du 2026-09-30) [source : RustSec ; crates.io]. Le réglage `datagram_receive_buffer_size` reste **explicite** : un pair qui envoie des datagrammes vides faisait croître la mémoire sans limite avant 0.11.17 [source : RustSec]. L'étape `advisories` de `tools/check.sh` existe déjà.
- **Retour en arrière.** OPODIS 2025 formalise l'attaque par coupure volontaire : l'immersion idéale suppose des délais bornés, ce qu'un adversaire ne respecte pas [source]. Règles [inférence] : fenêtre de retour maximale par région (comme Riot), comptée par joueur ; au-delà, état du serveur imposé ; expulsion au quota (DEC-355).
- **Appels distants.** L'app de référence réactive en 5.8 la détection d'abus pour Iris. Nous l'avions déjà « allumée par défaut » (007, §2.7). C'est la parité.
- **Empreintes d'état.** 003 §6 propose une empreinte par composant prédit, comparée entre machines. Le brevet US 12,814,403 B2, accordé le 2026-12-01, vise la réconciliation du client avec une empreinte de l'état du serveur calculée après conversion en virgule fixe (16.11). **Recommandation** : l'empreinte reste un outil du serveur, des bots et des tests ; elle n'est jamais envoyée aux clients en production.
- **Reprise.** Rien de neuf à ajouter à DEC-355 (300 s, 16 places, l'état revient). `bevy_replicon_repair`, qui gardait l'état client à travers une reconnexion, est listé « non maintenu » par replicon [source : README, lu le 2026-12-18] : la reprise est difficile même pour une bibliothèque active.

### 16.10 Bibliothèques et licences : ce qui change dans 004 §7.1

Tout vient de l'API de crates.io, lue le 2026-12-18 [source]. La chaîne complète reste à passer par `cargo deny` : aucune commande n'a été lancée ici.

| Bibliothèque | Version, date | Licence de la caisse | Remarque |
|---|---|---|---|
| quinn | 0.11.12, 2026-09-14 | MIT OR Apache-2.0 | options par défaut = `platform-verifier` (voir plus bas) |
| quinn-proto | 0.11.19, 2026-09-30 | MIT OR Apache-2.0 | correctifs de 2026 |
| quinn-udp | 0.6.3, 2026-09-30 | MIT OR Apache-2.0 | option Apple privée |
| noq | 1.7.0, 2026-12-09 | MIT OR Apache-2.0 | fork de quinn avec multipath ; jeune |
| wtransport | 0.7.2, 2026-08-11 | MIT OR Apache-2.0 | dépend de `rustls-native-certs`, pas du vérificateur de plateforme |
| web-transport-quinn | 0.14.0, 2026-11-23 | MIT OR Apache-2.0 | dépend **sans option** de `rustls-platform-verifier` : donc de la licence refusée |
| rustls-platform-verifier | 0.7.1, 2026-09-24 | MIT OR Apache-2.0 | dépend de `webpki-root-certs` |
| webpki-root-certs / webpki-roots | 1.0.12, 2026-11-10 | **CDLA-Permissive-2.0** | **refusée** (DEC-061) |
| ring | 0.17.14 | Apache-2.0 AND ISC | le texte de la caisse ne nomme plus de licence « type OpenSSL » ; le fichier de licence n'est pas relu [non vérifié] |
| rustls | 0.23.49 | Apache-2.0 OR ISC OR MIT | — |
| bevy_replicon | 0.45.11, 2026-12-06 | MIT OR Apache-2.0 | Bevy 0.20 |
| lightyear | 0.31.0, 2026-10-21 | MIT OR Apache-2.0 | Bevy 0.20 |
| renet2 | 1.0.2, 2026-12-12 | MIT OR Apache-2.0 | — |
| s2n-quic | 1.93.0, 2026-12-11 | Apache-2.0 | repli |
| quiche | 0.30.1, 2026-11-10 | BSD-2-Clause | contient du C |
| iroh | 1.7.0, 2026-12-10 | MIT OR Apache-2.0 | utilise `noq` |
| bitcode | 0.6.9, 2025-12-18 | MIT OR Apache-2.0 | format non garanti d'une version à l'autre selon une source (007) [non vérifié] |

**Conclusion sur 004 §7.2** [source + inférence]. La licence CDLA entre par `quinn` → `proto/platform-verifier` → `rustls-platform-verifier` → `webpki-root-certs`. Remède confirmé : `default-features = false` sur `quinn`, puis `runtime-tokio` et `rustls-ring`. Pour WebTransport, `wtransport` évite le vérificateur ; `web-transport-quinn` ne l'évite pas.

### 16.11 Brevets : revendication 1 lue le 2026-12-18

Source : pages du bureau américain et de Google Patents. Le statut et la date d'expiration sont **une hypothèse de Google**, pas une conclusion juridique. Aucune de ces lectures n'est un avis : le conseil en brevets (007, §2.11) les relit.

| Brevet | Revendication 1 (résumée) | Statut, expiration (hypothèse) | Lien avec nos choix | Voie évitée (DEC-332) |
|---|---|---|---|---|
| US 8,572,280 B2, Valve | Chercher un **drapeau de changement** dans l'instantané courant ; chercher un autre drapeau dans le dernier instantané **associé au client** ; combiner pour extraire les champs non exclus ; créer un écart d'images ; l'envoyer. | actif, 2028-08-01 | Notre écart contre un état acquitté par destinataire (DEC-355) et les marques de ligne de P1. Risque réel. | Marque = **pas d'écriture** (un nombre) comparé au **pas acquitté du destinataire** (un nombre). Aucun tableau de drapeaux dans l'instantané, aucun « dernier instantané » du client. C'est déjà la forme de P1 (« un repère par destinataire », 001 Q-17). Recommandé : garder cette forme **par écrit** dans le design. [inférence] |
| US 12,373,615 B1, Amazon | Le serveur reçoit une entrée datée ; calcule un **volume** autour de l'origine de l'entrée à partir d'une « distance de pertinence » ; **rembobine seulement** les entités de ce volume ; applique l'entrée. | actif, 2044-01-17 | Compensation de latence du tir (003 §3.4). | Lecture **seule** d'un historique de poses par pas (anneau borné), sur les candidats d'un test spatial, sans rembobiner l'état ni définir un volume de rembobinage. [inférence ; à faire lire] |
| US 9,687,737 B2, Sony | **Point de mise à jour choisi par le client** ; profils de cadence **par rang dans une classe** d'objets selon la distance ; envoi à des cadences différentes. | actif, 2030-07-24 | Précision et cadence par distance (16.4). | Point de vue posé par le serveur ; priorité qui s'accumule ; trois paliers sans rang par classe. |
| US 11,771,984 B2, Amazon | Écart entre fréquence d'entrée reçue et attendue ; position présentée selon cet écart, la position et la vitesse. | actif, 2037-11-04 | Tampon d'entrées adaptatif (DEC-355). | La gigue ne règle que le tampon et l'horloge, jamais une position ni un volume. |
| US 10,773,168 B2, Google | Entrée simulée pendant une coupure ; état provisoire ; **comparé** à l'état voulu avec les entrées retrouvées ; mise à jour de l'état provisoire. | actif, expiration non lue | Entrée manquante (003 §4). | Entrée en retard jetée et comptée ; aucun pas passé réécrit. |
| US 12,814,403 B2 | Le serveur publie une **empreinte** de l'état, calculée **après conversion de la virgule flottante en virgule fixe** ; le client **réconcilie** sa simulation avec elle. | actif, accordé le 2026-12-01, 2045-01-17 | Empreintes `net.desync` (003 §6). | Empreinte seulement serveur, bots, tests ; jamais envoyée aux clients ; correction par écarts d'état. |
| US 11,810,245 B2, Verizon | À l'arrivée du joueur : priorité des actifs selon la position de l'avatar ; envoyer l'état initial du premier actif, **puis ses mises à jour**, **puis** l'état initial du second. | actif, 2041-12-31 | Reconnexion et arrivée « par morceaux et par priorité » (003 §5.3). | Toute la photo initiale d'abord (proches en premier), **puis** les écarts. |
| US 11,234,023 B2, Microsoft | Décodeur rANS en deux phases. | actif, 2039-06-28 | Codage entropique (16.5). | Codeur à intervalles classique. |
| US 10,272,336 B2, Blizzard | Rejouer des entrées enregistrées depuis un instant cible **en changeant d'équipe ou en remplaçant un joueur par un bot** (ou l'inverse). | actif, 2033-04-13 | Rejeu de partie (brief de P9). | Notre rejeu est un flux d'écarts pour spectateurs (003 §5.3), pas un rejeu d'entrées avec remplacement. Ne pas ajouter « reprendre depuis T avec un autre joueur » sans relecture. |
| US 10,967,259 B1, Amazon | Plusieurs serveurs, chacun maître d'un joueur ; événement daté simulé dans le passé et propagé d'un serveur à l'autre. | actif, expiration non lue | Zones de serveurs (DEC-304). | Un seul serveur maître par canal ; zones fixes avec jeton de transfert ; aucun rembobinage entre serveurs. |
| US 2026/0108808 A1, Roblox | Prédiction, contrôle de retour en arrière, retour, rejeu, réconciliation de la position affichée. | **demande**, priorité 2024-10-23 | Prédiction du client (DEC-136). | Antériorité publique (Overwatch 2017, Rocket League 2018). Suivre l'examen. |

Autres brevets lus par leur seul résumé ou leur revendication (pas pertinents) : US 7,627,632 B2 (Microsoft, pair à pair par importance), US 8,678,929 B1 (EA, prédiction avec pairs ; **expiré** faute de taxes selon Google), US 11,717,748 B2 (Valve, prédiction d'entrée par apprentissage depuis des capteurs de manette), US 12,194,388 B2 (le client envoie une position « indice »). Aucune de ces revendications n'est lue en entier : [non vérifié].

### 16.12 Bancs publiés : joueurs par serveur, octets par joueur et par seconde

| Mesure | Valeur | Matériel et conditions | Source et date | Ce que cela prouve |
|---|---|---|---|---|
| Joueurs par serveur, action | 100 | non dit | page « Introduction to Iris » 5.8 [source] | Plafond annoncé du jeu de l'éditeur. |
| Acteurs répliqués | environ 50 000 pour 100 joueurs | non dit | page du Replication Graph 5.9 [source] | Taille de la scène de référence. |
| Joueurs dans un serveur | **10 061** | machines EC2 à fort débit de paquets, type non nommé ; autres services AWS pour les comptes | blog AWS, 2023-12-05 ; Guinness, 2023-09 [source] | Record. Cas social, représentation réduite. |
| Joueurs dans un serveur, démonstration Unity | « 128 ou plus » | non dit | fiche GDC Vault 2024 [source] | Cas d'action en ECS. |
| Iris contre système classique, 100 joueurs | −24 % de temps d'image | non lu | BorMor, 2025-10-25 [non vérifié] | Ordre de grandeur. |
| Débit d'un joueur en phase de jeu | 200 à 400 kbit/s | traces de douze jeux ; matériel non détaillé | APNIC, 2019-11-18 [source] | Barre à battre. |
| Débit par joueur, laboratoire | 70 octets par pas à 60 Hz, soit 33,6 kbit/s, pour 128 entités quantifiées, en écart, en bits, avec filtre de vue | simulation, matériel non donné | cstsolution, 2026-09-04 [source secondaire] | Possible avec les techniques de 16.5, sur un cas simple. |
| Mémoire par connexion quinn | 43 Kio (défauts) à 676 Kio (4 096 flux) | machine de développement macOS | banc TON, 2026 [source] | Mille joueurs : 43 Mio à 0,7 Gio. |
| Coût d'un pas de serveur | 2,34 ms pour 10 joueurs à 128 Hz ; 3,8 fois plus avec 168 parties sur la machine | matériel du test non détaillé | Riot (007, §2.1) | Se mesure avec N canaux à la fois. |

**Ce que ces mesures ne disent pas.** Aucun éditeur ne publie le nombre d'octets par joueur et par seconde de son propre jeu avec sa méthode. Le chiffre de l'APNIC est une mesure externe de 2019. Il n'existe pas, trouvée ici, de mesure publiée d'Iris en octets par joueur.

### 16.13 Ce que les designs déjà écrits doivent prévoir

Numéros de section repris de 003 §13 et de 029 ; les designs P9 `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` et `serveurs.md` ne sont pas écrits.

- **`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6 et §3.13 (marques de ligne, un repère par destinataire).** Écrire la marque comme un **pas d'écriture**, pas comme un drapeau dans un instantané (brevet Valve, 16.11). Prévoir trois paliers de précision partagés par composant répliqué (16.4).
- **`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 (photo et retour en arrière).** Garder le rejeu par îlot de 027. Ajouter le compte (objets, pas, µs) par rejeu.
- **`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.** Un réglage `net.send.rate_hz` distinct de la cadence de simulation, avec défaut décidé par banc (Q-28). Le tampon d'entrées ne règle que la file et l'horloge (brevet 11,771,984).
- **`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.2.** Champ facultatif de décalage sous-pas dans la commande. Une commande en retard est refusée et comptée, jamais rejouée.
- **`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`.** Espaces `net.quantize.tier.*` (paliers), `net.entropy.model.*` (modèles versionnés avec le protocole), `net.send.*`, `net.ack.*`. Les valeurs sont au banc.
- **`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et reconnexion.** Photo initiale complète, proches d'abord, **puis** écarts (brevet Verizon).
- **`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.** Aucun nouveau `unsafe` : quinn est une dépendance, pas du code de la crate-frontière. Le réglage `fast-apple-datapath` reste éteint.
- **P9 `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`.** Acquittement dans le datagramme d'entrée ; deux voies (structure fiable atomique, valeurs non fiables) ; budget de datagramme de 1 200 octets ; version minimale de `quinn-proto` ; `datagram_receive_buffer_size` explicite ; transport à interface avec la réalisation `noq` possible.
- **P9 `serveurs.md`.** Pas de rembobinage entre serveurs ; certificat court pour WebTransport remis avec le jeton (Trillion3D Server).

### 16.14 Où le reste se range dans le plan

| Chantier | Ce qui revient |
|---|---|
| P1 | marque = pas d'écriture ; clé de cellule pour le palier ; champ sous-pas de la commande |
| P5 (027) | rejeu par îlot ; coûts visibles ; clés des événements de présentation |
| P6 | paliers de précision et de cadence par cellule ; foules à représentation réduite |
| P7 (029) | aucun test « en réseau ou non » ; événements de présentation à clé |
| P8 | panneau réseau : octets par joueur, par palier, par type ; coût des rejeux |
| P9 (028) | tout le reste de cette partie ; version de quinn ; interface de transport |
| Trillion3D Server | certificat de 14 jours au plus pour WebTransport ; jetons ; conseil en brevets |

### 16.15 Bancs de préparation à ajouter

Un banc à la fois, sur la machine de mesure ; la machine du mainteneur n'est pas une référence (DEC-148). Ils s'ajoutent à ceux de 008 §6.

| Banc | Mesure | Décide |
|---|---|---|
| `prep-reseau-fidelite-distance` | octets et µs par observateur à 100, 1 000, 10 000 objets visibles ; 1, 3 paliers ; saut visible au changement de palier | Q-26, nombre de paliers |
| `prep-reseau-codage` | bits en paquets contre intervalles ; 1 et 2 références ; avec et sans résidu ; RTT 0 à 200 ms ; perte 0 à 10 % ; µs par entité | Q-27, 2 références |
| `prep-reseau-cadence-envoi` | latence bout en bout à 30, 60, 120 envois par seconde ; octets par joueur | Q-28 |
| `prep-reseau-quic-datagrammes` | surcoût en octets par datagramme ; µs par paquet ; mémoire à 1 000 et 10 000 connexions ; perte silencieuse WebTransport ; un fil contre plusieurs | budget de paquet, réglages quinn |
| `prep-reseau-acquits` | acquittement dans l'entrée contre canal fiable : paquets, latence d'acquittement, taille de l'historique | emplacement de l'acquittement |
| `prep-reseau-multipath` (option) | coupure Wi-Fi vers réseau mobile avec `noq` et avec quinn : durée de coupure | option multipath |

### 16.16 Ce qui n'est pas vérifié

- **Contenu de présentations** : Overwatch GDC 2017 (résumé tiers seulement), Halo Infinite (site tiers), Call of Duty (sites tiers de qualité moyenne), CS2 (page courte de Valve, 69 mots selon un tiers). Aucune présentation GDC de 2026 sur le réseau trouvée en une recherche : absence non prouvée.
- **Iris** : chiffre de BorMor et du guide PerfGuard non revérifiés ; matériel inconnu. Contradiction entre les notes de 5.8 et 001 sur la dilatation de la file et sur la détection d'abus : à rouvrir sur la version lue.
- **Les chiffres de calcul** de ce texte (−50 ms, −25 ms, 12 pas, +17 %, k/n, 4,2 ms) sont des hypothèses sur des modèles publiés. Aucun n'est une mesure.
- **Chiffres de simulation de tiers** (cstsolution 2026-09-04) : pas de matériel, pas de données ouvertes ; usage seulement comme ordre de grandeur.
- **Surcoût exact d'un datagramme QUIC** (en-tête, identifiant, étiquette) : non relu dans les RFC.
- **Brevets** : revendication 1 seule, pas de lecture des dépendantes ni de l'historique de dossier. Les dates d'expiration sont celles de Google Patents. Les brevets 10,773,168 et 10,967,259 n'ont pas d'expiration lue. La propriété de US 12,373,615 est lue sur la page de Google. Aucun avis juridique.
- **ring** : licence de la caisse lue, fichier de licence non relu. **Chaîne complète** (`cargo deny`) non lancée.
- **`noq`** : conformité au texte final de la RFC 10069 non vérifiée (l'annonce parle du brouillon).
- **Essai WebTransport de l'affiche NSDI** : affiche d'étudiant, serveurs à New York seulement, pas de navigateur réel.
- **Quantum à 128 joueurs** : page d'un tiers.
- **Recherches qui ont échoué** : deux requêtes (Quantum, maximum de joueurs ; première recherche sur `noq`) ont renvoyé une erreur. La seconde recherche sur `noq` a réussi.
- **Non couvert par le budget** : Apex Legends, Marvel Rivals, The Finals ; présentations GDC 2025 sur le réseau hors fiches ; Fortnite en détail ; migration d'hôte ; réseau des consoles (DEC-137 : « conçu sans être mesuré »).

### 16.17 Questions neuves pour le mainteneur

Aucune de ces questions ne rouvre DEC-355.

**Q-26 — Le serveur baisse-t-il la précision et la cadence des objets lointains, par paliers ?**
- **A (recommandé)** : oui. Trois paliers de précision partagés par composant, quantifiés une fois. Cadence par palier. Point de vue posé par le serveur. Défaut allumé dès un nombre d'objets visibles fixé au banc. **Gain** : plus de joueurs par serveur (Sky : 10 061 contre 100) ; coût proportionnel aux objets, pas aux observateurs. **Source** : AWS, 2023-12-05 ; GamesBeat, 2023-09-09 ; brevet US 9,687,737 évité.
- **B** : priorité par distance seule, précision fixe par composant (comme l'app de référence). Plus simple ; le nombre d'objets visibles limite les joueurs.

**Q-27 — Ajoute-t-on un codeur à intervalles (modèle de probabilités fixe par type) sur les écarts ?**
- **A (recommandé)** : oui, avec résidu prédit sur les 2 références ; modèles versionnés avec le protocole, appris au banc. **Gain** : environ 25 % de moins que l'empaquetage en bits (cas d'école, pas un jeu) ; l'écart contre un vieil acquittement est jusqu'à 4,13 fois plus gros sans prédiction. **Source** : Gaffer, 2015-01-04 ; cstsolution, 2026-09-04. Brevet rANS évité.
- **B** : empaquetage en bits par classes de largeur, comme Iris. Moins de CPU ; environ 25 % de bande en plus (hypothèse).

**Q-28 — Quelle cadence d'envoi par défaut pour les modes d'action ?**
- **A (recommandé)** : 60 par seconde, 120 réglable, valeur finale par banc. **Gain** : retard d'interpolation d'environ 25 ms au lieu de 50 ms à 30 Hz ; coût : deux fois plus de paquets, payé par Q-27. **Source** : Gaffer, 2015-01-04 ; Riot, 2020-07-28 [inférence sur les ratios].
- **B** : 30 par seconde, comme la configuration livrée de l'app de référence.
- **C** : 120 partout (la cadence de simulation). Latence minimale ; bande et CPU doublés encore.

**Q-29 — À l'arrivée d'un joueur, dans quel ordre le serveur envoie-t-il le monde ?**
- **A (recommandé)** : toute la photo initiale d'abord (cellules proches en premier), puis les écarts. **Gain** : évite le brevet US 11,810,245 (Verizon, actif jusqu'en 2041 selon Google) ; coût : les objets proches reçoivent leurs écarts après la fin de la photo, quelques centaines de ms à mesurer. **Source** : page du brevet, lue le 2026-12-18.
- **B** : écarts d'un objet dès son état initial reçu. Plus fluide ; risque de brevet.

**Q-30 — Envoie-t-on des empreintes d'état aux clients en production ?**
- **A (recommandé)** : non. Empreintes entre serveur, bots et tests seulement ; le client se corrige par écarts. **Gain** : évite le brevet US 12,814,403 (accordé le 2026-12-01). **Source** : page du brevet.
- **B** : oui, pour repérer une désynchronisation en production (quelques octets par pas). Risque de brevet.
