# Spec — Modèle objet (UObject, GC, réflexion, Actors et Components)

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | CoreUObject, Engine (parties Actor, Component, monde), Core (délégués), MassEntity (survol) |
| **Design associé** | `docs/design/ecs.md`, `docs/design/scene.md` |

## 1. Périmètre

Cette spec décrit le modèle objet d'Unreal tel que le reste du moteur le vit : l'identité
et le cycle de vie des objets, le ramasse-miettes (GC), la réflexion exécutée au runtime,
les références entre objets, les Actors et leurs Components, les délégués, et, en regard,
le cadre d'entités orienté données Mass. Elle dit quels services ce modèle rend, pour que
l'ECS du moteur Rust puisse les rendre autrement ou décider de s'en passer.

Hors périmètre, renvoyé aux autres specs : le système de build et l'outil de génération
d'en-têtes comme étape de build (`modules-et-build`), l'ordonnancement du tick
(`core-boucle-de-frame`), la sérialisation des assets et le chargement (`assets-*`),
l'éditeur de propriétés (`editeur`), la réplication (`reseau`), le script (`script`).
Le code généré avant compilation n'est abordé que pour son rôle.

## 2. Rôle du système

Le modèle objet est le socle commun de presque tout UE. Il remplit ces responsabilités :

1. Donner à chaque objet une identité : une place dans une table globale, un nom, un
   conteneur parent, un paquet, des drapeaux.
2. Retrouver un objet par son nom, par son conteneur, par sa classe, par son paquet.
3. Décider de la durée de vie : libérer automatiquement les objets que plus rien
   d'atteignable ne référence.
4. Décrire à l'exécution la forme des données : classes, propriétés, fonctions,
   métadonnées, héritage.
5. Instancier un objet à partir de sa classe, avec un objet modèle (l'objet par défaut de
   la classe) et des sous-objets créés par défaut.
6. Fournir des références sûres : directes, faibles (qui tombent à zéro quand l'objet
   meurt), souples (par chemin, chargées à la demande).
7. Organiser les objets de jeu : un Actor possède des Components, certains forment une
   hiérarchie de scène, qui propage les transformations.
8. Offrir les délégués et événements pour découpler les systèmes.
9. Servir de table d'accueil à des consommateurs de la réflexion : sérialisation,
   éditeur, script (Blueprint), réseau, GC.

Ce que l'ECS Rust devra remplacer n'est donc pas seulement « une façon de ranger les
objets de jeu », mais cette liste de services (section 5).

Le cadre Mass, qui répond par des données plutôt que par des objets à plusieurs de ces services, est décrit à part en section 4.6, avec son stockage, son exécution, ses commandes différées et son lien avec les Actors ; ses défauts sont `OBJ-F19` à `OBJ-F24` en section 11, et ses cas limites `CL-17` à `CL-20` en section 9.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|---|---|---|
| UObject | objet réfléchi et géré | base de presque tout ; possède classe, nom, parent, drapeaux |
| GC | ramasse-miettes par atteignabilité | marque depuis des racines, libère le reste |
| (pas de terme public) | relation de contenance : conteneur parent | arbre de propriété et espace de noms |
| Package | paquet | conteneur de plus haut niveau, unité de sauvegarde et de chargement |
| Class | classe réfléchie | décrit propriétés, fonctions, parent, constructeur |
| (pas de terme public) | instance modèle de classe : objet par défaut de classe | une instance modèle par classe, source des valeurs par défaut |
| (pas de terme public) | composant de construction : sous-objet par défaut | composant créé par le constructeur de classe, instancié à chaque création |
| Property | propriété réfléchie | description d'un champ : type, décalage, drapeaux |
| Weak pointer | référence faible | index + numéro de série ; devient nulle à la mort de l'objet |
| Soft object pointer | référence souple | chemin de l'objet ; chargeable à la demande |
| Actor | entité de jeu placée dans un niveau | possède des Components |
| Component | module de comportement ou de données attaché à un Actor | peut s'enregistrer au monde et avoir un tick |
| Scene Component | composant doté d'une transformation et d'une hiérarchie | parent et enfants d'attache |
| Delegate | délégué | rappel lié à un objet ; version multicast |
| Mass | cadre d'entités orienté données | archetypes, fragments, processeurs |

## 4. Flux de bout en bout

### 4.1 Création d'un Actor avec Components, puis sa mort

Flux suivi : un Actor est créé en cours de jeu, vit, puis est détruit.

1. **Demande de création** sur le thread de jeu. Le monde vérifie la classe (non abstraite,
   non dépréciée, bien une classe d'Actor), le contexte (pas pendant un script de
   construction, cohérence client/serveur).
2. **Nom.** Sans nom demandé, un nom unique est fabriqué : nom de classe plus un suffixe
   numérique. En jeu cuit, un chemin rapide prend un suffixe très grand et décroissant,
   sans vérifier l'unicité, car le conteneur parent rend la collision impossible. Hors de
   ce chemin (et dans l'éditeur), le suffixe est cherché en consultant les objets déjà
   présents dans le conteneur. Avec un nom demandé, une recherche de collision dans le
   niveau a lieu.
3. **Allocation.** L'objet est alloué à la taille de sa classe, mémoire non initialisée,
   depuis le tas général (ou depuis un pool permanent pendant le chargement initial).
4. **Inscription.** Sous un verrou global de la table d'objets, un index est pris :
   d'abord dans la pile des index libérés, sinon par extension de la table. L'entrée
   reçoit le drapeau « construction en cours » et l'état d'atteignabilité courant du GC.
   Les écouteurs de création sont prévenus (sous un second verrou).
5. **Hachage.** Sous le verrou global des tables de hachage, l'objet est ajouté à une table
   par nom, à une table par (nom, conteneur), à un index conteneur → objets, à un index
   classe → objets, et, si besoin, à l'index paquet → objets.
6. **Constructeur de classe.** Il initialise les champs natifs, crée les sous-objets par
   défaut (chacun repassant par les étapes 2 à 5) et pose des valeurs.
7. **Fin d'initialisation.** Le drapeau « construction en cours » est levé. Les propriétés
   sont copiées depuis l'objet modèle (liste chaînée de propriétés, copie propriété par
   propriété, via appels virtuels). Les sous-objets référencés par des propriétés marquées
   « instancié » sont dupliqués. Puis un rappel d'après-initialisation est appelé.
8. **Initialisation d'Actor.** Propriétaire, transformation de la racine, enregistrement
   des Components (voir 4.2), rappel de création, script de construction, rappels
   d'initialisation des composants, puis rappel d'entrée en jeu.
9. **Vie.** L'Actor est dans la liste des Actors du niveau ; ses Components sont dans sa
   liste de composants possédés ; les ticks actifs sont inscrits dans le monde.
