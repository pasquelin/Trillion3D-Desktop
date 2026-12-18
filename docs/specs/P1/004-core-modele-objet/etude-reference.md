# Spec — Modèle objet (UObject, GC, réflexion, Actors et Components)

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-17 |
| **Modules UE parcourus** | CoreUObject (dont versions de document, redirections, annulation), Engine (parties Actor, Component, monde, Level Instance, composants hérités des Blueprints, chargement d'un niveau), Core (délégués, versions par domaine), l'app de référenceEd (annulation, réinstanciation), outil de génération de code (survol), MassEntity et MassGameplay (lecture) |
| **Design associé** | `docs/specs/P1/004-core-modele-objet/spec-technique/ecs.md`, `docs/specs/P1/006-monde/spec-technique/scene.md` |

## 1. Périmètre

Cette spec décrit le modèle objet de l'app de référence tel que le reste du moteur le vit : l'identité
et le cycle de vie des objets, le ramasse-miettes (GC), la réflexion exécutée au runtime,
les références entre objets, les Actors et leurs Components, les délégués, et, en regard,
le cadre d'entités orienté données Mass. Elle dit quels services ce modèle rend, pour que
l'ECS du moteur Rust puisse les rendre autrement ou décider de s'en passer.

Elle décrit aussi, pour le design de la scène (`scene.md`), ce que l'app de référence fait de trois sujets
qui touchent un document de monde : les versions d'un document et la relecture d'un fichier
ancien (4.7), les compositions réutilisables et leurs surcharges (4.8), les identités qui
survivent ou non à un renommage, un déplacement, une copie et une fusion (4.9), ainsi que la
mise en place d'un niveau chargé sans bloquer la frame (4.10). Le format binaire des paquets
et la mécanique de chargement sont dans les specs `assets-*` ; on n'en reprend ici que ce qui
conditionne ces trois sujets.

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
| (pas de terme public) | version par domaine | un numéro par sous-système (rendu, animation, monde…), noté dans l'en-tête d'un document avec une clé de 128 bits |
| (pas de terme public) | version globale du format | deux séries de numéros : l'ancienne (jusqu'à 522) et la série UE5 (à partir de 1000) |
| Core Redirects | table de renommages déclarés | classes, structures, énumérations, fonctions, propriétés, paquets ; lue dans la configuration |
| Redirector | objet-marqueur laissé à l'ancien emplacement | décrit dans `assets-registre-et-cook` |
| Blueprint | classe de jeu assemblée par données | arbre de composants modèles, héritable ; ses instances ne stockent que leurs écarts |
| Level Instance | niveau réutilisé comme objet placé | un niveau-source instancié plusieurs fois, éventuellement imbriqué |
| Packed Level Actor | Level Instance figé en maillages instanciés | variante de Level Instance |
| World Partition | monde découpé en cellules chargées à la demande | tient un descripteur léger par Actor |
| One File Per Actor | un fichier de document par Actor | pour que plusieurs auteurs éditent le même niveau |
| (pas de terme public) | identifiant d'édition de l'Actor, sur 128 bits | identité d'édition d'un Actor, distincte de son nom |
| Transaction (annulation) | groupe de modifications défaisable | l'éditeur seulement |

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

