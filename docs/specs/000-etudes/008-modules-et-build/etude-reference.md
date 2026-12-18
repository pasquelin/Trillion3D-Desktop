# Spec — Modules et système de build

| | |
|---|---|
| **Chantier** | P0 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-17 |
| **Modules UE parcourus** | Core, CoreUObject, Engine, Renderer, RenderCore, RHI, Projects, Launch, HotReload, LiveCoding, outil de build (UBT), outil d'en-têtes (UHT, lecture de surface), l'app de référence Build Accelerator (UBA, lecture de surface) |
| **Design associé** | `docs/specs/P1/008-modules-et-build/spec-technique/workspace.md` |

## 1. Périmètre

Cette spec couvre le découpage du runtime en modules, la manière dont une cible est assemblée (monolithique ou modulaire), l'ordre de chargement des modules au démarrage, les plugins au niveau de leur rôle, les facteurs qui rendent les builds lents ou rapides, les mécanismes d'itération (hot reload, live coding) et la distribution et le cache de compilation.

Elle laisse à d'autres specs : le modèle objet et la réflexion (spec `core-modele-objet`), la boucle de frame (spec `core-boucle-de-frame`). Le détail interne d'UBA et de l'outil d'en-têtes n'a pas été lu : seul leur rôle dans la chaîne est décrit.

Le cadre est celui de la machine de référence : macOS d'abord. Une conséquence importante est notée en §9 : l'itération à chaud la plus aboutie d'UE n'existe que sous Windows.

## 2. Rôle du système

Le système modules et build :

- découpe le moteur en unités de compilation, de liaison et de chargement nommées (les modules) ;
- déclare, pour chaque module, ce dont il dépend publiquement (visible dans ses en-têtes) et en privé (visible dans son implémentation seulement) ;
- assemble ces modules en exécutables selon le type de cible (jeu, client, serveur, éditeur, programme) ;
- choisit entre un exécutable unique (monolithique) et un exécutable plus des bibliothèques dynamiques (modulaire) ;
- génère le code de réflexion avant la compilation ;
- réduit le coût de compilation par regroupement de fichiers sources (builds « unity »), en-têtes précompilés et distribution ;
- charge les modules au démarrage par phases ordonnées, y compris ceux des plugins ;
- permet de remplacer du code en cours d'exécution (hot reload, live coding).

Tout le moteur dépend de ce système : il fixe la forme des dépendances entre systèmes et le coût de chaque itération du développeur.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Module | Unité nommée de code : compilation, dépendances et chargement | Deux natures : code propre, ou enveloppe de bibliothèque tierce. |
| Cible (Target) | Description d'un exécutable à produire | Types : jeu, client, serveur, éditeur, programme autonome. |
| Monolithique / modulaire | Un seul binaire / un binaire plus une bibliothèque dynamique par module | L'éditeur est modulaire par défaut, les autres cibles monolithiques. |
| Plugin | Ensemble de modules, contenus et réglages activables par projet | Chaque module du plugin déclare où et quand il se charge. |
| Unity build | Compilation de plusieurs fichiers sources concaténés en une seule unité | Fixe une taille cible en octets par unité. |
| PCH / PCH partagé | En-tête précompilé propre à un module / fourni par un module à beaucoup d'autres | Réutilisé entre modules dont les options sont compatibles. |
| UBT, UHT | Outil de build, outil d'en-têtes (génération du code de réflexion) | |
| UBA | Accélérateur de build : exécution distribuée et cache | Un des exécuteurs possibles. |
| Hot reload | Recompiler un module, décharger l'ancienne bibliothèque, charger la nouvelle | Mécanisme historique. |
| Live Coding | Patch binaire de l'exécutable en cours, sans décharger les modules | Windows seulement. |
| Phase de chargement | Point nommé du démarrage où un module est chargé | Dix valeurs, dont « jamais automatiquement ». |

## 4. Flux de bout en bout

### 4.1 De la modification d'un fichier à un exécutable lancé

