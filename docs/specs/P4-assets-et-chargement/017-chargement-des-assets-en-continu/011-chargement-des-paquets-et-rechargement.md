# chargement — 3.16 à 3.24 : le chargement des paquets et le rechargement à chaud (`t3dd_streaming`)
Index : [chargement](007-chargement-sommaire-et-validation.md)

### 3.16 Ce qu'un chargement est

Une **demande de chargement** vise un asset (`AssetId`) ou un paquet (`AssetPackageId`), avec une classe
(§3.8 de la partie 010), un **demandeur** (`Requester`) et, au besoin, un niveau voulu de ses charges
diffusées. Elle rend tout de suite un `AssetLoadTicket`. Le chargeur :

1. résout le paquet dans la table du conteneur monté (F-2, temps constant) ;
2. lit la **clôture cuite** du paquet (F-4) et retient les paquets qui ne sont ni publiés ni en vol ;
3. lance **en un seul lot** la lecture des en-têtes et des charges en ligne de tous ces paquets (aucune
   chaîne : on n'attend pas l'en-tête d'un paquet pour lancer celle de ses dépendances, à la différence
   de l'app de référence qui résout ses imports en lisant, `001-…` §4.1 point 4 ; ici, rien n'est à
   résoudre) ;
4. prépare chaque asset dès que ses octets sont là (§3.18) ;
5. installe chaque asset au point de service, dans l'ordre de la clôture (dépendances d'abord) (§3.19) ;
6. publie le paquet quand lui et toute sa clôture sont installés (INV-1 de la spec gardé) ;
7. laisse les **charges diffusées** (mips, niveaux de détail, morceaux de son) au gestionnaire de
   résidence (partie 012) : un asset publié a toujours ses charges en ligne (au moins le plus petit mip,
   le premier morceau de son, DEC-329) ; il n'attend jamais ses charges diffusées pour être publié.

**Une demande sur un paquet déjà en vol s'y attache** (compte d'attachés) : sa classe monte ou descend la
classe de toutes les lectures de la clôture encore en attente (maximum des demandes attachées, recalculé,
§3.10 de la partie 010). **Une demande sur un paquet publié** prend un compte de détenteur et finit tout
de suite (événement au point de service suivant, jamais un appel en retour dans le fil appelant).

### 3.17 La clôture, les composantes et l'ordre