Mass est la réponse de l'app de référence à ses propres limites sur le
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
  partiellement remplis (par groupe de valeurs partagées). Elle n'est pas une commande : elle
  tourne seule, au début de la phase d'avant-physique de chaque frame, tant qu'un réglage de
  projet la permet (activé par défaut dans le code ; aucune valeur dans la configuration de
  base) et qu'une variable de console de triche ne l'a pas coupée ; sa tranche est de 5 ms
  par frame (valeur du code).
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
  Mass ». La position d'une entité est **un seul fragment de transformation**, sans parent ni
  coordonnées locales : aucune hiérarchie de transformations n'a été trouvée dans le cadre
  d'entités, dans ses modules, ni dans l'extension de gameplay (recherche du parent, de la
  transformation locale et d'une hiérarchie dans ces sources). Un module de représentation
  décide, par distance, si une entité est un Actor de haute ou de basse résolution, une instance de maillage (statique ou animé) ou rien ; un
  sous-système de création d'Actors les crée et les met en réserve avec un budget de temps par
  tick. Une relation « enfant de » (avec politique de retrait) existe comme bookkeeping.
- *Outillage.* Des commandes de journalisation (archétypes, tailles de fragments, mémoire,
  graphe de traitement), l'affichage des données d'une entité, la sélection d'une entité de
  débogage, des points d'arrêt sur un type de données, un débogueur dans l'éditeur.

Ce que cela montre : (1) pour des milliers d'entités, l'app de référence contourne son propre modèle
objet ; (2) l'orienté données rend à bas coût l'identité (S1, S2), l'énumération par type
(S5) et le parallélisme, mais laisse de côté nom, chemin, propriété hiérarchique, valeurs par
défaut par classe, hiérarchie de transformations (S4, S7, S10) ; (3) Mass reste **attaché au
modèle objet** : types décrits par la réflexion, processeurs et sous-systèmes en objets
gérés, phases du moteur, gestionnaire racine du GC ; (4) il n'a pas de détection de
changement de données : tous les blocs qui correspondent sont reparcourus à chaque tick ;
(5) le pont avec les Actors est une copie bidirectionnelle sur le thread de jeu ; (6) la
frontière entre Actors et entités est tracée à la main par le projet.

### 4.7 Relire un document enregistré par une version plus ancienne

Flux suivi : un fichier de document (paquet) enregistré il y a longtemps est ouvert par un
programme dont le code a changé depuis. Les assets reprennent ce flux côté chargement ; on
décrit ici ce que la forme des données et ses versions imposent.

1. **Ce que l'en-tête déclare.** Un marqueur de reconnaissance ; la version globale du format
   (deux séries de numéros : l'ancienne, qui s'arrête à 522, et celle d'UE5, qui commence à
   1000 et compte environ vingt étapes dans le source lu) plus un numéro pour les licenciés ;
   la version du moteur qui a enregistré et celle avec laquelle le document est déclaré
   compatible ; la liste des **versions par domaine** que le document a effectivement
   utilisées (un sous-système déclare l'usage d'un domaine au moment d'écrire ; les domaines
   non utilisés ne sont pas notés) ; des drapeaux, dont « sans version » et « propriétés sans
   étiquettes » (les deux sont posés par le cook ; le second est le réglage par défaut des
   plateformes cuites, voir `assets-chargement-et-streaming`).
2. **Ce que la lecture refuse, tolère ou n'examine pas.**
   - *Refus du document entier, sans lecture partielle* : marqueur absent ; version globale
     plus ancienne que la borne basse (214 de l'ancienne série, constante du code) ; version
     du moteur déclarée compatible plus récente que le programme ; version globale ou version
     de licencié plus récente que celle du code ; version d'un domaine plus récente que celle
     du code ; domaine déclaré invalide par son propre vérificateur ; document contenant des
     données d'édition lu par un programme qui n'en a pas ; document cuit (sans données
     d'édition) lu par un programme qui en a, sauf réglage qui l'autorise (éteint par
     défaut). Le contrôle de compatibilité du moteur est actif par défaut ; la variable de
     console qui le gouverne ne coupe que le contrôle de la version du moteur déclarée
     compatible, tandis qu'un drapeau de chargement coupe les deux contrôles de version
     récente (globale et de licencié). Le message d'erreur est renvoyé au thread de jeu.
   - *Toléré, avec un avertissement* : un domaine **inconnu du code**. La lecture continue ;
     si ce domaine avait changé la forme des données, elle peut lire de travers (CL-23).
   - *Non examiné* : un document « sans version » (cuit). Aucune comparaison n'a lieu ; le
     document n'est lisible que par le code du cook qui l'a produit.
   - *Fatal, éditeur et outils seulement* : le descripteur d'un Actor du monde partitionné.
     C'est un bloc de métadonnées rangé dans les étiquettes du registre d'assets de l'Actor,
     avec sa propre liste de versions par domaine. Ce code n'existe que dans les builds avec
     données d'édition : pour lui, un domaine inconnu, invalide ou plus récent arrête le
     processus (les trois cas sont fatals, lu).
3. **Où vit la migration.** Chaque classe convertit ses propres données dans sa propre lecture,
   selon la version du domaine notée dans le document ; la conversion se fait pendant la
   lecture ou juste après. Il n'y a ni outil central de migration, ni description déclarative
   des conversions, ni inventaire de ce qui a été converti : chaque conversion est écrite à la
   main, à côté de la donnée qu'elle convertit. Les numéros sont ajoutés à la main en fin de
   liste, dans une quarantaine de domaines déclarés dans le cœur (de l'ordre de 110 à 115 clés de
   domaine dans le moteur et ses extensions, selon le mode de comptage ; 111 définitions
   comptées), dont les six plus gros totalisent de l'ordre de cinq cents étapes ; un contrôle à la compilation vérifie seulement que le numéro écrit
   égale l'identifiant déclaré. Aucune écriture vers une version plus ancienne n'a été vue :
   on ne rétrograde pas un document.
4. **Les propriétés d'un objet (format étiqueté, celui de l'éditeur).** Chaque propriété
   écrite porte son nom, son type, sa taille et son indice de tableau (et, pour les classes
   assemblées par données comme les Blueprints, un identifiant de propriété). Le contrat de
   lecture :
   - une propriété écrite est retrouvée par son nom, après application des renommages déclarés
     (4.7, point 6) et, pour les classes assemblées, de l'identifiant de propriété ; ces
     deux redirections sont coupées dans un programme qui ne lit que du cuit, **sauf pour les
     archives de sauvegarde de partie, où elles restent actives** ; le renommage de propriétés
     est en plus coupé quand l'éditeur lit un paquet cuit ;
   - si le type écrit diffère du type actuel, la propriété actuelle convertit quand son type
     l'accepte ; sinon la valeur est ignorée, avec un avertissement dans certains cas seulement ;
   - une propriété écrite que la classe n'a plus est **sautée grâce à sa taille**, sans lire sa
     valeur ; une propriété nouvelle garde la valeur par défaut de la classe ;
   - une taille fausse n'est détectée que pour les propriétés étiquetées et seulement dans les
     builds qui gardent les assertions : l'écart entre taille lue et taille écrite arrête alors
     le **processus** (assertion fatale). Une donnée écrite hors des étiquettes se lit de
     travers sans arrêt, et, sans assertions, rien ne recale la lecture après une taille
     fausse lue avec succès.
   À l'écriture, **seules les propriétés qui diffèrent de l'objet modèle sont écrites**. Une
   propriété égale au modèle n'est pas dans le fichier : elle suivra le modèle à la
   prochaine lecture, même si celui-ci a changé entre-temps (voir CL-21).
5. **Conservation des données que le code ne connaît plus.** Un mécanisme d'éditeur garde les
   propriétés inconnues, les valeurs d'énumération inconnues et les objets dont la classe a
   disparu, dans un réceptacle de propriétés rattaché à l'instance, pour qu'un
   réenregistrement ne les perde pas. Il est **éteint par défaut** (valeur du code ; aucune
   activation dans la configuration de base lue) ; il est coupé hors éditeur et pendant les
   outils en ligne de commande autres que le cook (lu). Éteint, une propriété retirée du code
   **disparaît du fichier à l'enregistrement suivant**, sans message. Un second mécanisme
   traite à la lecture, dans l'éditeur, les classes manquantes : leurs instances sont chargées
   comme objets de remplacement et leurs données restent dans le réceptacle. Il **dépend du premier** : il n'agit que si le réglage
   général est allumé et si un réglage propre l'est aussi, sous une option de compilation de
   sûreté de type qui est allumée dès que les données d'édition sont présentes, sauf avec les
   poignées d'objets distants (lu) ; il est donc éteint par défaut. L'enregistrement d'un
   objet de remplacement est bloqué par défaut.
6. **Renommages déclarés.** Une table déclarative, lue dans la configuration, redirige les
   noms de classes, de structures, d'énumérations (avec table de valeurs renommées), de
   fonctions, de propriétés et de paquets. La configuration de base du moteur contient, par
   décompte de lignes, environ 215 renommages de classes, 110 de structures, 68 d'énumérations,
   148 de fonctions, 220 de propriétés et 35 de paquets ; chaque plugin et chaque projet peut
   y ajouter. Une ligne peut déclarer un type supprimé, ne viser que les instances,
   viser un préfixe ou un suffixe, ou faire suivre le résultat par une nouvelle redirection.
   Le moteur note aussi, comme manquant connu, un paquet introuvable au chargement ; la
   note est retirée quand un paquet de ce nom apparaît. Ces tables sont lues une fois au
   démarrage, puis consultées, y compris pour les références souples (voir 4.9).
7. **Rien n'est réécrit à l'ouverture.** La mise à niveau se fait en mémoire ; le fichier
   garde ses anciens numéros tant qu'il n'est pas réenregistré (par l'auteur ou par un outil
   de réenregistrement en lot). Au réenregistrement, tous les domaines utilisés reçoivent le
   numéro du code courant.
8. **Format texte.** Un format textuel structuré (JSON) existe pour les paquets ; il est
   choisi à l'enregistrement par l'extension du fichier, n'est pas le format par défaut
   (binaire) et ne passe pas par l'écrivain des fichiers cuits [lu en surface].

### 4.8 Compositions réutilisables, variantes et surcharges

L'app de référence n'a pas un mécanisme de composition, mais quatre, qui se recouvrent : la classe
assemblée par données (A, points 1 à 6), l'Actor imbriqué dans un Actor (A, point 7), le niveau
instancié (B) et la surcharge par état de modification (C). On les décrit chacun avec la
manière dont une instance se distingue de sa source.

**A. La classe assemblée par données (Blueprint).**
1. Une classe de ce type contient un **arbre de composants modèles**. Chaque nœud a un nom de
   variable (lisible, modifiable) et un identifiant de 128 bits (stable).
2. Une instance a pour modèle l'objet par défaut de sa classe. Elle ne stocke que les
   propriétés qui diffèrent de ce modèle (4.7, point 4). **Une propriété non stockée suit le
   modèle** : modifier la classe change toutes les instances qui n'ont pas écrit cette
   propriété.
3. Une classe dérivée peut **surcharger un composant hérité**. La surcharge porte un composant
   modèle propre et se retrouve par l'identifiant du nœud, rattaché à sa classe
   propriétaire ; le nom de variable n'est qu'un libellé. Quand ce nom change dans la classe
   parente, la surcharge est retrouvée par l'identifiant et le nom est mis à jour (le
   document est marqué modifié).
4. À la validation, une surcharge **identique à son parent** est écartée ; une surcharge dont
   le nœud d'origine n'existe plus (composant supprimé, classe parente changée) est
   **supprimée, avec une simple ligne de journal**. Les valeurs qu'elle portait sont perdues.
5. Quand la classe change, ses instances présentes en mémoire (éditeur) sont **remplacées
   par de nouveaux objets** : les propriétés sont copiées de l'ancien vers le nouveau, puis
   toutes les références à l'ancien objet, trouvées en balayant le graphe d'objets, sont
   remplacées. Un pointeur non réfléchi (INV-12) n'est pas vu par ce balayage et reste sur
   l'ancien objet.
6. Le **script de construction** de l'Actor reconstruit les composants qu'il a créés, chaque
   fois que l'Actor est reconstruit (édition dans l'éditeur, rechargement de sa classe).
   Avant de détruire ces composants, le moteur garde, dans un cache, les propriétés de chacun qui
   diffèrent du modèle ; après la reconstruction, ces valeurs sont
   remises sur les composants neufs, **sauf si le script les a modifiées lui-même**. Un
   écart n'est rendu qu'à un composant neuf de même origine, de même mode de création et, pour
   ceux que le script crée, de même position parmi ses semblables ; sinon il est perdu sans
   message.
7. Un Actor peut en contenir un autre par un composant dédié (« Actor enfant »). Le composant
   garde de quoi retrouver le même enfant après reconstruction (sa classe, un modèle de
   valeurs, son nom et son identité). **Sur une instance,
   changer la classe de l'enfant retire le modèle propre à l'instance** : l'enfant repart des
   valeurs par défaut de la nouvelle classe, ou du modèle porté par l'archétype du composant si
   cet archétype porte la même classe ; les valeurs posées sur l'instance sont perdues.

**B. Le niveau instancié (Level Instance).**
1. Un niveau complet, avec ses Actors, sert de source ; un Actor « instance » le place dans un
   autre niveau, avec une transformation, comme un objet. Une instance peut contenir une autre
   instance (imbrication sans borne lue).
2. Chaque instance **charge sa propre copie** des Actors de la source, sous un nom de paquet
   composé du nom de la source et d'une empreinte de l'identité de l'instance. Ce qui est recopié, ce sont
   les Actors et leurs sous-objets, sous un paquet propre à l'instance ; les assets qu'ils
   référencent (maillages, matières) passent par les imports et restent partagés entre les
   instances.
3. L'identité d'un Actor d'une instance est **dérivée** : la chaîne des
   Actors-instances qui mène à l'Actor reçoit un identifiant composé (combinaison de leurs
   identifiants) ; l'identifiant d'un Actor contenu combine cet identifiant composé et
   l'identifiant d'origine dans la source. Hors de toute instance, l'identifiant d'origine
   est conservé tel quel.
4. Au runtime cuit, selon un réglage de comportement, les Actors de l'instance sont soit
   versés dans le monde partitionné (« intégré »), soit chargés par un niveau de streaming
   propre à l'instance (« autonome »). Une variante figée (Packed Level Actor)
   est fabriquée, dans l'éditeur seulement, par un constructeur qui parcourt les Actors du
   niveau-source, y compris ceux des instances imbriquées (constructeur récursif), regroupe
   leurs composants de maillage statique par description (maillage, matières, réglages) et crée,
   pour chaque groupe, un composant de maillage instancié qui porte les transformations ; il
   est hiérarchique quand le groupe compte plus d'une instance et que le maillage n'est pas
   en géométrie virtualisée. Les composants d'autres types sont écartés avec un rapport, et un
   condensé de contenu est calculé. La variante n'accepte pas les surcharges de propriétés et
   ne cuit pas le niveau-source (lu).
