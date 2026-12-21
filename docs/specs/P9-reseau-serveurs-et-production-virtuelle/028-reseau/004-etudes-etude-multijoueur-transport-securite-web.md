# Étude : le multijoueur par défaut, du réseau de jeu aux serveurs à grande échelle — partie 2/3
Index : [etude-multijoueur.md](002-etudes-etude-multijoueur.md)

## 7. Transport, sécurité, web

### 7.1 Les bibliothèques Rust, version et licence

La règle du dépôt : toute dépendance, y compris celles que tire une option, doit avoir une licence
de la liste blanche de `deny.toml` (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, BSL-1.0, CC0-1.0,
Unicode-3.0) ; aucune GPL, LGPL, MPL ni CDLA (DEC-061) [source : `deny.toml`]. Les licences ci-dessous
sont celles de la caisse elle-même ; **la chaîne complète de dépendances n'a pas été contrôlée**
par `cargo deny` (aucun cargo n'était permis) [non vérifié]. Versions et dates : API de crates.io
(`https://crates.io/api/v1/crates/<nom>`), lue le 2026-11-18.

| Bibliothèque | Version | Licence de la caisse | Dernière publication | Admise par `deny.toml` ? | À prendre ou à apprendre |
|---|---|---|---|---|---|
| lightyear | 0.31.0 | MIT OR Apache-2.0 | 2026-10-21 | caisse oui ; chaîne à contrôler ; dépend de Bevy | prédiction, retour en arrière, délai d'entrée, mode hôte-client |
| bevy_replicon | 0.45.5 | MIT OR Apache-2.0 | 2026-10-31 | caisse oui ; dépend de Bevy | réplication par changement, séparation transport et réplication |
| renet | 2.0.1 | MIT OR Apache-2.0 | 2026-10-30 | caisse oui | canaux fiables ou non, jetons de connexion (`renetcode`) |
| renet2 | 1.0.1 | MIT OR Apache-2.0 | 2026-11-15 | caisse oui | suite de renet : WebTransport, WebSocket, plusieurs transports |
| naia | 0.25.0 | MIT OR Apache-2.0 | 2026-05-12 | caisse oui | réplication par « salles » (rooms), navigateur |
| GGRS | 0.13.0 | MIT OR Apache-2.0 | 2026-06-26 | caisse oui | rollback pair à pair, détection de désynchronisation |
| matchbox_socket | 0.15.0 | MIT OR Apache-2.0 | 2026-10-29 | caisse oui | WebRTC pair à pair, serveur de signalisation |
| quinn | 0.11.12 | MIT OR Apache-2.0 | 2026-09-14 | oui, **options par défaut coupées** | QUIC complet en Rust |
| s2n-quic | 1.92.0 | Apache-2.0 | 2026-11-10 | caisse oui ; chaîne à contrôler | QUIC d'Amazon ; repli si quinn pose problème |
| quiche | 0.30.1 | BSD-2-Clause | 2026-11-10 | caisse oui ; chaîne à contrôler (BoringSSL, en C) | QUIC de Cloudflare ; contient du C : à écarter pour le cœur |
| wtransport | 0.7.2 | MIT OR Apache-2.0 | 2026-08-11 | caisse oui | WebTransport serveur et client, sur quinn |
| laminar | 0.5.0 | MIT / Apache-2.0 | **2021-05-06** | licence oui, **abandonnée** | seulement l'idée des canaux fiables sur UDP |
| aeronet | 0.22.0 | MIT OR Apache-2.0 | 2026-10-29 | caisse oui | couche de transport pour Bevy |
| iroh | 1.0.3 | MIT OR Apache-2.0 | (docs.rs 1.0.3) | caisse oui ; chaîne à contrôler | QUIC avec perçage de NAT et relais auto-hébergeable |
| str0m | 0.21 ou plus (docs.rs) | MIT OR Apache-2.0 (manifeste 0.8.0) | n.d. | probable [non vérifié] | WebRTC sans entrées-sorties internes, adapté à un serveur |
| libm | 0.2.16 | MIT | n.d. | oui | fonctions mathématiques déterministes |
| fixed | 1.31 (2.0.0-alpha.28 existe) | MIT OR Apache-2.0 | n.d. | oui | virgule fixe |
| rustls-platform-verifier | 0.7.1 | MIT OR Apache-2.0 | n.d. | caisse oui ; voir §7.2 | vérificateur de certificats du système |

Sources : crates.io pour toutes les lignes ; quiche et s2n-quic via la même API ; str0m
`https://docs.rs/str0m` ; iroh `https://docs.rs/crate/iroh/1.0.3` et son README
`https://raw.githubusercontent.com/n0-computer/iroh/main/README.md` ; lightyear
`https://raw.githubusercontent.com/cBournhonesque/lightyear/main/README.md` ; GGRS
`https://raw.githubusercontent.com/gschup/ggrs/main/README.md` ; quinn
`https://raw.githubusercontent.com/quinn-rs/quinn/main/quinn/Cargo.toml`. Le serveur de démonstration
public cité par GGRS pour matchbox est hors ligne [source : README GGRS].

**Lecture.** lightyear, bevy_replicon, renet, naia et aeronet lisent l'ECS de Bevy, pas `t3dd_ecs` : les reprendre voudrait dire reprendre Bevy, contre « petites crates à nous, ECS à nous » [inférence]. On en retient : le mode hôte-client (notre solo et notre serveur d'écoute) ; l'historique par composant prédit, comparé à la valeur du serveur à l'arrivée ; le délai d'entrée comme réglage ; la séparation **réplication / transport** de bevy_replicon, celle de P9 (`t3dd_replication`, `t3dd_net`) ; les « salles » de naia, proches de notre intérêt par zones ; de GGRS, le patron *sauver / charger / avancer* (le jeu possède la manière de sauver) et la détection par somme de contrôle. Les entrées de lightyear sont mises en tampon par pas, chaque paquet répétant celles des derniers pas, et le serveur traite l'entrée d'un pas à ce pas [source : docs.rs lightyear, README] ; ses structures internes actuelles et l'API exacte de GGRS n'ont pas été relues [non vérifié]. GGRS impose un jeu entièrement déterministe où seules les entrées circulent, ce que DEC-136 refuse comme défaut. Les briques réutilisables sont plus bas : `quinn`, `wtransport`, `str0m`, `iroh-relay`.

