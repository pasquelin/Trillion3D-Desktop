# Spec — RHI (couche d'abstraction GPU)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | RHI, RHICore, MetalRHI (prioritaire), D3D12RHI et VulkanRHI (survol ciblé) |
| **Design associé** | `docs/design/rhi.md` |

## 1. Périmètre

Cette spec couvre la couche qui sépare le renderer du GPU : surface d'API (ressources, vues, états, pipelines, requêtes, copies, dispatch), modèle d'enregistrement et de traduction des commandes, durée de vie des ressources, états de ressources et transitions, liaison des ressources aux shaders, files GPU multiples, lectures GPU vers CPU, diagnostic de crash et validation. Metal est lu en profondeur ; D3D12 et Vulkan le sont en survol, sur les files, les barrières et le bindless.

Renvois vers d'autres specs : le render graph (RDG) et le thread de rendu relèvent de `render-graph` ; compilation des shaders, permutations et caches de pipelines relèvent de `shaders-et-pipelines` ; présentation, latence et rythme des frames relèvent de `presentation-et-latence`. Ce qui touche à ces sujets n'est ici qu'une interface vue du côté RHI.

Hors périmètre de lecture : OpenGL, Direct3D 11, consoles, mobiles, XR, multi-GPU, ray tracing, mesh shaders, work graphs, « shader bundles ».

## 2. Rôle du système

Le RHI offre au renderer un vocabulaire GPU unique et masque trois API natives très différentes. Ses responsabilités :

- créer et détruire des ressources (textures, tampons, vues, échantillonneurs, tampons uniformes) ;
- enregistrer des commandes de rendu, de calcul et de copie dans des listes, sur n'importe quel thread ;
- faire traduire ces listes en commandes natives, éventuellement en parallèle et hors du thread de rendu ;
- soumettre le travail traduit aux files GPU, dans l'ordre voulu ;
- suivre la durée de vie des ressources et ne les libérer qu'une fois le GPU passé ;
- exprimer les changements d'état de ressources (barrières) de façon portable ;
- lier textures, tampons et échantillonneurs aux shaders ;
- permettre les lectures GPU vers CPU et les synchronisations par fences ;
- exposer des capacités par un tableau global que le renderer consulte ;
- aider au diagnostic : fil d'Ariane GPU, journalisation d'erreurs, couche de validation optionnelle.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| RHI (Rendering Hardware Interface) | Couche d'abstraction GPU | Module Runtime du même nom |
| Liste de commandes immédiate | Liste unique rattachée au thread de rendu | Nom trompeur : rien n'est exécuté immédiatement hors mode de contournement |
| Liste de commandes parallèle | Liste privée à une tâche d'enregistrement | Soumise ensuite dans l'ordre à la liste immédiate |
| Contexte | Objet natif qui reçoit les commandes traduites | Un par file logique (graphique, calcul asynchrone) et par chaîne de traduction |
| Thread RHI | Thread (ou tâches) qui rejoue les commandes dans les contextes | Peut être absent, dédié, ou remplacé par des tâches |
| Traduction parallèle | Rejeu de plusieurs listes en parallèle dans des contextes distincts | Désactivable ; activée par défaut quand le backend la déclare |
| Haut / bas de pipe | Côté enregistrement / côté exécution d'une commande | Certaines opérations ont deux variantes |
| Transition | Changement d'état d'accès d'une ressource | Peut être scindée en début et fin |
| Pipeline (file) | Graphique ou calcul asynchrone | Deux valeurs seulement exposées |
| Fence GPU | Point de synchronisation GPU vers CPU | Sert aux lectures différées |
| Bindless | Accès aux ressources par index dans une table globale | Activé par configuration, capacité dépendante du backend |
| Fil d'Ariane (breadcrumbs) | Marqueurs imbriqués de progression CPU et GPU | Sert au profilage et au diagnostic de crash |
| DRED | Mécanisme D3D12 de diagnostic de crash GPU | Nom public Microsoft |

## 4. Flux de bout en bout

### 4.1 Une frame de rendu sur Metal, du thread de rendu au GPU

1. Le renderer (voir `render-graph`) enregistre ses passes. Le thread de rendu écrit dans la liste immédiate ; des tâches de worker écrivent dans des listes parallèles. Chaque commande est un petit objet polymorphe écrit dans une arène propre à la liste et chaîné au précédent ; les tableaux d'arguments sont recopiés dans la même arène. Rien n'est envoyé au GPU à ce stade.
2. Certaines opérations ne se mettent pas simplement en file : création de ressources, verrouillage d'un tampon, mise à jour d'un descripteur bindless, changement de cible d'un emplacement de flux de sommets. Elles agissent immédiatement côté enregistrement, puis posent éventuellement un point de rendez-vous avec le thread RHI (voir CL-3).
3. Une liste parallèle se termine par un appel de fin d'enregistrement. Elle porte des prérequis de dispatch (compilation de pipeline asynchrone, tâches d'enregistrement) : elle n'est dispatchée qu'une fois ceux-ci terminés.
4. À la soumission, le contenu de la liste immédiate est déplacé dans une nouvelle liste, puis la liste immédiate est remise à zéro. Les listes attachées sont aplaties en une séquence ordonnée.
5. Une chaîne de tâches « dispatch », strictement ordonnée, attend la fin de chaque liste et la répartit : liste non parallélisable (immédiate, ou liste ayant posé un verrou de ressource) vers le thread RHI ; listes parallélisables vers des tâches haute priorité. Des listes consécutives sont regroupées dans une même tâche de traduction tant qu'elles restent sous un seuil par défaut de 256 commandes.
6. La traduction rejoue chaque commande dans un contexte. Sur Metal : un buffer de commandes est ouvert à la demande ; les encodeurs (rendu, calcul, copie) s'ouvrent et se ferment selon le type de commande ; une passe de rendu parallèle utilise l'encodeur parallèle natif et un contexte par sous-liste.
7. Une fois la chaîne de traduction terminée, ses contextes sont « finalisés » en listes natives, chacune enveloppée dans une charge utile (command buffers, synchros à attendre, synchros à signaler, requêtes).
8. La soumission remet les charges utiles à une file d'attente. Par défaut sur Metal, un thread de soumission dédié (priorité maximale) les traite : il résout les attentes de synchro, encode les attentes et signaux d'événements entre files, valide les buffers de commandes vers la file Metal.
9. Un thread d'interruption dédié surveille la complétion : il lit l'état de chaque command buffer, détecte les erreurs, résout les requêtes d'occlusion et de temps, signale les points de synchro côté CPU, puis détruit la charge utile. Il se réveille sur un handler de complétion ou, sinon, toutes les millisecondes.
10. En fin de frame, un drapeau de soumission déclenche le nettoyage des ressources à détruire et le traitement de la file de suppression propre au backend, puis un hook de fin de frame (compteur de frame, fermeture du chronométrage GPU). La suppression physique est chaînée sur une tâche « fin de pipe » qui n'a lieu qu'après la complétion du travail GPU déjà soumis.