10. **Destruction logique.** L'Actor est détruit : composants désenregistrés, retrait du
    niveau, objet marqué comme déchet (drapeau mirroir dans l'entrée de table et dans
    l'objet). L'objet existe encore en mémoire ; les références faibles le voient déjà
    invalide ; certaines références fortes seront mises à zéro par le GC.
11. **Ramasse-miettes** (4.3) : l'objet n'est plus atteignable (ou est déchet) → il est
    déclaré inatteignable, reçoit son premier rappel de destruction (déréférencement,
    libération de ressources, possiblement asynchrone), puis son rappel final quand il est
    prêt. Enfin ses entrées de hachage sont retirées, son index est rendu à la pile des
    libres, sa mémoire est libérée.

### 4.2 Enregistrement et transformation

Un Component est « enregistré » quand l'Actor entre dans le monde : le composant crée ses
états externes (rendu, physique), puis inscrit ses fonctions de tick auprès du monde (s'il
a un tick activé), puis enregistre récursivement les composants qui lui sont attachés.
Quand une transformation change, le composant de scène : recalcule sa transformation monde
(parent × relative), met à jour ses bornes, prévient ses abonnés par un délégué, marque son
état de rendu à mettre à jour, **puis parcourt récursivement tous ses enfants d'attache**
pour répéter l'opération. Un mouvement peut être regroupé dans une portée qui diffère ces
mises à jour.

### 4.3 Un cycle de ramasse-miettes

1. **Déclenchement** (thread de jeu, une fois par frame, après le tick du monde) : si un
   monde de jeu a démarré, un compteur de temps est incrémenté ; passé un intervalle
   (60 secondes par défaut dans le code, 61,1 secondes dans la configuration de base, et plus court
   quand la mémoire est basse), une collecte démarre. D'autres déclencheurs : demande
   explicite, changement de niveau, saturation de la table d'objets, mode forcé de test.
   La collecte est refusée tant qu'un chargement asynchrone est en cours (sauf réglage).
2. **Verrou.** Aucun autre thread ne doit manipuler d'objets pendant la phase de marquage.
   Les threads qui touchent des objets prennent un verrou partagé ; la collecte prend
   l'exclusif. Si des workers sont dans leur section, la tentative est repoussée ; après
   10 tentatives sautées, elle est imposée et bloque le thread de jeu.
3. **Préparation.** Rappels « avant collecte », vidage éventuel du chargement asynchrone,
   achèvement d'une purge précédente non finie, verrouillage des tables de hachage
   (créer un objet pendant la collecte est interdit).
4. **Marquage de départ.** Un échange de sens du bit d'atteignabilité déclare tous les
   objets « peut-être inatteignables » en temps constant. Les racines sont marquées
   atteignables : l'ensemble des racines explicites, les racines non-objet enregistrées,
   les objets dont le compteur de références externes est non nul, les clusters (4.5).
   Si un drapeau de conservation est fourni, **un balayage de toute la table** y cherche
   les objets portant ce drapeau (le source le qualifie de très lent).
5. **Propagation.** Le collecteur de références fonctionne ainsi (lu) :
   - *Workers.* Leur nombre est celui des threads de travail du moteur, borné entre 1 et
     16. Le thread de jeu est lui-même l'un des workers ; si les threads de travail sont
     occupés par de longues tâches, le thread de jeu peut finir seul tout le travail. La
     borne de 16 vient de la stratégie de vol de travail, où chaque worker tente de voler
     chez tous les autres : le source note que cette stratégie croît comme le carré du
     nombre de workers et qu'elle serait à améliorer avant d'élargir.
   - *Unité de travail.* Les objets restant à parcourir sont rangés dans des blocs de la
     taille d'une page mémoire de 4 Kio (un bloc = un tableau de pointeurs d'objets),
     allouée depuis un cache de pages par worker (jamais rendu avant l'arrêt). Chaque
     worker a une file de blocs ; un worker sans travail vole un bloc entier dans la file
     d'un autre, puis, si tout est vide, « tourne à vide » en attendant du travail avant de
     s'arrêter ; quelques workers sont libérés plus tôt pour reprendre des tâches non liées au GC.
   - *Parcours d'un objet.* La classe fournit un **schéma de références** précalculé (liste de
     décalages de champs de type référence, tableaux de références, tableaux de structures,
     ensembles et tables, plus des appels de rappels personnalisés pour ce que les champs ne
     décrivent pas). Les références trouvées sont accumulées par lots de 1 024, puis
     validées avec de la prélecture mémoire (64 objets d'avance) : le coût dominant est la
     lecture de l'entrée de table et du drapeau de chaque objet référencé, dispersés en mémoire.
   - *Rappels personnalisés.* Ceux qui sont déclarés « lents » ne sont pas appelés sur le
     champ : ils sont mis en file par type et vidés par tranches d'environ 0,1 ms, chaque
     worker commençant par un type différent pour limiter la contention.
   - *Marquage.* Chaque objet atteint reçoit le drapeau d'atteignabilité courant par une
     opération atomique ; les références vers un objet déchet sont mises à zéro au passage.
   - *Limite de temps.* Seul le mode incrémental (désactivé par défaut) interrompt le
     travail à une échéance et le reprend à la frame suivante.
6. **Références faibles à nettoyer, clusters dissous**, collecte des objets restés
   « peut-être inatteignables » dans une liste. Le nettoyage des références faibles
   enregistrées pendant le marquage est séquentiel (une boucle sur les contextes de
   workers) ; le rassemblement des objets inatteignables et la dissolution des clusters
   sont parallèles.
7. **Fin du marquage.** Le verrou exclusif est relâché ; le jeu reprend.
8. **Destruction du premier rappel** : sur le thread de jeu, pour chaque objet inatteignable
   le premier rappel de destruction est appelé, éventuellement étalé sur plusieurs frames
   avec une limite de temps (réglage activé par défaut).
9. **Destruction finale étalée** : à chaque frame, avec une limite de temps (2 ms par
   défaut), les objets prêts reçoivent leur rappel final puis sont libérés ; ceux qui ne
   sont pas prêts (typiquement des ressources attendues par le thread de rendu) sont
   remis dans une file et revisités. Un délai maximal (10 s par défaut, plus une
   rallonge) déclenche un avertissement.
10. **Fin** : rappel « après purge », rognage du tas.

Un marquage incrémental (étaler la propagation sur plusieurs frames avec une limite de
5 ms) existe mais est désactivé par défaut et qualifié d'expérimental.

### 4.4 Chemin « rien ne change »

Une scène immobile sans création d'objet coûte : le tick des composants qui ont un tick
activé (hors périmètre), le compteur de temps du GC, et, toutes les minutes environ, un
cycle complet de marquage dont le coût dépend du **nombre d'objets vivants et de références**,
non de ce qui a changé. Le GC ne sait pas si quelque chose a changé depuis la dernière
fois : il refait tout le travail de marquage.

### 4.5 Clusters

Un cluster regroupe une racine et des objets qui vivent et meurent avec elle (typiquement
les objets d'un même asset ou d'un même niveau). Le GC ne parcourt pas l'intérieur du
cluster : il marque la racine et déclare tout le contenu atteignable d'un coup.

Critères de formation (lus) :
- la création n'a lieu qu'en jeu cuit, après la fin du chargement initial, et seulement si
  les clusters sont activés et si la fermeture du pool « hors GC » est faite ;
- une racine candidate est un objet exporté par un paquet chargé qui se déclare apte à
  être racine ; sa création attend qu'il soit entièrement chargé ;
- on part de la racine et on suit **toutes ses références** : chaque objet atteint
  est absorbé dans le cluster s'il n'appartient pas déjà à un autre cluster, n'est pas une
  racine de l'ensemble de racines, n'est pas hors GC, et se déclare apte à être dans un
  cluster (par défaut, il l'est si son conteneur l'est) ; on absorbe aussi son conteneur et
  sa classe (si non native) ; un objet que le cluster référence sans pouvoir le contenir est
  noté « objet mutable » : le cluster le gardera atteignable mais il reste hors du cluster ;
  un autre cluster référencé est noté en lien entre clusters ;
- un cluster plus petit que la taille minimale (2 par défaut dans le code, 5 dans la
  configuration de base) est abandonné.

Critères de dissolution : à la collecte, si la racine est inatteignable mais que des objets du
cluster sont atteints par l'extérieur, le cluster est dissous (les objets redeviennent
individuels) et tout cluster qui le référence l'est aussi, en cascade. La dissolution est
parallélisée par cluster. Un cluster dont la racine reste atteignable ne coûte que le marquage
de sa racine, de ses objets mutables et de ses clusters liés.

Dans la configuration de base : la création de clusters est activée, mais celle issue des
assets et celle issue des Actors d'un niveau sont **désactivées**. Le jeu cuit livré par
défaut n'en profite donc pas, tant que le projet ne les active pas. Le pool « hors GC » est
réglé à 1 entrée.

### 4.6 Le cadre Mass, lu au-delà des en-têtes

Mass est la réponse d'Unreal à ses propres limites sur le
volume d'entités. Ce qu'il fait, précisément :

- *Identité.* Une entité est un identifiant de 64 bits : un index et un numéro de série
  (même principe que les références faibles du modèle objet). L'index 0 est réservé. La
  table d'entités est un tableau paginé ; la valeur par défaut permet jusqu'à un milliard
  d'entités. Chaque entrée a trois états : libre, réservée, créée. Une entité réservée
  n'est pas encore utilisable (création en deux temps).