**À contrôler avec `cargo deny`** (sur toute la chaîne, avant de figer un transport, P9) : quinn
avec options par défaut coupées et le runtime choisi ; rustls et `ring` (licence mixte ISC et du
type OpenSSL, à confirmer) ; wtransport ; iroh et son relais ; s2n-quic si un repli est envisagé ;
str0m ; `fixed` et `libm`. Rien de tout cela n'est admis ou refusé avant ce contrôle.

### 7.2 quinn et la licence refusée

quinn 0.11.12 a pour options par défaut `tracing-log`, `platform-verifier`, `runtime-tokio`,
`rustls-ring`, `bloom` [source : Cargo.toml de quinn, lien ci-dessus]. `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md` et
`docs/regles/04-stack-imposee.md` disent déjà que `platform-verifier` tire une dépendance sous
CDLA-Permissive-2.0, refusée. Le vérificateur de plateforme demande au système (macOS, Windows,
Android) si un certificat est de confiance ; `rustls-platform-verifier` est MIT OR Apache-2.0
[source : crates.io], donc la dépendance sous CDLA est ailleurs dans la chaîne ; le dépôt ne la
nomme pas et personne ne l'a identifiée avec certitude [non vérifié].

Remède [inférence] : `default-features = false`, puis `runtime-tokio` (ou `runtime-smol`) et
`rustls-ring`. De plus, notre usage n'a pas besoin de certificats d'autorité publique : le client et
le serveur du même jeu peuvent s'authentifier par un certificat que le serveur publie dans le jeton
de connexion (§7.5) ; on évite ainsi le vérificateur de plateforme. Exception à prévoir : un client
web, qui accepte soit un certificat valide, soit une empreinte déclarée (§7.7).

**Exécuteur asynchrone.** quinn en exige un (tokio par défaut). Le moteur interdit de bloquer une
frame et veut zéro allocation sur le chemin chaud : un **thread réseau séparé** (tokio ou smol),
relié à la boucle de jeu par des **files bornées sans verrou**, évite de mettre de l'asynchrone dans
le cœur [inférence].

### 7.3 UDP, QUIC, canaux

- **UDP** envoie des paquets sans promesse (perdus, dans le désordre, dupliqués). Tous les jeux
  d'action s'y appuient, mais il faut tout bâtir au-dessus : fiabilité, ordre, congestion,
  chiffrement.
- **QUIC** (RFC 9000, avec RFC 9001 pour TLS et RFC 9002 pour la perte et la congestion) est un
  protocole **au-dessus d'UDP** : chiffrement obligatoire, plusieurs flux indépendants (une perte
  sur l'un ne bloque pas les autres), migration de connexion (changer de Wi-Fi sans couper), et
  **datagrammes non fiables** (RFC 9221) [source : RFC, connaissance du standard ; numéros non
  rouverts, non vérifié].