La liste immédiate peut être attendue : un appel peut bloquer le thread de rendu jusqu'à la fin de tout le pipeline RHI (voir CL-4).

### 4.2 Chemin « rien ne change »

Le RHI n'a pas de notion de scène ni de cache de frame : il rejoue ce qu'on lui envoie. Une frame vide produit tout de même un cycle de soumission complet (dispatch, charge utile de fin de frame, mise à jour des chronométrages, passage du thread d'interruption). Voir RHI-F9.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Création de ressources et de vues (via une liste de commandes) | Renderer, streaming, RDG | par frame, par ressource | Créations réalisées côté enregistrement ; retour immédiat d'une référence comptée |
| entrée | Commandes de rendu, calcul, copie, clear, requêtes | Renderer | par draw / dispatch | Un appel par draw ; variantes indirectes et multi-indirectes optionnelles selon backend |
| entrée | Transitions (début, fin, immédiates), accès suivis manuels | RDG, code manuel | par passe | Voir §6 et section états |
| entrée | Liaison de paramètres de shaders, tampons uniformes statiques | Renderer | par draw | Paramètres groupés en lot par appel de liaison |
| entrée | Soumission avec drapeaux (vers le GPU, suppression, fin de frame, vidange du thread RHI) | Thread de rendu | par frame et en cas de vidange | Voir §6 |
| entrée | Demandes de copie vers tampon de lecture, attente d'une fence | Renderer, outils | variable | Voir §6 |
| sortie | Références comptées vers ressources | Tous | par création | Libération différée |
| sortie | Capacités globales (tableau de drapeaux et de limites) | Renderer | init, puis lecture continue | Contient aussi des drapeaux de contournement entre backends |
| sortie | Résultats de requêtes (occlusion, temps), événements de fence | Renderer, profileur | par frame | Lecture à retard ou bloquante |
| sortie | Messages de diagnostic, fil d'Ariane, échec GPU | Journal, outils | rare | Voir §9 |

Contrat attendu par le renderer : pas de rendu hors ordre sur une même liste ; création de ressource sans attente du GPU ; destruction de ressource sûre malgré le GPU en vol ; barrières exprimables avec précision (sous-ressource, files).

## 6. Modèle d'exécution

**Threads.** Trois configurations existent pour le thread RHI : absent (tout sur le thread de rendu), thread dédié, ou tâches. Sur Metal, un thread RHI est déclaré quand le niveau de fonctionnalité est le plus élevé ; la traduction parallèle est active par défaut sur Mac et désactivée sur mobile. Sur D3D12, thread RHI, tâches RHI et traduction parallèle sont déclarés par le backend. Sur Vulkan, la valeur par défaut est « plusieurs threads RHI », sous réserve du support du périphérique. Hors RHI, deux threads propres au backend Metal (soumission, interruption), de même présents sur D3D12 et Vulkan.

**Propriété des données.** Une liste de commandes appartient à son enregistreur ; elle est ensuite déplacée à la chaîne de soumission. Un contexte n'appartient qu'à une chaîne de traduction à la fois et revient à un pool après finalisation. Les ressources sont partagées entre threads par comptage atomique.

**Ordre.** La chaîne de dispatch est mono-thread et ordonnée ; la traduction peut être parallèle mais la soumission aux files respecte l'ordre d'enregistrement : les listes finalisées sont poussées dans une file d'attente, la soumission s'arrête sur la première chaîne non terminée et reprend à sa fin. Par défaut, chaque chaîne finalisée est remise au backend dès que possible plutôt que groupée en fin de soumission.

**Contournement.** Un mode de débogage exécute chaque commande à l'enregistrement. Il force une soumission complète et une attente.

**Points de rendez-vous avec le thread RHI.** Un « verrou de ressource » (fence posée par les opérations qui modifient un état partagé) rend une liste non parallélisable. Le thread de rendu peut aussi figer le thread RHI le temps d'une section critique, par un compteur atomique et un verrou.

**Soumission, vidange, drapeaux.** Les drapeaux de soumission disent : soumettre au GPU ; traiter la file de suppression ; vidanger entièrement le pipeline RHI (avec boucle jusqu'à file de suppression vide) ; marquer la fin de frame ; déclencher un profil sur la frame suivante. Une soumission sans drapeau de vidange et en mode parallèle ne bloque pas.

**Files GPU et calcul asynchrone.** L'abstraction n'expose que deux pipelines : graphique et calcul asynchrone. Elles sont toutes deux activées seulement si le backend déclare un calcul asynchrone efficace. Sur D3D12, cette capacité est décidée selon le fournisseur et le matériel (AMD, certains Intel, NVIDIA récents), avec arguments de ligne de commande pour forcer ou interdire ; D3D12 a trois files natives (directe, copie, calcul). Vulkan a trois files (graphique, calcul asynchrone, transfert). **Metal n'a qu'une file** : le calcul asynchrone n'est pas exposé et la traduction d'une transition entre pipelines différents est refusée. La synchronisation entre files passe par des événements natifs numérotés, avec valeur monotone par file ; les charges utiles dont l'attente n'est pas résolue restent en file jusqu'à ce que la valeur soit connue.

**Transitions.** L'API est « début / fin » : début après la dernière utilisation, fin avant la première utilisation suivante, ce qui permet de scinder la barrière. Les accès sont des combinaisons de bits (lecture seule, écriture seule, lecture-écriture, structures d'accélération, rejeté), avec masques de combinaisons légales. L'état précédent peut être « inconnu », ce qui force une invalidation complète. Les sous-ressources sont adressables (niveau, tranche, plan). Deux fonctions du renderer existent : le render graph émet des transitions précises (il est la source normale, voir D8) ; et du code manuel peut en émettre. Le RHI garde en plus un « accès suivi » par ressource, que l'appelant doit mettre à jour manuellement quand il contourne les transitions. Cette mise à jour impose un rendez-vous avec le thread RHI.

Pour les opérations de copie hors render graph, D3D12 et Vulkan exigent des transitions implicites ajoutées par le haut niveau (drapeau global « a besoin de transitions supplémentaires »). Metal ne l'exige pas. Les transitions « fin » sur Metal ne produisent qu'au plus une barrière mémoire de calcul unique sur l'encodeur courant (si un UAV est concerné) plus des fences entre encodeurs ; le « début » ne fait rien. Metal ne distingue donc pas les états de lecture entre eux. Conséquence : du code correct sur Metal peut être faux sur D3D12 ou Vulkan (voir RHI-F2).

**Liaison aux shaders.**
- Modèle classique : les paramètres d'un shader sont regroupés dans un lot (valeurs constantes, ressources, ressources bindless) et appliqués en un appel. Les tampons uniformes « statiques » se lient à des emplacements globaux nommés, une fois pour toute une série de draws. Trois niveaux d'usage de tampon uniforme existent : un seul draw, une frame, plusieurs frames.
- Bindless : la configuration est graduée (désactivé, ray tracing seul, minimal, complet). Sur Metal, le support exige un GPU de la famille Apple7 et macOS 15 ; les shaders SM6 exigent la famille Apple8 (M2 et suivants). Les shaders passent par un convertisseur dont la table de descripteurs est un tas géré par le RHI : 768 × 1024 descripteurs de ressources et 4 096 échantillonneurs par défaut (valeurs fixées au démarrage). Les écritures de descripteurs sont soit immédiates (avant l'initialisation), soit mises en file par contexte et appliquées par un dispatch de calcul qui écrit dans la table côté GPU, suivi d'une barrière mémoire. La libération d'un descripteur est différée. Metal impose en outre de déclarer la résidence des ressources par encodeur (utiliser des tas entiers ou des ressources individuelles) ; un cache de résidence existe, mais son propre commentaire le dit défectueux. D3D12 active le bindless au-dessus d'un certain niveau de fonctionnalité et propose les plages de descripteurs. Vulkan utilise par défaut l'extension de tampon de descripteurs et une extension de tas en option.
- Modèle de layout : un « layout de binding » partagé (jusqu'à huit tampons uniformes, drapeaux bindless ressources / échantillonneurs, constantes racine) sert à la génération de shaders et à la liaison.

**Lectures GPU vers CPU.** Deux familles. (a) Asynchrone : copie vers un tampon ou une texture de lecture (« staging »), fence GPU, sondage jusqu'à complétion, puis verrouillage. Une demande de lecture porte une fence ; elle n'impose pas de vidange du thread RHI. (b) Synchrone : lecture directe de pixels d'une texture, qui vidange le pipeline RHI. Sur Metal, la lecture directe copie vers une texture temporaire visible du CPU, dans une commande en file, puis attend. Les fences Metal reposent sur un événement partagé ou un point de synchro ; l'attente a un délai de grâce fixe puis retombe sur l'attente du point de synchro. Verrouiller un tampon de lecture Metal dont la fence n'est pas encore signalée déclenche une soumission suivie d'une attente de **l'inactivité complète du GPU**, puis l'attente de la fence : c'est le cas bloquant le plus coûteux. Le verrouillage lui-même rend un pointeur direct sur une mémoire partagée. Les requêtes d'occlusion et de temps se lisent avec ou sans attente ; l'attente se fait sur un point de synchro CPU signalé par le thread d'interruption (qui est parfois le thread appelant lui-même s'il n'y a pas de thread d'interruption). Sur Vulkan, la même attente globale existe (une charge par file avec point de synchro CPU).

**Transient et aliasing.** L'interface d'allocateur transitoire (acquisition avec chevauchements, libération par fences) existe ; sa fabrique renvoie par défaut « aucun allocateur ». D3D12 et Vulkan en fournissent un ; Metal n'en fournit aucun (lu : aucune référence dans ce backend). Sur Metal, le renderer retombe donc sur des ressources ordinaires.

**Pipelines natifs.** Sur Metal, un pipeline graphique est créé de façon synchrone sur le thread qui demande la création, par l'API native, avec reflets optionnels en validation. Le pipeline compilé est conservé pour la vie du programme par défaut (au prix de mémoire). Pour le bindless, une fonction d'entrée de sommets est synthétisée à la création à partir du reflet du shader et de la déclaration de sommets, puis liée au pipeline. Les pipelines à shaders de maillage (avec ou sans amplification) sont pris en charge ; l'archive binaire de pipelines n'est pas utilisée pour eux. Une archive binaire disque de pipelines existe, avec quatre modes choisis en ligne de commande (ignorer, recréer, compléter, utiliser) et une commande de console qui la sérialise. Le pipeline de calcul, lui, est créé paresseusement au premier usage du shader de calcul, sous verrou, sur le thread qui traduit la commande ; un échec de création est fatal. Le moteur journalise lui-même les pipelines créés après les premières frames comme « à saccade ». Le préchauffage de pipelines (precaching) est déclaré supporté sur Metal ; il vit dans la spec `shaders-et-pipelines`. D3D12 déclare aussi un cache de fichier de pipelines.

**Command buffers et encodeurs Metal.** Chaque contexte ouvre un command buffer à la première commande qui en a besoin et le garde ouvert jusqu'à la finalisation, une attente ou signal de synchro, ou une présentation. Les command buffers sont créés avec des références non retenues par défaut sur Mac : la sécurité de durée de vie repose donc entièrement sur le report des suppressions (voir RHI-F16). L'option d'état d'exécution par encodeur n'est activée que hors builds finaux, ou si le diagnostic de crash est demandé. Un seul encodeur est actif à la fois par contexte : changer de type (rendu, calcul, copie) ferme l'encodeur courant, produit une fence native et la fait attendre par l'encodeur suivant ; l'ordre entre encodeurs repose donc sur une fence par transition d'encodeur. Les passes de rendu parallèles utilisent l'encodeur parallèle natif, avec des contextes enfants sans command buffer propre ; le parent attend la traduction des enfants et les enfants attendent le début du parent. Chaque attente ou signal inter-file ajoute un command buffer dédié, créé puis supprimé de façon différée.

**Liaison classique sur Metal (sans bindless).** Les textures, échantillonneurs et tampons se lient à des emplacements numérotés de l'encodeur, avec des maxima par type vérifiés. Les petits blocs de constantes sont copiés directement dans l'encodeur sous un seuil de taille (de l'ordre de deux alignements sur Mac) ; au-delà, un tampon temporaire est alloué. Les tampons d'arguments natifs n'apparaissent que comme masques de mutabilité sur les pipelines et pour le ray tracing ; aucun gabarit d'argument buffer général n'a été lu. Un cache d'état par contexte évite de relier ce qui n'a pas changé. Les UAV ne sont acceptés que pour les stages pixel et calcul.

**Liaison bindless sur Metal.** Chaque ressource liée est à la fois rendue résidente (par tas entier ou par ressource, à chaque encodeur) et référencée par un index de descripteur écrit dans la table. La texture de présentation obtient un descripteur alloué au moment où le drawable est attaché, libéré de façon différée. La table est liée à des points d'accroche fixes de l'encodeur pour les ressources et pour les échantillonneurs. Le bindless Metal passe par le convertisseur de shaders d'Apple ; ce convertisseur est une dépendance de build ajoutée au backend et ses définitions de compilation l'activent sur Mac.

**D3D12 : files, soumission, synchronisation.** Trois files natives (directe, copie, calcul). Même architecture de charges utiles que Metal, avec threads de soumission et d'interruption. Les attentes inter-files passent par des fences natives à valeurs ; une charge dont l'attente n'est pas résolue ou dont une fence « manuelle » n'est pas encore signalée côté CPU reste en file pour éviter l'inversion d'ordre de soumission. La soumission regroupe des listes natives par file en lots, avec un plafond optionnel du nombre de listes ou de commandes par appel. La présentation est exécutée sur le thread de soumission (et non attachée à une liste). La résolution des requêtes est insérée par une liste dédiée avant tout signal visible du CPU. La résidence mémoire est gérée par ensembles de résidence attachés à chaque liste. En cas de perte du périphérique, le thread d'interruption résout les fils d'Ariane de toutes les charges en vol, enregistre la raison de retrait dans le contexte de crash, puis termine le processus.

**D3D12 : barrières.** Deux implémentations coexistent : barrières classiques (par états, avec suivi par ressource) et barrières améliorées (par synchronisation, accès et disposition). Le choix est un réglage en lecture seule au démarrage ; la valeur par défaut est les barrières classiques, parce que les barrières améliorées ont un « trou » d'API (pas de disposition valide pour des lectures simultanées sur deux files avec des accès spécifiques au graphique) que le backend contourne par un bricolage non garanti sur tous les pilotes (constat tiré des commentaires du source). Les barrières sont accumulées par contexte dans un lot, vidées dans la liste native à des points précis. Entre files, le « début » d'une transition signale un point de synchro sur la file source et la « fin » l'attend sur la file destination. Une ressource peut être forcée à état unique (jamais suivie) ou à états multiples.

**D3D12 : bindless.** Le bindless exige un niveau de fonctionnalité supérieur au plus bas. Un tas « maître » côté CPU (un million de descripteurs par défaut, 2 048 échantillonneurs) est la référence ; des copies côté GPU sont fabriquées à la demande. Toute mise à jour d'un descripteur force la création d'une nouvelle copie GPU, parce que le GPU ne peut pas modifier un tas en cours d'usage ; seuls les indices mis à jour sont recopiés. Les tas actifs sont mis en pool selon une fenêtre glissante du maximum utilisé plus quatre, libérés après une latence de six cents cycles (en configuration ray tracing seul : tous libérés en cas d'inutilisation). Une mise à jour de descripteur rend la liste concernée non parallélisable à la traduction (affirmé par le code). Un tas en ligne de 500 000 descripteurs par blocs de 2 000 sert la liaison classique.

**Vulkan : files, soumission, synchronisation.** Trois files (graphique, calcul asynchrone, transfert), mais **calcul asynchrone et file de transfert sont désactivés par défaut** et activables par réglage. Les sémaphores à timeline sont utilisés par défaut si disponibles. La propriété d'une image entre familles de files passe par des transferts de propriété par défaut (le mode « concurrent » est une option). Même architecture de charges utiles avec threads de soumission et d'interruption. Un appel « attendre l'inactivité du GPU » crée une charge par file avec un point de synchro CPU et attend chacun. Un mode de débogage attend le GPU après chaque soumission. Le nombre de threads RHI est un réglage : 0, 1, ou plusieurs (valeur par défaut). Un réglage pour les appareils à une seule file réduit le nombre de soumissions.

**Vulkan : barrières.** Les transitions de l'API publique sont crues (pas de suivi) sauf si l'état précédent est « inconnu », auquel cas un suivi interne des dispositions d'image intervient. Les barrières tampon et image sans changement de disposition sont fondues en une barrière mémoire globale par défaut. Les barrières scindées par événements de synchronisation (Synchronization2) sont actives par défaut ; un chemin legacy sans cette extension reste présent. Les transitions supplémentaires pour les copies hors render graph sont demandées par un drapeau global.

**Vulkan : bindless.** Le bindless exige le support du périphérique et la déclaration de la plateforme de shaders. Deux extensions sont possibles : tampon de descripteurs (défaut) ou tas de descripteurs (option, lecture seule). Les types de descripteurs sont mappés un à un. Les écritures utilisent les tailles de descripteurs du pilote, avec une variante robuste. En dehors du bindless, la liaison classique utilise des ensembles de pools de descripteurs rattachés à chaque charge et libérés à sa complétion.

**Vulkan : présentation.** Par défaut, l'acquisition de l'image de la chaîne d'échange est retardée juste avant la présentation : le rendu se fait dans une image intermédiaire qui est ensuite copiée vers l'image de la chaîne. Cela retire du chemin critique l'attente d'acquisition qui est, sur Metal, bloquante.

**Acquisition du drawable Metal, thread et blocage.** Le drawable est acquis à la première utilisation d'une ressource de présentation pendant la traduction d'une passe de rendu, donc sur le thread qui traduit (thread RHI ou tâche de traduction parallèle), sous le verrou de la surface puis du viewport. L'appel natif bloque jusqu'à disponibilité d'un drawable ; si aucun n'est disponible (fenêtre occultée, taille nulle, texture nulle), le rendu bascule vers une texture de substitution transitoire et un avertissement est journalisé. Une fonction de lecture non bloquante est disponible sur Mac (désactivée par défaut) pour sauter la frame. Quatre accesseurs distincts (RHI, renderer, jeu, lien d'affichage) existent pour lire l'image courante. La présentation est ajoutée au dernier command buffer du contexte.

**Suppression différée.** Sur Metal, la suppression physique d'une ressource est une entrée dans un tableau sous verrou, vidé par une tâche « fin de pipe » chaînée à la complétion du travail GPU déjà soumis. Un réglage de debug permet de retarder de N frames ; un autre « purge » le contenu à la suppression, pour rendre les erreurs de durée de vie reproductibles (il est actif par défaut dans le source malgré un commentaire disant l'inverse).

**Couche de validation.** Elle enveloppe le backend (décorateur) et n'est disponible que dans les builds de débogage et de développement, activée par argument de ligne de commande. Chaque appel de contexte est enregistré en une suite d'opérations de suivi (transitions, assertions d'état requis avant un draw ou dispatch, chevauchements d'UAV autorisés, accès suivis). Ces opérations sont rejouées à la soumission, dans l'ordre des files, avec un état par sous-ressource, et en respectant les fences entre files. Elle vérifie aussi la durée de vie des tampons uniformes (par frame), les verrouillages, la légalité de certains tampons de copie et la validité des pipelines. Les échecs sont dédupliqués par empreinte, avec arrêt dans le débogueur par défaut et journalisation ciblée d'une ressource par nom en ligne de commande. Elle ne s'applique pas aux listes d'upload.

## 7. Mémoire

- Chaque liste de commandes alloue dans une arène à pointeur qui avance, libérée en bloc ; les commandes sont des objets polymorphes avec destructeur appelé à l'exécution ; les tableaux d'arguments (lots de paramètres, transitions) sont recopiés dans cette arène.
- Le comptage de références des ressources est atomique, avec deux bits d'état (marqué à supprimer, en suppression). Les ressources dont le compteur tombe à zéro entrent dans une de deux files multi-producteurs (ordinaire, ou avec extension de durée de vie) ; la suppression physique est réalisée par la soumission.
- Les charges utiles de soumission, les listes finalisées, les tableaux de charges, et les objets natifs « à supprimer plus tard » sont des allocations tas par soumission ou par objet. La file de suppression Metal est un tableau d'une variante d'objets natifs sous verrou ; les suppressions de type « fonction à exécuter » allouent un objet fonction sur le tas.
- Contextes et allocateurs de listes natives sont réutilisés par des pools.
- Tampons uniformes temporaires, descripteurs bindless : allocateur linéaire par device ; tas de descripteurs et tampons temporaires créés à chaque vidange de mises à jour bindless.
- Mémoire Metal : les tampons sont sous-alloués par seaux (pool avec tailles bornées) dans des tas ; les textures sont des objets natifs individuels, les tas de textures étant une option activée par ligne de commande. Le suivi de hazards natif est « suivi » si les tas sont supportés, « non suivi » sinon ; les tampons du pool sont créés non suivis dans l'allocateur de pool. Un allocateur linéaire par device sert les tampons uniformes temporaires et les transferts d'upload, sous verrou, avec une taille par défaut d'entrée (10 Mo transfert, 256 Ko uniforme) et un plafond cible (50 Mo chacun sur Mac, 2 à 5 Mo sur mobile), nettoyés à chaque fin de frame avec remise en pool différée. Chaque sous-allocation est elle-même un petit objet alloué sur le tas. Un tas de descripteurs bindless est un tampon unique de la taille maximale.
- D3D12 : tas bindless CPU maître, plus copies GPU en pool (voir §6) ; ensembles de résidence par liste ; allocateurs de listes natives réutilisés par pool. Vulkan : ensembles de pools de descripteurs par charge, blocs temporaires de 4 Mo par contexte (par défaut) pour tampons uniformes à usage unique et copies.

## 8. Invariants

- **INV-1.** Les commandes d'une même liste s'exécutent dans l'ordre d'enregistrement ; les listes s'exécutent dans l'ordre de soumission.
- **INV-2.** Une ressource n'est détruite physiquement qu'après la complétion GPU de tout le travail soumis qui a pu la référencer.
- **INV-3.** Un contexte natif n'est utilisé que par un thread à la fois.
- **INV-4.** Un début de transition est suivi d'une seule fin, sur chaque pipeline concerné ; un doublon est détecté.
- **INV-5.** Un tampon ne peut être verrouillé que côté enregistrement, jamais pendant l'exécution.
- **INV-6.** Une transition d'un ensemble de pipelines vers un autre doit être demandée explicitement ; les ressources commencent leur vie sur le pipeline graphique.
- **INV-7.** La soumission rend la main au backend dans l'ordre d'enregistrement même si la traduction est désordonnée.
- **INV-8.** Les listes parallèles ne sont pas utilisables après leur appel de fin d'enregistrement.
- **INV-9.** Sur Metal, un seul encodeur est actif à la fois dans un contexte ; passer du rendu à la copie ou au calcul ferme l'encodeur courant.

## 9. Cas limites et pièges

- **CL-1. Metal n'a qu'une file.** Aucun calcul asynchrone réel ; tout code qui suppose deux files doit retomber sur une. Les transitions entre pipelines sont refusées par le backend.
- **CL-2. Listes non parallélisables.** La liste immédiate, une liste ayant posé un verrou de ressource, ou une liste utilisant certains lots de shaders restent sur un seul thread de traduction ; une liste parallèle regroupée avec une liste mono-thread retombe sur le thread RHI.
- **CL-3. Rendez-vous avec le thread RHI.** Mise à jour d'un descripteur bindless, mise à jour d'un accès suivi, changement de cible d'un flux de sommets, verrou de ressource : chacun pose une fence qui rattache le thread de rendu au thread RHI et rend la liste mono-thread.
- **CL-4. Attentes qui bloquent le thread de rendu.** Lecture directe de pixels (vidange complète du pipeline) ; attente d'un résultat de requête quand demandée ; attente d'une fence GPU ; vidange explicite à la soumission ; acquisition du drawable Metal (bloque jusqu'à disponibilité, identifiée comme « attente de la présentation » dans les statistiques d'inactivité) ; attente d'un lot de tâches d'enregistrement.
- **CL-5. Drawable Metal.** Il est acquis paresseusement, sous le verrou du viewport, la première fois que la texture de présentation est requise ; il est libéré et réacquis si la taille ne concorde plus. Un mode non bloquant (saute la frame quand aucun drawable n'est disponible) existe sur Mac, désactivé par défaut. Il est acquis par le thread qui traduit la première passe utilisant la surface (thread RHI ou tâche de traduction), qui reste bloqué dans l'appel natif ; si aucun drawable n'est obtenu, le rendu de la frame se fait dans une texture de substitution avec avertissement. Vulkan évite ce blocage par défaut en acquérant l'image juste avant la présentation et en rendant dans une image intermédiaire. La présentation attache la demande au dernier command buffer, avec option de durée minimale de présentation et synchro verticale. Détail dans `presentation-et-latence`.
- **CL-6. Deux modes de suppression.** Une ressource peut demander une extension de durée de vie pour qu'un code retarde sa suppression ; sans extension, la suppression suit la soumission suivante.
- **CL-7. Erreurs GPU sur Metal.** Détectées à retard, sur le thread d'interruption, en lisant l'état des command buffers ; les erreurs connues (interne, délai dépassé, faute de page, accès révoqué, mémoire, ressource invalide) sont classées et terminent le processus hors mobile ; des informations par encodeur et des signets de débogage sont journalisés. Pas de reprise.
- **CL-8. Mise à jour de descripteurs pendant le rendu.** Les écritures sont reportées au prochain dispatch de calcul émis dans la file ; un shader qui lit un descripteur écrit dans la même passe voit l'ancienne valeur.
- **CL-9. Fences Metal.** L'attente d'un événement partagé a un délai fixe de un million d'unités de l'API native (des millisecondes, soit environ mille secondes d'après la documentation publique de Metal), puis retombe sur l'attente du point de synchro : une fence jamais signalée bloque très longtemps avant tout message.
- **CL-12. Pipeline de calcul Metal paresseux.** Son premier usage compile sur le thread qui traduit, sous verrou ; un échec est fatal. Un pipeline graphique Metal, lui, est compilé à sa création ; un échec est renvoyé à l'appelant.
- **CL-13. Verrou de lecture et inactivité du GPU.** Verrouiller un tampon de lecture avant la signalisation de sa fence bloque jusqu'à ce que tout le GPU soit inactif (voir §6).
- **CL-14. Références non retenues.** Sur Mac, les command buffers ne retiennent pas leurs ressources par défaut : toute suppression avancée par rapport à la complétion GPU produit un accès invalide, signalé seulement par une erreur de command buffer à retard.
- **CL-15. Tas bindless D3D12.** Une mise à jour d'un seul descripteur oblige la liste suivante à utiliser une nouvelle copie GPU du tas ; beaucoup de mises à jour par frame multiplient les copies et les tas actifs.
- **CL-16. Choix de barrières D3D12.** Les barrières améliorées ne sont pas le défaut : le choix change le comportement des états de ressources, notamment avec deux files.
- **CL-17. Files Vulkan.** Avec les valeurs par défaut, Vulkan se comporte comme Metal : une seule file effective, sans calcul asynchrone ni transfert.
- **CL-10. Combinaisons d'accès.** Les accès en lecture exclusive ne peuvent pas être combinés à des écritures ; la combinaison de profondeur en lecture avec une écriture de profondeur est permise.
- **CL-11. Fil d'Ariane.** Selon les options de compilation, les marqueurs CPU et GPU sont complets, minimaux, ou absents ; les marqueurs GPU peuvent produire des attentes ou des commandes de profilage dans le flux.

## 10. Coûts observés

Constats de lecture, aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Une allocation d'arène et un appel virtuel par commande ; destructeur par commande à l'exécution | allocation · indirection | par commande | nombre de commandes |
| Recopie des tableaux d'arguments dans l'arène | travail inutile | par appel avec tableau | taille des lots |
| Chaîne dispatch / traduction / soumission, avec tâches et graph events | thread · allocation | par liste, par soumission | nombre de listes, de chaînes |
| Thread de soumission et thread d'interruption Metal | thread | permanent | un par device |
| Réveil du thread d'interruption chaque milliseconde | travail inutile | même frame vide | durée |
| Charges utiles, listes finalisées et tableaux alloués sur le tas par soumission | allocation | par soumission | nombre de soumissions |
| File de suppression sous verrou | verrou | par suppression | nombre de suppressions |
| Rendez-vous thread RHI (verrous de ressource) | verrou · attente | descripteurs, accès suivis, lectures | fréquence des opérations concernées |
| Déclaration de résidence par encodeur (tas et ressources) | indirection · travail refait | par encodeur et par étage | nombre de ressources liées |
| Mise à jour bindless par dispatch GPU : nouveau tas, allocations temporaires, suppression différée | allocation | par vidange de mises à jour | nombre de mises à jour |
| Lecture directe de pixels : vidange du pipeline puis attente | attente GPU | à l'appel | latence GPU |
| Acquisition du drawable | attente GPU | une fois par frame | cadence d'affichage |
| Barrière unique sur UAV (Metal) | travail inutile potentiel | par transition impliquant un UAV | granularité grossière |
| Fence native par changement d'encodeur Metal | indirection · travail refait | par transition rendu / calcul / copie | nombre de changements d'encodeur |
| Command buffers supplémentaires pour attentes et signaux inter-files Metal | allocation | par synchro | nombre de synchros |
| Allocateur temporaire Metal sous verrou, un objet par sous-allocation | verrou · allocation | par tampon uniforme ou upload | nombre d'allocations |
| Compilation paresseuse du pipeline de calcul Metal | travail inutile · attente | premier usage | nombre de shaders de calcul |
| Création synchrone d'un pipeline graphique Metal | attente CPU | par création | nombre de pipelines |
| Copie GPU du tas bindless D3D12 à chaque série de mises à jour | allocation · travail refait | par frame avec mises à jour | nombre de descripteurs modifiés |
| Rejeu des opérations de validation à la soumission | travail inutile (développement) | par liste | nombre d'appels |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| RHI-F1 | Commandes polymorphes et lambdas recopiées | Chaque commande est un objet à appel virtuel, avec destructeur et recopie des tableaux dans l'arène ; la liste est parcourue puis détruite | Coût CPU par commande, mauvaise localité, travail refait | D4 | moyenne |
| RHI-F2 | États de ressources laissés à l'appelant, comportement divergent selon backend | Le RHI fait confiance aux transitions de l'appelant ; Metal ignore la plupart des distinctions, D3D12 et Vulkan non ; drapeau global qui demande au haut niveau d'ajouter des transitions pour les copies ; accès suivi à maintenir à la main | Code correct sur Metal qui casse sur D3D12 ou Vulkan ; erreurs détectées seulement par la couche de validation facultative | D8 | haute |
| RHI-F3 | Verrous de ressource et rendez-vous avec le thread RHI | Opérations qui mutent un état partagé posent une fence, ce qui rend la liste mono-thread | Pertes de parallélisme de traduction ; attente du thread de rendu | hors liste (couplage de threads) | moyenne |
| RHI-F4 | Lectures bloquantes | Lecture directe de pixels vidange tout le pipeline ; attentes de requêtes ; acquisition du drawable sous verrou | Stalls du thread de rendu proportionnels à la latence GPU | D3 | haute |
| RHI-F5 | Pas de transient natif sur Metal | Interface d'aliasing présente ; D3D12 et Vulkan l'implémentent, Metal non (lu) | Mémoire de rendu non partagée entre passes sur la machine de référence | D8 | moyenne |
| RHI-F6 | Surface pensée par draw | Un appel RHI et une commande par draw ; les variantes indirectes existent, mais la variante multi-indirecte à compte GPU est un point d'extension non implémenté par défaut | Le chemin normal est piloté par le CPU | D7 | moyenne |
| RHI-F7 | Allocations par soumission et par suppression | Charges utiles, listes, tableaux, objets fonction de suppression, tas et tampons temporaires du bindless alloués à chaque fois, sous verrou pour la suppression | Allocations dans la boucle de frame | D4 | moyenne |
| RHI-F8 | Résidence Metal déclarée par encodeur et par ressource | Cache de résidence que le source qualifie de défectueux ; déclarations répétées par encodeur et par étage | Coût CPU par draw lié au nombre de ressources ; risque de ressources non résidentes | D4 | moyenne |
| RHI-F9 | Travail même sans changement | Chaque frame : charge utile de fin de frame, mise à jour des chronométrages, réveil millimétrique du thread d'interruption | Coût non nul sur scène immobile | D16 | basse |
| RHI-F10 | Pipelines natifs créés à la demande (confirmé sur Metal) | Pipeline de calcul Metal compilé au premier usage, sous verrou, sur le thread de traduction, échec fatal ; pipeline graphique compilé de façon synchrone à sa création sur le thread appelant ; le chemin de liaison accepte aussi une description complète en plus d'un objet pré-créé ; les listes attendent la compilation asynchrone comme prérequis de dispatch ; l'archive binaire n'est pas utilisée pour les shaders de maillage ; le moteur journalise lui-même les créations « à saccade » après les premières frames | Saccade à la première utilisation si le préchauffage n'a pas couvert le cas ; le préchauffage atténue mais ne supprime pas | D6 | haute |
| RHI-F11 | Drapeaux de contournement entre backends dans l'API | Drapeaux globaux (transitions supplémentaires, déliaison de shaders, etc.) obligeant le haut niveau à connaître le backend | Abstraction qui fuit ; tests couvrant seulement un backend passent à côté | hors liste | moyenne |
| RHI-F12 | Suppression en trois sauts | Compteur atomique, puis file du RHI, puis file du backend, puis tâche de fin de pipe | Durée de vie difficile à raisonner ; coût de chaque saut ; chaque backend refait sa propre variante | hors liste | moyenne |
| RHI-F13 | Diagnostic de crash inégal | D3D12 et Vulkan ont un tampon de diagnostic persistant et résolvent les fils d'Ariane de toutes les charges en vol avant de terminer ; Metal n'a ni l'un ni l'autre : il lit l'état des command buffers à retard, journalise les informations d'encodeur et des signets, puis termine ; la validation n'existe qu'en builds de débogage et de développement | Crash GPU Metal localisable seulement au niveau de l'encodeur, sans passe ni ressource | hors liste | haute |
| RHI-F14 | États globaux | Tableau de capacités global et singleton du RHI lus de partout | Tests et multi-device difficiles | D1 (esprit) | basse |
| RHI-F15 | Allocateur temporaire Metal sous verrou et à objets | Chaque sous-allocation prend un verrou et crée un petit objet sur le tas ; recherche linéaire des tampons ; nettoyage par fonction différée | Allocations et contention sur le chemin des tampons uniformes et des uploads | D4 | moyenne |
| RHI-F16 | Durée de vie sans filet sur Metal | Command buffers à références non retenues sur Mac ; la sûreté repose sur le seul report de suppression | Une erreur de durée de vie devient une erreur GPU à retard, non attribuable | hors liste | moyenne |
| RHI-F17 | Bindless D3D12 par copies de tas | Toute mise à jour de descripteur force une nouvelle copie GPU du tas et rend la liste non parallélisable | Coût CPU et mémoire proportionnels au nombre de mises à jour par frame | D4 | moyenne |
| RHI-F18 | Calcul asynchrone et transfert désactivés par défaut sur Vulkan, absents sur Metal | Les files multiples ne sont pas le chemin normal | Le gain d'ordonnancement asynchrone (D8) n'existe que sur D3D12 avec détection par fournisseur de GPU | D8 | moyenne |
| RHI-F19 | Barrières améliorées D3D12 non par défaut | Trou d'API contourné par bricolage ; les deux implémentations coexistent | Deux chemins à valider ; états de ressources à deux files fragiles | hors liste | moyenne |
| RHI-F20 | Attente de fence quasi infinie sur Metal | Délai de grâce d'environ mille secondes avant repli sur l'attente de point de synchro | Blocage silencieux si une fence n'est jamais signalée | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Nommer « immédiate » une liste qui n'exécute rien immédiatement : source de confusion avec le mode de contournement.
- Avoir un thread RHI qui reste nécessaire pour des opérations de simple mise à jour (descripteurs, accès suivis).
- Rendre la création de ressources dépendante de la liste de commandes courante.
- Faire dépendre la correction du code des drapeaux d'un backend particulier.
- Soumettre une charge de fin de frame et réveiller des threads de surveillance sans changement.
- Laisser deux couches de listes d'attente de suppression cohabiter, avec des variantes par backend.
- Terminer le processus à la première erreur GPU sans état exploitable, hors Metal sur mobile.
- Un cache de résidence déclaré défectueux par ses propres auteurs.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- Séparation nette entre enregistrement (haut de pipe) et traduction (bas de pipe), qui permet l'enregistrement parallèle et la traduction parallèle.
- Listes de commandes déplaçables et soumises dans l'ordre, avec prérequis de dispatch.
- Contexte par pipeline et par chaîne de traduction, et pool de contextes.
- Transitions scindées en début et fin, avec sous-ressources et inconnu autorisé, et accès combinables avec masques de légalité.
- Charges utiles de soumission portant leurs attentes et signaux ; synchronisation entre files par valeurs monotones ; thread de soumission et thread d'interruption séparés, qui évitent de bloquer le thread de rendu.
- Résolution différée des attentes sur synchros non encore soumises.
- Lectures asynchrones par fence, sans vidange du pipeline.
- Fil d'Ariane imbriqué CPU et GPU, réutilisé par le profilage et le diagnostic.
- Couche de validation qui enveloppe le backend et suit les états par sous-ressource.
- Configuration graduée du bindless et capacités globales déclarées par backend.
- Descripteurs bindless libérés de façon différée.
- Encodeur parallèle Metal pour une passe de rendu répartie sur plusieurs threads.

## 14. Exigences et questions pour le design

Exigences :

- **EX-1.** Aucun appel RHI ne doit bloquer le thread de rendu sans que l'appelant l'ait demandé explicitement et que le coût soit nommé dans son contrat.
- **EX-2.** L'enregistrement des commandes ne doit allouer ni sur le tas global ni dans une structure qui exige un destructeur par commande ; il doit être vérifiable (D4).
- **EX-3.** La destruction d'une ressource doit être sûre vis-à-vis du GPU sur tous les backends, selon un mécanisme unique et testable.
- **EX-4.** L'état de chaque ressource doit être connu et vérifié ; toute divergence de comportement entre backends sur les transitions doit être détectable par la validation sur Metal (D8).
- **EX-5.** Le backend Metal doit fonctionner avec une seule file ; l'API doit pouvoir exprimer deux files sans les exiger.
- **EX-6.** Le bindless doit être le modèle principal de liaison ; la déclaration de résidence nécessaire à Metal doit être incluse dans le contrat.
- **EX-7.** Tout pipeline utilisé doit exister avant le premier draw ; aucun chemin ne compile à la demande (D6).
- **EX-8.** Les lectures GPU vers CPU doivent être asynchrones par défaut, avec une attente explicite et bornée.
- **EX-9.** Une scène immobile doit réduire à presque rien le travail du RHI par frame (D16).
- **EX-10.** Un crash GPU doit laisser un état exploitable : dernière passe en cours, ressources liées, type d'erreur.
- **EX-11.** Le diagnostic de crash et la validation doivent être activables sans recompiler.
- **EX-12.** La surface d'API doit permettre un rendu piloté par le GPU comme chemin normal (tampons d'arguments indirects, comptes GPU) (D7).
- **EX-14.** La création d'un pipeline (graphique ou calcul) ne doit jamais se produire sur le thread de traduction ni être fatale à l'usage ; l'échec doit être remonté à l'appelant (D6).
- **EX-15.** La synchronisation d'un encodeur à l'autre sur Metal ne doit coûter qu'une fence par véritable dépendance, pas une par changement de type d'encodeur sans hazard.
- **EX-16.** Les tampons temporaires (uniformes, uploads) doivent être servis sans verrou et sans allocation par sous-allocation (D4).
- **EX-17.** Un crash GPU sur Metal doit pouvoir être rattaché à une passe : le moteur doit fournir son propre fil d'Ariane GPU sans dépendre d'un outil externe.
- **EX-18.** Aucune attente de fence ne doit pouvoir durer plus qu'un délai borné et court ; au-delà, une erreur diagnostiquée.
- **EX-13.** Chaque action du RHI (activer la validation, déclencher une capture, vider, lire une ressource, changer de mode de thread) doit être déclarée comme commande pilotable (règle `09-tout-pilotable`).

Questions :

- **Q-1.** Un thread de traduction dédié est-il nécessaire si les commandes sont déjà enregistrées par plusieurs threads ?
- **Q-2.** Faut-il un format de commande intermédiaire, ou enregistrer directement dans les encodeurs ?
- **Q-3.** Comment exposer les transitions pour que Metal n'ait pas un modèle plus pauvre que les autres backends sans pénaliser Metal ?
- **Q-4.** Quel périmètre de bindless imposer sur Metal : toutes les ressources, ou seulement une partie ?
- **Q-5.** Comment partager la mémoire transitoire sur Metal, qui n'a aucun allocateur transitoire dans UE ?
- **Q-6.** Où vit l'acquisition du drawable, et quel thread peut l'attendre, sachant que Vulkan la retarde par une image intermédiaire et que Metal bloque le thread de traduction ?
- **Q-10.** Une passe de rendu est décrite par actions de chargement (rien, charger, effacer) et de stockage (rien, stocker, résoudre en multi-échantillon) : cette granularité suffit-elle pour exploiter la mémoire de tuiles des GPU Apple ?
- **Q-11.** Comment éviter une copie complète du tas de descripteurs à chaque mise à jour (modèle D3D12) tout en gardant l'écriture côté GPU de Metal ?
- **Q-12.** Quelle politique de références non retenues dans les command buffers Metal, compte tenu de EX-3 ?
- **Q-7.** Quelle granularité de fil d'Ariane est affordable en livraison ?
- **Q-8.** Quel niveau de validation reste actif hors développement ?
- **Q-9.** Que garantit-on sur D3D12 et Vulkan que Metal ne peut offrir ? (calcul asynchrone, plusieurs files)

## 15. Limites de cette spec

Lu depuis la première version : création et mise en cache des pipelines Metal, liaison classique et bindless Metal, acquisition du drawable, command buffers et encodeurs, mémoire et tas Metal, absence d'allocateur transitoire sur Metal, shaders de maillage et ray tracing côté Metal (au niveau des capacités), files et soumission de D3D12 et Vulkan, barrières, bindless, couche de validation (fonctionnement général).

Reste hors d'atteinte ou lu partiellement :
- le temps réel d'attente du drawable et le délai de repli du système sont ceux de l'API Apple, non visibles dans le source lu ;
- ray tracing (construction des structures, tables de liaison) : seulement le fait que Metal le conditionne au convertisseur de shaders et à la plateforme de shaders, et que les transitions de structures d'accélération y sont notées comme à faire ;
- allocation interne des tas Metal (compaction, seaux) lue au niveau des grandeurs ; le détail des algorithmes n'est pas décrit ;
- D3D12 : allocateurs de listes natives, descripteurs hors bindless, tas de requêtes ; Vulkan : allocateurs mémoire, descripteurs hors bindless, détail des mises en page d'image : lus à l'échelle de la soumission, des barrières et du bindless seulement ;
- mise en œuvre précise de chaque vérification de la couche de validation (liste exhaustive) ;
- multi-GPU, VR, mobile, shaders de travail (work graphs), « shader bundles » : ignorés par choix ;
- aucune mesure.

Dépend d'autres specs : `render-graph` (génération de transitions, aliasing, ordonnancement), `shaders-et-pipelines` (préchauffage, cache), `presentation-et-latence` (présentation, cadence).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Les canaux listés ici sont ceux observés dans le source ; les noms exacts sont dans la trace locale.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou non le thread RHI, la traduction parallèle, le regroupement des chaînes, le seuil de commandes par traduction | réglage | console (certains en lecture seule au démarrage), ligne de commande | oui | Plusieurs réglages exigent un redémarrage |
| Mode de contournement des listes (exécution immédiate) | réglage | console, builds de développement seulement | oui | Impose une vidange du pipeline |
| Choisir le mode d'archive binaire de pipelines (ignorer, recréer, compléter, utiliser) | réglage | ligne de commande | oui | Au démarrage |
| Sérialiser l'archive binaire de pipelines | action | console | oui | Hors shaders de maillage |
| Choisir l'implémentation de barrières D3D12, activer calcul asynchrone et file de transfert Vulkan | réglage | console en lecture seule, ligne de commande | oui | Au démarrage |
| Retarder les suppressions de N frames, purger le contenu à la suppression, niveau de débogage Metal | réglage | console | oui | Débogage de durée de vie |
| Journaliser les transitions d'une ressource par nom, arrêter dans le débogueur sur erreur de validation | réglage | ligne de commande, console | oui | Développement seulement |
| Activer la couche de validation | réglage | argument de ligne de commande seulement | oui | Pas de bascule à chaud ; absente des builds finaux |
| Activer le diagnostic de crash GPU, les breadcrumbs, DRED (complet ou léger) | réglage | ligne de commande ou console en lecture seule | oui | Choix pris au démarrage |
| Provoquer un crash GPU de test (blocage, faute de page, corruption) | action | console, code | oui | Utile pour tester le diagnostic |
| Forcer ou interdire le calcul asynchrone | réglage | ligne de commande | oui | Pas de basculement à chaud |
| Choisir l'extension de bindless Vulkan, tailles de tas Metal | réglage | console en lecture seule | oui | Au démarrage |
| Nombre de threads de soumission et d'interruption | réglage | console en lecture seule | oui | Au démarrage |
| Mode non bloquant de l'acquisition du drawable | réglage | console | oui | Mac seulement |
| Vidanger le pipeline, soumettre, traiter les suppressions | action | code seulement | non | Aucune commande d'utilisateur |
| Créer, détruire, lire, copier, lier des ressources | action | code seulement | non | Aucun pilotage extérieur |
| Transitions et accès suivis | action | code seulement | non | |
| Lecture asynchrone et synchrone de ressource | action | code ; capture d'écran de l'éditeur ou de la console | partiel | Les captures passent par la couche de plus haut niveau |
| Déclencher une capture GPU externe | action | console, éditeur | partiel | Dépend de l'outil tiers |
| Mémoire GPU : décompte des ressources, usage mémoire, détail par ressource | lecture | console | oui | Sortie en journal, pas en format machine |
| Statistiques de commandes, de draws, de mémoire des listes | lecture | console, statistiques de l'éditeur | partiel | Visibles surtout dans l'interface |
| Capacités du backend (drapeaux, limites) | lecture | journal au démarrage, code | partiel | Pas de commande de lecture unique |
| Chronométrages GPU et fil d'Ariane | lecture | console de profil, éditeur de traces, profileur externe | partiel | Format de trace spécifique, interface graphique pour l'exploitation |
| Événements : fin de frame, erreur GPU, complétion de fence | événement | code (callbacks) | non | Pas d'abonnement externe |
| État de la couche de validation, erreurs détectées | lecture | journal | partiel | Texte, pas de structure |

Accessible seulement par code : création et lecture de ressources, transitions, soumission, vidange, événements. Accessible surtout par l'interface : exploitation des traces et des statistiques GPU. Ces trous ne doivent pas être reproduits : le moteur Rust doit pouvoir lire en JSON les capacités, les compteurs de ressources, la mémoire, l'état de validation, le dernier diagnostic de crash, et déclencher une lecture de ressource, une capture ou une vidange par commande, sans interface graphique.