5. **Surcharge de propriétés d'une instance.** Cette fonction est rangée parmi les réglages
   expérimentaux de l'éditeur : elle n'est active que si un réglage d'éditeur expérimental est coché **et** si le projet
   déclare une règle qui dit quelles propriétés sont surchargeables (aucune affectation à
   « vrai » trouvée dans le code ni la configuration lue : désactivée par défaut). Quand
   elle est active :
   a. les surcharges sont stockées dans un document annexe appartenant à l'Actor-instance,
   rangées par **chaîne d'instances** (suite des identifiants d'édition des instances
   imbriquées, comptée depuis l'Actor-instance propriétaire du document, cet Actor exclu), puis par **identifiant d'Actor**, puis par **chemin
   relatif du sous-objet** (texte : nom de l'objet sous le nom de l'Actor) ;
   b. chaque entrée est un bloc de propriétés au format étiqueté, calculé comme **l'écart
   entre l'Actor modifié et l'Actor de la source** ; les références à d'autres objets sont
   notées dans une table de chemins à corriger (renommages) ;
   c. à l'application, le bloc est relu sur l'objet cible en deux temps : d'abord sur les
   objets qui ne viennent pas du script de construction, puis, le script rejoué, sur ceux
   qu'il a créés ; en jeu, l'application est **différée jusqu'à ce que tous les Actors de la
   cellule soient chargés** ;
   d. quand l'identifiant d'un Actor n'existe plus dans la source, ses surcharges sont
   **élaguées en silence** lors de la mise à jour du descripteur de l'instance ; l'élagage ne
   marque pas le document modifié et ne laisse aucune trace ;
   e. le document annexe est lié à **un niveau-source précis** : le champ n'est pas
   éditable ; changer de niveau-source exige de réinitialiser les surcharges ;
   f. les surcharges se posent **un niveau d'imbrication à la fois** ; celles des niveaux
   plus bas sont conservées lors d'une édition (transfert depuis le descripteur précédent) ;
   g. une propriété égale à la source n'est pas conservée : mettre une valeur identique à la
   source revient à ne pas surcharger.
6. **Quand la source change** : l'instance relit la source (rechargement de sa copie) et
   réapplique les surcharges par identifiant d'Actor ; les Actors ajoutés dans la source
   apparaissent, ceux retirés disparaissent avec leurs surcharges (B.5, point d). Il n'y a pas de
   liste « ce qui a changé dans la source » présentée à l'utilisateur dans le code lu
   [à vérifier : ce que l'éditeur montre d'une surcharge sans cible ; le lever demande de
   modifier, dans l'éditeur, un niveau-source portant une surcharge et d'observer].

**C. Surcharge par état de modification (éteinte par défaut).** Un mécanisme distinct note, pour
chaque propriété, **comment elle a été touchée** (modification, remplacement en bloc,
ajout ou retrait d'un élément de conteneur). Il distingue « fixée à une valeur qui égale par hasard le
modèle » de « non fixée » et traite au moins les tableaux d'objets comme des suites
d'ajouts et de retraits plutôt que comme un bloc. Il est actif seulement quand un appelant
l'allume pour l'objet en cours d'écriture ; ses capacités se règlent par des variables de
console ; l'écriture des propriétés le consulte quand il est actif, et compare sinon à la
valeur du modèle. Aucun appel à ce mécanisme n'a été trouvé dans le code des niveaux
instanciés ni du monde partitionné (recherche négative) : les surcharges d'instances de niveau
(B.5) ne s'en servent donc pas, d'après cette recherche [à vérifier : une recherche par nom
ne voit pas un appel indirect ; la lever demande de suivre, à l'exécution, l'écriture d'une
surcharge d'instance].

**D. Étendue.** Hors du mécanisme C (éteint par défaut), aucun ne suit une valeur « fixée
volontairement » : seul l'écart de valeur compte. Un suivi des propriétés « initialisées »
existe dans le chargement, mais il n'est activé, dans le code lu, que pour les objets d'une
classe du langage de script du moteur ; pour les classes ordinaires, c'est sans effet. L'unité de réutilisation est donc la classe
(modèle d'objet), le niveau (modèle de monde) ou l'Actor imbriqué (modèle d'Actor), jamais un
ensemble libre d'objets désigné par l'utilisateur.

### 4.9 Identités : ce qui survit à un enregistrement, un renommage, un déplacement, une copie, une fusion

Pas une identité, mais une douzaine, chacune dans sa couche. Flux suivi : un Actor est
placé, nommé, référencé par un autre Actor, enregistré, renommé, déplacé dans un autre
niveau, dupliqué, puis le document est fusionné avec la version d'un autre auteur.

| Identité | Forme | Enregistrement | Renommage | Déplacement | Copie | Fusion |
|---|---|---|---|---|---|---|
| Référence faible en mémoire | index + numéro de série | non écrite | sans effet | sans effet | — | — |
| Pointeur direct entre objets d'un même document | numéro dans les tables d'import et d'export du document, recalculé à chaque écriture | oui | survit (le numéro ne dépend pas du nom) | survit dans le document | — | tables recalculées à l'écriture |
| Pointeur d'un document vers un autre document | chemin (nom du paquet, chemin de l'objet) dans la table d'imports | oui | **casse** si le nom de l'objet ou du paquet change, sauf redirection (marqueur laissé ou table déclarative) | idem | pointe toujours vers l'original | un chemin, pas une identité |
| Référence souple | chemin textuel | oui | **casse** sauf redirection ; résolution : recherche en mémoire, puis redirections, puis chargement | idem | idem | idem |
| Nom d'un Actor | nom unique dans son conteneur | oui | c'est lui qui change | le nom reste ; le conteneur change | un nouveau nom est fabriqué | sert de clé dans les chemins ; deux versions d'un Actor renommé n'ont plus la même clé |
| Étiquette d'un Actor | texte pour l'utilisateur | oui | libre | — | recopiée | — |
| Identifiant d'édition de l'Actor | 128 bits dans les données d'édition de l'Actor ; relu du fichier du niveau-source, il est donc **le même dans chaque instance de ce niveau** ; à la cuisson, il est écrit dans l'Actor cuit et gardé à l'exécution dans une table à part (lu) | oui | **survit** | **survit** | **nouveau** à la duplication ; si absent à la lecture d'un vieux niveau, fabriqué de façon déterministe depuis le chemin | **clé** des descripteurs, des références entre Actors non chargés et des surcharges |
| Identifiant d'exemplaire de l'Actor | 128 bits ; c'est l'identifiant composé de 4.8 B.3 (chaîne d'instances et identifiant d'origine) ; non écrit hors cuisson | non | — | — | — | — |
| Fichier d'un Actor (un fichier par Actor) | chemin fabriqué à partir d'un condensé MD5 du chemin de l'objet en minuscules, en deux sous-dossiers (un caractère, puis deux) puis le nom du fichier | oui | **le fichier change de chemin** : renommer un Actor le déplace sur le disque | idem si le conteneur change | nouveau fichier | un renommage vu par le contrôle de version est une suppression et un ajout |
| Identifiant d'un composant modèle d'une classe assemblée | 128 bits par nœud | oui | **survit** (le nom de variable peut changer) | — | recopié avec le nœud [à vérifier] | clé de surcharge des classes dérivées |
| Identifiant d'une propriété de classe assemblée | 128 bits | oui, dans l'étiquette de la propriété | **survit** (renommage de propriété) | — | — | éditeur seulement ; pas dans le jeu cuit |
| Identifiant de lignée du fichier | 128 bits dans l'en-tête du paquet | oui | — | **régénéré** quand on enregistre sous un autre chemin, sauf demande contraire | nouveau | identifie la lignée d'un fichier |
| Référence à un objet par un identifiant de 128 bits | identifiant attribué à l'enregistrement du premier référent ; ne sait pas charger sa cible (lu : elle ne garde que cet identifiant) | oui | survit | survit | — | — |
| Identifiants composés d'une instance de niveau | combinaison déterministe d'identifiants | recalculés au chargement | dépendent des identifiants d'édition des Actors-instances | stables tant que ceux-ci le sont | dupliquer l'Actor-instance change son identifiant, donc tous les identifiants composés | surcharges rangées sous la chaîne d'instances |
| Annulation | objet racine + suite de noms de sous-objets | tampon en mémoire seulement | un nom change : la chaîne de noms ne désigne plus le même objet [à vérifier : le lever demande de lire la résolution d'une référence persistante après renommage] | — | — | — |
| Entité Mass | index + numéro de série | non écrite | — | — | — | — |

Ce que le tableau montre :
- Dans un même document, les liens survivent à tout, car ce sont des numéros. Entre documents,
  ils sont des **chemins de noms** : tout renommage de l'objet ou du paquet casse les liens
  sans redirection, et la redirection est soit un objet de contenu soit une ligne de
  configuration (voir `assets-registre-et-cook`, CL-1 et CL-2).
- Plusieurs identités stables coexistent, chacune pour une famille d'objets : l'Actor (identifiant
  d'édition, dans les données d'édition), le nœud de composant et la propriété d'une classe
  assemblée, le paquet (identifiant de lignée du fichier), et tout objet désigné par la
  référence à identifiant de 128 bits, qui survit au renommage et au déplacement. Un objet
  quelconque qui n'est dans aucun de ces cas (un composant d'un Actor placé, une donnée de
  monde) n'a que son nom.
- Un Actor peut changer de nom sans changer d'identité, mais cela change son fichier et les
  chemins qui le visent.
- L'unicité des noms (INV-2) tient dans le conteneur ; un renommage vers un nom pris est
  refusé par un essai à blanc.
- **Fusion.** Aucune fusion automatique de deux versions d'un même paquet n'a été lue dans le
  chemin général : l'unité de conflit est le fichier. Le découpage en un fichier par Actor
  réduit les conflits (deux auteurs qui touchent deux Actors ne touchent pas le même
  fichier), et la liste des fichiers rend les ajouts et suppressions visibles. Un outil de
  comparaison d'en-têtes de paquets existe. L'éditeur de plans graphiques a son propre outil de
  fusion [à vérifier : non ouvert ; le lever demande de lire cet outil]. Aucun détecteur d'identifiant
  dupliqué (copie d'un fichier d'Actor) n'a été vu [à vérifier : une recherche négative ne prouve pas l'absence ; le lever demande de copier un fichier d'Actor dans l'éditeur et d'observer].

### 4.10 Mettre en place un niveau chargé sans bloquer la frame

Flux suivi : un niveau est demandé en streaming, devient visible, puis est retiré.

1. **Chargement.** Le paquet du niveau est chargé en arrière-plan (voir
   `assets-chargement-et-streaming`). Tant que le réglage de streaming en arrière-plan est
   actif (activé par défaut), le thread de jeu ne bloque pas ; sinon il attend. **Dans un
   monde de jeu, les nouvelles demandes de niveau sont retardées** tant qu'un niveau attend
   d'être purgé (si la collecte forcée au retrait est active, ce qui est le défaut), pendant
   une vidange de visibilité, et, en cours de partie, pendant un chargement asynchrone si un
   réglage l'interdit (autorisé par défaut) ; un plafond optionnel borne aussi le nombre de
   niveaux chargés à la fois (aucun par défaut). L'éditeur n'est jamais retardé.
2. **Ajout au monde.** Il s'étale sur plusieurs frames, sous une limite de temps de 5 ms par
   frame (valeur du code et de la configuration de base). Une demande prioritaire ajoute 5 ms à
   cette limite (code et configuration de base). Un mode de tranche adaptative, éteint par
   défaut, remplace la limite fixe par une tranche ajustée d'après le travail restant à faire,
   bornée de 1 à 6 ms (valeurs du code). Les Actors du niveau sont d'abord
   ordonnés pour que chaque parent précède ses enfants d'attache. L'enregistrement des
   composants avance par paquets de 10 (valeur du code et de la configuration de base), avec
   contrôle de l'échéance entre deux paquets ; l'ajout des primitives au rendu va par 120
   (valeur du code). Une étape d'enregistrement préalable, qui crée l'état physique en
   asynchrone avant l'enregistrement, existe mais est **désactivée par défaut** (valeur du
   code ; aucune valeur dans la configuration de base) ; allumée, elle reste coupée sur un
   serveur dédié, en chargement bloquant, et sur une plateforme qui ne sait pas créer l'état
   physique en asynchrone. Dans l'éditeur et les outils, l'ajout est **toujours complet et
   d'un seul bloc** (l'incrément est réservé au jeu) ; l'éditeur y rejoue en plus les scripts
   de construction.
3. **Initialisation des Actors.** Elle s'étale sur plusieurs frames sous un budget en nombre
   d'Actors par appel (10 par défaut, valeur du code), **un seul compteur pour l'ensemble de
   l'initialisation**. Les Actors créés pendant ce traitement sont traités dans le même
   passage. Un Actor qui est l'enfant d'un composant d'Actor enfant (4.8, A.7) reçoit son
   entrée en jeu de son parent, non du niveau.
4. **Retrait.** Les composants se désenregistrent par paquets de 5 avec une limite de 1 ms (valeurs du code ; la
   configuration de base redit les 5 et la limite de 1 ms) ; la fin de jeu des Actors se fait
   en un seul bloc par défaut (granularité nulle) ; **par défaut, un niveau sorti déclenche
   une collecte complète** (valeur du code), plus une collecte incrémentale continue tant que
   des niveaux attendent d'être purgés.
5. **Budget unifié.** Un réglage (désactivé par défaut) fait partager un seul budget au
   chargement et à l'ajout au monde. Par défaut chaque phase a son budget.

Pièges : les granularités sont des nombres d'objets, pas des durées (un composant lourd
dépasse l'échéance) ; l'ajout de composants aux systèmes externes (rendu, physique) a lieu
sur le thread de jeu ; aucune phase n'est interruptible à l'intérieur d'un Actor.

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
| entrée | document à lire : en-tête, versions par domaine, tables, propriétés étiquetées | chargement, éditeur, cook | par ouverture | refus du document entier s'il est trop récent (4.7) |
| sortie | document à écrire : versions du code courant, propriétés en écart avec le modèle | éditeur, cook | par enregistrement | |
| entrée | table déclarative de renommages (classes, champs, valeurs, paquets) | configuration de base, plugins, projet | au démarrage | lue aussi pour les références souples |
| sortie | instance d'une composition (classe assemblée, niveau instancié, Actor enfant) avec écarts | éditeur, jeu | par instance | quatre mécanismes distincts (4.8) |
| entrée et sortie | surcharges d'une instance de niveau (document annexe) | éditeur, cuisson, chargement de cellule | par instance | éteint par défaut |
| sortie | identifiant d'Actor (128 bits) | descripteurs, éditeur, outils | par Actor | données d'édition seulement |
| entrée | ouverture et fermeture d'une transaction, annuler, rétablir | éditeur, outils d'édition | par geste de l'utilisateur | éditeur seulement ; thread de jeu seulement |
| sortie | ajout d'un niveau au monde sous budget de temps et de nombre d'objets | streaming de niveaux | par frame pendant la mise en place | 4.10 |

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

Services que la section 4.7 à 4.10 ajoute, et que la scène du moteur Rust devra aussi rendre
ou écarter :

- **S12 versions et migration** : relire un document ancien, déclarer ce qui a changé de forme,
  refuser un document trop récent ;
- **S13 composition et instances à écarts** : réutiliser un ensemble, ne stocker que ce qui
  diffère, réappliquer les écarts quand la source change ;
- **S14 identité d'édition stable** : un identifiant d'objet de document qui ne dépend ni du
  nom ni de l'emplacement ;
- **S15 annulation et rétablissement** des modifications d'édition ;
- **S16 mise en place progressive** d'un ensemble chargé, sans bloquer la frame.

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

**Lecture d'un document, composition et annulation.** La lecture d'un document (en-tête,
versions, objets) se fait sur le thread de chargement ; les messages d'erreur de version sont
renvoyés au thread de jeu. Les surcharges
d'instance de niveau en jeu sont appliquées sur le thread de jeu, après le chargement de tous
les Actors de la cellule. L'annulation n'est permise que sur le thread de jeu : sauvegarder
un objet dans une transaction est refusé pour un objet en cours de chargement, pendant un
ramasse-miettes, pour un objet non marqué annulable et pour les objets des paquets de script. L'ajout d'un niveau au monde tourne
sur le thread de jeu, par tranches (4.10). Un registre de renommages se lit sous un verrou de
lecture/écriture partagé par tous les lecteurs de références.

## 7. Mémoire

**Table globale.** Une entrée par objet vivant dans un tableau découpé en grands blocs fixes
de 65 536 entrées, avec un nombre maximal d'objets réglé au démarrage (2 millions environ
par défaut en jeu cuit, plus de 25 millions dans l'éditeur). Une entrée contient : drapeaux
internes et un petit compteur de références externes (dans un même mot de 64 bits pour des
tests sans verrou), le pointeur vers l'objet (stocké en clair sur 8 octets : une variante qui le compacte, en logeant ses bits hauts dans le mot de drapeaux, existe mais n'est activée par aucun réglage du source lu), le numéro de série pour les
références faibles, l'index de cluster. Soit 24 octets par objet en pratique (voir plus bas). Les index libérés sont réutilisés en pile (le dernier
libéré est le premier réattribué).