- [inférence] **QUIC par quinn comme transport principal** (natif et WebTransport) : mises à jour
  d'état en datagrammes, messages critiques (connexion, commandes critiques) en flux fiables. Un UDP
  « maison » du type netcode reste une option si les mesures de P9 montrent que quinn coûte trop
  (barre du dépôt : coût par connexion, zéro allocation par paquet). Le brief de P9 laisse le choix
  au design.

Un **canal** est une file de messages avec une garantie. Les jeux en utilisent typiquement quatre
[source : renet propose cette famille ; correspondance avec QUIC : inférence].

| Canal | Garantie | Usage |
|---|---|---|
| non fiable, non ordonné | rien | états souvent remplacés, entrées répétées |
| non fiable, ordonné (« le plus récent gagne ») | on jette l'ancien | état d'une entité qui change vite |
| fiable, ordonné | tout arrive, dans l'ordre | créations et destructions, chat, commandes critiques |
| fiable, non ordonné | tout arrive, ordre libre | gros transferts (niveau, sauvegarde) |

Dans QUIC, le fiable ordonné est un flux ; le non fiable est un datagramme. Piège classique : tout
mettre en fiable ordonné, ce qui bloque tout ce qui suit sur une perte (« blocage en tête de
file »). Règle : les entrées du client sont envoyées en **répétant les N derniers pas dans un
datagramme**, jamais en fiable. Halo avait abandonné la livraison garantie pour pouvoir prioriser
[source : Edgegap].

**Congestion** : envoyer plus vite que le réseau ne porte fait perdre des paquets pour tous ; QUIC impose un contrôleur (New Reno ou Cubic, BBR en option) [source : RFC 9002]. Le danger pour un jeu est un contrôleur qui met en tampon et ajoute de la latence : il faut un **budget de bande passante par client**, réglable, et quand le réseau se dégrade on **envoie moins** plutôt que de tout mettre en file [inférence]. **MTU** (taille maximale d'un paquet sur le chemin ; on vise environ 1200 octets d'utile) : QUIC impose au client au moins 1200 octets dans le premier paquet et mesure ensuite la MTU [source : RFC 9000 §14, RFC 8899]. Jamais de fragmentation IP, souvent filtrée : un message d'état tient dans environ 1200 octets ou est découpé par nous ; **le paquet est une unité de budget** [inférence].

### 7.4 Perte et simulation de mauvais réseau

Pratique commune : écart contre état acquitté, entrées redondantes, canal « le dernier gagne » pour l'état [source : Gaffer]. **Simulation des conditions pour les tests** [inférence] : un décorateur **dans le transport lui-même** qui ajoute latence, gigue (variation de latence), perte, duplication, réordonnancement et limite de débit, avec une **graine fixe**, et des profils nommés (« 4G », « Wi-Fi saturé ») en réglages ; déjà dans la surface minimale de P9. Branché dès P1 sur le bouclage local, il permet de tester la prédiction avant le vrai transport ; sans lui elle ne se teste pas en CI. Piloté par commande (règle 3).

### 7.5 Authentification et jetons de connexion

Le standard **netcode** (Glenn Fiedler) [source :
`https://github.com/mas-bandwidth/netcode/blob/207fb1cbc17a296cbab2cbab96b7399b2f21361e/STANDARD.md`]
: un serveur web (le « backend ») authentifie le joueur et lui remet un **jeton de connexion** ; le
joueur le présente au serveur de jeu. La partie privée du jeton est chiffrée et authentifiée par une
clé partagée entre le backend et les serveurs de jeu (XChaCha20-Poly1305, nonce de 24 octets) ; la
partie publique porte une date d'expiration ; les paquets portent un numéro de séquence et ceux qui
échouent à la vérification de rejeu sont jetés. Les détails de la fenêtre de rejeu n'ont pas été lus
[non vérifié]. La caisse `renetcode` implémente ce standard en Rust ; lightyear en a une version
[source].

[inférence] Ce que le jeton apporte : le serveur de jeu n'a pas à tenir de comptes ; un jeton volé
expire vite ; il peut porter l'identité du joueur, ses droits (joueur ou spectateur) et le
**certificat à épingler** pour QUIC. QUIC chiffre déjà ; le jeton sert à **savoir qui se connecte**.
Les clés de signature du backend ne s'écrivent jamais en clair sur le disque du serveur ni dans un
réglage versionné ni dans les journaux : coffre du système (trousseau macOS) ou variable
d'environnement ; les jetons de courte durée n'ont pas à être stockés.

**Répartition entre nos deux projets** (§9) : Desktop **vérifie** un jeton, Trillion3D Server
l'**émet** ; la clé de signature n'est jamais dans Desktop.

### 7.6 Attaques par saturation