1. Le développeur lance le build d'une cible dans une configuration (debug, development, test, shipping) et sur une plateforme.
2. L'outil de build compile les fichiers de règles de cible et de modules (ce sont de petits programmes C#, compilés dynamiquement) puis construit le graphe des modules : dépendances publiques, privées, chargées dynamiquement, modules d'inclusion seule.
3. Il valide les cycles : un cycle non autorisé est une erreur de build, un cycle historique figure sur une liste d'exceptions.
4. L'outil d'en-têtes est exécuté avant toute compilation C++. Il lit les en-têtes des modules qui déclarent des types réfléchis et écrit, par module, des fichiers générés (en-têtes et sources). Il est sauté si les horodatages indiquent que rien n'a changé ; un cache d'entrée existe ; sa valeur par défaut est « désactivé » dans le code de la configuration de build, et il n'est actif que sur une machine de build reconnue comme telle ou si le développeur le demande en ligne de commande (valeur lue là où elle prend effet : la lecture et l'écriture du cache sont autorisées si l'une de ces deux conditions est remplie, la lecture l'étant seulement si la régénération forcée n'est pas demandée).
5. Pour chaque module, les fichiers sources sont regroupés en unités « unity » d'une taille cible (384 Ko par défaut, 480 Ko pour Core, 576 Ko pour Engine : valeurs lues, dites optimales par profilage). Les fichiers générés sont fusionnés dans ces unités.
6. Les fichiers que le développeur est en train de modifier (l'« ensemble de travail », déduit du système de contrôle de source) sont sortis de leur unité et compilés seuls, avec de l'espace virtuel réservé pour que les autres unités ne changent pas de contenu.
7. Les en-têtes précompilés : chaque module peut avoir le sien ; les modules du moteur utilisent par défaut des PCH partagés, fournis par quelques modules de base (Core, CoreUObject, Engine) et chaînés (un PCH partagé a un parent).
8. Le graphe d'actions est confié à un exécuteur : une liste de priorité de moteurs distribués, avec UBA en repli, puis exécution locale parallèle.
9. En mode monolithique, tous les modules sont liés dans l'exécutable ; en mode modulaire, chacun devient une bibliothèque dynamique.

### 4.2 Du lancement au premier frame

1. Le point d'entrée initialise la boucle moteur (voir spec boucle de frame pour la suite).
2. Le module de socle (Core) est déjà là ; CoreUObject est chargé en premier parmi les modules « cœur », avec son initialisation propre.
3. Les modules de projet et de plugins sont chargés par phase, chaque module déclarant la sienne. Les phases se regroupent en trois temps : un temps très précoce (avant la lecture des archives et juste après la configuration), un temps intermédiaire autour des écrans de démarrage et de chargement (plusieurs points d'accroche successifs, de l'écran de démarrage jusqu'à l'écran de chargement), puis un temps principal (une phase par défaut encadrée d'un point avant et d'un point après) suivi d'un dernier point après l'initialisation complète du moteur. Neuf phases à gros grain sont jouées dans un ordre fixe, les mêmes sur toutes les plateformes ; une dixième valeur sert à ne jamais charger un module automatiquement. Les phases du temps très précoce sont jouées pendant l'initialisation de l'application, après le chargement du module de réflexion et des modules de pré-initialisation ; celles du temps intermédiaire, pendant la pré-initialisation puis juste après les modules de démarrage du moteur ; les trois du temps principal, l'une après l'autre, dans le chargement des modules de démarrage ; la dernière, après l'initialisation du moteur. Le gestionnaire de plugins journalise une erreur si une phase antérieure à la dernière jouée est rejouée, ou si une phase est sautée. Deux phases du temps intermédiaire, et la dernière phase, ont chacune deux endroits d'appel dans le code de démarrage, alternatifs selon le mode de lancement (avec écran de démarrage graphique ou sans : serveur dédié, outil en ligne de commande ; pour la dernière, outil en ligne de commande ou exécution normale) : une exécution ne passe que par l'un des deux. La phase qui précède l'écran de chargement précoce peut en outre être rejouée une fois, après le montage d'archives installées pendant le démarrage, pour les plugins qui en viennent ; rejouer la même phase n'est pas signalé comme une erreur, seul un retour à une phase antérieure l'est. Dans chaque phase, les modules du projet passent avant ceux des plugins.

   À l'intérieur d'une phase, l'ordre n'est dicté par aucun graphe. Les modules du projet se chargent dans l'ordre où le descripteur les écrit. Les plugins se parcourent dans l'ordre d'insertion dans une table indexée par leur nom, c'est-à-dire l'ordre de leur découverte sur le disque (un emplacement libéré peut être réutilisé), donc sans ordre que l'auteur puisse déclarer ; la dépendance d'un plugin sur un autre sert à l'activer, pas à le charger avant. Le descripteur d'un module ne porte aucun champ d'ordre ni de dépendance de chargement : il dit son identité, son hôte, sa phase et ses filtres d'éligibilité. Un module qui a besoin d'un autre au démarrage le charge lui-même, par son nom, dans son code de démarrage.
4. Entre ces phases, une liste codée en dur charge des modules du moteur par nom : pré-initialisation (Engine, Renderer, RenderCore, RHI de base, outils de textures...), puis modules de démarrage (Core, réseau, messagerie, interface Slate et UMG, et, dans l'éditeur, une longue liste d'outils).
5. Les dépendances de liaison entre bibliothèques sont résolues par le chargeur du système d'exploitation ; l'ordre de démarrage logique des modules est celui des appels de chargement.
6. À l'arrêt, les modules sont déchargés dans l'ordre inverse de la fin de leur démarrage, de sorte qu'un module qui en charge un autre à son démarrage peut l'utiliser à son arrêt.

### 4.3 Flux « rien ne change »

Un build sans modification : l'outil relit des fichiers de cache de graphe (makefile) pour éviter de reconstruire le graphe, vérifie les horodatages et empreintes, saute l'outil d'en-têtes, et n'exécute aucune action. Le coût résiduel est la validation de milliers de fichiers [coût non mesuré].

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Règles de cible et de module (code C#) | Développeurs | À chaque évolution d'architecture | Code arbitraire, pas des données. |
| entrée | Descripteurs de plugin et de projet (données) | Outil de build et runtime | Démarrage | Déclarent modules, type d'hôte, phase de chargement, plateformes autorisées. |
| entrée | Configuration de build par utilisateur et machine | Outil de build | Chaque build | Taille d'unité, activation unity, PCH, exécuteurs. |
| sortie | Binaires (exécutable, bibliothèques) et reçu de cible | Lanceur, packaging | Chaque build | Le reçu liste les modules et dépendances d'exécution. |
| sortie | Fichiers générés de réflexion | Compilateur | Chaque build modifiant des en-têtes réfléchis | |
| sortie | Manifeste de chargement des modules | Runtime | Chaque build | Utilisé pour retrouver les bibliothèques. |
| interface | Chargement, déchargement, interrogation de module par nom | Tous les systèmes | Démarrage surtout | Réservé au thread de jeu. |
| interface | Rappels d'un module : démarrage, arrêt, après rechargement, avant déchargement | Module | Variable selon le scénario | Voir §9. |
| interface | Événement « modules changés » | Systèmes abonnés | Rare | |

Le contrat à offrir : un module a un nom stable, déclare ses dépendances, est chargeable et déchargeable par nom, annonce s'il supporte le rechargement, et reçoit des rappels de cycle de vie.

## 6. Modèle d'exécution

À la compilation : l'outil de build est un programme C# multi-thread ; la construction du graphe est parallélisée par groupes de dossiers intermédiaires et synchronisée avec la génération de code (le scan des sorties attend la fin de l'outil d'en-têtes). L'exécution des actions est parallèle, locale ou distante.

À l'exécution : le chargement de module est réservé au thread de jeu ; le charger depuis un autre thread donne un avertissement si le module est déjà chargé, et un échec sinon. La lecture d'un module déjà prêt est permise depuis d'autres threads. L'ordre de chargement est séquentiel, donc le temps de démarrage est la somme des temps de démarrage des modules [constat de lecture ; non mesuré].

Hot reload : tout se passe sur le thread de jeu, le compilateur tourne en processus séparé. Live Coding : un processus externe compile et prépare un patch ; le thread de jeu l'applique à un point défini de sa boucle.

## 7. Mémoire

Sans objet pour l'essentiel (système d'outillage). Constats utiles : en modulaire, chaque module est une bibliothèque mappée séparément, chaque appel entre modules traverse une table d'importation ; en monolithique, l'éditeur de liens peut supprimer le code mort et inliner à travers les frontières [à vérifier : mesure d'écart non lue]. Les rechargements successifs laissent des anciennes bibliothèques en mémoire (voir CL-3).

## 8. Invariants

- **INV-1** : un module n'est chargé qu'une fois et à un nom unique ; le deuxième chargement est un no-op.
- **INV-2** : l'arrêt se fait dans l'ordre inverse de la fin du démarrage.
- **INV-3** : un module dépendant publiquement d'un autre le voit dans ses propres en-têtes ; une dépendance privée ne se propage pas.
- **INV-4** : les cycles entre modules du moteur sont validés contre une liste d'exceptions ; tout nouveau cycle échoue au build.
- **INV-5** : la génération de code de réflexion précède toute compilation qui en dépend.
- **INV-6** : un module déclare dans son descripteur le type d'hôte où il existe (runtime, éditeur, outils de développement, programme, serveur seul, client seul...) et ne se charge pas ailleurs.
- **INV-7** : les modules du projet sont chargés avant ceux des plugins dans une même phase.

## 9. Cas limites et pièges

- **CL-1 Cycles tolérés.** Une liste de dépendances circulaires « historiques » existe. Pour les modules du moteur, le build ne les accepte que si elles sont listées. Conséquence : builds plus lents, ordre de liaison et de PCH plus contraint ; le code en question a dû introduire des astuces (limiter les inclusions dans le code généré de CoreUObject « pour réduire les problèmes de cycles »).
- **CL-2 Dépendance d'inclusion sans dépendance de liaison.** On peut exposer les en-têtes d'un module sans le lier. Engine fait ainsi pour Renderer, RHI et Shaders. Piège : un module dont les en-têtes sont visibles mais qui n'est pas lié échoue à l'édition de liens ou au chargement, selon le mode ; le graphe réel de liaison diffère du graphe d'inclusion.
- **CL-3 Hot reload et état.** Le module est compilé sous un nom de bibliothèque suffixé unique, l'ancien est déchargé ou « abandonné » (laissé en mémoire s'il ne supporte pas le déchargement), le nouveau chargé, les classes réinstanciées. Pièges : état statique perdu ou dupliqué, pointeurs vers l'ancien code (tables virtuelles, rappels enregistrés), instances d'anciennes classes ; une fois des modules rechargés à chaud, Live Coding refuse de s'activer jusqu'à un redémarrage depuis l'IDE.
- **CL-4 Rappels de cycle de vie variables.** Selon le scénario (démarrage, rechargement à chaud, commande de rechargement, Live Coding), un module reçoit tous, certains ou aucun des rappels. En Live Coding, aucun : un module ne peut pas compter sur un rappel pour recréer son état.
- **CL-5 Live Coding changement de données.** Modifier la disposition d'un type de données sans réinstanciation est déclaré non supporté et probablement fatal ; avec réinstanciation, le packaging peut échouer si des assets référencent les types modifiés. Un redémarrage peut être exigé.
- **CL-6 Live Coding hors macOS.** Il n'existe que pour Windows x64, hors shipping et test. Sous macOS, l'itération passe par le hot reload historique ou par une recompilation et un redémarrage.
- **CL-7 Unity build et ODR.** Les fichiers concaténés partagent leurs symboles statiques et leurs inclusions : un fichier peut compiler grâce aux inclusions d'un voisin et échouer isolé ; ajouter ou retirer un fichier change la composition des unités et donc ce qui est recompilé. Le build adaptatif atténue en isolant les fichiers en cours de modification ; il dépend du système de contrôle de source (état en lecture seule ou état du dépôt), et n'est pas fiable pour une archive téléchargée sans historique.
- **CL-8 Renderer sans unity.** Le module Renderer note dans ses règles qu'il compilerait plus vite et s'itérerait plus vite sans unity, mais que ce n'est pas activé par défaut parce que les rebuilds complets seraient plus lents sans build distribué. Le choix par défaut optimise le build complet, pas l'itération.
- **CL-9 Chargement hors thread de jeu.** Voir §6.
- **CL-9b Décharger un module qui n'est pas chargé, charger un module déjà chargé.** *Décharger* un module inconnu ou connu mais non chargé **ne fait rien** : aucun rappel, aucun évènement de changement, rien n'est journalisé hors un message de détail, et l'appel **rend « faux »** (il rend « vrai » seulement s'il a déchargé un module chargé). Pour un module chargé : il est marqué « pas prêt », reçoit son rappel d'arrêt, son objet est détruit, sa bibliothèque est libérée sauf à l'arrêt du programme ou si l'appelant interdit de libérer le code (la poignée est alors oubliée, la bibliothèque reste en mémoire), puis l'évènement « module déchargé » est diffusé (sauf à l'arrêt, où le module est marqué « ne ressuscitera plus » et un chargement ultérieur dans cette session déclenche une assertion de développement). Dans une transaction fermée, le déchargement est différé jusqu'à la validation et l'appel rend « vrai » aussitôt. *Charger* un module déjà chargé **rend l'instance existante tout de suite**, sans rappel de démarrage ni évènement : c'est le « no-op » d'INV-1. Source : le gestionnaire de modules du noyau (déchargement et chargement avec raison d'échec).
- **CL-10 Phases sans ordre déclaratif entre modules d'une même phase.** L'ordre dans une phase vient de l'ordre d'écriture du descripteur pour les modules d'un même projet ou plugin, et de l'ordre de découverte pour les plugins entre eux ; aucun graphe de dépendances entre modules ne l'impose. Quand l'ordre compte, le module chargé en premier doit charger lui-même celui dont il a besoin.
- **CL-11 Listes de chargement codées en dur.** Le noyau du moteur charge nommément des dizaines de modules (dont des outils d'éditeur) depuis le code de démarrage, sous conditions de compilation. Ajouter un module au moteur exige de toucher à cette liste.

## 10. Coûts observés

Constats de lecture, sans mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Parcours des fichiers de règles C# et construction du graphe | travail inutile (atténué par un cache de graphe) | Chaque build | Nombre de modules (près de 280 pour le runtime, plus de 300 pour outils et éditeur, de l'ordre de 900 descripteurs de plugins dans la distribution) |
| Génération du code de réflexion | travail inutile | Chaque changement d'un en-tête réfléchi, avec propagation : un changement du socle de réflexion invalide la génération de tous les modules (rien ne contredit cela dans la validation par horodatage lue) | Nombre d'en-têtes réfléchis |
| Compilation d'une unité unity | travail refait | Modification d'un seul fichier d'une unité de 384 à 576 Ko | Taille d'unité |
| Inclusions transitives | travail inutile | Chaque fichier source traverse les en-têtes publics des dépendances ; les PCH partagés compensent | Largeur des dépendances publiques (Engine en déclare environ 35) |
| Modification d'un en-tête du socle (Core) | travail refait | Recompilation de presque tous les modules ; invalide aussi les PCH partagés et leurs enfants | Nombre de modules dépendants (tous) |
| Modification d'un module feuille | travail limité | Recompilation du module, relinkage, rechargement ; rien d'autre si ses en-têtes publics ne sont pas inclus ailleurs | Taille du module |
| Liaison | travail refait | En modulaire, chaque bibliothèque modifiée est reliée ; en monolithique, tout l'exécutable | Taille totale du code |
| Démarrage séquentiel des modules | thread (un seul) | Au lancement | Nombre de modules chargés |
| Éditeur de liens incrémental | désactivé par défaut | Chaque liaison | — |
| Templates | travail refait | Instanciations répétées dans chaque unité de compilation | Usage de génériques dans les en-têtes publics [à vérifier : pas mesuré] |

Le profilage de la taille optimale des unités est un mode de l'outil de build : le réglage des tailles par module est empirique et figé dans les règles.

Distribution et cache : plusieurs exécuteurs distribués sont pris en charge, choisis par liste de priorité ; UBA offre exécution distante, virtualisation des accès aux fichiers pour déduire les dépendances, fournisseurs de cache (plusieurs, y compris de machine de build), reprise sur échec, arrêt d'actions en cas de manque de mémoire. Des modes d'analyse de temps de compilation existent (agrégation des traces du compilateur, analyse d'inclusions « include what you use »). Le mode d'analyse d'inclusions désactive unity et PCH.

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| BLD-F1 | Fichiers d'en-tête publics larges et fortement inclus | Les modules exposent leurs types par en-têtes ; les dépendances publiques se propagent aux inclusions ; Engine a une trentaine de dépendances publiques | Toute modification d'un en-tête du socle recompile presque tout | D14 | haute |
| BLD-F2 | Génération de code de réflexion comme étape séparée et bloquante | L'outil d'en-têtes relit les en-têtes, écrit du code C++ généré, et doit finir avant toute compilation dépendante | Latence fixe à chaque changement d'en-tête réfléchi ; fichiers générés à compiler en plus | D5, D14 | haute |
| BLD-F3 | Unity builds comme correctif de l'inclusion | Concaténation de fichiers pour amortir le parsing des en-têtes | Recompilation de 384 à 576 Ko pour modifier un fichier ; fragilité vis-à-vis des inclusions ; dépendance au contrôle de source pour l'ensemble de travail | D14 | moyenne |
| BLD-F4 | Cycles de modules tolérés | Liste d'exceptions pour dépendances circulaires | Builds plus lents (la doc de l'option le dit), contournements dans le code généré | D14 | moyenne |
| BLD-F5 | Le choix par défaut favorise le build complet distribué, pas l'itération locale | Unity activé partout ; Renderer garde unity alors que l'itération locale y gagnerait à s'en passer | Boucle d'itération locale lente sans infrastructure distribuée | D10, D14 | moyenne |
| BLD-F6 | Hot reload historique fragile | Déchargement/rechargement de bibliothèques, réinstanciation de classes, anciennes bibliothèques abandonnées, rappels incohérents selon scénario | Corruption d'état possible, exclusion mutuelle avec Live Coding, redémarrages fréquents | D10 | haute |
| BLD-F7 | Itération à chaud limitée à Windows | Live Coding est un composant propre à Windows et à x64 | Pas d'équivalent sous macOS/Metal et Linux : l'itération y passe par un build puis un redémarrage | D10 | haute |
| BLD-F8 | Changement de disposition de données : non sûr en patch | Live Coding ne supporte les changements de types qu'avec réinstanciation (liée au modèle objet), sinon crash | L'itération sur les structures de données reste risquée | D10, D1 | moyenne |
| BLD-F9 | Règles de build en code C# arbitraire compilé à chaque build | Les règles de module et de cible sont des programmes | Coût de démarrage du build, difficulté d'analyse statique, aucun schéma vérifiable des dépendances | D14 | basse |
| BLD-F10 | Chargement de modules séquentiel et listes codées en dur | Un thread, ordre manuel | Démarrage allongé, modification du cœur pour ajouter un module | D16 [à vérifier : pas de lecture de mesures de démarrage] | basse |
| BLD-F11 | Modulaire par défaut pour l'éditeur : frontières d'appel dynamiques | Chaque appel entre modules traverse une table d'importation, pas d'inlining entre modules | Perte de performance en développement ; différence de comportement entre éditeur et jeu livré | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Un module peut « voir » les en-têtes d'un autre sans le lier : la dépendance d'inclusion et la dépendance de liaison sont deux listes à maintenir.
- Les rappels de cycle de vie dépendent du scénario de chargement : un même module se comporte différemment au démarrage, au rechargement et sous patch.
- Les listes de modules chargés au démarrage sont dans le code du lanceur, sous conditions de compilation.
- Le moteur choisit la taille d'unité à la main, par profilage ponctuel, et la fige.
- L'ordre d'initialisation repose sur des phases à gros grain et sur l'ordre d'appel, non sur un graphe vérifié.
- Le système de build dépend du système de contrôle de source pour savoir quoi compiler isolément.
- Trois mécanismes d'itération coexistent (hot reload depuis l'éditeur, depuis l'IDE, Live Coding) avec des exclusions mutuelles.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Séparation nette dépendance publique / privée et module d'inclusion seule : elle donne un graphe lisible.
- Validation du graphe au build avec liste d'exceptions explicite : un nouveau cycle échoue.
- Descripteurs de modules déclaratifs : type d'hôte, phase de chargement, plateformes, configurations.
- Phases de chargement nommées, modules de projet avant plugins.
- Arrêt en ordre inverse du démarrage, avec garantie d'utiliser ses dépendances à l'arrêt.
- Cibles distinctes (jeu, client, serveur, éditeur, programme) avec liaison monolithique ou modulaire selon le besoin ; environnement partagé pour réutiliser les binaires du moteur entre projets.
- Reçu de cible : la sortie du build décrit son contenu, lisible par machine.
- PCH partagés par réutilisation entre modules aux options compatibles.
- Modes de diagnostic du build (profilage de tailles, traces de temps, analyse d'inclusions) et exécuteurs distribués avec cache.
- Taille des unités de compilation calibrée par module.
- Mode « rien ne change » rapide grâce au cache de graphe.

## 14. Exigences et questions pour le design

Exigences :

- **EX-1** Le moteur est découpé en petits modules aux dépendances acycliques, vérifiées automatiquement au build ; aucun cycle toléré dès le départ.
- **EX-2** Les dépendances publiques (visibles dans l'API) et privées sont distinguées et vérifiables ; les dépendances d'API restent peu nombreuses et sans types génériques lourds.
- **EX-3** Chaque module déclare, par données, son hôte (runtime, éditeur, outil), sa phase de chargement et ses plateformes.
- **EX-4** L'ordre de démarrage découle du graphe de dépendances, pas d'une liste écrite à la main ; l'arrêt est l'inverse.
- **EX-5** Le build doit permettre la liaison dynamique en développement et la liaison statique pour la livraison, avec un comportement fonctionnel identique.
- **EX-6** La modification d'un module feuille ne recompile que ce module et ceux qui en dépendent par l'API publique.
- **EX-7** La génération de code liée à la réflexion ne doit pas être une étape séparée bloquante avant la compilation (cohérence avec D5).
- **EX-8** Itération à chaud fonctionnelle sous macOS ; comportement défini et documenté quand la disposition d'un type de données change.
- **EX-9** Tout module expose un rappel de cycle de vie identique dans tous les scénarios (démarrage, rechargement).
- **EX-10** Le temps de build (froid, incrémental sur un fichier, incrémental sur un en-tête du socle, sans changement) est mesuré et publié à chaque chantier ; seuils chiffrés fixés par le design.
- **EX-11** Un cache de compilation partageable et une exécution distribuable doivent être possibles sans changer les règles de module.
- **EX-12** Les définitions de modules sont déclaratives et analysables sans exécuter de code arbitraire.

Questions :

- **Q-1** Quel est le seuil de granularité d'un module (taille, nombre de dépendants) qui équilibre coût de liaison et coût de recompilation ?
- **Q-2** Comment limiter la propagation d'un changement d'en-tête du socle ? Jusqu'où le socle peut-il être stable en API ?
- **Q-3** Quels types de modules sont rechargeables à chaud, et quel contrat de migration d'état offrir ?
- **Q-4** Que se passe-t-il quand un plugin est ajouté ou retiré sans recompilation du moteur ?
- **Q-5** Comment les plugins déclarent-ils leur ordre de chargement relatif sans phases à gros grain ?
- **Q-6** Quelle est la politique de cache (local, partagé) et de reproductibilité des builds ?
- **Q-7** Quel est le budget de temps de démarrage attribuable au chargement des modules ?
- **Q-8** Doit-on distinguer, comme UE, un binaire éditeur modulaire d'un binaire jeu monolithique, ou un seul modèle de liaison ?

## 15. Limites de cette spec

- Lu en détail : règles de module (Core, CoreUObject, Engine, Renderer, RenderCore, RHI), types de cible, unity, PCH partagés, exécuteurs, ordre de chargement au démarrage, interface de module et gestionnaire, hot reload et Live Coding (surface).
- Non lu : internes d'UBA (virtualisation, protocole de cache), de l'outil d'en-têtes, de la résolution transitive des dépendances publiques, de l'éditeur de liens, des chaînes d'outils macOS (PCH Clang, modules C++), de la logique d'activation du gestionnaire de plugins (les champs des descripteurs de plugin et de projet sont lus, section 17). Les champs d'un descripteur de module (nom, type d'hôte, phase de chargement, listes de plateformes autorisées et refusées) ont été lus et sont décrits en section 5 et en EX-3 ; ce qui n'a pas été lu, ce sont les autres champs des descripteurs, leur activation et leur résolution par le gestionnaire de plugins.
- Aucune mesure de temps de build ou de démarrage ; tous les coûts sont des constats de mécanisme.
- Lu pour le démarrage (relecture P1) : l'ordre des phases et l'endroit où chacune est jouée, la manière dont le projet et les plugins chargent leurs modules pour une phase, les champs d'un descripteur de module (y compris les listes de cibles, de configurations et d'architectures, non listées jusque-là), l'absence de tout champ d'ordre ou de dépendance de chargement. Reste non mesuré : le temps réel de démarrage par module (BLD-F10).
- `[à vérifier]` : propagation exacte de l'invalidation de la génération de code lors d'un changement du socle ; comportement des PCH sous Clang/macOS. La disponibilité des commandes de rechargement en configuration livrée est levée par le complément de la section 17.
- Dépend de : spec `core-modele-objet` (réinstanciation, génération de code), spec `core-boucle-de-frame` (point d'application des patchs).

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Lancer un build d'une cible, plateforme, configuration | action | Ligne de commande de l'outil de build | oui | Aussi depuis l'IDE. |
| Régler unity, PCH, taille d'unité, exécuteurs, parallélisme | réglage | Ligne de commande, fichier de configuration par utilisateur ou machine, règles C# | oui | Réglages de module : code C# seulement. |
| Profiler les tailles d'unités, analyser les inclusions, exporter le graphe de cibles en JSON, produire une base de compilation, agréger des traces de temps | action / lecture | Modes de l'outil de build | oui | Sorties de formats hétérogènes. |
| Lire le contenu d'une cible construite (modules, dépendances d'exécution) | lecture | Reçu de cible (fichier JSON) | oui | |
| Lister, charger, décharger, recharger un module à l'exécution | action / lecture | Console moteur | oui (si console accessible) | Absent de la configuration de livraison : le code des commandes n'y est pas compilé (section 17). |
| Charger un module par nom depuis du code | action | Code seulement | non | Interface de gestionnaire de modules. |
| Compiler un module et le recharger à chaud | action | Éditeur (bouton), IDE, console [à vérifier] | partiel | Bouton éditeur et détection de nouvelles bibliothèques par surveillance de dossier. |
| Lancer une compilation Live Coding (asynchrone ou avec attente) | action | Console, raccourci clavier, fenêtre dédiée | oui pour la console | Windows seulement. |
| Réglages de Live Coding (activation, démarrage, réinstanciation, préchargements) | réglage | Panneau de réglages éditeur, fichier de configuration | partiel | Les modes de démarrage nécessitent un redémarrage. |
| Fin d'un patch, changement de modules, fin de rechargement | événement | Délégués, code seulement | non | Aucun flux pour un client externe. |
| Sélection du moteur d'exécution distribué, cache | réglage | Configuration, ligne de commande | oui | |
| Génération des fichiers de projet pour IDE | action | Mode de l'outil de build, menu éditeur | oui | |
| Phase de chargement et hôte d'un module | réglage | Descripteur de plugin ou de projet (fichier) | oui (fichier) | Pas modifiable à chaud. |

Trous à ne pas reproduire : événements de build et de rechargement uniquement en code ; réglages de module uniquement en C# ; formats de sortie hétérogènes pour les modes d'analyse ; Live Coding et hot reload exclusivement pilotés par console, bouton ou raccourci selon le cas, sans API distante lue [à vérifier].

## 17. Complément du 2026-12-05 : la livraison, les descripteurs de plugin et de projet

Ce complément comble deux manques annoncés par la section 15 : ce que le rechargement devient dans un jeu livré, et les champs des descripteurs de plugin et de projet. Ce qu'est un jeu livré (empaquetage, symboles, signature, démarrage) est dans la spec `jeu-livre`.

### 17.1 Rechargement et configurations de build

- **Rechargement de module** : compilé seulement quand la cible est modulaire, hors Shipping, hors Test, hors jeu autonome et hors serveur (valeur du code). Une cible jeu ou serveur, même de développement, n'a donc pas ce rechargement ; il reste à l'éditeur.
- **Commandes de modules à l'exécution** (lister, charger, décharger, recharger) : le code qui les traite est entièrement exclu de la configuration Shipping (code).
- **Live Coding** : désactivé par défaut en Shipping et en Test, hors programmes autonomes ; limité à Windows x64 par défaut (code).
- **Cible monolithique** : le jeu livré est monolithique par défaut (rappel de la section 3) ; les modules y sont liés statiquement et le gestionnaire de modules n'y charge pas de bibliothèque ; ses initialiseurs sont enregistrés au démarrage.

### 17.2 Descripteur de plugin

Un plugin se décrit par : un numéro de version et un nom de version ; un nom et une description lisibles ; une catégorie ; l'auteur et des adresses de documentation, de support et de place de marché ; la version de moteur visée et, le cas échéant, celle au-delà de laquelle il est déprécié ; une liste de plateformes cibles et de programmes pris en charge ; un plugin parent ; la liste de **modules** (voir 5) ; des cibles de localisation ; des interrupteurs : peut contenir du contenu, est bêta, est expérimental, est installé, exige une plateforme de build, est caché, est scellé, n'a pas de code, est chargé explicitement, a des plateformes explicites, est une extension de plugin ; une liste d'autres plugins qu'il emploie, avec pour chacun : actif ou non, facultatif, à activer, listes de plateformes, de configurations, de cibles autorisées ou refusées, cibles qui le chargent explicitement ; une liste de plugins interdits.

### 17.3 Descripteur de projet

Un projet se décrit par : l'association à une version de moteur ; une catégorie et une description ; la liste de **modules** de jeu (mêmes champs qu'un module de plugin : nom, type d'hôte, phase de chargement, listes de plateformes, cibles et configurations autorisées ou refusées) ; la liste de plugins qu'il active ou désactive (mêmes champs de référence que ci-dessus) ; les plateformes cibles ; un interrupteur « projet d'entreprise » ; un interrupteur qui désactive par défaut les plugins du moteur ; des dossiers de plugins et des racines supplémentaires.

### 17.4 Ce que cela apprend

- **BLD-F12** (défaut, complète BLD-F10) : l'ordre dans lequel les plugins chargent leurs modules d'une même phase est celui d'une table de hachage (constat de la relecture de P1, qui précise BLD-F10) ; les descripteurs n'ont **aucun champ d'ordre** ni de dépendance de chargement entre modules ; seules les dépendances entre **plugins** existent et ne servent qu'à l'activation. Gravité moyenne, hors liste.
- **EX-13** Le descripteur d'un module d'extension du moteur dit explicitement à quelles plateformes, configurations et cibles il appartient ; un jeu livré n'embarque que ceux que son projet choisit (DEC-101).
- **Q-9** Le descripteur d'un plugin du moteur (écrit en Rust) porte-t-il la même information que celle d'un module de jeu, ou deux formats ?