- *Stockage.* Les entités sont rangées par **archétype** : l'ensemble exact des types de
  données (fragments) et d'étiquettes qu'elles portent. Chaque archétype stocke ses
  entités par **blocs de 128 Kio** (valeur par défaut). Dans un bloc, la liste des
  identifiants d'entités est suivie d'un tableau contigu par type de fragment (disposition
  en structure-de-tableaux) ; le nombre d'entités par bloc est calculé à la création de
  l'archétype d'après la taille d'une entité, avec une marge d'alignement volontairement
  large. Les blocs d'un archétype sont de plus groupés par valeur de **fragment partagé**
  (donnée commune à un groupe d'entités) et peuvent porter des **fragments de bloc**
  (donnée par bloc). Une troisième catégorie, d'éléments « épars » (introduite récemment),
  garde certaines données hors des tableaux denses. Chaque archétype tient une table de
  hachage entité vers emplacement absolu.
- *Changement de composition.* Ajouter ou retirer une donnée d'une entité trouve ou crée
  l'archétype cible, copie toutes les données communes dans un bloc de la cible, puis
  retire l'entité de l'ancien bloc en recopiant la dernière entité du bloc à sa place. Un
  bloc vide en queue est libéré. Une compaction budgétée en temps regroupe les blocs
  partiellement remplis (par groupe de valeurs partagées).
- *Requêtes.* Une requête déclare des exigences : données lues, écrites, optionnelles,
  absentes, étiquettes, fragments partagés, sous-systèmes. Elle garde la liste des archétypes
  qui correspondent, mise à jour **par numéro de version** (seuls les archétypes créés depuis
  la dernière fois sont testés par comparaison d'ensembles binaires). L'itération se fait
  bloc par bloc : le processeur reçoit, pour chaque bloc, des vues sur les tableaux de
  fragments demandés. Une variante parallèle distribue les blocs sur des tâches, chacune
  avec son propre tampon de commandes ; elle peut être désactivée globalement et n'est pas
  disponible pour les requêtes groupées.
- *Processeurs.* Un processeur est un objet géré qui déclare ses requêtes, un groupe
  d'ordre (avant, après, dans tel groupe), la phase de la frame où il tourne et un
  drapeau « thread de jeu obligatoire ». Un **résolveur de dépendances** construit un graphe
  à partir de ce que chaque processeur lit et écrit (fragments, étiquettes, valeurs partagées,
  sous-systèmes) et des contraintes d'ordre ; il détecte et rapporte les cycles. Les
  processeurs d'une phase sont lancés comme des tâches du graphe de tâches avec leurs
  prérequis ; les phases sont accrochées aux groupes de tick du moteur (avant physique,
  pendant, après, fin de frame). Un mode « tout en parallèle » et une file de traitement
  existent comme réglages.
- *Commandes différées.* Pendant le traitement, l'API synchrone de modification est refusée.
  Les créations, ajouts, retraits, changements de composition, écritures et destructions
  sont enregistrés dans un tampon : une instance de commande par type d'opération, qui
  accumule ses cibles. À la fin du traitement (fin de phase) le tampon est appliqué **en
  série** dans un ordre fixé par type (création, ajout, changement de composition,
  écriture, puis retrait et destruction). Deux tampons alternent pour permettre d'enregistrer
  pendant l'application.
- *Observateurs.* Des processeurs particuliers réagissent à la création et à la destruction
  d'entités, à l'ajout ou au retrait d'un type de donnée ; ils peuvent être verrouillés
  pendant l'application d'un lot (réglage désactivé par défaut car il change ce que l'observateur de
  retrait peut lire).
- *Signaux et niveaux de détail.* Un sous-système de signaux nommés prévient des entités
  (immédiatement ou avec délai). Un module de niveaux de détail calcule par entité un niveau
  selon la distance et peut diminuer le taux de tick des entités éloignées.
- *Lien avec les Actors.* Une entité peut porter une référence faible vers un Actor et un
  identifiant d'instance d'Actor ; un sous-système tient la carte Actor vers entité ; des
  processeurs de **traduction** recopient, sur le thread de jeu, la position et la vitesse
  entre composants (mouvement de personnage, capsule, composant de scène) et fragments, dans
  les deux sens, aux étapes « synchroniser le monde vers Mass » et « mettre à jour le monde depuis
  Mass ». Un module de représentation décide, par distance, si une entité est un Actor de
  haute ou de basse résolution, une instance de maillage (statique ou animé) ou rien ; un
  sous-système de création d'Actors les crée et les met en réserve avec un budget de temps par
  tick. Une relation « enfant de » (avec politique de retrait) existe comme bookkeeping.
- *Outillage.* Des commandes de journalisation (archétypes, tailles de fragments, mémoire,
  graphe de traitement), l'affichage des données d'une entité, la sélection d'une entité de
  débogage, des points d'arrêt sur un type de données, un débogueur dans l'éditeur.

Ce que cela montre : (1) pour des milliers d'entités, Unreal contourne son propre modèle
objet ; (2) l'orienté données rend à bas coût l'identité (S1, S2), l'énumération par type
(S5) et le parallélisme, mais laisse de côté nom, chemin, propriété hiérarchique, valeurs par
défaut par classe, hiérarchie de transformations (S4, S7, S10) ; (3) Mass reste **attaché au
modèle objet** : types décrits par la réflexion, processeurs et sous-systèmes en objets
gérés, phases du moteur, gestionnaire racine du GC ; (4) il n'a pas de détection de
changement de données : tous les blocs qui correspondent sont reparcourus à chaque tick ;
(5) le pont avec les Actors est une copie bidirectionnelle sur le thread de jeu ; (6) la
frontière entre Actors et entités est tracée à la main par le projet.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|---|---|---|---|---|
| sortie | création d'objet par classe, nom, parent, drapeaux, modèle | tout le moteur | par objet, rafales au chargement | un seul chemin de création, centralisé |
| sortie | recherche par nom, parent, classe, paquet | chargement, éditeur, script | souvent au chargement | passe par les tables de hachage et un verrou |
| sortie | itération sur tous les objets d'une classe (avec dérivées) | systèmes de jeu, outils | à la demande | interdit de créer des objets pendant l'itération |
| sortie | références faibles, souples | gameplay, assets | très fréquent | valider avant usage |
| sortie | description de classe et de propriétés | sérialisation, éditeur, script, réseau, GC, copie | très fréquent | voir section 6 |
| sortie | destruction logique (marquer déchet) | gameplay | par objet | la mémoire reste jusqu'au GC |
| sortie | création d'Actor, enregistrement de Component | gameplay, niveau | par entité | enveloppe de 4.1 |
| sortie | délégués : liaison, diffusion | tous | très fréquent | section 10 |
| entrée | racines externes non-objet | systèmes natifs détenant des objets | à l'enregistrement | sinon l'objet est libéré |
| entrée | rappels avant/après collecte, avant/après purge | systèmes dépendant de la durée de vie | par cycle de GC | |
| entrée | demande de collecte (complète ou incrémentale) | niveau, éditeur, console | rare | |
| entrée | écouteurs de création et de destruction d'objet | outils, profilage | par objet | sous verrou |

Services rendus au reste du moteur, que le modèle Rust devra offrir sous une autre forme
(ou expliquer qu'il n'en a plus besoin) :

- **S1 identité stable** désignant une entité, comparable et utilisable comme clé ;
- **S2 détection de référence morte** (une référence faible qui ne ressuscite pas) ;
- **S3 libération automatique** des objets orphelins (durée de vie non déterministe) ;
- **S4 recherche par nom et par hiérarchie** (chemin lisible d'une entité) ;
- **S5 énumération par type** (« tous les objets de telle classe, dérivées comprises ») ;
- **S6 description des données à l'exécution** (types, champs, métadonnées) ;
- **S7 valeurs par défaut par type** et instanciation depuis un modèle ;
- **S8 copie et duplication** profonde généralisée par la réflexion ;
- **S9 références faibles par chemin** avec chargement à la demande ;
- **S10 propriété et hiérarchie** (parent possède enfants ; paquet = unité de sauvegarde) ;
- **S11 événements** entre objets, avec nettoyage automatique à la mort du récepteur.

## 6. Modèle d'exécution

**Threads.** Le thread de jeu possède la création d'objets, la destruction, le GC et
l'immense majorité de la logique. D'autres threads (chargement asynchrone, tâches) peuvent
créer des objets : ils sont alors marqués « hors thread de jeu » et le chargeur
tient le verrou partagé du GC. Le marquage du GC est parallèle sur des workers ; la
destruction (rappels) ne l'est pas : elle a lieu sur le thread de jeu.

**Synchronisations constatées.**
- Un verrou unique protège la table globale d'objets (prise d'index, libération).
- Un verrou unique protège toutes les tables de hachage ; il est tenu pendant l'ajout aux
  cinq structures de l'objet. Pendant la collecte, le thread de jeu les verrouille en
  lecture seule globale : toute modification est fatale.
- Un verrou partagé/exclusif sépare « les threads qui manipulent des objets » du GC.
- La table des fonctions d'une classe est protégée par son propre verrou de lecture/écriture.
- Les écouteurs de création/destruction ont chacun leur verrou.

**Ordre dans une frame.** La collecte est testée après le tick du monde ; la destruction
incrémentale prend une tranche de temps par frame ; le marquage complet est, lui, une
**pause du thread de jeu** (même s'il utilise des workers). Ce qui borne cette pause, lu :
- le nombre d'objets et de références **atteignables** (le travail est proportionnel au
  graphe vivant, non aux changements) ;
- le nombre de workers effectivement disponibles, de 1 à 16 : si les threads de travail
  sont pris par d'autres tâches, le thread de jeu absorbe seul le travail ;
- la dispersion mémoire des entrées de table et des objets (prélecture partielle) ;
- le nombre de clusters atteignables (gain) et de clusters à dissoudre (coût) ;
- les rappels personnalisés « lents » traités par tranches ;
- les étapes séquentielles : nettoyage des références faibles, collecte des racines
  natives dans un premier temps, rappels avant/après ;
- l'attente du verrou exclusif tant que des threads manipulent des objets, jusqu'au
  blocage forcé après 10 tentatives repoussées ;
- l'éventuel vidage du chargement asynchrone si le réglage est actif.
Aucun budget de temps ne borne le marquage complet : seule la variante incrémentale
expérimentale (5 ms par frame par défaut) en offre un.

**Parallélisme.** Possible : marquage (plusieurs workers), préparation de références
initiales (une tâche à part), dissolution des clusters, rétrécissement des tables de hachage.
Impossible : création d'objet concurrente avec le marquage (interdite), itération sur
tables pendant une modification (fatal), appels de destruction (thread de jeu).

**Réflexion.** Les classes sont immuables après enregistrement ; leur consultation ne
verrouille pas, sauf la table des fonctions.

## 7. Mémoire

**Table globale.** Une entrée par objet vivant dans un tableau découpé en grands blocs fixes
de 65 536 entrées, avec un nombre maximal d'objets réglé au démarrage (2 millions environ
par défaut en jeu cuit, plus de 25 millions dans l'éditeur). Une entrée contient : drapeaux
internes et un petit compteur de références externes (dans un même mot de 64 bits pour des
tests sans verrou), le pointeur vers l'objet (stocké en clair sur 8 octets : une variante qui le compacte, en logeant ses bits hauts dans le mot de drapeaux, existe mais n'est activée par aucun réglage du source lu), le numéro de série pour les
références faibles, l'index de cluster. Soit 24 octets par objet en pratique (voir plus bas). Les index libérés sont réutilisés en pile (le dernier
libéré est le premier réattribué).