Une **attaque par amplification** envoie un petit paquet avec une fausse adresse d'origine pour que le serveur réponde par un gros paquet vers la victime. QUIC limite à trois fois ce qui a été reçu d'une adresse non validée (RFC 9000 §8.1) et offre un **jeton Retry** ; quinn l'implémente, avec un journal de jetons (option `bloom`) [source]. netcode : la partie publique du jeton est petite et vérifiée avant toute réponse [source]. Exigences [inférence] : rien de plus que le nécessaire renvoyé à une adresse non validée ; limites de connexions (en cours et totales, par adresse et au total) en réglages ; **coût de vérification faible avant coût élevé** ; plafond de débit entrant par connexion.

### 7.7 Le client web

Le jeu exporté tourne dans un navigateur et ne peut pas ouvrir de socket UDP : **toute partie
multijoueur d'un jeu exporté passe par WebTransport ou WebSocket**. Le moteur web de Trillion3D est
la cible d'export (`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md`, non relu en détail pour cette étude
[non vérifié]) ; c'est une contrainte forte sur `t3dd_net`.

| Voie | Pour | Contre |
|---|---|---|
| **WebTransport** (QUIC ; `wtransport` ou quinn + HTTP/3) | datagrammes fiables ou non, même modèle que le natif, un seul protocole côté serveur | « Baseline 2026, nouvellement disponible » depuis mars 2026 ; certificats : seulement valides ou empreinte déclarée, durée limitée (à vérifier) |
| **WebSocket** | partout, simple | tout sur TCP : blocage en tête de file, pas de datagrammes : repli seulement |
| **WebRTC** (canaux de données) | pair à pair, perçage intégré, très répandu | pile lourde (ICE, DTLS, SCTP) ; côté serveur natif : `str0m` ou `webrtc` 0.20 |

WebTransport est « Baseline 2026 » : Safari 26.4 l'a activé en mars 2026, Chrome et Edge depuis la 97,
Firefox depuis la 114 [source : MDN `https://developer.mozilla.org/docs/Web/API/WebTransport_API` ;
billet secondaire `https://webrtc.ventures/2026/04/webtransport-is-now-baseline-what-it-means-for-real-time-media/`].
Les moteurs de navigateur divergent encore sur les certificats acceptés [non vérifié].

[inférence] **WebTransport d'abord, WebSocket en repli, WebRTC seulement pour le pair à pair.** Le
serveur natif écoute en QUIC ; le même port sert QUIC natif et HTTP/3 du navigateur. Le **transport
est une interface** (trait) avec **quatre réalisations** : bouclage mémoire, UDP/QUIC natif,
WebTransport, WebSocket de repli. (La première recherche en comptait trois, sans le WebSocket ;
la seconde en compte quatre et est retenue.) Un client web joue contre un serveur natif **si** le
protocole sur le fil est fixé par nous et réimplémentable des deux côtés ; les flottants du natif et
du wasm peuvent différer, donc on ne compte pas sur un déterminisme croisé sans l'option `libm`
(§6). À traiter à P9 et à l'export (P8).

### 7.8 Sécurité : le client est un adversaire

Principe [inférence] : tout ce que le client envoie est une **demande**, jamais un fait.