**Objet.** En-tête de base : table de méthodes virtuelles, drapeaux d'objet (32 bits), index
dans la table, pointeur de classe, nom (8 octets par défaut : un index de 4 octets et un numéro de 4 octets, sans bourrage),
pointeur de conteneur. Le décompte des membres donne **40 octets** avant le premier champ de
la sous-classe en jeu. Un contrôle de compilation du source confirme ce total, mais
seulement sous une option de construction éteinte par défaut, où le nom ne pèse plus que 4
octets et où un index de table de hachage loge dans les 4 octets libérés ; dans la
configuration par défaut, le total repose donc sur le décompte. Une entrée de table pèse **24 octets** en configuration par défaut
(20 octets de champs, arrondis à l'alignement de 8 ; compté d'après les membres, la
compression du pointeur dans l'entrée n'est activée par aucun réglage du source). Coût de base par objet : environ 64 octets
(en-tête + entrée) plus les entrées de hachage (voir plus bas), avant toute donnée utile.

**Acteurs et composants (tailles relevées en observation).** Les tailles ci-dessous sont celles
que chaque classe native déclare à son enregistrement, classes parentes comprises. Relevé du
2026-11-17, **L'app de référence, build éditeur de développement, projet d'essai vide, lancé sans
rendu** sur la machine de référence (DEC-068), par la commande d'inspection qui liste l'arbre
des classes avec leur taille. Treize classes ont été relevées (la trace les liste) ; neuf
sont reprises ici. Rien d'autre n'a été conservé. **Constat d'observation** :

| Classe (parents compris) | Taille |
|---|---:|
| objet de base | 48 octets |
| composant | 240 octets |
| composant de scène | 656 octets |
| composant de primitive | 1 616 octets |
| composant de maillage | 1 704 octets |
| composant de maillage statique | 2 040 octets |
| Actor | 1 128 octets |
| pion (Actor jouable) | 1 256 octets |
| personnage | 2 136 octets |

- **Écart avec le décompte de 40 octets.** L'éditeur relève 48 : le nom d'objet y conserve la
  casse et passe de 8 à 12 octets (lu : cette option suit la présence des données
  d'édition), suivi de 4 octets de bourrage avant le pointeur du conteneur : 24 + 12 + 4 + 8 = 48. Les autres
  tailles du tableau portent donc aussi les membres réservés à l'éditeur. Un jeu cuit est plus
  petit d'une quantité que ce relevé ne donne pas [à vérifier : le lever demande de compiler
  une cible de jeu et d'empaqueter un projet d'essai sur la machine, puis de relever les
  mêmes tailles].
