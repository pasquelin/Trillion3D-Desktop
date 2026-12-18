# Spec — Mémoire et conteneurs du socle (Core)

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-17 |
| **Modules UE parcourus** | Core (mémoire plateforme, allocateurs, conteneurs, table des noms internés) ; comptages de usage dans Engine, Renderer, RenderCore |
| **Design associé** | `docs/specs/P1/001-core/spec-technique/core.md` |

## 1. Périmètre

Cette spec couvre : l'allocateur général et son choix par plateforme, les allocateurs spécialisés (linéaires, à pile, par thread, pages), le suivi mémoire bas niveau, la mémoire virtuelle (réservation, commit), les conteneurs du socle (tableau dynamique, tableau creux, ensemble, table associative, tableau de bits, chaînes, noms internés), et les motifs d'allocation sur le chemin chaud d'une frame.

Elle laisse à d'autres specs : les tâches, threads et verrous du socle (`core-taches-threads`), le modèle objet et le ramasse-miettes (`core-modele-objet`), la boucle de frame (`core-boucle-de-frame`). Les allocateurs de ressources GPU ne sont pas couverts.

Les variantes d'allocateur pour consoles, mobiles, serveurs à fork et outils de débogage lourds sont ignorées, sauf mention.

## 2. Rôle du système

- Fournir une adresse mémoire alignée pour une taille donnée, depuis n'importe quel thread, pour tout le moteur.
- Rendre la mémoire à l'OS quand elle n'est plus utile, sans bloquer les threads temps critique.
- Offrir des allocateurs « en bloc » (linéaire, pile) dont la libération est groupée.
- Gérer les réservations d'espace d'adressage avec commit à la demande.
- Compter et étiqueter la mémoire par catégorie, hors versions finales.
- Fournir des conteneurs génériques dont la politique de mémoire est un paramètre (allocateur), avec capacité en excès (marge) et déplacement par copie mémoire.
- Fournir des noms internés : chaînes uniques comparées par identifiant, partagées par tout le moteur.
- Fournir les chaînes de caractères du moteur, bâties sur le tableau dynamique.

Presque tout le moteur dépend de ce socle : chaque conteneur passe par l'allocateur général sauf configuration explicite.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Core | socle du moteur | module le plus bas |
| Allocateur « binned » | allocateur à classes de taille (bins) | existe en plusieurs générations coexistantes |
| Cache par thread | listes libres propres à chaque thread | évite le verrou |
| Lot de transfert | lot de blocs libres échangé entre cache thread et réserve globale | unité de transfert |
| Pile mémoire par thread | allocateur à pile par thread avec marques | libération en bloc |
| Allocateur linéaire | allocation par avancée de curseur, libération totale | pas de libération individuelle |
| Bloc de mémoire virtuelle | réservation d'adresses avec commit/decommit par pages | |
| Slack | capacité réservée en excès d'un conteneur | marge de croissance |
| Tableau creux (sparse array) | tableau à trous avec liste libre | indices stables |
| Ensemble compact | variante d'ensemble à index compact | non défaut |
| Noms internés | chaînes internées, identifiant + numéro | |
| LLM (Low Level Memory Tracker) | suivi mémoire bas niveau par étiquette | hors versions finales |

## 4. Flux de bout en bout

Flux A — petite allocation puis libération depuis un autre thread (cas courant).

1. Un thread de travail demande 100 octets, alignement standard. L'appel est inline, passe un contrôle d'initialisation, ouvre un chronomètre optionnel de l'allocateur, puis appelle l'allocateur global par appel virtuel.
2. L'allocateur arrondit la taille à la classe supérieure (table de conversion taille vers classe, pas de 8 octets). Si la taille dépasse la limite des petites classes ou si l'alignement dépasse 16 octets, il peut promouvoir vers une classe plus grande ou bascule en grande allocation.
3. Le thread consulte son cache : une liste « partielle » et éventuellement une liste « pleine » par classe. Si la partielle est vide et la pleine présente, elles s'échangent. Si les deux sont vides, il tente de prendre un lot dans le recycleur global (liste sans verrou par classe). En dernier recours, il verrouille la table de la classe et prend des blocs dans une page de 64 Ko, ou obtient une nouvelle page depuis le cache de pages OS.
4. Un autre thread libère ce pointeur. L'adresse est alignée sur 64 Ko : l'en-tête de page donne la classe sans recherche. Le bloc est poussé dans la liste du thread libérant (il n'y a pas de notion de propriétaire d'origine). Quand la liste partielle atteint 64 blocs ou 64 Ko, elle devient « pleine » ; si la pleine est déjà occupée, elle est envoyée au recycleur global, et si celui-ci est plein (8 lots par classe), le lot est rendu sous verrou de table : chaque bloc est remis dans sa page d'origine, et une page entièrement libre retourne au cache de pages OS.
5. Le cache de pages OS garde jusqu'à 64 entrées ou 64 Mo ; au-delà, il rend à l'OS. Le thread temps critique peut déléguer ces libérations OS.

Flux B — grande allocation. Taille arrondie à la granularité OS, prise sous un verrou global dans le cache de pages ou à l'OS, métadonnées dans une table de hachage d'infos de pages (verrouillée). Un agrandissement ou un rétrécissement d'une grande allocation peut se faire sur place s'il reste de la capacité dans les pages déjà commitées ; sinon : nouvelle allocation, copie, libération.

Flux C — allocation de frame. Un thread ouvre une marque sur sa pile mémoire, alloue des tableaux de la frame par avancée de curseur, puis la destruction de la marque libère en bloc. Les pages de la pile (64 Ko, ou petites pages de 1008 octets) viennent d'une liste sans verrou ; les gros blocs passent par l'allocateur général.