- **La clôture vient de la cuisson** (F-4, EX-5) : liste des paquets dont dépend le paquet, transitivement,
  triée des feuilles vers la racine, avec les composantes fortement connexes marquées (deux paquets qui
  s'importent l'un l'autre forment une composante). Le chargeur ne parcourt aucun graphe au runtime.
- **Une composante** s'installe d'un bloc : ses assets passent l'étape d'installation au même point de
  service (ou en suite de points de service, la composante n'étant publiée qu'à la fin) ; aucune attente
  circulaire ne peut naître (`CL-6` de la spec n'a plus de cause).
- **Une dépendance absente** (paquet absent du conteneur, conteneur non monté, contenu téléchargé non
  installé) : le paquet passe en `Failed(stream.dependency_missing)` avec l'identifiant manquant ; ses
  assets ne sont pas publiés ; aucune partie d'un paquet n'est publiée à moitié. Une dépendance
  **optionnelle** (charge optionnelle, 018 EX-25) absente n'empêche rien : elle est dite (`missing_optional`
  dans l'état du ticket).
- **Lectures** : une demande de lecture par étendue en ligne ; classe = celle de la demande de chargement ;
  échéance = celle de la demande. Les étendues d'un même paquet sont voisines sur le disque (018 range par
  ordre de chargement, d'après les traces) : la fusion (§3.7 de la partie 010) les lit en peu de lectures
  brutes.

### 3.18 La préparation, hors de l'image

Pour chaque asset, quand ses étendues en ligne sont décodées, une tâche de fond en pas (`JobTask`,
`ordonnanceur.md` §3.13) appelle `RuntimeKind::prepare` du type :

- **ce qu'elle fait** : lire le format cuit en place (`zerocopy` pour les tables chaudes, validation `rkyv`
  une fois pour les données riches, F-1, EX-2), vérifier la version du format (Q-10 : inconnue → refus
  `stream.format_version_unknown`), créer les objets du processeur (tables, listes), demander les objets de
  la carte **déjà décrits** (descriptions de tampons et de textures) au module GPU, et réserver leur place
  dans un tas de streaming ; préparer les pipelines que le paquet liste (F-14, D6) par le compilateur de
  `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` en tâche de fond ;
- **ce qu'elle ne fait pas** : toucher un monde, publier quoi que ce soit, bloquer (aucune lecture de
  fichier, aucun verrou), dépasser son pas (`should_yield` consulté au moins à chaque objet ou chaque
  millier d'octets décodés, règle de `ordonnanceur.md` §3.13) ;
- **sa sortie** : un `PreparedAsset` possédé (`'static + Send`), rendu par la file de fin.

Un type qui ne sait pas se couper en pas est refusé à l'enregistrement de son `RuntimeKind`
(`stream.kind_not_steppable`) : il n'existe pas de « grosse préparation » indivisible (`STR-F2`, `CL-1`).

### 3.19 L'installation, au point de service

Au nœud exclusif « installation » du lot de service de la piste (`ordonnanceur.md` §3.12), dans l'ordre
de la clôture, `RuntimeKind::install(prepared, ctx)` :

- pose l'asset dans la `ResidentTable` (poignée, version, mémoire par genre) ;
- crée les objets de la carte dans leur place réservée (création sur la frontière de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, aucune
  allocation de mémoire du système : le tas est déjà là), lance leurs copies sur la file de copie par
  l'anneau d'envoi, et note la valeur du compteur de fin ;
- n'est **publié** qu'au point de service où la copie est finie (lecture du compteur, sans attente) ;
- respecte le budget `stream.install.budget_fraction` de la période d'image (défaut 1/32 : 0,26 ms à
  120 Hz, `to_measure: bench/stream-coupure`) : le nœud mesure son temps après chaque asset ; le budget
  passé, le reste attend le point de service suivant. Un asset dont l'installation seule dépasse le budget
  est nommé (`stream.install_overran {asset, ns}`) ; le type doit couper son installation (la règle
  « en pas » vaut aussi ici) ;
- pendant un chargement (`stream.loading` vrai), le budget passe à `stream.install.loading_fraction`
  (défaut 1/2 de la période) : l'écran de chargement montre quand même ses images.

Aucune « post-initialisation sur le fil de jeu » (`STR-F3`) : il n'y a pas de fil de jeu à part ; le lot
de service est servi par la famille d'image, borné.

### 3.20 Les comptes de détenteurs et le déchargement (EX-7, D1)

- **Détenteurs** : un compte par entrée de la `ResidentTable` (u32). Le prennent : un ticket de chargement
  publié, une entité dont un composant porte l'`AssetRef` résolu (le compte bouge quand le composant est
  ajouté ou retiré, par les changements différés de l'ECS, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), un autre asset qui le référence (sa
  clôture), une demande de résidence forcée.
- **Libération** : `release(handle)` décrémente ; à zéro, l'asset entre dans la **liste des non tenus**,
  ordonnée par dernier usage. Il reste servi (un nouveau détenteur le reprend sans lecture). Il part :
  au point de service où le budget du gestionnaire de résidence demande de la place (le moins récemment
  utilisé d'abord), ou après `stream.unref_keep_ms` (défaut 10 000 ms, `reasoning:` un retour en arrière
  du joueur dans les secondes qui suivent ne relit rien ; `to_measure: bench/stream-pression`), ou au
  `trim` du module sous pression (`core.md` §6.4).
- **Ordre de départ** : `RuntimeKind::release` au nœud exclusif ; la mémoire du processeur se rend tout de
  suite ; la mémoire de la carte part après la dernière image en vol qui la lit (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, durée de vie).