- **La fonction de tick** est contenue dans les 240 octets du composant : elle pèse au plus
  192 octets (240 moins les 48 de l'objet de base) ; l'estimation de l'ordre de 100 octets
  tirée de l'inventaire des membres reste plausible mais n'est pas mesurée
  [à vérifier : le lever demande de compiler un petit module d'essai qui affiche la taille de
  cette structure].
- **Les estimations de la première lecture se corrigent** : composant de base, 240 (estimé
  ~300) ; composant de scène, 656 (estimé 0,7 à 1 Kio, donc trop haut) ; Actor, 1 128 (dans la
  fourchette 1 à 2 Kio).
- Un Actor dont la racine est un composant de maillage statique pèse **1 128 + 2 040 = 3 168 octets, soit environ 3,1 Kio**
  de membres ; chaque composant de scène supplémentaire en ajoute au moins 656. À cela
  s'ajoutent, par objet, l'entrée de table de 24 octets, les entrées des index de hachage, la
  chaîne du nom, et l'état de rendu et de physique. À titre de comparaison, une entité du
  cadre orienté données (section 4.6) pèse la somme de ses données plus 8 octets
  d'identifiant.
- **Données d'un document** (4.7 à 4.9) : l'en-tête porte une liste de versions par domaine
  (clé de 128 bits plus numéro ; le nombre d'entrées d'un document réel n'a pas été relevé [à vérifier : ouvrir un document de l'éditeur et compter les entrées de son en-tête]), les tables de noms, d'imports et
  d'exports ; une surcharge d'instance de niveau (4.8) est un bloc d'octets par sous-objet,
  de taille proportionnelle à l'écart avec la source, plus une table de chemins de références.
- **Tampon d'annulation** (éditeur seulement) : borné à 256 Mo par défaut (valeur du code,
  redite par la configuration utilisateur de base) ; les plus anciennes transactions sont
  retirées quand le total dépasse la borne. Par défaut il enregistre **une copie sérialisée
  complète de l'objet** par objet modifié et par transaction ; une transaction accepte aussi
  un changement fourni par l'outil, sans copie de l'objet (voir `editeur.md`, section 7 et
  `EDT-F7`, qui décrivent déjà ce mécanisme).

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
- **INV-13** Un document plus récent que le code (version globale ou de licencié, version du
  moteur déclarée compatible, domaine plus récent, domaine invalidé par son vérificateur)
  n'est lu ni en tout ni en partie ; pour un paquet, un domaine inconnu du code n'arrête pas
  la lecture, et un domaine plus ancien non plus. Pour le descripteur d'un Actor du monde
  partitionné (éditeur et outils seulement), un domaine inconnu est fatal comme les autres
  cas.
- **INV-14** Une propriété absente du fichier prend, à la lecture, la valeur que le modèle a
  **à ce moment-là**, non celle qu'il avait à l'écriture.
- **INV-15** Un document ne note que les domaines de version qu'il a utilisés, et chaque
  numéro noté est celui du code qui l'a écrit ; le réenregistrement remplace tous les numéros.
- **INV-16** Une surcharge de composant hérité est identifiée par la classe propriétaire et
  l'identifiant du nœud, non par le nom de variable ; si le nœud n'existe plus, elle est
  retirée à la validation.
- **INV-17** L'identifiant d'édition d'un Actor ne dépend ni de son nom ni de son
  emplacement ; son fichier, lui, en dépend. Dans une instance de niveau, l'identifiant d'un
  Actor se déduit de la chaîne d'instances qui y mène et de l'identifiant d'origine, sans
  hasard.
- **INV-18** Un objet n'entre dans une transaction que si une transaction est ouverte, que
  l'objet est marqué annulable, qu'il n'est pas en cours de chargement, qu'aucun
  ramasse-miettes n'est en cours, qu'il n'appartient pas à un paquet de script et que
  l'appelant est le thread de jeu.
- **INV-19** Dans un document étiqueté, une propriété inconnue est sautée sans lire sa valeur
  et ne perturbe pas les suivantes : c'est la taille écrite qui garantit la reprise.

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

- **CL-21 Un défaut qui change modifie le sens des anciens documents à la lecture.** Les propriétés égales au modèle
  ne sont pas dans le fichier ; elles suivent le modèle à la lecture suivante. Changer le
  défaut d'une classe change donc les objets qui avaient été fixés à l'ancien défaut, sans
  avertir. Piège symétrique : une valeur fixée à la main et égale au défaut n'est pas conservée
  comme choix de l'auteur.
- **CL-22 Une propriété retirée du code disparaît.** Sans le mécanisme de conservation des
  inconnues (désactivé par défaut), la valeur n'est pas relue, donc n'est pas réécrite : elle
  disparaît à l'enregistrement suivant, sans message.
- **CL-23 Un domaine de version inconnu n'arrête rien.** Un document qui a utilisé un domaine que
  le code ne connaît pas est lu avec un simple avertissement ; si ce domaine changeait la
  forme des données, la lecture peut lire de travers : la vérification de taille ne couvre que
  les propriétés étiquetées, seulement dans les builds qui gardent les assertions, et son échec
  arrête le processus. Le descripteur d'un Actor du monde partitionné (éditeur et outils
  seulement) n'a pas cette tolérance : domaine inconnu, invalide ou plus récent, tout arrête
  le processus.
- **CL-24 Document « sans version ».** Un document cuit ne contient pas de versions ; le code
  qui le lit doit être exactement celui du cook. Un écart n'est pas détecté par la version.
- **CL-25 Surcharge de composant hérité retirée en silence.** Changer la classe parente d'une
  classe assemblée, ou retirer un composant du parent, retire les surcharges des classes
  dérivées avec une seule ligne de journal ; les valeurs sont perdues.
- **CL-26 Écarts de reconstruction sans correspondant.** Après reconstruction d'un Actor par son
  script de construction, les écarts gardés pour un composant qui n'existe plus (ou dont le
  rang a changé) ne sont rendus à personne ; les composants créés autrement que par le script
  ne sont pas concernés.
- **CL-27 Changer la classe d'un Actor enfant sur une instance** retire ses valeurs propres
  (4.8, A.7).
- **CL-28 Surcharges d'une instance de niveau orphelines.** Un Actor supprimé de la source fait
  élaguer ses surcharges sans trace ; changer de niveau-source impose de tout réinitialiser ; on
  ne surcharge qu'un niveau d'imbrication à la fois.
- **CL-29 Renommer un Actor déplace son fichier.** Le chemin du fichier est dérivé d'un condensé
  du chemin de l'objet ; un renommage est, pour le contrôle de version, une suppression et un
  ajout, et les chemins qui visaient l'ancien nom cassent.
- **CL-30 Copier le fichier d'un Actor** copie son identifiant ; aucun détecteur d'identifiant
  en double n'a été vu [à vérifier : une recherche négative ne prouve pas l'absence ; le lever
  demande de copier un fichier d'Actor dans l'éditeur et d'observer].
- **CL-31 Lien entre documents par chemin.** Renommer l'objet visé ou son paquet casse les liens,
  sauf marqueur de redirection (objet de contenu persistant) ou ligne de renommage déclaré.
  Pendant le jeu dans l'éditeur, les chemins sont réécrits à la volée avec un préfixe : le chemin
  n'est pas stable même dans une session.
- **CL-32 Annulation partielle.** Dans l'éditeur, la commande de console qui écrit une propriété
  est refusée (message, lu), dans ses deux variantes ; hors éditeur, il n'existe pas
  d'annulation. Dans un build qui a les données d'édition mais est lancé hors de l'éditeur, la
  variante qui notifie l'objet tente de l'enregistrer pour l'annulation ; sans transaction
  ouverte, rien n'est gardé. Au-delà de la borne de mémoire du tampon, les plus anciennes
  transactions sont retirées sans prévenir.
- **CL-33 Niveau retiré, collecte complète.** Par défaut (valeur du code), sortir un niveau du
  monde déclenche une collecte complète, donc une pause liée à la taille du monde (OBJ-F1).
- **CL-34 Budgets en nombre d'objets.** La mise en place d'un niveau est bornée par un nombre de
  composants ou d'Actors par pas, et par une échéance contrôlée entre deux pas : un seul Actor
  lourd dépasse l'échéance.