| Sujet | Règle |
|---|---|
| confiance | le serveur recalcule ; une position envoyée par le client est une **entrée** (« j'avance »), pas un résultat ; le serveur valide **les entrées**, pas l'état prédit |
| validation | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` valide déjà les arguments par schéma (bornes, longueurs, motifs) à la porte unique : **la même porte sert à l'arrivée d'une commande réseau** |
| limites de débit | par joueur, par commande, par seconde ; un quota déclaré avec la commande (donnée statique), réglable ; dépassement : refus, puis coupure |
| autorité | `Authority { owner }` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13) : le serveur **refuse à l'arrivée** une écriture non autorisée (DEC-136 point 4) |
| usurpation | l'identité du joueur est **posée par le serveur** à partir de la connexion authentifiée ; le champ « joueur » fourni par le client est ignoré |
| rejeu d'une commande | numéro de séquence par joueur, refus des numéros déjà vus |
| paquets forgés | authentification de chaque paquet (QUIC le fait, netcode aussi) |
| horloge client | plafond d'entrées par seconde (§4) |
| information | ne pas envoyer l'ennemi caché : le filtrage par intérêt (§5.1) y sert ; détecter les comportements impossibles (vitesse, cadence) ; journal de rejeu pour examen |
| autorité déléguée | un propriétaire client peut mentir sur ses objets : à limiter aux objets sans enjeu (c'est ce que fait Roblox pour la physique, de mémoire [non vérifié]) |
| secrets | clés en coffre, jetons à courte durée, jamais dans un réglage versionné ni dans les journaux |
| éditeur | en mode éditeur, un client peut avoir des droits d'édition : un rôle distinct, jamais donné par défaut |

L'anti-triche du côté du client (logiciel résident, intégrité du binaire) est **hors du périmètre du
moteur** [inférence] ; sur console, le système le fournit, sur PC c'est un produit tiers à choisir
(§11).

---

## 8. Le serveur : rôles d'un même programme, trois tailles, extraction, canaux

### 8.1 Un seul code de jeu, plusieurs rôles

Le « serveur » n'est pas un autre programme : c'est **le même code de jeu** (DEC-136), lancé dans un rôle choisi au démarrage [inférence].

| Rôle | Ce qui tourne | Fenêtre et rendu |
|---|---|---|
| **solo** | serveur et client dans le même processus, **bouclage local** sans réseau | oui |
| **serveur d'écoute** (listen) | serveur et client de l'hôte, plus un transport ouvert aux autres | oui |
| **serveur dédié** (headless) | serveur seul | non |
| **client** | client seul | oui |
| **bot ou outil** | client sans rendu | non |

- **Un binaire, un rôle réglable au lancement** (réglage `frame.role` proposé), pas une compilation différente. Rendu, audio et fenêtre sont absents du graphe d'une piste de serveur dédié (« un module éteint n'a aucun nœud », `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` a déjà une ligne sur un P1 « sans étage de sortie (serveur, sans fenêtre) » [source], amorce du serveur dédié.
- **Un profil de build « serveur »** (commande `project.build.server` proposée, qui réutilise `project.module.generate`) : même jeu sans les crates de fenêtre, de GPU et d'audio ; un contrôle de CI vérifie que son **graphe de crates n'a ni rendu, ni audio, ni fenêtre**.
- **Le bouclage local** : en solo, client et serveur sont **deux pistes de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** dans le même processus, reliées par un transport en mémoire. Piège : si le bouclage saute le format, la sérialisation n'est testée que sur un vrai réseau ; **il passe donc par la même sérialisation** (le « zéro copie » vient plus tard, mesuré), et accepte le simulateur de conditions (§7.4) : le solo devient un banc du réseau.
- **Où il vit** : les deux recherches concordent : l'étampage des entrées, l'anneau d'historique, la photo du monde, l'autorité et le bouclage local sont du **socle** ; seul le transport réel (`t3dd_net`) est un module optionnel ; sinon la « logique identique » casse.

### 8.2 Les trois tailles

Fixées au §1. Ce que les recherches ajoutent [inférence] : « dans le jeu » est le rôle serveur d'écoute, et un ami sans port ouvert passe par un relais (§10) ; le « test local » lance un serveur et N **bots** qui jouent par commandes (DEC-132), avec mauvais réseau simulé, enregistrement et rejeu d'une partie, rechargement du code du serveur quand P7 le permet ; chaque service de Server a **deux faces**, « en mémoire » et « production », derrière une même interface. Jamais d'`if` « en test » dans le code.

### 8.3 Ce que le moteur fournit, et ce que d'autres font

Desktop garde la bibliothèque du serveur de simulation (`t3dd_server` proposé : boucle, canaux locaux, état, mesure, arrêt propre), la commande de build « serveur », le bouclage et le transport. Passerelle, annuaire, relais, appariement, persistance vont dans Trillion3D Server (§9.5).

**Bibliothèque ou gabarit ?** La recherche sur Rust conclut : **les deux, avec une ligne nette**. Une bibliothèque pour le cœur (boucle, transport, canaux, photo : mises à jour du moteur sans toucher au jeu) ; un petit projet généré pour la colle (`main`, configuration de déploiement, crochets d'appariement et de persistance) que le jeu possède et que le moteur ne régénère jamais par-dessus (une régénération écrit à côté et montre une différence, comme `project.module.generate`). Le gabarit vieillit, la bibliothèque demande un point d'extension par besoin : d'où le partage. DEC-137 place le module qui génère la base de **services** côté Server ; côté Desktop, la bibliothèque et la commande qui produit le programme du serveur de simulation.

| Système | Personnalisation | Licence | Leçon |
|---|---|---|---|
| **Nakama** | serveur fini étendu par du code de module ; un match autoritaire = 7 fonctions (init, essai d'entrée, entrée, sortie, boucle, fin, signal) appelées par le serveur seul ; il tourne même vide [source : `https://heroiclabs.com/docs/nakama/concepts/multiplayer/authoritative/llm.md`] | cœur Apache-2.0 selon des miroirs [non vérifié] | crochets étroits et nommés ; une règle de fermeture d'un canal vide, sinon les ressources fuient |
| **SpacetimeDB** | modules Rust compilés en WebAssembly, tables et « reducers » transactionnels, abonnements [source : `https://spacetimedb.com/docs/modules/typescript`, `docs.rs/crate/spacetimedb`] | **BSL 1.1**, puis AGPL-3.0 : **hors liste blanche** [source : FAQ, README] | idée de transaction par appel et d'abonnement bonne ; on n'en reprend pas le code |
| **Photon Server** | plugins serveur ; licence par machine, plafond de CCU, paliers [non vérifié] | propriétaire | enfermement et coût par joueur : à éviter |
| **Agones** (Google) | fait vivre des serveurs dédiés dans Kubernetes ; ressources `GameServer`, `Fleet`, `GameServerAllocation`, `FleetAutoscaler` ; SDK `Ready`, `Allocated`, `Shutdown` [source : `https://pkg.go.dev/agones.dev/agones`, `https://www.mintlify.com/googleforgames/agones/introduction`] | Apache-2.0 | un serveur de jeu est un conteneur qui dit son état |

Agones : 1.59 en juillet 2026, une 1.60 apparaît [non vérifié]. Quilkin, proxy UDP de Google (Apache-2.0, bêta), filtre le trafic devant des serveurs dédiés [source : `https://raw.githubusercontent.com/googleforgames/quilkin/main/README.md`] ; jamais obligatoire.

### 8.4 Ce que le programme serveur offre

[inférence] Pour qu'Agones, `systemd` ou rien puisse s'y brancher : il démarre vite ; signale « prêt » et « en partie » ; s'arrête proprement sur un signal (`core.shutdown` avec délai de grâce) ; publie des métriques (durée d'un pas, coût par connexion, octets par seconde par canal, entités répliquées par destinataire, retard de pas, files) avec le profilage du jeu ; journalise sans fenêtre. Commandes proposées : `server.create`, `server.start`, `server.stop`, `server.restart`, `server.status`, `server.save`, `server.kick`, `server.ban`, `server.ready`, `server.allocate`, `session.host`, `session.join`, `session.leave`, `session.list`, `project.server.generate`, `project.server.build`, chacune avec un droit ; celles de flotte (`server.scale.hint`, `server.version.list`) vont côté Server.

