# Étude : le multijoueur par défaut, du réseau de jeu aux serveurs à grande échelle — partie 3/3
Index : [etude-multijoueur.md](002-etudes-etude-multijoueur.md)

## 10. Pair à pair : ce qu'il permet ou non

La question du mainteneur : deux jeux doivent communiquer, « sauf techniques modernes pour s'en passer, mais j'y crois pas ». **Il a raison, avec une nuance.**

Mots. Un **NAT** est la boîte (le routeur domestique) qui partage une adresse publique entre plusieurs machines et bloque les connexions entrantes. Le **perçage de trous** fait envoyer un paquet aux deux pairs en même temps pour que chaque NAT ouvre un passage. **STUN** dit à une machine son adresse publique ; **TURN** **relaie** le trafic quand le perçage échoue ; **ICE** essaie tout dans l'ordre (RFC 8445, 8489, 8656, numéros de mémoire [non vérifié]).

| Technique | Ce qu'elle élimine | Ce qu'elle exige encore |
|---|---|---|
| **WebRTC pair à pair** | le serveur de jeu | un serveur de signalisation, STUN, TURN |
| **QUIC avec perçage** (iroh) | le serveur de jeu | un relais (découverte d'adresse, repli) |
| **Relais de plateforme** (Steam, l'app de référence) | votre relais | la plateforme et son SDK propriétaire |
| **Réseau local** | tout serveur | être sur le même réseau |
| **Aucun serveur** | - | impossible hors réseau local |

**Pourquoi « impossible ».** Deux machines derrière deux routeurs domestiques ne peuvent ni **se trouver** ni **s'ouvrir un passage** sans un troisième point connu des deux : un **annuaire ou service de signalisation** et, si le perçage échoue, un **relais** [source : cohérent avec ICE et avec iroh, « direct d'abord, relais en repli »].

- **matchbox_socket** (WebRTC) a besoin d'un serveur de signalisation ; celui de démonstration public est hors ligne : même « sans serveur », le projet a dû héberger un service [source : README GGRS].
- **iroh** : direct avec perçage, sinon relais ; le code du relais (`iroh-relay`) est celui que l'éditeur fait tourner et que chacun peut faire tourner ; MIT OR Apache-2.0 [source : README iroh]. Meilleure base **Rust, QUIC, sans verrou propriétaire** ; reste à contrôler ses dépendances, leurs licences et l'adéquation de son relais et de ses jetons à un jeu [non vérifié].
- **Steam Datagram Relay** : réservé aux partenaires Steam avec le SDK Steamworks ; la version libre de `GameNetworkingSockets` n'accède pas au réseau de relais [source : `https://partner.steamgames.com/doc/features/multiplayer/steamdatagramrelay`] ; enfermement fort [inférence]. **les services en ligne de l'éditeur de l'app de référence** : service gratuit avec relais et lobbies ; conditions et licence du SDK non vérifiées [non vérifié].
- Le **taux de réussite du perçage** (on cite « 80 à 90 % ») n'a pas de source sérieuse : à ne pas écrire avant mesure [non vérifié].

**Autorité en pair à pair** [inférence]. Sans serveur qui fait foi, **personne n'arbitre**. (a) Tout le monde simule tout et compare des empreintes (modèle GGRS, déterministe) : on détecte la désynchronisation, **pas qui a triché**. (b) Un pair est l'hôte : c'est un serveur d'écoute, où l'hôte peut tricher et **où sa fuite tue la partie**.

**Migration d'hôte** (un autre joueur reprend). Halo la faisait [source : Edgegap, « Halo: Reach netcode host migration »]. Elle demande un état complet reconstructible chez un client et une élection sûre. **Contradiction entre les deux recherches, résolue** : la première y voit un argument pour DEC-136 (possible par construction si l'état est sérialisable), la seconde la classe « probablement jamais » parce que beaucoup de jeux l'ont abandonnée (non sourcé [non vérifié]). Les deux se concilient : la sérialisabilité de l'état la **rend possible** (utile de toute façon à la reconnexion et au transfert), mais ce n'est **ni un objectif de P9 ni la base** ; option tardive.

