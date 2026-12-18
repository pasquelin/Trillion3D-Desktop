# Spec — Script et code de jeu (script visuel et modules de jeu natifs)

| | |
|---|---|
| **Chantier** | P7 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules de l'app de référence parcourus** | Core, le modèle objet de l'app de référence, Engine, exécution des scripts visuels, Projects, l'interface en jeu de l'app de référence, compilateur des scripts visuels historiques, scripts visuels historiques, l'éditeur de l'app de référence ; en survol : plugins Python Script, Modular Gameplay (descripteurs) |
| **Design associé** | `docs/design/code-de-jeu.md` (fondé sur cette spec) ; `docs/design/application-native.md` attendu par le brief P7, **sans base de lecture ici** (voir section 15) |

## 1. Périmètre

Cette spec décrit comment la logique de jeu est écrite, compilée, exécutée et itérée dans l'app de référence, par ses deux voies : script visuel (graphes visuels compilés en code d'octets, exécutés par une machine virtuelle) et les modules de jeu natifs (C++ compilé, chargé comme un module du moteur).

Décision du mainteneur, postérieure au brief : le moteur Rust n'aura ni script visuel, ni C++ ; tout, jeux compris, s'écrit en Rust. Cette spec ne sert donc pas à reproduire script visuel. Elle sert à **inventorier les besoins** que script visuel et le code de jeu natif couvrent, pour qu'une approche tout-Rust les couvre aussi. La section 14 en tire des exigences, sans solution.

Elle laisse à d'autres specs : la mécanique du build et du rechargement à chaud (spec `modules-et-build`), le modèle objet, la réflexion et le ramasse-miettes (spec `core-modele-objet`), l'éditeur (spec `editeur`), l'ordonnancement des tâches (spec `core-taches-threads`) et la boucle de frame (spec `core-boucle-de-frame`). Les liens avec elles sont signalés là où le script les touche.