Flux D — chemin « rien ne change ». Quatre opérations de tableau se distinguent par ce qu'elles font de la mémoire : la remise à zéro qui conserve la capacité détruit les éléments sans rien libérer (elle ne réalloue que si on lui annonce une taille attendue supérieure à la capacité) ; le vidage libère sans condition (ou ramène la capacité exactement à la marge demandée) ; le retrait d'éléments et la réduction de taille appliquent par défaut les seuils de rétrécissement. Un tableau réutilisé à chaque frame ne coûte donc rien avec la première, et libère puis redemande sa mémoire chaque frame avec la deuxième ; la troisième ne le fait que si la taille oscille assez (voir CL-4).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | demande de bloc (taille, alignement) | tout le moteur | extrême | via appel virtuel global |
| entrée | demande de redimensionnement | conteneurs | haute | peut rendre le même pointeur |
| entrée | demande de taille « quantifiée » | conteneurs | à chaque croissance | permet d'utiliser toute la classe |
| sortie | pointeur ou échec fatal (mémoire insuffisante) | appelants | | variantes « essayer » qui retournent nul |
| sortie | taille réelle d'un bloc | conteneurs, outils | moyenne | |
| entrée | demande de « trim » (vider caches) | changement de niveau (via le moteur), fin d'une purge du ramasse-miettes, appel explicite ; sur Mac, jamais la pression mémoire de l'OS | rare | par thread ou global |
| entrée | prise en main / rendu des caches d'un thread | ordonnanceur de tâches | à chaque réveil/sommeil de worker | contrat avec `core-taches-threads` |
| sortie | statistiques de l'allocateur | outils, CSV | périodique hors finale | |
| entrée | étiquette de portée | tout code | haute | hors finale |
| sortie | niveau de pression mémoire OS (nominal, alerte, critique) | lecture dans les statistiques de plateforme | à la demande | sur Mac, trois sources de notification sur la file principale écrivent seulement une variable d'état ; elles ne déclenchent aucun vidage |
| sortie | noms internés : id comparaison, id affichage, numéro | tout | extrême | 8 octets typiques |

## 6. Modèle d'exécution

Allocateur général : thread-safe en interne ; l'allocation sans verrou n'est vraie que si le cache du thread est actif. Un thread qui n'a pas de cache (thread tiers, pendant l'initialisation) passe par le verrou de table à chaque appel. Les caches sont enregistrés dans une liste globale protégée par un verrou. Un « trim » incrémente une époque ; chaque thread vide son cache quand il constate la nouvelle époque, ou un thread unique les vide tous (réglable ; sur bureau, ce second chemin est sauté, voir le paragraphe suivant). Le cache d'un thread endormi peut être rendu à la demande.

Qui déclenche un « trim », et ce qu'il fait réellement (lu). Il y a deux appels distincts. (1) Le trim de l'allocateur : il diffuse d'abord un message « libérez ce que vous pouvez » aux modules abonnés du socle (la réserve de pages de la pile mémoire, le cache du répartiteur d'entrées-sorties…), puis demande à l'allocateur de vider ses caches ; sur les allocateurs à classes de taille, cela incrémente l'époque, et sur bureau seuls les threads nommés vident leur cache tout de suite ; les threads de tâches et d'arrière-plan ne sont pas visités par cette diffusion et ne vident le leur qu'à leur prochain endormissement, quand ils constatent la nouvelle époque. Un thread qui ne s'endort jamais ne vide donc jamais son cache. (2) Le trim du moteur, appelé entre deux niveaux : il force un ramasse-miettes complet, vide les files du rendu et du RHI, puis ne fait que diffuser le message aux abonnés, sans appeler le trim de l'allocateur lui-même. Ce dernier est appelé par le ramasse-miettes, à la fin d'une purge incrémentale (un tick supplémentaire après la fin de la destruction des objets) et à la fin d'une purge complète. En pratique, sur Mac, le vidage des caches (caches de threads, lots du recycleur, réserve de pages de la pile mémoire, message aux abonnés) n'a lieu qu'en fin de purge du ramasse-miettes (environ une fois par minute en jeu) et aux changements de niveau ; rien ne le déclenche sur pression mémoire de l'OS. Cela ne concerne pas le rendu des blocs au système, qui n'attend pas le trim (voir la fin du paragraphe). Lors d'un manque de mémoire fatal, le chemin générique (celui de Mac) journalise, diffuse un message « mémoire insuffisante » distinct, puis termine le processus ; seule la variante iOS diffuse d'abord le message de libération. Avec la troisième génération, un bloc de classe dont tous les éléments sont revenus au pool est rendu à l'OS dans la foulée, sans attendre le trim (tant que ses éléments libres restent dans un cache de thread ou dans le recycleur global, le bloc est gardé), et chaque grande allocation (plus de 128 Ko) repart directement à l'OS à sa libération : le trim ne vide alors que les caches de threads et les lots du recycleur.

Pile mémoire : propriété exclusive du thread qui la possède (accès par stockage local au thread). Les marques sont emboîtées strictement (ordre LIFO, vérifié par assertion). Une pile ne se partage pas.

Allocateur linéaire à blocs : soit un verrou par allocation (mode partagé), soit un accesseur par thread qui possède son propre bloc ; la mémoire non utilisée du bloc de chaque thread est perdue. Allocateur linéaire virtuel : verrou par allocation ; décommit seulement à la remise à zéro ou quand le compteur de références retombe à zéro.

Noms internés : table fragmentée (256 fragments, 1024 si la casse est préservée) en double exemplaire (comparaison insensible à la casse, affichage). Lecture sous verrou lecteur-écrivain par fragment ; écriture sous verrou exclusif ; l'allocateur de blocs d'entrées a son propre verrou. Contention attendue entre thread de jeu et chargement asynchrone.

Conteneurs : aucune synchronisation interne (sauf files et allocateurs spécialisés). Les accès concurrents doivent être pris en charge par l'appelant.

## 7. Mémoire

