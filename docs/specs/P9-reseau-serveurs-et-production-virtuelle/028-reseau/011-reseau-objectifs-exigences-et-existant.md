# réseau — 1. Objectifs (détail) ; 2. Exigences et questions ; ce qui existe déjà ; qui possède quoi ; demandes aux autres specs
Index : [réseau](010-reseau-sommaire-et-validation.md)

## 1. Objectifs et non-objectifs (détail)

### 1.1 Ce que ce design fait

| Objectif | Où |
|----------|-----|
| Une interface de transport et quatre réalisations : bouclage mémoire, QUIC natif, WebTransport, WebSocket en repli ; un simulateur de mauvais réseau dans le transport | §3.4, §3.5 (partie 012) |
| L'admission d'un joueur en étapes ordonnées, le jeton de connexion vérifié, les délais, la fermeture gracieuse, la reprise après coupure | §3.6 à §3.8 (partie 012) |
| La découverte des parties sur le réseau local et la connexion directe, sans serveur externe (DEC-168) | §3.8.1 (partie 012) |
| La réplication de l'état de l'ECS : description par la réflexion, détection par destinataire, filtres composables, confirmation des zones, priorité, budget, paliers, arrivée d'un joueur, appels distants, références et groupes | §3.10 à §3.16 (partie 013) |
| Le codage : quantification par palier, références acquittées, résidu prédit, codeur à intervalles, format du paquet, acquittements, gros états | §3.17 à §3.21 (partie 013) |
| L'horloge réseau, la réserve d'entrées, la correction par les rafales de P1, les copies distantes, les quatre modes des corps, la compensation de latence | §3.22 à §3.28 (partie 014) |
| Le serveur de simulation sans fenêtre : canaux, cycle de vie, saturation, passage en deux temps, photo périodique, spectateurs, protocole commun | §3.29 à §3.37 (partie 015) |
| La mesure : coût par entité et par connexion, octets par joueur, latence perçue, coût d'une correction | §12 (partie 016) |

### 1.2 Ce que ce design ne fait pas, et où c'est traité

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Le pas fixe, les rôles de piste, la paire locale, la photo du monde, les rafales, le registre des effets, la porte des commandes | P1 (validés) ; ce design s'en sert |
| Le rejeu par îlot de la physique, la lecture « au pas k », la porte des requêtes au pas passé (`QueryGate::run_at_step(k)`) | P5, `027-physique/015-…`, `013-…` §3.8.12 (relus) |
| Les services en ligne : annuaire, passerelle, émission des jetons, appariement, présence, comptes, relais et signalisation, orchestration, déploiement | Trillion3D Server (DEC-137) ; ce design en fixe les messages (§3.35) |
| La voix : capture, Opus, suppression de bruit | design de l'audio (T-AUD-17) ; ce design donne un flux opaque à part (§3.15.4) |
| La production du programme serveur (paquet livré) | `023-jeu-livre-au-joueur/` : cible `server` de `project.bundle.run`, déjà accordée (lot `jeu-livre-linux`) |
| L'anti-triche résident chez le client | hors du moteur (étude `004-…` §7.8) ; le moteur donne entrées datées, journaux et rejeux aux détecteurs |
| Le panneau réseau complet de l'éditeur à onglets | P8 ; ce design livre ses vues dans `t3dd_editor_tools` (§9 de la tête) |
| La réalisation console des transports et des identités de plateforme | conçue sans être mesurée (DEC-137) ; adaptateurs hors du dépôt avant l'accord de confidentialité (étude `005-…` §11) |

### 1.3 Ce que le design ne suppose pas de la machine (DEC-105, DEC-148)