Hors lecture : l'animation pilotée par script visuel (au-delà du drapeau d'exécution hors thread de jeu), le langage Verse (l'arbre lu ne contient pas sa machine virtuelle), le détail des nœuds de graphe, les plugins de gameplay (Gameplay Ability System, StateTree, Mass, Enhanced Input) lus seulement par leurs descripteurs.

## 2. Rôle du système

Dans l'app de référence, la logique de jeu est le code que les créateurs écrivent par-dessus le moteur. Le système :

- **réagit** aux événements du moteur et du jeu (début de jeu, tick, contacts, entrées, fin de vie) en exécutant la logique attachée à un objet ;
- **assemble** des objets de jeu à partir de composants, avec un script de construction exécuté à la création ;
- **retarde et cadence** l'action : minuteries, attentes, chronologies, actions asynchrones ;
- **expose** une grande bibliothèque de fonctions natives (maths, système, jeu, tableaux, chaînes) au script par la réflexion ;
- **compile** les graphes en code d'octets et les recharge à chaud dans l'éditeur ;
- **débogue** : points d'arrêt, pas à pas, inspection des valeurs, trace d'exécution ;
- **enregistre** le code natif de jeu auprès du moteur : modules de jeu, classes de cadre de jeu, sous-systèmes.

### Besoins couverts par script visuel, et pour qui

Le tableau distingue la **logique** (du comportement qui s'exécute) de la **donnée** (de la configuration sans comportement). Un script visuel sans graphe, ou presque, sert de prefab : c'est de la donnée.

| Besoin | Public principal | Logique ou donnée | Mécanisme de l'app de référence |
|--------|------------------|:---:|--------------|
| Réagir à un événement (contact, entrée, début de jeu, dégâts) | concepteurs de gameplay | logique | événements du graphe d'événements, appelés par le natif |
| Colle de gameplay : relier des systèmes natifs entre eux | concepteurs, programmeurs gameplay | logique | appels de fonctions natives exposées, variables, délégués |
| Composition d'un objet de jeu (composants, valeurs par défaut, sous-classes) | artistes, concepteurs | **donnée** | hiérarchie de composants déclarée, valeurs par défaut de la classe |
| Variante d'un objet sans logique (« prefab ») | artistes, concepteurs | **donnée** | script visuel « données seules », non compilé à l'édition |
| Script de construction (placer, paramétrer des composants selon des propriétés) | artistes, concepteurs de niveau | logique | script exécuté à la création et, dans l'éditeur, à chaque changement |
| Actions différées : attendre, séquencer dans le temps | concepteurs | logique | actions différées reprises par nom au bout du délai |
| Minuteries et rappels périodiques | tous | logique | gestionnaire de minuteries, délégués dynamiques |
| Chronologies (courbes qui animent des valeurs dans le temps) | concepteurs, animateurs | donnée + logique | composant de chronologie, ticks |
| Interface utilisateur : widgets, liaisons de propriétés, animations | designers d'interface | donnée + logique | L'interface en jeu de l'app de référence, graphes de widget, liaisons par fonction |
| Script de niveau (événements propres à un niveau) | concepteurs de niveau | logique | script visuel de niveau lié à un niveau |
| Interfaces entre objets (appeler un comportement sans connaître la classe) | programmeurs, concepteurs | contrat | script visuel Interface, messages d'interface |
| Fonctions utilitaires partagées | tous | logique | script visuel Function Library, macros |
| Actions asynchrones (chargement, requête, tâche longue) avec reprise dans le graphe | programmeurs gameplay | logique | actions asynchrones de script visuel |
| Prototypage rapide sans compilation native | concepteurs | logique | compilation de graphe en quelques secondes dans l'éditeur |

### Besoins couverts par le code de jeu natif

| Besoin | Mécanisme de l'app de référence |
|--------|--------------|
| Systèmes performants, accès bas niveau, code partagé | modules de jeu natifs, classes dérivées du cadre de jeu |
| Cycle de vie du jeu (instance, mode, état, joueurs) | cadre de jeu : Game Instance, Game Mode, Player Controller, Pawn |
| Services globaux à durée de vie définie | Subsystems par portée : moteur, éditeur, instance de jeu, monde, joueur local |
| Rappels différés et périodiques | gestionnaire de minuteries, délégués natifs |
| Travail asynchrone | tâches asynchrones, TaskGraph, pools de threads (voir spec `core-taches-threads`) |
| Enregistrement auprès du moteur | descripteur de module, phase de chargement, découverte par réflexion |
| Données de conception partagées avec le script | classes dérivées exposées en script visuel, événements implémentables en script visuel |

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| script visuel | Ressource de logique ou de composition liée à une classe | Peut être compilé (graphes) ou « données seules ». |
| Event Graph | Graphe d'événements d'une classe | Tous ses onglets sont fusionnés en un seul bloc de code à la compilation. |
| script visuel « données seules » (Data Only) | Variante purement déclarative d'une classe | Détecté par l'éditeur : ni variable, ni fonction, ni macro, ni délégué, ni composant (hors racine), script de construction vide. |
| Construction Script | Script exécuté à la création d'un objet de jeu | Aussi rejoué dans l'éditeur à chaque modification. |
| Latent Action | Action qui continue après le retour de l'appel | Attente, déplacement animé, etc. Suspend le graphe puis le reprend. |
| Timer | Rappel différé ou périodique, adressé par poignée | Géré par un gestionnaire par instance de jeu. |
| Timeline | Courbe animée sur le temps, avec événements | Composant qui tique. |
| script visuel Interface | Contrat d'appel entre classes sans lien de parenté | Un appel sur un objet qui ne l'implémente pas est sans effet. |
| script visuel Function Library | Fonctions utilitaires sans état | |
| Level script visuel | Script lié à un niveau | |
| Subsystem | Service à durée de vie rattachée à une portée | Créé automatiquement, découvert par réflexion. |
| Game Instance / Game Mode / Game State / Player Controller | Cadre de jeu : session, règles, état partagé, joueur | Classes que le code natif ou le script visuel étend. |
| Module de jeu | Unité de code natif propre au projet | Déclaré dans le descripteur de projet, avec une phase de chargement. |
| Délégué dynamique | Rappel lié à un objet et à un nom de fonction | Sérialisable, appelable par le script. |
| Machine virtuelle de script visuel | Interpréteur du code d'octets | Un seul interpréteur, par thread. |
| script visuel Debugger / points d'arrêt | Outils d'arrêt et d'inspection dans l'éditeur | Actifs seulement dans l'éditeur. |
| Play In Editor | Jeu exécuté dans le processus de l'éditeur | Le script y est interrompable par point d'arrêt. |
| Python Script | Scripts d'automatisation de l'éditeur | Module d'éditeur seulement. |

## 4. Flux de bout en bout

### 4.1 Un événement de jeu déclenche de la logique script visuel

Cas suivi : un Actor reçoit son événement de début de jeu, dont le script visuel attend une seconde puis applique un effet.

1. **Déclenchement.** Sur le thread de jeu, le code natif du moteur termine son propre début de jeu (enregistrement des ticks, début de jeu des composants) puis appelle l'événement du script. L'ordre est donc : natif d'abord, script ensuite, dans le même appel.
2. **Emballage.** Le code natif range les paramètres dans un tampon et appelle le point d'entrée générique d'exécution de script sur l'objet.
3. **Gardes.** Le point d'entrée refuse l'appel si l'objet n'est plus valide (retour silencieux), s'il est marqué inatteignable (erreur fatale : c'est un bug de durée de vie), si l'on est en plein chargement, ou si le thread de jeu est arrêté sur un point d'arrêt (avertissement une fois, puis retour silencieux). Une fonction sans code d'octets retourne aussitôt.
4. **Entrée dans le graphe fusionné.** Les événements d'une classe sont de petites fonctions « souches » qui sautent dans le graphe d'événements fusionné à un décalage donné. Un chemin rapide saute la souche : on appelle directement le graphe avec le décalage comme unique paramètre.
5. **Cadre.** Les variables locales et temporaires du graphe fusionné vivent dans un **cadre persistant par instance**, alloué à la création de l'objet, pas sur la pile : c'est ce qui permet de suspendre puis de reprendre. Une fonction ordinaire reçoit au contraire un cadre sur la pile, mis à zéro et initialisé propriété par propriété, puis détruit au retour.
6. **Boucle d'interprétation.** Tant que l'instruction n'est pas un retour, la machine lit un octet, indexe une table de 256 pointeurs de fonctions et l'appelle ; chaque instruction lit ses opérandes dans le flux d'octets. Les variables sont adressées par un objet de propriété lu dans le flux (type, décalage), et leur copie passe par cet objet. Les sauts et retours de flux incrémentent un compteur de boucle.
7. **Appel de fonction native.** L'instruction d'appel désigne la fonction ; la machine évalue chaque argument depuis le flux d'octets dans un tampon, puis appelle une « souche native » générée qui relit ces arguments par type, appelle la vraie fonction et recopie le résultat. Pour une fonction mathématique pure et statique, la machine appelle directement avec l'objet par défaut de la classe comme contexte, sans vérification réseau.
8. **Appel virtuel.** Un appel virtuel retrouve la fonction **par son nom** dans la classe de l'objet, à chaque appel ; un appel « final » ou « local connu » utilise un pointeur direct.
9. **Attente d'une seconde.** Le nœud d'attente crée une action différée (durée restante, nom de la fonction de reprise, décalage à reprendre, objet cible faible), l'enregistre dans le gestionnaire d'actions du monde sous l'objet et un identifiant, puis **retourne** : le graphe s'arrête là, son état reste dans le cadre persistant.
10. **Retour.** Fin de boucle : la valeur de retour est évaluée, les variables locales détruites, le contexte de script quitté.

### 4.2 Reprise d'une action différée

1. À chaque frame, avant les ticks, le gestionnaire remet à faux l'indicateur « traité cette frame » de chaque objet qui a des actions.
2. Pendant le tick de l'Actor, après son événement de tick, le gestionnaire traite **les actions de cet objet**, une seule fois par frame, avec le delta de temps du monde (et non celui, éventuellement plus grand, d'un tick à intervalle).
3. À la fin du tick du monde, un balayage traite **toutes les actions restantes** de tous les objets (objets sans tick, composants non tiquants). C'est le filet de sécurité.
4. Pour chaque objet, le gestionnaire **copie** la liste d'actions dans un tampon (32 éléments en ligne), appelle la mise à jour de chaque action, et retire celles qui disent avoir fini. Une action qui finit demande une reprise : le gestionnaire retrouve **par nom** la fonction de reprise sur la cible, et l'appelle avec le décalage en paramètre. Le graphe reprend à cet endroit.
5. Si l'objet a été détruit, ses actions sont notifiées puis supprimées. Si la fonction de reprise n'existe pas ou si la cible est nulle, un avertissement est journalisé et rien ne reprend.
6. Une suppression demandée pendant le tick est différée au début du traitement suivant.

Particularité : l'attente « au prochain tick » peut, selon un réglage, s'exécuter dans la frame courante ou être garantie à la frame suivante (parité de numéro de frame).

### 4.3 Apparition d'un Actor et script de construction

1. Une demande de création vérifie : classe donnée, non dépréciée, non abstraite, bien un Actor, modèle compatible, **pas de création pendant un script de construction**, monde non en démolition, transformation valide. Chaque refus journalise un avertissement et **retourne un objet nul** ; le script en aval produira ensuite des erreurs d'accès à rien.
2. L'objet est construit, puis son script de construction s'exécute : pour chaque classe script visuel de la lignée, **du moins dérivé au plus dérivé**, on instancie les composants déclarés, on crée les chronologies, puis on exécute le script de construction utilisateur. Les composants créés sont enregistrés ensuite.
3. Les rappels d'initialisation s'enchaînent (pré-initialisation des composants, initialisation, résolution des collisions de création, post-initialisation), puis le début de jeu, sauf s'il est différé pour un objet répliqué.
4. Dans l'éditeur, le script de construction est rejoué à chaque modification de propriété ou déplacement de l'objet [à vérifier : fréquence exacte].

### 4.4 De la modification d'une logique à son effet en jeu

**script visuel, dans l'éditeur.**
1. Le concepteur modifie un graphe. L'éditeur place le script visuel dans une file de compilation.
2. Seize étapes, sur le thread de jeu de l'éditeur : rassembler les scripts visuels liés et leurs enfants ; **écarter les scripts visuels « données seules » et les interfaces** ; trier racines avant dérivés ; valider ; recompiler les classes « squelettes » ; reconstruire les nœuds ; créer les réinstanciateurs ; compiler la disposition de chaque classe ; compiler les fonctions (génération du code d'octets) ; réinstancier ; finaliser.
3. La réinstanciation **remplace**, dans le graphe d'objets vivant, chaque instance de l'ancienne classe par une instance de la nouvelle, avec recopie des données. Elle peut être faite immédiatement (compilation synchrone) ou différée.
4. Si le mode Play dans l'éditeur tourne, le nouveau code est actif sans redémarrer, car le jeu est dans le même processus.

