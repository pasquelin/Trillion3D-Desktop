# chargement — 3.36 à 3.42 : le contenu téléchargé (option `io-download`)
Index : [chargement](007-chargement-sommaire-et-validation.md)

DEC-327 : « le contenu téléchargé pendant le jeu entre complet dans P4 : cache disque, installation
d'avance, lecture par bloc avec priorité et annulation ». **Garde** : T-NON-71 et DEC-214 demandent que le
conseil en brevets lise la demande US 2024/0335746 et le brevet US 10,987,579 avant d'écrire leurs
procédés. Le lot `io-telechargement` ne part qu'après cette lecture ; ce qui suit décrit un mécanisme de
lecture générique (une source de plus derrière `t3dd_io`), piloté par la demande locale du gestionnaire de
résidence, et sera revu si la lecture le demande (risque R-1, partie 015).

### 3.36 Une source de plus, pas un chargeur de plus

Un conteneur marqué « à la demande » (F-13) est monté comme les autres : sa **table** est livrée avec le
jeu (ou téléchargée une fois et signée, F-9) ; ses **étendues** sont lues par la source `Download` au lieu
du disque. Le chargeur et le gestionnaire de résidence ne savent pas d'où viennent les octets : ils
demandent des étendues avec une classe et une échéance, comme ailleurs. La spec relève que le contrat du
répartiteur de l'app de référence suffit à ajouter une source réseau (`001-…` §4.8 point 6) : le nôtre
aussi, et l'option se compile hors du jeu qui ne la prend pas (DEC-101).

**Ordre de recherche d'une étendue d'un conteneur à la demande** :

1. le **cache d'installation** (sur disque, §3.39) : si l'étendue y est et que son empreinte correspond,
   lecture locale (chemin du §3.11 de la partie 010) ;
2. sinon, **le réseau** : une requête par plage, fusionnée avec ses voisines (§3.37) ;
3. l'étendue reçue est **vérifiée** (empreinte BLAKE3 de la table signée, toujours, `io.verify.policy`
   ne peut pas l'éteindre pour cette source), **livrée**, puis **écrite** dans le cache d'installation en
   classe `Background`.

### 3.37 Les plages fusionnées

L'app de référence fusionne des requêtes voisines jusqu'à 4 096 Kio, avec un trou de 128 Kio au plus,
valeurs fixes du code (`001-…` §4.8 point 2). Nous fusionnons selon **le coût mesuré** :

- **Trou admis** = `io.net.merge_gap_bytes`, défaut `auto` = débit mesuré × délai d'aller-retour mesuré
  (produit débit × délai) : lire le trou coûte alors moins qu'une nouvelle requête. Exemple : 50 Mo/s et
  40 ms donnent 2 Mo ; 1 Go/s et 5 ms donnent 5 Mo ; 5 Mo/s et 100 ms donnent 500 Ko. Plancher : un bloc
  (64 Kio).
- **Plage maximale** = `io.net.max_range_bytes`, défaut `auto` = 4 × le trou admis, plafonnée à
  `io.net.max_range_cap_bytes` (défaut 16 Mio) : une plage longue retarde la première étendue qu'elle
  contient.
- **Classe d'une plage** : la plus haute de ses étendues ; une étendue `Visible` n'attend jamais qu'une
  plage `Background` finisse : les plages se découpent en flux HTTP/2 séparés (§3.38).
- **Mesure continue** : débit et délai sont lissés (moyenne mobile sur `io.net.estimate_window` requêtes,
  défaut 32) par hôte ; le trou admis suit.

### 3.38 Connexions, flux, priorités, annulation

- **Transport** : HTTP/2 par défaut (plusieurs flux sur une connexion, sans blocage de tête de file au
  niveau HTTP), HTTP/1.1 en repli ; client `hyper` (déjà dans l'espace de travail, côté serveur) sur le
  `tokio` de l'espace de travail, dans un fil dédié `t3dd-io-net` (`spawn_dedicated`, classe
  `io.thread.net_class`) ; aucun autre fil.
- **Connexions** : `io.net.connections_per_host` (défaut 2 : une pour les classes hautes, une pour
  `Prefetch` et `Background`, pour que les grosses plages d'installation ne retardent pas une étendue
  visible dans la file TCP) ; **flux par connexion** : `io.net.max_streams` (défaut `auto`, de `io.net.max_streams_floor` (4) à `io.net.max_streams_ceiling` (64) :
  la sonde double le nombre de flux tant que le débit gagne plus de `io.net.stream_probe_gain` par doublement, défaut 0,05) ; **requêtes totales en vol** :
  `io.net.max_in_flight` (défaut `auto` = somme des flux).