### 8.5 Le canal

Un **canal** est une « pièce » où les joueurs entrent : salle, instance (copie indépendante d'une zone ou d'une partie), fragment ou monde (**shard** : monde complet et séparé). [inférence] Un canal est **une piste de simulation** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.4 : « chaque monde est une piste, son monde, son horloge » ; plusieurs pistes en parallèle sans monde global, FRM-F9). Il manque : le **cycle de vie** (créer, remplir, vider, fermer, drainer = ne plus y envoyer de joueurs et attendre la fin) ; la **politique** (`server.channel.max_players`, `server.channel.idle_close_s`, `server.drain.grace_s`) ; le **transfert d'un joueur** (§9.3) ; **plusieurs mondes par processus**, donc rien d'unique ni de global (registre statique, générateur aléatoire, horloge), des services par monde, un état de canal déplaçable. Un canal ne partage **aucun état** avec un autre pendant la simulation ; ajouter des machines, c'est ajouter des canaux.

### 8.6 Déploiement et versions mêlées

[inférence] Un binaire statique par programme (Linux `x86_64` et `aarch64`), en image minimale, construite par un contrôle de CI. Orchestration et déploiement relèvent de Server ; `systemd` et Nomad, non étudiés [non vérifié].

**Mises à jour** [source : `https://1-46-0.agones.dev/site/docs/guides/fleet-updates/`] : Agones remplace les serveurs **par vagues** (`maxSurge`, `maxUnavailable`), **ne supprime pas** un serveur « Allocated » tant qu'il ne s'arrête pas lui-même, et offre une stratégie « Recreate ». Avec des serveurs tous alloués, les nouveaux peuvent ne pas démarrer ; la parade (doubler les réplicas) n'est pas officielle [non vérifié]. Conséquence [inférence] : **deux versions de serveur vivent en même temps** ; le protocole accepte une **plage** de versions ; un joueur ne passe de N à N+1 que si son état est **migrable** (la scène a des versions et migrations) ; l'annuaire connaît la version de chaque canal. **Négociation** [source : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13 : table nom stable → empreinte de forme → clé locale, refus d'un type dont l'empreinte diffère] ; en plus : version de protocole dans le premier message, modules actifs, refus lisible, empreinte de scène vérifiée.

---

## 9. Grande échelle et services

### 9.1 Un million de joueurs, ce sont des milliers de canaux

[inférence appuyée sur les cas ci-dessous] Les services à très grand nombre de joueurs **simultanés** (CCU) multiplient de petits mondes indépendants (instances de 10 à 100 joueurs, fragments de quelques centaines à milliers) ; les exceptions (EVE Online, Star Citizen) coûtent des années et ne simulent pas un million de joueurs au même endroit. Un million de joueurs = **un million de connexions sur des dizaines de milliers de canaux**, plus un plan de contrôle (annuaire, présence, appariement, persistance) qui tient le million entier. Le moteur doit rendre **le canal bon marché à créer, déplacer et fermer**.