**Natif.** Une modification de code natif exige un build du module (voir spec `modules-et-build`) puis un rechargement à chaud ou un patch binaire ; ce dernier n'existe que sous Windows. Sous macOS, l'itération passe par le rechargement historique ou par un redémarrage.

### 4.5 Chemins d'erreur et « rien ne change »

- **Accès à rien.** Quand un appel est fait sur une référence nulle ou invalide, la machine journalise un avertissement (avec la propriété ou la classe en cause), **saute l'expression de l'appel**, met la valeur de retour à zéro et continue. L'exécution n'est pas interrompue. Un réglage d'éditeur plafonne le nombre d'avertissements par objet.
- **Boucle folle ou récursion infinie.** Une exception « boucle infinie » est levée, la valeur de retour est mise à zéro, le contexte de script est marqué « emballé » : tous les appels suivants de la même entrée de script retournent aussitôt zéro. Dans l'éditeur, cela arrête le jeu.
- **Abandon.** Une exception d'abandon pose un indicateur sur le cadre ; le cadre et ses appelants se terminent en rendant des valeurs nulles.
- **Rien ne change.** Un objet sans événement de tick compilé n'est pas inscrit au tick ; l'éditeur désactive même le tick d'un script visuel dont l'événement de tick n'est relié à rien. Une action différée en cours coûte néanmoins un parcours à chaque frame.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Événements du moteur vers le script (début de jeu, fin de jeu, tick, contacts, entrées, dégâts) | Actors, Components, cadre de jeu | par événement ; tick par frame | Le natif prévoit un point où le script peut s'insérer ; le script ne s'ajoute qu'aux événements déclarés comme implémentables. |
| entrée | Appels du script vers les fonctions natives exposées | bibliothèques maths, système, jeu, tableaux, chaînes ; fonctions des classes | très fréquent | ~300 fonctions système, ~740 mathématiques, ~140 de jeu, par lecture des déclarations. |
| entrée | Création et destruction d'objets de jeu depuis le script | monde | par événement | Interdite pendant un script de construction. |
| sortie | Variables et valeurs par défaut de classe, lues par le natif | moteur, éditeur | à la demande | Réflexion. |
| entrée | Délégués dynamiques liés par le script | objets natifs | par diffusion | Liaison par nom de fonction. |
| sortie | Rappels de minuteries et actions différées | gestionnaires du monde / instance | par frame | |
| sortie | Exceptions de script : point d'arrêt, erreur, boucle infinie | éditeur, journal | rare | Un seul abonné attendu : le débogueur de l'éditeur. |
| entrée | Descripteur de projet et de modules (liste de modules, phase de chargement, plateformes autorisées) | gestionnaire de modules | au démarrage | Voir spec `modules-et-build`. |
| sortie | Sous-systèmes créés automatiquement | tout code | au démarrage de la portée | Découverte par parcours des classes dérivées. |
| entrée | Réglages de projet lus par le script (commandes de console, variables) | système de configuration | à la demande | Le script peut lire et lancer des commandes de console. |

Ce que les autres systèmes attendent : que le script **ne s'exécute que sur le thread de jeu**, qu'il ne casse pas la frame, qu'un objet détruit ne reçoive plus d'appel, que la création d'objets soit prévisible, que la compilation d'un graphe n'invalide pas les objets vivants.

## 6. Modèle d'exécution

- **Un seul thread pour le script.** La machine est un singleton par thread, mais l'exécution est conçue pour le thread de jeu : le point d'entrée dit explicitement que l'appel hors thread de jeu n'est sûr que si l'on évite de croiser le ramasse-miettes, le limiteur de temps de script vérifie qu'il tourne sur le thread de jeu, et la diffusion des exceptions n'est faite que sur ce thread. Un drapeau « sûr pour les threads » existe sur certaines fonctions (animation) ; le mécanisme n'a pas été lu en détail [à vérifier].
- **Ordre dans une frame.** Dans le tick du monde : les groupes de tick (avant physique, démarrage physique, pendant physique, fin physique, après physique) exécutent les ticks d'Actors et de composants, donc les événements de tick du script et les actions différées des objets ; puis le balayage des actions restantes ; puis le gestionnaire de minuteries ; puis les objets tickables ; puis les groupes de fin de frame. Le compteur de boucles du script est remis à zéro au début du tick du monde.
- **Un tick = un appel du moteur vers le script.** Pour un Actor dont le script visuel implémente un événement de tick, le natif appelle d'abord son propre tick puis l'événement du script, puis traite les actions différées. Chaque script visuel tiquant est un événement distinct ; les ticks de gameplay sont ordonnancés par le système de tick (voir spec `core-boucle-de-frame`).
- **Les minuteries.** Un seul gestionnaire par instance de jeu. Un tas ordonné par date d'expiration, plus des ensembles pour les minuteries en pause et en attente (réglées pendant le tick en cours). Le tick du gestionnaire n'a lieu qu'**une fois par frame**. Une minuterie bouclante dont la période est plus courte que le delta de temps est appelée **plusieurs fois** dans le même tick (nombre calculé), sauf option « au plus une fois par frame ». Pas de tick si le monde est en pause. Des gardes de temps de 5 ms avertissent en développement.
- **Les minuteries par type de rappel.** Trois formes de rappels : natif (lié à un objet), dynamique (objet et nom de fonction, utilisable par le script), fermeture. Un index par objet permet de tout annuler pour un objet ; les poignées contiennent un numéro de série pour détecter l'obsolescence.
- **Les Subsystems.** Une collection par portée (moteur, éditeur, instance de jeu, monde, joueur local). À la création de la portée, la collection parcourt toutes les classes dérivées du type de base, ignore les abstraites, interroge chaque classe par défaut (« dois-je exister dans ce contexte ? »), puis crée et initialise ; un service peut **déclarer une dépendance** vers un autre, créé d'abord. Sur le thread de jeu seulement. Un observateur retire les services des modules déchargés.
- **Le cadre de jeu.** Au début du monde, le mode de jeu lance la partie ; il crée les contrôleurs, état, pions. Le script visuel peut étendre chacun de ces rôles par des événements implémentables.
- **Les tâches asynchrones.** Pas d'interpréteur sur les threads de tâches. Le code natif de jeu peut lancer du travail sur le TaskGraph, un pool ou un thread dédié, avec une option de reprise sur le thread de jeu. Le script lance du travail asynchrone par des **actions asynchrones** : un objet fortement référencé sur la frame, enregistré auprès de l'instance de jeu pour ne pas être collecté, qui rappelle le graphe sur le thread de jeu quand il a fini ; un plafond de 10 000 actions simultanées déclenche une alerte en développement.
- **Parallélisme possible.** Entre mondes séparés, rien n'est prévu : la machine, les minuteries et les actions différées sont par monde ou par instance, mais exécutées en série.

## 7. Mémoire