**Objet.** En-tête de base : table de méthodes virtuelles, drapeaux d'objet (32 bits), index
dans la table, pointeur de classe, nom (identifiant sur 8 octets), pointeur de conteneur.
Un contrôle de compilation du source (actif sous une option de la table de hachage) confirme
**40 octets** avant le premier champ de la sous-classe ; le même total découle du décompte
des membres. Une entrée de table pèse **24 octets** en configuration par défaut
(20 octets de champs, arrondis à l'alignement de 8 ; compté d'après les membres, la
compression du pointeur dans l'entrée n'est activée par aucun réglage du source). Coût de base par objet : environ 64 octets
(en-tête + entrée) plus les entrées de hachage (voir plus bas), avant toute donnée utile.

**Acteurs et composants (ordres de grandeur, estimés d'après l'inventaire des membres ; la taille
réelle n'a pas été calculée, aucun contrôle de taille n'existe dans le source). Toutes les tailles de ce bloc sont des estimations `[à vérifier]`.**
- Une fonction de tick pèse de l'ordre de 100 octets `[à vérifier]` (table virtuelle, groupes, drapeaux,
  intervalle, liste de prérequis dynamique, pointeur de données internes, nom et chaîne de
  diagnostic). Chaque composant et chaque Actor en possède une.
- Un composant de base : de l'ordre de 300 octets `[à vérifier]` (sa fonction de tick, une quarantaine de
  drapeaux d'un bit, trois délégués, des tableaux de données utilisateur, états
  d'enregistrement).
- Un composant de scène : de l'ordre de 0,7 à 1 Kio en tout `[à vérifier]`. Il ajoute la transformation
  monde (96 octets, coordonnées en double précision), les trois valeurs relatives (72 octets),
  une vitesse (24), des bornes (56), deux caches de conversion de rotation (environ 110),
  deux tableaux d'enfants, le parent, deux noms de prise, un pointeur de volume physique
  et une trentaine de drapeaux.
- Un Actor de base : de l'ordre de 1 à 2 Kio `[à vérifier]` (une fonction de tick, une soixantaine de
  drapeaux d'un bit, seize délégués multicast, une quinzaine de tableaux, ensembles et
  tables, des structures de réplication, des identifiants, des noms et chaînes).
- Un Actor simple avec une racine et un composant visible pèse donc plusieurs Kio d'objets,
  sans compter l'état de rendu, de physique et les entrées de hachage de chacun de ses
  objets. À titre de comparaison, une entité du cadre orienté données (section 4.6) pèse la
  somme de ses données plus 8 octets d'identifiant.

