# Spec — Éditeur (architecture, interface, édition de propriétés, transactions, mode Play)

| | |
|---|---|
| **Chantier** | P3b |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | UnrealEd, LevelEditor, PropertyEditor, EditorFramework, ContentBrowser, ContentBrowserData, Slate, SlateCore, SlateRHIRenderer, CoreUObject, Core, Engine (clients de vue), Launch, InteractiveToolsFramework, TypedElementFramework, TypedElementRuntime, SourceControl, DirectoryWatcher ; plugins expérimentaux d'automatisation (présence et esprit seulement) |
| **Design associé** | `docs/design/editeur.md` (P3b) ; `docs/design/editeur-complet.md` et `docs/design/mode-play.md` (P8) |

## 1. Périmètre

Le premier éditeur est conçu en P3b ; l'éditeur complet et le mode Play le sont en P8.

Cette spec décrit l'éditeur d'Unreal tel qu'il se comporte : sa place dans le process, la boucle d'une frame d'éditeur, le cadre d'interface Slate (mise à jour, invalidation, dessin, composition de la vue 3D), l'édition de propriétés pilotée par la réflexion, le système de transactions (annuler et rétablir), la sélection, les outils, modes et manipulateurs, les commandes d'interface et raccourcis, le mode Play (dans l'éditeur, nouvelle fenêtre, nouveau process, plusieurs clients), et, au niveau du rôle seulement, les éditeurs d'assets, le navigateur de contenu, la sauvegarde, le contrôle de source, le réimport automatique et le rechargement des assets.

Renvois : build et rechargement à chaud du code (`modules-et-build`), cook et registre d'assets (`assets-registre-et-cook`), scripting et automatisation de l'éditeur (`pilotage-et-automatisation`), modèle objet, réflexion, ramasse-miettes (`core-modele-objet`), boucle de frame (`core-boucle-de-frame`), présentation (`presentation-et-latence`), RHI (`rhi`).

Hors lecture : docking et gestion des onglets, éditeurs d'assets spécialisés (matériaux, animation, Blueprint, Sequencer), World Partition éditeur, pipeline d'import, VR, mobile. Les points non lus sont repris en section 15.

## 2. Rôle du système

L'éditeur est le moteur lui-même, démarré avec des modules supplémentaires, une interface graphique et des mécanismes de modification. Ses responsabilités :

- héberger le monde en cours d'édition et le faire vivre (tick réduit, rendu à la demande ou en temps réel) dans le process du moteur ;
- afficher et manipuler ce monde dans des vues 3D, avec sélection, manipulateurs, outils et modes ;
- générer des panneaux de propriétés à partir de la réflexion et notifier les objets avant et après chaque modification ;
- enregistrer chaque modification dans un historique pour la défaire et la refaire ;
- lancer le jeu depuis l'éditeur (Play) sur une copie du monde, dans le même process ou dans un autre ;
- ouvrir, éditer, sauvegarder des assets, sous contrôle de source, et réimporter automatiquement ce qui change sur disque ;
- offrir des commandes (menus, barres d'outils, raccourcis) et quelques surfaces de script.

Le reste du moteur dépend de l'éditeur par des crochets de modification (avant et après changement, avant et après annulation), par la notion de « monde d'édition » distincte du « monde de jeu », et par un drapeau global « annulable » porté par les objets.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|---|---|---|
| Slate | cadre d'interface en mode retenu | arbre de widgets, mise en page, dessin, entrées |
| Widget, fenêtre | élément d'interface, fenêtre native | une fenêtre est la racine d'un arbre |
| Invalidation | marquage d'un widget comme à refaire (taille ou dessin) | deux chemins : lent (tout) et rapide (partiel) |
| Minuterie active | demande d'un widget d'être appelé à chaque frame | empêche Slate de dormir |
| Viewport | surface de rendu 3D dans l'interface | une cible de rendu séparée, affichée comme une image |
| Temps réel | un viewport est redessiné à chaque frame | sinon redessin sur demande |
| (pas de terme public) | identifiant de pick : identifiant d'objet écrit dans une passe de rendu dédiée, relu pour savoir ce qui est sous le curseur | picking par tampon d'identifiants |
| Détails (panneau) | grille de propriétés d'un ou plusieurs objets | générée depuis la réflexion |
| Personnalisation | surcharge de la mise en page d'une classe ou d'un type | enregistrée par module |
| Transaction | groupe de modifications annulables en bloc | pile globale unique avec budget mémoire |
| Mode d'éditeur / outil interactif | état d'édition qui capte les entrées / action en cours | outils avec Accepter ou Annuler |
| Manipulateur (widget de transformation) | gizmo translation, rotation, échelle | modes plus un mode 2D |
| Play In Editor (PIE) | jeu lancé depuis l'éditeur sur une copie du monde | plusieurs instances possibles |
| Simulate In Editor (SIE) | jeu simulé dans le monde d'édition lui-même | pas de joueur |
| Éditeur d'asset | fenêtre ou onglet d'édition d'un asset | un seul éditeur par asset |
| Navigateur de contenu | vue de l'arbre d'assets et de dossiers | sources de données composables |
| Réimport automatique | réimport d'un asset quand son fichier source change | repose sur la surveillance de dossiers |
| Contrôle de source | extraction, état, soumission des fichiers | fournisseurs externes |
| Élément sélectionnable générique | référence uniforme vers une chose sélectionnable ou commandable, quelle que soit sa nature | acteur, composant, autres |

## 4. Flux de bout en bout

**Flux A : modifier une valeur dans le panneau de détails, puis annuler.**
1. L'utilisateur fait glisser un curseur sur une valeur d'un acteur sélectionné. Tout se passe sur le thread de jeu, dans le tick d'interface.
2. Le panneau transforme la valeur en texte et compare avec l'ancienne valeur, elle aussi en texte. Seul un texte différent déclenche le reste.
3. Au premier changement, une transaction s'ouvre (nommée d'après la propriété). Les objets concernés reçoivent l'appel « avant modification » : ils se déclarent modifiés, ce qui sérialise une copie complète de leur état dans la transaction et marque leur paquet comme sale.
4. La valeur est réimportée depuis le texte dans l'objet. Pendant un glissement, des changements « interactifs » se succèdent ; la transaction reste ouverte et un instantané intermédiaire est pris pour que des écouteurs voient les états intermédiaires.
5. L'appel « après modification » est envoyé à chaque objet (les objets sont d'abord mémorisés, car un rappel peut en détruire d'autres), puis aux objets parents de la chaîne. Si l'objet est un modèle (valeurs par défaut d'une classe, archétype), le changement est propagé aux instances dont la valeur actuelle est textuellement égale à l'ancienne valeur.
6. Au relâchement, la valeur finale est posée et la transaction se ferme : l'état final est sérialisé, comparé à l'état initial ; si rien n'a réellement changé, la transaction est jetée.
7. Annuler : la transaction est rejouée à l'envers. Pour chaque objet, l'état courant est mis de côté, l'état enregistré est restauré, les deux sont échangés (ce qui permet de rétablir). Les composants reçoivent leur rappel « après annulation » avant leur propriétaire. Les clients d'annulation enregistrés (éditeurs ouverts) sont prévenus, les vues sont invalidées, une notification « Annuler : <nom> » s'affiche.

**Flux B : lancer le jeu dans la vue de l'éditeur.**
1. La demande de Play est seulement enregistrée ; elle est exécutée au début de la frame suivante, hors de toute transaction. Une copie des réglages de Play est prise pour qu'on puisse les ajuster sans toucher aux réglages de l'utilisateur.
2. Si une transaction est restée ouverte, elle est annulée avec une notification. Des autorisateurs externes peuvent refuser. Le chargement asynchrone en cours est terminé de force et l'on attend que le registre d'assets soit complet.
3. Les Blueprints sales sont recompilés (avec dialogue d'erreurs possible). Tous les viewports d'édition sont forcés en non temps réel pour la durée du Play. Le son du monde d'édition est coupé. Une barrière d'annulation est posée : rien de ce qui précède le Play ne peut être annulé pendant celui-ci.
4. Le monde d'édition est dupliqué en un monde de jeu (copie complète du graphe d'objets, renommage des paquets, correction des références logicielles), puis initialisé. Les acteurs existant dans les deux mondes sont marqués pour pouvoir retrouver leur équivalent.
5. Une instance de jeu, un joueur local et un client de vue sont créés. La vue de jeu est branchée dans le viewport de l'éditeur ou dans une nouvelle fenêtre. La sélection est reportée sur les copies (en simulation) ou conservée pour la fin.
6. À chaque frame, le tick de l'éditeur parcourt le monde d'édition (tick réduit), puis chaque monde de jeu : échange du « monde courant » global, tick à pas fixe ou variable, dessin des vues. Tout reste sur le thread de jeu de l'éditeur.
7. À la fin : désélection, fermeture des vues, destruction des mondes, retrait des drapeaux de conservation, ramasse-miettes forcé et synchrone, balayage des objets de jeu fuyants (erreur, ou renommage des paquets fuyants pour éviter les collisions de noms), restauration des viewports, retrait de la barrière d'annulation, réaffichage de la sélection d'avant.

**Flux C : éditeur ouvert, rien ne change.**
1. Chaque frame du moteur : le tick d'éditeur tourne quand même : minuteries, chargement asynchrone, objets tickables, registre d'assets, surveillance de dossiers, contrôle de source, mise à jour des captures de réflexion, tick du monde d'édition en mode « temps seulement » si aucun viewport n'est temps réel.
2. Chaque client de vue visible est tické. Un viewport non temps réel est redessiné seulement s'il a été invalidé. La limite « au plus un viewport non temps réel redessiné par frame » ne vaut que pour les vues de niveau : la vue de niveau qui a le focus d'édition est toujours traitée d'abord, puis les autres vues de niveau ne sont redessinées que si aucune vue non temps réel de niveau ne l'a déjà été dans cette frame ; les vues qui ne sont pas des vues de niveau (autres éditeurs) échappent à cette limite.
3. Ensuite Slate : si aucune minuterie active n'est en attente et si l'utilisateur est inactif, Slate « dort » : aucun parcours, aucun dessin d'interface. Un seul viewport temps réel ou un seul widget animé réveille tout : alors tout l'arbre de chaque fenêtre est préparé (mise en page), parcouru et dessiné, puis les éléments sont groupés et envoyés au thread de rendu.
4. Hors premier plan, la cadence tombe à 3 images par seconde, mais seulement si le réglage de limitation du processeur en arrière-plan est actif ; sauf compilation, chargement ou export en cours. Ce réglage est actif dans le code et aucune configuration livrée avec le moteur ne le change ; en revanche plusieurs modèles de projet livrés pour les médias et le divertissement (production virtuelle, cinéma, design animé) le désactivent : un projet créé depuis l'un d'eux n'a donc pas cette limitation. Même désactivé, la limitation s'applique quand toutes les fenêtres sont masquées.

**Flux D : sélectionner dans la vue 3D.** Au clic, si la carte d'identifiants du viewport n'est pas à jour, une passe de rendu dédiée dessine la scène en identifiants, la copie vers une texture lisible par le CPU, puis le thread de jeu attend la fin de toutes les commandes de rendu et relit l'image. Elle reste en cache tant que le viewport n'est pas invalidé. Le pick lit une petite zone autour du curseur et prend l'élément de plus haute priorité.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|---|---|---|---|---|
| entrée | événements d'entrée de l'OS (souris, clavier, fenêtre) | pompe de messages, Slate | par frame | traités sur le thread de jeu avant le tick du moteur |
| entrée | demandes de modification de propriété | panneaux de détails, outils, scripts | par action | passent par la notification avant et après |
| entrée | demandes de transaction (ouvrir, fermer, annuler, réinitialiser) | tout code d'éditeur | par action | un seul historique global |
| entrée | changements de fichiers sur disque | surveillance de dossiers | par évènement, latence d'environ 0,2 s sur macOS | alimente le réimport automatique |
| entrée | demandes d'ouverture d'asset venues d'un autre process | bus de messages | rare | une invite d'ouverture externe existe |
| sortie | crochets avant et après modification, avant et après annulation | objets, éditeurs, systèmes d'édition | par modification | contrat vers le modèle objet |
| sortie | image de la vue 3D | Slate (comme image) | par redessin | cible de rendu séparée, même device |
| sortie | mondes de jeu et vues de jeu | moteur, joueur local | par session Play | via échange de monde global |
| sortie | paquets sauvegardés, états de contrôle de source | disque, fournisseur | par sauvegarde | opérations synchrones ou asynchrones |
| sortie | notifications, journaux de messages | utilisateur | par évènement | bannières, pages de messages |

Contrat attendu des autres systèmes : tout objet éditable expose des crochets « avant et après changement » ; tout état modifiable par l'utilisateur sait se sérialiser pour l'historique ; le monde sait se dupliquer pour le Play ; le registre d'assets sait être complet à la demande.

## 6. Modèle d'exécution

- **Un seul thread porte l'éditeur.** Le tick d'éditeur, le tick de tous les mondes de jeu du Play, la mise en page et le parcours de dessin de Slate, le panneau de détails, le navigateur de contenu (filtrage), le réimport automatique, la sauvegarde, la manipulation de l'historique : tous tournent sur le thread de jeu. Les modifications d'objets suivies par l'historique y sont forcées (le marquage d'un objet comme modifié est refusé hors de ce thread).
- **Ordre d'une frame d'éditeur.** Pompe de messages et entrées, tick du moteur (qui inclut le tick d'éditeur : monde d'édition, mondes de jeu, clients de vue, dessin des viewports), puis tick de Slate pour la plateforme et les entrées, éventuellement des tâches concurrentes, puis tick des widgets avec mise en page, dessin et envoi au rendu.
- **Threads annexes.** Le thread de rendu et le thread RHI exécutent le dessin de la scène et celui de l'interface sur le même device ; un thread de surveillance de dossiers ; des opérations de contrôle de source asynchrones ; des tâches de fond (chargement, compilation de shaders, DDC). L'éditeur attend parfois le rendu (relecture de la carte d'identifiants, captures).
- **Slate.** Le dessin est préparé sur le thread de jeu (un tampon d'éléments par fenêtre, groupé en lots), puis une seule commande de rendu dessine toutes les fenêtres. La texture d'un viewport 3D est dessinée comme un quad dans la fenêtre.
- **Monde courant global.** Beaucoup de code éditeur dépend d'un « monde courant » global qu'on échange temporairement autour des ticks, des dessins et des éditions de propriétés pour que les objets du jeu voient leur propre monde.
- **Ce qui ne peut pas tourner en parallèle.** Tout ce qui touche à l'historique, à la sélection, aux notifications d'édition, à la sauvegarde et au Play. Une sauvegarde ou un ramasse-miettes en cours bloque l'annulation.

## 7. Mémoire

- **Historique d'annulation.** Un enregistrement par objet modifié et par transaction, contenant l'état sérialisé complet de l'objet (pas un delta), plus une seconde copie pour le rétablissement, plus une copie « comparable » utilisée pour calculer ce qui a changé. Budget par défaut de 256 Mo, configurable. Le budget est vérifié au début d'une transaction : on retire les plus anciennes jusqu'à repasser sous le seuil, donc il peut être dépassé pendant une grosse transaction. Les objets référencés par l'historique sont visités par le ramasse-miettes.
- **Annulations personnalisées.** Deux styles de changement par commande (échange ou application/inversion), sans copie de l'objet, avec une taille estimée ; ils servent aux outils.
- **Panneau de détails.** Un arbre de nœuds de propriétés par objet affiché, reconstruit à chaque régénération ; des instances de personnalisation créées à chaque régénération.
- **Slate.** Chaque widget garde un état persistant copié à chaque parcours (géométrie, style, couche, parent de dessin). Chaque fenêtre possède un tampon d'éléments recréé à chaque frame éveillée sur le chemin lent.
- **Viewports.** Une cible de rendu par viewport, une carte d'identifiants de la taille du viewport, sa copie lisible par le CPU et un cache CPU de l'image d'identifiants.
- **Play.** Une copie complète du monde par instance de jeu, plus des paquets renommés dédiés au Play.
- **Vignettes et filtres.** Cache de vignettes ; listes filtrées recalculées par tranches de temps.

## 8. Invariants

- INV-1 : une transaction ouverte est unique et protégée par un compteur d'imbrication ; seule la fermeture la plus externe finalise ; l'annulation ouverte annule tout.
- INV-2 : on ne peut ni ouvrir une transaction ni la réinitialiser pendant une annulation ou un rétablissement en cours.
- INV-3 : annuler est refusé tant qu'une transaction est ouverte, tant qu'une barrière est atteinte, pendant une sauvegarde et pendant un ramasse-miettes.
- INV-4 : une transaction sans effet réel, ou qui ne touche que des objets de Play, est retirée de l'historique à sa fermeture et la pile redevient telle qu'avant (la pile de rétablissement est conservée).
- INV-5 : un objet n'entre dans l'historique que s'il est marqué annulable et n'est pas dans un paquet de script ; les paquets de Play ne passent pas.
- INV-6 : après annulation, un paquet redevient propre seulement s'il l'était au moment de la transaction et n'a pas été sauvegardé depuis.
- INV-7 : à l'annulation, les composants reçoivent leur rappel « après annulation » avant leur acteur propriétaire.
- INV-8 : l'ordre « avant modification » puis « après modification » est garanti par objet, y compris quand le rappel « après » détruit d'autres objets de la liste.
- INV-9 : pendant un Play, aucune transaction antérieure n'est annulable ; à la fin du Play, la barrière est levée.
- INV-10 : le monde de jeu ne partage aucun paquet avec le monde d'édition ; ses objets doivent tous être collectés à la fin du Play.
- INV-11 : un seul éditeur d'asset par asset ; redemander l'ouverture ramène la fenêtre existante au premier plan.

## 9. Cas limites et pièges

- CL-1 : Play lancé pendant une transaction ouverte. UE annule la transaction avec une notification. Piège : perte silencieuse d'une édition en cours.
- CL-2 : changement de valeur sans changement textuel. Aucune transaction n'est ouverte ni aucune notification envoyée : deux valeurs numériques distinctes mais d'écriture identique (précision d'affichage) sont indiscernables. Piège de précision.
- CL-3 : clé dupliquée dans un ensemble ou un dictionnaire. L'édition est refusée avec un message, sauf pendant un changement interactif.
- CL-4 : propagation aux instances d'un modèle : seules les instances dont la valeur courante est égale (en texte) à l'ancienne valeur reçoivent la nouvelle. Une instance « légèrement différente » est silencieusement ignorée. Piège : divergences invisibles.
- CL-5 : glisser un manipulateur sur une sélection. La transaction est « en attente » puis « promue » au seuil de déplacement ; au début, l'état complet de chaque objet sélectionné (et de leurs groupes) est enregistré de manière spéculative. Piège : coût proportionnel à la sélection, même pour un déplacement nul.
- CL-6 : fin du Play avec un objet de jeu encore référencé. UE le détecte par balayage, imprime la chaîne de références, et selon la configuration plante ou renomme le paquet fuyant pour éviter une collision. Piège : état incohérent toléré.
- CL-7 : opérations qui vident tout l'historique : chargement ou création de carte, suppression d'assets, rechargement de paquets, reconstruction (navigation, éclairage, géométrie), certains réimports, retrait d'un niveau, optimisation de géométrie. Piège : annuler disparaît sans que l'utilisateur le voie ; la raison est mémorisée et affichée seulement comme « impossible d'annuler après : <raison> ».
- CL-8 : annulation « expirée ». Des changements d'outils temporaires ne s'appliquent plus ; l'annulation saute les transactions entièrement expirées jusqu'à en trouver une utile.
- CL-9 : sauvegarde déclenchée par le Play. Pour tout mode qui passe par un autre process, toutes les cartes et tous les contenus sales doivent être sauvegardés (invite modale), puis la carte non enregistrée est rechargée. Piège : Play impossible sans écrire sur disque.
- CL-10 : point d'arrêt pendant un Play dans l'éditeur. Une boucle de tick imbriquée tourne dans la boucle englobante ; l'éditeur peut ouvrir de nouvelles fenêtres de viewport pendant ce temps. Le code de tick doit supporter la ré-entrée.
- CL-11 : éditeur non au premier plan, réglage de limitation en arrière-plan actif (défaut du code, désactivé par certains modèles de projet livrés). Cadence réduite à 3 par seconde et viewports rendus non temps réel ; réglage désactivé : la cadence n'est pas réduite ; exceptions : chargement, compilation d'assets, calcul d'éclairage ou export.
- CL-12 : rechargement d'un paquet qui contient le monde courant. Le monde est déchargé, rechargé à la fin ; la sélection est vidée ; tous les composants sont désenregistrés puis réenregistrés.
- CL-13 : un réimport automatique concerne un asset sale. Une invite apparaît (par défaut activée) ; sinon l'asset est écrasé et sauvegardé automatiquement.
- CL-14 : mode réactif de l'interface. Pendant une interaction (glissement, menu), les tâches coûteuses sont suspendues, mais un viewport explicitement invalidé est quand même redessiné, pour que l'utilisateur voie l'effet d'une case cochée dans un menu.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|---|---|---|---|
| Parcours et dessin complets de tout l'arbre d'interface | travail inutile | chaque frame où Slate est éveillé, chemin lent par défaut (l'invalidation globale n'est pas activée par défaut) | nombre total de widgets visibles ou non réduits |
| Réveil de Slate par un seul viewport temps réel | travail inutile | tant qu'un viewport est temps réel | nombre de fenêtres |
| Validation du panneau de détails | travail inutile | à chaque tick de chaque panneau ouvert | nombre de nœuds de propriétés |
| Tick d'éditeur sans changement | travail inutile | chaque frame (registre, surveillance, contrôle de source, tickables, captures) | nombre de tickables |
| Sérialisation d'état complet par objet modifié | allocation, indirection | à la première modification d'un objet dans une transaction | taille des objets, nombre d'objets sélectionnés |
| Deuxième sérialisation à la fermeture et copie « comparable » | allocation | fin de chaque transaction | idem |
| Annulation par échange de sérialisations | allocation | chaque annulation ou rétablissement | taille des objets |
| Passage par le texte pour éditer et propager | allocation, comparaison de chaînes | chaque édition | nombre d'instances d'un modèle |
| Duplication du monde | allocation | chaque démarrage de Play | taille du niveau |
| Attentes à l'entrée du Play | I/O, attente | chaque Play | registre d'assets, chargement en cours |
| Ramasse-miettes forcé et balayage de fuite | verrou, pause | chaque fin de Play | nombre total d'objets |
| Pick par carte d'identifiants avec attente du GPU | attente GPU | premier clic après invalidation | résolution et complexité de la scène |
| Filtrage du navigateur de contenu | thread de jeu, budget de 15 ms par frame | à chaque rafraîchissement | nombre d'assets |
| Vignettes | thread de jeu, rendu synchrone par lots à budget | quand visibles | nombre de vignettes visibles |
| Rechargement de paquet | I/O synchrone, désenregistrement global | à chaque rechargement | nombre de composants |
| Sauvegarde automatique | I/O sur thread de jeu avec fenêtre modale | par intervalle (10 min par défaut) | nombre de paquets sales |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| EDT-F1 | Le Play par défaut partage le process et le thread de jeu de l'éditeur | Les mondes de jeu sont tickés par le tick d'éditeur sur le même thread, avec échange du monde courant global | Un plantage, une boucle infinie ou une corruption dans le code de jeu emporte ou gèle l'éditeur ; seul filet : fichier de restauration et offre au redémarrage | D11 | haute |
| EDT-F2 | Le Play dans un autre process est un simple lancement sans protocole | Processus détaché créé avec une ligne de commande ; l'éditeur ne garde que la poignée pour le tuer ; carte et contenu sales sauvegardés avant | Aucun échange d'état, aucune inspection depuis l'éditeur, aucune édition pendant le jeu ; sauvegarde forcée avant chaque lancement | D11 | haute |
| EDT-F3 | Slate repeint tout dès qu'un widget demande à l'être | Invalidation globale désactivée par défaut : chemin lent complet (mise en page et dessin de tout l'arbre, copies d'état par widget, regroupement des éléments) ; le sommeil est tout ou rien et se réveille avec la moindre minuterie | Un viewport temps réel fait repeindre tous les panneaux à pleine cadence | D16 | haute |
| EDT-F4 | Les panneaux de détails sondent l'état de leurs objets à chaque tick | Validation de chaque nœud racine à chaque tick pour détecter des changements externes ; régénération de l'arbre sur changement | Coût continu proportionnel aux panneaux ouverts, même sans modification | D16 | moyenne |
| EDT-F5 | Le tick d'éditeur travaille même sans rien à faire | Monde d'édition tické en « temps seulement », registre, surveillance, contrôle de source, objets tickables, captures de réflexion, calcul de vue des viewports non dessinés | Éditeur ouvert au repos : activité CPU non nulle à chaque frame | D16 | moyenne |
| EDT-F6 | L'édition de propriétés transite par le texte | Valeur exportée et réimportée en chaîne ; changement détecté par comparaison de chaînes ; propagation aux instances par égalité de chaînes ; arbre de propriétés bâti par parcours de réflexion à chaque régénération | Coût d'allocation par édition, imprécision numérique, propagation fragile, impossibilité d'être typé ou binaire | D5 | haute |
| EDT-F7 | Les transactions enregistrent l'état complet des objets par sérialisation réflexive | Copie complète à la modification, deuxième copie à la fermeture, copie comparable, échange à l'annulation ; enregistrement préventif de l'état de toute la sélection au début d'un glissement, avant qu'on sache si elle changera | Mémoire et temps proportionnels à la taille des objets et de la sélection ; budget dépassable ; annulation lente sur gros objets | D5 | haute |
| EDT-F8 | L'annulation dépend du modèle objet à ramasse-miettes | Enregistrements par objets vivants (références visitées par le GC) ; résurrection par bascule de drapeaux de « mort » ; marquage « annulable » obligatoire ; sélection elle-même objet transactionnel ; paquets de Play à purger | Corriger un bug d'annulation exige de raisonner sur la durée de vie GC ; objets de Play dans l'historique réinitialisent tout | D1 | haute |
| EDT-F9 | De nombreuses opérations vident silencieusement l'historique | Appels de réinitialisation depuis chargement de carte, suppression d'assets, rechargement, constructions, réimports | Perte de l'historique sans consentement ; l'utilisateur ne sait pas ce qui est annulable | hors liste | moyenne |
| EDT-F10 | Démarrer un Play copie tout le monde et finit par un ramasse-miettes forcé | Duplication du graphe d'objets, renommages, initialisation ; fin : GC synchrone, balayage des fuites avec chaîne de références | Latence de démarrage et d'arrêt proportionnelle à la taille du niveau ; fuites tolérées par renommage | D1 | haute |
| EDT-F11 | Le pick par carte d'identifiants bloque le thread de jeu | Passe de rendu dédiée, copie, puis attente de toutes les commandes de rendu avant relecture | Saccade au premier clic ; couplage fort avec le GPU | D16 | moyenne |
| EDT-F12 | Les actions de l'éditeur n'existent que comme commandes d'interface | Plus de 240 commandes de l'éditeur de niveau sont des délégués attachés à des objets de commande sans arguments ni résultat, sans invocation par nom depuis l'extérieur | Pas de pilotage par terminal, MCP ou script ; un projet expérimental d'UE simule des clics d'interface pour piloter l'éditeur | hors liste (viole la règle 3) | haute |
| EDT-F13 | La console texte de l'éditeur est partielle, héritée et non structurée | Familles de commandes historiques (acteurs, cartes, polygones, caméra…), analyse manuelle de texte, sorties libres | Couverture très inégale, pas de schémas ni d'erreurs typées | hors liste | moyenne |
| EDT-F14 | Des dialogues modaux sont intégrés au chemin de sauvegarde et de rechargement | Invites de sauvegarde, d'extraction, de réimport dans les fonctions de sauvegarde, garde de ré-entrée | Impossible à piloter sans fenêtre ; comportements différents sans interface | hors liste | moyenne |
| EDT-F15 | Le rechargement de paquet est global et synchrone | Désenregistrement de tous les composants, remise à zéro de la sélection et de l'historique, rechargement du monde courant si besoin | Rechargement à chaud d'un seul asset coûteux et destructif pour l'état d'édition | D10 | moyenne |
| EDT-F16 | État global modifiable et échanges de monde partout | Monde courant global échangé par les ticks, dessins, éditions ; identifiant de Play global | Fragilité en cas de ré-entrée (point d'arrêt) ; difficulté de rendre l'éditeur parallèle | D2 | moyenne |
| EDT-F17 | Le réimport automatique écrit sur disque sans action de l'utilisateur | Machine à états sur le thread de jeu qui réimporte puis sauvegarde les paquets | Modification inattendue des fichiers versionnés (atténué par une invite activée par défaut) | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Un historique d'annulation unique et global partagé par tous les éditeurs, filtré par des clients d'annulation qui décident s'ils sont concernés ; difficile d'obtenir des historiques par document ou par process.
- Marquer un objet « modifié » avant de le changer, comme condition d'enregistrement : oublier l'appel crée une modification non annulable.
- Changer d'avis « sans effet » après coup en comparant des sérialisations : coûteux et sujet à faux positifs ou négatifs ; la décision de rejet est prise a posteriori.
- Rendre le jeu et l'éditeur interchangeables par échange d'un monde courant global.
- Tuer un process de jeu par poignée sans état partagé ; le Play multi-client dépend de sauvegarder le disque.
- Fuite d'objets de Play tolérée par renommage des paquets.
- Console texte historique, y compris ses commandes liées aux brosses BSP.
- Le texte comme format d'échange interne d'une modification de propriété.
- Dépendre d'un drapeau global d'activation d'invalidation pour avoir un redessin partiel.
- Forcer tous les viewports d'édition en non temps réel pendant tout le Play.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- Les transactions imbriquées par compteur, la possibilité de les annuler, l'objet principal d'une transaction, le rejet automatique des transactions sans effet, l'expiration des changements d'outils, la barrière d'annulation, la raison affichée quand l'historique est vide.
- Les deux styles d'annulation : par instantané et par commande (changement inversible avec taille estimée) ; la commande est la voie légère pour les outils.
- L'ordre garanti des notifications (composants avant propriétaires), les notifications avant et après, les changements interactifs avec instantanés intermédiaires, la mémorisation des objets avant les notifications.
- L'ensemble de sélection générique (handles typés) : la même sélection pour acteurs, composants et autres éléments, avec options (cachés, groupes, enfants), lots et notification unique en fin de lot.
- Le redessin sur invalidation pour les viewports non temps réel, la pile de surcharges de temps réel nommées avec message affiché, l'exigence qu'un viewport temps réel passe par une minuterie active.
- Le sommeil de Slate quand tout est inactif, la baisse de cadence hors premier plan (réglage, actif par défaut dans le code, désactivé par certains modèles de projet) avec exceptions, le « mode réactif » qui suspend les tâches coûteuses pendant les interactions.
- La personnalisation de panneaux par classe et par type de propriété, l'édition multi-objets, la remise à la valeur par défaut, les conditions d'édition, la recherche et les filtres, les catégories et leur persistance.
- Le Play : copie des réglages, barrière d'annulation, report de la sélection, autorisateurs, recompilation avant jeu, plusieurs clients et serveur intégré, jonction tardive, mémorisation de la position des fenêtres, simulation dans le monde d'édition avec éjection.
- La sauvegarde automatique avec fichier de restauration, conditions de non-interruption (menus, glisser-déposer, tâches lentes, Play, compilations) et offre de restauration.
- Le réimport automatique : surveillance du système de fichiers avec cache persistant d'état, seuil d'attente, machine à états à budget de temps, pause et abandon, filtrage des écritures du moteur lui-même, invite avant action.
- Le navigateur de contenu avec sources de données composables et chemins virtuels ; filtrage et vignettes à budget de temps ; un état de contrôle de source en cache, avec opérations asynchrones.
- Les commandes d'interface avec accords de touches par contexte, redéfinissables par l'utilisateur et persistés.

## 14. Exigences et questions pour le design

**Exigences**

- EX-1 : le mode Play s'exécute dans un process séparé, relié à l'éditeur par un protocole bidirectionnel (état, entrées, journaux, pause, pas à pas, inspection) ; un plantage ou une boucle infinie du jeu ne touche pas l'éditeur (D11).
- EX-2 : un éditeur au repos, sans fenêtre animée, ne dépense quasiment ni CPU ni GPU : aucun parcours d'interface, aucun rendu de scène, aucune validation de panneau, aucun tick de monde (D16).
- EX-3 : les viewports sont rendus à la demande par défaut ; le temps réel est une demande explicite, révocable, avec une raison lisible.
- EX-4 : chaque modification d'état d'édition passe par un chemin qui sait annoncer « avant » et « après » et enregistrer son inverse ; aucune modification annulable ne dépend d'un appel oublié.
- EX-5 : toute action de l'éditeur est une commande déclarée une fois, appelable par le terminal, MCP et UTCP ; l'interface est un client comme les autres (règle 3).
- EX-6 : l'état de l'éditeur est lisible par commande : sélection, transactions et historique, vues, mode et outil actifs, session de Play, réglages, métriques, captures d'écran.
- EX-7 : l'éditeur démarre et se pilote sans fenêtre.
- EX-8 : annuler et rétablir couvrent les commandes ; un lot de commandes se regroupe en une transaction ; les commandes destructrices acceptent l'essai à blanc.
- EX-9 : les propriétés sont éditées avec leur type natif, sans passer par le texte ; la comparaison de changement est typée ; la propagation aux instances est explicite sur leur état « remplacé ou hérité ».
- EX-10 : l'historique est par document, avec budget mémoire respecté strictement et information claire sur ce qui n'est pas annulable.
- EX-11 : le rechargement à chaud d'un asset est incrémental, n'efface ni la sélection ni l'historique inutilement et n'exige pas de dialogue.
- EX-12 : le réimport automatique est observable, pausable, annulable ; il n'écrit sur disque que si l'utilisateur l'a demandé.
- EX-13 : un pick de vue 3D ne bloque pas le thread de l'interface.
- EX-14 : les opérations de sauvegarde, d'extraction, de rechargement n'ouvrent pas de dialogue de leur propre chef ; une couche d'interface demande, la commande exécute.

**Questions pour le design**

- Q-1 : quel contrat protocolaire entre l'éditeur et le jeu enfant (messages, versionnage, reprise après plantage, démarrage à chaud) ? Que reste-t-il possible de faire en édition pendant le jeu ?
- Q-2 : comment représenter une modification annulable : instantané d'état, commande inversible, ou les deux ? Quelle portée (par document, par monde, globale) ?
- Q-3 : comment garder le coût mémoire de l'historique borné et prévisible pour de grandes scènes ?
- Q-4 : comment savoir qu'un changement n'a eu aucun effet, sans comparer des copies complètes ?
- Q-5 : quelle est la frontière entre données d'éditeur (sélection, vues, dispositions) et données de jeu ? La sélection est-elle annulable ?
- Q-6 : quel mécanisme de rendu d'interface retenu garantit un coût quasi nul au repos tout en permettant des animations locales ?
- Q-7 : quelle granularité d'invalidation de l'interface (par widget, par fenêtre) et quelle règle de réveil ?
- Q-8 : comment composer la vue 3D dans l'interface sans copie, sur le même device, avec des résolutions indépendantes de celle de l'interface ?
- Q-9 : comment réaliser le picking sans stall (lecture asynchrone, rendu des identifiants en différé, calcul côté CPU, ou autre) ?
- Q-10 : comment décrire des panneaux de propriétés à partir de métadonnées compilées sans parcours de réflexion au runtime (D5) ? Comment exprimer les personnalisations ?
- Q-11 : comment relier les commandes aux raccourcis et aux menus tout en gardant une définition unique ?
- Q-12 : quelle persistance pour les dispositions, accords de touches et réglages d'éditeur ?
- Q-13 : comment l'éditeur choisit-il entre simulation dans le monde d'édition et jeu dans un process enfant ?
- Q-14 : quel modèle pour la surveillance de fichiers, le réimport et le rechargement à chaud afin qu'ils partagent les mêmes événements ?
- Q-15 : comment intégrer le contrôle de source sans bloquer ni invoquer de dialogue modal ?

## 15. Limites de cette spec

- Non lus : docking et gestion des onglets, disposition persistée, fenêtre principale ; éditeurs d'assets spécialisés ; World Partition et instances de niveau côté éditeur ; pipeline d'import ; vignettes en détail ; accessibilité et saisie de texte.
- Non lus ou peu lus, et dont les designs de P3b auront besoin : la relecture de début de chantier doit les lire d'abord.
  - panneaux ancrables et disposition persistée ;
  - arbre de scène (hiérarchie des objets de la scène) ;
  - manipulateurs : accrochage, espaces de coordonnées, sélection du manipulateur ;
  - navigation de caméra et vues multiples ;
  - éditeurs d'assets spécialisés ;
  - navigateur de contenu ;
  - raccourcis et leurs contextes ;
  - extensibilité (ajout de panneaux, menus, outils par des modules) ;
  - manques non annoncés jusqu'ici : les opérations structurelles sur la scène (créer, supprimer, parenter, dupliquer, copier-coller, déposer un asset dans la vue) et leur annulation ; le dessin propre à l'éditeur dans la vue 3D (contour de sélection, grille, icônes, tracé des manipulateurs) ; le routage des entrées de l'interface vers la vue 3D ; le catalogue des types de propriétés et des métadonnées de l'inspecteur (plages, unités, catégories, conditions d'édition, tableaux, structures, valeurs mixtes en édition multiple) ; le document de scène (ouvrir, enregistrer, état modifié, restauration) ; ce qui tourne sans interface en mode sans fenêtre.
- `[à vérifier]` : valeur par défaut du temps réel des viewports de niveau (réglage persisté par viewport, non relu jusqu'à la valeur).
- `[à vérifier]` : plafond de cadence d'un éditeur inactif au premier plan (seule la baisse hors premier plan à 3 images par seconde, sous réglage actif, est lue).
- `[à vérifier]` : activation de l'invalidation globale par configuration de plateforme ou de projet ; aucune surcharge trouvée dans les configurations de base, mais d'autres couches peuvent l'activer.
- `[à vérifier]` : la fenêtre d'historique d'annulation (module séparé) ; seule son existence est constatée.
- `[à vérifier]` : coût réel de la relecture du pick ; seul le mécanisme (attente de toutes les commandes de rendu) est lu.
- `[à vérifier]` : le script Python expose-t-il une portée de transaction ? Une portée nommée existe dans le plugin Python, non relue en détail.
- Non mesuré : tous les coûts de la section 10 sont des constats de lecture.
- Les plugins expérimentaux d'automatisation (registre d'outils, client MCP, inspecteur d'interface, assistant) ne sont constatés qu'en surface ; leur contenu relève de `pilotage-et-automatisation`.
- Dépendances : cette spec s'appuie sur `core-modele-objet` pour la réflexion et les crochets de modification, sur `core-boucle-de-frame` pour l'ordre d'une frame, sur `presentation-et-latence` pour la cadence et la présentation.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Inventaire de ce qu'UE permet de déclencher ou de lire, avec le canal.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Annuler / rétablir | action | console texte (commande de transaction), raccourcis, menus, code | partiel | pas de lecture de l'historique par commande ; liste visible seulement dans un panneau |
| Ouvrir, fermer, annuler une transaction nommée | action | code seulement ; script Python (portée) `[à vérifier]` | partiel | pas de commande publique par nom |
| Lire l'historique (titres, taille, barrière) | lecture | panneau d'historique, code | non | pas de commande de lecture |
| Taille maximale de l'historique | réglage | configuration utilisateur | partiel | pas de commande à chaud |
| Limitation du processeur hors premier plan (activer, désactiver) | réglage | paramètres de performance de l'éditeur, fichier de configuration du projet | partiel | actif par défaut dans le code ; désactivé par certains modèles de projet ; pas de commande à chaud lue `[à vérifier]` |
| Modifier la valeur d'une propriété d'objet | action | panneau de détails, scripts (Python ou Blueprint), code, console pour certains champs | partiel | sémantique par texte ; pas de commande générique typée |
| Lire une propriété d'objet | lecture | panneau, script, code | partiel | |
| Sélectionner, désélectionner, inverser, par classe, par contenu | action | menus, raccourcis, console texte (familles acteur et sélection), scripts (sous-système d'acteurs) | partiel | |
| Lire la sélection | lecture | script, code, panneaux | partiel | |
| Créer, détruire, dupliquer, transformer des acteurs | action | menus, glisser-déposer, console texte, scripts (sous-système d'acteurs) | partiel | |
| Choisir le mode de manipulateur, système de coordonnées, magnétisme | réglage | barre d'outils, raccourcis, console texte (mode) | partiel | |
| Activer un mode d'éditeur ou un outil | action | interface, code | non | |
| Piloter la caméra d'un viewport (position, FOV, pilotage d'acteur) | action | scripts (sous-système de niveau), console (caméra), interface | partiel | |
| Basculer le temps réel, le mode jeu, les indicateurs de vue d'un viewport | réglage | interface, scripts (sous-système de niveau), console | partiel | |
| Capturer une image d'un viewport | action | console, interface (capture haute résolution) | partiel | pas de résultat structuré |
| Démarrer / arrêter un Play, simuler | action | barre d'outils, raccourcis, scripts (sous-système de niveau), code | partiel | modes (viewport, nouvelle fenêtre, processus, lanceur) réglés dans les paramètres |
| Lire l'état du Play (en cours ? monde de jeu) | lecture | scripts, code | partiel | |
| Pause, pas à pas, éjecter du joueur | action | raccourcis, interface | non | |
| Nombre de clients, mode réseau, serveur séparé | réglage | paramètres de Play (interface) | non | pas de commande |
| Parcourir les commandes d'interface (≈ 240 dans l'éditeur de niveau) | action | menus, barres d'outils, raccourcis | non | aucun appel par nom depuis l'extérieur ; aucun argument ni résultat |
| Redéfinir un raccourci | réglage | éditeur de raccourcis, fichier de configuration | partiel | |
| Sauvegarder un niveau, tout sauvegarder | action | menus, scripts (sous-système de niveau et d'assets), code | partiel | invites modales dans certains chemins |
| Lire les paquets sales | lecture | interface, code | non | |
| Importer, supprimer, renommer, dupliquer un asset | action | navigateur de contenu, scripts (sous-système d'assets), code | partiel | |
| Ouvrir l'éditeur d'un asset | action | navigateur, script, message d'un autre process | partiel | |
| Réimporter, auto-réimport (activer, seuil, dossiers, invite) | action / réglage | interface, configuration | partiel | |
| Recharger un paquet | action | interface, code, commande de rechargement | partiel | efface l'historique |
| Extraire, soumettre, annuler une extraction (contrôle de source) | action | interface, scripts, code | partiel | opérations asynchrones possibles |
| Lire l'état de contrôle de source d'un fichier | lecture | interface, code | partiel | |
| Sauvegarde automatique (activer, intervalle, restauration) | réglage / événement | paramètres, configuration | partiel | |
| Ouvrir des vignettes, filtrer, chercher dans le navigateur | action | interface | non | |
| Événements d'éditeur (début et fin de Play, sélection changée, après annulation, paquet sauvegardé) | événement | délégués internes, code | non | pas d'abonnement externe générique |
| Piloter toute l'interface par simulation d'entrées | action | plugin expérimental d'automatisation d'interface | partiel | existe parce que les commandes sont fermées |
| Lancer l'éditeur sans fenêtre | action | exécutables sans interface (commandlets), arguments de ligne de commande | partiel | le périmètre des commandes disponibles est limité |

Trous à ne pas reproduire : commandes d'interface fermées (pas de nom, d'arguments ni de résultat), absence de lecture de l'historique et de la sélection par commande, impossibilité de piloter les réglages de Play sans interface, dialogues modaux dans les chemins de sauvegarde et de rechargement, absence d'abonnement externe aux événements d'éditeur.