- **Cadre d'appel.** Pile de la machine : chaque appel alloue sur la pile du thread (ou, selon un commutateur désactivé par défaut, sur un allocateur de pile virtuel) l'espace de ses paramètres, locales et enregistrements des paramètres de sortie, mis à zéro. Les paramètres sont copiés dans le cadre ; les locales à destructeur sont construites puis détruites à chaque appel.
- **Cadre persistant du graphe d'événements.** Un bloc alloué sur le tas **par instance** de chaque classe script visuel qui a un graphe d'événements, rempli de zéros puis initialisé propriété par propriété à la création de l'objet, détruit à sa fin. Chaque niveau de la hiérarchie script visuel en alloue un. La recherche du cadre d'un appel remonte la chaîne des classes parentes jusqu'à trouver le propriétaire. Le ramasse-miettes doit parcourir ces blocs. Une statistique en suit la mémoire totale.
- **Flux de contrôle.** Une petite pile d'adresses de reprise par cadre, 8 éléments en ligne.
- **Valeur de retour des instructions sans résultat.** Un tampon de 64 octets sur la pile ; aucune structure plus grande n'y tient.
- **Actions différées.** Une action allouée par attente, supprimée à la fin ; une table par objet, et une copie temporaire de sa liste à chaque tick de l'objet.
- **Minuteries.** Un tableau creux de données de minuterie, un tas de poignées, des ensembles de poignées, une table par objet. Un rappel par fermeture alloue.
- **Délégués.** Un délégué multi-diffusion tient une liste d'invocations ; pendant une diffusion, les retraits sont différés puis compactés au-delà d'un seuil.
- **Disposition.** Les objets de jeu script visuel sont des objets réfléchis comme les autres : données d'instance rangées dans l'objet, accès par décalage de propriété, références par pointeurs (voir spec `core-modele-objet`). La machine suit des pointeurs vers les objets de propriété à chaque lecture de variable.

## 8. Invariants

- **INV-1** Le script s'exécute sur le thread de jeu et sur lui seul, hors fonctions explicitement déclarées sûres.
- **INV-2** Un objet invalide ne reçoit aucun appel de script : le point d'entrée retourne sans rien faire.
- **INV-3** L'exécution du script est entièrement interruptible entre deux instructions : un point d'arrêt arrête le thread de jeu dans l'instruction, sans perdre l'état.
- **INV-4** Une erreur de script ne propage pas d'exception native : elle se traduit par un avertissement, une valeur nulle et la poursuite, ou, pour l'abandon, par un dépilement contrôlé avec valeurs nulles.
- **INV-5** Une action différée est toujours reprise sur son objet d'origine, ou supprimée si l'objet a disparu ; jamais reprise sur un objet détruit.
- **INV-6** Une minuterie fire au plus une fois par tick du gestionnaire, hors périodes courtes (appels multiples calculés), et jamais pendant une pause de monde.
- **INV-7** Une création d'objet pendant un script de construction est refusée.
- **INV-8** Les événements du script sont toujours appelés après la partie native de l'événement équivalent.
- **INV-9** Les classes d'un script visuel sont recompilées avant leurs dérivées, et les dérivées après leurs parents.
- **INV-10** Dans un build livré, le code d'octets ne contient plus les instructions de débogage : l'éditeur seul les produit.

## 9. Cas limites et pièges