### 9.2 Ce que font les grands cas

| Cas | Principe et sources |
|---|---|
| **EVE Online** | un monde logique sur des nœuds (un système solaire par nœud) ; **dilatation du temps** quand un nœud sature, qualifiée de rustine par CCP [source : Engadget, « Time dilation and the war on lag »] ; base unique au centre [source : CCP, « A History of EVE Database Server Hardware »] ; chiffres de joueurs contradictoires (50 000, 65 303, 30 000 sur 230 nœuds), aucun retenu [source : Engadget, mein-mmo, blog CCP] |
| **un jeu de l'éditeur de l'app de référence** | une partie = un serveur dédié, environ 100 joueurs ; presque tout sur AWS [source : études de cas AWS] ; pic de 3,4 millions en février 2018, pannes en cascade de la base, de l'appariement et de l'authentification [source : mp1st, l'app de référence] ; « 44,7 millions » et « 50 000 instances » : blogs tiers [non vérifié] |
| **PUBG, Apex, Overwatch, Roblox, Albion, New World** | partie courte, un processus par partie (Roblox : « places » de quelques dizaines de joueurs, propriété réseau d'un objet physique confiable au client le plus proche ; Albion : clusters reliés par portails ; New World : mondes de ~2 000 joueurs) [non vérifié : de mémoire] ; résumés d'architecture d'Apex et d'Overwatch chez Edgegap [source : edgegap.com] |
| **Star Citizen** | maillage de serveurs et couche de réplication d'état séparée ; ~500 joueurs par fragment (une seule source secondaire) ; maillage statique en production fin 2024, « quasi-dynamique » partiel en 2026, subdivision dynamique non livrée [source : starcitizen.tools, lettre du président du 2026-08-27, MassivelyOP 2026-02] |
| **SpatialOS** | un monde, des « workers » avec autorité par entité ; plusieurs jeux fermés (Maverick, World's Adrift, Lazarus), licences Unity retirées en 2019 [source : PCGamesInsider, MassivelyOP, TrustedReviews, The Register] ; aucun bilan technique trouvé |
| **Hadean** | simulation répartie sur de nombreuses machines [non vérifié : de mémoire] |

[inférence] Le patron dominant est **« instance courte + plan de contrôle fort »** ; les mondes persistants massifs à autorité répartie ont un coût de mise au point disproportionné.

**Le « transactionnel » de l'app de référence (Verse, UE6) : une direction annoncée, pas un système livré.** de l'app de référence a décrit en 2024 un compilateur, AutoRTFM, qui annule les écritures mémoire d'une transaction (certains serveurs d'un jeu de l'éditeur de l'app de référence depuis la 28.10), donc des transactions à un seul fil ; la version parallèle est un objectif ultérieur [source : blog technique d'de l'app de référence, « Bringing Verse Transactional Memory Semantics to C++ »]. En juin 2026, Tim Sweeney a présenté l'app de référence (visé vers 2027) avec une mémoire transactionnelle logicielle par Verse et une version distribuée pour de grands mondes [source : GamesBeat, 4Gamer]. Aucune source technique sur un graphe de scène d'UE6 ni sur la distribution automatique des objets [non vérifié]. Pour nous [inférence] : l'idée utile, « une action est une transaction, tout ou rien », existe déjà : les **commandes appliquées à la frontière du pas** sont des transactions naturelles sur l'ECS, et notre « retour arrière » est la restauration de la photo du monde prédit. Nous ne promettons ni mémoire transactionnelle distribuée ni distribution automatique.

### 9.3 Passer d'un canal à l'autre

[inférence] **Déconnexion, nouvelle affectation, reconnexion** : le cas dominant (un jeu de l'éditeur de l'app de référence, Roblox, de mémoire [non vérifié]), robuste, avec écran de chargement. **Transfert transparent** (zones d'un monde ; Albion, Star Citizen) : A sérialise l'entité, B la crée avec la **même identité**, en **deux temps** (B confirme avant que A détruise, pour ne perdre ni dupliquer), par un **jeton de transfert** signé portant la version cible ; l'état est extrait de A (commande de sortie), porté par la sauvegarde ou directement, inséré dans B (commande d'entrée). **Groupes** : l'appariement réserve les places de tous avant de déplacer le premier. Prérequis de P1 (§13) : entité sérialisable en entier, identité réseau indépendante de la machine, autorité changeable en cours de jeu.

### 9.4 Les services autour des serveurs

Ordre d'un joueur qui se connecte [inférence] : **authentification** (jeton signé) ; **passerelle** (termine la connexion, limite le débit, route ; sans état, multipliable) ; **annuaire des canaux** (canal → serveur, charge, région, capacité, version) ; **appariement** (Open Match avec Agones en est l'exemple libre [source : AWS, guide Agones et Open Match sur EKS ; documentation Agones]) ; **orchestrateur** (Agones, ou service géré : Hathora, Edgegap, GameLift, Multiplay, Photon [non vérifié]) ; **présence et social** (Nakama offre ces briques [non vérifié]) ; **persistance** transactionnelle hors du serveur de simulation, asynchrone ; **télémétrie**.

**Leçon sourcée** : en février 2018, un jeu de l'éditeur de l'app de référence a plié sur la base, l'appariement et l'authentification, **pas sur les serveurs de jeu** [source : mp1st]. Un test de charge du moteur d'arrière-plan Pragma à un million d'utilisateurs simultanés existe comme référence [source : blog AWS for Games, « Load testing the Pragma backend… 1 million concurrent users » ; chiffres non lus].

**Règles pour tenir un million** [inférence] : canal = unité de mise à l'échelle ; passerelle sans état ; plan de contrôle partitionné par région et par joueur, qui **dégrade** (file bornée plutôt qu'écroulement) ; persistance hors du chemin du pas ; migration en deux temps ; annuaire par région, appariement par latence mesurée ; **mesure par canal** pour un coût par joueur mesuré, pas supposé ; mondes persistants massifs hors périmètre initial.