- **Priorité** : par classe puis échéance (la même file que le disque, §3.9 de la partie 010) ; les
  plages `Visible` et `Blocking` prennent la connexion haute ; la priorité de flux HTTP/2 n'est pas
  comptée comme garantie : RFC 9113 (juin 2022, §5.3.2) déclare dépréciée la signalisation de priorité de
  HTTP/2 d'origine, et RFC 9218 (juin 2022) la remplace par un indice que le serveur peut ne pas suivre
  (rfc-editor.org, lus le 2026-12-18) ; d'où la connexion séparée par classe.
- **Annulation** : une plage dont toutes les étendues sont annulées est fermée (réinitialisation de flux
  HTTP/2, ou fermeture de la connexion HTTP/1.1 si le reste à lire dépasse `io.net.cancel_close_bytes`,
  défaut 1 Mio) ; une plage partiellement annulée continue, les étendues annulées sont jetées à l'arrivée.
- **Échéances** : une requête a un délai `io.net.request_timeout_ms` (défaut `auto` = 4 × délai mesuré +
  taille ÷ débit mesuré, au moins 2 000 ms) ; dépassé, elle repart ailleurs (§3.39).

### 3.39 Hôtes, reprise, intégrité

- **Hôtes** : une liste d'adresses de distribution par conteneur (F-13, réglage de projet
  `io.net.hosts`), chacune avec un **score de santé** (taux d'échec et délai lissés) ; une requête va à
  l'hôte de meilleur score ; un hôte dont le score passe sous `io.net.host_min_health` est mis de côté
  `io.net.host_cooldown_ms` (défaut 10 000 ms), puis réessayé par une seule requête.
- **Reprise** : une requête échouée (délai, erreur de connexion, réponse 5xx, plage refusée) repart avec
  attente exponentielle et part aléatoire (base `io.net.retry_base_ms` 100 ms, plafond
  `io.net.retry_max_ms` 5 000 ms), sur un autre hôte si possible, jusqu'à `io.net.max_retries` (défaut 5)
  ; au-delà, la lecture échoue `io.download_failed {host, status}` ; l'asset passe en échec nommé, ce qui
  ne bloque pas l'image (la racine en ligne reste montrée si l'asset était publié).
- **Intégrité** : toujours vérifiée ; un écart fait relire l'étendue sur un autre hôte jusqu'à
  `io.net.integrity_retries` (défaut 2), puis échec `io.block_digest_mismatch` et événement
  `io.integrity_failed` (EX-17).
- **Hors ligne** : sans réseau, les étendues absentes du cache échouent vite
  (`io.download_offline`) ; un jeu qui exige un contenu absent le dit par l'état de son ticket.

### 3.40 Le cache d'installation

- **Forme** : des fichiers de blocs, adressés par l'empreinte de l'étendue (un même bloc partagé par deux
  conteneurs n'est gardé qu'une fois), dans le dossier de données de l'application (`t3dd_user_folders`) ;
  un **journal** en écriture seule (ajout, puis validation par empreinte) qui survit à un arrêt brutal ; au
  démarrage, le journal est rejoué, toute entrée sans validation est jetée.
- **Formats sur disque** (dossier `<données de l'application>/t3dd/install/`) : `blocks-NNNN.bin`, blocs
  rangés bout à bout, chacun aligné sur `F_ALIGN` ; `journal.bin`, enregistrements fixes de 64 octets
  ajoutés en fin de fichier : sorte (1 octet : `append` ou `commit` ou `evict`), réservé (3), fichier (2),
  réservé (2), décalage dans le fichier (8), taille (4), réservé (4), `ContentHash` de l'étendue (32),
  numéro d'ordre (8) ; un `commit` n'est écrit qu'après l'écriture et la relecture d'empreinte du bloc ;
  le journal se compacte (réécrit en `journal.bin.tmp`, renommé) quand il dépasse
  `io.download.journal_compact_bytes` (défaut 16 Mio).
- **Quota** : `io.download.cache_quota_bytes` (réglage de projet ; défaut `auto` = taille totale des
  conteneurs à la demande, donc « tout installé » quand la place le permet, plafonné à `io.download.cache_free_fraction`
  (défaut 0,5) de la place libre lue au démarrage) ; au-delà, éviction par dernier usage parmi les étendues que l'installation
  d'avance ne protège pas.
- **Distinct de l'étage froid** : le cache d'installation garde le **contenu du jeu** (même octets que la
  source, empreinte de la table signée) ; l'étage froid garde des **données de runtime** (partie 012,
  §3.35). Deux comptes, deux quotas, deux commandes.