**Allocation.** Un objet est alloué comme un bloc unique sur le tas général : une allocation
par objet. Au chargement initial, les objets de moteur sont alloués dans un pool linéaire
permanent, jamais libéré, et peuvent être déclarés hors de portée du GC (limite réglée à 1
dans la configuration de base, c'est-à-dire pratiquement désactivé). Les objets d'une classe
ne sont pas regroupés en mémoire.

**Tables de hachage.** Cinq index auxiliaires (nom, nom+conteneur, conteneur→objets,
classe→objets, paquet→objets) tiennent des listes de seaux : une entrée supplémentaire par
index et par objet, hors de l'objet lui-même. Elles sont rétrécies périodiquement.

**Indirections sur le chemin chaud.**
- Un Actor possède une racine (pointeur) ; un Component de scène a un pointeur de parent et
  un tableau de pointeurs d'enfants ; chaque enfant est un objet séparé alloué isolément.
  Parcourir la hiérarchie = suivre un pointeur par composant, vers des blocs dispersés.
- Résoudre une référence faible : lire l'entrée de table à partir de l'index (blocs de 64 Ki :
  deux lectures indexées), comparer le numéro de série, tester le drapeau « déchet »,
  puis déréférencer le pointeur : **trois emplacements mémoire distincts** avant de lire l'objet.
- Un composant de scène stocke séparément la position, la rotation et l'échelle relatives,
  la transformation monde et un indicateur de validité : plusieurs lignes de cache par composant.
- Les propriétés sont décrites par des objets liés en liste chaînée avec des appels virtuels
  pour copier, comparer, sérialiser : un appel virtuel par propriété et par opération.

**Disposition des données.** Données de jeu en tableau-de-structures (un objet contient tous
ses champs), non en structure-de-tableaux. Aucun lien entre l'ordre en mémoire et l'ordre de
parcours du jeu.

## 8. Invariants

- **INV-1** Tout objet vivant a une entrée valide dans la table globale ; son index est
  inchangé tant qu'il vit.
- **INV-2** Un objet a un nom unique dans son conteneur (sauf exceptions documentées pour
  certains types de sous-objets).
- **INV-3** Un paquet n'a pas de conteneur ; tout autre objet en a un.
- **INV-4** Une référence faible est valide si et seulement si l'index désigne un objet
  dont le numéro de série correspond et qui n'est pas déchet. Le numéro de série n'est
  attribué qu'à la première prise de référence faible ; il est remis à zéro à la libération.
- **INV-5** Pendant le marquage, aucun objet n'est créé ni détruit ; le drapeau
  d'atteignabilité n'est modifié que par le GC.
- **INV-6** Un objet « déchet » ne doit plus être référencé : les références fortes
  détectées sont mises à zéro, les références faibles le voient comme invalide.
- **INV-7** Les racines survivent même sans référent.
- **INV-8** Un objet ne reçoit son rappel de destruction final que lorsqu'il a reçu le
  premier et déclare être prêt.
- **INV-9** Une classe a exactement un objet par défaut ; il est créé à l'enregistrement,
  parents avant enfants (tri par profondeur d'héritage).
- **INV-10** Un composant n'a de tick actif que s'il est enregistré au monde.
- **INV-11** La transformation monde d'un composant de scène est cohérente avec celle de son
  parent après propagation, sauf mouvement différé.
- **INV-12** Seules les références visibles du schéma de la classe (champs réfléchis ou
  rappels explicites) comptent pour le GC : une référence directe non déclarée n'est pas vue.

## 9. Cas limites et pièges

- **CL-1 Référence forte non déclarée.** Un pointeur nu vers un objet dans un champ non
  réfléchi n'est pas suivi : l'objet peut être libéré, laissant un pointeur pendant.
  Piège classique ; les racines non-objet doivent être déclarées par un rappel.
- **CL-2 Objet « déchet » mais existant.** Après destruction logique, l'objet reste jusqu'au
  prochain GC ; un code qui l'utilise le trouve en mémoire mais invalide. Une référence faible
  dit invalide ; un pointeur nu continue de pointer.
- **CL-3 Création pendant le GC.** Interdite (fatale) pendant l'analyse ; les rappels du
  GC doivent éviter de créer des objets.
- **CL-4 Itération sur les tables pendant la création.** Modifier une table verrouillée en
  lecture seule est fatal (message explicite).
- **CL-5 Création d'un Actor depuis un thread non jeu.** Non sûr : le service rend une
  erreur ou une assertion.
- **CL-6 Nom unique coûteux.** Sans le chemin rapide (éditeur, ou conteneur absent), la
  recherche de suffixe consulte les objets du conteneur ; la création de nombreux objets
  de même classe dans un même conteneur coûte plus à chaque nouveau.
- **CL-7 Recyclage de sous-objets.** Recréer un sous-objet de même nom peut réutiliser
  l'objet existant sans reconstruction, avec un état partiel.
- **CL-8 Destruction retardée.** Un objet dont une ressource externe (rendu) n'est pas
  prête reste dans la file de destruction frame après frame, avec avertissement au-delà
  d'un délai.
- **CL-9 Délégué diffusé pendant sa propre modification.** La liste est verrouillée pendant la
  diffusion ; les retraits sont reportés puis compactés.
- **CL-10 Mouvement d'un parent avec nombreux enfants.** Chaque déplacement propage récursivement
  à tout le sous-arbre, appelle les abonnés, marque le rendu : coût proportionnel au
  sous-arbre à chaque changement, même plusieurs fois par frame.
- **CL-11 Enfants absolus.** Un enfant entièrement en coordonnées monde est sauté, mais
  il reste dans la liste d'attache.
- **CL-12 Collecte repoussée.** Si des workers touchent des objets, la collecte est repoussée
  jusqu'à 10 fois puis imposée en bloquant : une saccade imprévisible.
- **CL-13 Collecte demandée pendant un chargement asynchrone.** Refusée par défaut ou
  forcée à vider le chargement : un des deux coûts est payé.
- **CL-14 Chargement des classes.** Les objets par défaut de toutes les classes sont créés
  au démarrage ; le coût de démarrage croît avec le nombre de classes.
- **CL-15 Pause variable selon la disponibilité des workers.** Le marquage utilise les
  threads de travail du moteur ; s'ils sont occupés, le thread de jeu absorbe seul le travail.
  Une même scène donne donc des pauses différentes selon la charge du reste du moteur.
- **CL-16 Dissolution en cascade de clusters.** Un objet d'un cluster référencé de
  l'extérieur alors que sa racine meurt dissout le cluster, puis tous ceux qui le
  référencent : l'optimisation se perd par à-coups et son coût surgit pendant la collecte.
- **CL-17 Entités Mass : API synchrone interdite pendant le traitement.** Créer, détruire ou
  changer la composition d'une entité pendant l'exécution d'un processeur est refusé par un
  contrôle ; il faut passer par le tampon de commandes différées, dont l'effet n'est visible
  qu'à son application (fin de phase).
- **CL-18 Entités Mass : l'ordre n'est pas stable.** Retirer une entité recopie la dernière
  de son bloc à sa place ; changer sa composition recopie toutes ses données d'un archétype à
  un autre. Un code qui retient une position ou un ordre se trompe ; seul l'identifiant
  (index + numéro de série) est stable.
- **CL-19 Entités Mass : fragmentation par valeurs partagées.** Les blocs d'un archétype sont
  groupés par valeur de fragment partagé ; beaucoup de valeurs distinctes donnent beaucoup de
  blocs peu remplis, que seule une compaction explicite (budgétée en temps) regroupe.
- **CL-20 Passerelle Mass-Actor.** Une entité liée à un Actor garde une référence faible vers
  lui ; les traductions de données entre composants et fragments tournent sur le thread de
  jeu uniquement ; la création d'Actors pour entités est étalée par budget de temps.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|---|---|---|---|
| Création d'objet : une allocation | allocation | par objet | nombre d'objets |
| Prise d'index sous verrou global | verrou | par objet | nombre de threads créateurs |
| Notification des écouteurs de création | verrou, appels virtuels | par objet | nombre d'écouteurs |
| Ajout à 3 à 5 index de hachage sous un verrou unique | verrou, allocation, indirection | par objet nommé | nombre d'objets ; contention entre threads |
| Nom unique (hors chemin rapide) | travail inutile | par création sans nom | nombre d'objets de même classe dans le même conteneur |
| Copie des propriétés depuis le modèle | appels virtuels | par objet | nombre de propriétés par classe |
| Instanciation des sous-objets | allocation | par Actor / composant | nombre de composants |
| Marquage : échange du sens du bit (O(1)) puis marquage des racines | thread | par cycle | nombre de racines |
| Balayage de toute la table si drapeau de conservation | travail inutile | par cycle | nombre total d'objets |
| Propagation des références | indirection, défauts de cache | par cycle | objets et références vivants |
| Pause du thread de jeu pendant le marquage et l'attente du verrou | verrou | par cycle | taille du graphe ; parallélisme |
| Destruction : rappels sur le thread de jeu | thread | par objet mort, tranche de 2 ms | nombre de morts |
| Ressources non prêtes qui reviennent en file | travail inutile | par frame | nombre de ressources en attente |
| Résolution d'une référence faible | indirection | chaque accès | accès |
| Résolution d'une référence souple (chemin) | recherche par nom | accès non résolu | nombre d'accès ; longueur du chemin |
| Itération sur les propriétés | appels virtuels | par opération réfléchie | propriétés × objets |
| Diffusion d'un délégué | indirection, parfois allocation | par appel | nombre d'abonnés |
| Propagation de transformation | indirection | par déplacement | taille du sous-arbre |
| Enregistrement d'un composant | allocation, état externe | par composant | nombre de composants |
| Pas de coût de GC amorti dans la frame | pause | un cycle complet par minute environ | taille du monde |
| Lecture de l'entrée de table et du drapeau de chaque objet référencé pendant le marquage | indirection, défaut de cache | par référence atteinte | nombre de références ; dispersion mémoire |
| Vol de travail entre workers (chacun tente chez tous les autres) | thread, atomique | fin de marquage, déséquilibre | carré du nombre de workers (borne 16) |
| Nettoyage des références faibles après marquage | thread (séquentiel) | par cycle | nombre de références faibles enregistrées |
| Dissolution de clusters | travail inutile | par cycle, en cascade | nombre de clusters touchés |
| Mass : recopie des données d'une entité entre archétypes | travail, mémoire | par changement de composition | nombre de fragments et d'entités modifiées |
| Mass : table entité vers emplacement par archétype | indirection, hachage | par accès hors itération par bloc | nombre d'entités |
| Mass : application des commandes différées, en série | thread (jeu), allocation d'objets de commande | fin de chaque phase | nombre de commandes ; nombre de types de commande |
| Mass : parcours de tous les blocs qui correspondent à la requête | travail inutile | chaque tick de chaque processeur | nombre d'entités ; aucune détection de changement |
| Mass : copie entre composants d'Actors et fragments | thread (jeu), indirection | chaque tick, pour les entités liées | nombre d'entités liées à un Actor |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| `OBJ-F1` | Graphe de pointeurs avec libération par atteignabilité | durée de vie décidée par la traversée du graphe depuis des racines | pause périodique dont la durée suit la taille du monde ; durée de vie non déterministe ; dépendance à la discipline des déclarations de références | D1 | haute |
| `OBJ-F2` | Le GC refait tout à chaque cycle | aucune détection de changement : le marquage parcourt tout le graphe vivant | coût indépendant de l'activité ; une scène immobile paie un cycle complet périodique | D16 | haute |
| `OBJ-F3` | Pause du thread de jeu pendant le marquage | verrou exclusif ; attente des workers ; marquage incrémental expérimental et désactivé | saccade ; collecte repoussée puis forcée en bloquant | D1, D15 | haute |
| `OBJ-F4` | Verrous globaux uniques | un verrou pour la table d'objets, un pour tous les index de hachage, un pour les écouteurs | contention dès qu'on crée des objets en parallèle ; le parallélisme de création est entravé | hors liste (D2 en partie) | moyenne |
| `OBJ-F5` | Création d'objet lourde | allocation unique + prise d'index sous verrou + ajout à 3-5 index + recherche de nom + copie virtuelle de propriétés + initialisation de sous-objets | coût élevé par objet, mal adapté à des milliers de créations par frame | D4 | haute |
| `OBJ-F6` | Une allocation de tas par objet | bloc alloué individuellement, sans regroupement par classe | dispersion mémoire, fragmentation, parcours défavorable au cache | D4, D1 | haute |
| `OBJ-F7` | Hiérarchie de scène en pointeurs | chaque composant est un objet séparé, parent et enfants par pointeur | indirections et défauts de cache sur le parcours des objets de jeu ; parcours récursif | D1 | haute |
| `OBJ-F8` | Propagation de transformation immédiate et récursive | chaque changement relance bornes, abonnés, rendu et sous-arbre | travail refait à chaque mouvement, parfois plusieurs fois par frame ; l'atténuation (mouvement différé) est optionnelle | D16, D4 | moyenne |
| `OBJ-F9` | Réflexion lourde au runtime pour des usages variés | chaque propriété est un objet avec une trentaine de méthodes virtuelles ; schéma de GC, sérialisation, copie, réseau, éditeur en dérivent | consommation mémoire de métadonnées ; appels virtuels sur le chemin de copie et de création ; un seul mécanisme porte beaucoup de responsabilités | D5 | haute |
| `OBJ-F10` | Génération de code avant compilation | les métadonnées viennent d'un outil externe qui lit les en-têtes et produit du code d'enregistrement | étape de build supplémentaire ; code généré volumineux ; coût de démarrage (enregistrement de toutes les classes, création de tous les objets par défaut) | D5, D14 | moyenne |
| `OBJ-F11` | Références non déclarées invisibles au GC | seuls les champs réfléchis ou les rappels explicites sont suivis | pointeurs pendants silencieux | D1 | haute |
| `OBJ-F12` | Sensibilité de la destruction aux ressources externes | destruction finale conditionnée à la fin de ressources (rendu), file revisitée à chaque frame | travail répété ; fuite apparente temporaire | D16 | basse |
| `OBJ-F13` | Tick par composant | chaque composant avec tick est une entrée séparée inscrite au monde | dispersion ; coût par composant même quand rien ne change (détail dans `core-boucle-de-frame`) | D16, D2 | moyenne |
| `OBJ-F14` | Taille d'objet et d'entrée de table non maîtrisées | l'en-tête d'objet, l'entrée de table et les champs d'Actor s'ajoutent à chaque entité | surcoût par entité : 64 octets minimum avant toute donnée, de l'ordre de 1 à 2 Kio pour un Actor, 0,7 à 1 Kio pour un composant de scène, ces deux ordres de grandeur étant des estimations non vérifiées `[à vérifier]` (section 7) ; seuls les 64 octets sont établis | D1, D4 | moyenne |
| `OBJ-F15` | Délégués à liste dynamique | chaque diffusion parcourt un tableau d'appels indirects ; liaison par objet faible + nom de fonction pour la version réfléchie | indirection et recherche de fonction par nom au moment de l'appel réfléchi | D4 | basse |
| `OBJ-F16` | Parallélisme du marquage plafonné et sans garantie | vol de travail tous-vers-tous, borne de 16 workers, dépend des threads de travail partagés avec le reste du moteur ; le thread de jeu peut finir seul | la pause ne diminue plus au-delà de 16 cœurs ; elle varie avec la charge des autres tâches | D2, D15 | moyenne |
| `OBJ-F17` | Étapes séquentielles et rappels dans la pause | nettoyage des références faibles en série ; rappels personnalisés de parcours traités par tranches ; collecte des racines natives | part incompressible de la pause, croissante avec le nombre de références faibles et de racines natives | D1 | basse |
| `OBJ-F18` | Optimisation par clusters inopérante en configuration de base | clusters issus des assets et des Actors désactivés ; pool hors GC réglé à une seule entrée ; dissolution en cascade si une référence externe | le GC parcourt tous les objets individuellement ; le gain annoncé n'est pas acquis | D1, D16 | moyenne |
| `OBJ-F19` | Mass : aucune détection de changement | les processeurs reparcourent tous les blocs qui correspondent à leur requête à chaque tick ; seuls des signaux nommés (avec délai) et un taux de tick variable par niveau de détail atténuent | une population immobile coûte autant que mobile ; le travail inutile est déplacé, non supprimé | D16 | haute |
| `OBJ-F20` | Mass : dépend du modèle objet qu'il prétend contourner | types de données décrits par la réflexion (taille, alignement, copie) ; processeurs et sous-systèmes sont des objets gérés ; le gestionnaire est une racine du GC | le cadre hérite du coût de démarrage, des verrous et de la dispersion du modèle objet ; l'orienté données n'est pas réalisé de bout en bout | D1, D5 | moyenne |
| `OBJ-F21` | Mass : changement de composition = recopie complète | ajouter ou retirer une donnée déplace l'entité vers un autre archétype et recopie toutes ses données ; ordre non stable (retrait par recopie de la dernière entité) ; table d'emplacements par hachage | coût proportionnel à la taille de l'entité par changement ; les états transitoires fréquents sont chers | D4 | moyenne |
| `OBJ-F22` | Mass : commandes différées sérialisées et allouées | une instance de commande (objet virtuel alloué) par type, appliquée en série sur le thread de jeu en fin de phase, triée par type ; API synchrone interdite pendant le traitement | goulot de fin de phase ; latence d'un changement jusqu'à la fin de phase ; allocations par frame | D4, D2 | moyenne |
| `OBJ-F23` | Mass : passerelle avec le monde des Actors coûteuse et mono-thread | traductions de données entre composants et fragments exécutées sur le thread de jeu ; carte entité vers Actor ; création d'Actors étalée par budget de temps ; phases accrochées aux groupes de tick du moteur | les deux mondes se synchronisent par copie à chaque tick ; un projet doit arbitrer à la main quelles entités sont des Actors | D2, D1 | moyenne |
| `OBJ-F24` | Mass : adoption partielle | pas de hiérarchie de transformations propagée par le cadre (seule une relation parent-enfant de bookkeeping a été vue) [lu en surface] ; pas de nom, de chemin ni de valeurs par défaut par classe | les services S4, S7, S10 restent côté objets | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Libération différée par marquage** comme seule voie de libération : héritage d'un modèle
  d'objets de script ; le coût devient une pause ou une tranche de temps par frame.
- **Mélanger identité, nom, propriété, chargement, réflexion et durée de vie dans un seul objet
  de base.** Tout objet paie pour tout service même s'il n'en utilise qu'un.
- **Table de hachage globale par nom.** Recherche par nom comme service de bas niveau,
  maintenue pour chaque objet même s'il n'est jamais recherché.
- **Création d'objet interdite pendant le GC et pendant l'itération.** Contrainte née des
  structures partagées ; des erreurs fatales à l'exécution plutôt que des garanties statiques.
- **Nom unique fabriqué par suffixe numérique avec un chemin rapide qui abandonne
  l'unicité.** Deux comportements différents selon le contexte (éditeur ou jeu cuit).
- **Sous-objets par défaut et modèle de classe copiés à chaque instance** : copie propriété
  par propriété à la création, au lieu de partager ce qui n'a pas changé.
- **Propagation immédiate de la transformation** avec abonnés, rendu et physique appelés
  de manière synchrone dans le setter.
- **Le marquage incrémental expérimental** : signe que la pause n'a pas été résolue de façon
  fiable.
- **Création de clusters désactivée par défaut pour les Actors et les assets** : l'optimisation
  existe mais n'est pas utilisée en configuration de base (lu).
- **Un pool permanent « hors GC » réglé à une seule entrée** : mécanisme prévu pour réduire le
  coût du GC, inutilisé par défaut.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Références faibles par index et numéro de série** : sûres, peu coûteuses, à détection
  de réutilisation. C'est exactement l'idée d'un identifiant générationnel.
- **Séparation entre destruction logique (marquer déchet) et libération mémoire.** Les
  références faibles voient immédiatement l'invalidité.
- **Schéma de références précalculé par classe** pour le GC : parcourir des décalages plutôt que
  des propriétés une à une.
- **Marquage parallèle** et **échange du sens du bit d'atteignabilité** en temps constant.
- **Destruction étalée avec limite de temps par frame** : principe d'une destruction
  amortie.
- **Références souples par chemin, chargeables à la demande** : indispensable pour des mondes
  grands.
- **Objet par défaut de classe et sous-objets par défaut** : valeurs par défaut centralisées,
  héritage de configuration, édition par surcharge.
- **Description à l'exécution des types** pour l'éditeur, la sérialisation tolérante à
  l'évolution des versions, la copie générique, les outils.
- **Identité hiérarchique par chemin** (paquet, conteneur, nom) lisible par un humain et par un outil.
- **Délégués avec nettoyage automatique** quand le récepteur meurt.
- **Cadre Mass** : identifiant 64 bits index + série, archétypes en blocs de 128 Kio en
  structure-de-tableaux, requêtes qui mettent à jour leur liste d'archétypes par version,
  graphe de dépendances calculé à partir de ce que chaque traitement lit et écrit, commandes
  différées regroupées par type et appliquées dans un ordre fixe, compaction budgétée,
  niveaux de détail avec taux de tick variable, création d'Actors étalée par budget de
  temps, outillage de journalisation. Ce sont des idées à égaler.
- **Rappels d'avant et d'après collecte** : points d'accroche utiles pour des systèmes dont la
  durée de vie dépend de celle d'objets.

## 14. Exigences et questions pour le design

**Exigences.**

- **EX-1** Fournir une identité d'entité stable, comparable, sans coût mémoire notable et
  détectant la réutilisation (S1, S2).
- **EX-2** Ne pas imposer de pause de durée liée à la taille du monde ; si une libération
  différée existe, elle doit avoir un coût borné par frame (OBJ-F1, OBJ-F3).
- **EX-3** Un monde immobile ne doit déclencher aucun travail de libération ni de marquage
  proportionnel à sa taille (OBJ-F2).
- **EX-4** Créer des milliers d'entités par frame sans allocation de tas individuelle, sans
  verrou global et sans recherche de nom (OBJ-F4, F5, F6).
- **EX-5** Le parcours des entités de jeu doit être linéaire en mémoire pour les données
  chaudes (OBJ-F7).
- **EX-6** Les transformations hiérarchiques doivent éviter la propagation récursive
  immédiate par déplacement ; le résultat doit rester cohérent à un point de synchronisation
  défini (OBJ-F8).
- **EX-7** Offrir une description des types pour les consommateurs qui en ont besoin
  (sérialisation, éditeur, réseau, script) sans payer ce coût dans les chemins chauds
  (OBJ-F9). Les métadonnées éditeur ne doivent pas exister dans le jeu final.
- **EX-8** Offrir des valeurs par défaut par type et une instanciation depuis un modèle,
  avec instances qui ne copient que les différences si c'est utile.
- **EX-9** Offrir des références souples par chemin à des ressources non chargées (S9), avec
  un état « non chargée » explicite.
- **EX-10** Offrir une hiérarchie de scène avec parent, enfants, transformations locale et
  monde, et un état « sale » qui évite le travail quand rien ne bouge.
- **EX-11** Offrir des événements entre systèmes, avec abonnement et retrait propres, dont
  le coût par diffusion est borné et sans allocation dans le chemin chaud.
- **EX-12** Les références invalides doivent être détectées à l'accès, jamais suivies.
- **EX-13** Garantir qu'une entité détruite ne peut plus être atteinte par un identifiant
  conservé.
- **EX-15** Si le système prévoit une libération différée, son coût par frame doit être
  budgétable et indépendant du nombre de threads de travail disponibles ; le travail du
  marquage ne doit pas croître comme le carré du nombre de workers (OBJ-F16).
- **EX-16** Les changements de composition d'une entité doivent avoir un coût qui ne soit pas
  proportionnel à la taille totale de ses données quand le changement est un simple état
  (OBJ-F21).
- **EX-17** Un système orienté données doit pouvoir ne rien faire quand rien n'a changé :
  exposer un moyen de savoir ce qui a changé ou de ne parcourir que ce qui est actif
  (OBJ-F19).
- **EX-18** L'orienté données ne doit pas dépendre d'un modèle objet géré : ni types décrits
  par un modèle de réflexion lourd, ni traitements en objets gérés, ni racine de GC
  (OBJ-F20).
- **EX-19** Les modifications différées doivent avoir un ordre d'application défini, une
  visibilité définie (à quel point de la frame elles deviennent lisibles) et un coût sans
  allocation individuelle par commande (OBJ-F22).
- **EX-20** Si deux représentations d'une entité coexistent (objet riche et entité légère),
  la synchronisation doit avoir un sens de propriété par donnée, éviter la copie
  bidirectionnelle à chaque tick et pouvoir tourner hors du thread de jeu (OBJ-F23).
- **EX-14** Si un chemin lisible par un humain est utile (éditeur, outils, scène), il doit
  être calculé ou stocké à part, sans coût pour les entités qui n'en ont pas besoin.

**Questions.**

- **Q-1** Quels services parmi S1-S11 sont réellement nécessaires pour une entité de jeu pure
  (ex. projectile), et lesquels ne le sont que pour les objets lourds (assets, niveau) ?
- **Q-2** La libération d'un asset partagé (compté, chargé à la demande) suit-elle les mêmes
  règles que celle d'une entité ?
- **Q-3** Quelle forme de durée de vie convient aux ressources externes dont la libération
  dépend d'un autre thread (rendu) ?
- **Q-4** Quelle granularité pour l'identité hiérarchique : par entité, par scène, par asset ?
- **Q-5** Où s'arrête la réflexion nécessaire : éditeur seul, ou aussi réseau et
  sérialisation du jeu cuit ?
- **Q-6** Comment représenter les modèles de classe (valeurs par défaut) quand les types
  sont connus à la compilation ?
- **Q-7** Quel est le contrat de l'événement : synchrone, différé à une frontière, ou les deux ?
- **Q-8** Que fait une référence à une entité détruite entre sa mort et son retrait des
  structures (visible mais invalide) ?
- **Q-9** Comment une entité de jeu référence-t-elle un asset sans le posséder, sans compteur
  partagé ni ramasse-miettes ?
- **Q-10** Les « fragments partagés » (donnée commune à un groupe) et « de bloc » (donnée par
  bloc) répondent à un besoin réel : lequel, et comment le satisfaire sans grouper les blocs
  par valeur ?
- **Q-11** Les éléments épars (données rares hors des tableaux denses) valent-ils leur
  complexité face à des archétypes plus nombreux ?
- **Q-12** Quelle taille de bloc de stockage (celle d'Unreal est de 128 Kio) selon la machine
  de référence et les tailles d'entités visées ?
- **Q-13** Les niveaux de détail et le taux de tick variable appartiennent-ils au socle
  d'entités ou à un système au-dessus ?
- **Q-14** Quelle hiérarchie de transformations pour des entités légères, puisque Mass n'en
  propage pas ?

## 15. Limites de cette spec

Ce qui reste hors d'atteinte ou incertain après la seconde lecture :

- **Compaction du pointeur dans la table d'objets** : tranchée par lecture : le pointeur est stocké en clair par défaut ; la variante compactée n'est activée par aucun réglage du source lu (la présence éventuelle d'un réglage dans un projet n'est pas lue).

- **Outil de génération de code d'en-têtes** : non lu ; son rôle (produire le code
  d'enregistrement des classes, propriétés et fonctions avant compilation) est déduit
  des API d'enregistrement compilées et de l'ordre de démarrage lu [à vérifier : détail
  de ce qui est généré].
- **Ce qui manque pour le design `scene.md` (DEC-066)** : le mécanisme de versions et de migration d'un document (comment un fichier ancien se relit après un changement de forme) ; les compositions réutilisables et leurs variantes (un ensemble d'objets assemblé une fois, instancié plusieurs fois, avec des écarts locaux) ; les identités stables à travers un renommage ou une fusion ; le chargement sans blocage. `assets-registre-et-cook.md` en traite en partie (identité des assets, redirections après renommage) et `assets-chargement-et-streaming.md` aussi (chargement asynchrone, format de propriétés sans étiquettes) ; ni l'un ni l'autre ne décrit la migration de versions d'un document, ni les compositions réutilisables et leurs variantes `[à vérifier]`. Ces quatre points sont à lire dans le source, en s'appuyant sur ces deux specs, avant `scene.md`.
- **Réplication et positions `f64`** : la réplication et les positions en double précision (D12, demandées à `ecs.md`) ne sont pas couvertes ici ; elles le sont dans `reseau.md` et `monde.md`.
- **Sérialisation des propriétés, réplication, instanciation de composants de Blueprint,
  éditeur de propriétés** : relèvent d'`assets-*`, `reseau`, `script`, `editeur`.
- **Références souples** : mécanisme lu par ses types (chemin plus référence faible de cache,
  résolution par le chemin si le cache est invalide) ; la résolution détaillée et le
  chargement à la demande relèvent d'`assets-*` [à vérifier].
- **Tailles d'Actor et de composants** : ordres de grandeur dérivés de l'inventaire des membres,
  non de la taille compilée ; seules les tailles de l'en-tête d'objet (40 octets) et de
  l'entrée de table (24 octets) sont fondées sur le décompte des champs et un contrôle de
  compilation.
- **Marquage incrémental** : lu pour son déclenchement, sa limite de temps et sa suspension ;
  la gestion des mutations pendant la suspension n'est pas approfondie.
- **Effet réel des clusters sur un jeu cuit** : critères lus ; le gain mesuré dépend du
  projet, et la configuration de base les désactive pour assets et Actors.
- **Mass** : lu en profondeur pour le stockage, les requêtes, l'exécution, les commandes
  différées, les observateurs, les signaux et le lien avec les Actors. Non lu : la
  réplication de Mass, les modules de mouvement, de navigation, d'objets intelligents, de
  génération, la mise à jour par lots des maillages instanciés, le détail du résolveur de
  dépendances (algorithme de tri).
- **Plateformes** : lecture orientée jeu cuit et éditeur sur postes de bureau ; les chemins
  spécifiques aux autres plateformes ne sont pas lus. La valeur de 2 millions d'objets maximum
  est le défaut du code pour le jeu cuit ; la configuration de base ne fixe que la valeur de
  l'éditeur.
- **Dépendances** : la propagation des transformations touche le rendu et la physique ; ces
  parties relèvent d'autres specs. Le tick relève de `core-boucle-de-frame`.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Inventaire de ce qu'un utilisateur ou un outil
peut déclencher ou lire sur ce système dans UE. Seul le canal console est inventorié à partir
du code ; la couverture des modules de contrôle à distance (optionnels) n'a pas été lue
[à vérifier].

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Déclencher une collecte complète ou incrémentale | action | console, code, éditeur (menu) | oui | sortie textuelle, pas de résultat structuré |
| Tenter une collecte non bloquante | action | console, code | oui | |
| Forcer une collecte à chaque frame, en continu, ou pendant le chargement (test) | réglage | console | oui | diagnostic ; hors builds finaux |
| Intervalle de collecte automatique | réglage | console, fichier de configuration, réglages du projet (éditeur) | oui | trois canaux pour une même valeur |
| Parallélisme du GC, destruction incrémentale, taille minimale de cluster, clusters d'assets et d'Actors | réglage | console, configuration, réglages du projet | oui | |
| Marquage incrémental et son budget par frame | réglage | console, code | oui | expérimental |
| Budget de temps de destruction par frame (normal et mémoire basse) | réglage | console | oui | |
| Nombre de tentatives avant collecte forcée, vidage du chargement avant collecte | réglage | console, configuration | oui | |
| Nombre maximal d'objets, taille du pool hors GC | réglage | configuration seulement, avant démarrage | partiel | non modifiable à chaud |
| Journaliser les statistiques d'un cycle | action / lecture | console, réglage, journal | oui | texte non structuré |
| Afficher la mémoire utilisée par le GC | lecture | console | oui | texte |
| Rétrécir les tables de hachage | action | console | oui | |
| Lire la valeur d'une propriété de l'objet par défaut d'une classe | lecture | console (commande d'inspection), éditeur | oui | texte |
| Lire une propriété de tous les objets d'une classe, avec filtre de conteneur | lecture | console (commande d'inspection) | oui | texte ; une partie de ces commandes n'existe pas dans les builds finaux |
| Écrire une propriété d'une classe ou d'un objet par nom | action | console (deux variantes, avec ou sans notification d'édition), éditeur, script | oui | pas de transaction d'annulation par la console [à vérifier] |
| Lister les propriétés, les fonctions d'une classe | lecture | console | oui | texte ; hors builds finaux pour les fonctions |
| Lister les objets avec filtre par classe, conteneur, paquet, avec statistiques de nombre et de taille | lecture | console, éditeur (fenêtres de statistiques) | oui | texte |
| Mémoriser l'ensemble courant d'objets pour ne lister ensuite que les nouveaux ; l'oublier | action | console | oui | outil de recherche de fuite, état caché dans la session |
| Lister classes, dépendances, références vers un objet, référence unique, drapeaux | lecture | console | oui | texte |
| Chaîne de références qui retient un objet | lecture | console, code, éditeur | oui | diagnostic de fuite |
| Lister les clusters, trouver ceux qui sont périmés, trouver les références vers un cluster, suggérer des clusters | lecture | console | oui | texte |
| Historique de GC et suivi des références vers des objets déchets | lecture | console, outils de profilage | partiel | builds non finaux |
| Générer et supprimer des données de stress de marquage | action | console | oui | test interne |
| Début et fin de collecte, avant/après purge, avant/après destruction | événement | code (délégués) | non | un client distant ne peut pas s'abonner |
| Création et destruction d'objet | événement | code (écouteurs) | non | |
| Créer un objet, un Actor, un composant | action | code, éditeur (placer, glisser), script, console pour un cas restreint | partiel | pas de commande générique typée [à vérifier] |
| Détruire un Actor | action | code, script, éditeur | partiel | |
| Lire l'arbre Actors et composants d'un niveau | lecture | éditeur (panneaux), code | non (pas de commande console lue) | |
| Appeler une fonction réfléchie par nom | action | script, console pour des fonctions marquées | partiel | |
| Attacher, détacher un composant, changer une transformation, activer ou non un tick | action | code, script, éditeur | partiel | |
| Lire la transformation d'un composant | lecture | code, script, éditeur | partiel | |
| Journaliser archétypes, tailles de fragments, fragments connus, mémoire de Mass | lecture | console | oui | texte |
| Afficher le graphe de traitement de Mass (ancien et nouveau) | lecture | console | oui | texte |
| Afficher les données d'une entité Mass | lecture | console | oui | |
| Choisir, étendre, réinitialiser l'entité ou la plage d'entités de débogage ; détruire l'entité de débogage | action | console | oui | |
| Poser, retirer un point d'arrêt sur un type de donnée Mass | action | console, code | oui | |
| Parallélisme des requêtes, traitement entièrement parallèle, exécution des processeurs en ligne, file de traitement, requêtes remises en cache, verrouillage des observateurs pendant l'application | réglage | console | oui | réglages de diagnostic |
| Compaction des entités | action | code seulement [à vérifier] | non | aucune commande console lue |
| Signaler des entités (immédiat ou avec délai), s'abonner à un signal | action / événement | code | non | |
| Création, destruction, changement de composition d'entités | action | code, commandes différées, traits de configuration (éditeur) | partiel | pas de commande console générique |

**Trous constatés** (à ne pas reproduire) :

- Les **événements du modèle objet** (cycle de collecte, création, destruction) et les
  **signaux de Mass** ne sont accessibles que par du code natif : aucun abonnement possible
  pour un outil externe.
- Les **sorties de diagnostic** sont du texte libre pour humains, sans forme structurée
  stable, avec des noms de commandes hétérogènes entre le modèle objet et Mass.
- Le **nombre maximal d'objets** et les réglages de démarrage ne se changent qu'avant le démarrage.
- La **découverte** (lister les commandes, leurs arguments, les types) passe par l'éditeur ou
  le code ; aucune commande ne décrit ses propres arguments sous forme de schéma.
- La **création et la destruction d'entités** et la lecture de l'arbre d'une scène n'ont pas de
  commande console générique typée ; elles passent par du code, du script ou l'interface.
- Une partie des commandes d'inspection est **absente des builds finaux** : un outil ne peut
  pas compter dessus pour piloter un jeu livré.
- La commande d'écriture de propriété passe par le texte et la réflexion, sans retour typé ni
  essai à blanc.
- Le **contrôle à distance** par propriétés est un module optionnel dont la couverture n'a pas
  été lue [à vérifier] ; renvoi à la spec de pilotage et d'automatisation.