- **Déterministe** : le même déroulé de demandes et de libérations donne le même ordre et les mêmes
  points de service de départ (essai `unload_is_deterministic`, rejoué deux fois, sorties comparées).

### 3.21 Le chargement bloquant : permis, nommé comme erreur (EX-6, Q-9, DEC-327)

`load_blocking(id, requester, max_wait)` existe, pour l'outil, l'essai et le cas où un auteur n'a pas
d'autre choix. Il :

1. dépose une demande de classe `Blocking` (les lectures de la clôture passent en tête) ;
2. **restreint le travail** : tant qu'il attend, le chargeur ne prépare et n'installe que la clôture
   demandée (un contexte de restriction, comme celui que la spec loue, `001-…` §4.2), les autres
   demandes restent en file ;
3. attend **de façon coopérative** : le fil appelant, s'il est attaché à l'ordonnanceur (rôle
   `Participant`), décode et prépare la clôture lui-même ; sinon il dort sur le ticket et est réveillé à la
   fin ; l'installation se fait dans l'appel, hors budget, au nom de l'appelant ;
4. écrit **une erreur au journal** `stream.blocking_load` avec : le nom du demandeur (`Requester`), l'asset,
   la taille de la clôture (paquets, octets), la durée, et **la chaîne de dépendances** qui a forcé chaque
   lecture (paquet racine → dépendance) ; émet l'événement de même nom ; compte `stream.blocking_loads` ;
5. rend `Err(stream.blocking_timeout)` si `max_wait` passe (le chargement continue en fond, il n'est pas
   annulé).

Un chargement bloquant **dans un pas d'image** (appelé par un système) bloque l'image : c'est permis, et
c'est pourquoi c'est une erreur nommée ; `bench/stream-coupure` échoue si un `stream.blocking_load`
apparaît pendant son trajet. Un réglage `stream.blocking.policy` = `log_error` (défaut, DEC-327) ou
`refuse` (rend `stream.blocking_refused` sans charger, journalisé lui aussi). Aucune valeur ne fait
taire l'erreur : DEC-327 veut un chargement bloquant journalisé comme erreur.

### 3.22 Les références imprévues, les événements, l'annulation (Q-2, EX-12)

- **Référence douce découverte au runtime** (un asset qu'aucune clôture ne cite : une référence calculée,
  un nom lu dans une donnée) : **une nouvelle demande de chargement, en arrière-plan** (classe `Soon` par
  défaut, `stream.soft_reference.class`) ; l'image ne s'arrête jamais (DEC-327) ; le système qui l'attend
  lit l'état du ticket ou l'événement. Une résolution synchrone n'existe pas en dehors de §3.21.