Allocateur général sur Mac : l'allocateur est choisi au démarrage par ordre de priorité : allocateur système forcé (argument de ligne de commande, variable d'environnement, analyseur de threads), puis une bibliothèque tierce rapide pour l'éditeur et les outils, puis une bibliothèque tierce alternative, puis la deuxième génération de l'allocateur à classes de taille, puis la troisième, puis la première. Dans un jeu empaqueté sur Mac, la règle de build fixe par défaut la troisième génération (allocateur à réservation d'adresses par classe) quand le projet ne choisit rien ; l'éditeur et les outils prennent la bibliothèque tierce rapide. Sur les plateformes mobiles Apple (autre chemin de code que le Mac de bureau), la troisième génération exige une autorisation d'espace d'adressage étendu et se replie sinon sur l'allocateur système ; le chemin Mac de bureau ne fait pas ce contrôle.

Taille de page : la taille de page lue est celle du noyau (16 Ko sur Apple Silicon). La « page » de l'allocateur est le maximum entre 64 Ko et la page OS, donc 64 Ko. Le commit et le decommit de mémoire virtuelle s'alignent sur la page OS. Un alignement de 64 Ko pour les pages de l'allocateur ne peut pas s'obtenir directement d'un simple mappage : UE sur-alloue puis rogne le surplus. Le conseil donné à l'OS pour libérer est « réutilisable » : la mémoire reste attribuée au processus jusqu'à pression, ce qui trompe les compteurs de résidence.

Classes de taille (2e génération, mode normal) : 51 classes, 16 à 32 752 octets, pas de 16 jusqu'à 208 puis progression irrégulière choisie pour limiter la perte en fin de page de 64 Ko (jusqu'à quelques centaines d'octets). Alignement standard 16, minimum 8 pour la classe 8 octets de la 3e génération. Alignement supérieur à 16 jusqu'à 256 : promotion à une classe adaptée ; au-delà : grande allocation. Troisième génération (celle par défaut sur Mac) : un bloc d'adresses unique est réservé au démarrage, découpé en une zone de 1 Go par classe ; avec 77 classes sur Mac (52 jusqu'à 28 Ko, puis 25 classes par pas de 4 Ko jusqu'à 128 Ko ; sur les plateformes qui confient les grosses allocations à un cache de pages, le plafond est 28 Ko et il n'y a que 52 classes), cela représente 77 Go d'espace d'adressage réservé sans réserve de mémoire physique. Chaque classe commit par blocs (au moins une page OS, choisie pour minimiser la perte de queue), avec deux arbres de bits (bloc commité, bloc plein) ; les métadonnées d'un bloc sont dans un tableau d'infos par classe, et l'en-tête libre est à la fin du bloc. Un pointeur est relié à sa classe par simple décalage de son adresse relative à la base : aucune table de recherche, aucun verrou pour savoir si c'est une petite ou une grande allocation. Quand un bloc devient entièrement libre, il est decommité immédiatement (sans passer par un cache de pages). La taille de page maximale annoncée pour cette génération est 16 Ko ; l'Apple Silicon est exactement à cette limite, donc sans marge. Les caches par thread, lots de transfert et recycleur global sont les mêmes que pour la deuxième génération.

Grandes allocations sur Mac avec la troisième génération : le cache de pages OS n'est pas utilisé (il n'est activé que pour Windows et mobiles). Chaque allocation au-dessus de 128 Ko réserve et commite une plage dédiée par appel système, chaque libération la rend à l'OS, et les métadonnées de la plage passent par une table protégée par le verrou global des grandes allocations. Un tableau qui grandit au-delà de 128 Ko provoque donc, à chaque dépassement de capacité, un appel système de réservation, une copie complète, puis un appel système de libération.

Quatrième génération : même organisation en pages de 64 Ko que la deuxième, mais avec une table annexe (indexée par adresse) qui remplace l'en-tête de page et une classe de 8 octets ; 52 classes jusqu'à 32 Ko. Elle est présente mais n'est ni le choix par défaut sur Mac ni l'objet d'une règle de build Mac ; son utilité pratique est donc inconnue.