- **Vidage** : `io.download.cache.clear {containers?}` (destructrice, essai à blanc qui dit la place
  rendue).

### 3.41 L'installation d'avance

- **Plan** : une liste ordonnée de paquets (ou de conteneurs entiers) à télécharger avant leur usage :
  le manifeste du jeu (018) en donne un par défaut (le premier niveau, puis l'ordre des niveaux) ; le jeu
  le change par commande.
- **Exécution** : classe `Background` (ou `Prefetch` pour le prochain niveau annoncé), débit plafonné
  par `io.download.install_mb_per_s` (défaut `auto` = débit mesuré entier quand aucune lecture `Visible`
  n'attend, `io.download.install_share_in_play` × débit pendant le jeu, défaut 0,5) ; pause et reprise par
  commande ; reprise après un redémarrage (le journal du cache dit ce qui est là).
- **Progression** : événement `io.download.progress {plan, done_bytes, total_bytes, eta_ms}` au plus
  `io.download.progress_hz` fois par seconde (défaut 2) ; fin : `io.download.installed {plan}`.
- **Ordre de service** : les lectures du jeu en cours passent avant l'installation d'avance (la spec le
  relève aussi chez l'app de référence, `001-…` §4.8 point 5) ; la promotion par âge garantit que
  l'installation avance quand même (§3.8 de la partie 010).

### 3.42 La sécurité du transport

- **Intégrité sans dépendre du transport** : la table d'un conteneur à la demande est signée (Ed25519,
  clé du projet, F-9) ; chaque étendue porte son empreinte ; un octet modifié en route n'est jamais livré.
  C'est vrai même en HTTP sans chiffrement.
- **Confidentialité** : le chiffrement par étendue du conteneur (F-8) la donne si le projet la veut ; le
  transport chiffré (HTTPS) protège en plus les métadonnées (quels paquets un joueur lit).
- **HTTPS** : `rustls` avec un fournisseur **sans C** (`rustls-graviola`) et les racines du système
  (`rustls-platform-verifier`) ; `ring` et `aws-lc-rs` sont refusés (DEC-336 : « `rustls`, sans C ») ; `webpki-roots` est sous
  CDLA, refusé (§10 de la tête). Ce choix est **retenu par DEC-336**, après `cargo deny` de toute la chaîne ;
  `io.net.transport = https` est le défaut ; `http_signed` (HTTP, intégrité par signature) reste un repli
  réglable, et le statut dit le transport pris.
- **Pas de secret dans le jeu** : aucune clé privée n'est livrée ; la clé publique du projet suffit à
  vérifier.

### 3.42.1 « Elle fait, nous faisons » : le contenu téléchargé

| L'app de référence fait (spec, `001-…` §4.8) | Nous faisons | Gain attendu | Banc |
|----------------------------------------------|--------------|--------------|------|
| module expérimental | option du moteur, complète en P4 (DEC-327) | contenu à la demande dès le premier jeu | `bench/telechargement` |
| plage ≤ 4 096 Kio, trou ≤ 128 Kio, en dur | trou et plage selon le produit débit × délai mesuré | moins de requêtes sur un lien lointain ; moins d'octets inutiles sur un lien proche | `bench/telechargement` (requêtes et octets par Mo utile, à trois délais simulés) |
| 4 connexions, 8 requêtes en tout, en dur | connexions par classe, flux HTTP/2 sondés | une étendue visible jamais derrière une plage d'installation | `bench/telechargement` (attente de la classe `visible` pendant une installation) |
| cinq essais, attente de 3 s en dur | attente exponentielle avec part aléatoire, scores d'hôte, tout réglable | reprise plus rapide, moins de charge sur un hôte malade | essai `failing_host_is_set_aside` |
| bloc corrompu : événement, livraison quand même (`STR-F19`) | jamais livré, relu ailleurs | sûreté | essai `corrupt_block_is_never_delivered` |
| cache disque et cache d'installation à quota de configuration | cache adressé par contenu, journal, quota lu sur la place libre | aucun double, reprise après un arrêt | essai `install_cache_survives_crash` |

### 3.42.2 Le banc `bench/telechargement`

Un serveur HTTP local (le `hyper` serveur de l'espace de travail) sert un conteneur d'essai ; un
retardateur simule trois liens (5 ms et 1 Go/s ; 40 ms et 50 Mo/s ; 120 ms et 5 Mo/s) et des pertes. Il
publie : débit utile, requêtes par Mo utile, octets lus en trop, attente de la classe `Visible` au 99e
centile pendant une installation d'avance, temps de reprise après la coupure d'un hôte. Il tourne sur la
machine de mesure (aucun réseau extérieur).