**GTA Online** [source faible : agrégateurs et commentaires, Rockstar n'a rien publié] : sessions de 30 joueurs, un **hôte de session** élu fait autorité de fait sur les événements partagés, tandis que les serveurs de Rockstar gèrent identité, progression, persistance et appariement ; migrations d'hôte rapportées comme sources de saccades et de pertes de progression ; les articles sur GTA VI viennent de fuites : **non fiables** [non vérifié]. Leçon [inférence] : le pair à pair à hôte joueur est bon marché mais ne passe pas à l'échelle de la confiance.

**Conclusion** [inférence]. (1) Un **serveur de jeu** n'est pas obligatoire : un joueur peut héberger. (2) Un **service d'annuaire, de signalisation et de relais est inévitable** dès qu'on veut jouer sur Internet sans faire ouvrir de ports ; il ne porte aucune logique de jeu, ne voit pas le contenu (chiffré de bout en bout) et coûte peu, sauf quand il relaie. (3) Le **serveur qui fait foi** est le seul moyen fiable contre la triche ; DEC-136 est cohérent. (4) Une **plateforme tierce** peut tenir lieu de service mais reste un greffon optionnel : le moteur n'en dépend jamais.

**Ce que le moteur fournit** : le serveur d'écoute dans chaque jeu (même binaire) et un **petit service ouvert d'annuaire, de signalisation et de relais en Rust** (MIT ou Apache-2.0) : enregistrer une partie (code court), la lister, remettre des jetons signés, aider au perçage, relayer en dernier recours. Base : `iroh-relay` si sa chaîne passe `cargo deny`, sinon un service à nous sur quinn. Selon DEC-137 il va dans **Trillion3D Server** ; chaque jeu peut l'héberger (un binaire statique) ou utiliser un service que le mainteneur opère. C'est ce qui permet la taille « dans le jeu » : un ami s'y connecte, **par un relais si besoin**.

---

## 11. Plateformes et jeu croisé, consoles sous accord de confidentialité

**Cas d'école, « un GTA ou un Call of Duty ».** Warzone : serveurs **dédiés**, 150 joueurs, parfois ramenés à 140 ou 100 ; les serveurs ont plié quand des dizaines d'adversaires contrôlés par l'ordinateur s'y sont ajoutés ; cadence d'environ 20 Hz (22 selon une source), bien sous les 60 à 128 Hz des petites cartes [source : presse, PC Gamer, TechRadar, GameRanx, Pong ; qualité moyenne]. Anti-triche Ricochet annoncé actif ; détail (pilote noyau et analyse serveur) non confirmé [non vérifié]. [inférence] D'une génération à l'autre : de l'hôte-joueur aux serveurs dédiés, de 16-30 à 100-150 joueurs (donc cadence d'envoi plus basse et pertinence stricte), d'un anti-triche client à client plus serveur, de comptes séparés à des comptes unifiés. Pour nous : cadence de **simulation** (120 Hz) et cadence **d'envoi** (20 à 60 Hz par exemple) sont deux réglages par mode de jeu ; les joueurs contrôlés par l'ordinateur ont un **budget de coût serveur** propre, à mesurer.

**Jeu croisé.**

- **Identité.** Chaque plateforme (PlayStation Network, Xbox, Steam, boutique PC) a ses comptes ; le jeu crée un **compte propre** et y **lie** les comptes de plateforme ; Microsoft impose une authentification sécurisée à la liaison (XR-013) [source : Microsoft Learn].
- **Communication entre réseaux** : Microsoft impose de la restreindre selon les réglages de sécurité du compte (XR-015, XR-045) et encadre l'usage des données (XR-007) ; les jeux PC qui utilisent les services Xbox sont certifiés pour ces fonctions [source : Microsoft Learn]. Sony propose la liaison de compte PlayStation Network dans ses jeux PC sur Steam [source : TweakTown] ; ses règles de certification n'ont pas été trouvées [non vérifié].
- **Amis, invitations, présence** : chaque plateforme veut les siens ; le jeu accepte une invitation de plateforme et publie sa présence [non vérifié : exigence habituelle]. Autres exigences probables : abonnement payant en ligne sur console, contrôle parental, blocage et signalement, perte de connexion, interdiction de contourner la plateforme [non vérifié, à vérifier plateforme par plateforme].
- **Les kits de développement consoles sont sous accord de confidentialité** [non vérifié : pratique connue, aucune source ouverte]. **Aucune ligne qui en dépend n'entre dans le dépôt avant l'accord**, leur documentation ne se recopie pas ; un emplacement privé ignoré par git est prévu pour ces adaptateurs ; tout s'écrit « conçu sans être mesuré », comme Vulkan, D3D12, DLSS, Reflex, DirectStorage et io_uring.

**Ce qu'on peut préparer sans les kits** [inférence] : une **couche d'identité** (identifiant du projet, comptes de plateforme liés en type et identifiant opaque, interface de fournisseur : connexion, amis, invitations, présence, succès, achats, permissions) avec réalisations « local » et PC ; une **couche de permissions** (« peut-il parler à ce joueur d'une autre plateforme ? ») décidée par le serveur ; un protocole indépendant de la plateforme, avec **relais** plutôt que pair à pair ; le chemin **invitation → canal** ; un **anti-triche à deux étages** (côté serveur dans le moteur ; côté client dépendant de la plateforme : le système sur console, un produit tiers sur PC). **Ce qui exige les kits** : connexions, amis, invitations, présence et succès réels de chaque console ; relais des plateformes ; cycle de vie imposé (veille, suspension) ; certification ; boutiques ; abonnements.

Un million de joueurs sur PC et consoles est surtout un problème de **plan de contrôle, de comptes et de certification**, pas de simulation [inférence]. Les interfaces d'identité et de permissions et le protocole sont dans Desktop (P9) ; les comptes et la présence réels, dans Server.

---

## 12. Tests et preuves

[inférence] sauf mention.

- **Détection de désynchronisation** par empreinte par composant déclaré (§6).
- **Transport simulé à graine fixe** et **horloge simulée** : une panne se rejoue exactement ; un bug
  réseau devient un test qu'on rejoue. Sans transport simulé, la prédiction ne se teste pas en CI.
- **Fuzzing** (génération aléatoire d'entrées hostiles) du décodage des paquets, avec `cargo-fuzz`
  (libFuzzer) ou `proptest` : chaque décodeur est une fonction **pure** `octets → Résultat`, sans panique ni
  allocation non bornée ; règle proposée : **aucun décodeur réseau sans cible de fuzz** ; entrées
  corrompues, tronquées, énormes, dans le désordre ; cibles particulières : le décodage de la table de types
  négociée et des messages d'état complet.
- **Test d'invariance** : 1, 2 et 8 workers donnent la même empreinte ; et **le solo et le serveur donnent
  la même empreinte à entrées égales**.
- **Test de longue durée** (« soak ») : un serveur et une centaine de bots pendant des heures, avec le
  simulateur de conditions ; on surveille la mémoire (aucune croissance), le temps de pas (pas de dérive),
  les désynchronisations (zéro), les fuites de connexions. Il faut le client sans rendu.
- **Zéro allocation** dans la boucle de prédiction (règle du dépôt), tampons préalloués, prouvé par test.
- **Bancs** : ceux de P9 (`bench/reseau-serveur`, `bench/latence`), complétés par le coût du retour en
  arrière (temps de resimulation par pas rejoué, mémoire de l'anneau, à 12 et 24 pas), et ceux de P9
  (`bench/serveurs-simulation` : joueurs par canal, canaux par processus, coût par joueur, passage d'un
  canal à l'autre sans perte d'état). Tout chiffre publié vient d'un banc, avec machine, commande et
  commit ; ceux de cette étude sont des hypothèses.
- **Contrôles de CI** : graphe de crates du serveur sans rendu ; image du serveur construite ;
  compatibilité du protocole avec la version précédente ; `cargo deny` sur toute la chaîne réseau.

---

## 13. Ce que les designs de P1 doivent prévoir, design par design

Tout ce qui suit est une **inférence**. Les deux recherches n'ont relu que par extraits `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§2, §3.13, §3.14), `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` (§3.5.2, §3.8.3), et par mots-clés les autres : chaque point est à confronter au design, certains sont peut-être déjà couverts [non vérifié].

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.** Le bouclage local, l'autorité, la photo du monde et les commandes datées sont du **socle**, seul `t3dd_net` est un module optionnel (DEC-101) ; rôle de lancement (`solo`, `listen`, `dedicated`, `client`, `bot`) dans les profils d'hôte ; `math.deterministic` : écrire ce qu'il garantit (`libm`, pas de FMA implicite, NaN canonisés) et ce qu'il ne garantit pas (l'ordre d'une réduction parallèle) ; mode sans tête (sans rendu, fenêtre, audio ni GPU) ; journal et télémétrie sans fenêtre ; arrêt propre (`core.shutdown`) ; rien d'unique ni de global (plusieurs mondes par processus).

**`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`.** Enveloppe d'une commande de jeu (§3.5.2, où `applied_at_tick` et `track` existent) : `target_tick` (pas visé), `player` (**posé par la porte**, jamais par l'appelant), `seq` (anti-rejeu), `origin` (`local`, `network`, `bot`, `replay`), `confirmed`, option de décalage sous-pas, **même en solo**. Classer les commandes : *simulation* (rejouable), *hors simulation* (éditeur, administration), *client seul* ; seules les premières traversent le réseau, par **liste blanche**, chacune avec droit et limite de débit déclarés. Même porte à l'arrivée (schéma, bornes, droits, quota) ; réponse à **code stable**. Idempotence par (joueur, séquence). Une commande prédite puis refusée est défaite par le retour en arrière du monde, **pas** par `history.undo` (§3.7). Le journal enregistre aussi `player` et `target_tick` ; identifiant stable de commande par type ; espaces `server.*` et `session.*`.

**`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`.** Travaux réseau **hors de la frame**, file bornée sans verrou entre le thread de transport et la boucle, avec réveil (comme `OutboundWaker` de `t3dd_link`) ; tâche par destinataire pour « quoi envoyer à qui » (D2) ; ordre indépendant du nombre de workers pour tout système déterministe ; classe d'urgence pour le retour en arrière (`Frame` / `Urgent`).

**`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`.** Photo et restauration du monde prédit (du type `checkpoint_begin`, `checkpoint_end`, `restore(tick)`, `discard_before(tick)`), drapeau `rollback`, anneau préalloué réglable (`net.rollback.window_ticks`), coût proportionnel aux lignes marquées, sans allocation, **banc dédié** ; anneau d'historique de positions et lecture « à l'instant T » ; trois modes par composant ; fenêtre du journal de structure au moins égale à celle du retour, handles détruits non réutilisés dans la fenêtre, journal de structure défaisable ; **application d'un pas tout ou rien** décrite comme une transaction ; crochet de refus d'écriture hors autorité (table `Authority`, sans coût s'il n'y a qu'une machine) ; identifiants **provisoires** pour entités prédites, identité allouée par le serveur pour les entités créées en jeu ; `fingerprint(filter)` à hachage stable entre machines ; ordre d'itération défini, test 1, 2 et 8 workers, **générateur aléatoire dans le monde** ; entité sérialisable en entier ; coût de la marque de changement mesuré sous resimulation.

**`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.** Un pas de simulation **appelable en rafale** et sans effet extérieur (audio, rendu, entrées-sorties), tout effet extérieur différé et marqué par pas (un son rejoué 12 fois est un bug classique) ; pas absolu monotone, `TickIndex` existant, plus correspondance pas client / pas serveur ; jamais d'horloge murale dans la simulation ; solo = deux pistes locales, retard nul réglable ; nœud « reprise » qui restaure au pas N puis réarme n fois le graphe, avec budget de frame, profondeur maximale et saut vers l'état serveur au-delà ; horloge ajustable de quelques pour cent ; tampon d'entrées par joueur ; `frame.role` ; périmètre du « rejeu exact » (même binaire, même plateforme) ; interpolation d'affichage à la sortie ; mesures `frame.*` (durée d'un pas, retard de pas).

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`.** Espace `net.*` déclaré dès maintenant : `net.role`, `net.rollback.window_ticks`, `net.input.delay_ticks`, `net.send.rate_hz` (cadence d'envoi distincte de celle de simulation), `net.bandwidth.budget_bps`, `net.simulate.latency_ms / jitter_ms / loss_pct / seed`, `net.rate_limit.*`, `net.interest.*`, `net.quantize.*`, `net.sync.check_every_ticks`, plus profondeur de retour, budget de resimulation, seuil et durée du lissage, tampon d'entrées, plafond d'entrées par seconde, fenêtre de rembobinage, entrées redondantes, taille de paquet, délai de grâce, graine déterministe. Trois classes : **`server_authoritative`** (imposé par le serveur, recopié à la connexion), **`must_match`** (identique partout, comparé à la connexion, sinon refus), **`secret`** (ni journal ni export).

**`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`.** Identités du niveau dérivées du `StableId`, identiques sans échange ; modèles (prefabs) dont l'écart sert de **baseline réseau** ; chargement identique chez client et serveur, version ou empreinte de scène vérifiée à la connexion ; cellules et zones comme données ; **une seule écriture d'état complet** pour la sauvegarde, le client qui arrive et le transfert, en flux sans bloquer la frame ; hors scène : état de prédiction et identifiants provisoires.

---

## 14. Ce qui revient au réseau (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`), aux serveurs (`serveurs.md`) et à Trillion3D Server

**Réseau** (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`, `t3dd_net`, `t3dd_replication`) [inférence] : l'interface de transport et ses **quatre réalisations** (bouclage, QUIC natif par quinn options coupées, WebTransport, WebSocket) ; canaux, paquets d'environ 1200 octets, budget, priorité, écart, quantification ; **vérification** des jetons, limite d'amplification, plafonds de connexions ; négociation de version ; prédiction, réconciliation et retour en arrière sur la photo de P1 ; synchronisation du temps ; simulateur de conditions et empreintes (`net.desync`) ; bancs (coût par connexion et par entité, bande passante avec et sans écart, retour en arrière) ; **`cargo deny` sur toute la chaîne avant de figer le transport** ; `examples/p9-reseau` (un serveur, deux clients sans fenêtre, un client web si l'export le permet).

**Serveurs** (`serveurs.md` avec `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`) [source : brief ; détail : inférence] : le programme serveur de simulation (profil sans rendu, rôle `dedicated`, démarrage, arrêt, mise à jour, surveillance) ; le canal (capacité, canaux par processus et par machine, coût par joueur, cycle de vie, drainage) ; passage d'un canal à l'autre, reconnexion, spectateurs, rejeux ; le **protocole commun** (§9.5) ; la sécurité (§7.8) ; l'identité et le lien aux comptes de plateforme par interfaces (§11) ; client sans rendu, tests de charge et d'endurance, test local avec mauvais réseau ; ce qu'il faut au moins comme infrastructure et ce que le pair à pair permet (§10) ; `bench/serveurs-simulation`, `examples/p9b-serveurs`.

**Autres chantiers de Desktop** : **P5** (état de la physique sauvable, Jolt, déterminisme) ; **P6** (intérêt par zones, transferts entre serveurs de zones) ; **P7** (interface de jeu : autorité, droits, prédiction invisible, jamais de test « en réseau ou non ») ; **P8** (serveur local et « jouer à deux » depuis l'éditeur, panneau réseau, client web vers serveur natif).

**Trillion3D Server** [source : DEC-137 ; détail : inférence] : annuaire et passerelle, jetons de connexion et de transfert, appariement, présence, comptes, persistance, relais et signalisation, déploiement, orchestration, mises à jour par vagues, observabilité de la flotte, module qui **génère** la base de services, réalisations des interfaces de plateforme, commandes de flotte ; deux faces par service. Il importe `t3dd_wire`.

---

## 15. Ce qui n'est pas vérifié

- **Licences de toute la chaîne** de dépendances (ni `cargo deny` ni cargo n'étaient permis). **À contrôler avec `cargo deny`** : quinn sans options par défaut, rustls, `ring`, wtransport, iroh et `iroh-relay`, s2n-quic, str0m, `fixed`, `libm`, le runtime asynchrone (tokio ou smol). La dépendance de quinn sous CDLA n'a pas été identifiée.
- **Présentations GDC** (Overwatch 2017, Halo Reach 2011, Rocket League 2018, déterminisme inter-plateformes 2024) : payantes ou fermées ; résumés tiers ou mémoire. Tous les chiffres d'Overwatch et de Halo viennent de ces résumés. Mémoire aussi : 120 Hz et resimulation de Rocket League, fenêtre de 200 ms de Valve, « 7 à 8 images » du rollback ; sub-tick de CS2 : presse seulement ; chiffres finaux de compression de Gaffer : non relus.
- **Autres moteurs et services** : SpacetimeDB, Hadean, Roblox, Albion, New World, Nakama, Hathora, Photon : mémoire, aucun chiffre sourcé ; SpatialOS : presse seulement ; Star Citizen : 500 joueurs par fragment d'une seule source secondaire ; **UE6** : aucune source technique ; l'app de référence (« Network Prediction », « Mover », physique réseau) : à confirmer par `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/001-etude-reference.md`.
- **Grande échelle** : aucun chiffre fiable de coût ni de joueurs par serveur ; chiffres EVE contradictoires ; un jeu de l'éditeur de l'app de référence hors pic de 3,4 millions : non vérifié ; test Pragma non lu.
- **GTA Online et Warzone** : aucune source officielle ; cadence de 20 Hz et tailles de lobby de presse ; Ricochet, règles de certification de Sony, exigences console et accord de confidentialité : non vérifiés.
- **Réseau** : taux de réussite du perçage de NAT ; numéros de RFC (8445, 8489, 8656, 8899, 9221) et paragraphes de la RFC 9000 cités de mémoire ; fenêtre de rejeu de netcode, API de GGRS, structures de lightyear ; conditions des services en ligne de l'éditeur de l'app de référence, licence du SDK Steamworks ; état de la migration d'hôte dans l'industrie ; si Jolt expose assez d'état pour un retour en arrière.
- **Chiffres de calcul** (coût par pas à 120 Hz, anneau, dimensionnement à un million) : des hypothèses, pas des mesures.
- **Designs de P1, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md` et `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/001-etude-reference.md`** : relus par extraits ou mots-clés ; certaines exigences du §13 sont peut-être déjà couvertes.