Grandes pages : un allocateur de très grandes pages (pages de 2 Mo, 4 Go d'adresses réservés, moitié pour les petites classes, cache de 128 Mo) existe mais est désactivé par défaut (option à 0) et réservé à Windows et à une partie des plateformes ; aucun usage de pages géantes (drapeau noyau de pages 2 Mo) n'apparaît dans le chemin mémoire de Mac. Sur Apple Silicon, le moteur reste donc sur des pages de 16 Ko.

Surcoût par bloc : aucun en-tête par bloc ; la classe est lue dans l'en-tête de la page (adresse masquée). Pour la grande allocation, métadonnées en table de hachage. Les blocs libres stockent leur chaînage dans leur propre mémoire (taille minimum 8 à 16 octets).

Caches : par classe, une liste partielle et une pleine, seuil 64 blocs ou 64 Ko par lot, jusqu'à 8 lots recyclés par classe avant retour (valeurs par défaut lues).

Allocateurs spécialisés et durée de vie :
- Pile mémoire par thread : durée = portée de la marque ; usage massif dans le rendu (plusieurs centaines d'usages recensés comme allocateur de tableaux de frame, quelques dizaines de marques explicites).
- Linéaire à blocs : blocs de 64 Ko par défaut, arrondis à la puissance de deux ; durée = celle de l'allocateur ; adapté aux données de travail d'une tâche parallèle ou aux données globales qui ne sont jamais libérées.
- Linéaire virtuel : réservation unique, commit par pages, libération par remise à zéro ou comptage de références ; thread-safe.
- Pile virtuelle : réservation, signets à portée, page de garde ; trois politiques de decommit : jamais avant destruction, à chaque fois que la pile se vide, ou « excès » (on décommit au-delà du plus haut niveau récent seulement si l'économie dépasse un quart du commit).
- Allocateur de pages à taille fixe sans verrou : pages de la pile mémoire ; ses blocs ne sont jamais rendus avant la fin du programme.
- Allocateur linéaire concurrent (expérimental) : un bloc de 64 Ko par thread, aligné sur 64 Ko pour retrouver son en-tête par masquage de l'adresse ; chaque allocation incrémente un compteur atomique du bloc, chaque libération le décrémente, et le bloc est rendu quand le compteur retombe à zéro ; les blocs de 64 Ko viennent d'une réserve sans verrou. Il supporte les allocations surdimensionnées (bloc dédié à compteur 1). C'est l'allocateur de tous les tableaux, ensembles, tableaux de bits et tableaux creux de rendu « par frame » (environ 560 usages recensés dans le rendu et le graphe de rendu) : la mémoire d'une frame est libérée automatiquement quand tous ses objets ont été libérés, sans marque ni ordre LIFO, ce qui autorise des durées de vie qui se chevauchent entre threads.
- Allocateurs en ligne des conteneurs : N éléments stockés dans l'objet, repli sur un allocateur secondaire ; un tableau « fixe » échoue au-delà de N ; une variante non relocalisable interdit de déplacer l'objet. Environ 650 usages d'allocateur en ligne dans les modules moteur et rendu lus. Pour les tableaux, le comportement « rétrécir à la libération » est une propriété de l'allocateur : vrai pour le tas par défaut, faux pour la variante « sans rétrécissement » et pour les allocateurs linéaires de frame.

Table associative et ensemble (lu) : une table associative est un ensemble de paires, donc une seule structure. L'ensemble par défaut est un tableau creux d'éléments dont chacun porte, en plus de sa valeur, un lien vers le suivant de sa chaîne et son index de bucket (8 octets de surcoût par élément) ; une table de têtes de chaîne distincte stocke un index par bucket. La recherche : hachage, masque (taille de table puissance de 2), lecture de la tête, puis suivi de la chaîne dans le tableau d'éléments (accès éparpillés, un défaut de cache probable par maillon). Le nombre de buckets est la puissance de 2 supérieure à (éléments / 2 + 8) dès 4 éléments, sinon un seul ; un rehash complet est déclenché quand la taille souhaitée dépasse l'actuelle. Les suppressions laissent des trous dans le tableau d'éléments (liste libre), qui sont réutilisés par les insertions suivantes ; l'itération saute les trous via le tableau de bits d'occupation. Les indices sont stables, l'ordre d'itération ne l'est pas. L'ensemble compact (désactivé par défaut) place éléments, index de chaînage et table de têtes dans une seule allocation ; les index tiennent sur 1, 2 ou 4 octets selon la capacité ; le nombre de têtes est la puissance de 2 inférieure à la moitié de la capacité (donc des chaînes plus longues, choix assumé en faveur de la taille) ; une suppression déplace le dernier élément dans le trou, donc éléments toujours contigus mais indices non stables ; une croissance sans changement de largeur d'index se fait en déplaçant les sous-tables dans le même bloc. La fonction de hachage des pointeurs applique un mélange 64 bits avant le masque ; les valeurs entières et chaînes ont leur propre fonction (non lue en détail).
Table associative triée (lu) : un tableau de paires trié par clé ; recherche par dichotomie, insertion et suppression en O(n) ; deux fois moins de mémoire que la table de hachage ; plus rapide que celle-ci pour de petits effectifs, plus lente quand n croît (selon sa propre documentation).
Tableau paginé et tableau par morceaux (lu) : le tableau paginé est un tableau de pages (un tableau dynamique par page, 16 Ko par défaut) : éléments contigus dans une page seulement, adresses stables tant qu'on ne redimensionne pas, moins sensible à la fragmentation que un grand bloc, indexation par division et reste. Le tableau par morceaux est un tableau de pointeurs vers des morceaux de taille fixe alloués un à un avec l'allocateur général (un appel d'allocation par morceau).

Files et listes sans verrou (lu) : (1) file multi-producteurs/consommateur unique : un nœud alloué par élément avec l'allocateur général, échange atomique en tête ; (2) file producteur/consommateur uniques : nœuds recyclés et jamais rendus avant destruction ; (3) ancienne file chaînée à un nœud par élément (annoncée comme à retirer) et ancienne file circulaire à capacité fixe (annoncée comme à retirer) ; (4) pile « tout consommer » multi-producteurs : poussée atomique, extraction de l'ensemble de la pile d'un coup, ordre LIFO ou FIFO au prix d'une inversion ; (5) pile et file de pointeurs sans verrou : les maillons sont des entrées d'un tableau global d'indices à 26 bits (2 puissance 26 maillons au maximum, soit 67,1 millions ; voir CL-18) avec compteur anti-ABA dans les bits hauts, alloués par pages de 16 384 maillons qui ne sont jamais rendues ; (6) tampon triple pour l'échange de dernières valeurs entre deux threads par échange d'indices ; (7) table associative à tranches de verrous lecteur-écrivain pour la concurrence (accès par fonctions de rappel, pas de référence rendue). Presque toutes allouent un nœud par élément via l'allocateur général : une file d'événements très sollicitée est donc aussi un producteur d'allocations. Le tampon circulaire par défaut (anneau) n'est pas thread-safe.

Disposition des données : tableau dynamique contigu, éléments déplacés par copie mémoire pour les types le permettant ; tableau creux : tableau d'éléments plus tableau de bits d'occupation, trous chaînés dans l'espace de l'élément (liste libre doublement chaînée) et recherche du plus bas indice libre possible ; ensemble et table associative : voir ci-dessus ; tableau de bits : mots, avec 4 mots en ligne par défaut.

Suivi mémoire par étiquette (lu) : désactivé en version finale ; en développement, chaque allocation du moteur est enregistrée dans une table pointeur vers (taille, groupe d'étiquette) répartie en tranches à verrou, ce qui ajoute au chemin d'allocation : un verrou lecteur d'état d'activation, une lecture de la pile d'étiquettes du thread, un verrou propre au thread pour mettre à jour ses compteurs, une addition atomique globale, une recherche du groupe de l'étiquette active (verrou partagé global au premier passage) et une insertion dans la table ; la libération fait la recherche inverse. Deux suivis coexistent : « plateforme » (pages obtenues de l'OS) et « défaut » (mémoire allouée par les allocateurs du moteur). Les étiquettes sont hiérarchiques, des jeux d'étiquettes optionnels s'activent à la ligne de commande, des instantanés sont publiés périodiquement vers des fichiers CSV et des compteurs de statistiques. Un mode de rapport de marge de tableaux (taille et pile d'appel par site d'allocation) existe, désactivé à la compilation. La mémoire interne du suivi vient de son propre allocateur direct de l'OS.

Chaînes : tableau dynamique de caractères sur 16 bits (sur Mac, le caractère moteur est un code UTF-16) avec terminateur, donc une allocation par chaîne, sans stockage en ligne pour les petites chaînes ; une variante en UTF-8 existe, ainsi qu'une chaîne partagée immuable à comptage de références stockée derrière un pointeur sur son premier caractère ; un nom interné : 8 octets (identifiant comparaison, identifiant affichage ou nombre) ; entrées stockées dans des blocs de 64 Ki unités, longueur 1024 caractères max, ASCII ou large selon le contenu.

## 8. Invariants

- INV-1 : tout pointeur rendu respecte l'alignement demandé, au moins 16 octets sauf classes de 8.
- INV-2 : un bloc libéré par n'importe quel thread retourne dans une page de la bonne classe, sans table de recherche pour les petites tailles.
- INV-3 : les pages de l'allocateur sont alignées sur 64 Ko ; un pointeur aligné sur 64 Ko est une grande allocation, un autre est une petite.
- INV-4 : une marque de pile mémoire ne se détruit que dans l'ordre inverse de sa création.
- INV-5 : un conteneur ne conserve pas de pointeur interne stable à travers une croissance (tableau dynamique) ; le tableau creux et la table associative donnent des indices stables.
- INV-6 : un nom interné ne se libère jamais pendant la vie du processus ; deux noms de même texte (casse ignorée) ont le même identifiant de comparaison.
- INV-7 : la croissance d'un conteneur est quantifiée sur la taille réelle de la classe de l'allocateur : la capacité annoncée est la capacité utilisable.
- INV-8 : une allocation au-delà de la mémoire disponible est fatale par défaut ; une variante dédiée rend nul.

## 9. Cas limites et pièges

- CL-1 Pression mémoire. Sur Mac, les trois niveaux de pression OS ne mettent à jour qu'une variable d'état lue dans les statistiques ; rien dans le chemin Mac lu ne vide les caches en réaction (recherche faite dans le socle, le moteur et le lanceur : aucun abonné). Le « trim » existe mais ses déclencheurs sont ceux décrits en section 6 : fin de cycle du ramasse-miettes, changement de niveau, appel explicite. Il ne fait que vider les caches (la mémoire déjà entièrement libre repart à l'OS sans l'attendre), ce qui provoque ensuite une rafale de verrous quand tous les threads se remplissent. Un thread de tâche qui ne s'endort pas garde son cache.
- CL-2 Pages de 16 Ko. La troisième génération annonce 16 Ko comme page maximale supportée sans perte excessive ; l'Apple Silicon est à ce seuil exact. Un bloc de classe de 16 octets tient dans une page de 4 Ko sans perte sur x86 mais le plus petit bloc commitable fait 16 Ko ici, donc les classes rares coûtent une page de 16 Ko chacune dès la première allocation.
- CL-3 Decommit « réutilisable » sur Apple : la mémoire rendue reste comptée tant que l'OS ne la récupère pas ; un suivi par résidence surestime.
- CL-4 Rétrécissement par défaut. Seuls le retrait d'éléments et la réduction de taille appliquent des seuils : la capacité est ramenée à la taille si la marge atteint 16 Ko ou si moins des deux tiers sont utilisés, et seulement si la marge dépasse 64 éléments (ou si le tableau devient vide). La remise à zéro qui conserve la capacité ne libère rien ; le vidage libère sans condition, sans seuil. Le piège dépend donc de l'opération employée : un tableau réutilisé à chaque frame par vidage est libéré puis réalloué à chaque frame ; par remise à zéro il garde sa capacité ; par retraits d'éléments il n'est libéré que si sa taille oscille au-delà des seuils. Les variantes « sans rétrécir » des retraits existent mais ne sont pas le défaut.
- CL-5 Marge de croissance : pour un premier ajout isolé, 4 éléments ; ensuite taille + 3/8 + 16 éléments, puis arrondi à la classe. Une allocation initiale demandée d'un coup (taille connue) n'a aucune marge.
- CL-6 Remise à zéro avec réservation : la remise à zéro qui conserve la capacité ne réalloue que si la taille attendue annoncée dépasse la capacité ; elle se comporte alors comme un vidage vers cette capacité exacte (libération puis allocation, sans marge de croissance).
- CL-7 Réallocation d'une grande allocation : sur place seulement si les pages déjà commitées suffisent ; sinon copie complète.
- CL-8 Tableau de bits : 4 mots en ligne, soit 256 bits sans allocation, puis tas.
- CL-9 Ensemble : la table de hachage compte au moins 8 + N/2 têtes de chaîne (puissance de 2), ou 1 pour moins de 4 éléments ; le rétrécissement de la table suit celui du tableau d'éléments ; un ajout peut donc déclencher un rehash complet.
- CL-10 Noms internés : la création d'un nom à partir d'une chaîne exige le hachage, le verrou du fragment, et éventuellement la croissance (x2 à 90 % de remplissage) ; une chaîne dynamique convertie en nom sur le chemin chaud est un coût caché.
- CL-11 Nom à suffixe numérique : un « nom_5 » est stocké comme nom plus numéro ; l'ordre de tri dépend de la lecture alphabétique et du numéro `[à vérifier]`.
- CL-12 Pile mémoire : mélanger des durées de vie dans une même pile (une donnée plus longue que sa marque) corrompt silencieusement ; le moteur n'a qu'une protection de débogage sous Windows, désactivée.
- CL-14 Grandes allocations sur Mac (3e génération) : chaque allocation de plus de 128 Ko est un couple d'appels système sans cache ; un tableau de frame qui oscille autour de ce seuil paie la réservation, le remplissage à zéro par l'OS et la libération à chaque frame.
- CL-15 Table à chaînage : une table associative remplie puis vidée par suppressions garde sa table de têtes et son tableau d'éléments jusqu'à un rétrécissement explicite ou un rehash ; l'itération parcourt tous les emplacements, trous compris.
- CL-16 Ensemble compact : l'ordre d'itération change à chaque suppression (le dernier élément comble le trou) ; un code qui conserve des indices les invalide silencieusement.
- CL-17 Files sans verrou à un nœud par élément : l'allocation du nœud passe par l'allocateur général, donc par un cache de thread ; un producteur sur un thread et un consommateur sur un autre transfèrent systématiquement des blocs d'un cache à l'autre.
- CL-18 Maillons de piles sans verrou : le tableau global de maillons est plafonné à 2 puissance 26 maillons (67,1 millions) et ses pages ne sont jamais rendues ; un pic de maillons reste résident.
- CL-19 Tableau creux « plus bas indice libre » : chercher le premier bit libre est un parcours linéaire de mots du tableau de bits.
- CL-13 Linéaire par thread : la fin non utilisée de chaque bloc de thread est perdue ; avec beaucoup de threads et peu d'allocations, le gaspillage est élevé.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| appel virtuel + chronomètre + test de suivi à chaque allocation | indirection | chaque allocation | nombre d'allocations |
| suivi LLM par allocation (table pointeur vers étiquette) | travail + allocation | hors finale | nombre d'allocations vivantes |
| verrou de table de classe lors du rendu d'un lot | verrou | cache plein ou trim | nombre de threads |
| verrou global des grandes allocations | verrou | allocation > 32 Ko avec l'allocateur de 2e génération ; > 128 Ko avec celui de 3e génération, défaut sur Mac et donc sur la machine de référence | nombre de threads |
| libérations vers l'OS | appels système | cache de pages plein | taille des allocations |
| rehash d'ensemble / table | travail inutile | ajout franchissant le seuil | taille |
| copie lors de croissance du tableau | copie | dépassement de capacité | taille |
| liste chaînée dans les blocs libres | indirection | allocation | fragmentation |
| ensemble par défaut : tête de chaîne puis élément | 2 indirections par recherche | chaque lecture | taille |
| verrou lecteur-écrivain par fragment des noms | verrou | création et lecture de nom | threads de chargement |
| décommit / commit page par page | appel système | piles virtuelles, blocs de la 3e génération | taille |
| couple réservation/libération par grande allocation | appel système + verrou global | allocation > 128 Ko sur Mac | fréquence des grandes allocations |
| chaîne de collision dans l'ensemble par défaut | indirections | chaque recherche | facteur de charge (2 éléments par bucket) |
| un nœud alloué par élément de file | allocation | chaque enfilage | débit des événements |
| suivi par étiquette : verrous (état, thread, tranche de table) + addition atomique globale | verrou, atomique | chaque allocation et libération, hors finale | nombre d'allocations |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| MEM-F1 | Allocateur général par défaut, y compris pour les données de frame hors rendu | chaque conteneur alloue à la demande via un appel virtuel et un chronomètre ; l'allocateur linéaire de frame et les piles existent, mais l'usage est un choix de type conteneur par conteneur : fait dans le rendu (environ 530 occurrences dans le module de rendu et 95 dans le noyau de rendu), peu ailleurs : environ 140 occurrences dans le module moteur (animation, réplication réseau, tick du monde), une vingtaine dans le moteur physique, une trentaine dans l'interface et le réseau ; le moteur, hors rendu, compte plus de 600 allocateurs en ligne et plus de 1 500 réservations explicites, et plusieurs milliers de déclarations de tableau à tas (décomptes de texte, pas d'exécution) | allocations de frame sur le chemin chaud du jeu, bruit de verrous et de caches froids | D4 | haute |
| MEM-F2 | Rétrécissement automatique par défaut des retraits, et vidage qui libère sans condition | les retraits d'éléments appliquent par défaut des seuils de marge ; le vidage rend toujours la mémoire ; seule la remise à zéro à capacité conservée ne libère rien, et rien n'avertit de la différence entre les trois ; le piège ne se produit que si le code emploie l'opération qui libère | un tableau réutilisé à chaque frame peut cycler libérer/réallouer selon l'opération employée | D4 | moyenne |
| MEM-F3 | Libération croisée par lots sous verrou de classe | un thread qui libère beaucoup de blocs d'un autre thread finit par prendre le verrou de table | contention en rafale après trim ou chargement | D2 | moyenne |
| MEM-F4 | Trois à quatre générations d'allocateur coexistantes, choix par option de build et ligne de commande | chaque génération a ses limites (taille de page, autorisations Apple) ; un des chemins se replie sur le système | comportement et coût différents selon la configuration, difficile à raisonner | hors liste | moyenne |
| MEM-F5 | Suivi mémoire par allocation, hors finale seulement | table pointeur vers étiquette plus quatre points de synchronisation par allocation (état d'activation, thread, tranche, compteur global atomique) | les mesures de développement ne reflètent pas la version finale ; surcoût variable | hors liste | moyenne |
| MEM-F6 | Pile mémoire sans protection d'usage hors portée | marques par convention ; protection par purgatoire uniquement sous Windows, désactivée | corruption silencieuse | hors liste | moyenne |
| MEM-F7 | Allocation inline massive sans budget | environ 650 usages d'allocateur en ligne avec N choisis à la main ; objets volumineux | pile et structures gonflées, copies coûteuses | D4 | basse |
| MEM-F8 | Ensemble par défaut à chaînage | recherche par tête de chaîne puis index puis élément ; éléments dans un tableau creux avec trous | défauts de cache en lecture | hors liste | moyenne |
| MEM-F9 | Noms internés sous verrous partagés avec création à la volée | création d'un nom depuis une chaîne sur n'importe quel thread | contention et hachage sur chemin potentiellement chaud | D2 | basse |
| MEM-F11 | Grandes allocations sans cache sur Mac | la troisième génération active, sur Mac, une réservation et un commit dédiés par allocation de plus de 128 Ko, avec libération immédiate à l'OS, et un verrou global pour les métadonnées | appels système et zéro-remplissage par frame dès que des tableaux de frame franchissent ce seuil | D4 | haute |
| MEM-F12 | Nœud alloué par élément dans les files sans verrou | files multi-producteurs et listes de pointeurs allouent un nœud par message ; les maillons de piles viennent d'un tableau global plafonné et jamais rendu | chaque message sur le chemin chaud est une allocation et un transfert de bloc entre caches de threads | D4 | moyenne |
| MEM-F13 | Ensemble et table associative à chaînage avec surcoût par élément | 8 octets de chaînage par élément, table de têtes séparée, éléments dispersés, trous après suppressions ; la variante compacte qui corrige une partie du problème est désactivée par défaut | défauts de cache par maillon de chaîne, mémoire gaspillée | hors liste | moyenne |
| MEM-F14 | Pression mémoire de l'OS lue mais non exploitée sur Mac | les trois sources de notification ne mettent à jour qu'une variable d'état | pas de vidage de caches ni de réduction d'usage avant le seuil critique de l'OS (les blocs entièrement libres, eux, repartent à l'OS sans attendre) ; aucun abonné trouvé dans le socle, le moteur ni le lanceur | hors liste | basse |
| MEM-F10 | Index de 32 bits signés dans les conteneurs | capacités plafonnées à 2 milliards d'éléments, débordement géré par saturation | limite arbitraire, tests partout | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Un allocateur général unique pour toute durée de vie : la durée de vie n'est pas exprimée par l'appelant, donc le moteur ne peut pas la garantir.
- Un choix d'allocateur par option de build avec replis silencieux (autorisation absente donc retour au système).
- Des paramètres de cache (taille de lot, nombre de lots) globaux au processus et non par catégorie d'usage.
- La nécessité d'un thread enregistré pour obtenir un cache.
- Une libération sous verrou global pour les grandes allocations.
- Le suivi par étiquette absent des versions finales : les budgets ne sont alors plus vérifiables.
- La mise en page d'un ensemble en tableau creux chaîné comme défaut, alors qu'une variante compacte existe mais est désactivée.
- Les noms internés dupliqués (comparaison et affichage) pour la gestion de la casse.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Classes de taille calibrées contre la perte de fin de page, pages alignées permettant de retrouver la classe sans table.
- Caches par thread avec échange par lots, qui rendent la libération croisée sans propriétaire et peu coûteuse.
- Quantification des demandes de capacité sur la classe réelle : aucun octet de classe perdu.
- Pile virtuelle avec marge de garde et politique de decommit « excès » à seuil de 25 % : amortit les pointes.
- Allocateurs linéaires avec accès par thread pour les tâches parallèles.
- Pile mémoire à marques, libération en bloc, adaptée aux données de frame.
- Déplacement des éléments par copie mémoire pour les types déplaçables.
- Le suivi par étiquette avec portée et hiérarchie, outil précieux de budget.
- Réservation d'espace d'adressage avec commit à la demande.
- Noms internés : comparaison à coût constant, fragmentation pour limiter la contention, indices de sonde dans l'emplacement pour éviter de toucher les données.
- Variantes de conteneurs avec allocateur en ligne ou fixe.

## 14. Exigences et questions pour le design

Exigences :
- EX-1 : aucune allocation sur le chemin chaud d'une frame, vérifiée par test (D4) ; les données de frame ont une durée de vie exprimée par le type ou l'API.
- EX-2 : l'API d'allocation permet à l'appelant de déclarer la durée de vie et le thread propriétaire.
- EX-3 : la libération depuis un autre thread est correcte et ne prend pas de verrou global.
- EX-4 : les grandes allocations n'utilisent pas un verrou partagé avec les petites.
- EX-5 : gérer la page OS réelle (16 Ko sur Apple Silicon) sans perte significative ; le comportement est vérifié sur la machine de référence.
- EX-6 : rétrécissement explicite uniquement ; la capacité d'un conteneur réutilisé ne baisse jamais sans demande.
- EX-7 : le suivi mémoire par étiquette est disponible aussi en version finale, avec un coût borné et mesuré.
- EX-8 : les statistiques de l'allocateur sont lisibles par commande, sans interface (section 16).
- EX-9 : la pression mémoire OS est un événement consommable par les caches du moteur.
- EX-10 : les chaînes internées se comparent par identifiant, sans verrou en lecture.
- EX-11 : localité : les conteneurs par défaut stockent leurs éléments de façon contiguë, une recherche coûte au plus un accès hors tableau.
- EX-12 : commit et decommit exposés sur la réservation d'espace d'adressage ; le comportement de compteur « résident » est documenté.
- EX-13 : les grandes allocations de frame ne coûtent pas un appel système chacune ; un mécanisme de réutilisation existe pour les plages de plus de 128 Ko.
- EX-14 : les messages entre threads n'allouent pas un nœud par message sur le chemin chaud.
- EX-15 : un conteneur de recherche par défaut offre des éléments contigus et un nombre borné d'indirections, avec indices stables ou non selon un contrat documenté.
- EX-16 : la réservation d'espace d'adressage par classe (de l'ordre de 77 Go virtuels sur Mac) est un choix documenté, avec comportement défini si la réservation échoue.

Questions :
- Q-1 : faut-il une seule stratégie d'allocateur général, ou un petit nombre de stratégies choisies par catégorie d'usage ?
- Q-2 : quelle durée de vie de cache par thread, et qui possède les caches d'un worker ordonnanceur (lien avec `core-taches-threads`) ?
- Q-3 : le suivi par étiquette en finale : à quelle granularité et avec quel coût accepté ?
- Q-4 : à quel point les conteneurs doivent-ils être indépendants de l'allocateur global ?
- Q-5 : quel format d'identifiant pour les noms internés, et quelle gestion de la casse ?
- Q-6 : politique de decommit sur Apple : « réutilisable » ou libération ferme, au vu de la mesure de résidence ?
- Q-7 : quel plafond de taille pour les index de conteneurs ?
- Q-8 : quelle politique de durée de vie pour les données de frame partagées entre threads (marque LIFO, comptage de références par bloc, ou autre) ?
- Q-9 : quel compromis entre indices stables et contiguïté pour la table associative par défaut ?
- Q-10 : faut-il exploiter la pression mémoire de l'OS pour vider les caches ?

## 15. Limites de cette spec

Lu depuis la première version : tout ce qui concernait la table associative, l'ensemble (par défaut et compact), la table triée, les tableaux paginés et par morceaux, les files et listes sans verrou, la troisième et la quatrième génération d'allocateur, le choix d'allocateur pour un jeu empaqueté sur Mac, le suivi mémoire et l'état des grandes pages.

Reste hors d'atteinte ou partiel :
- le détail d'implémentation de la quatrième génération (seulement en-têtes et début d'implémentation lus) ; son statut d'usage réel est inconnu `[à vérifier]` ;
- les bibliothèques tierces d'allocation (bibliothèque tierce rapide, autre allocateur tiers) : choisies pour l'éditeur et les outils, non lues ;
- l'allocateur dédié aux ressources GPU et les outils de détection de fuite, de débordement et de double libération ;
- l'ordre de tri des noms à suffixe numérique (CL-11) ;
- les fonctions de hachage des entiers et des chaînes (seule celle des pointeurs a été lue) ;
- les cheminements qui déclenchent un « trim » : levé par la lecture (section 6). Reste hors lecture : les abonnés du message de libération situés hors du socle et du moteur (modules de jeu, de rendu, d'entrées-sorties) ; ce qu'ils libèrent n'a pas été inventorié ;
- le comportement des allocateurs de pages de grande taille hors Mac ;
- le contenu exact des usages d'allocateurs de frame hors rendu : le décompte par module vient d'un comptage de texte (rendu : environ 530 et 95 ; moteur : environ 140 ; physique, interface, réseau : quelques dizaines), pas d'une trace d'exécution ;
- le nombre de classes de la troisième génération a été recalculé d'après les constantes (77 sur Mac, 52 là où un cache de pages prend les grosses allocations) ; les opérations de tableau qui rendent ou gardent la mémoire ont été relues sur leurs définitions (remise à zéro, vidage, retraits) ;
- les types mathématiques (grande précision, SIMD) et l'allocateur de test ne sont pas couverts par cette spec, alors que le brief `docs/specs/P1/000-chantier/P1-coeur.md` les confie au design `core.md` : ils se conçoivent sans lecture de l'app de référence ;
- toute mesure : les coûts restent des constats de lecture.

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Choisir l'allocateur général (système, tiers, génération) | réglage | ligne de commande, variable d'environnement, option de build | oui, mais au démarrage seulement | pas de changement à chaud |
| Activer / désactiver les caches par thread | réglage | console | partiel | modifiable à chaud seulement si compilé avec réglage dynamique |
| Régler taille et nombre des lots, recyclage global, attente maximale de vidage | réglage | console | partiel | idem |
| Activer la détection de double libération sur petites allocations | réglage | console | oui | |
| Déléguer les libérations OS hors thread critique | réglage | console | oui | |
| Journaliser les grandes allocations au-dessus d'un seuil | réglage | console | oui | |
| Suivi léger de classe de taille | réglage | console | oui | |
| Vider les caches (trim) | action | partiel, indirect : par la commande de console du ramasse-miettes (qui fait par défaut une purge complète, terminée par le trim de l'allocateur) ou par un changement de niveau lancé à la console | partiel | aucune commande de console dédiée au trim ni réglage qui le déclenche trouvé dans le socle, le moteur et le lanceur ; l'éditeur n'a pas été parcouru |
| Purgatoire, empoisonnement, test d'obsolescence de blocs | réglage / action | console | oui | débogage |
| Tests de débordement (allocateur à garde) | action | console | oui | |
| Statistiques de l'allocateur (octets par classe, caches, pages OS) | lecture | console (dump), export CSV, outils de profil | oui | formats texte non structurés |
| Statistiques de plateforme (physique, virtuel, résident) | lecture | API de code, journaux | partiel | code seulement ; pas d'accès structuré |
| Niveau de pression mémoire OS | événement | code seulement | non | |
| Suivi par étiquette (activation, jeux d'étiquettes, rapport) | réglage, lecture | ligne de commande, console, outils | oui | absent des versions finales |
| Occupation de la pile mémoire, grands blocs | lecture | compteurs statistiques | partiel | via outil de profil |
| Protection de pile mémoire (écriture/lecture après libération) | réglage | console | oui | |
| Nombre et taille des noms internés, statistiques de collisions | lecture | commande de journal | partiel | |
| Marge (slack) d'un conteneur | lecture | suivi de marge en build de développement | partiel | rapports par code |
| Piles virtuelles et linéaires : taille, commit | lecture | code seulement | non | |
| Rapport de marge des tableaux (par site d'allocation) | lecture | console, build de développement avec option de compilation | partiel | désactivé à la compilation par défaut |
| Publication CSV du suivi par étiquette | lecture | ligne de commande, console | oui | fichiers texte, formats propres au suivi |
| Occupation des files et listes sans verrou | lecture | code seulement | non | aucun compteur lisible |
| Réservation de très grandes pages | réglage | option de compilation | non | désactivé par défaut |

Trous à ne pas reproduire : états de plateforme et de pression mémoire lisibles uniquement par code ; statistiques d'allocateur en texte libre, non structurées ; réglages de caches souvent figés à la compilation ; aucune action « trim » ou « décommit » dédiée appelable depuis un terminal (seul le chemin indirect par le ramasse-miettes ou un changement de niveau existe ; aucune action dédiée trouvée dans le socle, le moteur et le lanceur) ; réglage de l'allocateur impossible à chaud.