- **CL-1 Les garde-fous disparaissent en livraison et en test.** La limite de boucles, la limite de récursion, le plafond de temps et le suivi de pile n'existent que dans les builds de développement et d'éditeur : l'interrupteur qui les compile est actif hors des builds de livraison et de test, ou dans l'éditeur. Ils sont donc absents du build de livraison **et** du build de test, qui est la configuration d'essai proche de la livraison. Dans un build livré, une boucle infinie ou une récursion non bornée ne déclenche aucune protection : le jeu bloque ou déborde la pile.
- **CL-2 La limite de boucles est un budget par frame.** Le compteur est remis à zéro au début du tick du monde (et de certains widgets), pas par entrée de script : un million de sauts cumulés sur **tous** les scripts visuels de la frame suffisent à lever l'exception. Un jeu qui accumule du script peut déclencher une fausse alerte « boucle folle ».
- **CL-3 La limite de récursion est de 120 appels** de script imbriqués. Au dépassement, l'exécution est arrêtée.
- **CL-4 Accès à rien silencieux.** Un appel sur une référence nulle ne fait pas échouer : il rend zéro. Une chaîne de calculs continue avec des zéros. L'avertissement est journalisé, mais le jeu a déjà pris une valeur par défaut.
- **CL-5 Échec de création = objet nul.** Une classe abstraite, un monde en démolition, un script de construction en cours : la création retourne nul avec un avertissement. Le script visuel n'a pas d'autre signal que l'accès à rien qui suit.
- **CL-6 Les nœuds purs sont recopiés.** Le compilateur insère le calcul d'un nœud pur devant **chaque** consommateur : un calcul coûteux relié à trois endroits s'exécute trois fois. Un graphe lisible peut être trois fois plus lent qu'il ne paraît.
- **CL-7 Liaison par nom.** Les minuteries par nom de fonction, les délégués dynamiques, la reprise des actions différées et les appels virtuels retrouvent leur cible **par nom de chaîne** : un renommage casse la liaison à l'exécution (avertissement ou rien), pas à la compilation, pour les cas à nom libre.
- **CL-8 Un tick de script visuel n'est possible que si la classe native parente le permet.** Sinon la compilation avertit et l'événement ne s'exécute jamais.
- **CL-9 Les actions différées sont interrogées à chaque frame.** Une centaine d'attentes en cours coûte un parcours par frame même si aucune n'expire.
- **CL-10 Un point d'arrêt arrête le jeu.** Le thread de jeu est bloqué ; tout appel de script reçu pendant l'arrêt est ignoré avec un avertissement. Les timers et réseaux sont alors en retard.
- **CL-11 Réinstanciation et GC.** Recompiler un script visuel remplace ses instances dans le graphe d'objets et peut forcer une collecte ; les références gardées par du natif vers l'ancienne classe deviennent obsolètes (voir spec `core-modele-objet`).
- **CL-12 Un « prefab » avec composants n'est pas « données seules ».** L'éditeur ne traite comme données seules que le script visuel sans variable, sans fonction, sans composant au-delà de la racine par défaut et dont le script de construction est vide. Un prefab qui ajoute un composant est compilé et passe par le script de construction à chaque création.
- **CL-13 Une récursion dans les parents.** La recherche du cadre persistant remonte la chaîne de classes à chaque appel de l'événement.
- **CL-14 Les événements dépendent de l'ordre natif/script.** Un script visuel qui compte sur son événement de début de jeu voit les composants déjà démarrés ; un autre qui compte sur le tick voit le tick natif déjà passé.
- **CL-15 Le moteur et le jeu partagent un même processus.** Une erreur native dans un module de jeu, en mode Play dans l'éditeur, emporte l'éditeur (voir SCR-F8).

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Une instruction = un appel via table de pointeurs, lecture d'opérandes dans le flux | indirection | chaque instruction de script | longueur du graphe exécuté |
| Lecture et écriture d'une variable via un objet de propriété et un décalage | indirection | chaque accès | nombre d'accès |
| Appel de fonction native : évaluation des arguments dans un tampon, souche générée, relecture par type, copie du résultat | travail inutile, copie | chaque appel natif | nombre d'appels, taille des arguments (structures, chaînes) |
| Appel virtuel retrouvé par nom | indirection, recherche | chaque appel virtuel | profondeur de la hiérarchie de classes |
| Cadre persistant alloué et initialisé par instance | allocation | création de chaque objet script visuel | nombre d'instances, taille du graphe |
| Recherche du cadre persistant par remontée de la chaîne de classes | indirection | chaque événement | profondeur de la hiérarchie script visuel |
| Cadre d'appel mis à zéro, initialisé, détruit | allocation pile, travail | chaque appel de script | nombre d'appels, taille des locales |
| Copie de la liste d'actions par objet à chaque frame | allocation inline, travail | chaque frame, chaque objet avec actions | nombre d'objets avec actions |
| Reprise d'une action par recherche de nom puis appel | indirection | chaque fin d'action | nombre de fins d'action |
| Diffusion d'un délégué dynamique : recherche de fonction par nom à chaque cible | indirection | chaque diffusion | nombre de cibles |
| Tick de gestionnaire de minuteries, appels multiples en rattrapage | travail inutile | chaque frame, minuteries courtes | nombre de minuteries actives |
| Découverte de sous-systèmes par parcours des classes dérivées | travail | création de chaque portée | nombre de classes dérivées |
| Compilation d'un script visuel en 16 étapes, plus réinstanciation du graphe d'objets | travail, thread de jeu de l'éditeur | chaque modification validée | nombre de scripts visuels dépendants, nombre d'instances |
| Évaluation des nœuds purs à chaque usage | travail inutile | chaque consommateur du nœud | nombre de consommateurs |
| Liaisons de propriété d'interface : fonction de script appelée à chaque lecture de l'attribut | travail inutile, appel script | chaque frame d'un widget visible [à vérifier : cache selon contexte] | nombre de widgets liés |
| Garde de boucle : compteur à chaque saut, test de temps tous les 256 sauts | travail | chaque saut, builds de développement | nombre de sauts |
| Suivi de statistiques de fonctions de script | travail | builds de développement | profondeur de pile |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `SCR-F1` | Interpréteur à code d'octets, par construction plus lent que du code compilé | Une instruction = un appel indirect ; opérandes relus dans le flux ; variables par objets de propriété ; appels natifs par souche générée avec copie des arguments ; appel virtuel par nom | Coût par instruction et par appel natif sans commune mesure avec du code natif ; la logique de jeu en script est un goulot dès qu'elle est fréquente | D9 | haute |
| `SCR-F2` | Aucune protection contre boucles et récursions dans un build livré ni de test | Limite de boucles, limite de récursion, plafond de temps et suivi de pile compilés seulement en développement et dans l'éditeur (absents aussi du build de test) | Un script en boucle infinie fige le jeu livré ; une récursion infinie fait déborder la pile | D9 | haute |
| `SCR-F3` | Pas d'isolation de la logique de jeu | Le script et le natif tournent dans le processus du jeu avec tous les droits : commandes de console, quitter, lancer une adresse, écrire des fichiers via les bibliothèques exposées ; en mode Play, dans l'éditeur | Un contenu non fiable (mod) a les pleins pouvoirs ; une erreur native emporte le jeu, et en mode Play dans l'éditeur, l'éditeur | D9, D11 | haute |
| `SCR-F4` | Exécution du script limitée au thread de jeu | Machine liée à ce thread, gardes sur les appels hors thread, diffusion des exceptions sur ce thread seulement | Toute la logique de jeu écrite en script est sérialisée sur un seul thread | D2 | haute |
| `SCR-F5` | Cadre persistant par instance alloué sur le tas, initialisé propriété par propriété, parcouru par le GC | Un bloc par instance et par niveau de hiérarchie ; remontée de la chaîne à chaque appel | Allocations à la création des objets, mémoire proportionnelle au nombre d'instances, coût de GC | D1, D4 | moyenne |
| `SCR-F6` | Actions différées interrogées à chaque frame | Table objet → actions ; copie de la liste par objet ; mise à jour de chaque action à chaque frame ; reprise par nom | Travail à chaque frame même sans événement ; reprise fragile si le nom change | D16, D5 | moyenne |
| `SCR-F7` | Liaisons par nom de chaîne | Minuteries, délégués dynamiques, reprises et appels virtuels retrouvés par nom | Erreurs découvertes à l'exécution ; recherche répétée par nom sur le chemin chaud | D5 | moyenne |
| `SCR-F8` | Module de jeu natif dans le processus de l'éditeur | Mode Play dans l'éditeur exécute le monde du jeu dans le même processus | Un crash de code de jeu emporte l'éditeur et perd le travail non sauvegardé | D11 | haute |
| `SCR-F9` | Itération lente en natif, moyenne en script visuel | Natif : build + rechargement fragile, patch binaire Windows seulement. script visuel : compilation en 16 étapes, réinstanciation par remplacement dans tout le graphe d'objets | Temps de boucle élevé selon la taille du projet ; état parfois corrompu après rechargement | D10 | haute |
| `SCR-F10` | Erreurs d'exécution du script silencieuses | Un appel sur rien est sauté et rend zéro ; la création échouée rend un objet nul ; seul le journal en témoigne | Bugs de logique masqués, valeurs par défaut qui se propagent | hors liste | moyenne |
| `SCR-F11` | Nœuds purs évalués à chaque usage | Insertion du calcul devant chaque consommateur à la compilation | Travail refait sans nécessité, invisible dans le graphe | D16 | moyenne |
| `SCR-F12` | Comportement différent entre éditeur et build livré | Instructions de débogage, suivi de pile, garde-fous et messages d'erreur uniquement dans l'éditeur | Un script correct en éditeur peut se comporter autrement une fois livré ; erreurs non reproductibles | hors liste | moyenne |
| `SCR-F13` | Interface liée à des fonctions de script interrogées en continu | Attributs de widget liés à une fonction de script, évalués à chaque lecture | Appel de script par propriété et par frame d'un widget | D16, D9 | moyenne |
| `SCR-F14` | Cadre de jeu imposé par héritage et découverte par réflexion | Sous-systèmes trouvés par parcours des classes dérivées ; rôles de jeu étendus par héritage | Démarrage proportionnel au nombre de classes ; couplage fort au modèle objet | D5, D1 | basse |

## 12. Comportements discutables à ne pas reproduire