**Dimensionnement.** Aucun chiffre fiable de coût ni de joueurs par serveur n'a été sourcé, hors 100 par serveur (un jeu de l'éditeur de l'app de référence, secondaire), 500 par fragment (Star Citizen, secondaire) et 16 (Halo Reach). Calcul d'hypothèse, **pas une mesure** [inférence] : si une instance de 100 joueurs coûte un cœur à 120 Hz, un million de joueurs demande environ 10 000 cœurs, soit 100 à 300 machines de 32 à 96 cœurs plus 50 à 100 % de marge ; côté réseau, 1 000 000 × 50 kbit/s ≈ 50 Gbit/s de sortie, répartis. Le coût par instance est donc un chiffre de conception, à mesurer par `bench/serveurs-simulation`.

### 9.5 Trillion3D Server et le protocole commun

Server porte [source : DEC-137] : annuaire et passerelle, jetons de connexion et de transfert, appariement, présence, comptes, persistance (interface vers une base externe, que le moteur n'embarque pas), relais et signalisation, déploiement, orchestration, mise à l'échelle et mises à jour par vagues, observabilité de la flotte. Pour un million [inférence] : **sans état et dupliquables**, passerelle et relais ; **partagés**, annuaire et comptes, dans un magasin externe répliqué (aucune base évaluée [non vérifié]). **Desktop ne dépend jamais de Server** : un solo, un serveur d'écoute et un serveur dédié lancé à la main marchent sans lui.

**Le protocole commun** (écrit dans Desktop, crate `t3dd_wire` proposée) : petite, sans dépendance lourde, sans `unsafe`, importée par Server, jamais l'inverse ; un message lu par deux programmes vit ici, jamais copié [inférence]. Elle couvre : (1) version de protocole, plage acceptée, modules actifs, table de types ; (2) **jeton de connexion** (joueur, droits, canal, expiration, nonce, certificat à épingler), chiffré du type netcode : **Desktop vérifie, Server émet** ; (3) jeton de transfert ; (4) messages serveur de simulation ↔ orchestrateur et passerelle (enregistrement avec version et capacité, état prêt/occupé/plein/drainage, charge, ordres, accusés) ; (5) messages du canal (entrée, refus à **code stable** : plein, mauvaise version, banni, drainé ; sortie ; transfert) ; (6) **format d'état d'un joueur**, opaque pour Server, versionné, migrable (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) ; (7) traits de crochets (appariement, persistance, politique de canal), réalisation locale ici, distante dans Server ; (8) codes d'erreur, quotas, délais, corrélation, **fuzzing** de chaque décodeur ; (9) schéma commun d'événements et de métriques ; (10) **compatibilité** : on n'enlève ni ne change un champ sans monter la version, ajouts facultatifs seulement, tests contre la version précédente.

**Contradiction entre les deux recherches, résolue.** La première plaçait dans un module serveur du moteur la génération de passerelle, d'annuaire et d'appariement ; la seconde mettait d'abord ces services dans Desktop, puis les a déplacés dans Server après la décision du mainteneur. DEC-137 tranche : ils sont dans Trillion3D Server, et cette étude suit la version corrigée.

---