- **Pas de rappel** dans un fil quelconque : les fins s'annoncent par **événements**, émis au lot de
  service, **dans l'ordre de publication** (clôture d'abord), après toutes les installations du point de
  service : `stream.loaded {ticket, asset, handle, version}`, `stream.load_failed {ticket, asset, code,
  requester}`, `stream.load_cancelled`, `stream.unloaded`, `stream.reloaded`. Un système de jeu lit
  `AssetLoader::state(ticket)` (lecture sans verrou de la copie publiée de la table) ou s'abonne par
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`.
- **Annulation** (`cancel(ticket)`) : la demande quitte la clôture ; chaque paquet de la clôture qui n'a
  plus de demande attachée annule ses lectures en attente (celles qu'une autre demande partage restent,
  §3.10 de la partie 010), sa préparation s'arrête au pas suivant (`is_cancelled`), ses réservations se
  rendent ; un paquet déjà publié garde ses autres détenteurs et perd celui du ticket. Annuler ne coûte au
  plus qu'un pas de préparation et une lecture déjà partie.
- **Priorité changée** (`set_priority(ticket, class)`) : vaut pour toutes les lectures en attente de la
  clôture, à la hausse comme à la baisse.

### 3.23 Le rechargement à chaud d'un asset cuit (EX-8, Q-5, D10, T-IO-11)

**Qui possède quoi** : `tools/crates.tsv` donne le rechargement à chaud à `t3dd_cook` (couche 5, design de
018). L'**orchestration** y vit : écouter les déclencheurs, comparer les empreintes, choisir les paquets,
appeler la primitive. Ce design livre la **primitive** dans `t3dd_streaming` : `AssetLoader::replace`
(étapes 2 à 5 ci-dessous), seule à toucher la table des résidents. Le mainteneur garde ce partage (DEC-336).

**Déclencheurs** (écoutés par `t3dd_cook`) : l'événement de 018 « paquet réécrit » (recuisson après un changement de source) ;
la commande de rechargement de `t3dd_cook` (018), qui appelle `stream.replace` ; le remontage d'un conteneur dont la table a changé.

**Déroulé** :

1. Comparer l'empreinte du paquet réécrit à celle de l'exemplaire résident (dans la table du conteneur) :
   égale → rien (compté `stream.reload_skipped_same`).
2. Charger le nouvel exemplaire **à côté** : mêmes étapes que §3.16 à §3.18, classe `Visible`, dans une
   entrée d'attente de la `ResidentTable` (l'ancien reste servi).
3. À un point de service, **permuter** : `RuntimeKind::swap(old, new, ctx)` ; la poignée (`AssetHandle`)
   **ne change pas** ; sa `version` monte de un ; les détenteurs restent ; les objets de la carte de
   l'ancien exemplaire partent après les images en vol (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
4. Émettre `stream.reloaded {asset, handle, old_version, new_version}` ; un système qui garde une donnée
   dérivée la compare à la version (une lecture), sans balayage de la mémoire (DEC-328 : « aucun balayage
   de la mémoire »).
5. Les charges diffusées résidentes de l'ancien exemplaire sont **re-demandées** au même niveau pour le
   nouveau (le gestionnaire de résidence voit une unité neuve à son niveau voulu) ; jusqu'à leur arrivée,
   le nouvel exemplaire montre ses charges en ligne et les niveaux déjà arrivés.

**Ce qui ne se recharge pas à chaud** : un type dont le `RuntimeKind` ne déclare pas `swap` ; un
changement de type d'asset sous la même identité (refus `stream.reload_kind_changed`). Le code de jeu se
recharge par une autre voie (T-JEU-1, P7).

**Mesure** : `bench/rechargement` (ex-`prep-rechargement`) publie le délai « fichier cuit écrit → nouvel
exemplaire à l'écran » et vérifie qu'aucune image ne dépasse sa cible pendant la permutation.

### 3.24 « Elle fait, nous faisons » : le chargement

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc ou essai |
|--------------------------------|--------------|--------------|---------------|
| neuf nœuds d'événements par paquet, graphe de dépendances parcouru trois fois (`001-…` §4.1, §10) | clôture cuite, une vague de lectures, ordre lu dans la table | moins de travail par paquet ; aucun cycle à l'exécution | `bench/chargement-niveau` |
| imports résolus en lisant l'en-tête, lectures en chaîne | toutes les lectures de la clôture en un lot | latence d'un niveau plus courte | `bench/chargement-niveau` (C-S2 < 2 s) |
| création et désérialisation sans point d'interruption (`STR-F2`) | préparation en pas, `should_yield` | aucune image bloquée | `bench/stream-coupure` |
| post-initialisation sur le fil de jeu (`STR-F3`) | installation au lot de service, bornée | aucun pic sur un fil unique | essai `install_respects_budget` |
| chargement synchrone = demande prioritaire + vidage, attente de 16 ms (`STR-F4`, §4.2) | chargement bloquant coopératif, restreint, nommé comme erreur avec la chaîne | rare, visible, plus court | essai `blocking_load_logs_named_error` |
| rappels groupés sur le fil de jeu | événements ordonnés au lot de service | ordre défini, aucun code d'autrui dans nos étapes | essai `events_follow_publication_order` |
| priorité seulement à la hausse (`CL-5`) | hausse et baisse propagées à la clôture | un préchargement rendu à sa classe | essai `lowering_priority_reorders_queue` |
| ramasse-miettes pour décharger, aucun pendant un chargement (`STR-F8`, `CL-7`) | comptes, liste des non tenus, départ au point de service | mémoire prévisible, aucun pic de chargement | `bench/stream-pression` |
| rechargement seulement dans l'éditeur, par destruction et recherche des référenceurs (`STR-F9`, `CL-13`) | construire à côté, permuter, poignée inchangée | itération rapide, jeu cuit compris | `bench/rechargement` |
| détecteur de blocage fatal à 120 s | aucun blocage possible du chargeur ; une demande sans progrès depuis `stream.stall_warn_ms` (défaut 5 000 ms) est **dite** avec son état et ses lectures (`stream.request_stalled`), jamais fatale | diagnostic sans arrêt | essai `stalled_request_is_reported` |

### 3.24.1 Les états d'un ticket

| État | Entrée | Sortie |
|------|--------|--------|
| `Queued` | dépôt | lectures lancées |
| `Reading` | lectures lancées | toutes les étendues en ligne de la clôture décodées |
| `Preparing` | octets décodés | toutes les préparations rendues |
| `Installing` | préparations rendues | copies finies, publication |
| `Published` | publication | libération du dernier détenteur |
| `Failed(code)` | une lecture, une vérification, une préparation ou une dépendance en échec | — (le ticket garde le code ; une nouvelle demande recommence) |
| `Cancelled` | annulation | — |

Chaque état garde l'instant d'entrée (horloge monotone) : `stream.request.get` rend la durée de chaque
étape, la classe, le demandeur, les lectures en vol et en attente.

### 3.24.2 Le raccord avec la scène et le monde

- **Scène** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.10, §3.12) : `t3dd_scene` est en couche 1 et ne dépend ni de `t3dd_io` ni de
  `t3dd_streaming`. Deux raccords, sans toucher la scène : (1) **lecture** : la lecture d'un document est l'**étape 2 du §3.12 de `scene.md`** (« lire le fichier ») : un travail de fond qui lit par les fichiers de son contexte, donc par `StorageBackend` de `t3dd_command` (couche 1, `crates/t3dd_command/src/persist.rs`), une interface **déjà asynchrone** (`begin` rend tout de suite `Ready` ou un ticket, `woken` annonce la fin, le travail qui l'attend est repris par l'ordonnanceur ; rien n'attend sur un fil d'image) ; **le module `io` la remplit** par `IoStorageBackend` (fichier `crates/t3dd_io/src/storage_backend.rs`) : `Read` et `ReadAtMost` deviennent des demandes de classe `Visible`, la fin réveille le ticket ; les écritures, renommages et verrous passent au backend que l'hôte tenait avant, enveloppé ; la façade l'installe quand le module `io` est pris. `DocumentFiles` (le trait synchrone `list`, `read_head` de l'index des documents) reste à l'hôte : c'est l'index de l'éditeur, pas le chargement ; aucune ligne de `t3dd_scene` ne change; (2) **poignées** : un système
  du module `streaming` (`AssetRefTracker`) lit dans le monde les composants `AssetRef` ajoutés et retirés
  (changements différés de l'ECS, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), dépose une demande (classe `Visible` pour le niveau ouvert,
  `Soon` pour une charge différée), et pose l'`AssetHandle` dans son composant `ResolvedAsset`, à l'état
  « non chargé » jusqu'à la publication (jamais une erreur) ; retirer l'`AssetRef` rend le détenteur.
- **Monde** (P6) : une cellule est un paquet ; son chargement suit le même chemin ; la priorité d'une
  cellule vient du design du monde.
- **Paquet de démarrage** : monté et chargé avant la première image du jeu ; il contient les traces, le
  jeu d'étendues témoin de la calibration, les plus petits niveaux des textures « racines » (partie 012,
  §3.29) et les pipelines du premier écran.