- **Deux langages pour la même logique, avec un pont réfléchi.** Le script et le natif ne partagent pas de modèle d'exécution : chaque appel traverse la réflexion et une conversion d'arguments. Cette dualité est une conséquence du choix historique d'un script interprété pour les non-programmeurs.
- **Le moteur impose sa propre convention de cycle de vie par héritage.** Les rôles du cadre de jeu sont des classes qu'on étend ; le jeu s'écrit contre la hiérarchie du moteur, pas contre des contrats.
- **Compilation de graphes avec réinstanciation par remplacement dans tout le graphe d'objets.** C'est une réponse au modèle objet à pointeurs partagés ; un moteur sans cette contrainte n'a pas à le porter.
- **Garde-fous seulement en développement.** Un choix de coût : aucune protection en livraison. Un moteur neuf doit décider de la valeur de ces protections avant de les rendre optionnelles.
- **Zéro et poursuite sur une erreur.** Un appel sur une référence nulle rend zéro. Un langage typé peut rendre l'absence explicite.
- **Évaluation des nœuds purs recopiés par consommateur.** Une optimisation d'implémentation qui change la sémantique du coût.
- **Le script dépend du ramasse-miettes pour la durée de vie des objets** (actions asynchrones « fortement référencées sur la frame »).
- **Nommer les liaisons par chaîne.** Par héritage de la sérialisation des délégués.
- **Découverte des sous-systèmes par parcours des classes.** Inévitable dans un modèle réfléchi, évitable ailleurs.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **L'ergonomie de la logique d'événements.** Une logique peut être branchée sur un événement du moteur sans toucher au code natif : le natif expose des points d'insertion, le script les complète.
- **La séparation donnée / logique.** Un objet sans comportement est de la donnée qui ne se compile pas : le compilateur écarte les scripts visuels « données seules » du processus de compilation.
- **Un modèle de composition.** Composants déclarés, valeurs par défaut héritables, surcharge dans les classes dérivées, instanciation par lot avec chemin rapide à partir de données précalculées dans les builds livrés.
- **La suspension d'une logique en cours (actions différées)**, avec reprise là où elle s'était arrêtée et annulation propre à la destruction de l'objet.
- **Le gestionnaire de minuteries.** Poignées à génération (une poignée périmée est inoffensive), index par objet pour tout annuler, nombre d'appels calculé en rattrapage, option « au plus une fois par frame », statuts explicites (en attente, actif, en pause, en exécution), traçage des sources en développement, gardes de temps.
- **Les sous-systèmes.** Services à durée de vie liée à une portée, créés automatiquement, avec dépendances explicites et filtre de création par contexte.
- **Le débogage de la logique visuelle.** Points d'arrêt, pas à pas, valeurs observées, trace des dernières exécutions, saut vers le nœud fautif depuis l'erreur.
- **Garde-fous de développement.** Limite de boucles, de récursion, plafond de temps, suivi de pile : leur effet est une exigence (EX-18), quitte à ne pas la limiter au développement.
- **Les erreurs qui disent où.** Chaque erreur d'accès nomme la propriété et la classe en cause ; un plafond par objet évite l'inondation du journal.
- **L'itération sans redémarrage en script visuel.** La modification d'une logique prend effet dans un jeu en cours, dans le même processus.
- **Le compilateur qui signale ce qui ne marchera jamais** (événement de tick interdit par la classe parente) et propose les remèdes.
- **Les modules de jeu déclarés dans un descripteur** : nom, type d'hôte, phase de chargement, plateformes et cibles autorisées.
- **Les actions asynchrones comme objets pris en charge**, avec plafond d'alerte.

## 14. Exigences et questions pour le design

### Exigences

Chaque exigence est un besoin que script visuel ou le code de jeu natif couvre aujourd'hui et qu'une approche tout-Rust doit couvrir aussi. Aucune solution n'est prescrite.

- **EX-1 Logique d'événements.** Le moteur doit permettre d'attacher une logique de jeu à des événements du moteur et du jeu (début, fin, tick, entrées, contacts, dégâts), sans modifier le code du moteur.
- **EX-2 Colle de gameplay.** Une logique doit pouvoir relier plusieurs systèmes natifs entre eux à faible coût d'écriture, avec un appel de fonction du moteur à coût proche d'un appel direct.
- **EX-3 Composition sans logique.** Un objet de jeu composé de composants et de valeurs par défaut doit pouvoir être décrit **comme de la donnée**, sans programmation ni compilation, avec héritage et surcharge.
- **EX-4 Script de construction.** Il doit exister un moyen de calculer la configuration d'un objet à sa création (et, dans l'éditeur, à sa modification), avec interdiction ou contrôle de la création d'objets pendant ce calcul.
- **EX-5 Actions différées.** Le moteur doit permettre à une logique de s'arrêter pour reprendre plus tard (délai, prochaine frame, fin d'un chargement) sans bloquer le thread, avec annulation propre quand l'objet disparaît.
- **EX-6 Minuteries.** Rappels uniques et périodiques adressables par poignée, annulables par objet, pausables, avec rattrapage défini en cas de frame longue, sans tick quand le monde est en pause.
- **EX-7 Chronologies.** Un moyen d'animer des valeurs sur le temps avec événements aux dates clés, piloté par des données de courbe.
- **EX-8 Interface utilisateur.** Les écrans doivent pouvoir être décrits comme des arbres de données avec animations, liaisons à des valeurs de jeu, sans coût de script par frame pour une valeur inchangée.
- **EX-9 Script de niveau.** Une logique propre à un niveau doit pouvoir réagir à des événements du niveau et à des acteurs précis, sans être rattachée à une classe.
- **EX-10 Interfaces entre objets.** Appeler un comportement sur un objet par contrat, sans connaître sa classe, avec comportement défini si l'objet ne l'offre pas.
- **EX-11 Tâches asynchrones.** Lancer un travail long ou un chargement et reprendre sur le thread de jeu avec le résultat, avec plafond de sécurité et durée de vie explicite.
- **EX-12 Services globaux à portée.** Des services à durée de vie liée à une portée (processus, projet, monde, joueur) créés automatiquement, avec dépendances explicites et filtre de création par contexte.
- **EX-13 Cadre de jeu.** Un découpage des responsabilités (session, règles, état partagé, joueur, personnage) que la logique de jeu étend sans réécrire le moteur.
- **EX-14 Enregistrement du code de jeu.** Un projet déclare ses unités de code, leur phase de chargement et leurs plateformes ; le moteur les découvre sans parcours coûteux au démarrage.
- **EX-15 Frontière moteur / jeu.** La frontière doit être explicite : ce que le jeu peut appeler, ce qu'il peut redéfinir, ce qui lui est interdit.
- **EX-16 Itération.** Le temps entre une modification de logique et son effet en jeu en cours doit être défini et borné, avec un seuil proposé par le design pour la logique fréquemment retouchée (le critère de build incrémental C-1, moins de 5 s, en est le plancher) ; aucun chiffre de ce que fait l'app de référence n'a été lu pour le code natif ; un changement de disposition de données a un comportement documenté.
- **EX-17 Débogage.** Points d'arrêt, pas à pas, inspection de variables, trace des appels et des erreurs, avec saut vers la source fautive ; le jeu en pause ne doit pas corrompre l'état.
- **EX-18 Erreurs d'exécution.** Une erreur de logique de jeu doit être détectée, signalée avec sa source et son contexte, et **bornée dans ses effets**. Résultat à garantir : une logique de jeu qui ne rend pas la main (boucle sans fin, récursion sans fin, calcul démesuré) est détectée et contenue, **y compris dans un jeu livré** ; le moyen appartient au design.
- **EX-19 Isolation.** Une erreur de logique de jeu ne doit pas pouvoir emporter l'éditeur ; un contenu non fiable (mod) doit s'exécuter avec des droits restreints, déclarés et révocables.
- **EX-20 Parallélisme.** La logique de jeu ne doit pas imposer un thread unique : le contrat de partage des données entre logiques parallèles doit être explicite.
- **EX-21 Coût sur le chemin chaud.** Pas d'allocation par appel de logique, pas de recherche par nom répétée sur le chemin chaud, coût nul pour une logique sans événement en attente (D4, D16).
- **EX-22 Pilotage.** Tout ce que la logique expose (événements, variables, actions) est observable et déclenchable par commande (voir section 16 et règle « tout est pilotable »).