- Le nombre de fils réseau, la taille des tampons de socket et la charge utile d'un datagramme se lisent
  au démarrage (`quinn::Connection::max_datagram_size`, cœurs lus par l'ordonnanceur) ; aucun défaut
  ne suppose Apple, une taille de page ou un nombre de cœurs.
- Un client sur une petite machine (deux cœurs, téléphone) a un seul fil réseau et des écrivains vides
  (un client n'écrit que ses entrées) ; un serveur sur une grosse machine répartit ses connexions sur
  plusieurs fils réseau et ses écrivains sur tous les cœurs (§3.3).

### 1.4 Les critères des deux briefs, et ce qui les montre

| Critère ou « Terminé quand » | Brief | Ce qui le montre | Lot |
|------------------------------|-------|------------------|-----|
| coût serveur par entité et par connexion, publié avec des seuils | `001-chantier-reseau.md` | `bench/reseau-serveur` ; seuils de §5 (partie 012) | `reseau-bancs` |
| bande passante par client, avec et sans compression par écart | idem | `bench/reseau-serveur`, `prep-reseau-codage` | `reseau-bancs` |
| C-7 latence perçue avec prédiction, réseau simulé | idem | `bench/latence` avec `net.conditions.*` à graine fixe | `reseau-bancs` |
| C-1, C-2, C-6, C-8, C-9 toujours mesurés | idem | C-2 par les tests d'allocation nommés ; C-9 par la couverture des réglages | tous |
| un serveur et deux clients sans fenêtre, lancés et observés par commandes | idem | `examples/p9-reseau` | `reseau-exemple` |
| joueurs par canal, canaux par processus, coût par joueur | `002-chantier-serveurs.md` | `bench/serveurs-simulation`, `prep-serveurs-contention` | `reseau-bancs` |
| passage d'un canal à l'autre : durée, perte d'état nulle | idem | `prep-serveurs-transfert`, `move_survives_cut_in_the_middle` | `reseau-serveur-transfert` |
| une commande produit le programme serveur, qui démarre sans fenêtre | idem | cible `server` de `project.bundle.run`, accordée par 023 (lot `jeu-livre-linux`) ; rôle `server` | `reseau-serveur-programme` |
| protocole avec Trillion3D Server écrit et testé des deux côtés de l'exemple | idem | `t3dd_net_wire/src/control/`, `ControlPlane` en mémoire, `examples/p9-serveurs` | `reseau-protocole-commun` |
| chiffres par joueur et par canal publiés | idem | fiches de banc : machine, commande, commit | `reseau-bancs` |

## 2. Exigences reprises des specs

Source unique des exigences : `001-etude-reference.md` §14 (EX-1 à EX-46, Q-1 à Q-25) et l'étude
`009-…` §16.17 (Q-26 à Q-30). Les réponses du mainteneur s'appliquent à la lettre : DEC-302, DEC-304,
DEC-355, DEC-358, DEC-360.

### 2.1 Exigences

| Exigence | Prise en compte | Section |
|----------|-----------------|---------|
| `EX-1` serveur seule autorité ; divergence corrigée | `Authority` et `ecs.authority.check = remote` de P1 chez le client ; correction par rafale ou par écriture datée | §3.25 |
| `EX-2` description sans parcourir un graphe d'objets | descripteurs statiques de la réflexion (`replicated`, `quantize`), lus une fois à l'inscription ; ils servent aussi la sauvegarde et l'éditeur | §3.10 |
| `EX-3` objet immobile quasi gratuit | marques de ligne de P1 contre le pas acquitté ; version par type lue d'abord | §3.11 |
| `EX-4` coût par connexion indépendant du nombre total d'objets | changements rangés par cellule une fois par envoi ; chaque connexion ne lit que ses cellules | §3.11, §3.12 |
| `EX-5` envoi parallèle, un seul point de synchronisation | phase `send` de P1 : nœuds parallèles après la publication ; un écrivain par connexion ; fil réseau à part | §5 (partie 012), §3.14 |
| `EX-6` aucune allocation dans l'envoi | tampons gardés, registres par paquet en anneaux | §6 (partie 012) |
| `EX-7` conditions par propriété et par connexion | conditions de champ déclarées dans la réflexion : `initial`, `owner_only`, `not_owner`, `predicting`, `remote_copy`, `recording`, `dynamic` (règle du jeu) | §3.10.2 |
| `EX-8` fiabilité par message ; refus, pas fermeture | valeurs en datagrammes (dernier état), structure et appels fiables en flux ordonné, appels non fiables en datagramme ; file pleine : refus compté | §3.15, §3.20 |
| `EX-9` budget par connexion, priorité croissante, bonus de perte, anti-famine | accumulateur par (connexion, entité) avec bonus quand un paquet est perdu ; plancher de cadence par palier | §3.14 |
| `EX-10` pertinence spatiale avec hystérésis, indépendante de l'échelle, double précision | filtre de cellule sur `CellKey` de P1, hystérésis en pas, distances en mètres sur des positions `f64` | §3.12 |
| `EX-11` dormance déclarée et déduite | déduite par les marques (aucune ligne changée, aucun coût) ; le jeu peut forcer `net.interest.set` | §3.11.3 |
| `EX-12` références par identité stable et générationnelle, sans balayage | `NetIdentity` ; références en attente rangées par identité attendue, résolues à l'arrivée de l'entité, jamais balayées | §3.16 |
| `EX-13` poignée sans état avant validation, réponse minimale | Retry de QUIC (RFC 9000 §8.1.2) et limite d'amplification (§8.1) ; découverte locale qui ne répond jamais plus gros que la question | §3.5, §3.8.1 |
| `EX-14` chiffrement authentifié, compression en composant | TLS 1.3 de QUIC sur tout paquet ; le codage est une couche à part du fil | §3.5, §3.19 |
| `EX-15` taille de paquet moderne, gros états sans geler | 1 200 octets ; gros états en flux à part, l'entité continue de recevoir ses écarts | §3.20 |
| `EX-16` prédiction du joueur local, simulé séparé de l'affiché, pas fixe | piste `predicting` de P1, publication séparée, décalage de correction résorbé à la sortie | §3.25 |
| `EX-17` copies simulées : comportement explicite, réglable, mesuré | `net.remote.mode` par type et par projet (`interpolate`, `latest`, `predict`) ; défaut `interpolate`, justifié par `prep-reseau-copies-distantes` | §3.26 |
| `EX-18` temps réseau partagé avec estimation d'aller-retour | `ClockSync` : aller-retour lissé (RFC 9002 §5), décalage d'horloge, avance cible | §3.22 |
| `EX-19` monde à un joueur quasi gratuit | sans module `net` : rien ; avec `net` en solo : aucun transport ouvert, aucun nœud d'envoi | §3.2 (partie 012) |
| `EX-20` réglages et commandes sans interface ; banc reproductible en ligne de commande | §9 de la tête ; bancs lancés par commande, graine fixe | §12 (partie 016) |
| `EX-21` réseau conçu dans l'ECS | aucun pont : P1 porte la forme, ce design la mécanique | §2.3 ci-dessous |
| `EX-22` identité réseau jamais réutilisée, stable, sans échange pour le niveau | `NetIdentity` 64 bits : bit de genre, compteur de session ; niveau : dérivée du `StableId` | §3.16 |
| `EX-23` autorité connaissable par machine, entité, composant | `Authority` et table de dérogations par type de P1 ; `net.replication.list` la montre | §3.10.3 |
| `EX-24` membres répliqués déclarés, aucun changement perdu par oubli | marque posée par le stockage à chaque écriture qui change une ligne (P1 §3.6) : aucun signalement à la main | §3.11 |
| `EX-25` chaque destinataire reçoit exactement ce qui a changé depuis son acquis | version acquittée par destinataire et par entité ; la sauvegarde est un destinataire comme un autre (même lecture) | §3.11 |
| `EX-26` application d'un bloc, groupes, référence non résolue qui n'empêche pas le reste | une entité par point d'application ; `ReplicationGroup` appliqué au même point ; champ en attente | §3.16 |
| `EX-27` précision qui ne baisse pas loin de l'origine ; quantification en réglage | positions codées relatives à la cellule de l'entité, cellule en `CellKey` ; pas de quantification par réglage et par palier | §3.17 |
| `EX-28` pertinence sans objets de jeu | les filtres lisent `CellKey`, `ReplicationGroup`, `Authority` et la position du monde | §3.12 |
| `EX-29` poignée sans état, paquet initial non amplifiable, adresse changée reprise | QUIC (RFC 9000 §8.1, §9) ; migration de connexion de quinn | §3.5 |
| `EX-30` admission ordonnée, raisons lisibles, acceptation asynchrone, valeurs client écrasées | `AdmissionStep` : transport, version, jeton, acceptation du jeu (asynchrone), accueil, photo, entrée ; codes stables | §3.6 |
| `EX-31` délais distincts en réglages ; fermeture gracieuse ; raison transmise | `net.connection.admission_timeout_s`, `idle_timeout_s`, `closing_timeout_s` ; message de raison ; événement | §3.7 |
| `EX-32` appel : sens, fiabilité, propriétaire, validation, vérifiés par le moteur ; refus compté | appel = commande déclarée (`play = input` vers le serveur) ou pièce jointe d'entité (vers le client) ; capacité déclarée, propriétaire par défaut | §3.15 |
| `EX-33` ordre appel / état choisi ; référence inconnue qui ne bloque pas les autres objets | ordre `after_state` (défaut), `before_state`, `any` ; attente par entité visée | §3.15, §3.16 |
| `EX-34` limite de débit et de coût des appels, allumée sur serveur dédié | `net.call.quota.*` ; allumée par défaut sur l'hôte `Server` et en `host` | §3.9 |
| `EX-35` liste des appels lisible | `net.call.list` | §9 de la tête |
| `EX-36` pertinence par zone, confirmation de première classe, refus d'une zone non accordée | le serveur accorde des cellules, le client confirme leur chargement daté, le serveur refuse le reste | §3.13 |
| `EX-37` un découpage pour partition, streaming, pertinence, sauvegarde | la cellule de partition de P6 (`CellKey` de P1) ; `net.interest.cell_size = auto` | §3.12 |
| `EX-38` état physique comme tout composant, avec pas du serveur | les composants prédits de P5 (`Placement`, `BodyMotion`, `BodyAwake`) sont `replicated` ; l'en-tête du paquet porte le pas du serveur | §3.27 |
| `EX-39` mode par corps et par projet, quatre au moins, cohérence entre corps qui interagissent | `BodyNetMode` : `none`, `interpolate`, `soft_correct`, `island_replay` ; un mode par îlot (DEC-355) | §3.27 |
| `EX-40` aucun recalage brutal silencieux ; seuils en unités du monde | chaque correction comptée, datée, mesurée ; seuils de P5 (`physics.resim.*`) en mètres | §3.25, §3.27 |
| `EX-41` synchronisation des pas sur l'horloge réseau, dilatation bornée et visible | une seule dilatation, celle de la piste (`frame.time_scale`), bornée par réglage, lue par `net.connection.get` | §3.22, §3.23 |
| `EX-42` N valeurs précédentes, compressées ; file serveur à longueur cible et vide défini | 6 commandes par envoi en écart contre l'acquitté ; réserve cible de 2 pas ; vide : l'intention précédente reste | §3.23 |
| `EX-43` reprise : identité vérifiée, durée et nombre bornés, gardé et détruit lisibles | 300 s, 16 places (DEC-355) ; identité du jeton ou secret de reprise ; `net.resume.list` | §3.8 |
| `EX-44` paquet non authentifié refusé, rejeu refusé, surcoût compté | QUIC : AEAD sur chaque paquet, doublons jetés (RFC 9000 §12.3) ; surcoût lu et compté dans le budget | §3.5, §3.19 |
| `EX-45` rejeu limité aux objets touchés, coût lisible | rejeu par îlot (P5) ; `net.prediction.status` | §3.25 |
| `EX-46` file d'entrées : cible, seuil qui redescend, vide défini, débordement | réserve adaptative de 2 pas, seuil qui monte à la famine et redescend au calme ; débordement : la table datée de P1 refuse (`play.too_early`) | §3.23 |

### 2.2 Questions

| Question | Réponse | Section |
|----------|---------|---------|
| `Q-1` sous-ensemble déclaré ou tout avec exclusions | déclaré par composant, dérogation par champ (P1 §3.13) | §3.10 |
| `Q-2` partage avec D16 du rendu et de l'éditeur | mêmes marques de ligne (P1 §3.6, §3.13) | §3.11 |
| `Q-3` un ou plusieurs mécanismes de sélection | un seul, filtres composables : cellule, distance, groupe, propriétaire (DEC-355) ; le jeu choisit la combinaison par réglage | §3.12 |
| `Q-4` granularité d'envoi ; sous-objets | l'entité ; ses composants répliqués partent ensemble ; un « sous-objet » est une entité liée par `ParentLink` ou un lien de P1, qui suit la pertinence de sa racine | §3.16 |
| `Q-5` la compression contre l'acquitté vaut-elle sa mémoire | oui, avec l'historique partagé par entité (et non par connexion) : 8 octets par (connexion, entité pertinente) | §3.18, §6 |
| `Q-6` unité de temps | le pas entier de P1 ; serveur à pas fixe (DEC-136, DEC-116) | §3.22 |
| `Q-7` un modèle de prédiction | un : retour puis resimulation de P1, par îlot pour la physique (DEC-136, DEC-330) | §3.25 |
| `Q-8` commandes gardées, file vide | 6 par envoi, réserve cible 2 (DEC-355) ; vide : l'intention précédente reste, aucune entrée synthétisée | §3.23, §3.24 |
| `Q-9` joueur durablement en retard | horloge ralentie bornée, comptée, expulsion au-delà d'un quota réglable (DEC-355) | §3.23 |
| `Q-10` monde partitionné | pertinence par clé de cellule, un seul découpage (DEC-302, DEC-304, DEC-198) | §3.12, §3.13 |
| `Q-11` transport | interface ; QUIC (`quinn`) en natif, WebTransport au web, WebSocket en repli (DEC-355) ; traversée de NAT : relais de Trillion3D Server (DEC-137) | §3.4, §3.5 |
| `Q-12` coût par classe, propriété, connexion | `net.cost.status` et panneau ; échantillonnage par champ éteint par défaut (DEC-355) | §3.14.5 |
| `Q-13` rôles dans l'entité ou dans la connexion | aucun rôle dans l'entité : `Authority` et dérogations (P1 §3.13) | §3.10.3 |
| `Q-14` limitation de débit des appels par défaut | allumée sur un serveur dédié et un hôte (EX-34) | §3.9 |
| `Q-15` format de position | entier relatif à la cellule, pas en réglage par palier, en écart contre l'acquitté (DEC-355) | §3.17 |
| `Q-16` marquage contre sondage, à quelle taille | marquage par le stockage (P1) ; mesure par `prep-reseau-ecrivains` | §3.11 |
| `Q-17` historique de versions ou repère unique | un repère par destinataire et par entité ; au-delà de l'historique gardé, état complet (P1) | §3.18 |
| `Q-18` confiance dans la visibilité déclarée | le serveur confirme chaque zone (DEC-302) | §3.13 |
| `Q-19` taille de cellule de pertinence | la cellule de partition, réglable (DEC-355) | §3.12 |
| `Q-20` qui a le droit d'appeler | capacité déclarée par appel, propriétaire par défaut, vérifiée par le moteur (DEC-355) | §3.15 |
| `Q-21` ordre appel / état | état d'abord par défaut, réglable par appel (DEC-355) | §3.15 |
| `Q-22` appel en pièce jointe ou message à part ; hors portée | pièce jointe de l'entité, dans le même lot que l'état ; hors portée : refusé et compté, sauf drapeau « hors bande » (DEC-355) | §3.15 |
| `Q-23` mode des corps | quatre modes par corps, un seul par îlot (DEC-355) | §3.27 |
| `Q-24` poignée sans état ; où lier le jeton sous QUIC | QUIC garde la sienne (Retry) ; aucun défi applicatif (DEC-355) ; le jeton est lié à l'empreinte du certificat et à l'identité du joueur, pas à l'adresse | §3.5, §3.6 |
| `Q-25` reprise : durée, corps | 300 s réglable, 16 places, identité vérifiée ; l'état revient, pas le corps (DEC-355) | §3.8 |
| `Q-26` paliers par distance | trois paliers partagés, point de vue posé par le serveur (DEC-358) | §3.14 |
| `Q-27` codeur à intervalles | oui, par type, résidu prédit (DEC-358) | §3.19 |
| `Q-28` cadence d'envoi | 60 par seconde, 120 réglable, valeur finale par banc (DEC-358) | §3.14 |
| `Q-29` ordre d'arrivée | photo initiale complète, proches d'abord, puis écarts (DEC-358) | §3.15.1 |
| `Q-30` empreintes aux clients | jamais aux clients livrés (DEC-358) | §3.25 |

### 2.2.1 Invariants de la spec : ce qui en reste

| Invariant chez Unreal (spec §8) | Ici |
|---------------------------------|-----|
| `INV-1` serveur seule autorité | gardé : un client n'envoie que des actions (§3.10.3) |
| `INV-2` paquet de 1 024 octets au plus | remplacé : 1 200 octets, borne lue du transport (§3.20.1) |
| `INV-3` au-delà de 512 fiables en attente, fermeture | remplacé : une file pleine refuse l'appel et compte ; aucune fermeture (EX-8, §3.20.4) |
| `INV-4` l'état non fiable n'est jamais renvoyé tel quel | gardé : dernier état contre la référence acquittée (§3.18) |
| `INV-5` une propriété ne part que si sa condition le permet | gardé : conditions de champ par connexion (§3.10.2) |
| `INV-6` séquence de 14 bits, historique de 256 | remplacé : numéro d'envoi à longueur variable, masque de 32 acquis réglable (§3.20) |
| `INV-7` pas de réplication pendant la réplication | sans objet : l'écrivain lit, ne rappelle aucun code de jeu |
| `INV-8` connexion fermée après 60 s de silence | remplacé : trois délais réglables (§3.7) |
| `INV-9` le client autonome peut contredire, jamais durablement | gardé : correction au pas N par rafale ou écriture datée (§3.25) |
| `INV-10` une correction par paquet au plus | remplacé : les corrections sont des comparaisons au pas N, sans message de correction ; le lissage borne ce qui se voit (§3.25) |

### 2.2.2 Cas limites de la spec : réponse à chacun

| Cas limite (spec §9) | Réponse | Section |
|----------------------|---------|---------|
| `CL-1` acteur pertinent jamais servi faute de budget | priorité accumulée et anti-famine `net.priority.starve_sends` | §3.14.2 |
| `CL-2` canal ouvert 5 s après la sortie de pertinence | sortie par hystérésis en pas et en mètres ; les appels hors portée sont refusés et comptés, sauf « hors bande » | §3.12, §3.15.2 |
| `CL-3` appel qui force une réplication immédiate | un appel est une pièce jointe de l'entité, livré avec son état, état d'abord | §3.15.2 |
| `CL-4` lot énorme qui gèle l'acteur | gros état sur un flux à part ; les écarts continuent | §3.20.4 |
| `CL-5` références non résolues balayées à chaque tick | table par identité attendue, résolue à l'arrivée, jamais balayée | §3.16 |
| `CL-6` dormance oubliée, état figé | aucune dormance à déclarer | §3.11.3 |
| `CL-7` limite de clients servis par trame, variable partagée | aucun état partagé : un écrivain par connexion, budget par connexion | §3.14.3 |
| `CL-8` appels fiables en rafale qui ferment la connexion | quotas comptés, refus ; expulsion seulement au-delà de `net.call.quota.kick_after` | §3.9 |
| `CL-9` temps serveur en retard d'un demi-aller-retour | `ClockSync` ajoute la moitié de l'aller-retour lissé | §3.22 |
| `CL-10` horloge du joueur accélérée sans rappel | une action par pas visé ; `play.too_early` au-delà de l'avance admise ; comptée | §3.9, §3.23 |
| `CL-11` coups combinés refusés en collision | sans objet : aucun coup combiné ; les actions sont datées par pas | §3.23 |
| `CL-12` correction pendant la chute | seuils de comparaison par champ ; lissage de l'affiché | §3.25 |
| `CL-13` deux systèmes qui renégocient | un seul système ; table des types négociée, refus nommé | §3.21 |
| `CL-14` dormance initiale qui retarde | sans objet | §3.11.3 |
| `CL-15` adresse inconnue, réponse minimale ; plusieurs clients derrière une adresse | QUIC distingue les connexions par identifiant, pas par adresse (RFC 9000 §5.1) | §3.5 |
| `CL-16` défi applicatif constant | aucun défi applicatif ; jeton vérifié | §3.6 |
| `CL-17` client trop lent à charger | délai d'admission réglable ; la photo est une étape suivie | §3.6, §3.7 |
| `CL-18` appel non fiable jeté en silence | refus compté, lisible par `net.call.list` | §3.15.2 |
| `CL-19` appel d'un non-propriétaire ignoré sans bruit | capacité vérifiée, refus compté | §3.15.2 |
| `CL-20` appel fiable en attente qui bloque son objet | attente par entité visée, bornée par `net.reference.wait_max_s` | §3.16 |
| `CL-21` niveau inconnu qui ferme la connexion | une cellule non accordée est refusée et comptée, jamais une fermeture | §3.13 |
| `CL-22` acteur proche dans une cellule non confirmée | avance de chargement `net.interest.load_lead_m` | §3.13 |
| `CL-23` corps qui ne converge pas, recalage brutal | rejeu par îlot ou écriture datée ; recalage compté et dit | §3.27 |
| `CL-24` dérive d'horloge de physique | une seule horloge, une seule dilatation bornée | §3.22, §3.23 |
| `CL-25` référence à un objet non chargé, chargement bloquant | la référence attend ; aucun chargement bloquant (DEC-327 : chargement en fond) | §3.16 |
| `CL-26` mensonge sur la visibilité d'un niveau | le serveur accorde et confirme chaque cellule | §3.13 |
| `CL-27` seuil de famine qui ne redescend jamais | seuil qui redescend après `net.input.reserve_calm_s` | §3.23 |
| `CL-28` paquet en clair accepté | impossible sous QUIC | §3.5 |
| `CL-29` retour en arrière de tous | rejeu de l'îlot touché ; copies distantes interpolées par défaut | §3.25, §3.26 |
| `CL-30` joueur qui revient après 300 s ou 16 sorties | même bornes, réglables, lues par `net.resume.list` ; au-delà, joueur neuf et raison dite | §3.8 |

### 2.2.3 Coûts relevés par la spec (§10) et ce qu'ils deviennent

| Coût chez Unreal | Ici |
|------------------|-----|
| parcours des acteurs actifs à chaque trame | une lecture de version par type répliqué ; rien par entité immobile |
| pertinence, priorité, tri par connexion | seaux par cellule ; tri partiel des `top_k` ; tâches parallèles |
| comparaison des propriétés | aucune : marques de ligne |
| sérialisation par objet et par connexion | quantification une fois par palier ; seul le codage du résidu est par connexion |
| tout sur le fil de jeu | fil réseau à part ; écrivains en tâches |
| références non résolues parcourues | table par identité attendue |
| rejeu de tous les objets prédits | rejeu par îlot |
| historiques d'entrées redondants | 6 actions par datagramme, codées contre la précédente |
| chiffrement par paquet, 28 octets | celui de QUIC, compté dans le budget, mesuré |
| voix relayée dans le budget de jeu | flux à part, hors du budget d'état |

### 2.3 Ce que les briefs et les autres designs demandent ici

| Demande | Source | Prise en compte |
|---------|--------|-----------------|
| D12, D2, D16, D4, D1 visés | brief `001-chantier-reseau.md` | §7 de la tête |
| `entity.search` par `net_id` | brief, « Promesses reçues de P1 » | `net.entity.get {net_id}` (§9 de la tête) : une recherche par identité réseau, dans le domaine du module qui pose l'identité ; `entity.*` n'est pas changé |
| chargement daté au même pas, pour un joueur qui rejoint | DEC-169, brief | la photo d'arrivée et les cellules chargées par lot `BatchOrigin::Cell` de P1 (§3.13, §3.15.1) |
| deux ordinateurs sans serveur externe | DEC-168 | rôle `host`, découverte locale, connexion directe par adresse (§3.8.1) |
| un serveur et deux clients sans fenêtre | brief, exemple `examples/p9-reseau` | lot `reseau-exemple` (partie 016) |
| plusieurs serveurs, clients, passage d'un canal à l'autre | brief des serveurs, exemple | lot `reseau-exemple` (partie 016) |
| ce que P9 branche sur les points d'accroche de P1 | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 (« Ce qui reste à P9 ») ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 ; `commandes.md` §3.16 | table du §2.4 ci-dessous |
| ce que la physique attend du réseau | `027-…/015-…` §3.12.9 | §3.27 (partie 014) |
| quinn sans `platform-verifier` (CDLA) | brief, `Cargo.toml` | options coupées ; `wtransport` plutôt que `web-transport-quinn` (§10, partie 016) |
| `quinn-proto` ≥ 0.11.18 | étude `009-…` §16.9 (RUSTSEC-2026-0340, -0342, -0343) | version minimale écrite dans `deny.toml` par le lot `reseau-transport-quic` |

### 2.4 Ce qui existe déjà et que ce design réutilise

Aucune ligne ci-dessous n'est refaite ici : ce design s'en sert, tel que le design validé l'écrit.

| Ce qui existe | Où | Ce que ce design en fait |
|---------------|-----|---------------------------|
| rôles de piste `authority`, `mirror`, `predicting`, `view` ; groupe de pistes | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 (`002-boucle-d-image/006-…`) | un client distant est une piste `predicting` ; le serveur, une piste `authority` par canal |
| pas rejouable sans effet au-dehors, effets à clé et registre des effets | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 | les événements de présentation reçus passent par le même registre : une clé déjà jouée ne rejoue rien |
| rafales de resimulation, troisième graphe, budget, étalement | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 | la correction d'un client déclenche une rafale depuis le pas reçu |
| phase `send` réservée, sans nœud en P1 | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 | les nœuds d'envoi de ce design y prennent place |
| crochets `TrackHook`, `BoundaryHook`, `StepVariant`, `SettingsFanout` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, `frame-L2`, `frame-L3` | la correction (`TrackHook`), l'envoi des entrées (`BoundaryHook`), les réglages imposés par le serveur (`SettingsFanout`) |
| canal de publication du décalage de correction, fondu `frame.late.blend_ticks` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 (« Ce qui n'est pas ici ») | le lissage d'une correction |
| `frame.time_scale` qui règle l'heure de départ des pas | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, §3.3 | la dilatation de l'horloge du client |
| `replicated`, dérogation par champ, nom de réglage de quantification par champ | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13 | la description du fil |
| marques de ligne versionnées, version par type, par colonne, par bloc | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6 | la détection par destinataire |
| `Authority { owner: MachineId }`, `ReplicationGroup`, `Predicted`, `ecs.authority.check` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13, §3.17.1 ; `crates/t3dd_ecs/src/identity/mod.rs` | autorité, groupes, entités prédites |
| `predicted`, photo, retour, portée `marked`, cimetière, photo complète | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 | prédiction ; photo d'arrivée ; photo périodique du serveur |
| lecture « au pas k » du monde, un seul historique | DEC-345, avancée en P5 (`027-…/010-…`) | comparaison d'un état reçu au pas N ; compensation de latence |
| empreintes par composant, rangées par identité | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1 | désynchronisation entre serveur, bots et tests |
| `WorldSeed`, `Random` sans état | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1 | foules ambiantes par graine ; aucune graine à envoyer en plus |
| `World::extract`, `CreationBatch`, colonnes détachées | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 (T-ECS-8) | passage en deux temps entre canaux |
| `CellKey`, `BatchOrigin::Cell`, chargement daté d'une cellule | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22 (`010-…`), `crates/t3dd_ecs/src/identity/cell_key.rs` | pertinence par cellule ; zones accordées puis confirmées |
| liens entre entités, `entity_ref`, liste inverse | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.18 | références répliquées par `NetIdentity` |
| estampille `PlayStamp` : `player`, `source`, `seq`, `target`, `origin`, `sub_step` | `commandes.md` §3.16 | les entrées réseau ; `origin = network` produit ici ; `sub_step` rempli |
| porte unique, contrôles de l'étape (a′), table des actions datées, fenêtre des doublons, quotas par pas | `commandes.md` §3.16 | la réserve d'entrées du serveur est cette table ; aucun second chemin |
| `PlayLog` des actions d'une piste qui prédit | `commandes.md` §3.16, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 | les actions rejouées par une rafale |
| rôles du programme `host`, `join`, `server`, `scripted_player` ; hôte `Server` ; contrôle du graphe des crates serveur | `core.md` §3.12 (`001-…/009-…`) | le programme serveur ; les bots |
| `SpscRing`, `BoundedQueue`, `SequencedRing`, `FrameBuffer` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | files entre le fil réseau et la boucle ; tampons gardés |
| `t3dd_math` (positions `f64`, `CellKey` en `f64`), `ContentHash` | socle | quantification ; empreintes des modèles |
| `choose_replayed_islands`, corps suivis, `physics.resim.*`, seuils en mètres | `027-…/015-…` §3.12.4, §3.12.5 | corrections des corps |
| `QueryGate::run_at_step(k)` : candidats, poses du pas k par la vue « au pas k », test fin, tri canonique | `027-…/013-…` §3.8.12 | compensation de latence en lecture seule |
| sauvegarde des seuls champs `saved`, photo de l'autorité | DEC-352, `029-…/011-…` | reprise d'un joueur ; photo périodique |
| intentions datées, aucune clé de prédiction | `029-…/012-…` (T-JEU-11, T-NON-50) | l'intention précédente reste quand une entrée manque |
| `project.bundle.run` et sa cible `server` (accordée), droits `network.server` | `023-…/027-…`, `023-…/031-…` (lot `jeu-livre-linux`), `029-…` (droits Apple) | le programme serveur est la cible `server` |
| `tokio` épinglé sans options, `quinn` sans options | `Cargo.toml` | un fil réseau `current_thread` ; quinn options choisies (§10) |
| `hyper` (serveur HTTP/1) | `Cargo.toml` (P1, outil) | non pris : WebTransport passe par HTTP/3 de `wtransport` |

### 2.5 Qui possède quoi

| Donnée ou décision | Propriétaire | Ce design |
|--------------------|--------------|-----------|
| le pas, sa cadence, le rôle d'une piste, les rafales | `t3dd_frame` (P1) | appelle, ne possède pas |
| les marques, la photo, le retour, l'autorité dans le monde | `t3dd_ecs` (P1) | lit ; ajoute `NetIdentity` et `BatchOrigin::Replica` (lignes partagées, §2.6) |
| l'estampille, la porte, la table des actions datées | `t3dd_command` (P1) | produit l'origine `network`, remplit `sub_step`, pose `late_policy = drop` pour `network` |
| le rejeu par îlot, les seuils de correction des corps | `t3dd_physics_replay` (P5) | appelle `choose_replayed_islands` |
| le format du fil, le codeur, le jeton (vérification), les messages de contrôle, la table des types | `t3dd_net_wire` | possède |
| l'interface de transport, le bouclage, le simulateur, les connexions, l'admission, la reprise, l'horloge réseau, la réserve d'entrées, la découverte | `t3dd_net` (module `net`) | possède |
| QUIC natif et WebTransport | `t3dd_net_quic` | possède |
| WebSocket en repli | `t3dd_net_websocket` | possède |
| transport du navigateur | `t3dd_net_browser` | possède |
| description du fil, détection par destinataire, filtres, priorité, paliers, écrivains, lecteurs, appels, prédiction, copies distantes, modes des corps, compensation de latence | `t3dd_replication` | possède |
| canaux, cycle de vie, passage, photo périodique, spectateurs, client du plan de contrôle | `t3dd_server` (module `server`) | possède |
| émission des jetons, certificats de 14 jours, annuaire, relais, appariement, orchestration | Trillion3D Server (DEC-137) | n'en écrit que les messages |
| le panneau de l'éditeur | `t3dd_editor_tools` (`src/net/`) | possède ses fichiers |

### 2.6 Demandes aux autres specs

Chaque demande se règle par une précision du texte du design visé, sur la branche du lot qui en a
besoin ; aucune promesse n'est retirée (DEC-264). La colonne dit le lot de ce design qui la porte.

| Design visé | Demande | Pourquoi | Lot |
|-------------|---------|----------|-----|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (P1) | le type `NetIdentity` (64 bits) dans `identity`, à côté de `Authority` : P1 dit « posé par P9 » et ses empreintes le lisent « s'il existe » ; `t3dd_ecs` ne peut pas dépendre de `t3dd_replication` | un type lu par le monde vit dans le monde | `reseau-identite` |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (P1) | une quatrième origine de lot, `BatchOrigin::Replica { peer: MachineId }` : ne monte pas le plancher, ne suit que les entités `Predicted` | un état reçu appliqué par `Service` monterait le plancher à chaque paquet et interdirait toute correction | `reseau-lecture` |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1) | au nœud 1, étape (e), le lot reçu d'un pair arrive par la file datée comme une suite interne, sous le budget de la frontière, comme les paquets de projection ; aucun nouvel étage | une seule entrée d'état au monde | `reseau-lecture` |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (P1) | `command.play.late_policy` prend la valeur `drop` pour l'origine `network` (P1 la réserve à P9) ; `sub_step` rempli ; état `predicted` puis `confirmed` de l'enveloppe | brevet US 10,773,168 ; ordre sous le pas | `reseau-horloge-et-entrees` |
| `027-physique` (P5, relue) | le texte de Q-23 (« un seul mode ») suit DEC-355 : quatre modes par corps, un par îlot, choisis par P9 ; la physique garde `choose_replayed_islands` et les corps suivis | DEC-355 est postérieure à la relecture | `reseau-corps` |
| `023-jeu-livre-au-joueur` (P7) | — | **déjà accordé** par 023 : cible `server` de `project.bundle.run`, étape `verify` qui rejoue le contrôle du graphe des crates serveur (`023-…/026-…` ligne `028-reseau`, `027-…` « La cible `server` », lot `jeu-livre-linux`) ; ce design s'en sert | — (renvoi) |
| `017-chargement` (P4) | — | **déjà répondu** par 017 : `rustls-platform-verifier` est hérité sous `cfg(not(target_arch = "wasm32"))`, `webpki-root-certs` n'est jamais tiré (`017-…/015-…`, ligne « 028 (réseau) » ; `007-…`, ligne `rustls-platform-verifier`) | — (renvoi) |
| export web (P8) | la réalisation du navigateur se branche sur `t3dd_net_browser` ; chemin 1 : demande à Trillion3D de parler le format de `t3dd_net_wire` | T-WEB-18 | `reseau-transport-navigateur` |
| éditeur (P8) | le panneau à onglets reprend les vues de `t3dd_editor_tools/src/net/` | DEC-063 | `reseau-editeur` |
| audio (P6) | la voix passe par le flux opaque `voice` de la connexion, hors du budget d'état | T-AUD-17 | — |
| Trillion3D Server | émet les jetons (format §3.6), les certificats de 14 jours, le jeton de transfert ; tient le relais | DEC-137 | `reseau-protocole-commun` |