- **CL-35 Dupliquer un Actor-instance.** Il reçoit un nouvel identifiant d'édition. Les clés des
  surcharges ne changent pas : le chemin est calculé relativement à l'Actor-instance qui porte
  le document annexe, cet Actor exclu, à partir des identifiants d'édition des instances
  imbriquées. Le document annexe a pour objet englobant l'Actor-instance ; il devrait donc
  suivre la duplication de l'Actor [à vérifier : le lever demande de dupliquer, dans
  l'éditeur, une instance portant des surcharges, et de regarder si le document annexe est
  copié ou partagé].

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
| Mass : compaction des blocs, en tranche de 5 ms | thread (jeu), copie | chaque frame, au début de l'avant-physique | nombre de blocs peu remplis |
| Lecture d'un document : comparaison des versions par domaine | comparaison | par ouverture | nombre de domaines utilisés |
| Lecture étiquetée : recherche d'une propriété par nom hors séquence | comparaison de noms | par propriété hors ordre | propriétés par classe |
| Écriture : comparaison de chaque propriété au modèle | appels virtuels, comparaison | par propriété et par objet | propriétés × objets |
| Réinstanciation d'une classe : nouveaux objets, copie, balayage du graphe pour remplacer les références | pause, allocation (éditeur) | par modification de classe | instances × taille du graphe |
| Reconstruction d'un Actor par script : garde des écarts, destruction, recréation, réapplication | allocation, sérialisation (éditeur) | par reconstruction | composants de l'Actor |
| Instance de niveau : copie propre des Actors de la source | mémoire, E/S, création d'objets | par instance | instances × taille de la source |
| Surcharges d'instance : relecture d'un bloc par sous-objet | sérialisation | par Actor surchargé, au chargement | nombre de sous-objets surchargés |
| Annulation : copie sérialisée complète de l'objet (chemin par défaut) | mémoire (borne 256 Mo), sérialisation | par objet modifié et par transaction | taille de l'objet, non de la modification |
| Mise en place d'un niveau : enregistrement par 10 composants, 5 ms par frame | thread (jeu) | pendant le streaming | Actors, composants, sous-systèmes externes |
| Collecte complète à chaque niveau retiré | pause | par niveau retiré | taille du monde |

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
| `OBJ-F14` | Taille d'objet et d'entrée de table non maîtrisées | l'en-tête d'objet, l'entrée de table et les champs d'Actor s'ajoutent à chaque entité | surcoût par entité : 64 octets minimum avant toute donnée en jeu cuit ; en éditeur, relevé : 1 128 octets pour un Actor, 656 pour un composant de scène, 240 pour un composant, 2 040 pour un composant de maillage statique (section 7) ; les chiffres d'un jeu cuit restent à relever `[à vérifier]` | D1, D4 | moyenne |
| `OBJ-F15` | Délégués à liste dynamique | chaque diffusion parcourt un tableau d'appels indirects ; liaison par objet faible + nom de fonction pour la version réfléchie | indirection et recherche de fonction par nom au moment de l'appel réfléchi | D4 | basse |
| `OBJ-F16` | Parallélisme du marquage plafonné et sans garantie | vol de travail tous-vers-tous, borne de 16 workers, dépend des threads de travail partagés avec le reste du moteur ; le thread de jeu peut finir seul | la pause ne diminue plus au-delà de 16 cœurs ; elle varie avec la charge des autres tâches | D2, D15 | moyenne |
| `OBJ-F17` | Étapes séquentielles et rappels dans la pause | nettoyage des références faibles en série ; rappels personnalisés de parcours traités par tranches ; collecte des racines natives | part incompressible de la pause, croissante avec le nombre de références faibles et de racines natives | D1 | basse |
| `OBJ-F18` | Optimisation par clusters inopérante en configuration de base | clusters issus des assets et des Actors désactivés ; pool hors GC réglé à une seule entrée ; dissolution en cascade si une référence externe | le GC parcourt tous les objets individuellement ; le gain annoncé n'est pas acquis | D1, D16 | moyenne |
| `OBJ-F19` | Mass : aucune détection de changement | les processeurs reparcourent tous les blocs qui correspondent à leur requête à chaque tick ; seuls des signaux nommés (avec délai) et un taux de tick variable par niveau de détail atténuent | une population immobile coûte autant que mobile ; le travail inutile est déplacé, non supprimé | D16 | haute |
| `OBJ-F20` | Mass : dépend du modèle objet qu'il prétend contourner | types de données décrits par la réflexion (taille, alignement, copie) ; processeurs et sous-systèmes sont des objets gérés ; le gestionnaire est une racine du GC | le cadre hérite du coût de démarrage, des verrous et de la dispersion du modèle objet ; l'orienté données n'est pas réalisé de bout en bout | D1, D5 | moyenne |
| `OBJ-F21` | Mass : changement de composition = recopie complète | ajouter ou retirer une donnée déplace l'entité vers un autre archétype et recopie toutes ses données ; ordre non stable (retrait par recopie de la dernière entité) ; table d'emplacements par hachage | coût proportionnel à la taille de l'entité par changement ; les états transitoires fréquents sont chers | D4 | moyenne |
| `OBJ-F22` | Mass : commandes différées sérialisées et allouées | une instance de commande (objet virtuel alloué) par type, appliquée en série sur le thread de jeu en fin de phase, triée par type ; API synchrone interdite pendant le traitement | goulot de fin de phase ; latence d'un changement jusqu'à la fin de phase ; allocations par frame | D4, D2 | moyenne |
| `OBJ-F23` | Mass : passerelle avec le monde des Actors coûteuse et mono-thread | traductions de données entre composants et fragments exécutées sur le thread de jeu ; carte entité vers Actor ; création d'Actors étalée par budget de temps ; phases accrochées aux groupes de tick du moteur | les deux mondes se synchronisent par copie à chaque tick ; un projet doit arbitrer à la main quelles entités sont des Actors | D2, D1 | moyenne |
| `OBJ-F24` | Mass : adoption partielle | aucune hiérarchie de transformations dans le cadre : un seul fragment de transformation en monde, plus une relation parent-enfant qui ne porte que le lien et sa politique de retrait (d'après une recherche par nom, qui ne prouve pas l'absence) ; pas de nom, de chemin ni de valeurs par défaut par classe | les services S4, S7, S10 restent côté objets ; un projet qui veut des entités attachées à des entités écrit lui-même la propagation | hors liste | basse |
| `OBJ-F25` | Une propriété non écrite suit le défaut courant | à l'écriture, seules les propriétés qui diffèrent du modèle sont enregistrées ; à la lecture, le reste reçoit la valeur du modèle d'aujourd'hui | changer le défaut d'une classe change en silence tous les documents où la propriété n'a pas été écrite ; une valeur fixée par l'auteur et égale au défaut n'est pas conservée comme un choix ; l'utilisateur voit le monde bouger sans l'avoir touché, l'outil ne peut pas dire « qui a changé » | hors liste (voisin de D10) | haute |
| `OBJ-F26` | Migration écrite à la main dans chaque classe, numéros posés à la main | chaque classe convertit ses données selon la version notée ; une quarantaine de domaines dans le cœur (de l'ordre de 110 à 115 dans le moteur et ses extensions), de l'ordre de cinq cents étapes pour les six plus gros ; aucun registre central de ce qui a été converti, aucun test automatique qui rejoue un vieux document | une branche oubliée désynchronise la lecture et arrête le processus sur la vérification de taille (propriétés étiquetées, builds avec assertions) ou, sinon, lit une valeur fausse sans bruit ; comprendre l'état d'un vieux document exige de lire le code de chaque classe | D10, hors liste | moyenne |
| `OBJ-F27` | Refus ou plantage selon l'endroit, pas de lecture dégradée | un document trop récent est refusé en entier ; un domaine inconnu n'avertit que d'un message pour un paquet, alors qu'il est fatal pour un descripteur d'Actor (éditeur et outils seulement), comme un domaine plus récent ; aucune écriture vers une version plus ancienne | une équipe aux versions mêlées ne peut pas échanger de fichiers ; un outil externe qui ne connaît qu'une partie des domaines ne peut rien lire ; trois comportements pour une même faute | hors liste | moyenne |
| `OBJ-F28` | La donnée que le code ne connaît plus disparaît en silence | propriété retirée (conservation désactivée par défaut), surcharge de composant hérité invalidée (une ligne de journal), écarts de reconstruction sans correspondant, surcharges d'instance de niveau élaguées sans marquer le document, valeurs d'un Actor enfant à classe changée | l'auteur perd du travail sans l'apprendre, et le contrôle de version ne montre qu'un fichier réécrit | hors liste (D10) | haute |
| `OBJ-F29` | Les liens entre documents sont des chemins de noms | table d'imports et références souples en chemin textuel ; renommage = marqueur de redirection persistant ou ligne de configuration ; chemins réécrits à la volée dans l'éditeur | un renommage ou un déplacement casse les liens sans redirection ; les redirections s'accumulent (plusieurs centaines de lignes rien que dans la configuration de base) et leur table est consultée à chaque lecture ; voir aussi `AST-F6` | D10 | haute |
| `OBJ-F30` | Le nom d'un Actor décide du chemin de son fichier | chemin du fichier = condensé du chemin de l'objet en minuscules ; renommer ou changer de conteneur change le fichier | le contrôle de version voit une suppression et un ajout, l'historique du fichier est coupé, et les liens vers l'ancien chemin cassent ; l'identifiant d'édition de l'Actor est la seule continuité | hors liste | moyenne |
| `OBJ-F31` | Identité d'édition limitée et réservée aux données d'édition | un identifiant stable existe pour l'Actor, le nœud de composant d'une classe assemblée, la propriété de ces classes, le paquet (lignée) et les objets désignés par la référence à identifiant de 128 bits ; aucun pour un objet quelconque ; l'Actor ne le garde en jeu cuit que dans une table à part écrite à la cuisson ; les sous-objets n'ont que leur nom ; la référence par identifiant attribué à l'enregistrement ne sait pas charger sa cible | un outil, un système de fusion ou une surcharge ne peut pas désigner de façon durable un objet qui n'est pas dans l'un de ces cas ; les surcharges d'instance reposent sur un chemin de noms de sous-objets | hors liste | moyenne |
| `OBJ-F32` | Quatre mécanismes de composition qui se recouvrent, aux garanties inégales | classe assemblée (stable), niveau instancié (surcharges éteintes par défaut), Actor enfant (valeurs perdues au changement de classe), état de modification (éteint par défaut) ; chacun a son identité, son stockage et ses pertes | l'utilisateur doit savoir lequel il emploie pour savoir ce qui survivra à un changement de la source ; aucun ne répond à « ces N objets, tels que je les ai assemblés » | hors liste | haute |
| `OBJ-F33` | Les surcharges d'instance de niveau sont limitées | calculées comme écart avec la source ; un niveau d'imbrication à la fois ; liées à une source précise ; règle de propriétés surchargeables à fournir par le projet ; élagage silencieux | impossible de « fixer » une valeur ; changer de source efface tout ; pas de liste « ce que la source a changé et que vos surcharges contredisent » | hors liste | moyenne |
| `OBJ-F34` | Chaque instance de niveau charge sa propre copie de la source | chaque instance recrée les Actors et leurs sous-objets de la source sous un paquet à elle ; les assets qu'ils référencent restent partagés par les imports | mémoire, E/S et création d'objets proportionnelles au nombre d'instances × nombre d'Actors de la source ; mal adapté à de nombreuses petites instances | D4, D1 | haute |
| `OBJ-F35` | Réinstanciation par remplacement d'objets | quand une classe change, ses instances sont recréées, leurs propriétés copiées et les références remplacées par balayage du graphe | pause d'éditeur proportionnelle au graphe ; un pointeur non réfléchi reste sur l'ancien objet ; l'identité d'un objet en mémoire change | D1, D10 | moyenne |
| `OBJ-F36` | Annulation par copie complète de l'objet comme chemin par défaut | la sauvegarde pour annulation enregistre une copie sérialisée de tout l'objet, une fois par transaction ; une transaction accepte aussi un changement fourni par l'outil, sans copie de l'objet (section 7 de `editeur.md`) ; tampon borné en mémoire (256 Mo par défaut) ; objet à marquer annulable ; éditeur seulement | même défaut que `EDT-F7` de `editeur.md`, non re-traité ici ; vu du modèle objet : une modification d'une propriété d'un gros objet copie tout l'objet tant que l'outil n'a pas fourni son changement ; une action sans transaction n'est pas annulable ; les transactions anciennes sautent sans prévenir | D4 | moyenne |
| `OBJ-F37` | Mise en place d'un niveau au thread de jeu, retrait par collecte complète | enregistrement par 10 composants, échéance contrôlée entre pas, tout sur le thread de jeu ; collecte complète forcée par défaut au retrait | saccades de streaming dès qu'un Actor ou un composant est lourd ; pause liée à la taille du monde à chaque sortie de niveau | D15, D1 | moyenne |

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
- **Ne stocker que l'écart avec le modèle, sans marque de choix.** Le fichier ne dit pas ce que
  l'auteur a voulu, seulement ce qui diffère aujourd'hui ; un changement de défaut est une
  migration silencieuse.
- **Migrer par des branches écrites à la main dans le code de lecture de chaque classe**, avec
  des numéros posés à la main, et une perte silencieuse de ce que le code ne connaît plus.
- **Quatre mécanismes de composition**, dont deux éteints par défaut, qui perdent des valeurs de
  façons différentes.
- **Faire dépendre le chemin d'un fichier du nom de l'objet.**
- **Tenir une redirection pour un objet de contenu ou pour une ligne de configuration** que
  chaque lecture consulte.
- **Copier à chaque instance de niveau toutes les données de la source.**
- **Annuler en copiant l'objet entier par défaut** quand on n'en change qu'une propriété.
- **Forcer une collecte complète à chaque niveau retiré.**

## 13. Ce que l'app de référence fait bien : la barre à dépasser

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
- **Versions par domaine, notées dans le document, seulement pour les domaines utilisés** : des
  sous-systèmes évoluent à leur rythme sans numéro global partagé, et un document trop récent
  est refusé, le domaine fautif étant nommé dans le journal (le message montré à l'utilisateur
  renvoie au journal).
- **Format de propriétés étiqueté et tolérant** : une propriété inconnue se saute grâce à sa
  taille, une propriété nouvelle garde son défaut, un renommage se déclare, une énumération
  peut renommer ses valeurs.
- **Renommages déclarés dans la configuration**, pris en compte par plugin et par projet, sans
  réécrire les anciens documents.
- **Un fichier par Actor** : deux auteurs sur le même niveau ne se gênent plus, les ajouts et
  suppressions se voient dans la liste des fichiers.
- **Séparer le nom lisible (étiquette) du nom interne**, et fabriquer des identifiants
  déterministes pour les vieux niveaux qui n'en avaient pas.
- **Identifiants composés déterministes** pour le contenu d'une instance de niveau, sans
  registre central.
- **Surcharges d'instance rangées par chaîne d'instances, identifiant d'Actor et sous-objet**,
  avec une table de chemins à corriger, appliquées après le chargement de tous les Actors.
- **Réapplication des écarts d'une instance après reconstruction**, sans écraser ce que le script
  a modifié lui-même.
- **Annulation par échange d'état** (le même enregistrement sert à annuler puis à rétablir) et
  tampon borné en mémoire.
- **Mise en place d'un niveau par étapes** : parents avant enfants, budgets de temps et de
  nombre d'objets.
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
- **EX-21** Un document plus ancien que le code se relit ; un document que le code ne sait pas
  lire correctement n'est jamais lu de travers en silence, et ce qui est refusé est nommé
  (quel domaine, quelle version) (OBJ-F27).
- **EX-22** Chaque conversion d'un ancien document est couverte par un test sur un document de
  chaque version encore lisible, et l'état de conversion d'un document (ce qui a été converti, depuis
  quelle version) se lit sans lire le code (OBJ-F26).
- **EX-23** Ce que le code ne connaît pas (champ retiré, surcharge orpheline, donnée sans
  correspondant) est conservé ou signalé à l'utilisateur et à l'outil ; il n'est jamais perdu
  sans message (OBJ-F28).
- **EX-24** Changer la valeur par défaut d'un type ne change pas en silence le sens des
  documents existants : le changement est visible pour l'auteur et pour l'outil (OBJ-F25,
  CL-21).
- **EX-25** Un renommage de type, de champ ou de valeur d'énumération n'empêche pas de relire
  un ancien document, et ne coûte rien à une construction qui n'ouvre que des documents à jour.
- **EX-26** Une instance d'une composition distingue ce que l'auteur a fixé de ce qui vient de
  la source ; quand elle garde un lien avec la source, ce que l'auteur a fixé n'est pas perdu
  en silence si la source change, et ce qui ne peut plus s'appliquer est listé à l'utilisateur
  (OBJ-F28, OBJ-F33).
- **EX-27** Les classes, les niveaux et les sous-ensembles d'objets se réutilisent, avec
  imbrication ; tant qu'une instance garde un lien avec sa source, elle ne duplique pas les données
  immuables de celle-ci (OBJ-F32,
  OBJ-F34).
- **EX-28** Un objet de document a une identité qui ne dépend ni de son nom, ni de son
  emplacement, ni du nom de son fichier ; elle survit à l'enregistrement, au renommage et au
  déplacement ; une copie reçoit une identité neuve ; l'identité suffit à désigner le même
  objet dans deux versions d'un document (OBJ-F30, OBJ-F31).
- **EX-29** Un renommage ou un déplacement ne casse aucun lien entre documents et ne laisse
  aucun objet de contenu à entretenir (OBJ-F29).
- **EX-30** L'annulation d'une modification coûte en proportion de la modification, non de la
  taille de l'objet ; toute action d'outil est annulable ; sa mémoire est bornée et la perte
  des plus anciennes transactions est annoncée (OBJ-F36 ; voir aussi `EDT-F7` de `editeur.md`).
- **EX-31** L'ajout d'un ensemble d'objets au monde a une durée par frame bornée en temps,
  indépendante de la taille du monde, et sa sortie ne déclenche aucune collecte globale
  (OBJ-F37).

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
- **Q-12** Quelle taille de bloc de stockage (celle de l'app de référence est de 128 Kio) selon la machine
  de référence et les tailles d'entités visées ?
- **Q-13** Les niveaux de détail et le taux de tick variable appartiennent-ils au socle
  d'entités ou à un système au-dessus ?
- **Q-14** Quelle hiérarchie de transformations pour des entités légères, puisque Mass n'en
  propage pas (aucune n'existe dans le cadre, 4.6) ?
- **Q-15** Quel est le plus petit élément du document qui porte une identité stable : l'entité,
  le composant, la propriété, le fichier ? L'app de référence en a plusieurs à la fois (Actor, nœud de
  composant, propriété, paquet, objet désigné par identifiant), qui ne se recouvrent pas.
- **Q-16** Un document porte-t-il une version unique ou une par domaine ? Que fait-on d'un domaine
  inconnu : refus, lecture partielle, conservation ?
- **Q-17** Une valeur par défaut est-elle gravée dans le document ou héritée du type ? Comment un
  changement de défaut se propage-t-il, et qui le voit ?
- **Q-18** Une instance de composition garde-t-elle un lien vivant avec sa source, ou se détache-t-elle
  (copie) ? L'utilisateur choisit-il, et quand ?
- **Q-19** Comment montrer à l'utilisateur ce qui n'a pas pu se réappliquer après un changement de
  la source (écart orphelin, champ retiré) ?
- **Q-20** Deux versions d'un même document peuvent-elles se fusionner sans outil dédié, si chaque
  entité y est un enregistrement identifié ?
- **Q-21** L'annulation est-elle un journal de commandes ou une copie d'état ? Que devient une action
  qui n'est pas une commande ?
- **Q-22** Le nom lisible d'une entité est-il une donnée comme une autre, séparée de l'identité et du
  fichier ?

## 15. Limites de cette spec

Ce qui reste hors d'atteinte ou incertain après la lecture du 2026-11-17.

**Lu au troisième passage, pour le design `scene.md` (DEC-066)** : les versions d'un document et
leur relecture (4.7) ; les compositions réutilisables et leurs surcharges (4.8) ; les
identités (4.9) ; la mise en place d'un niveau sous budget (4.10) ; l'annulation (section 7, CL-32,
OBJ-F36) ; les tailles d'un Actor et de ses composants (section 7). Ce qui reste incertain de ces sujets est
listé ci-dessous.

- **Compaction du pointeur dans la table d'objets** : tranchée par lecture : le pointeur est stocké en clair par défaut ; la variante compactée n'est activée par aucun réglage du source lu (la présence éventuelle d'un réglage dans un projet n'est pas lue).
- **Tailles des classes dans un jeu cuit** `[à vérifier]` : relevées en build éditeur de développement seulement (section 7). Le lever demande de compiler une cible de jeu et d'empaqueter un projet d'essai sur la machine de référence, puis de relever les mêmes tailles ; le jeu cuit est plus petit d'une quantité inconnue. La taille propre de la structure de tick n'est pas relevée (au plus 192 octets d'après la différence entre composant et objet de base) ; la lever demande un petit module d'essai compilé qui affiche cette taille.
- **Outil de génération de code d'en-têtes** : lu par sa structure. C'est un programme séparé, lancé avant la compilation, qui analyse les déclarations de classes, de structures, d'énumérations, de fonctions et de propriétés dans les en-têtes, puis écrit, pour chaque en-tête, un fichier d'en-tête généré (corps des classes, code de sérialisation selon le type d'archive) et un fichier d'implémentation (tables statiques de paramètres de classes, de structures, d'énumérations, de propriétés et de fonctions, liaison des fonctions natives, et un enregistrement qui porte une empreinte de contenu), plus un fichier d'initialisation par module. Reste `[à vérifier]` le détail de chaque table générée et l'ordre exact d'enregistrement, qui n'ont pas été lus ligne à ligne.
- **Fusion de deux versions d'un même document** `[à vérifier]` : aucune fusion automatique n'a été lue dans le chemin général ; l'outil de fusion des plans graphiques et les fonctions de fusion d'un système de contrôle de version n'ont pas été ouverts (les lire, ou fusionner deux versions d'un niveau dans l'éditeur, lèverait le point). Un détecteur d'identifiant d'Actor dupliqué (CL-30) n'a pas été trouvé par recherche ; une recherche négative ne prouve pas l'absence.
- **Identité d'un nœud de composant à la copie, identité d'une chaîne de noms d'annulation après renommage** `[à vérifier]` : non lues ; il faudrait lire la copie d'une classe assemblée et la résolution d'une référence persistante de l'annulation après un renommage.
- **Surcharges d'instances de niveau** : lues par leur stockage et leur application. `[à vérifier]` si elles se servent du mécanisme par état de modification (4.8, C) : la recherche par nom est négative, mais un appel indirect lui échapperait ; le lever demande de suivre une écriture de surcharge à l'exécution. `[à vérifier]` ce que l'éditeur montre quand une surcharge n'a plus de cible (lire l'interface de l'instance, ou observer). Variante figée (Packed Level Actor) : lue par son en-tête seulement ; lire son constructeur lèverait le point.
- **Conservation des inconnues** : réglage du code éteint et aucune activation dans la configuration de base ; le remplacement de classe manquante dépend de ce réglage, d'un réglage propre et d'une option de compilation de sûreté de type, allumée dès que les données d'édition sont présentes sauf avec les poignées d'objets distants (lu) : éteint par défaut. Rien d'incertain n'y reste, hors le défaut du réglage propre (lu éteint avec le réglage général ; son défaut propre n'est pas relu).
- **Réplication et positions `f64`** : la réplication et les positions en double précision (D12, demandées à `ecs.md`) ne sont pas couvertes ici ; elles le sont dans `reseau.md` et `monde.md`.
- **Sérialisation des propriétés** (hors le format étiqueté, lu en 4.7), **réplication,
  compilation des Blueprints (hors l'héritage de composants et la réinstanciation, lus en
  4.8), éditeur de propriétés** : relèvent d'`assets-*`, `reseau`, `script`, `editeur`.
- **Références souples** : tranchées par lecture. Une référence est un chemin (paquet, asset,
  sous-chemin) ; la résoudre cherche d'abord l'objet en mémoire, passe par l'objet englobant
  pour un sous-objet, applique les renommages déclarés si l'objet est introuvable, puis suit
  les marqueurs de redirection ; la charger fait la même chose, après chargement synchrone du
  paquet ; la version asynchrone charge le paquet de premier niveau puis résout le
  sous-chemin. Aucun balayage global n'a lieu dans ce chemin. Pendant l'enregistrement d'un
  paquet, la résolution est refusée. Dans l'éditeur, pendant un jeu d'essai, le chemin est
  réécrit à la volée avec un préfixe de session.
- **Tailles d'Actor et de composants** : relevées en éditeur par observation (section 7) ; la
  taille de l'en-tête d'objet (40 octets en jeu) et de l'entrée de table (24 octets) sont
  fondées sur le décompte des membres (le contrôle de compilation de 40 octets n'existe que
  sous une option éteinte par défaut). Voir plus haut pour ce qui reste à relever.
- **Marquage incrémental** : lu pour son déclenchement, sa limite de temps et sa suspension ;
  la gestion des mutations pendant la suspension n'est pas approfondie.
- **Effet réel des clusters sur un jeu cuit** : critères lus ; le gain mesuré dépend du
  projet, et la configuration de base les désactive pour assets et Actors.
- **Mass** : lu en profondeur pour le stockage, les requêtes, l'exécution, les commandes
  différées, les observateurs, les signaux et le lien avec les Actors. Non lu : la
  réplication de Mass, les modules de mouvement, de navigation, d'objets intelligents, de
  génération, la mise à jour par lots des maillages instanciés, le détail du résolveur de
  dépendances (algorithme de tri). Lus au troisième passage : la compaction automatique (4.6)
  et l'absence de hiérarchie de transformations.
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
| Écrire une propriété d'une classe ou d'un objet par nom | action | console (deux variantes, avec ou sans notification d'édition), éditeur, script | oui | refusée dans l'éditeur (message) ; hors éditeur, aucune annulation (lu) |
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
| Créer un objet, un Actor, un composant | action | code, éditeur (placer, glisser), script, console (commande de triche : créer un Actor par nom de classe devant le joueur) | partiel | pas de commande typée pour un composant ni pour un objet quelconque ; les commandes de triche sont absentes des builds finaux par défaut (lu) |
| Détruire un Actor | action | code, script, éditeur, console (commandes de triche : détruire la cible, détruire tous les Actors d'une classe) | partiel | idem : hors builds finaux par défaut |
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
| Compaction des entités | réglage | réglage de projet (activation, tranche de temps par frame) et variable de console de triche | oui | tourne seule à chaque frame ; aucune action pour la déclencher à la demande (lu) |
| Signaler des entités (immédiat ou avec délai), s'abonner à un signal | action / événement | code | non | |
| Création, destruction, changement de composition d'entités | action | code, commandes différées, traits de configuration (éditeur) | partiel | pas de commande console générique |
| Annuler, rétablir la dernière transaction | action | éditeur (menu, raccourci), console de l'éditeur, code | oui (console) | éditeur seulement ; thread de jeu ; sans sortie structurée |
| Ouvrir, fermer une transaction autour d'une série de modifications | action | code, éditeur | non | aucune commande ; sans elle l'annulation ne voit rien (CL-32) |
| Lire les versions par domaine utilisées par le code | lecture | journal de développement (builds non finaux) | partiel | texte ; la liste des versions d'un document donné se lit dans son en-tête, par l'éditeur ou par un outil de comparaison d'en-têtes |
| Mettre à niveau en lot des documents anciens | action | outil en ligne de commande de réenregistrement | oui | réécrit les fichiers : un fichier modifiable est réenregistré normalement ; sans le mode de vérification, un fichier en lecture seule est ignoré avec un avertissement ; avec lui, il est signalé et enregistré dans un fichier temporaire (lu, ce n'est pas un essai à blanc) ; la vitesse n'est pas établie `[à vérifier : le lever demande de mesurer sur un projet d'essai]` |
| Déclarer un renommage de type ou de champ | réglage | fichiers de configuration (moteur, plugin, projet) | oui | texte ; lu au démarrage |
| Conserver les propriétés inconnues (éditeur) | réglage | console, configuration | oui | désactivé par défaut ; une vingtaine de variables de console (général, tous les objets, objets créés en cours de jeu, inconnus, remplacement, diagnostic) |
| Activer les surcharges d'instances de niveau | réglage | réglages expérimentaux de l'éditeur et réglage du projet (règle de propriétés surchargeables) | partiel | désactivé par défaut |
| Poser, réinitialiser les surcharges d'une instance de niveau | action | éditeur, code | non | aucune commande ; aucun résultat structuré |
| Lire l'identifiant d'un Actor, d'une instance de niveau, la chaîne d'instances | lecture | éditeur (propriétés), code | partiel | aucune commande console lue |
| Régler les budgets de mise en place d'un niveau (temps, granularités, collecte à la sortie) | réglage | console, configuration | oui | une dizaine de valeurs indépendantes (4.10) |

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