### Questions pour le design

- **Q-1** Quelle part de la logique de jeu doit être modifiable pendant que le jeu tourne, et avec quelle garantie de cohérence d'état ?
- **Q-2** Comment une logique « données seules » (composition, valeurs par défaut, interfaces d'écran, chronologies, enchaînements simples) est-elle exprimée, si elle ne l'est pas en code ?
- **Q-3** Faut-il un moyen d'écrire une logique par un non-programmeur, et sous quelle forme, sachant qu'aucun script visuel ni langage embarqué n'est prévu ?
- **Q-4** Quelle frontière d'isolation pour un contenu tiers : processus séparé, droits, quota de temps ? Quel coût accepté ?
- **Q-5** Les logiques parallèles partagent-elles les mêmes données de monde ? Quelle règle d'accès ?
- **Q-6** Comment les actions différées sont-elles représentées et reprises sans interrogation à chaque frame ?
- **Q-7** Les liaisons (minuteries, délégués, reprises) sont-elles typées à la compilation ? Que devient une liaison cassée par un renommage ?
- **Q-8** Que fait une erreur d'exécution dans un build livré : arrêt, valeur par défaut, journal, suspension de la logique fautive seule ?
- **Q-9** Quelle forme de « prefab » : une donnée interprétée à l'exécution ou compilée ? Comment se compose-t-elle et se surcharge-t-elle ?
- **Q-10** Quelle visibilité d'une logique de jeu pour l'éditeur : ce que celui-ci peut lister, modifier et exécuter sans connaître le code de jeu ?
- **Q-11** Comment le moteur découvre-t-il les services et rôles de jeu déclarés, sans parcours de toutes les classes ?
- **Q-12** Une erreur dans un module de jeu doit-elle emporter le processus du jeu, ou seulement le module ?

## 15. Limites de cette spec

- **Lu en détail** : la machine d'exécution (table d'instructions, boucle, appels, exceptions, garde-fous), le point d'entrée d'exécution de script, le cadre persistant, le gestionnaire d'actions différées, le gestionnaire de minuteries, la création et le script de construction d'un Actor, la collection de sous-systèmes, le compilateur (phases, tick, nœuds purs, données de débogage), le gestionnaire de compilation (16 étapes, filtrage), le débogueur d'éditeur (exceptions, points d'arrêt), les descripteurs de projet et de module, les macros d'exposition au script.
- **Lu en survol** : les bibliothèques de fonctions (par comptage de déclarations), l'interface utilisateur (macros de liaison, fréquence de tick), les plugins (descripteurs), les délégués multi-diffusion.
- **Non lu** : le moteur de machine virtuelle Verse (absent de l'arbre lu ; seul son compilateur est présent) [à vérifier : rôle de Verse par rapport à script visuel dans 5.8] ; le code généré des souches natives (produit par l'outil d'en-têtes, non présent) ; le détail des nœuds de graphe et des nœuds de message d'interface ; le mécanisme de réinstanciation (coût exact) ; l'animation pilotée par script visuel et le mécanisme d'exécution hors thread de jeu ; Gameplay Ability System, StateTree, Mass, Enhanced Input ; le plugin d'API distante (existence seulement).
- **Incertitudes** : valeur par défaut du réglage activant le cadre persistant [à vérifier] ; effet exact de la journalisation d'« accès à rien » dans un build livré [à vérifier] ; fréquence de rejeu du script de construction dans l'éditeur [à vérifier] ; cache des liaisons de propriété d'interface [à vérifier] ; sûreté de l'exécution hors thread de jeu des fonctions déclarées « sûres » [à vérifier].
- **Dépend d'autres specs** : modèle objet et réflexion (`core-modele-objet`) pour les objets de jeu et le GC, build et rechargement à chaud (`modules-et-build`), tâches et threads (`core-taches-threads`), boucle de frame (`core-boucle-de-frame`), éditeur (`editeur`), pilotage (`pilotage-et-automatisation`).
- **Trois designs attendus, deux fondés sur la lecture** : le brief du chantier P7 attend `code-de-jeu.md`, `application-native.md` et `mecaniques-de-jeu.md`. Cette spec fonde le premier ; `application-native.md` se fonde sur la spec `jeu-livre` (empaquetage, signature, symboles, démarrage, écrit le 2026-12-05) ; `mecaniques-de-jeu.md` n'a de base de lecture que pour les entrées et la sauvegarde (section 17) ; les capacités et effets de jeu, les dialogues, les quêtes et l'inventaire n'ont pas été lus.
- **Mods et contenu non fiable** : aucun mécanisme d'isolation n'a été trouvé dans les modules lus ; c'est une absence constatée, pas une affirmation sur tout le moteur [à vérifier pour Verse].

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Appeler une fonction d'un objet par son nom | action | console (fonctions marquées exécutables), script, API distante (plugin) [à vérifier] | partiel | Seules les fonctions marquées exécutables ; environ soixante-dix dans le cadre de jeu. |
| Exécuter une commande de console depuis la logique | action | script, code | oui | Le script peut lancer toute commande : c'est aussi un risque d'isolation. |
| Lire et régler une variable de console | lecture / réglage | script, code, console | oui | |
| Créer un objet de jeu | action | code, script, éditeur, console pour certains cas | partiel | |
| Déclencher un événement de logique | action | code, script, éditeur (déclencheurs) | partiel | Pas de commande générique pour appeler n'importe quel événement. |
| Armer ou annuler une minuterie | action | code, script | non | Aucun canal de console ni d'API distante lu. |
| Lister les minuteries actives et leur source | lecture | console (liste), journal de seuil | oui | Liste en développement seulement. |
| Lister les actions différées d'un objet | lecture | éditeur (débogueur), code | non | Descriptions en éditeur seulement. |
| Régler le plafond de boucles et de récursion | réglage | variable de console (récursion), code (boucles) | partiel | Disparaît en build livré (SCR-F2). |
| Régler les avertissements de script (avertir, erreur, supprimer) | réglage | panneau de réglages éditeur, fichier de configuration | partiel | |
| Poser, activer, retirer un point d'arrêt sur un nœud | action | éditeur seulement | non | Trou : pas d'API sans interface graphique. |
| Pas à pas, reprise, saut d'un nœud à l'autre | action | éditeur seulement | non | Trou. |
| Lire l'objet débogué, les valeurs de variables, la pile de script | lecture | éditeur seulement ; journal pour la pile | non | Trou. |
| Lire la trace des dernières exécutions de nœuds | lecture | éditeur seulement | non | Trou. |
| Activer le suivi et le vidage des piles de script | action | console | oui | Développement. |
| Activer les statistiques par fonction de script | réglage | console, stats | oui | Développement. |
| Compiler un script visuel, tous les scripts visuels | action | éditeur (bouton, menu), commande d'éditeur, outil en ligne de commande [à vérifier] | partiel | |
| Vider la file de compilation et réinstancier | action | éditeur, code | non | |
| Lire l'état de compilation d'un script visuel (à jour, sale, erreur) | lecture | éditeur, code | partiel | |
| Lancer un audit des appels de fonctions d'un script visuel | action | console | oui | Développement. |
| Lister les services (sous-systèmes) actifs d'une portée | lecture | code ; pas de commande lue | non | Trou. |
| Écrire une action d'automatisation de l'éditeur | action | plugin Python Script (éditeur seulement), outils d'éditeur | partiel | Module d'éditeur seulement ; désactivé par défaut. |
| Charger, décharger un module de jeu | action | code, rechargement à chaud (spec `modules-et-build`) | partiel | |
| Lire le descripteur de projet (modules, plugins, plateformes) | lecture | fichier du projet, éditeur | oui | Fichier lisible. |
| Événements du script (exception, trace, fin de contexte) | événement | délégués natifs (code) | non | Un seul abonné attendu : l'éditeur ; aucune API distante lue. |

Trous à ne pas reproduire : points d'arrêt, pas à pas, inspection de variables et trace ne sont pas accessibles sans l'interface de l'éditeur ; les minuteries, les actions différées et les sous-systèmes ne sont pas interrogeables par commande ; les événements d'exception de script n'atteignent que le code natif de l'éditeur ; les protections de boucle disparaissent en livraison.

## 17. Complément du 2026-12-05 : les entrées de jeu et la sauvegarde de partie

Ce complément comble en partie ce que la section 15 annonçait pour `mecaniques-de-jeu.md` : les entrées « avancées » et la sauvegarde de partie. Il est fondé sur la lecture du greffon d'entrées et du système de sauvegarde ; les capacités et effets de jeu, StateTree, Mass et Verse restent non lus. Rien n'a été exécuté.

### 17.1 Les entrées de jeu par actions et contextes

- **Actions.** Une action est une intention nommée (sauter, viser), pas une touche. Elle porte un type de valeur parmi quatre : oui ou non, un axe, deux axes, trois axes. Plusieurs touches ou manettes peuvent l'alimenter ; la valeur retenue est par défaut la plus grande en valeur absolue, avec une autre règle d'accumulation en option (code).
- **Contextes de correspondance.** Un contexte relie des touches à des actions. Un joueur en a plusieurs actifs à la fois, chacun avec une **priorité** : un contexte plus prioritaire s'applique d'abord et, si son action consomme l'entrée, **masque** les contextes moins prioritaires. La consommation est active par défaut pour une action (code). Une option distincte consomme aussi les anciennes correspondances d'actions et d'axes.
- **Modificateurs.** Une chaîne ordonnée de modificateurs transforme la valeur brute avant les déclencheurs : zone morte, échelle, inversion, lissage, courbe de réponse (exponentielle ou donnée par l'utilisateur), réorganisation des axes, passage au repère du monde, mise à l'échelle par le champ de vision, multiplication par le temps écoulé.
- **Déclencheurs.** Un déclencheur transforme une valeur en état : aucun, en cours, déclenché. Trois sortes : explicites (n'importe lequel peut déclencher), implicites (tous doivent être vrais, par exemple un accord de touches), bloqueurs (empêchent tout). Les déclencheurs fournis : enfoncé, appuyé, relâché, maintenu, maintenu puis relâché, tapé, tapé plusieurs fois, impulsion, accord de touches.
- **Événements.** Les changements d'état sont rendus par des événements : démarré, en cours, annulé, déclenché, terminé. Un événement « démarré » est toujours émis avant « déclenché » du même instant. Le jeu s'abonne à une action et à un événement, et reçoit la valeur, le temps écoulé et le temps passé en état déclenché.
- **Réglages par joueur.** Une action peut déclarer qu'elle se déclenche en pause. Des correspondances peuvent être marquées « modifiables par le joueur » et leur choix est enregistré dans les réglages de l'utilisateur (dossier de réglages du greffon lu comme présent, contenu non lu) [à vérifier].
- **Accessibilité.** Aucun mécanisme dédié (mains libres, appui prolongé remplacé, retour sonore) n'a été lu dans ces fichiers [à vérifier]. Les déclencheurs de maintien et de tape sont les seules briques d'aide à l'accès.

### 17.2 La sauvegarde de partie

- **Un emplacement nommé, des octets.** La sauvegarde est un tableau d'octets rangé sous un nom et pour un utilisateur ; l'interface du système de sauvegarde sait : tester l'existence, lister les noms, sauver, charger, supprimer, en versions bloquantes et asynchrones avec rappels. Une version de base écrit un fichier par emplacement dans le dossier de données du joueur ; une plateforme peut fournir son propre système (consoles, nuage).
- **Format.** Le jeu sérialise un objet de sauvegarde dans un tampon, précédé d'un en-tête de version : étiquette de type de fichier, version du format, version du paquet et du moteur qui a écrit, versions personnalisées de chaque système, nom de la classe de sauvegarde. Le commentaire du code dit que cet en-tête sert au moteur et que le jeu doit porter sa **propre** version dans l'objet. La migration d'une ancienne sauvegarde est donc l'affaire du jeu.
- **Écriture non atomique.** Le chemin lu écrit directement dans le fichier de l'emplacement par un écrivain de fichier standard, sans fichier temporaire ni renommage (aucun n'apparaît dans les fonctions lues ; le comportement de l'écrivain de plus bas niveau n'a pas été lu [à vérifier]). Un arrêt pendant l'écriture peut laisser une sauvegarde tronquée (SCR-F15).
- **Asynchronisme.** Les versions asynchrones passent par des tâches et des rappels ; la version bloquante du chemin de base reste appelable depuis le thread de jeu.
- **Emplacement sur Mac.** Dans le dossier de données de l'utilisateur, voir `jeu-livre`, section 7 (nom de société figé dans le chemin).

### 17.3 Défauts et exigences ajoutés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `SCR-F15` | La sauvegarde de partie est écrite en place, sans fichier temporaire ni renommage | L'écrivain de fichier standard est ouvert sur le fichier de l'emplacement | Une panne ou un arrêt en cours d'écriture détruit la partie précédente | D13 | haute |
| `SCR-F16` | Le format ne porte pas de migration : seule la version du moteur et de ses systèmes est enregistrée ; celle du jeu est l'affaire du jeu | Commentaire du code : le jeu met sa propre version dans l'objet | Chaque jeu réinvente la compatibilité de ses sauvegardes | hors liste | moyenne |
| `SCR-F17` | Les entrées avancées sont un système de plus à apprendre et à relier à la main (action, contexte, modificateurs, déclencheurs, abonnements) | Assemblage de nombreux objets de données | Mise en place longue pour un contrôleur simple ; erreurs silencieuses d'un contexte oublié | hors liste | basse |

- **EX-23** Une sauvegarde de partie s'écrit de façon à ne jamais détruire la précédente en cas d'arrêt, et se fait en arrière-plan sans bloquer une image.
- **EX-24** Le format de sauvegarde porte une version du jeu et un chemin de migration déclaré.
- **EX-25** Les entrées se décrivent par actions nommées, avec des contextes empilés par priorité, une valeur typée, et des états lisibles (démarré, en cours, terminé, annulé), sans que le jeu ne lise jamais une touche.
- **EX-26** Un joueur peut remapper chaque action, et le choix survit à une mise à jour du jeu.
- **Q-13** Les entrées de jeu et le remappage forment-ils un seul module ou deux ?
- **Q-14** La sauvegarde s'étend-elle d'office à tous les composants marqués, ou le jeu choisit-il ce qu'il sauve ?

